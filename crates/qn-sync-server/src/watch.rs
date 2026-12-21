//! Security events and alerts (phase 14, deliverable 7).
//!
//! The server counts four kinds of event that, in a burst, mean someone is
//! probing it or something is going wrong: refused logins, items turned down
//! by an account's ceilings, connections closed because the client broke the
//! rules, and requests stopped by the per-address limits. Each event is
//! written to the security log (the log lines with target [`LOG`]) by the code
//! that saw it, with no content, key or whole identifier; this module only
//! counts them, raises an alert when one kind passes its ceiling inside its
//! window, and shows the totals on the internal metrics page (see
//! [`Watch::metrics`]).
//!
//! > Analogy: the night porter's book and the alarm panel. Every knock at a
//! > locked door goes in the book with the time and the door, never with what
//! > was in the visitor's bag; when the knocks on one kind of door pile up
//! > in a short time, the panel lights up, and it does not light again for
//! > the same door for an hour, so a long night of knocking wakes the
//! > caretaker once, not every five minutes.

use std::fmt::Write as _;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::limits::Rate;

/// The target of every security log line, so the log can be filtered down to
/// them (`RUST_LOG=qn_security=info`) or sent on by itself.
pub(crate) const LOG: &str = "qn_security";

/// The target of an alert line: a kind of event passed its ceiling.
pub(crate) const ALERT: &str = "qn_security::alert";

/// The target of the line that names a deleted account (protocol 23): the
/// one security line with a whole identifier, kept so that a restored
/// backup can have the account deleted again (see the incident runbook).
/// [`log_filter`] always lets it through.
pub(crate) const DELETED_LOG: &str = "qn_security::account_deleted";

/// The server's log filter: `env` (the value of `RUST_LOG`; `info` when it
/// is not set or does not parse), with the deleted-account line always on.
/// A quieter log (`RUST_LOG=warn`) must not lose the only record a restore
/// has of which accounts to delete again (CodeRabbit on PR 169); being the
/// most specific target, it also outranks `qn_security=off`.
///
/// > Analogy: the volume knob turns down the radio, not the fire alarm.
pub fn log_filter(env: Option<&str>) -> tracing_subscriber::EnvFilter {
    let always = format!("{DELETED_LOG}=info");
    let asked = env.unwrap_or("info");
    tracing_subscriber::EnvFilter::try_new(format!("{asked},{always}"))
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(format!("info,{always}")))
}

/// A kind of security event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    /// A login that failed a signature check, came from a revoked device or
    /// lacked the ML-DSA-87 certificate.
    LoginRefused,
    /// An item turned down by an account's ceilings (storage, items, day).
    QuotaExceeded,
    /// A connection the server closed because the client sent something it
    /// should not (a malformed frame, too many mistakes) or because a message
    /// cost more than the work limit.
    ClosedByError,
    /// A connection, link lookup or new account stopped by the per-address
    /// limits.
    RateLimited,
}

impl Event {
    /// Every kind, in the order the metrics page lists them.
    pub(crate) const ALL: [Event; 4] = [
        Event::LoginRefused,
        Event::QuotaExceeded,
        Event::ClosedByError,
        Event::RateLimited,
    ];

    /// The kind's name on the metrics page and in an alert.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Event::LoginRefused => "login_refused",
            Event::QuotaExceeded => "quota_exceeded",
            Event::ClosedByError => "closed_by_error",
            Event::RateLimited => "rate_limited",
        }
    }

    /// The kind's place in [`Event::ALL`], and in the counters.
    fn index(self) -> usize {
        self as usize
    }
}

/// When the server raises an alert: a ceiling per kind of event, each a
/// number of events inside a window ([`Rate`], as the per-address limits),
/// and how long one kind stays quiet after an alert.
///
/// The defaults are code, like the per-address limits: room for a campus of
/// honest devices making the odd mistake, and an alert well before a probe
/// gets far.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AlertRules {
    /// Refused logins, from every address together.
    pub login_refused: Rate,
    /// Items turned down by ceilings, from every account together.
    pub quota_exceeded: Rate,
    /// Connections closed by an error.
    pub closed_by_error: Rate,
    /// Requests stopped by the per-address limits.
    pub rate_limited: Rate,
    /// After an alert, the same kind raises no new one for this long (the
    /// events are still counted and logged).
    pub quiet: Duration,
}

