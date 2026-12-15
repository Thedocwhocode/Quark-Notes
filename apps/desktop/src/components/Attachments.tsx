// The files kept with a note, PDFs and images (phase 20, deliverable 3b):
// buttons beside the note's tools attach one, and a row above the text lists
// them, an image with its thumbnail, each with "Salvar cópia" (an opened
// copy in the Downloads folder: clean by default, without scripts, actions,
// forms, links or embedded files, or the original if asked for with a
// warning, and first shown to the computer's own antivirus when there is
// one: ClamAV or Defender, phase 14 deliverable 6) and "Remover". The files stay sealed in the
// vault; the window only ever holds the one being added. A PDF another
// device attached that is still on its way shows in the same row with how
// much of it came, or that its upload was not finished (protocol 13).
import { useCallback, useEffect, useRef, useState } from "react";
import { Button, Checkbox, Dialog, IconButton, Icon, Tooltip, type IconName } from "../ui";
import { useApi } from "../lib/context";
import { useAlive } from "../lib/alive";
import { errorText } from "../lib/api";
import { useT, type I18n } from "../i18n";
import type { AntivirusInfo, AttachmentInfo, IncomingAttachment, PdfAdded, SaveOutcome } from "../lib/types";
import { sizeText } from "../lib/size";
import { ConfirmDialog } from "./NameDialog";
import { MAX_PDF_BYTES, PDF_ACCEPT, pdfOutcome } from "./PdfDialog";
import { IMAGE_ACCEPT, ImageUnreadable, MAX_IMAGE_INPUT_BYTES, toPng } from "../lib/image";

/** The type the vault gives every image it keeps. */
export const PNG_MIME = "image/png";

/** What a button that attaches a file needs to know about its kind. */
type FileKind = {
  accept: string;
  icon: IconName;
  /** The label, and the one while the file is being kept. */
  label: string;
  busyLabel: string;
  /** The largest file picked, in bytes. */
  maxBytes: number;
  testId: string;
  /** The bytes that go to the vault for the picked file. */
  read: (f: File) => Promise<Uint8Array>;
  /** Sends them to the vault under the file's name. */
  send: (name: string, bytes: Uint8Array) => Promise<PdfAdded>;
  /** Says what happened, in words. */
  outcome: (r: PdfAdded) => string;
};

/** The props shared by "Anexar PDF" and "Anexar imagem". */
type AttachProps = {
  noteId: string;
  disabled?: boolean;
  /** Says what happened, in words, once the vault has the file. */
  onDone: (r: PdfAdded, text: string) => void;
  onError: (text: string) => void;
};

/** "Anexar PDF", beside the note's other tools. */
export function AttachPdfButton(props: AttachProps) {
  const api = useApi();
  const { t } = useT();
  return (
    <AttachFileButton
      {...props}
      kind={{
        accept: PDF_ACCEPT,
        icon: "attach_file",
        label: t("attachments:attach"),
        busyLabel: t("attachments:adding"),
        maxBytes: MAX_PDF_BYTES,
        testId: "anexar-pdf",
        read: async (f) => new Uint8Array(await f.arrayBuffer()),
        send: (name, bytes) => api.attachPdf(props.noteId, name, bytes),
        outcome: (r) => pdfOutcome(r, t),
      }}
    />
  );
}

/** "Anexar imagem": the picture is drawn again as a PNG in the window
 *  before it goes to the vault (see `lib/image.ts`). */
export function AttachImageButton(props: AttachProps) {
  const api = useApi();
  const { t } = useT();
  return (
    <AttachFileButton
      {...props}
      kind={{
        accept: IMAGE_ACCEPT,
        icon: "add_photo_alternate",
        label: t("attachments:attach_image"),
        busyLabel: t("attachments:adding_image"),
        maxBytes: MAX_IMAGE_INPUT_BYTES,
        testId: "anexar-imagem",
        read: toPng,
        send: (name, png) => api.attachImage(props.noteId, name, png),
        outcome: (r) => imageOutcome(r, t),
      }}
    />
  );
}

/** What happened to an image sent to the vault, in words. */
export function imageOutcome(r: PdfAdded, t: I18n["t"]): string {
  if (r.outcome === "already_kept") return pdfOutcome(r, t);
  return t("attachments:image_kept", { title: r.note.title.trim() || t("notes:untitled") });
}

