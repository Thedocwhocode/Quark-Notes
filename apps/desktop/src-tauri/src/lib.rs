//! Tauri shell: wires the window's `invoke` calls to [`backend::Backend`].
//! Blocking work (key derivation, SQLite, the engine) runs off the UI thread.

pub mod account_delete;
pub mod ask;
pub mod backend;
pub mod citeid;
pub mod cover;
pub mod everything;
pub mod idle;
pub mod keys;
pub mod locale;
pub mod meeting;
#[cfg(feature = "microfone")]
mod mic;
pub mod msg;
pub mod notices;
pub mod retraction;
pub mod semantic;
pub mod sensitive;
pub mod shortcut;
pub mod site;
pub mod sync;
pub mod tasks;
pub mod updates;
pub mod voice;
pub mod zotero;

use std::sync::Arc;

use ask::AskStatus;
use backend::{Backend, CanvasElement, CmdResult, FolderDto, Secret};
use msg::Msg;
use qn_core::{
    Contact, Graph, GraphFilter, KdfParams, NoteContent, NoteSummary, PdfHit, Playground,
    Referrers, Related, SearchHit, TextEdit,
};
use qn_engine_client::{EngineClient, FunctionInfo, Rendered};
use semantic::{SemanticModel, SemanticStatus};
use sync::{IncomingShareDto, MemberDto, SyncInfo};
use tauri::{Emitter, Manager, State};
use voice::VoiceStatus;

type B<'a> = State<'a, Arc<Backend>>;

/// Runs `f` on the blocking pool with a clone of the backend.
async fn blocking<T: Send + 'static>(
    b: &B<'_>,
    f: impl FnOnce(&Arc<Backend>) -> CmdResult<T> + Send + 'static,
) -> CmdResult<T> {
    let backend = Arc::clone(b.inner());
    tauri::async_runtime::spawn_blocking(move || f(&backend))
        .await
        .map_err(Msg::internal)?
}

/// Whether there is a vault and whether it is open: "none", "locked", "unlocked", or
/// "words_unchecked" when it is open but its 24 words were never typed back.
#[tauri::command]
async fn vault_status(b: B<'_>) -> CmdResult<&'static str> {
    blocking(&b, |b| Ok(b.status())).await
}
/// Creates the vault with `password` and opens it. Returns the recovery phrase, word by
/// word, for the window to show once.
#[tauri::command]
async fn vault_create(b: B<'_>, password: Secret) -> CmdResult<backend::Words> {
    blocking(&b, move |b| b.create(password.expose())).await
}
/// Takes the 24 words typed back from the paper; wrong ones count toward the same wait
/// as wrong passwords.
#[tauri::command]
async fn vault_check_words(b: B<'_>, phrase: Secret) -> CmdResult<()> {
    blocking(&b, move |b| b.check_words(phrase.expose())).await
}
/// New 24 words for a vault whose first ones were never checked, in place of them.
#[tauri::command]
async fn vault_replace_unchecked_words(b: B<'_>, password: Secret) -> CmdResult<backend::Words> {
    blocking(&b, move |b| b.replace_unchecked_words(password.expose())).await
}
/// Opens the vault with its password and starts sync if this vault has it on. A wrong
/// password counts toward the wait between tries.
#[tauri::command]
async fn vault_unlock(b: B<'_>, password: Secret) -> CmdResult<()> {
    blocking(&b, move |b| b.unlock(password.expose())).await
}
/// Opens the vault with the recovery phrase and makes `new_password` its password;
/// wrong phrases count toward the same wait as wrong passwords.
#[tauri::command]
async fn vault_recover(b: B<'_>, phrase: Secret, new_password: Secret) -> CmdResult<()> {
    blocking(&b, move |b| {
        b.recover(phrase.expose(), new_password.expose())
    })
    .await
}
/// Locks the vault: stops sync, ends the assistant's session and wipes the keys from memory.
#[tauri::command]
async fn vault_lock(b: B<'_>) -> CmdResult<()> {
    blocking(&b, |b| {
        b.lock();
        Ok(())
    })
    .await
}
/// The person did something in the window: the count to close the vault
/// when unused starts again. Off the main thread: when the wait had already
/// run out (a computer that just woke), the touch closes the vault itself.
#[tauri::command]
async fn vault_touch(b: B<'_>) -> CmdResult<()> {
    b.idle_touch();
    Ok(())
}
/// This version of the app and where a newer one stands (`updates.rs`).
#[tauri::command]
async fn update_view(app: tauri::AppHandle, b: B<'_>) -> CmdResult<updates::UpdateView> {
    blocking(&b, move |b| Ok(updates::view(&app, b))).await
}
/// Looks for a newer version: at once when the person `asked`, or only when
/// it is time and allowed.
#[tauri::command]
async fn update_look(
    app: tauri::AppHandle,
    b: B<'_>,
    asked: bool,
) -> CmdResult<updates::UpdateView> {
    updates::look(&app, b.inner(), asked).await
}
/// Keeps whether the app looks for new versions by itself.
#[tauri::command]
async fn update_set_auto(b: B<'_>, auto: bool) -> CmdResult<()> {
    blocking(&b, move |b| b.set_updates_auto(auto)).await
}
/// Downloads the version found and checks its signature, telling the
/// percentage on `progress`.
#[tauri::command]
async fn update_download(
    app: tauri::AppHandle,
    b: B<'_>,
    progress: tauri::ipc::Channel<u8>,
) -> CmdResult<()> {
    updates::download(&app, b.inner(), |p| {
        let _ = progress.send(p);
    })
    .await
}
/// Installs the downloaded version, closes the vault and opens the app again.
#[tauri::command]
async fn update_install(app: tauri::AppHandle, b: B<'_>) -> CmdResult<()> {
    blocking(&b, move |b| updates::install(&app, b)).await
}
/// This device's wait in minutes before the vault closes by itself; 0 is never.
#[tauri::command]
async fn vault_idle_minutes(b: B<'_>) -> CmdResult<u32> {
    blocking(&b, |b| b.idle_minutes()).await
}
/// Keeps this device's wait before the vault closes by itself.
#[tauri::command]
async fn vault_set_idle_minutes(b: B<'_>, minutes: u32) -> CmdResult<()> {
    blocking(&b, move |b| b.set_idle_minutes(minutes)).await
}
/// Changes the vault's password; asks for the current one, and wrong answers count
/// toward the same wait as at the door.
#[tauri::command]
async fn change_password(
    b: B<'_>,
    current_password: Secret,
    new_password: Secret,
) -> CmdResult<()> {
    blocking(&b, move |b| {
        b.change_password(current_password.expose(), new_password.expose())
    })
    .await
}
/// Grades a candidate password for the strength meter. Runs here, not in
/// the window, so the meter and the rule that refuses a password are the
/// same code.
#[tauri::command]
async fn password_check(password: Secret) -> CmdResult<backend::PasswordCheckDto> {
    Ok(backend::password_check(password.expose()))
}
/// The interface language picked earlier, read before the window draws.
#[tauri::command]
async fn locale_get(b: B<'_>) -> CmdResult<Option<String>> {
    blocking(&b, |b| Ok(b.locale())).await
}
/// A number for this window page, higher than any page before it in this run,
/// so [`locale_set`] can tell an old page's language choice from a newer one.
#[tauri::command]
async fn locale_epoch(b: B<'_>) -> CmdResult<u64> {
    Ok(b.locale_epoch())
}
/// Keeps the language choice for the next launch, unless a newer page or a later
/// choice on the same page (`epoch`, then `seq`) already wrote one.
#[tauri::command]
async fn locale_set(b: B<'_>, locale: String, epoch: u64, seq: u64) -> CmdResult<()> {
    blocking(&b, move |b| b.set_locale(&locale, epoch, seq)).await
}
/// The fingerprint of this vault's public identity, for comparing with a contact out of band.
#[tauri::command]
async fn identity_fingerprint(b: B<'_>) -> CmdResult<String> {
    blocking(&b, |b| b.fingerprint()).await
}
/// Every folder of the vault, in the order the store keeps them.
#[tauri::command]
async fn folders_list(b: B<'_>) -> CmdResult<Vec<FolderDto>> {
    blocking(&b, |b| b.folders()).await
}
/// Makes a folder at the end of the list, inside `parent_id` when given.
#[tauri::command]
async fn folder_create(b: B<'_>, name: String, parent_id: Option<String>) -> CmdResult<FolderDto> {
    blocking(&b, move |b| b.create_folder(&name, parent_id.as_deref())).await
}
/// Renames a folder, after the same checks as a new name; tells sync to push.
#[tauri::command]
async fn folder_rename(b: B<'_>, id: String, name: String) -> CmdResult<FolderDto> {
    blocking(&b, move |b| b.rename_folder(&id, &name)).await
}
/// Sets a folder's icon and color (`None` takes either off); refused when the window
/// could not draw them.
#[tauri::command]
async fn folder_set_style(
    b: B<'_>,
    id: String,
    icon: Option<String>,
    color: Option<String>,
) -> CmdResult<FolderDto> {
    blocking(&b, move |b| {
        b.set_folder_style(&id, icon.as_deref(), color.as_deref())
    })
    .await
}
/// Deletes a folder; its notes go to the root and its sub-folders move up.
#[tauri::command]
async fn folder_delete(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.delete_folder(&id)).await
}
/// Marks a folder sensitive, or takes its mark off: every note in it, at
/// any depth, opens only after the password is asked again. Taking a mark
/// off a guarded folder needs those notes open.
#[tauri::command]
async fn folder_sensitive_set(b: B<'_>, id: String, on: bool) -> CmdResult<FolderDto> {
    blocking(&b, move |b| b.folder_sensitive_set(&id, on)).await
}
/// Marks a note sensitive, or takes its own mark off; taking a mark off a
/// guarded note needs the sensitive notes open.
#[tauri::command]
async fn note_sensitive_set(b: B<'_>, id: String, on: bool) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| b.note_sensitive_set(&id, on)).await
}
/// Opens the notes marked sensitive with the vault's password, for a few
/// minutes of use; a wrong one counts toward the wait between tries.
#[tauri::command]
async fn sensitive_unlock(b: B<'_>, password: Secret) -> CmdResult<()> {
    blocking(&b, move |b| b.sensitive_unlock(password.expose())).await
}
/// Whether the notes marked sensitive are open now.
#[tauri::command]
async fn sensitive_status(b: B<'_>) -> CmdResult<bool> {
    Ok(b.sensitive_open())
}
/// Up to `limit` lines of the access diary, newest first (phase 20, 8c).
#[tauri::command]
async fn access_log(
    b: B<'_>,
    before: Option<i64>,
    limit: u32,
) -> CmdResult<Vec<sensitive::AccessLineDto>> {
    b.access_log(before, limit)
}
/// Checks the access diary's chain.
#[tauri::command]
async fn access_log_check(b: B<'_>) -> CmdResult<sensitive::AccessCheckDto> {
    b.access_log_check()
}
/// Closes the notes marked sensitive now.
#[tauri::command]
async fn sensitive_lock(b: B<'_>) -> CmdResult<()> {
    b.sensitive_lock();
    Ok(())
}
/// The notes outside the trash: all of them with no `folder`, the ones in no folder
/// with `Some("")`, otherwise the ones in that folder.
#[tauri::command]
async fn notes_list(b: B<'_>, folder: Option<String>) -> CmdResult<Vec<NoteSummary>> {
    blocking(&b, move |b| b.notes(folder.as_deref())).await
}
/// The notes in the trash.
#[tauri::command]
async fn notes_trashed(b: B<'_>) -> CmdResult<Vec<NoteSummary>> {
    blocking(&b, |b| b.trashed()).await
}
/// A new empty note of `kind` ("doc", "canvas", "table", "mindmap", "dashboard", "code",
/// "matrix", "screening" or "manuscript") in `folder_id`; any other kind is refused.
#[tauri::command]
async fn note_create(b: B<'_>, folder_id: Option<String>, kind: String) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| b.create_note(folder_id.as_deref(), &kind)).await
}
/// A new text note titled `title`, in the folder of the note `from` where a `[[`
/// link to a note that does not exist yet was typed.
#[tauri::command]
async fn note_create_linked(b: B<'_>, from: String, title: String) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| b.create_linked_note(&from, &title)).await
}
/// The notes among `ids` this vault holds, with their current titles, for the links
/// the editor shows (at most 500 at once); an id left out is a note you don't have.
#[tauri::command]
async fn note_link_titles(b: B<'_>, ids: Vec<String>) -> CmdResult<Vec<NoteSummary>> {
    blocking(&b, move |b| b.link_titles(&ids)).await
}
/// The note outside the trash titled `title` (case and spaces aside), other than
/// `except`: the `[[` menu links it in place of offering to make a new one.
#[tauri::command]
async fn note_titled(b: B<'_>, title: String, except: String) -> CmdResult<Option<NoteSummary>> {
    blocking(&b, move |b| b.note_titled(&title, &except)).await
}
/// The notes that link to note `id` (at most 200 listed, with the total), each
/// with up to three passages around its links.
#[tauri::command]
async fn note_references(b: B<'_>, id: String) -> CmdResult<Referrers> {
    blocking(&b, move |b| b.linked_references(&id)).await
}
/// The notes that read like text note `id` and are not linked with it yet
/// (phase 18, deliverable 5); none while semantic search is off.
#[tauri::command]
async fn note_related(b: B<'_>, id: String) -> CmdResult<Option<Related>> {
    blocking(&b, move |b| b.related_notes(&id)).await
}
/// Stops suggesting note `other` as a link for note `id` on this device.
#[tauri::command]
async fn note_related_dismiss(b: B<'_>, id: String, other: String) -> CmdResult<()> {
    blocking(&b, move |b| b.dismiss_related(&id, &other)).await
}
/// The text notes that name note `id` by its title without linking to it,
/// each with up to three passages, for the "turn into a link" buttons.
#[tauri::command]
async fn note_mentions(b: B<'_>, id: String) -> CmdResult<Referrers> {
    blocking(&b, move |b| b.unlinked_mentions(&id)).await
}
/// The whole-vault graph, laid out: the notes in `folder` ("" for those outside
/// any folder; its sub-folders too), of `kinds` (empty for every kind) and edited
/// since `since` (ms), with their links. At most 20,000 notes, the most linked.
#[tauri::command]
async fn graph_vault(
    b: B<'_>,
    folder: Option<String>,
    kinds: Vec<String>,
    since: Option<i64>,
) -> CmdResult<Graph> {
    blocking(&b, move |b| {
        let kinds = kinds
            .iter()
            .map(|k| backend::note_kind(k))
            .collect::<CmdResult<_>>()?;
        b.vault_graph(&GraphFilter {
            folder,
            kinds,
            since,
        })
    })
    .await
}
/// The graph of note `id`, laid out: the notes up to `steps` (1 or 2) links away.
#[tauri::command]
async fn graph_note(b: B<'_>, id: String, steps: u8) -> CmdResult<Graph> {
    blocking(&b, move |b| b.note_graph(&id, steps)).await
}
/// Turns the unlinked mention of note `target` that starts at byte `at` of
/// text note `src` into a link; refused when the mention is no longer there.
#[tauri::command]
async fn note_link_mention(
    b: B<'_>,
    src: String,
    target: String,
    at: usize,
) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| b.link_mention(&src, &target, at)).await
}
/// A note's summary, its text and the version the editor sends back with its edits.
#[tauri::command]
async fn note_read(b: B<'_>, id: String) -> CmdResult<NoteContent> {
    blocking(&b, move |b| b.read_note(&id)).await
}
/// A note beside what the sync server would receive for it (the playground): the
/// envelope is built and checked by the real sealing path, and nothing is sent.
#[tauri::command]
async fn note_playground(b: B<'_>, id: String) -> CmdResult<Playground> {
    blocking(&b, move |b| b.playground(&id)).await
}
/// Applies the editor's edits, made on the text at version `base`, and returns the new
/// summary with the version the editor now shows.
#[tauri::command]
async fn note_edit(
    b: B<'_>,
    id: String,
    base: String,
    edits: Vec<TextEdit>,
) -> CmdResult<backend::Edited> {
    blocking(&b, move |b| b.edit_note_at(&id, &base, &edits)).await
}
/// Reads a BibTeX, RIS or CSL-JSON text into one note per new reference in `folder_id`,
/// and reports what was added and what was skipped.
#[tauri::command]
async fn references_import(
    b: B<'_>,
    folder_id: Option<String>,
    text: String,
) -> CmdResult<qn_core::ImportReport> {
    blocking(&b, move |b| {
        b.import_references(folder_id.as_deref(), &text)
    })
    .await
}
/// The references of `folder` (or of the whole vault) as text in `format`;
/// a guarded note's record goes in only with `guarded`, the person's yes.
#[tauri::command]
async fn references_export(
    b: B<'_>,
    folder: Option<String>,
    format: String,
    guarded: Option<bool>,
) -> CmdResult<backend::ReferencesText> {
    blocking(&b, move |b| {
        b.export_references(folder.as_deref(), &format, guarded.unwrap_or(false))
    })
    .await
}
/// "Conferir referências": the `.cite` calls of a note's text checked
/// against the library, with the references of `folder` never cited;
/// `shut` when the window shows the sensitive notes closed.
#[tauri::command]
async fn references_check(
    b: B<'_>,
    text: String,
    folder: Option<String>,
    shut: Option<bool>,
) -> CmdResult<qn_core::CitationCheck> {
    blocking(&b, move |b| {
        b.check_citations(&text, folder.as_deref(), shut.unwrap_or(false))
    })
    .await
}
/// Saves the export as a file in the Downloads folder, under a name not
/// taken there, and says where it went and how many guarded notes' records
/// it left out; they go in only with `guarded`, the person's yes.
#[tauri::command]
async fn references_save(
    app: tauri::AppHandle,
    b: B<'_>,
    folder: Option<String>,
    format: String,
    name: String,
    guarded: Option<bool>,
) -> CmdResult<backend::SavedExport> {
    let dir = downloads(&app)?;
    blocking(&b, move |b| {
        let out = b.export_references(folder.as_deref(), &format, guarded.unwrap_or(false))?;
        let path = backend::save_export(&dir, &name, &out.text)?;
        Ok(backend::SavedExport {
            path: path.display().to_string(),
            left_out: out.left_out,
        })
    })
    .await
}

