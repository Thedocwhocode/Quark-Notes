//! Sync as the window sees it: two backends (two computers) and a real
//! sync server on a local port.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use qn_core::KdfParams;
use qn_engine_client::EngineClient;
use qn_sync_server::{MemRepo, app};
use quark_notes_desktop::backend::{Backend, Words, engine_path};
use quark_notes_desktop::sync::{IncomingShareDto, UiEvent};

const WAIT: Duration = Duration::from_secs(15);

async fn serve() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(
            listener,
            app(MemRepo::default(), "desktop")
                .into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .await
        .unwrap();
    });
    format!("ws://{addr}/v1/sync")
}

/// One computer: a vault folder, its backend and what it told the window.
struct Pc {
    _dir: tempfile::TempDir,
    b: Arc<Backend>,
    events: Arc<Mutex<Vec<UiEvent>>>,
}

fn pc() -> Pc {
    let dir = tempfile::tempdir().unwrap();
    let b = Arc::new(Backend::new(
        dir.path().join("vault"),
        EngineClient::new(engine_path()),
        KdfParams::insecure_fast(),
    ));
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&events);
    b.set_notifier(move |e| sink.lock().unwrap().push(e));
    Pc {
        _dir: dir,
        b,
        events,
    }
}

impl Pc {
    fn state(&self) -> &'static str {
        self.b.sync_info().map(|i| i.state).unwrap_or("locked")
    }

    fn saw_change_of(&self, note: &str) -> bool {
        self.events.lock().unwrap().iter().any(|e| match e {
            UiEvent::Changes(c) => c.notes.iter().any(|n| n == note),
            UiEvent::Status(_) => false,
        })
    }

    /// Whether note `id` reads here with `text` in it yet.
    fn has(&self, id: &str, text: &str) -> bool {
        self.b
            .read_note(id)
            .map(|c| c.body.contains(text))
            .unwrap_or(false)
    }

    /// Makes a vault here and types its words back, as the person does
    /// before the notes show. Gives the words.
    fn finished_vault(&self) -> Words {
        let words = self.b.create("pão de queijo às três da tarde").unwrap();
        self.b.check_words(&words.join(" ")).unwrap();
        words
    }

    /// Waits for the one invite this computer should see, called `what`
    /// in the timeout message, and hands it over.
    async fn the_invite(&self, what: &str) -> IncomingShareDto {
        until(what, || {
            self.b
                .incoming_shares()
                .map(|s| s.len() == 1)
                .unwrap_or(false)
        })
        .await;
        self.b.incoming_shares().unwrap().remove(0)
    }

    fn saw_status(&self, state: &str) -> bool {
        self.events
            .lock()
            .unwrap()
            .iter()
            .any(|e| matches!(e, UiEvent::Status(i) if i.state == state))
    }
}

