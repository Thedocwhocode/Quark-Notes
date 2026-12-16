//! The dictation shortcut (phase 20, deliverable 4): a key combination of
//! the system, off until the person turns it on in "Voz", that starts
//! dictation from anywhere on the computer and stops it on the next press.
//! The idea of a dictation key that works over any app comes from OpenWhispr
//! (MIT); none of its code is used here.
//!
//! What was said goes where the person can use it at once:
//! - with Quark Notes in focus, into a new note of its own (an "inbox"
//!   note titled with the time), which the window opens;
//! - elsewhere, to the clipboard, with a system notice that says to paste
//!   it. Nothing is typed into the other app: the person pastes it.
//!
//! When the first place fails, the other is tried (a locked vault cannot
//! take a note; a clipboard can refuse), so a dictation is lost only when
//! both fail, and the notice then says so.
//!
//! Sound follows the rule of phase 3: it stays in memory, never on disk,
//! and each sound buffer this app holds is wiped as soon as it is text (see
//! `voice.rs`); the transcription engine's own working copies are freed, not
//! wiped. The words heard are kept in a `Zeroizing` buffer until they are
//! handed over. What the clipboard keeps
//! after that is the system's: any app may read it, and a clipboard history
//! may keep a copy, which `docs/PLANO-DE-MATURIDADE.md` says in words.
//!
//! Like the rest of the backend this has no Tauri types: the app hands in
//! how to register the keys and how to write the clipboard, so the tests use
//! fakes. The key combination is read by the plugin's own parser, so what is
//! saved here is exactly what the system is asked for.
//!
//! Analogy: a walkie-talkie button. Press to talk, press again to send; the
//! message goes to the radio in your hand (the note) or, when you are away
//! from it, onto the board by the door (the clipboard), with a note saying
//! where it was left.

use std::str::FromStr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use qn_core::now_ms;
use qn_core::planner::{Date, Lang, Time};
use serde::Serialize;
use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut};
use zeroize::{Zeroize, Zeroizing};

use crate::backend::{Backend, CmdResult};
use crate::msg::Msg;
use crate::notices::Notice;
use crate::voice::{Dictation, Origin, VoiceEvent, VoiceState};

/// The keys offered until the person picks others: Ctrl+Shift+Space, or
/// ⌘⇧Space on a Mac.
pub const DEFAULT_KEYS: &str = "CommandOrControl+Shift+Space";
/// The longest key text taken; a real combination is far shorter.
const MAX_KEYS: usize = 64;
/// A press while the key is still down is the key repeating, not a second
/// press. The system says when the key comes up; should that word ever be
/// lost, a press this long after the last one counts again, so the key
/// never goes deaf. A key held down repeats far more often than this.
const RELEASE_LOST: Duration = Duration::from_secs(2);

/// Registers the shortcut with the system (`Some`) or removes it (`None`).
/// Always replaces whatever was registered before.
type Registrar = dyn Fn(Option<Shortcut>) -> Result<(), String> + Send + Sync;
/// Writes text to the clipboard.
type Clipboard = dyn Fn(&str) -> Result<(), String> + Send + Sync;

/// The words a shortcut dictation has heard so far, and whether a piece
/// failed on the way. The text is wiped when dropped.
#[derive(Default)]
struct Heard {
    text: Zeroizing<String>,
    failed: bool,
}

/// The shortcut's part of the dictation state.
#[derive(Default)]
pub struct ShortcutState {
    registrar: Option<Arc<Registrar>>,
    clipboard: Option<Arc<Clipboard>>,
    /// What the current shortcut dictation has heard.
    heard: Option<Arc<Mutex<Heard>>>,
    /// The last words are being written down; a press now is ignored, so
    /// it never starts a second dictation over the first's ending.
    finishing: bool,
    /// The keys are down (pressed and not yet released).
    held: bool,
    /// When the keys last went down, repeats included.
    last_down: Option<Instant>,
    /// Why the system refused the shortcut, when it did.
    error: Option<Msg>,
    /// Taken while the keys change, so two changes never cross.
    changing: Arc<Mutex<()>>,
}