impl Default for AlertRules {
    fn default() -> Self {
        Self {
            login_refused: Rate::per_minutes(20, 5),
            quota_exceeded: Rate::per_minutes(30, 10),
            closed_by_error: Rate::per_minutes(50, 5),
            rate_limited: Rate::per_minutes(50, 5),
            quiet: Duration::from_secs(60 * 60),
        }
    }
}

impl AlertRules {
    /// The ceiling for one kind.
    fn rate(&self, event: Event) -> Rate {
        match event {
            Event::LoginRefused => self.login_refused,
            Event::QuotaExceeded => self.quota_exceeded,
            Event::ClosedByError => self.closed_by_error,
            Event::RateLimited => self.rate_limited,
        }
    }
}

/// One kind's count inside its current window, and when it last alerted.
#[derive(Clone, Copy, Default)]
struct Tally {
    /// When the current window began; `None` before the first event.
    start: Option<Instant>,
    count: u32,
    last_alert: Option<Instant>,
}

/// The counters of the security events (see the module's notes).
pub(crate) struct Watch {
    rules: AlertRules,
    /// Every event since the server started, per kind.
    totals: [AtomicU64; 4],
    /// Every alert since the server started, per kind.
    alerts: [AtomicU64; 4],
    tallies: Mutex<[Tally; 4]>,
}

impl Watch {
    /// A watch with these rules and nothing counted yet.
    pub(crate) fn new(rules: AlertRules) -> Self {
        Self {
            rules,
            totals: Default::default(),
            alerts: Default::default(),
            tallies: Mutex::new([Tally::default(); 4]),
        }
    }

    /// Counts one event, and raises an alert when its kind passes its
    /// ceiling (see [`Watch::record_at`]). The caller has already written
    /// the event to the security log, with what it knows of it.
    pub(crate) fn record(&self, event: Event) {
        self.record_at(event, Instant::now());
    }

    /// [`Watch::record`] at the instant `now`; true when it raised an alert.
    /// The window is fixed, as in the per-address limits: it starts at the
    /// first event after the last one ended. An alert is raised when the
    /// count in the window reaches the ceiling and the kind's quiet time
    /// since its last alert has passed; the alert line is written after the
    /// counters are let go.
    fn record_at(&self, event: Event, now: Instant) -> bool {
        let i = event.index();
        self.totals[i].fetch_add(1, Ordering::Relaxed);
        let rate = self.rules.rate(event);
        let count = {
            let mut tallies = self
                .tallies
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let t = &mut tallies[i];
            if t.start.is_none_or(|s| now.duration_since(s) >= rate.window) {
                t.start = Some(now);
                t.count = 0;
            }
            t.count = t.count.saturating_add(1);
            let quiet = t
                .last_alert
                .is_none_or(|a| now.duration_since(a) >= self.rules.quiet);
            if t.count < rate.max || !quiet {
                return false;
            }
            t.last_alert = Some(now);
            t.count
        };
        self.alerts[i].fetch_add(1, Ordering::Relaxed);
        tracing::error!(
            target: ALERT,
            event = event.name(),
            count,
            window_secs = rate.window.as_secs(),
            quiet_secs = self.rules.quiet.as_secs(),
            "security alert: a burst of one kind of event; see docs/ROTEIRO-DE-INCIDENTE.md"
        );
        true
    }

    /// The totals in the Prometheus text format, for the internal metrics
    /// page: every event and every alert since the server started, per kind.
    /// Nothing in it names an account, a document or an address.
    pub(crate) fn metrics(&self) -> String {
        let mut out = String::new();
        for (name, help, counters) in [
            (
                "qn_security_events_total",
                "Security events since the server started.",
                &self.totals,
            ),
            (
                "qn_security_alerts_total",
                "Security alerts raised since the server started.",
                &self.alerts,
            ),
        ] {
            let _ = writeln!(out, "# HELP {name} {help}");
            let _ = writeln!(out, "# TYPE {name} counter");
            for event in Event::ALL {
                let n = counters[event.index()].load(Ordering::Relaxed);
                let _ = writeln!(out, "{name}{{kind=\"{}\"}} {n}", event.name());
            }
        }
        out
    }

