// The references to a note (phase 18, deliverable 2), in a section at the
// foot of its text: the notes that link to it, each with the passage
// around the link, and the text notes that name it by its title without a
// link yet ("mentions"), each with a "Virar link" button that turns those
// words into a link in that note. The vault finds both (see qn-core's
// backlinks); a title opens the note it names. Below them, the notes that
// read like this one and are not linked with it yet (phase 18,
// deliverable 5), found by semantic search: "Ligar" puts a link to one at
// the cursor, "Dispensar" stops suggesting it here.
//
// Like the index at the back of a book: the pages that cite an entry on
// purpose, the pages where the word only appears in passing, and, from the
// librarian, the books on the same shelf you have not cited yet.
import { useCallback, useEffect, useRef, useState } from "react";
import { Button, Icon, IconButton } from "../ui";
import { useApi } from "../lib/context";
import { PanelMessages } from "./PanelMessages";
import { errorText } from "../lib/api";
import { useLatestRead } from "../lib/useLatestRead";
import { useT } from "../i18n";
import { linkText } from "../editor/noteLinks";
import { useSensitiveOpen } from "../lib/sensitive";
import type { NoteSummary, Referrer, Referrers, Related } from "../lib/types";

/** The links and mentions of note `noteId`, read again when `version`
 * goes up (another device changed the vault, a note was trashed or
 * restored, or this note was saved) or the note's `title` changes (its
 * mentions are of the title). */