/** A button that picks one file of `kind` and attaches it to the note. */
function AttachFileButton({ disabled, onDone, onError, kind }: Omit<AttachProps, "noteId"> & { kind: FileKind }) {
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
      if (f.size > kind.maxBytes) {
        onError(t("errors:attachment_too_large", { megabytes: kind.maxBytes / (1024 * 1024) }));
        return;
      }
      const bytes = await kind.read(f);
      if (!alive.current) return;
      const r = await kind.send(f.name, bytes);
      if (alive.current) onDone(r, kind.outcome(r));
    } catch (e) {
      if (!alive.current) return;
      onError(e instanceof ImageUnreadable ? t("errors:attachment_not_image") : errorText(e));
    } finally {
      if (alive.current) setBusy(false);
      if (file.current) file.current.value = "";
    }
  }
  const label = busy ? kind.busyLabel : kind.label;
  return (
    <>
      <Tooltip title={label}>
        <IconButton
          size="small"
          label={label}
          icon={kind.icon}
          disabled={disabled || busy}
          onClick={() => file.current?.click()}
          style={{ flexShrink: 0 }}
        />
      </Tooltip>
      <input
        ref={file}
        type="file"
        accept={kind.accept}
        hidden
        data-testid={kind.testId}
        onChange={(e) => void attach(e.target.files?.[0])}
      />
    </>
  );
}

/** A copy the antivirus held back, with what "save anyway" needs. */
type Held = { a: AttachmentInfo; original: boolean; outcome: SaveOutcome };

