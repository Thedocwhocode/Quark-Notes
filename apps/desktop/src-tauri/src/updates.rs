//! New versions of the app (v0.11.0): the installed app asks the project's
//! releases page on GitHub for the newest version, downloads it when the
//! person says so, and changes places with it.
//!
//! What the person decides and what the app decides:
//!
//! - *looking* may happen by itself, when the vault opens and at most every
//!   [`LOOK_EVERY`]; "Segurança" has the switch. The request carries no
//!   name, note or version: GitHub sees an address asking for a public file;
//! - *downloading* and *installing* happen only on a click.
//!
//! Every installer is signed when it is built. The app carries the public
//! key and refuses a file whose signature is not the project's, or whose
//! signed version is not the one announced (`requireSignedVersion`), so
//! whoever took over the releases page could not pass off a program of
//! their own, nor an old, weaker version of ours as new.
//!
//! Analogy: a sealed medicine box. The pharmacy may announce it and the
//! courier may carry it, but the nurse opens it only if the seal is the
//! laboratory's and the batch on the seal is the batch on the label.

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::Duration;

use tauri::utils::platform::bundle_type;
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::{Error, Update, UpdaterExt};

use crate::backend::{Backend, CmdResult};
use crate::msg::Msg;
use crate::voice::VoiceState;

/// How long between two looks the app makes by itself, in milliseconds.
const LOOK_EVERY_MS: i64 = 12 * 60 * 60 * 1000;

/// Longest wait for the answer about the newest version.
const LOOK_TIMEOUT: Duration = Duration::from_secs(20);

/// Longest silence in the middle of a download before it counts as lost.
const SILENCE: Duration = Duration::from_secs(60);

pub(crate) const FILE: &str = "atualizacao.json";
pub(crate) const SIDE: &str = "atualizacao.json.novo";

/// Held while [`FILE`] is read and written back.
static SAVING: Mutex<()> = Mutex::new(());

/// The person's choice and the time of the last look, in a small file
/// beside the vault, like the language. The time outlives the app: opening
/// it ten times a day still asks GitHub twice at most.
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
struct Saved {
    auto: bool,
    #[serde(default)]
    looked: Option<i64>,
}

/// What the window shows about versions.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct UpdateView {
    /// The version running now.
    pub current: String,
    /// This copy can update itself: it came from an installer and carries
    /// the project's public key. False when run from the source code.
    pub ready: bool,
    /// The app looks for a new version by itself.
    pub auto: bool,
    /// The version found is on its way.
    pub downloading: bool,
    /// The newer version found, if any.
    pub found: Option<String>,
    /// That version is downloaded and its signature was checked.
    pub downloaded: bool,
}

/// The version found and its file, kept between the clicks.
#[derive(Default)]
struct Desk {
    found: Option<Update>,
    file: Option<Arc<Vec<u8>>>,
    downloading: bool,
}

/// Where the updates stand in this run of the app.
#[derive(Default)]
pub struct Updates {
    desk: Mutex<Desk>,
    /// The new version is already in this one's place and only the restart
    /// is missing. Held while installing, so two clicks install once.
    placed: Mutex<bool>,
}

impl Updates {
    /// The desk, behind its lock. A panic elsewhere never poisons it for good.
    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Whether a look the app makes by itself is due: allowed by the person and
/// none made in the last [`LOOK_EVERY_MS`]. A last look in the future, from
/// a clock since corrected, does not count.
fn due(saved: Saved, now: i64) -> bool {
    let recent = |then: i64| (0..LOOK_EVERY_MS).contains(&now.saturating_sub(then));
    saved.auto && !saved.looked.is_some_and(recent)
}

/// Why the updater failed, in words the window has in every language.
fn problem(e: &Error) -> Msg {
    match e {
        Error::Minisign(_)
        | Error::Base64(_)
        | Error::SignatureUtf8(_)
        | Error::MissingSignedVersion
        | Error::SignedVersionMismatch { .. } => Msg::new("update_bad_signature"),
        // The page answered, so the words must not blame the connection. With
        // no list of versions, the updater does not say whether there is none
        // yet (404) or the site has a problem (500): the words tell both.
        Error::ReleaseNotFound => Msg::new("update_none_found"),
        // The list came, with nothing for this system.
        Error::TargetNotFound(_) | Error::TargetsNotFound(_) => Msg::new("update_none_published"),
        Error::Reqwest(_) | Error::Network(_) => Msg::new("update_unreachable"),
        other => Msg::new("update_failed").with("detail", other.to_string()),
    }
}

impl Backend {
    /// What is kept about new versions. Looking is allowed until the person
    /// says no; a file that cannot be read counts as a no, so a refusal is
    /// never undone by a damaged file.
    fn updates_saved(&self) -> Saved {
        let (auto, looked) = match std::fs::read(self.dir().join(FILE)) {
            Ok(bytes) => {
                return serde_json::from_slice(&bytes).unwrap_or(Saved {
                    auto: false,
                    looked: None,
                });
            }
            Err(e) => (e.kind() == std::io::ErrorKind::NotFound, None),
        };
        Saved { auto, looked }
    }