/// What "Voz" shows of the shortcut.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ShortcutStatus {
    /// The shortcut is on.
    pub on: bool,
    /// Its keys, as chosen (or the default).
    pub keys: String,
    /// A dictation started by the shortcut is listening now.
    pub listening: bool,
    /// Why the system refused the keys, when it did.
    pub error: Option<Msg>,
}

/// What a press did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pressed {
    /// Dictation started.
    Started,
    /// Dictation stopped and its words went where [`Delivered`] says.
    Stopped(Delivered),
    /// The microphone is dictating into a note; the shortcut leaves it alone.
    Busy,
    /// The last words are still being written down.
    Finishing,
    /// Dictation could not start, for the reason given.
    Refused(Msg),
}

/// Where the words of a shortcut dictation went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Delivered {
    /// Into the new note with this id.
    Note(String),
    /// To the clipboard.
    Clipboard,
    /// Nothing was heard.
    Nothing,
    /// Neither a note nor the clipboard took them.
    Lost,
}

/// The shortcut's state for "Voz".
pub(crate) fn status(st: &VoiceState) -> ShortcutStatus {
    ShortcutStatus {
        on: st.settings.shortcut,
        keys: keys_of(st),
        listening: st
            .dictation
            .as_ref()
            .is_some_and(|d| d.origin == Origin::Shortcut),
        error: st.shortcut.error.clone(),
    }
}

/// A shortcut dictation taken out of the state to be finished, with what it
/// heard.
type Taken = (Dictation, Option<Arc<Mutex<Heard>>>);

/// The keys saved, or the default.
fn keys_of(st: &VoiceState) -> String {
    st.settings
        .shortcut_keys
        .clone()
        .unwrap_or_else(|| DEFAULT_KEYS.to_owned())
}

/// Reads `keys` as the system will. A combination must hold Ctrl, Alt or
/// the Command/Windows key, or be a function key (F1–F24): a letter alone,
/// or with Shift only, is ordinary typing and would be taken from every app.
pub fn check_keys(keys: &str) -> CmdResult<Shortcut> {
    let keys = keys.trim();
    if keys.is_empty() || keys.chars().count() > MAX_KEYS {
        return Err(Msg::new("shortcut_invalid")
            .with("keys", keys.chars().take(MAX_KEYS).collect::<String>()));
    }
    let shortcut = Shortcut::from_str(keys).map_err(|e| {
        Msg::new("shortcut_invalid")
            .with("keys", keys)
            .with("detail", e)
    })?;
    let held = shortcut
        .mods
        .intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER);
    if !held && !is_function_key(shortcut.key) {
        return Err(Msg::new("shortcut_needs_modifier").with("keys", keys));
    }
    Ok(shortcut)
}

/// F1 to F24: keys no one types text with.
fn is_function_key(key: Code) -> bool {
    use Code::*;
    matches!(
        key,
        F1 | F2
            | F3
            | F4
            | F5
            | F6
            | F7
            | F8
            | F9
            | F10
            | F11
            | F12
            | F13
            | F14
            | F15
            | F16
            | F17
            | F18
            | F19
            | F20
            | F21
            | F22
            | F23
            | F24
    )
}

/// The phrases of the shortcut's notices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Said {
    ListeningTitle,
    ListeningBody,
    CopiedTitle,
    CopiedBody,
    SavedTitle,
    SavedBody,
    NothingTitle,
    NothingBody,
    LostTitle,
    LostBody,
    BusyTitle,
    BusyBody,
    NotReadyTitle,
    NoModelBody,
    LoadingBody,
    NoMicBody,
    FailedBody,
    /// The word that opens a dictation note's title.
    NoteTitle,
}