    /// Every event of one kind since the server started.
    #[cfg(test)]
    fn total(&self, event: Event) -> u64 {
        self.totals[event.index()].load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a log with filter `env` writes of a deleted-account line, a
    /// plain security line and a warning: the lines, as text.
    fn logged_with(env: Option<&str>) -> String {
        use std::sync::Arc;
        /// A writer into a shared buffer, one per line written.
        struct Sink(Arc<Mutex<Vec<u8>>>);
        impl std::io::Write for Sink {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                self.0
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .extend_from_slice(b);
                Ok(b.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let buf = Arc::new(Mutex::new(Vec::new()));
        let out = buf.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_env_filter(log_filter(env))
            .with_writer(move || Sink(out.clone()))
            .with_ansi(false)
            .finish();
        tracing::subscriber::with_default(subscriber, || {
            tracing::info!(target: DELETED_LOG, event = "account_deleted", "deleted line");
            tracing::info!(target: LOG, "plain line");
            tracing::warn!(target: LOG, "loud line");
        });
        let text = buf.lock().unwrap().clone();
        String::from_utf8(text).unwrap()
    }

    #[test]
    fn the_deleted_account_line_survives_a_quiet_log() {
        for env in [None, Some("info"), Some("not a filter =="), Some("debug")] {
            let got = logged_with(env);
            for line in ["deleted line", "plain line", "loud line"] {
                assert!(got.contains(line), "{env:?}: {line} missing in {got}");
            }
        }
        let quiet = logged_with(Some("warn"));
        assert!(quiet.contains("deleted line"), "{quiet}");
        assert!(quiet.contains("account_deleted"), "{quiet}");
        assert!(quiet.contains("loud line"), "{quiet}");
        assert!(!quiet.contains("plain line"), "{quiet}");
        let off = logged_with(Some("qn_security=off"));
        assert!(off.contains("deleted line"), "{off}");
        assert!(!off.contains("loud line"), "{off}");
    }

    /// Small rules, so the tests count to a few: three events a minute, an
    /// hour of quiet.
    fn rules() -> AlertRules {
        let three = Rate::per_minute(3);
        AlertRules {
            login_refused: three,
            quota_exceeded: three,
            closed_by_error: three,
            rate_limited: three,
            quiet: Duration::from_secs(60 * 60),
        }
    }

    #[test]
    fn an_alert_is_raised_when_the_window_reaches_the_ceiling() {
        let w = Watch::new(rules());
        let t0 = Instant::now();
        assert!(!w.record_at(Event::LoginRefused, t0));
        assert!(!w.record_at(Event::LoginRefused, t0 + Duration::from_secs(10)));
        assert!(w.record_at(Event::LoginRefused, t0 + Duration::from_secs(20)));
        assert_eq!(w.total(Event::LoginRefused), 3);
        // Other kinds count on their own.
        assert!(!w.record_at(Event::QuotaExceeded, t0 + Duration::from_secs(20)));
    }

    #[test]
    fn events_spread_over_ended_windows_raise_nothing() {
        let w = Watch::new(rules());
        let t0 = Instant::now();
        for minute in 0..10 {
            let at = t0 + Duration::from_secs(minute * 61);
            assert!(!w.record_at(Event::ClosedByError, at));
            assert!(!w.record_at(Event::ClosedByError, at + Duration::from_secs(1)));
        }
        assert_eq!(w.total(Event::ClosedByError), 20);
    }

    #[test]
    fn after_an_alert_the_kind_stays_quiet_for_its_quiet_time() {
        let w = Watch::new(rules());
        let t0 = Instant::now();
        let burst = |from: Instant| {
            (0..3)
                .map(|s| w.record_at(Event::RateLimited, from + Duration::from_secs(s)))
                .filter(|&alerted| alerted)
                .count()
        };
        assert_eq!(burst(t0), 1);
        // A new burst ten minutes later: counted, no new alert.
        assert_eq!(burst(t0 + Duration::from_secs(600)), 0);
        // Once the hour has passed, the next burst alerts again.
        assert_eq!(burst(t0 + Duration::from_secs(3700)), 1);
        assert_eq!(w.total(Event::RateLimited), 9);
        assert!(
            w.metrics()
                .contains("qn_security_alerts_total{kind=\"rate_limited\"} 2")
        );
    }

    #[test]
    fn the_metrics_list_every_kind_and_name_nothing_else() {
        let w = Watch::new(rules());
        w.record(Event::QuotaExceeded);
        let page = w.metrics();
        for event in Event::ALL {
            assert!(page.contains(&format!(
                "qn_security_events_total{{kind=\"{}\"}}",
                event.name()
            )));
            assert!(page.contains(&format!(
                "qn_security_alerts_total{{kind=\"{}\"}} 0",
                event.name()
            )));
        }
        assert!(page.contains("qn_security_events_total{kind=\"quota_exceeded\"} 1"));
        // Two families of four kinds, each with its HELP and TYPE lines.
        assert_eq!(page.lines().count(), 2 * (2 + 4));
    }
}