    /// Changes what is kept. The new bytes take the old file's place in one
    /// rename, so a write cut short changes nothing.
    fn save_updates(&self, change: impl FnOnce(&mut Saved)) -> CmdResult<()> {
        let _one = SAVING.lock().unwrap_or_else(PoisonError::into_inner);
        let mut saved = self.updates_saved();
        change(&mut saved);
        let bytes = serde_json::to_vec(&saved).map_err(Msg::internal)?;
        let side = self.dir().join(SIDE);
        std::fs::create_dir_all(self.dir())
            .and_then(|()| std::fs::write(&side, bytes))
            .and_then(|()| std::fs::rename(&side, self.dir().join(FILE)))
            .map_err(|e| {
                let _ = std::fs::remove_file(&side);
                Msg::new("update_choice_save_failed").with("detail", e)
            })
    }

    /// Whether the app may look for a new version by itself.
    pub fn updates_auto(&self) -> bool {
        self.updates_saved().auto
    }

    /// Keeps that choice.
    pub fn set_updates_auto(&self, auto: bool) -> CmdResult<()> {
        self.save_updates(|s| s.auto = auto)
    }

    /// Counts a look the app makes by itself at `now`, when one is due.
    /// False when it is not: the app then asks nothing.
    pub fn updates_take_turn(&self, now: i64) -> CmdResult<bool> {
        let is_due = due(self.updates_saved(), now);
        if is_due {
            self.save_updates(|s| s.looked = Some(now))?;
        }
        Ok(is_due)
    }

    /// The voice, held still, or a refusal while a meeting or a dictation is
    /// being recorded, is starting or is ending: a restart would cut it.
    fn silent_voice(&self) -> CmdResult<MutexGuard<'_, VoiceState>> {
        let busy = || Msg::new("update_while_recording");
        let voice = match self.voice.try_lock() {
            Ok(v) => v,
            Err(TryLockError::Poisoned(p)) => p.into_inner(),
            Err(TryLockError::WouldBlock) => return Err(busy()),
        };
        if voice.meeting.is_some() || voice.dictation.is_some() {
            return Err(busy());
        }
        Ok(voice)
    }

    /// Runs `put`, which puts the new version in this one's place, and
    /// closes the vault for the restart; `placed` tells whether `put` was
    /// done in an earlier try. Refuses while something is being recorded,
    /// also when the recording began during `put`: on Linux it waits for
    /// the administrator's password, and the person may go on working.
    pub fn change_version(
        &self,
        placed: &mut bool,
        put: impl FnOnce() -> CmdResult<()>,
    ) -> CmdResult<()> {
        drop(self.silent_voice()?);
        if !*placed {
            put()?;
            *placed = true;
        }
        self.close_under(self.silent_voice()?);
        Ok(())
    }
}

/// Whether this copy can update itself (see [`UpdateView::ready`]).
fn ready(app: &AppHandle) -> bool {
    let key = app
        .config()
        .plugins
        .0
        .get("updater")
        .and_then(|u| u.get("pubkey")?.as_str())
        .unwrap_or_default();
    let inside = tauri::process::current_binary(&app.env()).is_ok_and(|exe| from_package(&exe));
    !key.is_empty() && bundle_type().is_some() && inside
}

/// Whether the program at `exe` came in a package. Only macOS needs the
/// path: there Tauri takes any build for an installed one, and updating a
/// build folder would replace the folder.
fn from_package(exe: &Path) -> bool {
    !cfg!(target_os = "macos") || in_app_folder(exe)
}

/// Whether `exe` sits where a macOS app keeps its program.
#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
fn in_app_folder(exe: &Path) -> bool {
    let mut up = exe.ancestors().skip(1);
    up.next().is_some_and(|d| d.ends_with("Contents/MacOS"))
        && up
            .nth(1)
            .is_some_and(|d| d.extension().is_some_and(|e| e == "app"))
}

/// Where things stand now, for the window.
pub(crate) fn view(app: &AppHandle, b: &Backend) -> UpdateView {
    let updates = app.state::<Updates>();
    let desk = updates.desk();
    UpdateView {
        current: app.package_info().version.to_string(),
        ready: ready(app),
        auto: b.updates_auto(),
        downloading: desk.downloading,
        found: desk.found.as_ref().map(|u| u.version.clone()),
        downloaded: desk.file.is_some(),
    }
}