/// A phrase in the window's language. Written here, not in the window,
/// because the shortcut works with the window hidden or closed.
fn said(lang: Lang, s: Said) -> &'static str {
    use Lang::*;
    use Said::*;
    match (lang, s) {
        (Pt, ListeningTitle) => "Ditando",
        (En, ListeningTitle) => "Dictating",
        (Es, ListeningTitle) => "Dictando",
        (Zh, ListeningTitle) => "正在听写",
        (Pt, ListeningBody) => "Fale. Aperte o atalho de novo para terminar.",
        (En, ListeningBody) => "Speak. Press the shortcut again to finish.",
        (Es, ListeningBody) => "Habla. Pulsa el atajo otra vez para terminar.",
        (Zh, ListeningBody) => "请说话。再按一次快捷键结束。",
        (Pt, CopiedTitle) => "Texto ditado copiado",
        (En, CopiedTitle) => "Dictated text copied",
        (Es, CopiedTitle) => "Texto dictado copiado",
        (Zh, CopiedTitle) => "听写文字已复制",
        (Pt, CopiedBody) => "Cole onde quiser (Ctrl+V, ou ⌘V no Mac).",
        (En, CopiedBody) => "Paste it anywhere (Ctrl+V, or ⌘V on a Mac).",
        (Es, CopiedBody) => "Pégalo donde quieras (Ctrl+V, o ⌘V en Mac).",
        (Zh, CopiedBody) => "粘贴到任意位置（Ctrl+V，Mac 上为 ⌘V）。",
        (Pt, SavedTitle) => "Ditado guardado numa nota",
        (En, SavedTitle) => "Dictation kept in a note",
        (Es, SavedTitle) => "Dictado guardado en una nota",
        (Zh, SavedTitle) => "听写已存入笔记",
        (Pt, SavedBody) => {
            "A área de transferência recusou o texto; ele está numa nota nova do Quark Notes."
        }
        (En, SavedBody) => "The clipboard refused the text; it is in a new Quark Notes note.",
        (Es, SavedBody) => {
            "El portapapeles rechazó el texto; está en una nota nueva de Quark Notes."
        }
        (Zh, SavedBody) => "剪贴板拒绝了文字；它在 Quark Notes 的一条新笔记里。",
        (Pt, NothingTitle) => "Nada foi ouvido",
        (En, NothingTitle) => "Nothing was heard",
        (Es, NothingTitle) => "No se oyó nada",
        (Zh, NothingTitle) => "没有听到内容",
        (Pt, NothingBody) => "O microfone não captou fala.",
        (En, NothingBody) => "The microphone picked up no speech.",
        (Es, NothingBody) => "El micrófono no captó voz.",
        (Zh, NothingBody) => "麦克风没有录到语音。",
        (Pt, LostTitle) => "O ditado não foi guardado",
        (En, LostTitle) => "The dictation was not kept",
        (Es, LostTitle) => "El dictado no se guardó",
        (Zh, LostTitle) => "听写未能保存",
        (Pt, LostBody) => {
            "A área de transferência recusou o texto e não foi possível criar a nota (o cofre pode estar trancado)."
        }
        (En, LostBody) => {
            "The clipboard refused the text and no note could be made (the vault may be locked)."
        }
        (Es, LostBody) => {
            "El portapapeles rechazó el texto y no se pudo crear la nota (la bóveda puede estar cerrada)."
        }
        (Zh, LostBody) => "剪贴板拒绝了文字，也无法新建笔记（保险库可能已锁定）。",
        (Pt, BusyTitle) => "O microfone está em uso",
        (En, BusyTitle) => "The microphone is in use",
        (Es, BusyTitle) => "El micrófono está en uso",
        (Zh, BusyTitle) => "麦克风正在使用",
        (Pt, BusyBody) => "Pare o ditado da nota antes de usar o atalho.",
        (En, BusyBody) => "Stop the note's dictation before using the shortcut.",
        (Es, BusyBody) => "Detén el dictado de la nota antes de usar el atajo.",
        (Zh, BusyBody) => "使用快捷键前请先停止笔记中的听写。",
        (Pt, NotReadyTitle) => "O ditado não começou",
        (En, NotReadyTitle) => "Dictation did not start",
        (Es, NotReadyTitle) => "El dictado no empezó",
        (Zh, NotReadyTitle) => "听写未开始",
        (Pt, NoModelBody) => "Escolha um modelo de voz em Voz, no Quark Notes.",
        (En, NoModelBody) => "Choose a voice model under Voice in Quark Notes.",
        (Es, NoModelBody) => "Elige un modelo de voz en Voz, en Quark Notes.",
        (Zh, NoModelBody) => "请在 Quark Notes 的“语音”中选择语音模型。",
        (Pt, LoadingBody) => "O modelo de voz ainda está carregando. Tente de novo em instantes.",
        (En, LoadingBody) => "The voice model is still loading. Try again in a moment.",
        (Es, LoadingBody) => "El modelo de voz aún se está cargando. Inténtalo en un momento.",
        (Zh, LoadingBody) => "语音模型仍在加载，请稍后再试。",
        (Pt, NoMicBody) => "Não foi possível abrir o microfone.",
        (En, NoMicBody) => "The microphone could not be opened.",
        (Es, NoMicBody) => "No se pudo abrir el micrófono.",
        (Zh, NoMicBody) => "无法打开麦克风。",
        (Pt, FailedBody) => "Não foi possível transcrever o que foi dito. Tente de novo.",
        (En, FailedBody) => "What was said could not be transcribed. Try again.",
        (Es, FailedBody) => "No se pudo transcribir lo dicho. Inténtalo de nuevo.",
        (Zh, FailedBody) => "无法转写所说内容，请重试。",
        (Pt, NoteTitle) => "Ditado",
        (En, NoteTitle) => "Dictation",
        (Es, NoteTitle) => "Dictado",
        (Zh, NoteTitle) => "听写",
    }
}

