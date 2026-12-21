//! The system's own notices (phase 13, deliverable 3b;
//! `docs/PLANEJADOR.md`, section 12): task reminders, and the end of a
//! Pomodoro phase when the window is not in focus.
//!
//! A thread of its own looks about every 15 seconds (sooner when a moment
//! is closer) and asks the vault which reminders fell since the last look.
//! The vault keeps that mark, so nothing is shown twice and nothing past is
//! poured out. The thread needs the window's time zone and language, which
//! the window reports when it opens, every minute and when the person comes
//! back to it; until then nothing fires.
//!
//! While the vault is closed (by hand or after a time without use) the
//! thread cannot read the tasks. So as the vault locks, it keeps the times
//! of the reminders still ahead and of the Pomodoro's end, times only,
//! never a title; at each of those times it shows a notice that hides
//! everything ("open the vault to see"). The vault's own look, once it is
//! open again, fires those reminders with their text as usual.
//!
//! Like the rest of the backend this has no Tauri types: the app hands in
//! a sink that shows a notice and a probe that says whether the window is
//! in focus, so tests use fakes. The texts are written here, in the four
//! languages of the window, because the window may be closed or hidden.
//!
//! Analogy: a night porter with a list. Every few minutes he checks the
//! clock against the list and knocks only for what came due since his last
//! round; he never knocks twice for the same line.

use std::sync::{Arc, MutexGuard, PoisonError};
use std::time::Duration;

use qn_core::planner::pomodoro::Phase;
use qn_core::planner::{Date, Lang};
use qn_core::{DueReminder, PomodoroView, ReminderPrefs, now_ms};

use crate::backend::{Backend, CmdResult};
use crate::msg::Msg;

/// The longest the thread sleeps between looks.
const ROUND: Duration = Duration::from_secs(15);
/// The shortest, so a moment just past never spins the thread.
const SHORTEST: Duration = Duration::from_millis(500);
/// Past this many reminders at once (after the app was closed a while),
/// they become one notice.
const MAX_SEPARATE: usize = 3;
/// Longest task title shown in a notice, in characters.
const MAX_TITLE: usize = 120;

/// One notice for the system to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub title: String,
    pub body: String,
}

/// Shows a notice; an error says why the system did not.
type Sink = dyn Fn(&Notice) -> Result<(), String> + Send + Sync;
/// Whether the app's window is in focus.
type Focus = dyn Fn() -> bool + Send + Sync;
/// Tells the window that the thread closed a Pomodoro phase.
type Settled = dyn Fn(&PomodoroView) + Send + Sync;

/// What the notices need from the app and the window.
#[derive(Default)]
pub struct NoticeState {
    /// The window's time zone (minutes east of UTC) and language.
    zone: Option<(i32, Lang)>,
    sink: Option<Arc<Sink>>,
    focused: Option<Arc<Focus>>,
    settled: Option<Arc<Settled>>,
    /// Whether the thread was started.
    worker: bool,
    /// What still has a moment while the vault is closed; None while it is
    /// open.
    closed: Option<ClosedWatch>,
    /// The end of the Pomodoro phase already told while the vault was
    /// closed (the system took the notice), so whatever closes that phase
    /// once the vault is open again does not tell it a second time.
    told_end: Option<i64>,
}

/// The moments kept while the vault is closed: times only, so a notice
/// can say that something is due without the vault's contents.
#[derive(Debug)]
struct ClosedWatch {
    /// Reminder moments still to tell, in milliseconds since 1970, sorted,
    /// one per reminder (two reminders at one moment are there twice).
    reminders: Vec<i64>,
    /// The Pomodoro phase running when the vault closed and its end.
    pomodoro: Option<(Phase, i64)>,
}

/// The phrases of a notice, one per kind.
#[derive(Clone, Copy)]
enum Phrase {
    Today,
    Tomorrow,
    Yesterday,
    /// The title of a notice that hides the task.
    Private,
    /// The body of a grouped notice that hides the tasks.
    OpenApp,
    /// The body of a reminder told while the vault is closed.
    OpenVault,
    FocusDone,
    FocusDoneBody,
    ShortDone,
    LongDone,
    BreakDoneBody,
    TestTitle,
    TestBody,
}

