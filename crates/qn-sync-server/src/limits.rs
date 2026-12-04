//! Anti-automation: per-IP ceilings on what costs the server work or
//! creates state.
//!
//! The login itself cannot be guessed (it is a signature over a fresh
//! nonce), so these limits are not about passwords. They stop one address
//! from opening connections in a loop, from trying forged logins forever
//! and from minting accounts in bulk. Same idea as the `ACCOUNT_RATE_LIMITS`
//! of MedGap and Vaga Zero: a count per key inside a time window.
//!
//! The counters live in memory, in the one server process a database has
//! (see `PgRepo::claim_sole_writer`). Servers kept apart, each with its own
//! database, count on their own; put the edge (Cloudflare, the proxy) in
//! front for the global view.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A ceiling: at most `max` events per `window`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rate {
    pub max: u32,
    pub window: Duration,
}

impl Rate {
    /// At most `max` events a minute.
    pub const fn per_minute(max: u32) -> Self {
        Self {
            max,
            window: Duration::from_secs(60),
        }
    }

    /// At most `max` events in each window of `minutes` minutes.
    pub const fn per_minutes(max: u32, minutes: u64) -> Self {
        Self {
            max,
            window: Duration::from_secs(minutes * 60),
        }
    }
}

/// The ceilings the server enforces. The defaults leave room for a whole
/// office or campus behind one NAT, and they are code, not environment:
/// a typo in a deploy cannot switch them off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// WebSocket handshakes per address.
    pub connections: Rate,
    /// Logins that fail the signature check, per address. Past it, the
    /// address cannot open new connections until the window ends.
    pub failed_logins: Rate,
    /// New accounts per address.
    pub new_accounts: Rate,
    /// Link lookups (`FetchHeader`) per address, across connections.
    pub header_fetches: Rate,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            connections: Rate::per_minute(120),
            failed_logins: Rate::per_minutes(10, 15),
            new_accounts: Rate::per_minutes(20, 60),
            header_fetches: Rate::per_minutes(30, 15),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Scope {
    Connection,
    FailedLogin,
    NewAccount,
    HeaderFetch,
}

struct Window {
    start: Instant,
    count: u32,
}

/// Past this many live counters, ended windows get swept out.
const SWEEP_AT: usize = 100_000;
/// At most one sweep per this long, so a flood of addresses cannot make
/// every handshake walk the whole map while holding the lock.
const SWEEP_EVERY: Duration = Duration::from_secs(10);

#[derive(Default)]
struct Counters {
    map: HashMap<(Scope, IpAddr), Window>,
    last_sweep: Option<Instant>,
}

/// Fixed-window counters keyed by (scope, address).
pub(crate) struct Limiter {
    limits: Limits,
    windows: Mutex<Counters>,
}

impl Limiter {
    /// A limiter with these limits and no events counted yet.
    pub(crate) fn new(limits: Limits) -> Self {
        Self {
            limits,
            windows: Mutex::new(Counters::default()),
        }
    }

    /// The limit for one scope.
    fn rate(&self, scope: Scope) -> Rate {
        match scope {
            Scope::Connection => self.limits.connections,
            Scope::FailedLogin => self.limits.failed_logins,
            Scope::NewAccount => self.limits.new_accounts,
            Scope::HeaderFetch => self.limits.header_fetches,
        }
    }

    /// Counts one event; false when it goes over the ceiling (the event
    /// should be refused). Refused events are counted too, so hammering
    /// does not reopen the door early.
    pub(crate) fn hit(&self, scope: Scope, ip: IpAddr) -> bool {
        self.hit_at(scope, ip, Instant::now())
    }

    /// True while the address is over the ceiling, without counting.
    pub(crate) fn blocked(&self, scope: Scope, ip: IpAddr) -> bool {
        let rate = self.rate(scope);
        let now = Instant::now();
        let counters = self
            .windows
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        counters
            .map
            .get(&(scope, ip))
            .is_some_and(|w| now.duration_since(w.start) < rate.window && w.count >= rate.max)
    }

    /// [`Limiter::hit`] at the instant `now`. Once many addresses are counted, ended
    /// windows are swept out, at most once every `SWEEP_EVERY`.
    fn hit_at(&self, scope: Scope, ip: IpAddr, now: Instant) -> bool {
        let rate = self.rate(scope);
        let mut guard = self
            .windows
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let counters = &mut *guard;
        let due = counters
            .last_sweep
            .is_none_or(|t| now.duration_since(t) >= SWEEP_EVERY);
        if counters.map.len() > SWEEP_AT && due {
            // Many addresses: drop the windows that already ended.
            counters
                .map
                .retain(|(s, _), w| now.duration_since(w.start) < self.rate(*s).window);
            counters.last_sweep = Some(now);
        }
        let w = counters.map.entry((scope, ip)).or_insert(Window {
            start: now,
            count: 0,
        });
        if now.duration_since(w.start) >= rate.window {
            w.start = now;
            w.count = 0;
        }
        w.count = w.count.saturating_add(1);
        w.count <= rate.max
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_per_address_and_resets_after_the_window() {
        let l = Limiter::new(Limits {
            connections: Rate::per_minute(2),
            ..Limits::default()
        });
        let a: IpAddr = "10.0.0.1".parse().unwrap();
        let b: IpAddr = "10.0.0.2".parse().unwrap();
        let t0 = Instant::now();
        assert!(l.hit_at(Scope::Connection, a, t0));
        assert!(l.hit_at(Scope::Connection, a, t0));
        assert!(!l.hit_at(Scope::Connection, a, t0), "third in the minute");
        assert!(l.hit_at(Scope::Connection, b, t0), "another address");
        assert!(
            l.hit_at(Scope::Connection, a, t0 + Duration::from_secs(61)),
            "new window"
        );
    }

    #[test]
    fn scopes_do_not_share_a_counter() {
        let l = Limiter::new(Limits {
            failed_logins: Rate::per_minute(1),
            ..Limits::default()
        });
        let a: IpAddr = "10.0.0.1".parse().unwrap();
        assert!(l.hit(Scope::FailedLogin, a));
        assert!(!l.blocked(Scope::Connection, a));
        assert!(l.blocked(Scope::FailedLogin, a));
    }

    #[test]
    fn a_flood_of_addresses_is_swept_at_most_once_per_interval() {
        let l = Limiter::new(Limits::default());
        let t0 = Instant::now();
        let addr = |i: u32| IpAddr::from(std::net::Ipv6Addr::from(u128::from(i)));
        for i in 0..=SWEEP_AT as u32 {
            l.hit_at(Scope::Connection, addr(i), t0);
        }
        let last_sweep = || l.windows.lock().unwrap().last_sweep;
        l.hit_at(Scope::Connection, addr(0), t0 + Duration::from_secs(1));
        assert_eq!(last_sweep(), Some(t0 + Duration::from_secs(1)));
        // Still flooded a second later: no second walk of the map yet.
        l.hit_at(Scope::Connection, addr(0), t0 + Duration::from_secs(2));
        assert_eq!(last_sweep(), Some(t0 + Duration::from_secs(1)));
        // Once the windows end and the interval passes, they are dropped.
        let later = t0 + Duration::from_secs(120);
        l.hit_at(Scope::Connection, addr(0), later);
        assert_eq!(last_sweep(), Some(later));
        assert!(l.windows.lock().unwrap().map.len() < 10);
    }
}