/// The body of the notice for a dictation that could not start.
fn refusal_body(e: &Msg) -> Said {
    match e.code {
        "voice_model_missing" => Said::NoModelBody,
        "voice_model_loading" => Said::LoadingBody,
        "mic_unavailable" | "mic_open_failed" => Said::NoMicBody,
        _ => Said::FailedBody,
    }
}

/// The text of a dictation note: its title (the word and the local date and
/// time) as a heading, then what was said.
fn note_text(words: &str, lang: Lang, now: i64, offset_min: i32) -> Zeroizing<String> {
    let day = Date::local(now, offset_min);
    let minute = now
        .saturating_add(i64::from(offset_min.clamp(-14 * 60, 14 * 60)) * 60_000)
        .rem_euclid(86_400_000)
        / 60_000;
    let time = u32::try_from(minute)
        .ok()
        .and_then(|m| Time::from_hm(m / 60, m % 60))
        .map(|t| t.to_string())
        .unwrap_or_default();
    let title = format!("# {} {day} {time}\n\n", said(lang, Said::NoteTitle));
    let words = words.trim();
    // Sized up front, so the words are written once and never left behind
    // in a smaller buffer that grew.
    let mut text = Zeroizing::new(String::with_capacity(title.len() + words.len() + 1));
    text.push_str(&title);
    text.push_str(words);
    text.push('\n');
    text
}

impl Backend {
    /// Hands in how to register the keys with the system. Set once at start.
    pub fn set_shortcut_registrar(
        &self,
        f: impl Fn(Option<Shortcut>) -> Result<(), String> + Send + Sync + 'static,
    ) {
        self.voice_state().shortcut.registrar = Some(Arc::new(f));
    }