async fn until(what: &str, f: impl Fn() -> bool) {
    let deadline = Instant::now() + WAIT;
    while !f() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Ana's and Bia's computers, each with its own vault and both online on
/// one fresh sync server.
async fn ana_and_bia() -> (Pc, Pc) {
    let url = serve().await;
    let (ana, bia) = (pc(), pc());
    ana.b.create("pão de queijo às três da tarde").unwrap();
    bia.b.create("cavalo correto bateria grampo").unwrap();
    ana.b.sync_enable(&url).unwrap();
    bia.b.sync_enable(&url).unwrap();
    both_online(&ana, &bia).await;
    (ana, bia)
}

/// Waits until both computers are online.
async fn both_online(a: &Pc, b: &Pc) {
    until("both online", || {
        a.state() == "online" && b.state() == "online"
    })
    .await;
}

/// A fresh server and a computer whose new vault has one note holding
/// `text`, sync still off. Gives the server, the words, the computer and
/// the note.
async fn vault_with_note(text: &str) -> (String, Words, Pc, qn_core::NoteSummary) {
    let url = serve().await;
    let a = pc();
    let words = a.finished_vault();
    let n = a.b.create_note(None, "doc").unwrap();
    a.b.set_note_text(&n.id, text).unwrap();
    (url, words, a, n)
}

/// One vault on two computers on one fresh server: A makes it with a note
/// holding `text` and turns sync on, B links with its 24 words and waits
/// for the note. Gives the server, the words, both computers and the note.
async fn one_vault_on_two(text: &str) -> (String, Words, Pc, Pc, qn_core::NoteSummary) {
    let (url, words, a, n) = vault_with_note(text).await;
    a.b.sync_enable(&url).unwrap();
    until("A online", || a.state() == "online").await;
    let b = pc();
    link_when_up(&b, &url, &words.join(" ")).await;
    until("the note on B", || b.b.read_note(&n.id).is_ok()).await;
    (url, words, a, b, n)
}

/// Links `p` with `words`. The header for linking goes up once the other
/// computer's manifest is all on the server, a moment after a note made
/// just before; the error asks to try again, as a person would.
async fn link_when_up(p: &Pc, url: &str, words: &str) {
    let deadline = Instant::now() + WAIT;
    loop {
        match p
            .b
            .link_device(url, words, "cavalo correto bateria grampo")
            .await
        {
            Ok(()) => return,
            Err(e) if e.code == "link_phrase_unknown" && Instant::now() < deadline => {
                tokio::time::sleep(Duration::from_millis(100)).await
            }
            Err(e) => panic!("linking: {e:?}"),
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sync_starts_off_and_sharing_needs_it() {
    let a = pc();
    a.b.create("pão de queijo às três da tarde").unwrap();
    let info = a.b.sync_info().unwrap();
    assert!(!info.enabled);
    assert_eq!(info.state, "off");
    assert!(info.share_code.starts_with("qn1:"));
    assert!(!info.fingerprint.is_empty());

    let n = a.b.create_note(None, "doc").unwrap();
    let err =
        a.b.share_note(&n.id, &info.share_code, "editor")
            .await
            .unwrap_err();
    assert_eq!(err.code, "sync_needed_to_share", "{err}");
    assert!(a.b.incoming_shares().unwrap().is_empty());
    assert!(a.b.members(&n.id).unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_second_computer_links_and_follows_edits() {
    let (url, words, a, n) = vault_with_note("# Olá\n\nescrito no A").await;

    let info = a.b.sync_enable(&url).unwrap();
    assert!(info.enabled);
    assert_eq!(info.server.as_deref(), Some(url.as_str()));
    until("A online", || a.state() == "online").await;
    assert!(a.saw_status("online"));

    // The second computer brings the vault in with the 24 words.
    let b = pc();
    link_when_up(&b, &url, &words.join(" ")).await;
    assert_eq!(b.b.status(), "unlocked");
    // Linked counts as open for the semantic search's model server, as
    // unlocking does (finding 3 of PR 147): with search on, it may start.
    b.b.use_embedder(Arc::new(qn_semantic::HashEmbedder::default()));
    assert!((b.b.gemma_gate(b.b.load_generation()))());
    until("B online", || b.state() == "online").await;
    until("the note on B", || b.has(&n.id, "escrito no A")).await;

    // An edit on A shows up on B, and B's window is told which note.
    a.b.set_note_text(&n.id, "# Olá\n\nmudou no A").unwrap();
    until("B told about the edit", || b.saw_change_of(&n.id)).await;
    until("the edit on B", || b.has(&n.id, "mudou no A")).await;

    // And back: a folder made on B reaches A.
    let f = b.b.create_folder("Do B", None).unwrap();
    until("the folder on A", || {
        a.b.folders()
            .map(|l| l.iter().any(|x| x.id == f.id))
            .unwrap_or(false)
    })
    .await;

    // Locking stops sync; unlocking with B's own password starts it again.
    b.b.lock();
    assert!(b.b.sync_info().is_err());
    b.b.unlock("cavalo correto bateria grampo").unwrap();
    until("B online again", || b.state() == "online").await;

    let off = a.b.sync_disable().unwrap();
    assert!(!off.enabled);
    assert_eq!(off.state, "off");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sharing_a_note_between_two_people() {
    let (ana, bia) = ana_and_bia().await;

    let n = ana.b.create_note(None, "doc").unwrap();
    ana.b.set_note_text(&n.id, "# Pauta\n\nitem 1").unwrap();
    let code = bia.b.sync_info().unwrap().share_code;
    let members = ana.b.share_note(&n.id, &code, "editor").await.unwrap();
    assert_eq!(members.len(), 1);
    assert_eq!(members[0].code, code);

    let invite = bia.the_invite("the invite").await;
    assert_eq!(invite.title, "Pauta");
    assert_eq!(
        invite.from_fingerprint,
        ana.b.sync_info().unwrap().fingerprint
    );
    let note = bia.b.accept_share(invite.id).unwrap();
    assert_eq!(note, n.id);
    // Accepting asks the server for the note; its text arrives with the
    // next sync round.
    until("the shared text at Bia", || bia.has(&note, "item 1")).await;

    bia.b
        .set_note_text(&note, "# Pauta\n\nitem 1\nitem 2 da Bia")
        .unwrap();
    until("Bia's line at Ana", || ana.has(&n.id, "item 2 da Bia")).await;

    let left = ana.b.unshare_note(&n.id, &code).await.unwrap();
    assert!(left.is_empty());

    // A note marked sensitive goes in the access diary as it is shared
    // (phase 20, 8c). Another note: sharing this one again waits for the
    // removal above to reach the server, which takes a sync round.
    assert!(ana.b.access_log(None, 10).unwrap().is_empty());
    let marked = ana.b.create_note(None, "doc").unwrap();
    ana.b
        .set_note_text(
            &marked.id,
            "# Prontuário

Silva",
        )
        .unwrap();
    ana.b.note_sensitive_set(&marked.id, true).unwrap();
    ana.b
        .sensitive_unlock("pão de queijo às três da tarde")
        .unwrap();
    ana.b.share_note(&marked.id, &code, "editor").await.unwrap();
    let lines = ana.b.access_log(None, 10).unwrap();
    let seen: Vec<_> = lines
        .iter()
        .map(|l| (l.action.as_str(), l.target.as_str()))
        .collect();
    assert_eq!(seen, [("share", marked.id.as_str()), ("drawer", "")]);
}

/// Two computers of Ana and Bia's: one of Ana's takes Bia off (new key),
/// the other shares with her again afterwards. Bia gets the new key, not
/// the one she lost, and reads what was written after the change.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_share_from_another_computer_after_a_removal_hands_over_the_new_key() {
    let url = serve().await;
    let (ana, bia) = (pc(), pc());
    let words = ana.b.create("pão de queijo às três da tarde").unwrap();
    bia.b.create("cavalo correto bateria grampo").unwrap();
    ana.b.sync_enable(&url).unwrap();
    bia.b.sync_enable(&url).unwrap();
    let n = ana.b.create_note(None, "doc").unwrap();
    ana.b.set_note_text(&n.id, "# Pauta\n\nitem 1").unwrap();
    both_online(&ana, &bia).await;
    let ana2 = pc();
    link_when_up(&ana2, &url, &words.join(" ")).await;
    until("the note on Ana's second computer", || {
        ana2.has(&n.id, "item 1")
    })
    .await;

    let code = bia.b.sync_info().unwrap().share_code;
    ana.b.share_note(&n.id, &code, "editor").await.unwrap();
    let invite = bia.the_invite("the first invite").await;
    let note = bia.b.accept_share(invite.id).unwrap();
    until("the text at Bia", || bia.has(&note, "item 1")).await;

    // Ana's first computer takes Bia off and writes under the new key.
    ana.b.unshare_note(&n.id, &code).await.unwrap();
    ana.b
        .set_note_text(&n.id, "# Pauta\n\nitem 1\nitem 2 sem a Bia")
        .unwrap();
    until("the new text on Ana's second computer", || {
        ana2.has(&n.id, "item 2 sem a Bia")
    })
    .await;

    // The second computer shares with Bia again: she reads the new text.
    let members = ana2.b.share_note(&n.id, &code, "editor").await.unwrap();
    assert!(members.iter().any(|m| m.code == code));
    until("the second invite", || {
        bia.b
            .incoming_shares()
            .map(|s| !s.is_empty())
            .unwrap_or(false)
    })
    .await;
    let invite = bia.b.incoming_shares().unwrap().remove(0);
    let note = bia.b.accept_share(invite.id).unwrap();
    until("the text written after the removal, at Bia", || {
        bia.has(&note, "item 2 sem a Bia")
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn linking_waits_for_words_still_on_their_way_to_the_server() {
    let (url, words, a, n) = vault_with_note("ainda a caminho").await;
    let b = pc();
    let (me, server, phrase) = (Arc::clone(&b.b), url.clone(), words.join(" "));
    let linking = tokio::spawn(async move {
        me.link_device(&server, &phrase, "cavalo correto bateria grampo")
            .await
    });
    // The server has nothing of this vault when the second computer asks.
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!linking.is_finished());
    a.b.sync_enable(&url).unwrap();
    linking.await.unwrap().expect("linked without a second try");
    until("the note on B", || b.b.read_note(&n.id).is_ok()).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn linking_explains_what_went_wrong() {
    let url = serve().await;
    let other = pc();
    let words = other
        .b
        .create("pão de queijo às três da tarde")
        .unwrap()
        .join(" ");

    let b = pc();
    let err =
        b.b.link_device(
            "http://exemplo.com",
            &words,
            "cavalo correto bateria grampo",
        )
        .await
        .unwrap_err();
    assert!(
        err.code == "invalid_input" && err.param("detail").is_some_and(|d| d.contains("wss://")),
        "{err}"
    );
    // A vault that never synced is not on the server.
    let err =
        b.b.link_device(&url, &words, "cavalo correto bateria grampo")
            .await
            .unwrap_err();
    assert_eq!(err.code, "link_phrase_unknown", "{err}");
    assert_eq!(b.b.status(), "none");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn switching_servers_and_refusing_open_addresses() {
    let (one, two) = (serve().await, serve().await);
    let a = pc();
    let words =
        a.b.create("pão de queijo às três da tarde")
            .unwrap()
            .join(" ");

    // Plain ws:// to a public host would send the vault's traffic unprotected.
    let err = a.b.sync_enable("ws://exemplo.com/v1/sync").unwrap_err();
    assert!(
        err.code == "invalid_input" && err.param("detail").is_some_and(|d| d.contains("wss://")),
        "{err}"
    );
    assert_eq!(a.state(), "off");

    a.b.sync_enable(&one).unwrap();
    until("online on the first server", || a.state() == "online").await;
    // A bad address while syncing keeps the server it had.
    assert!(a.b.sync_enable("http://exemplo.com").is_err());
    let info = a.b.sync_info().unwrap();
    assert_eq!(info.server.as_deref(), Some(one.as_str()));

    let info = a.b.sync_enable(&two).unwrap();
    assert_eq!(info.server.as_deref(), Some(two.as_str()));
    until("online on the second server", || a.state() == "online").await;
    let n = a.b.create_note(None, "doc").unwrap();
    a.b.set_note_text(&n.id, "# Mudou de casa").unwrap();

    // The second server now has the whole vault: a new device links there.
    let b = pc();
    link_when_up(&b, &two, &words).await;
    until("the note on the new device", || {
        b.has(&n.id, "Mudou de casa")
    })
    .await;
    // And a computer that already has a vault cannot link over it.
    let err =
        b.b.link_device(&two, &words, "cavalo correto bateria grampo")
            .await
            .unwrap_err();
    assert_eq!(err.code, "vault_exists_here", "{err}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_reader_sees_but_cannot_edit_and_contacts_can_be_verified() {
    let (ana, bia) = ana_and_bia().await;

    let n = ana.b.create_note(None, "doc").unwrap();
    ana.b.set_note_text(&n.id, "# Ata\n\nsó leitura").unwrap();
    let code = bia.b.sync_info().unwrap().share_code;
    assert!(ana.b.share_note(&n.id, &code, "dono").await.is_err());
    let members = ana.b.share_note(&n.id, &code, "reader").await.unwrap();
    assert_eq!(members[0].role, "reader");

    let invite = bia.the_invite("the invite").await;
    assert_eq!(invite.role, "reader");
    assert!(!invite.known_sender && !invite.verified_sender);
    let note = bia.b.accept_share(invite.id).unwrap();
    until("the text at Bia", || bia.has(&note, "só leitura")).await;
    assert!(!bia.b.note_writable(&note).unwrap());
    let err = bia.b.set_note_text(&note, "mudei").unwrap_err();
    assert_eq!(err.code, "read_only", "{err}");
    // Nor does the model fill a record on a note shared to read only.
    let err = bia.b.reference_read_as(&note, None).unwrap_err();
    assert_eq!(err.code, "read_only", "{err}");

    let contacts = bia.b.contacts().unwrap();
    assert_eq!(contacts.len(), 1);
    assert!(!contacts[0].verified);
    let ana_code = ana.b.sync_info().unwrap().share_code;
    let contacts = bia.b.verify_contact(&ana_code, true).unwrap();
    assert!(contacts[0].verified);

    // Names are the user's own, kept in this vault only.
    let contacts = bia
        .b
        .name_contact(&ana_code, "  Ana   do produto ")
        .unwrap();
    assert_eq!(contacts[0].name, "Ana do produto");
    assert!(bia.b.name_contact(&ana_code, &"x".repeat(61)).is_err());
    ana.b.name_contact(&code, "Bia").unwrap();
    assert_eq!(ana.b.members(&n.id).unwrap()[0].name, "Bia");

    // Promoted to editor, Bia can write.
    ana.b.set_member_role(&n.id, &code, "editor").await.unwrap();
    until("Bia may edit", || {
        bia.b.note_writable(&note).unwrap_or(false)
    })
    .await;
    bia.b.set_note_text(&note, "# Ata\n\nagora edito").unwrap();
}

/// The master key changed on one computer: the other is told its account
/// was closed, joins the new one with the new phrase and keeps what only it
/// had written meanwhile.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_change_of_keys_on_one_computer_and_the_other_joining() {
    let (url, words, a, b, n) = one_vault_on_two("# Antes").await;
    // B stops hearing the server while A changes the keys.
    b.b.sync_disable().unwrap();
    b.b.set_note_text(&n.id, "# Antes\nescrito em B").unwrap();

    assert!(!a.b.master_rotation_pending().unwrap());
    let err = a.b.begin_master_rotation("senha errada").unwrap_err();
    assert_eq!(err.code, "wrong_password", "{err}");
    let new_words =
        a.b.begin_master_rotation("pão de queijo às três da tarde")
            .unwrap();
    assert_eq!(new_words.len(), 24);
    assert!(a.b.master_rotation_pending().unwrap());
    a.b.cancel_master_rotation().unwrap();
    assert!(!a.b.master_rotation_pending().unwrap());
    let new_words =
        a.b.begin_master_rotation("pão de queijo às três da tarde")
            .unwrap();
    assert_ne!(new_words, words);
    let err = a.b.confirm_master_rotation(&words.join(" ")).unwrap_err();
    assert_eq!(err.code, "wrong_recovery_phrase", "{err}");
    a.b.confirm_master_rotation(&new_words.join(" ")).unwrap();
    until("A online on the new account", || a.state() == "online").await;

    b.b.sync_enable(&url).unwrap();
    // The window hears it from the status the backend sends, without
    // asking the vault again (the connection itself only says it dropped).
    until("B told its account is closed", || {
        b.events
            .lock()
            .unwrap()
            .iter()
            .any(|e| matches!(e, UiEvent::Status(i) if i.account_closed))
    })
    .await;
    assert!(b.b.account_closed().unwrap());
    let err =
        b.b.relink_device(&words.join(" "), "cavalo correto bateria grampo")
            .await
            .unwrap_err();
    assert_eq!(err.code, "link_phrase_unknown", "{err}");
    // The new header goes up once the new account's manifest is all there.
    let deadline = Instant::now() + WAIT;
    loop {
        match b
            .b
            .relink_device(&new_words.join(" "), "cavalo correto bateria grampo")
            .await
        {
            Ok(()) => break,
            Err(e) if e.code == "link_phrase_unknown" && Instant::now() < deadline => {
                tokio::time::sleep(Duration::from_millis(100)).await
            }
            Err(e) => panic!("joining the new keys: {e:?}"),
        }
    }
    assert!(!b.b.sync_info().unwrap().account_closed);
    until("B online on the new account", || b.state() == "online").await;
    until("B's edit on A", || a.has(&n.id, "escrito em B")).await;
    until("nothing left to bring", || {
        b.b.carry_left()
            .map(|c| c.notes == 0 && c.files == 0)
            .unwrap_or(false)
    })
    .await;
    assert!(a.b.incoming_handovers().unwrap().is_empty());
}

/// "Apagar a conta" (phase 20, 8d2b) with sync on: a wrong password
/// deletes nothing; the right one deletes the account on the server,
/// erases this computer's vault and leaves a receipt; the account's other
/// computer hears the account is gone and erases its own vault without
/// asking the server again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn deleting_the_account_erases_this_computer_and_tells_the_other() {
    use quark_notes_desktop::account_delete::OnServer;
    let (url, _, a, b, n) = one_vault_on_two("# Diário\n\nanotado no A").await;
    until("B online", || b.state() == "online").await;
    until("the note on B", || b.has(&n.id, "anotado no A")).await;
    let account = a.b.fingerprint().unwrap();
    let downloads = tempfile::tempdir().unwrap();

    // A wrong password: nothing goes, on the server or here.
    let err =
        a.b.delete_account("senha errada", Some(downloads.path()))
            .await
            .unwrap_err();
    assert_eq!(err.code, "wrong_password", "{err}");
    assert_eq!(a.b.status(), "unlocked");
    assert!(a.has(&n.id, "anotado no A"));
    assert!(!b.b.sync_info().unwrap().account_deleted);
    assert_eq!(std::fs::read_dir(downloads.path()).unwrap().count(), 0);

    let report =
        a.b.delete_account("pão de queijo às três da tarde", Some(downloads.path()))
            .await
            .unwrap();
    let OnServer::Deleted(counts) = report.on_server else {
        panic!("the server did not delete it now: {report:?}");
    };
    assert!(counts.notes >= 1, "{counts:?}");
    assert_eq!(counts.devices, 2, "{counts:?}");
    // This computer's vault is gone, folder and all.
    assert!(report.erased.folder_removed, "{report:?}");
    assert!(!a.b.dir().exists());
    assert_eq!(a.b.status(), "none");
    // The receipt is in Downloads and says what was deleted.
    let saved = report.receipt.clone().expect("receipt saved");
    assert!(saved.starts_with(&downloads.path().display().to_string()));
    let text = std::fs::read_to_string(&saved).unwrap();
    assert_eq!(text, report.receipt_text);
    let receipt: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(receipt["format"], "quark-notes/comprovante-exclusao/v1");
    assert_eq!(receipt["server"], url.as_str());
    assert_eq!(receipt["on_server"]["state"], "deleted");
    assert_eq!(receipt["on_server"]["devices"], 2);
    assert_eq!(receipt["on_this_device"]["folder_removed"], true);
    assert_eq!(receipt["stays"].as_array().unwrap().len(), 3);
    let id = receipt["account"].as_str().unwrap();
    assert_eq!(id.len(), 32, "{id}");
    // The receipt names the account, not the fingerprint people compare.
    assert_ne!(id, account);

    // B hears that the account is gone; deleting there asks no server.
    until("B told", || {
        b.b.sync_info().map(|i| i.account_deleted).unwrap_or(false)
    })
    .await;
    assert!(
        b.events
            .lock()
            .unwrap()
            .iter()
            .any(|e| matches!(e, UiEvent::Status(i) if i.account_deleted))
    );
    let other =
        b.b.delete_account("cavalo correto bateria grampo", None)
            .await
            .unwrap();
    assert_eq!(other.on_server, OnServer::DeletedBefore);
    assert!(other.receipt.is_none());
    assert_eq!(
        other.receipt_error.as_ref().map(|m| m.code),
        Some("export_no_folder")
    );
    assert!(other.receipt_text.contains("deleted_before"));
    assert!(!b.b.dir().exists());
}

/// A vault that never synced: deleting erases only this computer's vault,
/// and the receipt says the server keeps nothing of it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn deleting_a_vault_that_never_synced_stays_on_this_computer() {
    use quark_notes_desktop::account_delete::OnServer;
    let a = pc();
    a.b.create("pão de queijo às três da tarde").unwrap();
    a.b.create_note(None, "doc").unwrap();
    // The app's language sits beside the vault, and goes with it.
    std::fs::write(a.b.dir().join("idioma.json"), "\"pt-BR\"").unwrap();
    std::fs::write(a.b.dir().join("idioma.json.novo"), "\"en\"").unwrap();
    // So does the choice about new versions.
    a.b.set_updates_auto(false).unwrap();
    let downloads = tempfile::tempdir().unwrap();
    let report =
        a.b.delete_account("pão de queijo às três da tarde", Some(downloads.path()))
            .await
            .unwrap();
    assert_eq!(report.on_server, OnServer::NoSync);
    assert!(
        report.erased.removed.iter().any(|f| f == "idioma.json"),
        "{report:?}"
    );
    assert!(
        report
            .erased
            .removed
            .iter()
            .any(|f| f == "atualizacao.json"),
        "{report:?}"
    );
    assert!(report.erased.left.is_empty(), "{report:?}");
    assert!(!a.b.dir().exists());
    let receipt: serde_json::Value = serde_json::from_str(&report.receipt_text).unwrap();
    assert_eq!(receipt["on_server"]["state"], "no_sync");
    assert!(receipt["server"].is_null());
    assert!(report.receipt.is_some());
}

/// With sync on but no server to answer, nothing is deleted: the vault
/// stays, so the person can try again once online.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn deleting_without_the_server_deletes_nothing() {
    let gone = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("ws://{}/v1/sync", gone.local_addr().unwrap());
    drop(gone);
    let a = pc();
    a.finished_vault();
    let n = a.b.create_note(None, "doc").unwrap();
    a.b.sync_enable(&url).unwrap();
    let downloads = tempfile::tempdir().unwrap();
    let err =
        a.b.delete_account("pão de queijo às três da tarde", Some(downloads.path()))
            .await
            .unwrap_err();
    assert_eq!(err.code, "account_delete_offline", "{err}");
    assert_eq!(a.b.status(), "unlocked");
    assert!(a.b.read_note(&n.id).is_ok());
    // Sync turned off is not "never synced": the server may still keep
    // the account, so nothing goes until sync is on again.
    a.b.sync_disable().unwrap();
    let err =
        a.b.delete_account("pão de queijo às três da tarde", Some(downloads.path()))
            .await
            .unwrap_err();
    assert_eq!(err.code, "account_delete_sync_off", "{err}");
    assert!(a.b.read_note(&n.id).is_ok());
    assert_eq!(std::fs::read_dir(downloads.path()).unwrap().count(), 0);
}

/// A deletion is one server's word: the account's other computer, moved
/// to another server afterwards, no longer reads as deleted, and deleting
/// there asks the new server, which deletes what it keeps.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_deletion_heard_from_one_server_does_not_count_on_another() {
    use quark_notes_desktop::account_delete::OnServer;
    let (_, _, a, b, _) = one_vault_on_two("# Nota").await;
    until("B online", || b.state() == "online").await;
    a.b.delete_account("pão de queijo às três da tarde", None)
        .await
        .unwrap();
    until("B told", || {
        b.b.sync_info().map(|i| i.account_deleted).unwrap_or(false)
    })
    .await;
    let other = serve().await;
    assert!(!b.b.sync_enable(&other).unwrap().account_deleted);
    until("B online on the other server", || b.state() == "online").await;
    assert!(!b.b.sync_info().unwrap().account_deleted);
    let report =
        b.b.delete_account("cavalo correto bateria grampo", None)
            .await
            .unwrap();
    let OnServer::Deleted(counts) = report.on_server else {
        panic!("the other server was not asked: {report:?}");
    };
    assert_eq!(counts.devices, 1, "{counts:?}");
}