/// Asks for the newest version. `asked` is a person's click; without it the
/// look happens only when [`due`]. A version already found stays found when
/// a later look fails.
pub(crate) async fn look(app: &AppHandle, b: &Arc<Backend>, asked: bool) -> CmdResult<UpdateView> {
    if ready(app) && (asked || b.updates_take_turn(qn_core::now_ms())?) {
        let closing = Arc::clone(b);
        let found = app
            .updater_builder()
            .timeout(LOOK_TIMEOUT)
            .configure_client(|c| c.read_timeout(SILENCE))
            // Windows only: the app ends as soon as the installer opens.
            .on_before_exit(move || closing.lock())
            .build()
            .map_err(|e| problem(&e))?
            .check()
            .await
            .map_err(|e| {
                // GitHub was not even reached: the turn is given back.
                if !asked && matches!(&e, Error::Reqwest(e) if e.is_connect()) {
                    let _ = b.save_updates(|s| s.looked = None);
                }
                problem(&e)
            })?;
        let updates = app.state::<Updates>();
        let mut desk = updates.desk();
        // The seal too: a release put right after a bad file keeps its number.
        let same = matches!((&desk.found, &found), (Some(a), Some(b))
            if a.version == b.version && a.signature == b.signature);
        if !same {
            desk.file = None;
            desk.found = found.map(|mut update| {
                // The wait above is for the answer; the file takes its time.
                update.timeout = None;
                update
            });
            drop(desk);
            *updates
                .placed
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = false;
        }
    }
    Ok(view(app, b))
}

/// Downloads the version found and checks its signature; `progress` gets
/// the percentage each time it changes. A file already here is not
/// downloaded again, and one on its way is not asked for twice.
pub(crate) async fn download(app: &AppHandle, b: &Backend, progress: impl Fn(u8)) -> CmdResult<()> {
    let updates = app.state::<Updates>();
    let update = {
        let mut desk = updates.desk();
        if desk.file.is_some() || desk.downloading {
            return Ok(());
        }
        let update = desk.found.clone().ok_or_else(|| Msg::new("update_none"))?;
        desk.downloading = true;
        update
    };
    let (mut got, mut told) = (0u64, None);
    let file = update
        .download(
            |chunk, total| {
                got += chunk as u64;
                let now = percent(got, total);
                if now != told {
                    told = now;
                    now.into_iter().for_each(&progress);
                }
            },
            || (),
        )
        .await;
    let mut desk = updates.desk();
    desk.downloading = false;
    let file = file.map_err(|e| {
        // The next opening looks again: what is wrong may be the answer kept.
        let _ = b.save_updates(|s| s.looked = None);
        problem(&e)
    })?;
    // A look made meanwhile may have found another version: this file is
    // then not its file.
    if desk
        .found
        .as_ref()
        .is_some_and(|u| u.signature == update.signature)
    {
        desk.file = Some(Arc::new(file));
    }
    Ok(())
}

/// How much of a download is here, from 0 to 100; none when the server did
/// not say the size.
fn percent(got: u64, total: Option<u64>) -> Option<u8> {
    let total = total.filter(|t| *t > 0)?;
    u8::try_from(got.min(total).saturating_mul(100) / total).ok()
}

