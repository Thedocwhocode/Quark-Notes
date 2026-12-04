// "Capa", beside the note's other tools: the gallery of cover templates,
// each drawn with this note's own data, and the template editor. Picking a
// cover keeps the choice in the note, so it travels with it to the other
// devices; a template written here travels in the vault's manifest.
//
// The note's data never becomes part of a template's text: Rust hands it to
// the engine as files the template reads with `.read {campo}`, and the
// engine writes them as plain text. The editor says so, and lists the fields.
import { useEffect, useMemo, useRef, useState } from "react";
import { Alert, Button, Chip, Dialog, IconButton, Progress, Segmented, TextField, Tooltip } from "../ui";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { useT } from "../i18n";
import { COVER_FIELDS, coverContext, templateName } from "../lib/cover";
import type { CoverChoice, CoverKind, CoverRendered, CoverTemplate, Diagnostic } from "../lib/types";
import { CoverThumb } from "./CoverThumb";

/** How long the editor waits after the last key before drawing again. */
export const PREVIEW_DELAY_MS = 350;

/** Line and column (from 1) of a UTF-16 offset in `text`. */
export function lineCol(text: string, offset: number): { line: number; col: number } {
  const before = text.slice(0, Math.max(0, Math.min(offset, text.length))).split("\n");
  return { line: before.length, col: before[before.length - 1].length + 1 };
}

/** Whether two cover choices are the same: the same kind and, for a template, the same one. */
function sameChoice(a: CoverChoice, b: CoverChoice): boolean {
  if (a.choice !== b.choice) return false;
  return a.choice !== "template" || (b.choice === "template" && a.template === b.template);
}

interface Draft {
  /** null for a new template. */
  id: string | null;
  name: string;
  kind: CoverKind;
  source: string;
}

/** The button in the note's toolbar, with its dialog. */
export function CoverButton({
  noteId,
  readOnly,
  onChanged,
}: {
  noteId: string;
  readOnly?: boolean;
  /** A choice or a template changed: the list draws its covers again. */
  onChanged: () => void;
}) {
  const { t } = useT();
  const [open, setOpen] = useState(false);
  return (
    <>
      <Tooltip title={t("cover:button")}>
        <IconButton
          size="small"
          label={t("cover:button")}
          icon="image"
          onClick={() => setOpen(true)}
          style={{ flexShrink: 0 }}
        />
      </Tooltip>
      <CoverDialog noteId={open ? noteId : null} readOnly={readOnly} onClose={() => setOpen(false)} onChanged={onChanged} />
    </>
  );
}

/** "Capa": the gallery of cover templates drawn with this note's data, and the template
 * editor. Open while `noteId` is set. */