/// A phrase in the window's language.
fn phrase(lang: Lang, p: Phrase) -> &'static str {
    use Lang::*;
    use Phrase::*;
    match (lang, p) {
        (Pt, Today) => "Hoje",
        (En, Today) => "Today",
        (Es, Today) => "Hoy",
        (Zh, Today) => "今天",
        (Pt, Tomorrow) => "Amanhã",
        (En, Tomorrow) => "Tomorrow",
        (Es, Tomorrow) => "Mañana",
        (Zh, Tomorrow) => "明天",
        (Pt, Yesterday) => "Ontem",
        (En, Yesterday) => "Yesterday",
        (Es, Yesterday) => "Ayer",
        (Zh, Yesterday) => "昨天",
        (Pt, Private) => "Lembrete do Quark Notes",
        (En, Private) => "Quark Notes reminder",
        (Es, Private) => "Recordatorio de Quark Notes",
        (Zh, Private) => "Quark Notes 提醒",
        (Pt, OpenApp) => "Abra o Quark Notes para ver.",
        (En, OpenApp) => "Open Quark Notes to see them.",
        (Es, OpenApp) => "Abre Quark Notes para verlos.",
        (Zh, OpenApp) => "打开 Quark Notes 查看。",
        (Pt, OpenVault) => "Abra o cofre do Quark Notes para ver.",
        (En, OpenVault) => "Unlock your Quark Notes vault to see.",
        (Es, OpenVault) => "Abre la bóveda de Quark Notes para ver.",
        (Zh, OpenVault) => "解锁 Quark Notes 保险库即可查看。",
        (Pt, FocusDone) => "Foco concluído",
        (En, FocusDone) => "Focus done",
        (Es, FocusDone) => "Enfoque terminado",
        (Zh, FocusDone) => "专注完成",
        (Pt, FocusDoneBody) => "Hora de uma pausa.",
        (En, FocusDoneBody) => "Time for a break.",
        (Es, FocusDoneBody) => "Hora de una pausa.",
        (Zh, FocusDoneBody) => "休息一下吧。",
        (Pt, ShortDone) => "Pausa curta concluída",
        (En, ShortDone) => "Short break over",
        (Es, ShortDone) => "Pausa corta terminada",
        (Zh, ShortDone) => "短休息结束",
        (Pt, LongDone) => "Pausa longa concluída",
        (En, LongDone) => "Long break over",
        (Es, LongDone) => "Pausa larga terminada",
        (Zh, LongDone) => "长休息结束",
        (Pt, BreakDoneBody) => "Pronto para focar?",
        (En, BreakDoneBody) => "Ready to focus?",
        (Es, BreakDoneBody) => "¿Listo para enfocar?",
        (Zh, BreakDoneBody) => "准备好专注了吗？",
        (Pt, TestTitle) => "Avisos do Quark Notes",
        (En, TestTitle) => "Quark Notes notices",
        (Es, TestTitle) => "Avisos de Quark Notes",
        (Zh, TestTitle) => "Quark Notes 通知",
        (Pt, TestBody) => "É assim que um lembrete vai aparecer.",
        (En, TestBody) => "This is how a reminder will look.",
        (Es, TestBody) => "Así se verá un recordatorio.",
        (Zh, TestBody) => "提醒会像这样显示。",
    }
}

/// "{n} reminders", in the window's language.
fn count_title(lang: Lang, n: usize) -> String {
    match lang {
        Lang::Pt => format!("{n} lembretes"),
        Lang::En => format!("{n} reminders"),
        Lang::Es => format!("{n} recordatorios"),
        Lang::Zh => format!("{n} 条提醒"),
    }
}

/// "and {n} more", in the window's language.
fn and_more(lang: Lang, n: usize) -> String {
    match lang {
        Lang::Pt => format!("e mais {n}"),
        Lang::En => format!("and {n} more"),
        Lang::Es => format!("y {n} más"),
        Lang::Zh => format!("还有 {n} 条"),
    }
}

