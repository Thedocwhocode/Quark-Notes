// The PDFs kept with a note: a button beside the note's tools attaches one,
// and a row above the text lists them, each with "Salvar cópia" (an opened
// copy in the Downloads folder: clean by default, without scripts, actions,
// forms, links or embedded files, or the original if asked for with a
// warning) and "Remover". The files stay sealed in the
// vault; the window only ever holds the one being added. A PDF another
// device attached that is still on its way shows in the same row with how
// much of it came, or that its upload was not finished (protocol 13).
import { useEffect, useRef, useState } from "react";
import { Button, Checkbox, Dialog, IconButton, Icon, Tooltip } from "../ui";
import { useApi } from "../lib/context";
import { useAlive } from "../lib/alive";
import { errorText } from "../lib/api";
import { useT, type I18n } from "../i18n";
import type { AttachmentInfo, IncomingAttachment, PdfAdded } from "../lib/types";
import { sizeText } from "../lib/size";
import { ConfirmDialog } from "./NameDialog";
import { MAX_PDF_BYTES, PDF_ACCEPT, pdfOutcome } from "./PdfDialog";

/** "Anexar PDF", beside the note's other tools. */
export function AttachPdfButton({
  noteId,
  disabled,
  onDone,
  onError,
}: {
  noteId: string;
  disabled?: boolean;
  /** Says what happened, in words, once the vault has the file. */
  onDone: (r: PdfAdded, text: string) => void;
  onError: (text: string) => void;
}) {
  const api = useApi();
  const { t } = useT();
  const file = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);
  const alive = useAlive();
  // A reply that comes after another note was opened (the button stays)
  // still says what it did: the file is in the vault either way. Once the
  // button is gone it says nothing; the note's list reads the vault again
  // when the note is opened.
  async function attach(f: File | undefined) {
    if (!f) return;
    setBusy(true);
    try {
      if (f.size > MAX_PDF_BYTES) {
        onError(t("errors:attachment_too_large", { megabytes: MAX_PDF_BYTES / (1024 * 1024) }));
        return;
      }
      const bytes = new Uint8Array(await f.arrayBuffer());
      if (!alive.current) return;
      const r = await api.attachPdf(noteId, f.name, bytes);
      if (alive.current) onDone(r, pdfOutcome(r, t));
    } catch (e) {
      if (alive.current) onError(errorText(e));
    } finally {
      if (alive.current) setBusy(false);
      if (file.current) file.current.value = "";
    }
  }
  const label = busy ? t("attachments:adding") : t("attachments:attach");
  return (
    <>
      <Tooltip title={label}>
        <IconButton
          size="small"
          label={label}
          icon="attach_file"
          disabled={disabled || busy}
          onClick={() => file.current?.click()}
          style={{ flexShrink: 0 }}
        />
      </Tooltip>
      <input
        ref={file}
        type="file"
        accept={PDF_ACCEPT}
        hidden
        data-testid="anexar-pdf"
        onChange={(e) => void attach(e.target.files?.[0])}
      />
    </>
  );
}