/// "Exportar como site" (phase 19, deliverable 2): the text notes `ids`
/// rendered as pages, with links between them rewritten and links to any
/// other note turned into `unpublished`. The window cleans and builds them.
/// A sensitive note goes in only with `guarded`, the person's yes, which
/// needs the drawer open (phase 20, 8b2b).
#[tauri::command]
async fn site_pages(
    b: B<'_>,
    ids: Vec<String>,
    unpublished: String,
    untitled: String,
    guarded: Option<bool>,
) -> CmdResult<site::SitePages> {
    let guarded = guarded.unwrap_or(false);
    blocking(&b, move |b| {
        b.site_pages(&ids, &unpublished, &untitled, guarded)
    })
    .await
}
/// "Exportar tudo" (phase 20, deliverable 8d): every note, its files and
/// the references written to a new folder in Downloads in open formats;
/// the sensitive notes go in only with `guarded`, which needs the drawer
/// open.
#[tauri::command]
async fn export_everything(
    app: tauri::AppHandle,
    b: B<'_>,
    guarded: Option<bool>,
) -> CmdResult<everything::ExportedAll> {
    let dir = downloads(&app)?;
    blocking(&b, move |b| {
        b.export_everything(&dir, guarded.unwrap_or(false))
    })
    .await
}
/// "Apagar a conta" (phase 20, deliverable 8d2b): with the vault's
/// password, the account deleted on the sync server, this device's vault
/// erased and a receipt saved in Downloads (shown in the window when there
/// is no Downloads folder to save it in).
#[tauri::command]
async fn account_delete(
    app: tauri::AppHandle,
    b: B<'_>,
    password: Secret,
) -> CmdResult<account_delete::AccountDeleteReport> {
    let dir = downloads(&app).ok();
    b.inner()
        .delete_account(password.expose(), dir.as_deref())
        .await
}
/// Saves the finished site to a new folder in Downloads and says where.
#[tauri::command]
async fn site_save(
    app: tauri::AppHandle,
    b: B<'_>,
    files: Vec<site::SiteFile>,
) -> CmdResult<String> {
    let dir = downloads(&app)?;
    blocking(&b, move |_| {
        site::save_site(&dir, &files).map(|p| p.display().to_string())
    })
    .await
}

/// The QR code of `text` as SVG, for the preview (phase 13, deliverable 6).
/// Made on a worker thread, so a long text does not hold up the window.
#[tauri::command]
async fn qr_svg(text: String, level: String) -> CmdResult<String> {
    tauri::async_runtime::spawn_blocking(move || backend::qr_code(&text, &level).map(|q| q.svg()))
        .await
        .map_err(Msg::internal)?
}

/// The QR code of `text` as PNG bytes, for copying as a picture. The bytes
/// go as the raw answer, not as a JSON list of numbers.
#[tauri::command]
async fn qr_png(text: String, level: String) -> CmdResult<tauri::ipc::Response> {
    let png = tauri::async_runtime::spawn_blocking(move || {
        backend::qr_code(&text, &level).map(|q| q.png())
    })
    .await
    .map_err(Msg::internal)??;
    Ok(tauri::ipc::Response::new(png))
}

/// Saves the QR code of `text` in the Downloads folder as "qrcode.svg" or
/// "qrcode.png" (`format`), under a name not taken there, and says where.
#[tauri::command]
async fn qr_save(
    app: tauri::AppHandle,
    text: String,
    level: String,
    format: String,
) -> CmdResult<String> {
    let dir = downloads(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let qr = backend::qr_code(&text, &level)?;
        backend::save_qr(&dir, &qr, &format).map(|p| p.display().to_string())
    })
    .await
    .map_err(Msg::internal)?
}

/// A file sent as the raw body, not as JSON, so a large one does not cross
/// as a list of numbers, with its headers: `x-nota` (the note), `x-pasta`
/// (the folder) and `x-nome` (the file's name). Names come URI-encoded,
/// since headers are ASCII.
struct Upload {
    bytes: Vec<u8>,
    note: Option<String>,
    folder: Option<String>,
    name: String,
}

/// Reads an [`Upload`] from `request`, or the error the window shows when
/// the body is not raw bytes or a header is not readable.
fn upload(request: &tauri::ipc::Request<'_>) -> CmdResult<Upload> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err(Msg::new("attachment_not_bytes"));
    };
    let header = |key: &str| {
        backend::header_text(
            request
                .headers()
                .get(key)
                .map(tauri::http::HeaderValue::as_bytes),
        )
    };
    Ok(Upload {
        bytes: bytes.clone(),
        note: header("x-nota")?,
        folder: header("x-pasta")?,
        name: header("x-nome")?.unwrap_or_default(),
    })
}

/// Adds a PDF (see [`upload`]). With `x-nota` it is attached to that note;
/// without it, `x-pasta` (or none) is the folder where a new reference
/// note is made.
#[tauri::command]
async fn pdf_add(b: B<'_>, request: tauri::ipc::Request<'_>) -> CmdResult<qn_core::PdfAdded> {
    let up = upload(&request)?;
    blocking(&b, move |b| match up.note {
        Some(note) => b.attach_pdf(&note, &up.name, &up.bytes),
        None => b.add_pdf(up.folder.as_deref(), &up.name, &up.bytes),
    })
    .await
}
/// Attaches an image to the note named by `x-nota` (see [`upload`]); the
/// window has already turned it into a PNG, which the vault reads and
/// writes again before keeping (phase 20, deliverable 3b).
#[tauri::command]
async fn image_attach(b: B<'_>, request: tauri::ipc::Request<'_>) -> CmdResult<qn_core::PdfAdded> {
    let up = upload(&request)?;
    let note = up.note.ok_or_else(|| Msg::new("attachment_wrong_note"))?;
    blocking(&b, move |b| b.attach_image(&note, &up.name, &up.bytes)).await
}
/// The attachments of note `note_id`, oldest first.
#[tauri::command]
async fn attachments_list(b: B<'_>, note_id: String) -> CmdResult<Vec<qn_core::AttachmentInfo>> {
    blocking(&b, move |b| b.attachments(&note_id)).await
}
/// The files of note `note_id` still on their way from another device,
/// oldest first, each with how much of it came and whether its upload was
/// left unfinished.
#[tauri::command]
async fn attachments_incoming(
    b: B<'_>,
    note_id: String,
) -> CmdResult<Vec<qn_core::IncomingAttachment>> {
    blocking(&b, move |b| b.incoming_attachments(&note_id)).await
}
/// The person's Downloads folder, where every export lands; an error the
/// window can show when the system names none.
fn downloads(app: &tauri::AppHandle) -> CmdResult<std::path::PathBuf> {
    app.path()
        .download_dir()
        .map_err(|_| Msg::new("export_no_folder"))
}

