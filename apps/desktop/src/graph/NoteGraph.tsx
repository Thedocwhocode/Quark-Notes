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
  const [graph, setGraph] = useState<Graph | null>(null);
  const [error, setError] = useState<string | null>(null);
  // Only the newest reading is shown: an older answer arriving late is dropped.
  const track = useLatestRead();

  useEffect(() => {
    if (!open) return;
    void track(
      api.graphNote(noteId, steps),
      (g) => {
        setGraph(g);
        setError(null);
      },
      setError,
    );
  }, [api, noteId, steps, open, version, track]);

  const alone = graph !== null && graph.nodes.length <= 1;

  return (
    <section
      aria-label={t("graph:note_title")}
      style={{ padding: "4px 12px 6px", borderTop: "1px solid var(--md-sys-color-outline-variant)" }}
    >
      <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
        <Icon name="hub" size={18} />
        <span className="qn-text" style={{ fontWeight: 500 }}>{t("graph:note_title")}</span>
        {open && graph && !alone && (
          <span className="qn-text" style={{ fontSize: 12, color: "var(--md-sys-color-on-surface-variant)" }}>
            {graph.total > graph.nodes.length
              ? t("graph:summary_capped", { shown: graph.nodes.length, total: graph.total, lines: graph.edges.length })
              : t("graph:summary", { count: graph.nodes.length, lines: graph.edges.length })}
          </span>
        )}
        <span style={{ flex: 1 }} />
        {open && (
          <Segmented
            value={String(steps)}
            onChange={(v) => setSteps(v === "1" ? 1 : 2)}
            options={[
              { value: "1", label: t("graph:steps_1") },
              { value: "2", label: t("graph:steps_2") },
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
