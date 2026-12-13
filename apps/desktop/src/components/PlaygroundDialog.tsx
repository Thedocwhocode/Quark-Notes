// "O que o servidor vê": the open note beside what the sync server would
// receive for it. The right side is not a drawing: Rust seals a full copy
// of the note the way an edit is sealed, checks it and shows the bytes,
// and nothing is sent. Like a sealed envelope held up to the letter inside.
import { useEffect, useState, type ReactNode } from "react";
import { Alert, Button, Dialog, Icon, Progress } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import type { Playground, PlaygroundChecks, PlaygroundSealed } from "../lib/types";
import { useT, type I18n } from "../i18n";

export interface PlaygroundDialogProps {
  /** The note to show; the dialog is closed while null. */
  noteId: string | null;
  /** A board shows its words on the left, a document its text. */
  kind: string;
  onClose: () => void;
}

/** What "how you see it" says for each kind of note; a text note by default. */
function yours(t: I18n["t"], kind: string): string {
  switch (kind) {
    case "canvas":
      return t("playground:yours_board");
    case "table":
      return t("playground:yours_table");
    case "mindmap":
      return t("playground:yours_mindmap");
    case "dashboard":
      return t("playground:yours_dashboard");
    case "code":
      return t("playground:yours_code");
    case "matrix":
      return t("playground:yours_matrix");
    case "screening":
      return t("playground:yours_screening");
    case "manuscript":
      return t("playground:yours_manuscript");
    default:
      return t("playground:yours_doc");
  }
}

/** Hex as byte pairs with a space between, so a long run wraps and reads in bytes. */
export function spacedHex(hex: string): string {
  return (hex.match(/.{1,2}/g) ?? []).join(" ");
}

/** One labelled part of the sealed blob: its name, whether the server reads it, and its bytes. */
function Part({ name, clear, note, children }: { name: string; clear: boolean; note: string; children: ReactNode }) {
  const { t } = useT();
  return (
    <div className="qn-pg-part">
      <div className="qn-pg-part-head">
        <strong>{name}</strong>
        <span className={clear ? "qn-pg-clear" : "qn-pg-sealed"}>
          {clear ? t("playground:in_clear") : t("playground:sealed")}
        </span>
      </div>
      <div className="qn-pg-note">{note}</div>
      <code className="qn-pg-bytes">{children}</code>
    </div>
  );
}

/** The blob cut into its parts, in the order they go on the wire, then its sizes. */
function SealedView({ s, t }: { s: PlaygroundSealed; t: I18n["t"] }) {
  const more = s.cipher_len - s.cipher_head.length / 2;
  return (
    <>
      <Part name={t("playground:key_version")} clear note={t("playground:key_version_note")}>
        {s.key_version}
      </Part>
      <Part name={t("playground:update_id")} clear note={t("playground:update_id_note")}>
        {spacedHex(s.update_id)}
      </Part>
      <Part name={t("playground:nonce")} clear note={t("playground:nonce_note")}>
        {spacedHex(s.nonce)}
      </Part>
      <Part name={t("playground:cipher")} clear={false} note={t("playground:cipher_note")}>
        {spacedHex(s.cipher_head)}
        {more > 0 && <span className="qn-pg-more"> {t("playground:cipher_more", { count: more })}</span>}
      </Part>
      <Part name={t("playground:tag")} clear={false} note={t("playground:tag_note")}>
        {spacedHex(s.tag)}
      </Part>
      <p className="qn-pg-sizes">
        {t("playground:sizes", { plain: s.plain_len, signed: s.signed_len, blob: s.blob_len, frame: s.frame_len })}
      </p>
    </>
  );
}

/** One check's line: a tick when it held, an alarm when it did not. */
function Check({ ok, children }: { ok: boolean; children: ReactNode }) {
  return (
    <li className={ok ? "qn-pg-ok" : "qn-pg-bad"}>
      <Icon name={ok ? "check_circle" : "error"} size={18} />
      <span>{children}</span>
    </li>
  );
}

/** The three checks run on the real blob. A failure is shown as the alarm it is. */
function ChecksView({ c, t }: { c: PlaygroundChecks; t: I18n["t"] }) {
  const clean = c.words_found.length === 0;
  return (
    <ul className="qn-pg-checks" aria-label={t("playground:checks")}>
      <Check ok={c.opens_with_key}>{c.opens_with_key ? t("playground:opens") : t("playground:opens_failed")}</Check>
      <Check ok={c.other_key_refused}>
        {c.other_key_refused ? t("playground:other_refused") : t("playground:other_opened")}
      </Check>
      <Check ok={clean}>
        {clean
          ? t("playground:no_words", { count: c.words_looked_for })
          : t("playground:words_found", { words: c.words_found.join(", ") })}
      </Check>
    </ul>
  );
}

/** The playground dialog: the note as you see it on the left, the server's envelope on the right. */
export function PlaygroundDialog({ noteId, kind, onClose }: PlaygroundDialogProps) {
  const api = useApi();
  const { t } = useT();
  const [view, setView] = useState<Playground | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  // Each press of "Cifrar de novo" starts a new round. A new round or a new
  // note drops the answer still on its way, so a slow one cannot replace it.
  const [round, setRound] = useState(0);

  // Seals on each round: new random bytes every time, the same note.
  useEffect(() => {
    if (!noteId) {
      setView(null);
      return;
    }
    let live = true;
    setBusy(true);
    setError(null);
    api
      .notePlayground(noteId)
      .then((p) => live && setView(p))
      .catch((e) => live && setError(errorText(e)))
      .finally(() => live && setBusy(false));
    return () => {
      live = false;
    };
  }, [api, noteId, round]);

  const shown = view && view.note_id === noteId ? view : null;
  return (
    <Dialog
      open={noteId !== null}
      onClose={onClose}
      size="md"
      title={t("playground:title")}
      actions={
        <>
          <Button variant="text" disabled={busy || !shown?.sealed} onClick={() => setRound((r) => r + 1)}>
            {t("playground:reseal")}
          </Button>
          <Button variant="filled" onClick={onClose}>
            {t("playground:close")}
          </Button>
        </>
      }
    >
      <p className="qn-pg-intro">{t("playground:intro")}</p>
      {error && <Alert severity="error">{error}</Alert>}
      {!shown && !error && <Progress aria-label={t("playground:loading")} />}
      {shown && (
        <>
          {!shown.sync_on && <Alert severity="info">{t("playground:sync_off")}</Alert>}
          {shown.cloud_on && <Alert severity="warning">{t("playground:cloud_on")}</Alert>}
          <div className="qn-pg-grid">
            <section aria-label={t("playground:yours")}>
              <h3>{t("playground:yours")}</h3>
              <div className="qn-pg-note">{yours(t, kind)}</div>
              <pre className="qn-pg-plain">{shown.body || t("playground:empty")}</pre>
            </section>
            <section aria-label={t("playground:server")}>
              <h3>{t("playground:server")}</h3>
              {shown.held && (
                <Alert severity="info">
                  {shown.held === "read_only" ? t("playground:held_read_only") : t("playground:held_awaiting_pass")}
                </Alert>
              )}
              <Part name={t("playground:doc")} clear note={t("playground:doc_note")}>
                {spacedHex(shown.doc)}
              </Part>
              <Part name={t("playground:account")} clear note={t("playground:account_note")}>
                {spacedHex(shown.account)}
              </Part>
              {shown.sealed && <SealedView s={shown.sealed} t={t} />}
              {shown.checks && <ChecksView c={shown.checks} t={t} />}
            </section>
          </div>
        </>
      )}
    </Dialog>
  );
}
