// The references to a note (phase 18, deliverable 2), in a section at the
// foot of its text: the notes that link to it, each with the passage
// around the link, and the text notes that name it by its title without a
// link yet ("mentions"), each with a "Virar link" button that turns those
// words into a link in that note. The vault finds both (see qn-core's
// backlinks); a title opens the note it names.
//
// Like the index at the back of a book: the pages that cite an entry on
// purpose, and the pages where the word only appears in passing.
import { useCallback, useEffect, useState } from "react";
import { Button, Icon, IconButton } from "../ui";
import { useApi } from "../lib/context";
import { PanelMessages } from "./PanelMessages";
import { errorText } from "../lib/api";
import { useLatestRead } from "../lib/useLatestRead";
import { useT } from "../i18n";
import type { Referrer, Referrers } from "../lib/types";

/** The links and mentions of note `noteId`, read again when `version`
 * goes up (another device changed the vault, or a note was trashed or
 * restored) or the note's `title` changes (its mentions are of the title). */
export function NoteBacklinks({
  noteId,
  version,
  title: noteTitle,
  onOpenNote,
}: {
  noteId: string;
  version: number;
  title: string;
  /** Opens a note by its id, wherever it is now. */
  onOpenNote: (id: string) => void;
}) {
  const api = useApi();
  const { t } = useT();
  const [linked, setLinked] = useState<Referrers | null>(null);
  const [mentions, setMentions] = useState<Referrers | null>(null);
  const [open, setOpen] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // A reading still on its way: the header says it is looking only then,
  // not after a reading failed.
  const [pending, setPending] = useState(true);
  const [notice, setNotice] = useState<string | null>(null);
  // One mention at a time: the others' places in their note move when one
  // becomes a link, so they are read again before the next press.
  const [linking, setLinking] = useState(false);
  // Only the newest reading is shown: an older answer arriving late is dropped.
  const track = useLatestRead();

  const load = useCallback(() => {
    setPending(true);
    return track(
      Promise.all([api.noteReferences(noteId), api.noteMentions(noteId)]),
      ([l, m]) => {
        setLinked(l);
        setMentions(m);
        setError(null);
        setPending(false);
      },
      (e) => {
        setError(e);
        setPending(false);
      },
    );
  }, [api, noteId, track]);

  useEffect(() => {
    void load();
  }, [load, version, noteTitle]);

  const toggle = () => {
    // Opened again, the lists are read anew: this note's title, or the
    // notes naming it, may have changed since.
    if (!open) void load();
    setOpen((o) => !o);
  };

  const title = (r: Referrer) => r.note.title || t("backlinks:untitled");

  // `at` is where the words start in that note, as the list read it: a
  // note changed since is refused, never linked somewhere else.
  const link = (from: Referrer, at: number) => {
    setLinking(true);
    setNotice(null);
    api.noteLinkMention(from.note.id, noteId, at).then(
      () => {
        setNotice(t("backlinks:linked_done", { title: title(from) }));
        void load().finally(() => setLinking(false));
      },
      (e: unknown) => {
        // The note may have changed since the list was read: the lists are
        // read again, and the reason is shown after, so the fresh reading
        // (which clears old errors) does not hide it.
        void load().finally(() => {
          setError(errorText(e));
          setLinking(false);
        });
      },
    );
  };

  const list = (found: Referrers, mentioned: boolean) => (
    <ul
      aria-label={mentioned ? t("backlinks:mentions") : t("backlinks:linked")}
      style={{ listStyle: "none", margin: 0, padding: 0, display: "flex", flexDirection: "column", gap: 6 }}
    >
      {found.notes.map((r) => (
        <li key={r.note.id}>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <Button variant="text" onClick={() => onOpenNote(r.note.id)} aria-label={t("backlinks:open", { title: title(r) })}>
              {title(r)}
            </Button>
            {r.count > r.snippets.length && (
              <span className="qn-caption qn-muted">{t("backlinks:count", { count: r.count })}</span>
            )}
          </div>
          <ul style={{ listStyle: "none", margin: 0, padding: "0 0 0 12px", display: "flex", flexDirection: "column", gap: 2 }}>
            {r.snippets.map((s) => (
              <li key={s.at} style={{ display: "flex", alignItems: "center", gap: 8 }}>
                <span className="qn-text" style={{ flex: 1, minWidth: 0, fontSize: 13 }}>
                  {s.before}
                  <strong>{s.mark}</strong>
                  {s.after}
                </span>
                {mentioned && (
                  <Button
                    variant="text"
                    icon="add_link"
                    disabled={linking}
                    aria-label={t("backlinks:link_label", { title: title(r) })}
                    onClick={() => link(r, s.at)}
                  >
                    {t("backlinks:link")}
                  </Button>
                )}
              </li>
            ))}
            {/* An arrow drawn between the two notes' cards on a board
                links them too (phase 18, deliverable 4b): where it is
                drawn, and a press opens that board. */}
            {r.boards.map((b) => {
              const board = b.title.trim() || t("backlinks:board_untitled");
              return (
                <li key={b.id} style={{ display: "flex", alignItems: "center", gap: 6 }}>
                  <Icon name="east" size={16} />
                  <Button
                    variant="text"
                    onClick={() => onOpenNote(b.id)}
                    aria-label={t("backlinks:arrow_open", { title: board })}
                  >
                    {t("backlinks:arrow", { title: board })}
                  </Button>
                </li>
              );
            })}
          </ul>
        </li>
      ))}
    </ul>
  );

  // What is listed past the first notes shown.
  const more = (found: Referrers) =>
    found.total > found.notes.length && (
      <p className="qn-caption qn-muted" style={{ margin: "4px 0 0" }}>
        {t("backlinks:more", { count: found.total - found.notes.length })}
      </p>
    );

  return (
    <section
      aria-label={t("backlinks:title")}
      style={{
        padding: "4px 12px 6px",
        borderTop: "1px solid var(--md-sys-color-outline-variant)",
        maxHeight: open ? "40%" : undefined,
        overflowY: "auto",
      }}
    >
      <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
        <Icon name="link" size={18} />
        <span className="qn-text" style={{ fontWeight: 500 }}>
          {t("backlinks:title")}
        </span>
        <span className="qn-text" style={{ fontSize: 12, color: "var(--md-sys-color-on-surface-variant)" }}>
          {linked && mentions
            ? t("backlinks:summary", { linked: linked.total, mentions: mentions.total })
            : pending && t("backlinks:loading")}
        </span>
        <span style={{ flex: 1 }} />
        <IconButton
          size="small"
          icon={open ? "keyboard_arrow_down" : "keyboard_arrow_up"}
          label={open ? t("backlinks:hide") : t("backlinks:show")}
          aria-expanded={open}
          onClick={toggle}
        />
      </div>
      <PanelMessages notice={notice} error={error} onCloseError={() => setError(null)} />
      {open && linked && mentions && (
        <div style={{ display: "flex", flexDirection: "column", gap: 8, marginTop: 6 }}>
          <h3 className="qn-caption" style={{ margin: 0 }}>{t("backlinks:linked")}</h3>
          {linked.notes.length > 0 ? list(linked, false) : <p className="qn-caption qn-muted" style={{ margin: 0 }}>{t("backlinks:linked_none")}</p>}
          {more(linked)}
          <h3 className="qn-caption" style={{ margin: 0 }}>{t("backlinks:mentions")}</h3>
          {mentions.notes.length > 0 ? list(mentions, true) : <p className="qn-caption qn-muted" style={{ margin: 0 }}>{t("backlinks:mentions_none")}</p>}
          {more(mentions)}
        </div>
      )}
    </section>
  );
}