export function CoverDialog({
  noteId,
  readOnly,
  onClose,
  onChanged,
}: {
  /** The note; the dialog is open while it is set. */
  noteId: string | null;
  readOnly?: boolean;
  onClose: () => void;
  onChanged: () => void;
}) {
  const api = useApi();
  const { t } = useT();
  const open = !!noteId;
  // `t` changes with the language, and the study names and colors with it.
  const ctx = useMemo(() => coverContext(t), [t]);
  const [templates, setTemplates] = useState<CoverTemplate[] | null>(null);
  const [choice, setChoice] = useState<CoverChoice | null>(null);
  const [previews, setPreviews] = useState<Record<string, CoverRendered | null>>({});
  const [draft, setDraft] = useState<Draft | null>(null);
  // The editor's preview, with the text it was drawn from: its problems
  // are counted in that text, not in what was typed since.
  const [draftCover, setDraftCover] = useState<{ cover: CoverRendered; source: string } | null>(null);
  const [drawing, setDrawing] = useState(false);
  const [deleting, setDeleting] = useState<CoverTemplate | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // Each opening, and each reload of the gallery, is numbered: a reply
  // that comes after a newer one asked is dropped.
  const opening = useRef(0);
  const gallery = useRef(0);

  const loadGallery = async (id: string) => {
    const n = ++gallery.current;
    const [list, mine] = await Promise.all([api.coverTemplates(), api.noteCover(id)]);
    if (n !== gallery.current) return;
    setTemplates(list);
    setChoice(mine.choice);
    const drawn = await Promise.all(
      list.map((tpl) =>
        api.coverPreview(id, ctx, { template: tpl.id }).then(
          (c) => [tpl.id, c] as const,
          () => [tpl.id, null] as const,
        ),
      ),
    );
    if (n === gallery.current) setPreviews(Object.fromEntries(drawn));
  };

  useEffect(() => {
    if (!noteId) return;
    const n = ++opening.current;
    setTemplates(null);
    setChoice(null);
    setPreviews({});
    setDraft(null);
    setDraftCover(null);
    setDeleting(null);
    setBusy(false);
    setError(null);
    loadGallery(noteId).catch((e) => n === opening.current && setError(errorText(e)));
  }, [noteId]); // eslint-disable-line react-hooks/exhaustive-deps

  // The editor's preview, drawn a moment after the last change.
  useEffect(() => {
    if (!noteId || !draft) return;
    const n = opening.current;
    let live = true;
    setDrawing(true);
    const source = draft.source;
    const timer = setTimeout(() => {
      api.coverPreview(noteId, ctx, { source, kind: draft.kind }).then(
        (c) => {
          if (!live || n !== opening.current) return;
          setDraftCover(c && { cover: c, source });
          setDrawing(false);
        },
        (e) => {
          if (!live || n !== opening.current) return;
          setDraftCover(null);
          setDrawing(false);
          setError(errorText(e));
        },
      );
    }, PREVIEW_DELAY_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [noteId, draft?.source, draft?.kind, ctx]); // eslint-disable-line react-hooks/exhaustive-deps

  const pick = async (next: CoverChoice) => {
    if (!noteId || readOnly || busy || (choice && sameChoice(choice, next))) return;
    const n = opening.current;
    setBusy(true);
    setError(null);
    try {
      const kept = await api.noteCoverSet(noteId, next);
      if (n !== opening.current) return;
      setChoice(kept.choice);
      onChanged();
    } catch (e) {
      if (n === opening.current) setError(errorText(e));
    } finally {
      if (n === opening.current) setBusy(false);
    }
  };

  // A change to the gallery (a template kept or removed): once it goes
  // through, and the window is still in the same opening, `after` runs
  // and the gallery is read again.
  const changeGallery = async (id: string, call: () => Promise<unknown>, after: () => void) => {
    const n = opening.current;
    setBusy(true);
    setError(null);
    try {
      await call();
      if (n !== opening.current) return;
      after();
      onChanged();
      await loadGallery(id);
    } catch (e) {
      if (n === opening.current) setError(errorText(e));
    } finally {
      if (n === opening.current) setBusy(false);
    }
  };

  const save = async () => {
    if (!noteId || !draft || busy) return;
    await changeGallery(
      noteId,
      () => api.coverSave(draft.id, draft.name, draft.kind, draft.source),
      () => {
        setDraft(null);
        setDraftCover(null);
      },
    );
  };

  const remove = async (tpl: CoverTemplate) => {
    if (!noteId || busy) return;
    await changeGallery(noteId, () => api.coverDelete(tpl.id), () => setDeleting(null));
  };

  /** A new template starts from the one in use (or the plain note's). */
  const startNew = () => {
    const using = choice?.choice === "template" ? templates?.find((x) => x.id === choice.template) : undefined;
    const base = using ?? templates?.find((x) => x.id === "nota");
    setDeleting(null);
    setError(null);
    setDraftCover(null);
    setDraft({ id: null, name: "", kind: base?.kind ?? "note", source: base?.source ?? "# .read {titulo}\n" }); // i18n-ignore: Quarkdown
  };

  const card = (key: string, selected: boolean, title: string, body: React.ReactNode, extra?: React.ReactNode) => (
    <div
      key={key}
      role="radio"
      aria-checked={selected}
      aria-disabled={readOnly || busy}
      tabIndex={0}
      data-testid={`cover-option-${key}`}
      onClick={() => {
        if (key === "default") void pick({ choice: "default" });
        else if (key === "none") void pick({ choice: "none" });
        else void pick({ choice: "template", template: key });
      }}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          (e.currentTarget as HTMLElement).click();
        }
      }}
      style={{
        display: "flex",
        flexDirection: "column",
        gap: 6,
        padding: 8,
        borderRadius: 10,
        cursor: readOnly ? "default" : "pointer",
        outline: selected ? "2px solid var(--md-sys-color-primary)" : "1px solid var(--md-sys-color-outline-variant)",
        // The app's own selected look, as in the lists and the segments.
        background: selected ? "var(--qn-selected)" : "transparent",
        color: selected ? "var(--qn-on-selected)" : undefined,
      }}
    >
      {body}
      <div style={{ display: "flex", alignItems: "center", gap: 4, minWidth: 0 }}>
        <span className="qn-text" style={{ fontSize: 13, fontWeight: 600, flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
          {title}
        </span>
        {extra}
      </div>
    </div>
  );

  const placeholder = (text: string) => (
    <div
      className="qn-text"
      style={{
        width: 120,
        height: 170,
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        textAlign: "center",
        padding: 8,
        fontSize: 12,
        borderRadius: 3,
        color: "var(--md-sys-color-on-surface-variant)",
        border: "1px dashed var(--md-sys-color-outline-variant)",
      }}
    >
      {text}
    </div>
  );

  const editor = draft && (
    <div style={{ display: "flex", gap: 16, flexWrap: "wrap" }}>
      <div style={{ flex: "1 1 320px", display: "flex", flexDirection: "column", gap: 12, minWidth: 0 }}>
        <TextField label={t("cover:name")} value={draft.name} onValue={(name) => setDraft({ ...draft, name })} autoFocus />
        <Segmented
          aria-label={t("cover:kind")}
          value={draft.kind}
          onChange={(kind) => setDraft({ ...draft, kind })}
          options={[
            { value: "scientific", text: t("cover:kind_scientific") },
            { value: "note", text: t("cover:kind_note") },
          ]}
        />
        <TextField
          label={t("cover:source")}
          value={draft.source}
          onValue={(source) => setDraft({ ...draft, source })}
          multiline
          rows={12}
          spellCheck={false}
        />
        <p className="qn-text" style={{ fontSize: 13, margin: 0 }}>
          {t("cover:fields")}
        </p>
        <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
          {COVER_FIELDS.map((f) => (
            <Chip
              key={f}
              label={`.read {${f}}`} // i18n-ignore: Quarkdown, the same in every language
              onClick={() => setDraft({ ...draft, source: `${draft.source.replace(/\s*$/, "")}\n\n.read {${f}}\n` })} // i18n-ignore: Quarkdown
            />
          ))}
        </div>
        <p className="qn-text" style={{ fontSize: 12, margin: 0, color: "var(--md-sys-color-on-surface-variant)" }}>
          {t("cover:fields_hint")}
        </p>
      </div>
      <div style={{ flex: "0 0 auto", display: "flex", flexDirection: "column", gap: 8, alignItems: "flex-start" }}>
        <span className="qn-text" style={{ fontSize: 12, color: "var(--md-sys-color-on-surface-variant)" }}>
          {t("cover:preview")}
        </span>
        {draftCover ? (
          <CoverThumb cover={draftCover.cover} width={210} label={t("cover:preview")} />
        ) : (
          placeholder(drawing ? t("cover:drawing") : t("cover:no_preview"))
        )}
        {drawing && <Progress kind="linear" aria-label={t("cover:drawing")} style={{ width: 210 }} />}
        {draftCover && draftCover.cover.diagnostics.length > 0 && (
          <DiagnosticList source={draftCover.source} items={draftCover.cover.diagnostics} />
        )}
      </div>
    </div>
  );

  const items = templates ?? [];
  const galleryView = (
    <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
      {readOnly && <Alert severity="info">{t("cover:read_only")}</Alert>}
      {templates === null && <Progress kind="circular" size={24} aria-label={t("cover:loading")} />}
      {templates !== null && choice && (
        <div role="radiogroup" aria-label={t("cover:title")} style={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(140px, 1fr))", gap: 10 }}>
          {card("default", choice.choice === "default", t("cover:default"), placeholder(t("cover:default_hint")))}
          {card("none", choice.choice === "none", t("cover:none"), placeholder(t("cover:none_hint")))}
          {items.map((tpl) => {
            const name = templateName(tpl, t);
            const drawn = previews[tpl.id];
            return card(
              tpl.id,
              choice.choice === "template" && choice.template === tpl.id,
              name,
              drawn ? <CoverThumb cover={drawn} width={120} label={name} /> : placeholder(drawn === null ? t("cover:no_preview") : t("cover:drawing")),
              !tpl.builtin && (
                <span style={{ display: "flex" }} onClick={(e) => e.stopPropagation()} onKeyDown={(e) => e.stopPropagation()}>
                  <IconButton
                    size="small"
                    icon="edit"
                    label={t("cover:edit_label", { name })}
                    disabled={busy}
                    onClick={() => {
                      setDeleting(null);
                      setDraftCover(null);
                      setDraft({ id: tpl.id, name: tpl.name, kind: tpl.kind, source: tpl.source });
                    }}
                  />
                  <IconButton size="small" icon="delete" tone="error" label={t("cover:delete_label", { name })} disabled={busy} onClick={() => setDeleting(tpl)} />
                </span>
              ),
            );
          })}
        </div>
      )}
      {deleting && (
        <Alert severity="warning">
          <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            <span>{t("cover:delete_ask", { name: deleting.name })}</span>
            <div style={{ display: "flex", gap: 8, justifyContent: "flex-end" }}>
              <Button onClick={() => setDeleting(null)}>{t("cover:cancel")}</Button>
              <Button tone="error" disabled={busy} onClick={() => void remove(deleting)}>
                {t("cover:delete")}
              </Button>
            </div>
          </div>
        </Alert>
      )}
    </div>
  );

  return (
    <Dialog
      open={open}
      onClose={busy ? undefined : onClose}
      title={draft ? (draft.id ? t("cover:edit") : t("cover:new")) : t("cover:title")}
      size="md"
      actions={
        draft ? (
          <>
            <Button onClick={() => setDraft(null)} disabled={busy}>
              {t("cover:cancel")}
            </Button>
            <Button variant="filled" disabled={busy || !draft.name.trim() || !draft.source.trim()} onClick={() => void save()}>
              {t("cover:save")}
            </Button>
          </>
        ) : (
          <>
            <Button icon="add" onClick={startNew} disabled={templates === null || busy}>
              {t("cover:new")}
            </Button>
            <Button onClick={onClose} disabled={busy}>
              {t("cover:close")}
            </Button>
          </>
        )
      }
    >
      {error && (
        <Alert severity="error" style={{ marginBottom: 12 }}>
          {error}
        </Alert>
      )}
      {draft ? editor : galleryView}
    </Dialog>
  );
}

/** The engine's problems with a template being written, each with its line and column. */
function DiagnosticList({ source, items }: { source: string; items: Diagnostic[] }) {
  const { t } = useT();
  return (
    <div role="list" aria-label={t("cover:problems")} style={{ maxWidth: 260, display: "flex", flexDirection: "column", gap: 4 }}>
      {items.map((d, i) => {
        const { line, col } = lineCol(source, d.start);
        return (
          <p key={i} role="listitem" className="qn-text" style={{ margin: 0, fontSize: 12, color: d.severity === "error" ? "var(--md-sys-color-error)" : "var(--md-sys-color-on-surface-variant)" }}>
            {t("cover:problem_at", { line, col, message: d.message })}
          </p>
        );
      })}
    </div>
  );
}