/** The note's files, or nothing when it has none. */
export function AttachmentsBar({
  noteId,
  version,
  readOnly,
  onNotice,
  onError,
  onRead,
}: {
  noteId: string;
  /** Bumped when a file was attached, so the list is read again. */
  version: number;
  readOnly?: boolean;
  onNotice: (text: string) => void;
  onError: (text: string) => void;
  /** Opens a PDF in the app's reader (phase 16); without it, no "read" button. */
  onRead?: (a: AttachmentInfo) => void;
}) {
  const api = useApi();
  const { t, locale } = useT();
  const [list, setList] = useState<AttachmentInfo[]>([]);
  const [incoming, setIncoming] = useState<IncomingAttachment[]>([]);
  const [busy, setBusy] = useState<string | null>(null);
  const [removing, setRemoving] = useState<AttachmentInfo | null>(null);
  const [saving, setSaving] = useState<AttachmentInfo | null>(null);
  // A copy the antivirus check held back, with how it was asked for, so
  // "save anyway" saves the same copy, unchecked.
  const [held, setHeldState] = useState<Held | null>(null);
  // The same answer, read at once by a list read that ends before the next
  // render: it must learn of an answer it would otherwise drop unseen.
  const heldRef = useRef<Held | null>(null);
  const setHeld = useCallback((h: Held | null) => {
    heldRef.current = h;
    setHeldState(h);
  }, []);
  // Each read is numbered, so one that ends late (for a note closed since)
  // never replaces the list of the note now open.
  const reads = useRef(0);
  const noteRef = useRef(noteId);
  noteRef.current = noteId;
  // The files shown now, for an answer that comes back after the list
  // has changed.
  const listRef = useRef(list);
  listRef.current = list;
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
    setHeld(null);
    setAnnounce("");
    seen.current = null;
  }, [noteId, setHeld]);

  useEffect(() => {
    const read = ++reads.current;
    // Read apart: a failure of one list never hides the other.
    const fresh = () => alive.current && read === reads.current;
    const failed = (e: unknown) => {
      if (fresh()) onError(errorText(e));
    };
    api.attachments(noteId).then((l) => {
      if (!fresh()) return;
      // Read at once by an antivirus answer that comes back before the
      // next render.
      listRef.current = l;
      setList(l);
      // A question about a file no longer here has nothing to act on.
      const here = (a: AttachmentInfo | null) => (a && l.some((x) => x.id === a.id) ? a : null);
      setSaving(here);
      setRemoving(here);
      // An antivirus answer about a file gone has no dialog to open, but
      // the person still learns the copy was not saved, and why.
      const h = heldRef.current;
      if (h && !here(h.a)) {
        setHeld(null);
        onError(heldText(h.outcome, h.a.name, t));
      }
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

  async function save(a: AttachmentInfo, original: boolean, scan: boolean, allowSend: boolean) {
    setBusy(a.id);
    try {
      const outcome = await api.saveAttachment(a.id, original, scan, allowSend);
      // The dialog only opens for a file still shown: with the bar gone
      // (another kind of note, the library or the trash open), another
      // note open by now, or the file gone from this one, there is nothing
      // to ask about, but the person still learns the copy was not saved,
      // and why. The list is read as it is now, not as last drawn.
      const shown =
        alive.current && noteRef.current === a.note_id && listRef.current.some((x) => x.id === a.id);
      if (outcome.kind === "saved") {
        if (alive.current) onNotice(t("attachments:saved", { path: outcome.path }));
      } else if (shown) setHeld({ a, original, outcome });
      else onError(heldText(outcome, a.name, t));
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
            {a.mime === PNG_MIME ? <ImageThumb attachment={a} /> : <Icon name="picture_as_pdf" size={18} />}
            <span className="qn-text" style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", maxWidth: 260 }} title={a.name}>
              {a.name}
            </span>
            <span className="qn-text" style={{ fontSize: 12, color: "var(--md-sys-color-on-surface-variant)", whiteSpace: "nowrap" }}>
              {sizeText(a.size, locale)}
            </span>
            {onRead && a.mime !== PNG_MIME && (
              <Tooltip title={t("attachments:read")}>
                <IconButton size="small" icon="visibility" label={t("attachments:read_label", { name: a.name })} onClick={() => onRead(a)} />
              </Tooltip>
            )}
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
        image={saving?.mime === PNG_MIME}
        onClose={() => setSaving(null)}
        onConfirm={async (original, scan, allowSend) => {
          const a = saving;
          setSaving(null);
          if (a) await save(a, original, scan, allowSend);
        }}
      />
      <ConfirmDialog
        open={!!held && held.a.note_id === noteId}
        title={t("attachments:held_title")}
        body={held ? heldText(held.outcome, held.a.name, t) : ""}
        confirm={held?.outcome.kind === "unchecked" ? t("attachments:held_save_unchecked") : t("attachments:held_save_anyway")}
        onClose={() => setHeld(null)}
        onConfirm={async () => {
          const h = held;
          setHeld(null);
          if (h) await save(h.a, h.original, false, false);
        }}
      />
      <ConfirmDialog
        open={!!removing && removing.note_id === noteId}
        title={removing?.mime === PNG_MIME ? t("attachments:remove_image_title") : t("attachments:remove_title")}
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

/**
 * Why a copy was not saved, in words: what the antivirus said, or why the
 * file could not be checked. Nothing was saved, and the app deletes
 * nothing: the person decides (phase 14 deliverable 6).
 */
export function heldText(outcome: SaveOutcome, name: string, t: I18n["t"]): string {
  switch (outcome.kind) {
    case "flagged":
      return outcome.signature
        ? t("attachments:held_flagged_named", { name, scanner: outcome.scanner, signature: outcome.signature })
        : t("attachments:held_flagged", { name, scanner: outcome.scanner });
    case "doubtful":
      return t("attachments:held_doubtful", { name, scanner: outcome.scanner });
    case "unchecked":
      return t(`attachments:held_unchecked_${outcome.reason}`, { name });
    case "saved":
      return "";
  }
}

/** The longest side of an image's thumbnail in the list, in CSS pixels. */
const THUMB_SIDE = 40;

/**
 * An image's thumbnail, read from the vault as its clean copy and shown from
 * memory: the bytes become a `blob:` address that lives only while the
 * thumbnail is on screen, never a file on disk. Until it is read (or when
 * it cannot be) an image icon stands in its place.
 */
function ImageThumb({ attachment }: { attachment: AttachmentInfo }) {
  const api = useApi();
  const { t } = useT();
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    let current = true;
    let made: string | null = null;
    api.attachmentView(attachment.id).then(
      (bytes) => {
        if (!current) return;
        made = URL.createObjectURL(new Blob([bytes], { type: PNG_MIME }));
        setUrl(made);
      },
      // A thumbnail that cannot be read leaves the icon: the file is still
      // listed, and saving a copy says what went wrong.
      () => undefined,
    );
    return () => {
      current = false;
      if (made) URL.revokeObjectURL(made);
      setUrl(null);
    };
  }, [api, attachment.id]);
  if (!url) return <Icon name="image" size={18} />;
  return (
    <img
      src={url}
      alt={t("attachments:image_alt", { name: attachment.name })}
      style={{ width: THUMB_SIDE, height: THUMB_SIDE, objectFit: "cover", borderRadius: 4, flexShrink: 0 }}
    />
  );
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
 * may carry; the tick starts off each time the dialog opens. When the
 * computer has an antivirus the app can ask (deliverable 6), a second tick
 * checks the copy first: on by default when the file stays on the computer,
 * off when the check may send it to Microsoft, which the dialog says in
 * those words, so the person agrees each time. Saving waits until the app
 * has said whether there is an antivirus, so a quick click never skips a
 * check that comes ticked. When the app could not tell, the dialog says so
 * and its button says the copy goes unchecked, never as if there were
 * simply no antivirus.
 */
function SaveCopyDialog({
  open,
  name,
  image,
  onClose,
  onConfirm,
}: {
  open: boolean;
  name: string;
  /** An image: the vault keeps only its clean copy, so there is no
   *  original to offer. */
  image?: boolean;
  onClose: () => void;
  onConfirm: (original: boolean, scan: boolean, allowSend: boolean) => void;
}) {
  const api = useApi();
  const { t } = useT();
  const [original, setOriginal] = useState(false);
  const [antivirus, setAntivirus] = useState<AntivirusInfo | null>(null);
  const [scan, setScan] = useState(false);
  // True until the app has answered whether there is an antivirus.
  const [looking, setLooking] = useState(true);
  // The app could not tell whether there is one.
  const [unknown, setUnknown] = useState(false);
  useEffect(() => {
    if (!open) return;
    setOriginal(false);
    setAntivirus(null);
    setScan(false);
    setLooking(true);
    setUnknown(false);
    let current = true;
    // Asked each time: Defender's settings may have changed since.
    api.antivirusInfo().then(
      (av) => {
        if (!current) return;
        setAntivirus(av);
        setScan(!!av && !av.may_send);
        setLooking(false);
      },
      // No answer is not "no antivirus": the dialog says the copy would go
      // unchecked, and the person chooses.
      () => {
        if (!current) return;
        setUnknown(true);
        setLooking(false);
      },
    );
    return () => {
      current = false;
    };
  }, [api, open]);
  const checking = !!antivirus && scan;
  return (
    <Dialog
      open={open}
      onClose={onClose}
      size="xs"
      title={t("attachments:save_title")}
      actions={
        <>
          <Button onClick={onClose}>{t("ui:cancel")}</Button>
          <Button
            tone="error"
            variant="filled"
            disabled={looking}
            onClick={() => onConfirm(original, checking, checking && !!antivirus?.may_send)}
          >
            {unknown ? t("attachments:held_save_unchecked") : t("attachments:save_confirm")}
          </Button>
        </>
      }
    >
      <p style={{ marginTop: 0 }}>{t("attachments:save_body", { name })}</p>
      {image ? (
        <p>{t("attachments:save_image_hint")}</p>
      ) : (
        <>
          <p>{original ? t("attachments:save_original_hint") : t("attachments:save_clean_hint")}</p>
          <Checkbox checked={original} onChange={setOriginal} label={t("attachments:save_original")} />
        </>
      )}
      {looking && <p role="status">{t("attachments:scan_looking")}</p>}
      {unknown && <p role="alert">{t("attachments:scan_info_failed")}</p>}
      {antivirus && (
        <>
          <Checkbox checked={scan} onChange={setScan} label={t("attachments:scan", { scanner: antivirus.name })} />
          <p>
            {antivirus.may_send
              ? t("attachments:scan_may_send_hint", { scanner: antivirus.name })
              : t("attachments:scan_local_hint", { scanner: antivirus.name })}
          </p>
        </>
      )}
    </Dialog>
  );
}
