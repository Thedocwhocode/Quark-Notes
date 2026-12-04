//! Tauri shell: wires the window's `invoke` calls to [`backend::Backend`].
//! Blocking work (key derivation, SQLite, the engine) runs off the UI thread.

pub mod ask;
pub mod backend;
pub mod cover;
pub mod keys;
pub mod locale;
#[cfg(feature = "microfone")]
mod mic;
pub mod msg;
pub mod semantic;
pub mod sync;
pub mod voice;

use std::sync::Arc;

use ask::AskStatus;
use backend::{Backend, CanvasElement, CmdResult, FolderDto, Secret};
use msg::Msg;
use qn_core::{Contact, KdfParams, NoteContent, NoteSummary, PdfHit, SearchHit, TextEdit};
use qn_engine_client::{EngineClient, FunctionInfo, Rendered};
use semantic::SemanticStatus;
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

#[tauri::command]
async fn vault_status(b: B<'_>) -> CmdResult<&'static str> {
    blocking(&b, |b| Ok(b.status())).await
}
#[tauri::command]
async fn vault_create(b: B<'_>, password: Secret) -> CmdResult<backend::Words> {
    blocking(&b, move |b| b.create(password.expose())).await
}
#[tauri::command]
async fn vault_unlock(b: B<'_>, password: Secret) -> CmdResult<()> {
    blocking(&b, move |b| b.unlock(password.expose())).await
}
#[tauri::command]
async fn vault_recover(b: B<'_>, phrase: Secret, new_password: Secret) -> CmdResult<()> {
    blocking(&b, move |b| {
        b.recover(phrase.expose(), new_password.expose())
    })
    .await
}
#[tauri::command]
async fn vault_lock(b: B<'_>) -> CmdResult<()> {
    blocking(&b, |b| {
        b.lock();
        Ok(())
    })
    .await
}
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
#[tauri::command]
async fn locale_epoch(b: B<'_>) -> CmdResult<u64> {
    Ok(b.locale_epoch())
}
#[tauri::command]
async fn locale_set(b: B<'_>, locale: String, epoch: u64, seq: u64) -> CmdResult<()> {
    blocking(&b, move |b| b.set_locale(&locale, epoch, seq)).await
}
#[tauri::command]
async fn identity_fingerprint(b: B<'_>) -> CmdResult<String> {
    blocking(&b, |b| b.fingerprint()).await
}
#[tauri::command]
async fn folders_list(b: B<'_>) -> CmdResult<Vec<FolderDto>> {
    blocking(&b, |b| b.folders()).await
}
#[tauri::command]
async fn folder_create(b: B<'_>, name: String, parent_id: Option<String>) -> CmdResult<FolderDto> {
    blocking(&b, move |b| b.create_folder(&name, parent_id.as_deref())).await
}
#[tauri::command]
async fn folder_rename(b: B<'_>, id: String, name: String) -> CmdResult<FolderDto> {
    blocking(&b, move |b| b.rename_folder(&id, &name)).await
}
#[tauri::command]
async fn folder_move(b: B<'_>, id: String, parent_id: Option<String>) -> CmdResult<FolderDto> {
    blocking(&b, move |b| b.move_folder(&id, parent_id.as_deref())).await
}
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
#[tauri::command]
async fn folder_delete(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.delete_folder(&id)).await
}
#[tauri::command]
async fn notes_list(b: B<'_>, folder: Option<String>) -> CmdResult<Vec<NoteSummary>> {
    blocking(&b, move |b| b.notes(folder.as_deref())).await
}
#[tauri::command]
async fn notes_trashed(b: B<'_>) -> CmdResult<Vec<NoteSummary>> {
    blocking(&b, |b| b.trashed()).await
}
#[tauri::command]
async fn note_create(b: B<'_>, folder_id: Option<String>, kind: String) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| b.create_note(folder_id.as_deref(), &kind)).await
}
#[tauri::command]
async fn note_read(b: B<'_>, id: String) -> CmdResult<NoteContent> {
    blocking(&b, move |b| b.read_note(&id)).await
}
#[tauri::command]
async fn note_edit(
    b: B<'_>,
    id: String,
    base: String,
    edits: Vec<TextEdit>,
) -> CmdResult<backend::Edited> {
    blocking(&b, move |b| b.edit_note_at(&id, &base, &edits)).await
}
#[tauri::command]
async fn note_set_text(b: B<'_>, id: String, text: String) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| b.set_note_text(&id, &text)).await
}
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
#[tauri::command]
async fn references_export(b: B<'_>, folder: Option<String>, format: String) -> CmdResult<String> {
    blocking(&b, move |b| b.export_references(folder.as_deref(), &format)).await
}
/// Saves the export as a file in the Downloads folder, under a name not
/// taken there, and says where it went.
#[tauri::command]
async fn references_save(
    app: tauri::AppHandle,
    b: B<'_>,
    folder: Option<String>,
    format: String,
    name: String,
) -> CmdResult<String> {
    let dir = app
        .path()
        .download_dir()
        .map_err(|_| Msg::new("export_no_folder"))?;
    blocking(&b, move |b| {
        let text = b.export_references(folder.as_deref(), &format)?;
        backend::save_export(&dir, &name, &text).map(|p| p.display().to_string())
    })
    .await
}
/// Adds a PDF. The file comes as the raw body, not as JSON, so a large
/// article does not cross as a list of numbers. `x-nota` names the note to
/// attach it to; without it, `x-pasta` (or none) is the folder where a new
/// reference note is made. Names come URI-encoded, since headers are ASCII.
#[tauri::command]
async fn pdf_add(b: B<'_>, request: tauri::ipc::Request<'_>) -> CmdResult<qn_core::PdfAdded> {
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
    let note = header("x-nota")?;
    let folder = header("x-pasta")?;
    let name = header("x-nome")?.unwrap_or_default();
    let bytes = bytes.clone();
    blocking(&b, move |b| match note {
        Some(note) => b.attach_pdf(&note, &name, &bytes),
        None => b.add_pdf(folder.as_deref(), &name, &bytes),
    })
    .await
}
#[tauri::command]
async fn attachments_list(b: B<'_>, note_id: String) -> CmdResult<Vec<qn_core::AttachmentInfo>> {
    blocking(&b, move |b| b.attachments(&note_id)).await
}
/// Saves an opened copy of an attached PDF in the Downloads folder, under a
/// name not taken there, and says where it went.
#[tauri::command]
async fn attachment_save(app: tauri::AppHandle, b: B<'_>, id: String) -> CmdResult<String> {
    let dir = app
        .path()
        .download_dir()
        .map_err(|_| Msg::new("export_no_folder"))?;
    blocking(&b, move |b| {
        let (info, bytes) = b.attachment_file(&id)?;
        backend::save_pdf(&dir, &info.name, &bytes).map(|p| p.display().to_string())
    })
    .await
}
#[tauri::command]
async fn attachment_remove(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.remove_attachment(&id)).await
}
#[tauri::command]
async fn note_move(b: B<'_>, id: String, folder_id: Option<String>) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| b.move_note(&id, folder_id.as_deref())).await
}
#[tauri::command]
async fn note_pin(b: B<'_>, id: String, pinned: bool) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| b.pin_note(&id, pinned)).await
}
#[tauri::command]
async fn note_trash(b: B<'_>, id: String) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| b.trash_note(&id)).await
}
#[tauri::command]
async fn note_restore(b: B<'_>, id: String) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| b.restore_note(&id)).await
}
#[tauri::command]
async fn note_purge(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.purge_note(&id)).await
}
#[tauri::command]
async fn search(b: B<'_>, query: String) -> CmdResult<Vec<SearchHit>> {
    blocking(&b, move |b| b.search(&query)).await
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
#[tauri::command]
async fn cover_delete(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.cover_delete(&id)).await
}
#[tauri::command]
async fn note_cover(b: B<'_>, id: String) -> CmdResult<qn_core::NoteCover> {
    blocking(&b, move |b| b.note_cover(&id)).await
}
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
/// The library's search inside the PDFs of the notes.
#[tauri::command]
async fn pdf_search(b: B<'_>, query: String) -> CmdResult<Vec<PdfHit>> {
    blocking(&b, move |b| b.search_pdfs(&query)).await
}
#[tauri::command]
async fn semantic_status(b: B<'_>) -> CmdResult<SemanticStatus> {
    blocking(&b, |b| b.semantic_status()).await
}
#[tauri::command]
async fn semantic_download(b: B<'_>) -> CmdResult<()> {
    blocking(&b, backend::Backend::semantic_download).await
}
#[tauri::command]
async fn semantic_enable(b: B<'_>, on: bool) -> CmdResult<()> {
    blocking(&b, move |b| b.semantic_enable(on)).await
}
#[tauri::command]
async fn semantic_remove(b: B<'_>) -> CmdResult<()> {
    blocking(&b, |b| b.semantic_remove()).await
}
#[tauri::command]
async fn ask_status(b: B<'_>) -> CmdResult<AskStatus> {
    blocking(&b, |b| b.ask_status()).await
}
#[tauri::command]
async fn cloud_status(b: B<'_>) -> CmdResult<ask::CloudStatus> {
    blocking(&b, |b| b.cloud_status()).await
}
#[tauri::command]
async fn cloud_set_key(b: B<'_>, key: String) -> CmdResult<()> {
    let key = zeroize::Zeroizing::new(key);
    blocking(&b, move |b| b.cloud_set_key(key)).await
}
#[tauri::command]
async fn cloud_forget_key(b: B<'_>) -> CmdResult<()> {
    blocking(&b, |b| b.cloud_forget_key()).await
}
#[tauri::command]
async fn cloud_use(b: B<'_>, on: bool) -> CmdResult<()> {
    blocking(&b, move |b| b.cloud_use(on)).await
}
#[tauri::command]
async fn ask_download(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.ask_download(&id)).await
}
#[tauri::command]
async fn ask_cancel_download(b: B<'_>) -> CmdResult<()> {
    blocking(&b, |b| {
        b.ask_cancel_download();
        Ok(())
    })
    .await
}
#[tauri::command]
async fn ask_choose(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.ask_choose(&id)).await
}
#[tauri::command]
async fn ask_remove(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.ask_remove(&id)).await
}
#[tauri::command]
async fn ask_prepare(b: B<'_>) -> CmdResult<()> {
    blocking(&b, backend::Backend::ask_prepare).await
}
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
#[tauri::command]
async fn note_diagram(b: B<'_>, id: String, job: Option<u64>) -> CmdResult<ask::DiagramOutcome> {
    // Only Mermaid text crosses back; the board stores it through its own
    // history. `job` is the window's tag for this one, so its stop
    // reaches nothing else.
    blocking(&b, move |b| b.note_diagram_as(&id, job)).await
}
#[tauri::command]
async fn board_arrange(
    b: B<'_>,
    shapes: Vec<ask::BoardShape>,
    request: String,
    job: Option<u64>,
) -> CmdResult<ask::BoardOutcome> {
    // Only the list's kinds and words come in, and only checked actions go
    // back; the board carries them out through its own history. `job` is
    // the window's tag for this one, so its stop reaches nothing else.
    blocking(&b, move |b| b.board_arrange_as(&shapes, &request, job)).await
}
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
/// The articles of the library view, with the folders inside `folder`.
#[tauri::command]
async fn library_list(b: B<'_>, folder: Option<String>) -> CmdResult<Vec<ask::LibraryRow>> {
    blocking(&b, move |b| b.library_list(folder.as_deref())).await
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
#[tauri::command]
async fn ask_conversations(b: B<'_>) -> CmdResult<Vec<qn_core::ChatSummary>> {
    blocking(&b, |b| b.ask_conversations()).await
}
#[tauri::command]
async fn ask_conversation(b: B<'_>, id: String) -> CmdResult<Vec<qn_core::ChatMessage>> {
    blocking(&b, move |b| b.ask_conversation(&id)).await
}
#[tauri::command]
async fn ask_delete_conversation(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.ask_delete_conversation(&id)).await
}
#[tauri::command]
async fn memory_list(b: B<'_>) -> CmdResult<Vec<qn_core::Fact>> {
    blocking(&b, |b| b.memory_list()).await
}
#[tauri::command]
async fn memory_add(b: B<'_>, text: String) -> CmdResult<qn_core::Fact> {
    blocking(&b, move |b| b.memory_add(&text)).await
}
#[tauri::command]
async fn memory_edit(b: B<'_>, id: String, text: String) -> CmdResult<qn_core::Fact> {
    blocking(&b, move |b| b.memory_edit(&id, &text)).await
}
#[tauri::command]
async fn memory_delete(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.memory_delete(&id)).await
}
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
#[tauri::command]
async fn voice_status(b: B<'_>) -> CmdResult<VoiceStatus> {
    blocking(&b, |b| b.voice_status()).await
}
#[tauri::command]
async fn voice_download(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.voice_download(&id)).await
}
#[tauri::command]
async fn voice_choose(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.voice_choose(&id)).await
}
#[tauri::command]
async fn voice_language(b: B<'_>, language: String) -> CmdResult<()> {
    blocking(&b, move |b| b.voice_language(&language)).await
}
#[tauri::command]
async fn voice_remove(b: B<'_>, id: String) -> CmdResult<()> {
    blocking(&b, move |b| b.voice_remove(&id)).await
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
#[tauri::command]
async fn dictation_start(b: B<'_>) -> CmdResult<()> {
    blocking(&b, |b| b.dictation_start()).await
}
#[tauri::command]
async fn dictation_stop(b: B<'_>) -> CmdResult<String> {
    blocking(&b, |b| b.dictation_stop()).await
}
#[tauri::command]
async fn canvas_elements(b: B<'_>, id: String) -> CmdResult<Vec<CanvasElement>> {
    blocking(&b, move |b| b.canvas_elements(&id)).await
}
#[tauri::command]
async fn canvas_put(
    b: B<'_>,
    id: String,
    element_id: String,
    json: String,
) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| b.canvas_put(&id, &element_id, &json)).await
}
#[tauri::command]
async fn canvas_remove(b: B<'_>, id: String, element_id: String) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| b.canvas_remove(&id, &element_id)).await
}
#[tauri::command]
async fn canvas_apply(
    b: B<'_>,
    id: String,
    puts: Vec<CanvasElement>,
    removes: Vec<String>,
) -> CmdResult<NoteSummary> {
    blocking(&b, move |b| b.canvas_apply(&id, puts, removes)).await
}
#[tauri::command]
async fn sync_info(b: B<'_>) -> CmdResult<SyncInfo> {
    blocking(&b, |b| b.sync_info()).await
}
#[tauri::command]
async fn sync_enable(b: B<'_>, server: String) -> CmdResult<SyncInfo> {
    blocking(&b, move |b| b.sync_enable(&server)).await
}
#[tauri::command]
async fn sync_disable(b: B<'_>) -> CmdResult<SyncInfo> {
    blocking(&b, |b| b.sync_disable()).await
}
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
#[tauri::command]
async fn note_set_role(
    b: B<'_>,
    id: String,
    code: String,
    role: String,
) -> CmdResult<Vec<MemberDto>> {
    b.set_member_role(&id, &code, &role).await
}
#[tauri::command]
async fn note_writable(b: B<'_>, id: String) -> CmdResult<bool> {
    blocking(&b, move |b| b.note_writable(&id)).await
}
#[tauri::command]
async fn note_compact(b: B<'_>, id: String) -> CmdResult<()> {
    b.compact_note(&id).await
}
#[tauri::command]
async fn contacts_list(b: B<'_>) -> CmdResult<Vec<Contact>> {
    blocking(&b, |b| b.contacts()).await
}
#[tauri::command]
async fn contact_verify(b: B<'_>, code: String, verified: bool) -> CmdResult<Vec<Contact>> {
    blocking(&b, move |b| b.verify_contact(&code, verified)).await
}
#[tauri::command]
async fn contact_name(b: B<'_>, code: String, name: String) -> CmdResult<Vec<Contact>> {
    blocking(&b, move |b| b.name_contact(&code, &name)).await
}
#[tauri::command]
async fn devices_list(b: B<'_>) -> CmdResult<()> {
    b.list_devices().await
}
#[tauri::command]
async fn device_revoke(b: B<'_>, device: String) -> CmdResult<()> {
    b.revoke_device(&device).await
}
#[tauri::command]
async fn note_unshare(b: B<'_>, id: String, code: String) -> CmdResult<Vec<MemberDto>> {
    b.unshare_note(&id, &code).await
}
#[tauri::command]
async fn note_members(b: B<'_>, id: String) -> CmdResult<Vec<MemberDto>> {
    blocking(&b, move |b| b.members(&id)).await
}
#[tauri::command]
async fn shares_incoming(b: B<'_>) -> CmdResult<Vec<IncomingShareDto>> {
    blocking(&b, |b| b.incoming_shares()).await
}
#[tauri::command]
async fn share_accept(b: B<'_>, id: u64) -> CmdResult<String> {
    blocking(&b, move |b| b.accept_share(id)).await
}
#[tauri::command]
async fn share_decline(b: B<'_>, id: u64) -> CmdResult<()> {
    blocking(&b, move |b| b.decline_share(id)).await
}
#[tauri::command]
async fn master_rotation_begin(b: B<'_>, password: Secret) -> CmdResult<backend::Words> {
    blocking(&b, move |b| b.begin_master_rotation(password.expose())).await
}
#[tauri::command]
async fn master_rotation_pending(b: B<'_>) -> CmdResult<bool> {
    blocking(&b, |b| b.master_rotation_pending()).await
}
#[tauri::command]
async fn master_rotation_cancel(b: B<'_>) -> CmdResult<()> {
    blocking(&b, |b| b.cancel_master_rotation()).await
}
#[tauri::command]
async fn master_rotation_confirm(b: B<'_>, phrase: Secret) -> CmdResult<()> {
    blocking(&b, move |b| b.confirm_master_rotation(phrase.expose())).await
}
#[tauri::command]
async fn carry_left(b: B<'_>) -> CmdResult<keys::CarryDto> {
    blocking(&b, |b| b.carry_left()).await
}
#[tauri::command]
async fn vault_relink(b: B<'_>, phrase: Secret, password: Secret) -> CmdResult<()> {
    let backend = Arc::clone(b.inner());
    backend
        .relink_device(phrase.expose(), password.expose())
        .await
}
#[tauri::command]
async fn handovers_incoming(b: B<'_>) -> CmdResult<Vec<keys::IncomingHandoverDto>> {
    blocking(&b, |b| b.incoming_handovers()).await
}
#[tauri::command]
async fn handover_accept(b: B<'_>, id: u64) -> CmdResult<()> {
    b.accept_handover(id).await
}
#[tauri::command]
async fn handover_decline(b: B<'_>, id: u64) -> CmdResult<()> {
    blocking(&b, move |b| b.decline_handover(id)).await
}
#[tauri::command]
async fn vault_link(b: B<'_>, server: String, phrase: Secret, password: Secret) -> CmdResult<()> {
    let backend = Arc::clone(b.inner());
    backend
        .link_device(&server, phrase.expose(), password.expose())
        .await
}
#[tauri::command]
async fn engine_functions(b: B<'_>) -> CmdResult<Vec<FunctionInfo>> {
    blocking(&b, |b| b.functions()).await
}
#[tauri::command]
async fn engine_render(b: B<'_>, source: String, doctype: Option<String>) -> CmdResult<Rendered> {
    blocking(&b, move |b| b.render(source, doctype)).await
}