    /// Hands in how to write the clipboard. Set once at start.
    pub fn set_clipboard(&self, f: impl Fn(&str) -> Result<(), String> + Send + Sync + 'static) {
        self.voice_state().shortcut.clipboard = Some(Arc::new(f));
    }

    /// Registers the saved shortcut when it is on. Called once at start,
    /// after [`Backend::start_voice`]; a refusal (keys taken by another app)
    /// is kept for "Voz" to show, and the shortcut stays off for this run.
    /// It takes the same turn as [`Backend::shortcut_set`] and reads the
    /// choice only then, so a change made while the app was starting is
    /// never undone by the keys read before it.
    pub fn start_shortcut(&self) {
        let gate = Arc::clone(&self.voice_state().shortcut.changing);
        let _one_at_a_time = gate.lock().unwrap_or_else(PoisonError::into_inner);
        let (on, keys, registrar) = {
            let st = self.voice_state();
            (
                st.settings.shortcut,
                keys_of(&st),
                st.shortcut.registrar.clone(),
            )
        };
        if !on {
            return;
        }
        let Some(registrar) = registrar else { return };
        let registered = check_keys(&keys).and_then(|s| {
            registrar(Some(s)).map_err(|e| {
                Msg::new("shortcut_refused")
                    .with("keys", &keys)
                    .with("detail", e)
            })
        });
        self.voice_state().shortcut.error = registered.err();
    }

    /// Turns the shortcut on or off and sets its keys. The system is asked
    /// first; when it refuses, or the choice cannot be saved, what was
    /// registered before is put back and nothing changes. Whenever the
    /// shortcut ends up off while it listens, that dictation is finished,
    /// so it never stays open with no key to close it.
    pub fn shortcut_set(&self, on: bool, keys: &str) -> CmdResult<ShortcutStatus> {
        let shortcut = check_keys(keys)?;
        let keys = keys.trim();
        let (registrar, gate) = {
            let st = self.voice_state();
            (
                st.shortcut.registrar.clone(),
                Arc::clone(&st.shortcut.changing),
            )
        };
        let registrar = registrar.ok_or_else(|| Msg::new("shortcut_unavailable"))?;
        let _one_at_a_time = gate.lock().unwrap_or_else(PoisonError::into_inner);
        // Read only now that this change has its turn: the way back is what
        // the change before this one left, not what was there when it asked.
        let before = {
            let st = self.voice_state();
            (st.settings.shortcut, st.settings.shortcut_keys.clone())
        };
        let outcome = match registrar(on.then_some(shortcut)) {
            Err(e) => {
                self.shortcut_put_back(registrar.as_ref(), &before);
                Err(Msg::new("shortcut_refused")
                    .with("keys", keys)
                    .with("detail", e))
            }
            Ok(()) => {
                let saved = {
                    let mut st = self.voice_state();
                    st.settings.shortcut = on;
                    st.settings.shortcut_keys = Some(keys.to_owned());
                    st.shortcut.error = None;
                    let saved = self.save_voice_settings(&st.settings);
                    if saved.is_err() {
                        // Not saved: the next start would read the old
                        // choice, so the old one is what stays now too.
                        st.settings.shortcut = before.0;
                        st.settings.shortcut_keys.clone_from(&before.1);
                    }
                    saved
                };
                if saved.is_err() {
                    self.shortcut_put_back(registrar.as_ref(), &before);
                }
                saved
            }
        };
        self.shortcut_end_if_off();
        outcome.map(|()| status(&self.voice_state()))
    }

    /// Registers again the keys that were on before a change that did not
    /// go through. When even that fails, the shortcut is off for this run
    /// (the saved choice is tried again at the next start) and "Voz" says
    /// why.
    fn shortcut_put_back(&self, registrar: &Registrar, before: &(bool, Option<String>)) {
        let (was_on, was_keys) = before;
        let keys = was_keys.clone().unwrap_or_else(|| DEFAULT_KEYS.to_owned());
        let back = was_on.then(|| check_keys(&keys).ok()).flatten();
        let put_back = registrar(back);
        let mut st = self.voice_state();
        if back.is_none() {
            st.settings.shortcut = false;
        }
        if let Err(e) = put_back {
            st.settings.shortcut = false;
            st.shortcut.error = Some(
                Msg::new("shortcut_refused")
                    .with("keys", &keys)
                    .with("detail", e),
            );
        }
    }