/// A day as a notice names it: today, tomorrow, yesterday, or its day and
/// month in the order of the language.
fn day_word(lang: Lang, day: Date, today: Date) -> String {
    match today.days_until(day) {
        0 => phrase(lang, Phrase::Today).to_owned(),
        1 => phrase(lang, Phrase::Tomorrow).to_owned(),
        -1 => phrase(lang, Phrase::Yesterday).to_owned(),
        _ => {
            let (_, m, d) = day.ymd();
            match lang {
                Lang::En => format!("{m:02}/{d:02}"),
                Lang::Zh => format!("{m}月{d}日"),
                Lang::Pt | Lang::Es => format!("{d:02}/{m:02}"),
            }
        }
    }
}

/// A title cut to [`MAX_TITLE`] characters.
fn short(title: &str) -> String {
    if title.chars().count() <= MAX_TITLE {
        return title.to_owned();
    }
    let mut cut: String = title.chars().take(MAX_TITLE - 1).collect();
    cut.push('…');
    cut
}

/// The notices for the reminders that fell, in order. Up to
/// [`MAX_SEPARATE`] get one each; more become one notice with the count and
/// the first titles. `private` hides titles and projects, keeping the day
/// and the time.
pub fn compose(due: &[DueReminder], today: Date, lang: Lang, private: bool) -> Vec<Notice> {
    if due.len() > MAX_SEPARATE {
        let body = if private {
            phrase(lang, Phrase::OpenApp).to_owned()
        } else {
            let first: Vec<String> = due
                .iter()
                .take(MAX_SEPARATE)
                .map(|r| short(&r.title))
                .collect();
            format!(
                "{}, {}",
                first.join(", "),
                and_more(lang, due.len() - MAX_SEPARATE)
            )
        };
        return vec![Notice {
            title: count_title(lang, due.len()),
            body,
        }];
    }
    due.iter()
        .map(|r| {
            let mut parts = vec![day_word(lang, r.due, today)];
            if let Some(at) = r.at {
                parts.push(at.to_string());
            }
            if !private && let Some(project) = &r.project {
                parts.push(format!("#{project}"));
            }
            Notice {
                title: if private {
                    phrase(lang, Phrase::Private).to_owned()
                } else {
                    short(&r.title)
                },
                body: parts.join(" · "),
            }
        })
        .collect()
}

/// The notice for a Pomodoro phase that ended.
fn phase_notice(lang: Lang, phase: Phase) -> Notice {
    let (title, body) = match phase {
        Phase::Focus => (Phrase::FocusDone, Phrase::FocusDoneBody),
        Phase::Short => (Phrase::ShortDone, Phrase::BreakDoneBody),
        Phase::Long => (Phrase::LongDone, Phrase::BreakDoneBody),
    };
    Notice {
        title: phrase(lang, title).to_owned(),
        body: phrase(lang, body).to_owned(),
    }
}

/// The notice for `n` reminders told while the vault is closed: no title,
/// no day, no project.
fn closed_notice(lang: Lang, n: usize) -> Notice {
    Notice {
        title: if n == 1 {
            phrase(lang, Phrase::Private).to_owned()
        } else {
            count_title(lang, n)
        },
        body: phrase(lang, Phrase::OpenVault).to_owned(),
    }
}

/// How long to sleep until `next`, within [`SHORTEST`]..[`ROUND`].
fn sleep_until(next: Option<i64>, now: i64) -> Duration {
    next.map_or(ROUND, |n| {
        Duration::from_millis(u64::try_from(n.saturating_sub(now)).unwrap_or(0))
            .clamp(SHORTEST, ROUND)
    })
}