export function NoteBacklinks({
  noteId,
  version,
  title: noteTitle,
  onOpenNote,
  onLink,
  readText,
}: {
  noteId: string;
  version: number;
  title: string;
  /** Opens a note by its id, wherever it is now. */
  onOpenNote: (id: string) => void;
  /** Puts a link to a note at the cursor, and says whether it went in;
   * none when the note is read only, and then suggestions can only be set
   * aside. */
  onLink?: (id: string) => boolean;
  /** The note's text as it is on the screen now, saved or not: a note it
   * links to is not suggested, even before the link reaches the store. */
  readText?: () => string;
}) {
  const api = useApi();
  const { t } = useT();
  const [linked, setLinked] = useState<Referrers | null>(null);
  const [mentions, setMentions] = useState<Referrers | null>(null);
  // Undefined until read (and while the panel is closed, or after a
  // failed reading); null while semantic search is off.
  const [related, setRelated] = useState<Related | null | undefined>(undefined);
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
  // Suggestions set aside here: a reading that left before the press
  // never brings them back. One accepted is not kept here: it is left out
  // while its link is in the text on the screen, so undoing the link
  // brings it back.
  const dismissed = useRef(new Set<string>());
  const readTextRef = useRef(readText);
  useEffect(() => {
    readTextRef.current = readText;
  }, [readText]);
  // Whether the panel is open, as of the last render: closing it reads
  // nothing again, and a reading started after a press reads suggestions
  // only if the panel is still open when it starts.
  const openNow = useRef(open);
  /** Whether suggestion `id` stays off the list: set aside here, or
   * linked in the text on the screen. */
  const leftOut = useCallback(
    (id: string) => dismissed.current.has(id) || (readTextRef.current?.().includes(linkText(id)) ?? false),
    [],
  );

  // `suggest`: the panel is open. Suggestions compare the note with the
  // whole vault, so they are worked out only when they will be seen.
  const load = useCallback((suggest: boolean) => {
    setPending(true);
    // Suggestions failing (the model, say) never hide the references:
    // their reason is shown instead of the list.
    let relatedError: string | null = null;
    const suggested = suggest
      ? api.noteRelated(noteId).catch((e: unknown) => {
          relatedError = errorText(e);
          return undefined;
        })
      : Promise.resolve(undefined);
    return track(
      Promise.all([api.noteReferences(noteId), api.noteMentions(noteId), suggested]),
      ([l, m, r]) => {
        setLinked(l);
        setMentions(m);
        setRelated(r && { ...r, notes: r.notes.filter((n) => !leftOut(n.note.id)) });
        setError(relatedError);
        setPending(false);
      },
      (e) => {
        setError(e);
        setPending(false);
      },
    );
  }, [api, leftOut, noteId, track]);

  // Opened again, the lists are read anew too: this note's title, or the
  // notes naming it, may have changed since.
  // The drawer of sensitive notes closing takes away the passages of
  // guarded notes read while it was open: the lists go at once, and are read
  // again without them (a reading still on its way is dropped). Opening it
  // reads them again with the passages.
  const sensitiveOpen = useSensitiveOpen();
  const shownOpen = useRef(sensitiveOpen);
  useEffect(() => {
    const drawerShut = shownOpen.current && !sensitiveOpen;
    shownOpen.current = sensitiveOpen;
    if (drawerShut) {
      setLinked(null);
      setMentions(null);
      setRelated(undefined);
    }
    const closing = openNow.current && !open;
    openNow.current = open;
    if (!closing || drawerShut) void load(open);
  }, [load, version, noteTitle, open, sensitiveOpen]);

  const toggle = () => setOpen((o) => !o);

  const title = (r: Referrer) => r.note.title || t("backlinks:untitled");

  // `at` is where the words start in that note, as the list read it: a
  // note changed since is refused, never linked somewhere else.
  const link = (from: Referrer, at: number) => {
    setLinking(true);
    setNotice(null);
    api.noteLinkMention(from.note.id, noteId, at).then(
      () => {
        setNotice(t("backlinks:linked_done", { title: title(from) }));
        void load(openNow.current).finally(() => setLinking(false));
      },
      (e: unknown) => {
        // The note may have changed since the list was read: the lists are
        // read again, and the reason is shown after, so the fresh reading
        // (which clears old errors) does not hide it.
        void load(openNow.current).finally(() => {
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

  /** Takes a suggestion accepted (its link went in at the cursor) or set
   * aside off the list at once; the next reading agrees while the note is
   * linked or set aside. */
  const drop = (id: string) => {
    setRelated((r) => r && { ...r, notes: r.notes.filter((n) => n.note.id !== id) });
  };

  /** "Ligar": a link to `r` at the cursor; the suggestion stays when the
   * link could not go in. */
  const accept = (r: NoteSummary) => {
    if (!onLink?.(r.id)) return;
    drop(r.id);
    setNotice(t("backlinks:related_linked", { title: r.title || t("backlinks:untitled") }));
  };

  /** "Dispensar": `r` is no longer suggested for this note here; on a
   * failure it stays, with the reason. */
  const dismiss = (r: NoteSummary) => {
    setNotice(null);
    api.noteRelatedDismiss(noteId, r.id).then(
      () => {
        dismissed.current.add(r.id);
        drop(r.id);
      },
      (e: unknown) => setError(errorText(e)),
    );
  };

  /** The suggestions part: why there is no list (off, not read yet,
   * none), or the list with its buttons. */
  const suggestions = (found: Related | null | undefined) => {
    if (found === undefined) return null;
    const why = (text: string) => <p className="qn-caption qn-muted" style={{ margin: 0 }}>{text}</p>;
    // Off, the note not read by the model yet, or nothing alike: each says so.
    if (!found) return why(t("backlinks:related_off"));
    if (!found.indexed) return why(t("backlinks:related_pending"));
    if (found.notes.length === 0) return why(t("backlinks:related_none"));
    return (
      <ul
        aria-label={t("backlinks:related")}
        style={{ listStyle: "none", margin: 0, padding: 0, display: "flex", flexDirection: "column", gap: 6 }}
      >
        {found.notes.map(({ note, excerpt }) => {
          const name = note.title || t("backlinks:untitled");
          return (
            <li key={note.id}>
              <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                <Button variant="text" onClick={() => onOpenNote(note.id)} aria-label={t("backlinks:open", { title: name })}>
                  {name}
                </Button>
                <span style={{ flex: 1 }} />
                {onLink && (
                  <Button
                    variant="text"
                    icon="add_link"
                    aria-label={t("backlinks:related_link_label", { title: name })}
                    onClick={() => accept(note)}
                  >
                    {t("backlinks:related_link")}
                  </Button>
                )}
                <Button
                  variant="text"
                  icon="close"
                  aria-label={t("backlinks:related_dismiss_label", { title: name })}
                  onClick={() => dismiss(note)}
                >
                  {t("backlinks:related_dismiss")}
                </Button>
              </div>
              {excerpt && (
                <p className="qn-text" style={{ margin: "0 0 0 12px", fontSize: 13 }}>
                  {excerpt}
                </p>
              )}
            </li>
          );
        })}
      </ul>
    );
  };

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
        // Only the lists scroll, under the heading: a scroll bar beside the
        // arrow pushed it out of line with the other panels' arrows.
        display: "flex",
        flexDirection: "column",
        flexShrink: 0,
        padding: "4px 12px 6px",
        borderTop: "1px solid var(--md-sys-color-outline-variant)",
        maxHeight: open ? "40%" : undefined,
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
        <div style={{ display: "flex", flexDirection: "column", gap: 8, marginTop: 6, minHeight: 0, overflowY: "auto" }}>
          <h3 className="qn-caption" style={{ margin: 0 }}>{t("backlinks:linked")}</h3>
          {linked.notes.length > 0 ? list(linked, false) : <p className="qn-caption qn-muted" style={{ margin: 0 }}>{t("backlinks:linked_none")}</p>}
          {more(linked)}
          <h3 className="qn-caption" style={{ margin: 0 }}>{t("backlinks:mentions")}</h3>
          {mentions.notes.length > 0 ? list(mentions, true) : <p className="qn-caption qn-muted" style={{ margin: 0 }}>{t("backlinks:mentions_none")}</p>}
          {more(mentions)}
          <h3 className="qn-caption" style={{ margin: 0 }}>{t("backlinks:related")}</h3>
          {suggestions(related)}
        </div>
      )}
    </section>
  );
}