    /// Finishes the shortcut's dictation when the shortcut is off, since
    /// no key is left to close it.
    fn shortcut_end_if_off(&self) {
        let taken = {
            let mut st = self.voice_state();
            if st.settings.shortcut {
                return;
            }
            Self::take_shortcut(&mut st)
        };
        if let Some(taken) = taken {
            let lang = self.notice_zone().1;
            self.end_taken(taken, lang);
        }
    }

    /// The system saw the keys go down. Runs the press on a thread of its
    /// own, since the system calls in on the app's main thread and the end
    /// of a dictation waits for Whisper. The key repeating while held is
    /// not a press.
    pub fn shortcut_pressed(self: &Arc<Self>) {
        if !self.shortcut_key(true, Instant::now()) {
            return;
        }
        let b = Arc::clone(self);
        let _ = std::thread::Builder::new()
            .name("atalho-ditado".into())
            .spawn(move || b.shortcut_press());
    }

    /// The system saw the keys come up: the next press is a new one.
    pub fn shortcut_released(&self) {
        self.shortcut_key(false, Instant::now());
    }

    /// Notes the keys going down (`down`) or up at `at` and says whether
    /// this is a new press: one that comes after the keys came up, or so
    /// long after the last that their coming up was lost. The tests call it
    /// with a clock of their own.
    pub fn shortcut_key(&self, down: bool, at: Instant) -> bool {
        let mut st = self.voice_state();
        let k = &mut st.shortcut;
        if !down {
            k.held = false;
            return false;
        }
        let repeat = k.held
            && k.last_down
                .is_some_and(|t| at.saturating_duration_since(t) < RELEASE_LOST);
        k.held = true;
        k.last_down = Some(at);
        !repeat
    }

    /// One press, start to end: starts listening, or stops and hands over
    /// what was heard. The tests call it directly.
    pub fn shortcut_press(&self) -> Pressed {
        let lang = self.notice_zone().1;
        let mut st = self.voice_state();
        if st.shortcut.finishing {
            return Pressed::Finishing;
        }
        match st.dictation.as_ref().map(|d| d.origin) {
            Some(Origin::Window) => {
                drop(st);
                self.say(lang, Said::BusyTitle, Said::BusyBody);
                Pressed::Busy
            }
            Some(Origin::Shortcut) => {
                let taken = Self::take_shortcut(&mut st);
                drop(st);
                taken.map_or(Pressed::Finishing, |t| {
                    Pressed::Stopped(self.end_taken(t, lang))
                })
            }
            None => {
                drop(st);
                self.shortcut_start(lang)
            }
        }
    }

    /// Takes the shortcut's dictation out of the state to be finished, and
    /// marks it finishing so a press meanwhile starts nothing. `None` when
    /// there is none, or it is already finishing.
    fn take_shortcut(st: &mut VoiceState) -> Option<Taken> {
        let listening = st
            .dictation
            .as_ref()
            .is_some_and(|d| d.origin == Origin::Shortcut);
        if st.shortcut.finishing || !listening {
            return None;
        }
        st.shortcut.finishing = true;
        let heard = st.shortcut.heard.take();
        st.dictation.take().map(|d| (d, heard))
    }

    /// Stops a dictation [`Self::take_shortcut`] took and hands over its
    /// words.
    fn end_taken(&self, (dictation, heard): Taken, lang: Lang) -> Delivered {
        let delivered = self.shortcut_finish(dictation.finish(), heard, lang);
        self.voice_state().shortcut.finishing = false;
        delivered
    }