impl Backend {
    /// The notices' state, behind its lock; a panic elsewhere never poisons it.
    fn notice_state(&self) -> MutexGuard<'_, NoticeState> {
        self.notices.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Hands in how to show a notice, how to tell whether the window is in
    /// focus, and how to tell the window that the thread closed a Pomodoro
    /// phase.
    pub fn set_notice_sink(
        &self,
        sink: impl Fn(&Notice) -> Result<(), String> + Send + Sync + 'static,
        focused: impl Fn() -> bool + Send + Sync + 'static,
        settled: impl Fn(&PomodoroView) + Send + Sync + 'static,
    ) {
        let mut st = self.notice_state();
        st.sink = Some(Arc::new(sink));
        st.focused = Some(Arc::new(focused));
        st.settled = Some(Arc::new(settled));
    }

    /// The window's time zone (minutes east of UTC) and language, which the
    /// notices use from now on.
    pub fn notices_zone(&self, offset_min: i32, lang: &str) {
        self.notice_state().zone = Some((offset_min, Lang::from_tag(lang)));
    }

    /// The window's time zone (minutes east of UTC) and language; before
    /// the window has said them, UTC and Portuguese.
    pub(crate) fn notice_zone(&self) -> (i32, Lang) {
        self.notice_state().zone.unwrap_or((0, Lang::Pt))
    }

    /// This device's choices for the notices.
    pub fn notices_prefs(&self) -> CmdResult<ReminderPrefs> {
        self.with(|ws| ws.reminder_prefs())
    }

    /// Keeps this device's choices for the notices.
    pub fn notices_set_prefs(&self, prefs: ReminderPrefs) -> CmdResult<()> {
        self.with(|ws| ws.set_reminder_prefs(prefs))
    }

    /// Shows a sample notice, so the person sees how one looks. When nothing
    /// shows, the system's notification permission for the app is the place
    /// to look. Fails when the system refused.
    pub fn notices_test(&self) -> CmdResult<()> {
        let lang = self.notice_zone().1;
        self.show(&Notice {
            title: phrase(lang, Phrase::TestTitle).to_owned(),
            body: phrase(lang, Phrase::TestBody).to_owned(),
        })
        .map_err(|e| Msg::new("notice_failed").with("detail", e))
    }

    /// Shows one notice through the app's sink, outside the lock.
    pub(crate) fn show(&self, notice: &Notice) -> Result<(), String> {
        let sink = self.notice_state().sink.clone();
        match sink {
            Some(sink) => sink(notice),
            None => Err("no notices in this build".into()),
        }
    }

    /// Whether the window is in focus; without a probe, as if it were (the
    /// window then tells the person itself).
    pub(crate) fn window_focused(&self) -> bool {
        let focused = self.notice_state().focused.clone();
        focused.is_none_or(|f| f())
    }

    /// Called with every Pomodoro view: a phase that ended in that very
    /// call shows a system notice when the window is not in focus and the
    /// notices are on. In focus, the tab's own notice and sound do it.
    pub(crate) fn after_pomodoro(&self, view: &PomodoroView) {
        let Some(phase) = view.finished else { return };
        if self.window_focused() || !self.notices_prefs().is_ok_and(|p| p.on) {
            return;
        }
        let lang = self.notice_zone().1;
        // A notice the system refuses is not worth failing the clock for.
        let _ = self.show(&phase_notice(lang, phase));
    }

    /// Called as the vault locks, with the vault still in hand: keeps the
    /// moments of the reminders still to fire and of the Pomodoro's end, so
    /// a closed vault still tells that something is due. Keeps no
    /// reminders before the window has said its time zone (a reminder's
    /// moment is a time of day there, and the open vault shows none
    /// before that either), nor when the vault cannot be read; the
    /// Pomodoro's end is a moment on the clock and is kept all the same.
    /// The lock order is the vault's, then the notices'.
    pub(crate) fn notices_closing(&self, ws: &mut qn_core::Workspace) {
        let zone = self.notice_state().zone;
        let now = now_ms();
        let reminders = zone
            .and_then(|(offset, _)| ws.reminders_pending(now, offset).ok())
            .unwrap_or_default();
        let on = ws.reminder_prefs().is_ok_and(|p| p.on);
        let pomodoro = if on {
            ws.pomodoro_end().ok().flatten()
        } else {
            None
        };
        self.notice_state().closed = Some(ClosedWatch {
            reminders,
            pomodoro,
        });
    }

