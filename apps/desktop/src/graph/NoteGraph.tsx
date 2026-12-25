// The graph of one note (phase 18, deliverable 3), a section at the foot of
// its text below the references: the note in the middle, the notes it links
// to or that link to it, and, at two steps, theirs too. Closed by default,
// so opening a note costs nothing; it is read when opened and again when
// the vault changes while it is open.
import { useEffect, useState } from "react";
import { Icon, IconButton, Segmented } from "../ui";
import { useApi } from "../lib/context";
import { PanelMessages } from "../components/PanelMessages";
import { useLatestRead } from "../lib/useLatestRead";
import { useT } from "../i18n";
import type { Folder, Graph } from "../lib/types";
import { GraphCanvas } from "./GraphCanvas";
import { graphSummary } from "./view";

/** The graph of note `noteId`, folded at the foot of its text until opened. */
export function NoteGraph({
  noteId,
  version,
  folders,
  onOpenNote,
}: {
  noteId: string;
  /** Goes up when the notes or their links may have changed. */
  version: number;
  folders: readonly Folder[];
  onOpenNote: (id: string) => void;
}) {
  const api = useApi();
  const { t } = useT();
  const [open, setOpen] = useState(false);
  const [steps, setSteps] = useState<1 | 2>(2);
  // The last graph read, with the note and steps it was read for. It stays
  // while the next reading is on its way; when that reading fails, a graph
  // read for other steps goes, as it is not this choice's answer.
  const [read, setRead] = useState<{ key: string; graph: Graph } | null>(null);
  const [error, setError] = useState<string | null>(null);
  // Only the newest reading is shown: an older answer arriving late is dropped.
  const track = useLatestRead();

  const key = `${noteId}\n${steps}`;
  useEffect(() => {
    if (!open) return;
    void track(
      api.graphNote(noteId, steps),
      (g) => {
        setRead({ key, graph: g });
        setError(null);
      },
      (e) => {
        setRead((r) => (r?.key === key ? r : null));
        setError(e);
      },
    );
  }, [api, key, noteId, steps, open, version, track]);

  const graph = read?.graph ?? null;
  const alone = graph !== null && graph.nodes.length <= 1;

  return (
    <section
      aria-label={t("graph:note_title")}
      // 8px at the foot: the touch area of the arrow reached 2px past 6, and
      // the note's column scrolled by them with nothing to show.
      style={{ flexShrink: 0, padding: "4px 12px 8px", borderTop: "1px solid var(--md-sys-color-outline-variant)" }}
    >
      <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
        <Icon name="hub" size={18} />
        <span className="qn-text" style={{ fontWeight: 500 }}>{t("graph:note_title")}</span>
        {open && graph && !alone && (
          <span className="qn-text" style={{ fontSize: 12, color: "var(--md-sys-color-on-surface-variant)" }}>
            {graphSummary(t, graph, "near")}
          </span>
        )}
        <span style={{ flex: 1 }} />
        {open && (
          <Segmented
            dense
            value={String(steps)}
            onChange={(v) => setSteps(v === "1" ? 1 : 2)}
            options={[
              { value: "1", text: t("graph:steps_1") },
              { value: "2", text: t("graph:steps_2") },
            ]}
            aria-label={t("graph:steps")}
          />
        )}
        <IconButton
          size="small"
          icon={open ? "keyboard_arrow_down" : "keyboard_arrow_up"}
          label={open ? t("graph:hide") : t("graph:show")}
          aria-expanded={open}
          onClick={() => setOpen((o) => !o)}
        />
      </div>
      <PanelMessages notice={null} error={error} onCloseError={() => setError(null)} />
      {open && alone && <p className="qn-caption qn-muted" style={{ margin: "4px 0 0" }}>{t("graph:note_alone")}</p>}
      {open && graph && !alone && (
        <GraphCanvas graph={graph} folders={folders} onOpenNote={onOpenNote} label={t("graph:note_label", { count: graph.nodes.length - 1 })} height={340} />
      )}
    </section>
  );
}