    /// Starts a dictation whose words are kept here, not sent to the window.
    fn shortcut_start(&self, lang: Lang) -> Pressed {
        let started = {
            let mut st = self.voice_state();
            let heard = Arc::new(Mutex::new(Heard::default()));
            let keep = Arc::clone(&heard);
            let notifier: crate::voice::VoiceNotifier = Arc::new(move |e| {
                let mut h = keep.lock().unwrap_or_else(PoisonError::into_inner);
                match e {
                    VoiceEvent::Text { mut text } => {
                        qn_voice::text::join_wiped(&mut h.text, &text);
                        text.zeroize();
                    }
                    VoiceEvent::Error { .. } => h.failed = true,
                    // Meetings never reach a dictation's own notifier.
                    VoiceEvent::Saved { .. } | VoiceEvent::MeetingLines { .. } => {}
                }
            });
            // The model is read under the same lock that starts the
            // dictation, so nothing changes between the look and the start.
            Self::transcriber_in(&st)
                .and_then(|(t, language)| {
                    Self::listen(&mut st, Origin::Shortcut, t, language, Some(notifier))
                })
                .map(|()| st.shortcut.heard = Some(heard))
        };
        match started {
            Ok(()) => {
                self.say(lang, Said::ListeningTitle, Said::ListeningBody);
                Pressed::Started
            }
            // The shortcut was turned off after this press came: it says
            // nothing and the microphone stays closed.
            Err(e) if e.code == "shortcut_off" => Pressed::Refused(e),
            // The window took the microphone between the two looks.
            Err(e) if e.code == "dictation_in_use" => {
                self.say(lang, Said::BusyTitle, Said::BusyBody);
                Pressed::Busy
            }
            Err(e) => {
                self.say(lang, Said::NotReadyTitle, refusal_body(&e));
                Pressed::Refused(e)
            }
        }
    }

    /// Joins what was heard with the last words and hands it over.
    fn shortcut_finish(
        &self,
        last: Result<String, Msg>,
        heard: Option<Arc<Mutex<Heard>>>,
        lang: Lang,
    ) -> Delivered {
        // The heard text moves over whole; what stays behind is empty.
        let (mut words, mut failed) = heard.map_or_else(
            || (Zeroizing::new(String::new()), false),
            |h| {
                let mut h = h.lock().unwrap_or_else(PoisonError::into_inner);
                (std::mem::take(&mut h.text), h.failed)
            },
        );
        match last {
            Ok(mut tail) => {
                if !tail.trim().is_empty() {
                    qn_voice::text::join_wiped(&mut words, tail.trim());
                }
                tail.zeroize();
            }
            Err(_) => failed = true,
        }
        if words.trim().is_empty() {
            let body = if failed {
                Said::FailedBody
            } else {
                Said::NothingBody
            };
            self.say(lang, Said::NothingTitle, body);
            return Delivered::Nothing;
        }
        self.hand_over(&words, lang)
    }

    /// Puts `words` where the person can use them: a note when Quark Notes
    /// is in focus, the clipboard otherwise, each falling back on the other.
    fn hand_over(&self, words: &str, lang: Lang) -> Delivered {
        let focused = self.window_focused();
        if focused && let Some(id) = self.dictation_note(words, lang) {
            // The window opens it and says so itself.
            return Delivered::Note(id);
        }
        let clipboard = self.voice_state().shortcut.clipboard.clone();
        let copied = clipboard.is_some_and(|c| c(words).is_ok());
        if copied {
            self.say(lang, Said::CopiedTitle, Said::CopiedBody);
            return Delivered::Clipboard;
        }
        if !focused && let Some(id) = self.dictation_note(words, lang) {
            self.say(lang, Said::SavedTitle, Said::SavedBody);
            return Delivered::Note(id);
        }
        self.say(lang, Said::LostTitle, Said::LostBody);
        Delivered::Lost
    }