    /// Called once the vault is erased ("Apagar a conta"): the reminders
    /// and Pomodoro end it kept as it closed are dropped, so nothing of a
    /// deleted vault is told later.
    pub(crate) fn notices_erased(&self) {
        self.notice_state().closed = None;
    }

    /// Called as the vault opens: what the closed vault kept is dropped,
    /// since the vault's own look takes over.
    pub(crate) fn notices_opened(&self) {
        self.notice_state().closed = None;
    }

    /// One round while the vault is closed: tells the reminders whose
    /// moment came, all in one notice, and the Pomodoro's end, whatever the
    /// window's focus (the tab is not on screen). Returns the next moment
    /// still kept.
    fn closed_round(&self, now: i64) -> Option<i64> {
        let (lang, count, phase, next) = {
            let mut st = self.notice_state();
            let lang = st.zone.map_or(Lang::Pt, |(_, l)| l);
            let watch = st.closed.as_mut()?;
            let count = watch.reminders.partition_point(|m| *m <= now);
            watch.reminders.drain(..count);
            let ended = watch.pomodoro.filter(|(_, end)| *end <= now);
            if ended.is_some() {
                watch.pomodoro = None;
            }
            let next = [
                watch.reminders.first().copied(),
                watch.pomodoro.map(|(_, end)| end),
            ]
            .into_iter()
            .flatten()
            .min();
            (lang, count, ended, next)
        };
        // Shown outside the lock: the sink takes its own.
        if count > 0 {
            let _ = self.show(&closed_notice(lang, count));
        }
        // Marked as told only once the system took the notice: one it
        // refused is still told when the open vault closes the phase.
        if let Some((phase, end)) = phase
            && self.show(&phase_notice(lang, phase)).is_ok()
        {
            self.notice_state().told_end = Some(end);
        }
        next
    }

    /// Whether the Pomodoro phase in the vault is the one whose end was
    /// already told while the vault was closed.
    pub fn pomodoro_end_told(&self) -> bool {
        let Some(told) = self.notice_state().told_end else {
            return false;
        };
        matches!(self.with(|ws| ws.pomodoro_end()), Ok(Some((_, end))) if end == told)
    }

    /// One round: shows the reminders that fell since the last look and,
    /// with the window out of focus, closes a Pomodoro phase that ended
    /// (which shows its notice through [`Self::after_pomodoro`]). Returns
    /// how long to sleep before the next round. While the vault is locked
    /// it tells only the moments kept as it closed (see
    /// [`Self::notices_closing`]). Does nothing before the window has said
    /// its time zone.
    pub fn notices_round(&self, now: i64) -> Duration {
        let Some((offset, lang)) = self.notice_state().zone else {
            return ROUND;
        };
        if !self.vault_open.load(std::sync::atomic::Ordering::SeqCst) {
            return sleep_until(self.closed_round(now), now);
        }
        // Read and shown under the vault's lock, in one step: locking the
        // vault or changing the private choice waits for these notices, so
        // a title never shows once the vault is locked, and the batch is
        // written with the choice read in the same look.
        let looked = self.with(|ws| {
            let look = ws.reminders_due(now, offset)?;
            let today = Date::local(now, offset);
            for notice in compose(&look.due, today, lang, look.prefs.private) {
                let _ = self.show(&notice);
            }
            Ok(look.next_ms)
        });
        // Locked or unreadable: nothing to show this round.
        let mut next = looked.unwrap_or(None);
        if let Ok(Some((_, end))) = self.with(|ws| ws.pomodoro_end()) {
            if end > now {
                next = Some(next.map_or(end, |n| n.min(end)));
            } else if !self.window_focused() {
                // The window's own timer may be slowed while it is hidden.
                // The window is told, so its task list shows the focus just
                // recorded without closing the phase a second time. A phase
                // whose end was already told while the vault was closed is
                // closed without a second notice (see `settle`).
                if let Ok(view) = self.pomodoro(offset)
                    && view.finished.is_some()
                {
                    let settled = self.notice_state().settled.clone();
                    if let Some(settled) = settled {
                        settled(&view);
                    }
                }
            } else {
                // In focus, the window closes it; look again shortly in case
                // the person leaves the window first.
                next = Some(now + 1000);
            }
        }
        sleep_until(next, now)
    }