/// What the system refused of [`qn_ask::sidecar::harden_process`], in
/// words for the log.
fn hardening_warnings(h: qn_ask::sidecar::Hardening) -> Vec<&'static str> {
    let mut out = Vec::new();
    if cfg!(any(target_os = "linux", target_os = "android")) && !h.memory_closed {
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
    tauri::Builder::default()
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
            backend.start_voice();
            let handle = app.handle().clone();
            backend.set_ask_notifier(move |e| {
                let _ = handle.emit("pergunta", e);
            });
            app.manage(backend);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            vault_status,
            vault_create,
            vault_unlock,
            vault_recover,
            vault_lock,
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
            folder_move,
            folder_set_style,
            folder_delete,
            notes_list,
            notes_trashed,
            note_create,
            note_read,
            note_edit,
            note_set_text,
            references_import,
            references_export,
            references_save,
            note_move,
            note_pin,
            note_trash,
            note_restore,
            note_purge,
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
            semantic_enable,
            semantic_remove,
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
            reference_grobid,
            summary_get,
            summary_make,
            summary_correct,
            grobid_get,
            grobid_set,
            ask_conversations,
            ask_conversation,
            ask_delete_conversation,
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
            voice_transcribe_audio,
            pdf_add,
            attachments_list,
            attachment_save,
            attachment_remove,
            dictation_start,
            dictation_stop,
            canvas_elements,
            canvas_put,
            canvas_remove,
            canvas_apply,
            engine_functions,
            engine_render,
            sync_info,
            sync_enable,
            sync_disable,
            note_share,
            note_unshare,
            note_members,
            note_set_role,
            note_writable,
            note_compact,
            contacts_list,
            contact_verify,
            contact_name,
            devices_list,
            device_revoke,
            shares_incoming,
            share_accept,
            share_decline,
            vault_link,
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