    /// Keeps `words` in a new note at the top of the vault and tells the
    /// window, which lists and opens it. `None` when the vault is locked or
    /// the note could not be written.
    fn dictation_note(&self, words: &str, lang: Lang) -> Option<String> {
        let text = note_text(words, lang, now_ms(), self.notice_zone().0);
        let note = self.change(|ws| ws.create_text_note(None, &text)).ok()?;
        self.notify_voice(VoiceEvent::Saved {
            note: note.id.clone(),
        });
        Some(note.id)
    }

    /// Shows a notice; one the system refuses is not worth more than that.
    fn say(&self, lang: Lang, title: Said, body: Said) {
        let _ = self.show(&Notice {
            title: said(lang, title).to_owned(),
            body: said(lang, body).to_owned(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_combination_must_hold_a_key_no_one_types_with() {
        assert!(check_keys(DEFAULT_KEYS).is_ok());
        assert!(check_keys("Alt+D").is_ok());
        assert!(check_keys(" Super+Shift+KeyK ").is_ok());
        assert!(
            check_keys("F9").is_ok(),
            "a function key alone types nothing"
        );
        assert_eq!(check_keys("D").unwrap_err().code, "shortcut_needs_modifier");
        assert_eq!(
            check_keys("Shift+D").unwrap_err().code,
            "shortcut_needs_modifier"
        );
        assert_eq!(check_keys("").unwrap_err().code, "shortcut_invalid");
        assert_eq!(
            check_keys("Ctrl+Banana").unwrap_err().code,
            "shortcut_invalid"
        );
        assert_eq!(
            check_keys("Ctrl+C+Shift").unwrap_err().code,
            "shortcut_invalid"
        );
        assert_eq!(
            check_keys(&"Ctrl+".repeat(20)).unwrap_err().code,
            "shortcut_invalid"
        );
    }

    #[test]
    fn every_phrase_has_words_in_every_language() {
        use Said::*;
        let all = [
            ListeningTitle,
            ListeningBody,
            CopiedTitle,
            CopiedBody,
            SavedTitle,
            SavedBody,
            NothingTitle,
            NothingBody,
            LostTitle,
            LostBody,
            BusyTitle,
            BusyBody,
            NotReadyTitle,
            NoModelBody,
            LoadingBody,
            NoMicBody,
            FailedBody,
            NoteTitle,
        ];
        for lang in [Lang::Pt, Lang::En, Lang::Es, Lang::Zh] {
            for s in all {
                assert!(!said(lang, s).trim().is_empty(), "{lang:?} {s:?}");
            }
        }
    }

    #[test]
    fn a_note_is_titled_with_the_local_day_and_minute() {
        // 2026-12-15 23:50 UTC is 20:50 in São Paulo (UTC−3) and the next
        // day, 07:50, in Shanghai (UTC+8).
        let at = 1_797_378_600_000;
        assert_eq!(
            *note_text(" olá mundo ", Lang::Pt, at, -180),
            "# Ditado 2026-12-15 20:50\n\nolá mundo\n"
        );
        assert_eq!(
            *note_text("hi", Lang::En, at, 480),
            "# Dictation 2026-12-16 07:50\n\nhi\n"
        );
    }

    #[test]
    fn each_refusal_says_what_to_do() {
        assert_eq!(
            refusal_body(&Msg::new("voice_model_missing")),
            Said::NoModelBody
        );
        assert_eq!(
            refusal_body(&Msg::new("voice_model_loading")),
            Said::LoadingBody
        );
        assert_eq!(refusal_body(&Msg::new("mic_open_failed")), Said::NoMicBody);
        assert_eq!(refusal_body(&Msg::new("mic_unavailable")), Said::NoMicBody);
        assert_eq!(
            refusal_body(&Msg::new("dictation_crashed")),
            Said::FailedBody
        );
    }
}