    /// Starts the notices' thread once, for the life of the app.
    pub fn start_notices(self: &Arc<Self>) {
        {
            let mut st = self.notice_state();
            if st.worker {
                return;
            }
            st.worker = true;
        }
        let b = Arc::clone(self);
        std::thread::Builder::new()
            .name("avisos".into())
            .spawn(move || {
                loop {
                    let wait = b.notices_round(now_ms());
                    std::thread::sleep(wait);
                }
            })
            .expect("start the notices thread");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qn_core::planner::Time;

    fn d(y: i32, m: u32, day: u32) -> Date {
        Date::from_ymd(y, m, day).unwrap()
    }

    fn due(title: &str, day: Date, at: Option<Time>, project: Option<&str>) -> DueReminder {
        DueReminder {
            task: title.into(),
            title: title.into(),
            project: project.map(Into::into),
            due: day,
            at,
            moment_ms: 0,
        }
    }

    #[test]
    fn a_notice_names_the_task_its_day_time_and_project() {
        let today = d(2026, 12, 11);
        let at = Time::from_hm(15, 0);
        let one = [due("Reunião", today, at, Some("Tese"))];
        assert_eq!(
            compose(&one, today, Lang::Pt, false),
            vec![Notice {
                title: "Reunião".into(),
                body: "Hoje · 15:00 · #Tese".into()
            }]
        );
        // Hidden: no title, no project; the day and time stay.
        assert_eq!(
            compose(&one, today, Lang::En, true),
            vec![Notice {
                title: "Quark Notes reminder".into(),
                body: "Today · 15:00".into()
            }]
        );
        let later = [due("Prova", d(2026, 12, 25), None, None)];
        assert_eq!(compose(&later, today, Lang::Pt, false)[0].body, "25/12");
        assert_eq!(compose(&later, today, Lang::En, false)[0].body, "12/25");
        assert_eq!(compose(&later, today, Lang::Zh, false)[0].body, "12月25日");
        let near = [
            due("A", d(2026, 12, 12), None, None),
            due("B", d(2026, 12, 10), None, None),
        ];
        let bodies: Vec<String> = compose(&near, today, Lang::Es, false)
            .into_iter()
            .map(|n| n.body)
            .collect();
        assert_eq!(bodies, vec!["Mañana", "Ayer"]);
    }

    #[test]
    fn many_at_once_become_one_notice_and_long_titles_are_cut() {
        let today = d(2026, 12, 11);
        let many: Vec<DueReminder> = ["A", "B", "C", "D", "E"]
            .iter()
            .map(|t| due(t, today, None, None))
            .collect();
        assert_eq!(
            compose(&many, today, Lang::Pt, false),
            vec![Notice {
                title: "5 lembretes".into(),
                body: "A, B, C, e mais 2".into()
            }]
        );
        assert_eq!(
            compose(&many, today, Lang::Pt, true)[0].body,
            "Abra o Quark Notes para ver."
        );
        assert_eq!(compose(&many[..3], today, Lang::Pt, false).len(), 3);
        let long = "x".repeat(300);
        let title = &compose(&[due(&long, today, None, None)], today, Lang::Pt, false)[0].title;
        assert_eq!(title.chars().count(), MAX_TITLE);
        assert!(title.ends_with('…'));
    }

    #[test]
    fn every_phase_has_its_notice_in_every_language() {
        for lang in [Lang::Pt, Lang::En, Lang::Es, Lang::Zh] {
            for phase in [Phase::Focus, Phase::Short, Phase::Long] {
                let n = phase_notice(lang, phase);
                assert!(!n.title.is_empty() && !n.body.is_empty());
            }
        }
        assert_eq!(phase_notice(Lang::Pt, Phase::Focus).title, "Foco concluído");
    }
}