/// Puts the downloaded version in this one's place, closes the vault and
/// opens the app again. On Windows the app ends inside `install`, with the
/// vault closed just before (see [`look`]), and the installer opens the new
/// one; if the system refuses to open the installer, the app stays, with
/// the vault closed.
pub(crate) fn install(app: &AppHandle, b: &Backend) -> CmdResult<()> {
    let updates = app.state::<Updates>();
    let (update, file) = {
        let desk = updates.desk();
        match (&desk.found, &desk.file) {
            (Some(u), Some(f)) => (u.clone(), Arc::clone(f)),
            _ => return Err(Msg::new("update_none")),
        }
    };
    {
        let mut placed = updates
            .placed
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        b.change_version(&mut placed, || {
            update.install(file.as_slice()).map_err(|e| problem(&e))
        })?;
    }
    app.restart()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_looks_by_itself_only_when_allowed_and_not_often() {
        let start = 1_000_000_000_000;
        let saved = |auto, looked| Saved { auto, looked };
        assert!(due(saved(true, None), start));
        assert!(!due(saved(false, None), start));
        assert!(!due(saved(true, Some(start)), start + LOOK_EVERY_MS - 1));
        assert!(due(saved(true, Some(start)), start + LOOK_EVERY_MS));
        assert!(!due(saved(false, Some(start)), start + LOOK_EVERY_MS));
        // The clock was wrong and went back: the app is not mute for years.
        assert!(due(saved(true, Some(start)), start - 1));
    }

    #[test]
    fn only_a_program_inside_an_app_folder_is_an_installed_mac_app() {
        let app = |p: &str| in_app_folder(Path::new(p));
        assert!(app(
            "/Applications/Quark Notes.app/Contents/MacOS/quark-notes"
        ));
        assert!(!app("/code/Quark-Notes/target/debug/quark-notes"));
        assert!(!app("/code/Contents/MacOS/quark-notes"));
    }

    #[test]
    fn the_download_is_told_in_percent() {
        assert_eq!(percent(0, Some(200)), Some(0));
        assert_eq!(percent(50, Some(200)), Some(25));
        assert_eq!(percent(201, Some(200)), Some(100));
        assert_eq!(percent(50, None), None);
        assert_eq!(percent(50, Some(0)), None);
    }

    #[test]
    fn a_file_that_is_not_the_projects_is_told_apart_from_no_connection() {
        assert_eq!(
            problem(&Error::MissingSignedVersion).code,
            "update_bad_signature"
        );
        assert_eq!(
            problem(&Error::Network("offline".into())).code,
            "update_unreachable"
        );
        assert_eq!(problem(&Error::UnsupportedOs).code, "update_failed");
    }

    #[test]
    fn a_page_with_no_version_yet_does_not_blame_the_connection() {
        // A 404 and a 500 both come as this one: the words claim neither.
        assert_eq!(problem(&Error::ReleaseNotFound).code, "update_none_found");
        for e in [
            Error::TargetNotFound("linux-x86_64".into()),
            Error::TargetsNotFound(vec!["linux-x86_64".into()]),
        ] {
            assert_eq!(problem(&e).code, "update_none_published", "{e}");
        }
    }

    /// The code the window gets when the versions site answers `status` with
    /// `body`. The site is a server on this machine and the updater is the
    /// real one, inside an app without a window.
    async fn told(status: u16, body: &'static str) -> &'static str {
        let status = axum::http::StatusCode::from_u16(status).unwrap();
        let door = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let page = format!("http://{}/latest.json", door.local_addr().unwrap());
        let site = axum::Router::new().fallback(move || async move { (status, body) });
        let site = tokio::spawn(async move { axum::serve(door, site).await });

        let mut context = tauri::test::mock_context(tauri::test::noop_assets());
        context.config_mut().plugins.0.insert(
            "updater".into(),
            // Outside a debug build the updater refuses a plain http page.
            serde_json::json!({
                "pubkey": "", "endpoints": [], "dangerousInsecureTransportProtocol": true
            }),
        );
        let app = tauri::test::mock_builder()
            .plugin(tauri_plugin_updater::Builder::new().build())
            .build(context)
            .unwrap();
        let answer = app
            .updater_builder()
            .endpoints(vec![page.parse().unwrap()])
            .unwrap()
            .no_proxy()
            .timeout(LOOK_TIMEOUT)
            .build()
            .unwrap()
            .check()
            .await;
        site.abort();
        problem(&answer.err().expect("no version comes from this site")).code
    }

    /// A site with no version yet (404) and one with a problem (500, 503)
    /// come from the updater as the same error, so the words must tell both.
    /// A list that came without this system says a different thing.
    #[tokio::test]
    async fn a_site_that_answers_with_an_error_does_not_blame_the_connection() {
        for status in [404, 500, 503] {
            assert_eq!(told(status, "").await, "update_none_found", "{status}");
        }
        let other = r#"{"version":"99.0.0","platforms":{"none":{"url":"https://example.com/a","signature":"a"}}}"#;
        assert_eq!(told(200, other).await, "update_none_published");
    }

    /// The settings that keep a false update out: the project's own page,
    /// over TLS, and the version inside the signature.
    #[test]
    fn updates_come_signed_from_the_projects_page_only() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let updater = &conf["plugins"]["updater"];
        assert_eq!(updater["requireSignedVersion"], true);
        assert_eq!(
            updater["endpoints"],
            serde_json::json!([
                "https://github.com/Thedocwhocode/Quark-Notes/releases/latest/download/latest.json"
            ])
        );
        for key in updater.as_object().unwrap().keys() {
            assert!(!key.starts_with("dangerous"), "{key}");
            assert_ne!(key, "allowDowngrades");
        }
    }

    /// The installed app compares its version with the newest one, so a
    /// release whose number did not go up would reach nobody.
    #[test]
    fn the_apps_version_is_the_newest_in_the_changelog() {
        let log = include_str!("../../../../CHANGELOG.md");
        let newest = log
            .lines()
            .find_map(|l| l.strip_prefix("## [v")?.split_once(']'))
            .unwrap()
            .0;
        assert_eq!(env!("CARGO_PKG_VERSION"), newest);
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert!(conf.get("version").is_none(), "the version is Cargo's");
    }
}