/** The note's PDFs, or nothing when it has none. */
export function AttachmentsBar({
  noteId,
  version,
  readOnly,
  onNotice,
  onError,
}: {
  noteId: string;
  /** Bumped when a PDF was attached, so the list is read again. */
  version: number;
  readOnly?: boolean;
  onNotice: (text: string) => void;
  onError: (text: string) => void;
}) {
  const api = useApi();
  const { t, locale } = useT();
  const [list, setList] = useState<AttachmentInfo[]>([]);
  const [incoming, setIncoming] = useState<IncomingAttachment[]>([]);
  const [busy, setBusy] = useState<string | null>(null);
  const [removing, setRemoving] = useState<AttachmentInfo | null>(null);
  const [saving, setSaving] = useState<AttachmentInfo | null>(null);
  // Each read is numbered, so one that ends late (for a note closed since)
  // never replaces the list of the note now open.
  const reads = useRef(0);
  const noteRef = useRef(noteId);
  noteRef.current = noteId;
  const alive = useAlive();
  // What a screen reader is told of the files on their way: only a file
  // left unfinished, or going on again, never each piece that comes.
  const [announce, setAnnounce] = useState("");
  // Each awaited file's last state (left unfinished or not), for the note
  // open; `null` until its first reading, which is shown, not announced.
  const seen = useRef<Map<string, boolean> | null>(null);

  // Another note: nothing of the one left behind stays. A question asked
  // about it never carries over: confirming it would save or remove the
  // wrong file. A reading again of the same note (a piece came, a file was
  // attached) keeps the list on screen and the question open.
  useEffect(() => {
    setList([]);
    setIncoming([]);
    setSaving(null);
    setRemoving(null);
    setAnnounce("");
    seen.current = null;
  }, [noteId]);

  useEffect(() => {
    const read = ++reads.current;
    // Read apart: a failure of one list never hides the other.
    const fresh = () => alive.current && read === reads.current;
    const failed = (e: unknown) => {
      if (fresh()) onError(errorText(e));
    };
    api.attachments(noteId).then((l) => {
      if (!fresh()) return;
      setList(l);
      // A question about a file no longer here has nothing to act on.
      const here = (a: AttachmentInfo | null) => (a && l.some((x) => x.id === a.id) ? a : null);
      setSaving(here);
      setRemoving(here);
    }, failed);
    api.incomingAttachments(noteId).then((l) => {
      if (!fresh()) return;
      setIncoming(l);
      const said = incomingNews(seen.current, l, t);
      seen.current = new Map(l.map((a) => [a.id, a.interrupted]));
      if (said) setAnnounce(said);
    }, failed);
    // onError is a callback from the parent and t follows the language;
    // reading again when either changes identity would only repeat the
    // same read.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [api, noteId, version]);

  async function save(a: AttachmentInfo, original: boolean) {
    setBusy(a.id);
    try {
      const path = await api.saveAttachment(a.id, original);
      if (alive.current) onNotice(t("attachments:saved", { path }));
    } catch (e) {
      if (alive.current) onError(errorText(e));
    } finally {
      if (alive.current) setBusy(null);
    }
  }

  async function remove(a: AttachmentInfo) {
    setBusy(a.id);
    try {
      await api.removeAttachment(a.id);
      if (!alive.current) return;
      if (noteRef.current === a.note_id) setList((l) => l.filter((x) => x.id !== a.id));
      onNotice(t("attachments:removed", { name: a.name }));
    } catch (e) {
      if (alive.current) onError(errorText(e));
    } finally {
      if (alive.current) setBusy(null);
    }
  }

  // Always in the page, so a change of its text is read out.
  const status = (
    <div role="status" aria-live="polite" className="qn-sr-only">
      {announce}
    </div>
  );
  if (list.length === 0 && incoming.length === 0) return status;
  return (
    <>
      {status}
      <div
        role="list"
        aria-label={t("attachments:list_label")}
        style={{ display: "flex", flexWrap: "wrap", gap: 8, padding: "6px 12px", borderBottom: "1px solid var(--md-sys-color-outline-variant)" }}
      >
        {list.map((a) => (
          <div
            role="listitem"
            key={a.id}
            style={{ display: "flex", alignItems: "center", gap: 4, padding: "2px 4px 2px 8px", borderRadius: 8, background: "var(--md-sys-color-surface-container)", minWidth: 0, maxWidth: "100%" }}
          >
            <Icon name="picture_as_pdf" size={18} />
            <span className="qn-text" style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", maxWidth: 260 }} title={a.name}>
              {a.name}
            </span>
            <span className="qn-text" style={{ fontSize: 12, color: "var(--md-sys-color-on-surface-variant)", whiteSpace: "nowrap" }}>
              {sizeText(a.size, locale)}
            </span>
            <Tooltip title={t("attachments:save_copy")}>
              <IconButton
                size="small"
                icon="download"
                label={t("attachments:save_copy_label", { name: a.name })}
                disabled={busy !== null}
                onClick={() => setSaving(a)}
              />
            </Tooltip>
            {!readOnly && (
              <Tooltip title={t("attachments:remove")}>
                <IconButton
                  size="small"
                  icon="delete"
                  label={t("attachments:remove_label", { name: a.name })}
                  disabled={busy !== null}
                  onClick={() => setRemoving(a)}
                />
              </Tooltip>
            )}
          </div>
        ))}
        {incoming.map((a) => (
          <IncomingRow key={a.id} file={a} />
        ))}
      </div>
      <SaveCopyDialog
        open={!!saving && saving.note_id === noteId}
        name={saving?.name ?? ""}
        onClose={() => setSaving(null)}
        onConfirm={async (original) => {
          const a = saving;
          setSaving(null);
          if (a) await save(a, original);
        }}
      />
      <ConfirmDialog
        open={!!removing && removing.note_id === noteId}
        title={t("attachments:remove_title")}
        body={t("attachments:remove_body", { name: removing?.name ?? "" })}
        confirm={t("attachments:remove")}
        onClose={() => setRemoving(null)}
        onConfirm={async () => {
          const a = removing;
          setRemoving(null);
          if (a) await remove(a);
        }}
      />
    </>
  );
}

/**
 * What to announce of a new reading of the files on their way, against
 * the last one (`null` for the note's first reading, which says nothing):
 * the files now left unfinished, and those going on again. Empty when no
 * file changed that way, so a piece that came is not read out.
 */
export function incomingNews(
  before: Map<string, boolean> | null,
  now: IncomingAttachment[],
  t: I18n["t"],
): string {
  if (!before) return "";
  const said: string[] = [];
  for (const a of now) {
    const was = before.get(a.id);
    if (was === undefined || was === a.interrupted) continue;
    said.push(
      a.interrupted
        ? t("attachments:incoming_now_interrupted", { name: a.name })
        : t("attachments:incoming_resumed", { name: a.name }),
    );
  }
  return said.join(" ");
}

/** A PDF on its way from another device: how much of it came, or that the
 * device sending it stopped before it finished (it comes only if that device
 * sends it again). Nothing to save or remove until it is here. */
function IncomingRow({ file }: { file: IncomingAttachment }) {
  const { t } = useT();
  const percent = file.pieces > 0 ? Math.floor((file.received * 100) / file.pieces) : 0;
  const status = file.interrupted
    ? t("attachments:incoming_interrupted")
    : t("attachments:incoming_progress", { percent });
  const hint = file.interrupted ? t("attachments:incoming_interrupted_hint", { name: file.name }) : undefined;
  return (
    <div
      role="listitem"
      aria-label={t("attachments:incoming_label", { name: file.name })}
      title={hint}
      style={{ display: "flex", alignItems: "center", gap: 4, padding: "2px 8px", borderRadius: 8, background: "var(--md-sys-color-surface-container)", opacity: 0.8, minWidth: 0, maxWidth: "100%" }}
    >
      <Icon name={file.interrupted ? "cloud_off" : "cloud_sync"} size={18} />
      <span className="qn-text" style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", maxWidth: 260 }}>
        {file.name}
      </span>
      <span
        className="qn-text"
        style={{ fontSize: 12, whiteSpace: "nowrap", color: file.interrupted ? "var(--md-sys-color-error)" : "var(--md-sys-color-on-surface-variant)" }}
      >
        {status}
      </span>
      {hint && <span className="qn-sr-only">{hint}</span>}
    </div>
  );
}

/**
 * Asks before a copy leaves the vault (phase 14 deliverable 5). The copy is
 * clean unless the person ticks "the original", which says what the original
 * may carry; the tick starts off each time the dialog opens.
 */
function SaveCopyDialog({
  open,
  name,
  onClose,
  onConfirm,
}: {
  open: boolean;
  name: string;
  onClose: () => void;
  onConfirm: (original: boolean) => void;
}) {
  const { t } = useT();
  const [original, setOriginal] = useState(false);
  useEffect(() => {
    if (open) setOriginal(false);
  }, [open]);
  return (
    <Dialog
      open={open}
      onClose={onClose}
      size="xs"
      title={t("attachments:save_title")}
      actions={
        <>
          <Button onClick={onClose}>{t("ui:cancel")}</Button>
          <Button tone="error" variant="filled" onClick={() => onConfirm(original)}>
            {t("attachments:save_confirm")}
          </Button>
        </>
      }
    >
      <p style={{ marginTop: 0 }}>{t("attachments:save_body", { name })}</p>
      <p>{original ? t("attachments:save_original_hint") : t("attachments:save_clean_hint")}</p>
      <Checkbox checked={original} onChange={setOriginal} label={t("attachments:save_original")} />
    </Dialog>
  );
}