/// The app's own folder for the antivirus' scratch files. Defender reads
/// its copy (and the app reads Defender's settings) from there, not from
/// the shared temporary folder, which on Windows may be open to other
/// users; the folder is made, private, only when Defender needs it.
fn antivirus_scratch(app: &tauri::AppHandle) -> CmdResult<std::path::PathBuf> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(Msg::internal)?
        .join("antivirus"))
}
/// The antivirus found on this computer, if any, and whether checking a
/// file may send it away (phase 14 deliverable 6). Defender's settings are
/// read each time, so the dialog says what holds now.
#[tauri::command]
async fn antivirus_info(app: tauri::AppHandle) -> CmdResult<Option<backend::AntivirusInfo>> {
    let scratch = antivirus_scratch(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        qn_antivirus::find(&scratch).map(|s| backend::AntivirusInfo {
            name: s.name(),
            may_send: s.may_send_away(),
        })
    })
    .await
    .map_err(Msg::internal)
}
/// Saves an opened copy of an attached PDF in the Downloads folder, under a
/// name not taken there, and says where it went. The copy is clean (no
/// scripts, actions, forms, links or embedded files) unless `original` asks
/// for the file as it was kept (phase 14 deliverable 5). With `scan`, the
/// copy is first shown to the computer's antivirus (deliverable 6), and
/// anything but a clean verdict is reported instead of saving; a check that
/// may send the file away runs only with `allow_send`.
#[tauri::command]
async fn attachment_save(
    app: tauri::AppHandle,
    b: B<'_>,
    id: String,
    original: bool,
    scan: bool,
    allow_send: bool,
) -> CmdResult<backend::SaveOutcome> {
    let dir = downloads(&app)?;
    let scratch = antivirus_scratch(&app)?;
    blocking(&b, move |b| {
        let (info, bytes) = b.attachment_copy(&id, !original)?;
        if scan {
            let found = qn_antivirus::find(&scratch);
            if let Some(stop) = backend::check_copy(found.as_ref(), allow_send, &bytes, &scratch) {
                return Ok(stop);
            }
        }
        let path =
            backend::save_attachment(&dir, &info.name, backend::ending_for(&info.mime), &bytes)?;
        Ok(backend::SaveOutcome::Saved {
            path: path.display().to_string(),
        })
    })
    .await
}
/// The clean copy of a PDF for the reader, as the raw answer: the bytes
/// stay in memory, never written to disk decrypted (phase 16, deliverable 1).
#[tauri::command]
async fn attachment_view(b: B<'_>, id: String) -> CmdResult<tauri::ipc::Response> {
    let bytes = blocking(&b, move |b| b.attachment_view(&id)).await?;
    Ok(tauri::ipc::Response::new(bytes))
}
/// The marks on a PDF, by page and from the top of each page down.
#[tauri::command]
async fn pdf_highlights(b: B<'_>, attachment: String) -> CmdResult<Vec<qn_core::Highlight>> {
    blocking(&b, move |b| b.pdf_highlights(&attachment)).await
}
/// Marks a passage of a PDF and makes a text note from it, with its
/// citation and page.
#[tauri::command]
async fn pdf_highlight_add(
    b: B<'_>,
    attachment: String,
    page: u32,
    rects: Vec<qn_core::HighlightRect>,
    text: String,
) -> CmdResult<qn_core::HighlightMade> {
    blocking(&b, move |b| {
        b.add_pdf_highlight(&attachment, page, &rects, &text)
    })
    .await
}
/// Takes a mark off a PDF; the note it made stays.
#[tauri::command]
async fn pdf_highlight_remove(b: B<'_>, attachment: String, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.remove_pdf_highlight(&attachment, &id)).await
}
/// The spaced review's queue now: the cards due and when the next one is.
#[tauri::command]
async fn review_queue(b: B<'_>) -> CmdResult<qn_core::ReviewQueue> {
    blocking(&b, move |b| b.review_queue()).await
}
/// Records an answer to a review card (1 again, 2 hard, 3 good, 4 easy) and
/// gives back the queue that follows (`None`: kept, but the queue could not
/// be read; the window reads it again).
#[tauri::command]
async fn review_answer(
    b: B<'_>,
    card: String,
    grade: u8,
) -> CmdResult<Option<qn_core::ReviewQueue>> {
    blocking(&b, move |b| b.review_answer(&card, grade)).await
}
/// Where the review schedule's weights stand: FSRS's defaults or fitted
/// to the answers, and how many answers a fit could learn from.
#[tauri::command]
async fn review_weights(b: B<'_>) -> CmdResult<qn_core::ReviewWeights> {
    blocking(&b, move |b| b.review_weights()).await
}
/// Fits the review schedule's weights to the answers so far.
#[tauri::command]
async fn review_fit(b: B<'_>) -> CmdResult<qn_core::ReviewWeights> {
    blocking(&b, move |b| b.review_fit()).await
}
/// Sets the review schedule back to FSRS's default weights.
#[tauri::command]
async fn review_reset_weights(b: B<'_>) -> CmdResult<qn_core::ReviewWeights> {
    blocking(&b, move |b| b.review_reset_weights()).await
}
/// The marks of a PDF that are review cards.
#[tauri::command]
async fn review_marks(b: B<'_>, attachment: String) -> CmdResult<Vec<String>> {
    blocking(&b, move |b| b.review_marks(&attachment)).await
}
/// Makes a mark of a PDF a review card (`on`) or takes it out.
#[tauri::command]
async fn review_set(b: B<'_>, attachment: String, mark: String, on: bool) -> CmdResult<()> {
    blocking(&b, move |b| b.set_review(&attachment, &mark, on)).await
}
/// The file and page a note made from a mark came from, if it was.
#[tauri::command]
async fn note_pdf_source(b: B<'_>, note_id: String) -> CmdResult<Option<qn_core::PdfSource>> {
    blocking(&b, move |b| b.pdf_source(&note_id)).await
}
/// Erases an attachment for good, here and on the account's other devices.
#[tauri::command]
async fn attachment_remove(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.remove_attachment(&id)).await
}
/// Moves a note to another folder, or out of any with `None`.
#[tauri::command]
async fn note_move(b: B<'_>, id: String, folder_id: Option<String>) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| b.move_note(&id, folder_id.as_deref())).await
}
/// Pins a note to the top of its list, or unpins it.
#[tauri::command]
async fn note_pin(b: B<'_>, id: String, pinned: bool) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| b.pin_note(&id, pinned)).await
}
/// Moves a note to the trash.
#[tauri::command]
async fn note_trash(b: B<'_>, id: String) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| b.trash_note(&id)).await
}
/// Takes a note back out of the trash.
#[tauri::command]
async fn note_restore(b: B<'_>, id: String) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| b.restore_note(&id)).await
}
/// Deletes a note for good; only a note already in the trash.
#[tauri::command]
async fn note_purge(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.purge_note(&id)).await
}
/// Takes away a new note left with nothing in it; false when it stays.
#[tauri::command]
async fn note_discard(b: B<'_>, id: String, made_in: Option<String>) -> CmdResult<bool> {
    blocking(&b, move |b| b.discard_note(&id, made_in.as_deref())).await
}
/// The search bar: notes found by their words, and by meaning too once the
/// semantic model is ready; `shut` when the window shows the sensitive
/// notes closed.
#[tauri::command]
async fn search(b: B<'_>, query: String, shut: Option<bool>) -> CmdResult<Vec<SearchHit>> {
    blocking(&b, move |b| b.search_as(&query, shut.unwrap_or(false))).await
}
/// The cover templates: the app's, then the account's.
#[tauri::command]
async fn cover_templates(b: B<'_>) -> CmdResult<Vec<qn_core::CoverTemplate>> {
    blocking(&b, |b| b.cover_templates()).await
}
/// Keeps a template the person wrote: a new one without `id`.
#[tauri::command]
async fn cover_save(
    b: B<'_>,
    id: Option<String>,
    name: String,
    kind: qn_core::CoverKind,
    source: String,
) -> CmdResult<qn_core::CoverTemplate> {
    blocking(&b, move |b| {
        b.cover_save(id.as_deref(), &name, kind, &source)
    })
    .await
}
/// Deletes one of the account's cover templates; notes that used it take the default
/// cover again.
#[tauri::command]
async fn cover_delete(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.cover_delete(&id)).await
}
/// Note `id`'s cover: what was chosen and the template in effect.
#[tauri::command]
async fn note_cover(b: B<'_>, id: String) -> CmdResult<qn_core::NoteCover> {
    blocking(&b, move |b| b.note_cover(&id)).await
}
/// Sets note `id`'s cover and returns the cover now in effect.
#[tauri::command]
async fn note_cover_set(
    b: B<'_>,
    id: String,
    choice: qn_core::CoverChoice,
) -> CmdResult<qn_core::NoteCover> {
    blocking(&b, move |b| b.note_cover_set(&id, &choice)).await
}
/// The covers of the notes of the list, drawn by the engine.
#[tauri::command]
async fn covers(
    b: B<'_>,
    ids: Vec<String>,
    ctx: qn_core::CoverContext,
) -> CmdResult<Vec<cover::CoverRendered>> {
    blocking(&b, move |b| b.covers(&ids, &ctx)).await
}
/// One note's cover from a template of the gallery, or from one being
/// written (`source` and `kind`), which is never kept.
#[tauri::command]
async fn cover_preview(
    b: B<'_>,
    id: String,
    template: Option<String>,
    source: Option<String>,
    kind: Option<qn_core::CoverKind>,
    ctx: qn_core::CoverContext,
) -> CmdResult<Option<cover::CoverRendered>> {
    blocking(&b, move |b| {
        let source = source
            .as_deref()
            .map(|s| (s, kind.unwrap_or(qn_core::CoverKind::Note)));
        b.cover_preview(&id, template.as_deref(), source, &ctx)
    })
    .await
}
/// The library's search inside the PDFs of the notes; `shut` when the
/// window shows the sensitive notes closed.
#[tauri::command]
async fn pdf_search(b: B<'_>, query: String, shut: Option<bool>) -> CmdResult<Vec<PdfHit>> {
    blocking(&b, move |b| b.search_pdfs_as(&query, shut.unwrap_or(false))).await
}
/// Where semantic search stands: model on disk, switched on, loaded, downloading,
/// and how many notes and PDFs are indexed.
#[tauri::command]
async fn semantic_status(b: B<'_>) -> CmdResult<SemanticStatus> {
    blocking(&b, |b| b.semantic_status()).await
}
/// Starts downloading a semantic search model (the chosen one when none is named) in
/// the background; it is checked against its pinned SHA-256, then chosen and switched on.
#[tauri::command]
async fn semantic_download(b: B<'_>, model: Option<SemanticModel>) -> CmdResult<()> {
    blocking(&b, move |b| b.semantic_download(model)).await
}
/// Switches semantic search to another model already on disk; the notes it has no
/// vectors for are indexed in the background.
#[tauri::command]
async fn semantic_choose(b: B<'_>, model: SemanticModel) -> CmdResult<()> {
    blocking(&b, move |b| b.semantic_choose(model)).await
}
/// Switches semantic search on or off; on, with the model on disk, also loads it and
/// starts the indexer. The switch holds for this session even if it cannot be saved.
#[tauri::command]
async fn semantic_enable(b: B<'_>, on: bool) -> CmdResult<()> {
    blocking(&b, move |b| b.semantic_enable(on)).await
}
/// Switches semantic search off and deletes the model files; the vectors stay in the vault.
#[tauri::command]
async fn semantic_remove(b: B<'_>) -> CmdResult<()> {
    blocking(&b, |b| b.semantic_remove()).await
}
/// Downloads EmbeddingGemma 2's image projector in the background; it is checked against
/// its pinned SHA-256, then the search by meaning starts reading the notes' images.
#[tauri::command]
async fn semantic_images_download(b: B<'_>) -> CmdResult<()> {
    blocking(&b, backend::Backend::semantic_images_download).await
}
/// Turns the reading of images on or off; on needs the projector on disk.
#[tauri::command]
async fn semantic_images(b: B<'_>, on: bool) -> CmdResult<()> {
    blocking(&b, move |b| b.semantic_images_enable(on)).await
}
/// Turns images off and deletes the projector; the images' vectors stay in the vault.
#[tauri::command]
async fn semantic_images_remove(b: B<'_>) -> CmdResult<()> {
    blocking(&b, backend::Backend::semantic_images_remove).await
}
/// Where "Pergunte às notas" stands: the local models and which is on disk or chosen,
/// the machine's memory and processors, and whether a model is ready or downloading.
#[tauri::command]
async fn ask_status(b: B<'_>) -> CmdResult<AskStatus> {
    blocking(&b, |b| b.ask_status()).await
}
/// Whether a cloud key is kept and the cloud is switched on, and which cloud model it uses.
#[tauri::command]
async fn cloud_status(b: B<'_>) -> CmdResult<ask::CloudStatus> {
    blocking(&b, |b| b.cloud_status()).await
}
/// Keeps the user's cloud key, encrypted in the vault; does not switch the cloud on.
/// The key is wiped from memory once kept.
#[tauri::command]
async fn cloud_set_key(b: B<'_>, key: String) -> CmdResult<()> {
    let key = zeroize::Zeroizing::new(key);
    blocking(&b, move |b| b.cloud_set_key(key)).await
}
/// Erases the cloud key and switches the cloud off.
#[tauri::command]
async fn cloud_forget_key(b: B<'_>) -> CmdResult<()> {
    blocking(&b, |b| b.cloud_forget_key()).await
}
/// Switches the cloud on or off; a job already running keeps the model it started with.
#[tauri::command]
async fn cloud_use(b: B<'_>, on: bool) -> CmdResult<()> {
    blocking(&b, move |b| b.cloud_use(on)).await
}
/// Starts downloading local model `id` in the background; it is checked against its
/// pinned SHA-256 and then chosen.
#[tauri::command]
async fn ask_download(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.ask_download(&id)).await
}
/// Stops the model download under way; one that lands before the file is in place
/// always wins.
#[tauri::command]
async fn ask_cancel_download(b: B<'_>) -> CmdResult<()> {
    blocking(&b, |b| {
        b.ask_cancel_download();
        Ok(())
    })
    .await
}
/// Switches to a local model already on disk; the next question starts it.
#[tauri::command]
async fn ask_choose(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.ask_choose(&id)).await
}
/// Deletes a local model's file; if it was the chosen one, nothing is chosen.
#[tauri::command]
async fn ask_remove(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.ask_remove(&id)).await
}
/// Loads the chosen model in the background so the first question does not wait.
#[tauri::command]
async fn ask_prepare(b: B<'_>) -> CmdResult<()> {
    blocking(&b, backend::Backend::ask_prepare).await
}
/// Answers `question` from the notes, in `conversation` or a new one. The text and the
/// passages arrive as events; only the citation numbers and the conversation come back here.
#[tauri::command]
async fn ask_question(
    b: B<'_>,
    question: String,
    conversation: Option<String>,
) -> CmdResult<ask::AskOutcome> {
    // Only the citation numbers cross back: the text and the passages
    // arrived as events, which a lock cuts off.
    blocking(&b, move |b| {
        b.ask_in(&question, conversation.as_deref())
            .map(|r| ask::AskOutcome::from(&r))
    })
    .await
}
/// Translates note `id` into `target` with the local model, as a new note in the same
/// folder, and returns its id. `job` lets the window stop this one alone.
#[tauri::command]
async fn note_translate(
    b: B<'_>,
    id: String,
    target: String,
    job: Option<u64>,
) -> CmdResult<ask::TranslateOutcome> {
    // Only the new note's id crosses back: the progress came as events,
    // which a lock cuts off. `job` is the window's tag for this one, so
    // its stop reaches nothing else.
    blocking(&b, move |b| b.note_translate_as(&id, &target, job)).await
}
/// Sketches note `id` as a Mermaid flowchart with the local model; the window puts it
/// on the board. Nothing is written to the vault.
#[tauri::command]
async fn note_diagram(
    b: B<'_>,
    id: String,
    board: Option<String>,
    job: Option<u64>,
) -> CmdResult<ask::DiagramOutcome> {
    // Only Mermaid text crosses back; the board stores it through its own
    // history, after taking a sensitive note's mark. `job` is the window's
    // tag for this one, so its stop reaches nothing else.
    blocking(&b, move |b| b.note_diagram_for(&id, board.as_deref(), job)).await
}
/// Turns `request` into checked board actions (connect, align, distribute, add) on
/// `shapes` of board `id` with the local model; the window carries them out. Nothing is written to the vault.
#[tauri::command]
async fn board_arrange(
    b: B<'_>,
    id: String,
    shapes: Vec<ask::BoardShape>,
    request: String,
    job: Option<u64>,
) -> CmdResult<ask::BoardOutcome> {
    // Only the list's kinds and words come in, and only checked actions go
    // back; the board carries them out through its own history. `job` is
    // the window's tag for this one, so its stop reaches nothing else.
    blocking(&b, move |b| b.board_arrange_as(&id, &shapes, &request, job)).await
}
/// Writes a draft from note `id` with one of the text tools (`summary`, `tasks`,
/// `passage`); nothing is written until the window keeps it.
#[tauri::command]
async fn note_tool(
    b: B<'_>,
    id: String,
    tool: String,
    request: Option<String>,
    job: Option<u64>,
) -> CmdResult<ask::ToolOutcome> {
    // Only the draft crosses back; nothing is written until the window
    // puts it in the note or asks for a new one. `job` is the window's tag
    // for this one, so its stop reaches nothing else.
    blocking(&b, move |b| {
        b.note_tool_as(&id, &tool, request.as_deref(), job)
    })
    .await
}
/// The articles of the library view, with the folders inside `folder`;
/// `shut` when the window shows the sensitive notes closed.
#[tauri::command]
async fn library_list(
    b: B<'_>,
    folder: Option<String>,
    shut: Option<bool>,
) -> CmdResult<Vec<ask::LibraryRow>> {
    blocking(&b, move |b| {
        b.library_list_as(folder.as_deref(), shut.unwrap_or(false))
    })
    .await
}
/// The article record of a reference note, for the panel beside its PDF.
#[tauri::command]
async fn reference_get(b: B<'_>, id: String) -> CmdResult<Option<ask::ReferenceView>> {
    blocking(&b, move |b| b.reference_get(&id)).await
}
/// The model reads the first pages of the note's PDF and fills the empty
/// fields of its record with what those pages print. `job` is the
/// window's tag for this one, so its stop reaches nothing else.
#[tauri::command]
async fn reference_read(b: B<'_>, id: String, job: Option<u64>) -> CmdResult<ask::ReferenceFilled> {
    blocking(&b, move |b| b.reference_read_as(&id, job)).await
}
/// Puts the DOI printed in the PDF on the record, when it has none.
#[tauri::command]
async fn reference_use_doi(b: B<'_>, id: String, doi: String) -> CmdResult<ask::ReferenceFilled> {
    blocking(&b, move |b| b.reference_use_doi(&id, &doi)).await
}
/// Looks the record's DOI up in Crossref or OpenAlex, after the person
/// said yes to sending it there, and fills the record's empty fields.
#[tauri::command]
async fn reference_lookup(
    b: B<'_>,
    id: String,
    service: String,
    doi: String,
) -> CmdResult<ask::ReferenceFilled> {
    blocking(&b, move |b| b.reference_lookup(&id, &service, &doi)).await
}
/// The library's reference with a DOI or PMID typed after "@", if any;
/// nothing leaves the computer.
#[tauri::command]
async fn reference_find_id(
    b: B<'_>,
    kind: String,
    id: String,
) -> CmdResult<Option<qn_core::CitedReference>> {
    blocking(&b, move |b| b.reference_find_id(&kind, &id)).await
}
/// Looks a DOI (Crossref or OpenAlex) or PMID (PubMed) up, after the
/// person said yes to sending it there, and makes its reference note.
#[tauri::command]
async fn reference_cite_id(
    b: B<'_>,
    kind: String,
    id: String,
    service: String,
) -> CmdResult<qn_core::CitedReference> {
    blocking(&b, move |b| b.reference_cite_id(&kind, &id, &service)).await
}
/// The saved retraction database (its day and size), the download under
/// way and the last failure.
#[tauri::command]
async fn retraction_status(b: B<'_>) -> CmdResult<retraction::RetractionStatus> {
    blocking(&b, |b| Ok(b.retraction_status())).await
}
/// Downloads the Retraction Watch database, after the person's yes in the
/// window; `today` is the person's day ("2026-12-11").
#[tauri::command]
async fn retraction_download(b: B<'_>, today: String) -> CmdResult<()> {
    blocking(&b, move |b| b.retraction_download(&today)).await
}
/// Stops the retraction database's download.
#[tauri::command]
async fn retraction_cancel(b: B<'_>) -> CmdResult<()> {
    blocking(&b, |b| {
        b.retraction_cancel();
        Ok(())
    })
    .await
}
/// Deletes the saved retraction database.
#[tauri::command]
async fn retraction_forget(b: B<'_>) -> CmdResult<()> {
    blocking(&b, |b| b.retraction_forget()).await
}
/// The retraction notices about the reference in note `id`, for its card.
#[tauri::command]
async fn retraction_notices(b: B<'_>, id: String) -> CmdResult<Vec<qn_cite::Notice>> {
    blocking(&b, move |b| b.retraction_notices(&id)).await
}
/// The structured summary of a reference note, if it has one.
#[tauri::command]
async fn summary_get(b: B<'_>, id: String) -> CmdResult<Option<ask::SummaryView>> {
    blocking(&b, move |b| b.summary_get(&id)).await
}
/// The model reads the first pages of the note's PDF into a structured
/// summary, in `outline` (by code) or the one the kind of study calls for.
#[tauri::command]
async fn summary_make(
    b: B<'_>,
    id: String,
    outline: Option<String>,
    job: Option<u64>,
) -> CmdResult<ask::SummaryMade> {
    blocking(&b, move |b| b.summary_make_as(&id, outline.as_deref(), job)).await
}
/// The model fills the empty cells of row `row` of matrix `id` from the
/// PDF of the row's article, each answer checked on its page (phase 16,
/// deliverable 2b).
#[tauri::command]
async fn matrix_fill(
    b: B<'_>,
    id: String,
    row: String,
    job: Option<u64>,
) -> CmdResult<ask::MatrixFilled> {
    blocking(&b, move |b| b.matrix_fill_as(&id, &row, job)).await
}
/// The person's correction of one field of the note's summary.
#[tauri::command]
async fn summary_correct(
    b: B<'_>,
    id: String,
    key: String,
    text: String,
) -> CmdResult<ask::SummaryView> {
    blocking(&b, move |b| b.summary_correct(&id, &key, &text)).await
}
/// This device's GROBID server, if one is set.
#[tauri::command]
async fn grobid_get(b: B<'_>) -> CmdResult<Option<ask::GrobidView>> {
    blocking(&b, move |b| b.grobid_get()).await
}
/// Keeps (or, with none, forgets) this device's GROBID server.
#[tauri::command]
async fn grobid_set(b: B<'_>, url: Option<String>) -> CmdResult<Option<ask::GrobidView>> {
    blocking(&b, move |b| b.grobid_set(url.as_deref())).await
}
/// Reads the first pages of the note's PDF with the GROBID server and
/// fills the record's empty fields; `host` is the server the window named
/// when it asked (for one on another computer).
#[tauri::command]
async fn reference_grobid(
    b: B<'_>,
    id: String,
    host: Option<String>,
) -> CmdResult<ask::ReferenceFilled> {
    blocking(&b, move |b| b.reference_grobid(&id, host.as_deref())).await
}
/// The collections of the Zotero on this computer ("Importar do Zotero"),
/// with those last imported into `folder_id`.
#[tauri::command]
async fn zotero_collections(
    b: B<'_>,
    folder_id: Option<String>,
) -> CmdResult<zotero::ZoteroLibrary> {
    blocking(&b, move |b| b.zotero_collections(folder_id.as_deref())).await
}
/// Imports the picked Zotero collections into `folder_id`, or brings up to
/// date the notes made from them before.
#[tauri::command]
async fn zotero_import(
    b: B<'_>,
    folder_id: Option<String>,
    keys: Vec<String>,
) -> CmdResult<qn_core::ZoteroReport> {
    blocking(&b, move |b| b.zotero_import(folder_id.as_deref(), &keys)).await
}
/// Keeps a text tool's draft as a new note beside note `id`, with a first and a last
/// line in `locale` saying which tool wrote it and from which note.
#[tauri::command]
async fn note_tool_save(
    b: B<'_>,
    id: String,
    tool: String,
    text: String,
    locale: String,
) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| b.note_tool_save(&id, &tool, &text, &locale)).await
}
/// "Resumir numa nota": the minutes of ended meeting `id` written by the local model
/// (never the cloud) into a new text note titled `title`, in `locale`.
#[tauri::command]
async fn meeting_summarize(
    b: B<'_>,
    id: String,
    title: String,
    locale: String,
    day: String,
    ms_of_day: u64,
    job: Option<u64>,
) -> CmdResult<NoteSummary> {
    // `job` is the window's tag for this one, so its stop reaches nothing else.
    blocking(&b, move |b| {
        b.meeting_summarize(&id, &title, &locale, (&day, ms_of_day), job)
    })
    .await
}
/// The assistant's conversations, most recent first; read as closed when
/// the window shows the sensitive notes closed (`shut`).
#[tauri::command]
async fn ask_conversations(b: B<'_>, shut: Option<bool>) -> CmdResult<Vec<qn_core::ChatSummary>> {
    blocking(&b, move |b| b.ask_conversations_as(shut.unwrap_or(false))).await
}
/// The messages of one conversation, oldest first; read as closed when
/// the window shows the sensitive notes closed (`shut`).
#[tauri::command]
async fn ask_conversation(
    b: B<'_>,
    id: String,
    shut: Option<bool>,
) -> CmdResult<Vec<qn_core::ChatMessage>> {
    blocking(&b, move |b| {
        b.ask_conversation_as(&id, shut.unwrap_or(false))
    })
    .await
}
/// Erases a conversation for good.
#[tauri::command]
async fn ask_delete_conversation(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.ask_delete_conversation(&id)).await
}
/// What a quick-entry line means, read as it is typed; nothing is kept.
#[tauri::command]
async fn tasks_parse(
    b: B<'_>,
    line: String,
    today: String,
    lang: String,
) -> CmdResult<qn_core::planner::QuickTask> {
    blocking(&b, move |b| b.tasks_parse(&line, &today, &lang)).await
}
/// Every task and project, in list order (the old trash is emptied first).
#[tauri::command]
async fn tasks_list(b: B<'_>, today: String) -> CmdResult<qn_core::TaskList> {
    blocking(&b, move |b| b.tasks_list(&today)).await
}
/// Adds a task from a quick-entry line.
#[tauri::command]
async fn tasks_add(
    b: B<'_>,
    line: String,
    today: String,
    lang: String,
    place: qn_core::NewTaskPlace,
) -> CmdResult<qn_core::planner::Task> {
    blocking(&b, move |b| b.tasks_add(&line, &today, &lang, place)).await
}
/// Turns a note's open boxes into tasks linked to it.
#[tauri::command]
async fn tasks_from_note(
    b: B<'_>,
    note: String,
    text: String,
    today: String,
    lang: String,
) -> CmdResult<qn_core::NoteTasksAdded> {
    blocking(&b, move |b| b.tasks_from_note(&note, &text, &today, &lang)).await
}
/// Saves a task as edited.
#[tauri::command]
async fn tasks_update(
    b: B<'_>,
    shown: qn_core::planner::Task,
    edited: qn_core::planner::Task,
) -> CmdResult<qn_core::planner::Task> {
    blocking(&b, move |b| b.tasks_update(shown, edited)).await
}
/// Completes a task (a repeating one moves to its next date).
#[tauri::command]
async fn tasks_complete(
    b: B<'_>,
    id: String,
    today: String,
) -> CmdResult<qn_core::planner::Completion> {
    blocking(&b, move |b| b.tasks_complete(&id, &today)).await
}
/// Takes back a task's completion.
#[tauri::command]
async fn tasks_reopen(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.tasks_reopen(&id)).await
}
/// Puts a task and its subtasks in the trash.
#[tauri::command]
async fn tasks_trash(b: B<'_>, id: String, today: String) -> CmdResult<()> {
    blocking(&b, move |b| b.tasks_trash(&id, &today)).await
}
/// Takes a task out of the trash, with the subtasks that went with it.
#[tauri::command]
async fn tasks_restore(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.tasks_restore(&id)).await
}
/// Deletes a task in the trash for good.
#[tauri::command]
async fn tasks_purge(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.tasks_purge(&id)).await
}
/// Moves a dragged task.
#[tauri::command]
async fn tasks_move(
    b: B<'_>,
    id: String,
    to: qn_core::TaskMove,
) -> CmdResult<qn_core::planner::Task> {
    blocking(&b, move |b| b.tasks_move(&id, to)).await
}
/// Shows a project as a board or a list.
#[tauri::command]
async fn tasks_set_view(b: B<'_>, path: String, board: bool) -> CmdResult<()> {
    blocking(&b, move |b| b.tasks_set_view(&path, board)).await
}
/// Sets a project's board columns.
#[tauri::command]
async fn tasks_set_columns(b: B<'_>, path: String, columns: Vec<String>) -> CmdResult<()> {
    blocking(&b, move |b| b.tasks_set_columns(&path, &columns)).await
}
/// Sets the planned hours of the day (the Today tab).
#[tauri::command]
async fn tasks_set_day(b: B<'_>, day: qn_core::DayHours) -> CmdResult<()> {
    blocking(&b, move |b| b.tasks_set_day(day)).await
}
/// The Pomodoro now (a phase that ended is closed and recorded).
#[tauri::command]
async fn pomodoro(b: B<'_>, offset_min: i32) -> CmdResult<qn_core::PomodoroView> {
    blocking(&b, move |b| b.pomodoro(offset_min)).await
}
/// Starts a Pomodoro phase, a focus optionally on an open task.
#[tauri::command]
async fn pomodoro_start(
    b: B<'_>,
    phase: qn_core::planner::pomodoro::Phase,
    task: Option<String>,
    offset_min: i32,
) -> CmdResult<qn_core::PomodoroView> {
    blocking(&b, move |b| b.pomodoro_start(phase, task, offset_min)).await
}
/// Pauses the Pomodoro phase running.
#[tauri::command]
async fn pomodoro_pause(b: B<'_>, offset_min: i32) -> CmdResult<qn_core::PomodoroView> {
    blocking(&b, move |b| b.pomodoro_pause(offset_min)).await
}
/// Resumes the Pomodoro phase paused.
#[tauri::command]
async fn pomodoro_resume(b: B<'_>, offset_min: i32) -> CmdResult<qn_core::PomodoroView> {
    blocking(&b, move |b| b.pomodoro_resume(offset_min)).await
}
/// Stops the Pomodoro phase before its end.
#[tauri::command]
async fn pomodoro_stop(b: B<'_>, offset_min: i32) -> CmdResult<qn_core::PomodoroView> {
    blocking(&b, move |b| b.pomodoro_stop(offset_min)).await
}
/// Sets the Pomodoro's times.
#[tauri::command]
async fn pomodoro_set(b: B<'_>, settings: qn_core::planner::pomodoro::Settings) -> CmdResult<()> {
    blocking(&b, move |b| b.pomodoro_set(settings)).await
}
/// The window's time zone and language, for the system notices
/// (`notices.rs`); the window says it when it opens, each minute and on focus.
#[tauri::command]
fn notices_zone(b: B<'_>, offset_min: i32, lang: String) {
    b.notices_zone(offset_min, &lang);
}
/// This device's choices for the system notices.
#[tauri::command]
async fn notices_prefs(b: B<'_>) -> CmdResult<qn_core::ReminderPrefs> {
    blocking(&b, |b| b.notices_prefs()).await
}
/// Keeps this device's choices for the system notices.
#[tauri::command]
async fn notices_set_prefs(b: B<'_>, prefs: qn_core::ReminderPrefs) -> CmdResult<()> {
    blocking(&b, move |b| b.notices_set_prefs(prefs)).await
}
/// Shows a sample system notice.
#[tauri::command]
async fn notices_test(b: B<'_>) -> CmdResult<()> {
    blocking(&b, |b| b.notices_test()).await
}
/// Everything the assistant remembers, newest first.
#[tauri::command]
async fn memory_list(b: B<'_>) -> CmdResult<Vec<qn_core::Fact>> {
    blocking(&b, |b| b.memory_list()).await
}
/// Adds something for the assistant to remember.
#[tauri::command]
async fn memory_add(b: B<'_>, text: String) -> CmdResult<qn_core::Fact> {
    blocking(&b, move |b| b.memory_add(&text)).await
}
/// Rewrites a memory; it comes back with a new id and the old wording is gone.
#[tauri::command]
async fn memory_edit(b: B<'_>, id: String, text: String) -> CmdResult<qn_core::Fact> {
    blocking(&b, move |b| b.memory_edit(&id, &text)).await
}
/// Forgets a memory.
#[tauri::command]
async fn memory_delete(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.memory_delete(&id)).await
}
/// Stops the job tagged `job`, or, without a tag, whatever holds the model (usually
/// the answer being written).
#[tauri::command]
async fn ask_cancel(b: B<'_>, job: Option<u64>) -> CmdResult<()> {
    // With a translation's tag, only that translation; without, whatever
    // holds the model (the question "Pergunte às notas" is writing).
    blocking(&b, move |b| {
        match job {
            Some(job) => b.ask_cancel_job(job),
            None => b.ask_cancel(),
        }
        Ok(())
    })
    .await
}
/// Where dictation stands: the Whisper models and which is on disk or chosen, the
/// language, and whether a model is ready, loading, downloading or recording.
#[tauri::command]
async fn voice_status(b: B<'_>) -> CmdResult<VoiceStatus> {
    blocking(&b, |b| b.voice_status()).await
}
/// Starts downloading Whisper model `id` and the voice detector in the background,
/// then switches to that model.
#[tauri::command]
async fn voice_download(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.voice_download(&id)).await
}
/// Switches to a Whisper model already on disk.
#[tauri::command]
async fn voice_choose(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.voice_choose(&id)).await
}
/// Sets the language dictation listens for ("auto" lets Whisper tell); one it does
/// not know is refused.
#[tauri::command]
async fn voice_language(b: B<'_>, language: String) -> CmdResult<()> {
    blocking(&b, move |b| b.voice_language(&language)).await
}
/// Deletes a Whisper model; the voice detector goes too when no model is left.
#[tauri::command]
async fn voice_remove(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.voice_remove(&id)).await
}
/// Starts downloading the voice separator of meetings in the background.
#[tauri::command]
async fn voices_download(b: B<'_>) -> CmdResult<()> {
    blocking(&b, Backend::voices_download).await
}
/// Deletes the voice separator of meetings; refused while a meeting records.
#[tauri::command]
async fn voices_remove(b: B<'_>) -> CmdResult<()> {
    blocking(&b, |b| b.voices_remove()).await
}
/// The audio file arrives as the raw request body, not as JSON, so a long
/// recording is not turned into a giant array of numbers. Its extension
/// comes in the `x-extensao` header.
#[tauri::command]
async fn voice_transcribe_audio(b: B<'_>, request: tauri::ipc::Request<'_>) -> CmdResult<String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err(Msg::new("audio_not_bytes"));
    };
    let bytes = bytes.clone();
    let extension = request
        .headers()
        .get("x-extensao")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    blocking(&b, move |b| b.voice_transcribe(bytes, extension.as_deref())).await
}
/// Starts listening to the microphone; text arrives as events while the person talks.
#[tauri::command]
async fn dictation_start(b: B<'_>) -> CmdResult<()> {
    blocking(&b, |b| b.dictation_start()).await
}
/// Stops listening and returns the text of what was said last.
#[tauri::command]
async fn dictation_stop(b: B<'_>) -> CmdResult<String> {
    blocking(&b, |b| b.dictation_stop()).await
}
/// Where meeting recording stands (phase 20, deliverable 5): the meeting
/// being recorded, whether the consent explanation was shown, and what
/// this build can record.
#[tauri::command]
async fn meeting_status(b: B<'_>) -> CmdResult<meeting::MeetingStatus> {
    blocking(&b, |b| Ok(b.meeting_status())).await
}
/// Records that the explanation about recording other people was shown.
#[tauri::command]
async fn meeting_explained(b: B<'_>) -> CmdResult<()> {
    blocking(&b, |b| b.meeting_explained()).await
}
/// Starts recording a meeting as the start dialog chose.
#[tauri::command]
async fn meeting_start(b: B<'_>, how: meeting::MeetingStart) -> CmdResult<meeting::MeetingNow> {
    blocking(&b, move |b| b.meeting_start(&how)).await
}
/// Stops the meeting being recorded and returns it as the list shows it.
#[tauri::command]
async fn meeting_stop(b: B<'_>) -> CmdResult<Option<qn_core::Meeting>> {
    blocking(&b, |b| b.meeting_stop()).await
}
/// Every meeting on this device, newest first.
#[tauri::command]
async fn meeting_list(b: B<'_>) -> CmdResult<Vec<qn_core::Meeting>> {
    blocking(&b, |b| b.meetings()).await
}
/// Erases a meeting and its sound.
#[tauri::command]
async fn meeting_delete(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.meeting_delete(&id)).await
}
/// A meeting's transcript so far and the names given to its speakers
/// (phase 20, deliverable 6).
#[tauri::command]
async fn meeting_transcript(b: B<'_>, id: String) -> CmdResult<qn_core::MeetingTranscript> {
    blocking(&b, move |b| b.meeting_transcript(&id)).await
}
/// Names one voice of a meeting: a channel as a whole (speaker 0) or a voice
/// told apart on the computer's sound; a blank name takes it away.
#[tauri::command]
async fn meeting_speaker_name(
    b: B<'_>,
    id: String,
    source: u8,
    speaker: u8,
    name: String,
) -> CmdResult<()> {
    blocking(&b, move |b| {
        b.meeting_speaker_name(&id, source, speaker, &name)
    })
    .await
}
/// Saves a meeting's kept sound as a WAV file in the Downloads folder,
/// named `name` (the window's words for it), and says where.
#[tauri::command]
async fn meeting_save_wav(
    app: tauri::AppHandle,
    b: B<'_>,
    id: String,
    name: String,
) -> CmdResult<String> {
    let dir = downloads(&app)?;
    blocking(&b, move |b| {
        b.meeting_save_wav(&dir, &id, &name)
            .map(|p| p.display().to_string())
    })
    .await
}
/// Turns the dictation shortcut on or off and sets its keys (phase 20,
/// deliverable 4); the system is asked first and a refusal changes nothing.
#[tauri::command]
async fn voice_shortcut(b: B<'_>, on: bool, keys: String) -> CmdResult<shortcut::ShortcutStatus> {
    blocking(&b, move |b| b.shortcut_set(on, &keys)).await
}
/// The elements of canvas note `id`, as `(id, json)` pairs sorted by id.
#[tauri::command]
async fn canvas_elements(b: B<'_>, id: String) -> CmdResult<Vec<CanvasElement>> {
    blocking(&b, move |b| b.canvas_elements(&id)).await
}
/// Writes and removes canvas elements of note `id` in one batch and tells sync to push.
#[tauri::command]
async fn canvas_apply(
    b: B<'_>,
    id: String,
    puts: Vec<CanvasElement>,
    removes: Vec<String>,
) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| b.canvas_apply(&id, puts, removes)).await
}
/// Table note `id` as the editor shows it (phase 11, deliverable 1).
#[tauri::command]
async fn table_read(b: B<'_>, id: String) -> CmdResult<qn_core::TableView> {
    blocking(&b, move |b| b.table_read(&id)).await
}
/// Saves the editor's changes to table note `id`, in order, as one change, and tells
/// sync to push.
#[tauri::command]
async fn table_apply(b: B<'_>, id: String, ops: Vec<qn_core::TableOp>) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| b.table_apply(&id, ops)).await
}
/// Mind map note `id` as the editor shows it (phase 11, deliverable 2).
#[tauri::command]
async fn mindmap_read(b: B<'_>, id: String) -> CmdResult<qn_core::MindmapView> {
    blocking(&b, move |b| b.mindmap_read(&id)).await
}
/// Saves the editor's changes to mind map note `id`, in order, as one change, and
/// tells sync to push.
#[tauri::command]
async fn mindmap_apply(
    b: B<'_>,
    id: String,
    ops: Vec<qn_core::MindmapOp>,
) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| b.mindmap_apply(&id, ops)).await
}
/// Mind map `id` as a Markdown outline, to copy.
#[tauri::command]
async fn mindmap_outline(b: B<'_>, id: String) -> CmdResult<String> {
    blocking(&b, move |b| b.mindmap_outline(&id)).await
}
/// Makes a text note holding mind map `id` as an outline, in the map's folder.
#[tauri::command]
async fn mindmap_to_note(b: B<'_>, id: String) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| b.mindmap_to_note(&id)).await
}
/// Dashboard note `id` as the editor shows it (phase 11, deliverable 1c).
#[tauri::command]
async fn dashboard_read(b: B<'_>, id: String) -> CmdResult<qn_core::DashboardView> {
    blocking(&b, move |b| b.dashboard_read(&id)).await
}
/// Saves the editor's changes to dashboard note `id`, in order, as one change, and
/// tells sync to push.
#[tauri::command]
async fn dashboard_apply(
    b: B<'_>,
    id: String,
    ops: Vec<qn_core::DashboardOp>,
) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| b.dashboard_apply(&id, ops)).await
}
/// Extraction matrix `id` as the editor shows it (phase 16, deliverable 2);
/// `shut` when the window shows the sensitive notes closed.
#[tauri::command]
async fn matrix_read(b: B<'_>, id: String, shut: Option<bool>) -> CmdResult<qn_core::MatrixView> {
    blocking(&b, move |b| b.matrix_read_as(&id, shut.unwrap_or(false))).await
}
/// Saves the editor's changes to matrix note `id`, in order, as one change, and tells
/// sync to push.
#[tauri::command]
async fn matrix_apply(b: B<'_>, id: String, ops: Vec<qn_core::MatrixOp>) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| b.matrix_apply(&id, ops)).await
}
/// Saves matrix `id` as a CSV or spreadsheet file in the Downloads folder, with the
/// headings in the window's language, under a name not taken there, and says where.
/// The rows of guarded articles go in only with `guarded`, the person's yes.
#[tauri::command]
async fn matrix_save(
    app: tauri::AppHandle,
    b: B<'_>,
    id: String,
    format: qn_core::MatrixFormat,
    labels: qn_core::MatrixLabels,
    guarded: Option<bool>,
) -> CmdResult<backend::SavedExport> {
    let dir = downloads(&app)?;
    blocking(&b, move |b| {
        b.matrix_save(&dir, &id, format, &labels, guarded.unwrap_or(false))
    })
    .await
}
/// Screening `id` as the editor shows it (phase 16, deliverable 3); `shut`
/// when the window shows the sensitive notes closed.
#[tauri::command]
async fn screening_read(
    b: B<'_>,
    id: String,
    shut: Option<bool>,
) -> CmdResult<qn_core::ScreeningView> {
    blocking(&b, move |b| b.screening_read_as(&id, shut.unwrap_or(false))).await
}
/// The abstracts of `records` of screening `id`, for the ones on screen; `shut`
/// as in `screening_read`.
#[tauri::command]
async fn screening_abstracts(
    b: B<'_>,
    id: String,
    records: Vec<String>,
    shut: Option<bool>,
) -> CmdResult<std::collections::BTreeMap<String, String>> {
    blocking(&b, move |b| {
        b.screening_abstracts(&id, &records, shut.unwrap_or(false))
    })
    .await
}
/// Saves the editor's changes to screening note `id`, in order, as one change, and
/// tells sync to push.
#[tauri::command]
async fn screening_apply(
    b: B<'_>,
    id: String,
    ops: Vec<qn_core::ScreeningOp>,
) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| b.screening_apply(&id, ops)).await
}
/// Brings a search's file (RIS, BibTeX or CSL-JSON) into screening `id` as search
/// `name` run on `date`, and reports what was added and left out as duplicates.
#[tauri::command]
async fn screening_import(
    b: B<'_>,
    id: String,
    name: String,
    date: String,
    text: String,
) -> CmdResult<qn_core::ScreeningImport> {
    blocking(&b, move |b| b.screening_import(&id, &name, &date, &text)).await
}
/// Saves screening `id`'s PRISMA diagram as an SVG image in the Downloads folder, in
/// the window's language, under a name not taken there, and says where.
#[tauri::command]
async fn screening_save_prisma(
    app: tauri::AppHandle,
    b: B<'_>,
    id: String,
    labels: qn_core::PrismaLabels,
) -> CmdResult<String> {
    let dir = downloads(&app)?;
    blocking(&b, move |b| {
        b.screening_save_prisma(&dir, &id, &labels)
            .map(|p| p.display().to_string())
    })
    .await
}
/// Saves screening `id` as a CSV file in the Downloads folder, with the headings in
/// the window's language, under a name not taken there, and says where. A guarded
/// article's record goes in only with `guarded`, the person's yes.
#[tauri::command]
async fn screening_save_csv(
    app: tauri::AppHandle,
    b: B<'_>,
    id: String,
    labels: qn_core::ScreeningLabels,
    guarded: Option<bool>,
) -> CmdResult<backend::SavedExport> {
    let dir = downloads(&app)?;
    blocking(&b, move |b| {
        b.screening_save_csv(&dir, &id, &labels, guarded.unwrap_or(false))
    })
    .await
}
/// Manuscript `id` as the editor shows it (phase 17, deliverable 1); `shut`
/// when the window shows the drawer closed, so a sensitive section comes by
/// its title alone (phase 20, 8b2b).
#[tauri::command]
async fn manuscript_read(
    b: B<'_>,
    id: String,
    shut: Option<bool>,
) -> CmdResult<qn_core::ManuscriptView> {
    blocking(&b, move |b| {
        b.manuscript_read_as(&id, shut.unwrap_or(false))
    })
    .await
}
/// Saves the editor's changes to manuscript `id`, in order, as one change, and tells
/// sync to push.
#[tauri::command]
async fn manuscript_apply(
    b: B<'_>,
    id: String,
    ops: Vec<qn_core::ManuscriptOp>,
) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| b.manuscript_apply(&id, ops)).await
}
/// Writes a new chapter for manuscript `id`: a text note titled `title` in the
/// manuscript's folder, linked as section `section` at level `depth` after the
/// last section the vault holds.
#[tauri::command]
async fn manuscript_add_chapter(
    b: B<'_>,
    id: String,
    section: String,
    title: String,
    depth: u8,
) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| {
        b.manuscript_add_chapter(&id, &section, &title, depth)
    })
    .await
}
/// Saves manuscript `id` as a Markdown file in the Downloads folder, under a name
/// not taken there: put together now, or the text of version `version`; says where
/// and how many sections were left out. `guarded`: the person's yes to the
/// sensitive sections (phase 20, 8b2b).
#[tauri::command]
async fn manuscript_save(
    app: tauri::AppHandle,
    b: B<'_>,
    id: String,
    version: Option<String>,
    guarded: Option<bool>,
) -> CmdResult<backend::ManuscriptSaved> {
    let dir = downloads(&app)?;
    blocking(&b, move |b| {
        b.manuscript_save(&dir, &id, version.as_deref(), guarded.unwrap_or(false))
    })
    .await
}
/// Saves manuscript `id` as a thesis PDF laid out by the ABNT rules (phase 17,
/// deliverable 2) in the Downloads folder, under a name not taken there; says
/// where and what it left out. `guarded`: the person's yes to the sensitive
/// sections and works (phase 20, 8b2b).
#[tauri::command]
async fn manuscript_pdf(
    app: tauri::AppHandle,
    b: B<'_>,
    id: String,
    guarded: Option<bool>,
) -> CmdResult<backend::ThesisSaved> {
    thesis_file(app, b, id, guarded, Backend::manuscript_pdf).await
}
/// Saves manuscript `id` as a Word document laid out by the ABNT rules (phase
/// 17, deliverable 3) in the Downloads folder, under a name not taken there;
/// says where and what it left out. `guarded` as for the PDF.
#[tauri::command]
async fn manuscript_docx(
    app: tauri::AppHandle,
    b: B<'_>,
    id: String,
    guarded: Option<bool>,
) -> CmdResult<backend::ThesisSaved> {
    thesis_file(app, b, id, guarded, Backend::manuscript_docx).await
}
/// A thesis file of manuscript `id` written by `make` (the PDF or the Word
/// document) into the Downloads folder; `guarded`: the person's yes to the
/// sensitive sections and works (phase 20, 8b2b).
async fn thesis_file(
    app: tauri::AppHandle,
    b: B<'_>,
    id: String,
    guarded: Option<bool>,
    make: fn(&Backend, &std::path::Path, &str, bool) -> CmdResult<backend::ThesisSaved>,
) -> CmdResult<backend::ThesisSaved> {
    let dir = downloads(&app)?;
    blocking(&b, move |b| make(b, &dir, &id, guarded.unwrap_or(false))).await
}
/// Keeps the text manuscript `id` puts together now as version `version` named
/// `name` (phase 17, deliverable 1b), and tells sync to push.
#[tauri::command]
async fn manuscript_save_version(
    b: B<'_>,
    id: String,
    version: String,
    name: String,
) -> CmdResult<qn_core::VersionSaved> {
    blocking(&b, move |b| b.manuscript_save_version(&id, &version, &name)).await
}
/// Two texts of manuscript `id` compared by paragraph and by word: version
/// `before` with version `after`, either absent for the text now, which
/// leaves the sensitive sections out when `shut` (phase 20, 8b2b).
#[tauri::command]
async fn manuscript_compare(
    b: B<'_>,
    id: String,
    before: Option<String>,
    after: Option<String>,
    shut: Option<bool>,
) -> CmdResult<qn_core::Comparison> {
    blocking(&b, move |b| {
        b.manuscript_compare(
            &id,
            before.as_deref(),
            after.as_deref(),
            shut.unwrap_or(false),
        )
    })
    .await
}
/// Code note `id` as the editor opens it (phase 11): name, language, code and version.
#[tauri::command]
async fn code_read(b: B<'_>, id: String) -> CmdResult<qn_core::CodeView> {
    blocking(&b, move |b| b.code_read(&id)).await
}
/// Saves the editor's changes to code note `id`'s name and language as one change, and
/// tells sync to push. The code itself is saved with `note_edit`, as a text note's is.
#[tauri::command]
async fn code_apply(b: B<'_>, id: String, ops: Vec<qn_core::CodeOp>) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| b.code_apply(&id, ops)).await
}
/// Text note `id`'s comments (phase 17): threads pinned to its words, in
/// reading order, each with its replies, placed in the text at version `at`.
#[tauri::command]
async fn comments_read(b: B<'_>, id: String, at: String) -> CmdResult<qn_core::CommentsView> {
    blocking(&b, move |b| b.comments_read(&id, &at)).await
}
/// Saves changes to text note `id`'s comments as one change, tells sync to push, and
/// gives the comments back as they now stand.
#[tauri::command]
async fn comments_apply(
    b: B<'_>,
    id: String,
    ops: Vec<qn_core::CommentOp>,
    at: String,
) -> CmdResult<qn_core::CommentsView> {
    blocking(&b, move |b| b.comments_apply(&id, ops, &at)).await
}
/// What the sync screen shows: on or off, the server, the connection state and its
/// error, this vault's share code and fingerprint, and whether the account was closed.
#[tauri::command]
async fn sync_info(b: B<'_>) -> CmdResult<SyncInfo> {
    blocking(&b, |b| b.sync_info()).await
}
/// Turns sync on with `server` and starts the client; the old client stops before the
/// vault points elsewhere.
#[tauri::command]
async fn sync_enable(b: B<'_>, server: String) -> CmdResult<SyncInfo> {
    blocking(&b, move |b| b.sync_enable(&server)).await
}
/// Stops the client and switches sync off on this device; the setup stays.
#[tauri::command]
async fn sync_disable(b: B<'_>) -> CmdResult<SyncInfo> {
    blocking(&b, |b| b.sync_disable()).await
}
/// Dismisses the notice that the old account stayed open on the server after
/// a change of keys.
#[tauri::command]
async fn sync_dismiss_old_account_notice(b: B<'_>) -> CmdResult<SyncInfo> {
    blocking(&b, |b| b.dismiss_old_account_notice()).await
}
/// Shares note `id` with the person whose share code is `code`, as an editor or a
/// reader. Needs sync; returns the note's people.
#[tauri::command]
async fn note_share(
    b: B<'_>,
    id: String,
    code: String,
    role: Option<String>,
) -> CmdResult<Vec<MemberDto>> {
    b.share_note(&id, &code, role.as_deref().unwrap_or("editor"))
        .await
}
/// Changes the role ("editor" or "reader") of a person on note `id`; needs sync.
#[tauri::command]
async fn note_set_role(
    b: B<'_>,
    id: String,
    code: String,
    role: String,
) -> CmdResult<Vec<MemberDto>> {
    b.set_member_role(&id, &code, &role).await
}
/// Whether this device may change note `id`: false for a note shared with us as a
/// reader, or one whose owner removed us.
#[tauri::command]
async fn note_writable(b: B<'_>, id: String) -> CmdResult<bool> {
    blocking(&b, move |b| b.note_writable(&id)).await
}
/// Forgets note `id`'s earlier versions: its history here drops what the note no
/// longer shows and, for a note of ours that syncs, the server's copy follows on the
/// next sync. Works offline.
#[tauri::command]
async fn note_forget_versions(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.change(|ws| ws.forget_note_versions(&id))).await
}
/// The saved contacts, each with the fingerprint of its share code.
#[tauri::command]
async fn contacts_list(b: B<'_>) -> CmdResult<Vec<Contact>> {
    blocking(&b, |b| b.contacts()).await
}
/// Marks a person as verified (or not), after comparing fingerprints out of band.
#[tauri::command]
async fn contact_verify(b: B<'_>, code: String, verified: bool) -> CmdResult<Vec<Contact>> {
    blocking(&b, move |b| b.verify_contact(&code, verified)).await
}
/// Gives a person a name that stays in this vault; an empty name clears it.
#[tauri::command]
async fn contact_name(b: B<'_>, code: String, name: String) -> CmdResult<Vec<Contact>> {
    blocking(&b, move |b| b.name_contact(&code, &name)).await
}
/// Asks the server for this account's devices; the list arrives later as a sync event.
#[tauri::command]
async fn devices_list(b: B<'_>) -> CmdResult<()> {
    b.list_devices().await
}
/// Asks the server how much of this account's room is used (phase 14); the
/// answer arrives later as a sync event.
#[tauri::command]
async fn sync_usage(b: B<'_>) -> CmdResult<()> {
    b.sync_usage().await
}
/// Revokes another device of this account, by the hex id from the device list;
/// needs sync.
#[tauri::command]
async fn device_revoke(b: B<'_>, device: String) -> CmdResult<()> {
    b.revoke_device(&device).await
}
/// Removes a person from note `id` and gives the note a new key only the remaining
/// members get; needs sync.
#[tauri::command]
async fn note_unshare(b: B<'_>, id: String, code: String) -> CmdResult<Vec<MemberDto>> {
    b.unshare_note(&id, &code).await
}
/// The people on note `id`, with their role, name and fingerprint.
#[tauri::command]
async fn note_members(b: B<'_>, id: String) -> CmdResult<Vec<MemberDto>> {
    blocking(&b, move |b| b.members(&id)).await
}
/// Shares from other people waiting for an answer.
#[tauri::command]
async fn shares_incoming(b: B<'_>) -> CmdResult<Vec<IncomingShareDto>> {
    blocking(&b, |b| b.incoming_shares()).await
}
/// Adds a shared note to this vault and returns its id.
#[tauri::command]
async fn share_accept(b: B<'_>, id: u64) -> CmdResult<String> {
    blocking(&b, move |b| b.accept_share(id)).await
}
/// Turns a share down; the same invite sent again is declined too.
#[tauri::command]
async fn share_decline(b: B<'_>, id: u64) -> CmdResult<()> {
    blocking(&b, move |b| b.decline_share(id)).await
}
/// Starts a change of the master key: checks the password and returns the new
/// recovery phrase, which opens nothing until it is typed back.
#[tauri::command]
async fn master_rotation_begin(b: B<'_>, password: Secret) -> CmdResult<backend::Words> {
    blocking(&b, move |b| b.begin_master_rotation(password.expose())).await
}
/// Whether a change of the master key waits for its phrase to be typed back.
#[tauri::command]
async fn master_rotation_pending(b: B<'_>) -> CmdResult<bool> {
    blocking(&b, |b| b.master_rotation_pending()).await
}
/// Drops a change of the master key not yet confirmed; its phrase opens nothing.
#[tauri::command]
async fn master_rotation_cancel(b: B<'_>) -> CmdResult<()> {
    blocking(&b, |b| b.cancel_master_rotation()).await
}
/// Finishes the change of the master key with the new phrase typed back.
#[tauri::command]
async fn master_rotation_confirm(b: B<'_>, phrase: Secret) -> CmdResult<()> {
    blocking(&b, move |b| b.confirm_master_rotation(phrase.expose())).await
}
/// What is still to be brought over from before the vault's keys changed.
#[tauri::command]
async fn carry_left(b: B<'_>) -> CmdResult<keys::CarryDto> {
    blocking(&b, |b| b.carry_left()).await
}
/// Joins the account the vault moved to after another device changed its keys: the
/// new phrase finds that header on the sync server and `password` becomes this device's.
#[tauri::command]
async fn vault_relink(b: B<'_>, phrase: Secret, password: Secret) -> CmdResult<()> {
    let backend = Arc::clone(b.inner());
    backend
        .relink_device(phrase.expose(), password.expose())
        .await
}
/// Notices of a change of keys from people on our notes, waiting for an answer.
#[tauri::command]
async fn handovers_incoming(b: B<'_>) -> CmdResult<Vec<keys::IncomingHandoverDto>> {
    blocking(&b, |b| b.incoming_handovers()).await
}
/// Takes the old identity off our notes and shares them with the new one; needs the
/// server, since each note's key changes.
#[tauri::command]
async fn handover_accept(b: B<'_>, id: u64) -> CmdResult<()> {
    b.accept_handover(id).await
}
/// Turns down a notice of a change of keys: nothing changes on our notes.
#[tauri::command]
async fn handover_decline(b: B<'_>, id: u64) -> CmdResult<()> {
    blocking(&b, move |b| b.decline_handover(id)).await
}
/// Sets this computer up as another device of an existing account: the recovery phrase
/// opens the header the other device left on `server`, and `password` becomes this device's.
#[tauri::command]
async fn vault_link(b: B<'_>, server: String, phrase: Secret, password: Secret) -> CmdResult<()> {
    let backend = Arc::clone(b.inner());
    backend
        .link_device(&server, phrase.expose(), password.expose())
        .await
}
/// The engine's list of functions with their snippets, which the window's catalog
/// adds its own copy to.
#[tauri::command]
async fn engine_functions(b: B<'_>) -> CmdResult<Vec<FunctionInfo>> {
    blocking(&b, |b| b.functions()).await
}
/// Renders `source` with the engine; diagnostics come back in the UTF-16 positions
/// the editor uses.
#[tauri::command]
async fn engine_render(b: B<'_>, source: String, doctype: Option<String>) -> CmdResult<Rendered> {
    blocking(&b, move |b| b.render(source, doctype)).await
}

/// What the system refused of [`qn_ask::sidecar::harden_process`], in
/// words for the log.
fn hardening_warnings(h: qn_ask::sidecar::Hardening) -> Vec<&'static str> {
    let mut out = Vec::new();
    if !h.memory_as_promised() {
        out.push(
            "the system refused to close this process's memory to other programs: \
             a crash may leave a dump and a debugger may attach",
        );
    }
    if cfg!(unix) && !h.no_core_files {
        out.push("the system refused the zero core-file limit: a crash may leave a dump");
    }
    out
}

/// Starts the app. The vault lives in the OS data folder unless
/// `QUARK_NOTES_DIR` points elsewhere (useful for development).
pub fn run() {
    // Before the vault key or any token exists: other programs of the same
    // user cannot read this process's memory (Linux; a no-op elsewhere).
    let hardening = qn_ask::sidecar::harden_process();
    // A refusal is said out loud: the protections the notes describe hold
    // only when the system accepted them.
    for warning in hardening_warnings(hardening) {
        eprintln!("Quark Notes: {warning}");
    }
    // Every PDF is parsed in a reader started from this same program
    // (phase 14, deliverable 5b). If the program cannot name itself, the
    // readers fail to start and PDFs give nothing: never read in process.
    // The path only names this program again; whoever could swap it already
    // runs code as this user, as for the sidecars (`backend::engine_path`).
    // nosemgrep: rust.lang.security.current-exe.current-exe
    qn_leitor::use_helper(std::env::current_exe().unwrap_or_default());
    tauri::Builder::default()
        // System notices are shown only from Rust (`notices.rs`); the window
        // has no notification permission of its own.
        .plugin(tauri_plugin_notification::init())
        // The dictation shortcut (phase 20, deliverable 4). Registered and
        // heard only from Rust; the window has no shortcut permission. A
        // press starts or stops; the release says the next press is a new
        // one, so a held key is one press and a quick second press counts.
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _keys, event| {
                    use tauri_plugin_global_shortcut::ShortcutState;
                    let Some(b) = app.try_state::<Arc<Backend>>() else {
                        return;
                    };
                    match event.state() {
                        ShortcutState::Pressed => b.shortcut_pressed(),
                        ShortcutState::Released => b.shortcut_released(),
                    }
                })
                .build(),
        )
        // Where the shortcut leaves what was said when another app is in
        // focus. Written only from Rust; the window cannot read it.
        .plugin(tauri_plugin_clipboard_manager::init())
        // New versions of the app (`updates.rs`), only from Rust too.
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(updates::Updates::default())
        .setup(|app| {
            let dir: std::path::PathBuf = match std::env::var_os("QUARK_NOTES_DIR") {
                Some(d) => d.into(),
                None => app.path().app_data_dir()?.join("vault"),
            };
            let models = dir
                .parent()
                .map_or_else(|| dir.join(".modelos"), |p| p.join("modelos"));
            let engine = EngineClient::new(backend::engine_path());
            let backend = Arc::new(Backend::new(dir, engine, KdfParams::default()));
            let handle = app.handle().clone();
            backend.set_notifier(move |e| {
                let _ = handle.emit("sync", e);
            });
            backend.set_models_dir(models);
            backend.start_semantic();
            let handle = app.handle().clone();
            backend.set_voice_notifier(move |e| {
                let _ = handle.emit("voz", e);
            });
            #[cfg(feature = "microfone")]
            backend.set_microphone(Arc::new(mic::DefaultMicrophone));
            #[cfg(feature = "microfone")]
            backend.set_system_sound(Arc::new(mic::SystemSound));
            backend.start_voice();
            let keys = app.handle().clone();
            backend.set_shortcut_registrar(move |shortcut| {
                use tauri_plugin_global_shortcut::GlobalShortcutExt;
                let system = keys.global_shortcut();
                system.unregister_all().map_err(|e| e.to_string())?;
                shortcut.map_or(Ok(()), |s| system.register(s).map_err(|e| e.to_string()))
            });
            let clip = app.handle().clone();
            backend.set_clipboard(move |text| {
                use tauri_plugin_clipboard_manager::ClipboardExt;
                clip.clipboard().write_text(text).map_err(|e| e.to_string())
            });
            let handle = app.handle().clone();
            backend.set_ask_notifier(move |e| {
                let _ = handle.emit("pergunta", e);
            });
            let shown = app.handle().clone();
            let window = app.handle().clone();
            let settled = app.handle().clone();
            backend.set_notice_sink(
                move |n| {
                    use tauri_plugin_notification::NotificationExt;
                    shown
                        .notification()
                        .builder()
                        .title(&n.title)
                        .body(&n.body)
                        .show()
                        .map_err(|e| e.to_string())
                },
                move || {
                    window
                        .get_webview_window("main")
                        .and_then(|w| w.is_focused().ok())
                        .unwrap_or(false)
                },
                move |view| {
                    let _ = settled.emit("pomodoro", view);
                },
            );
            backend.start_notices();
            backend.start_meetings_tidy();
            let handle = app.handle().clone();
            backend.set_idle_notifier(move || {
                let _ = handle.emit("cofre", "inatividade");
            });
            let handle = app.handle().clone();
            backend.set_sensitive_notifier(move || {
                let _ = handle.emit("sensivel", "fechado");
            });
            backend.start_idle_watch();
            // The keys are registered off the main thread: the plugin hands
            // the work to the main thread and waits, and setup runs there.
            let starting = Arc::clone(&backend);
            std::thread::spawn(move || starting.start_shortcut());
            app.manage(backend);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            vault_status,
            vault_create,
            vault_check_words,
            vault_replace_unchecked_words,
            vault_unlock,
            vault_recover,
            vault_lock,
            vault_touch,
            vault_idle_minutes,
            folder_sensitive_set,
            note_sensitive_set,
            sensitive_unlock,
            account_delete,
            sensitive_status,
            access_log,
            access_log_check,
            sensitive_lock,
            vault_set_idle_minutes,
            change_password,
            master_rotation_begin,
            master_rotation_pending,
            master_rotation_cancel,
            master_rotation_confirm,
            carry_left,
            vault_relink,
            handovers_incoming,
            handover_accept,
            handover_decline,
            password_check,
            locale_get,
            locale_epoch,
            locale_set,
            identity_fingerprint,
            folders_list,
            folder_create,
            folder_rename,
            folder_set_style,
            folder_delete,
            notes_list,
            notes_trashed,
            note_create,
            note_create_linked,
            note_link_titles,
            note_titled,
            note_references,
            note_mentions,
            graph_vault,
            graph_note,
            note_link_mention,
            note_related,
            note_related_dismiss,
            note_read,
            note_playground,
            note_edit,
            references_import,
            references_export,
            site_pages,
            site_save,
            export_everything,
            references_check,
            references_save,
            qr_svg,
            qr_png,
            qr_save,
            note_move,
            note_pin,
            note_trash,
            note_restore,
            note_purge,
            note_discard,
            search,
            pdf_search,
            cover_templates,
            cover_save,
            cover_delete,
            note_cover,
            note_cover_set,
            covers,
            cover_preview,
            semantic_status,
            semantic_download,
            semantic_choose,
            semantic_enable,
            semantic_remove,
            semantic_images_download,
            semantic_images,
            semantic_images_remove,
            ask_status,
            cloud_status,
            cloud_set_key,
            cloud_forget_key,
            cloud_use,
            ask_download,
            ask_cancel_download,
            ask_choose,
            ask_remove,
            ask_prepare,
            ask_question,
            note_translate,
            note_diagram,
            board_arrange,
            note_tool,
            note_tool_save,
            library_list,
            reference_get,
            reference_read,
            reference_use_doi,
            reference_lookup,
            reference_find_id,
            reference_cite_id,
            retraction_status,
            retraction_download,
            retraction_cancel,
            retraction_forget,
            retraction_notices,
            reference_grobid,
            summary_get,
            summary_make,
            matrix_fill,
            summary_correct,
            grobid_get,
            grobid_set,
            zotero_collections,
            zotero_import,
            ask_conversations,
            ask_conversation,
            ask_delete_conversation,
            tasks_parse,
            tasks_list,
            tasks_add,
            tasks_from_note,
            tasks_update,
            tasks_complete,
            tasks_reopen,
            tasks_trash,
            tasks_restore,
            tasks_purge,
            tasks_move,
            tasks_set_view,
            tasks_set_columns,
            tasks_set_day,
            pomodoro,
            pomodoro_start,
            pomodoro_pause,
            pomodoro_resume,
            pomodoro_stop,
            pomodoro_set,
            notices_zone,
            notices_prefs,
            notices_set_prefs,
            notices_test,
            memory_list,
            memory_add,
            memory_edit,
            memory_delete,
            ask_cancel,
            voice_status,
            voice_download,
            voice_choose,
            voice_language,
            voice_remove,
            voices_download,
            voices_remove,
            voice_transcribe_audio,
            pdf_add,
            image_attach,
            attachments_list,
            attachments_incoming,
            antivirus_info,
            attachment_save,
            attachment_view,
            pdf_highlights,
            pdf_highlight_add,
            pdf_highlight_remove,
            review_queue,
            review_answer,
            review_marks,
            review_set,
            review_weights,
            review_fit,
            review_reset_weights,
            note_pdf_source,
            attachment_remove,
            dictation_start,
            dictation_stop,
            meeting_status,
            meeting_explained,
            meeting_start,
            meeting_stop,
            meeting_list,
            meeting_delete,
            meeting_save_wav,
            meeting_transcript,
            meeting_speaker_name,
            meeting_summarize,
            voice_shortcut,
            canvas_elements,
            canvas_apply,
            table_read,
            table_apply,
            mindmap_read,
            mindmap_apply,
            mindmap_outline,
            mindmap_to_note,
            dashboard_read,
            dashboard_apply,
            matrix_read,
            matrix_apply,
            matrix_save,
            screening_read,
            screening_abstracts,
            screening_apply,
            screening_import,
            screening_save_prisma,
            screening_save_csv,
            manuscript_read,
            manuscript_apply,
            manuscript_add_chapter,
            manuscript_save,
            manuscript_pdf,
            manuscript_docx,
            manuscript_save_version,
            manuscript_compare,
            code_read,
            code_apply,
            comments_read,
            comments_apply,
            engine_functions,
            engine_render,
            sync_info,
            sync_enable,
            sync_disable,
            sync_dismiss_old_account_notice,
            note_share,
            note_unshare,
            note_members,
            note_set_role,
            note_writable,
            note_forget_versions,
            contacts_list,
            contact_verify,
            contact_name,
            devices_list,
            sync_usage,
            device_revoke,
            shares_incoming,
            share_accept,
            share_decline,
            vault_link,
            update_view,
            update_look,
            update_set_auto,
            update_download,
            update_install,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Quark Notes");
}

#[cfg(test)]
mod hardening_tests {
    use super::hardening_warnings;
    use qn_ask::sidecar::Hardening;

    #[test]
    fn a_refused_protection_is_logged_and_an_accepted_one_is_not() {
        let all = Hardening {
            memory_closed: true,
            no_core_files: true,
            crash_collector: false,
        };
        assert!(hardening_warnings(all).is_empty());
        let refused = Hardening {
            memory_closed: false,
            no_core_files: false,
            crash_collector: false,
        };
        let expected = usize::from(cfg!(any(target_os = "linux", target_os = "android")))
            + usize::from(cfg!(unix));
        assert_eq!(hardening_warnings(refused).len(), expected);
    }
}
