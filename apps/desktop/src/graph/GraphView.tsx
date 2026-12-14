// The whole-vault graph (phase 18, deliverable 3), a tab of the sidebar:
// every note as a dot and every link as a line, colored by folder and
// sized by links, with filters by folder (its sub-folders too), kind and
// how recently the note was edited. Clicking a dot opens the note.
//
// The vault reads the notes and links and lays them out (qn-core's graph);
// this screen only asks again when a filter or the vault changes.
import { useEffect, useMemo, useState } from "react";
import { Alert, Select } from "../ui";
import { useApi } from "../lib/context";
import { useLatestRead } from "../lib/useLatestRead";
import { useT } from "../i18n";
import type { Folder, Graph, NoteKind } from "../lib/types";
import { GraphCanvas } from "./GraphCanvas";
import { graphSummary } from "./view";

/** The kinds the filter offers, in the order of the "new note" menu. */
const GRAPH_KINDS: NoteKind[] = ["doc", "canvas", "table", "mindmap", "dashboard", "code", "matrix", "screening", "manuscript"];

/** The periods the date filter offers, in days ("all" for no limit). */
const PERIODS = ["all", "7", "30", "365"] as const;
type Period = (typeof PERIODS)[number];

const DAY_MS = 24 * 60 * 60 * 1000;

/** The folders as "name" or "parent / name", for the folder filter. */
function folderNames(folders: readonly Folder[]): { id: string; name: string }[] {
  const by = new Map(folders.map((f) => [f.id, f]));
  const path = (f: Folder, seen = new Set<string>()): string => {
    const parent = f.parent_id ? by.get(f.parent_id) : undefined;
    // A cycle a bad sync could leave stops at the folder seen twice.
    if (!parent || seen.has(f.id)) return f.name;
    seen.add(f.id);
    return `${path(parent, seen)} / ${f.name}`;
  };
  return folders.map((f) => ({ id: f.id, name: path(f) })).sort((a, b) => a.name.localeCompare(b.name));
}

/** The whole-vault graph with its filters, read again when a filter or the
 * vault changes. */
export function GraphView({
  folders,
  version,
  onOpenNote,
  now = Date.now,
}: {
  folders: readonly Folder[];
  /** Goes up when the notes or their links may have changed. */
  version: number;
  onOpenNote: (id: string) => void;
  /** The clock, for the date filter (the tests set it). */
  now?: () => number;
}) {
  const api = useApi();
  const { t } = useT();
  // "*" for every folder, "" for the notes outside any folder.
  const [folder, setFolder] = useState("*");
  const [kind, setKind] = useState<NoteKind | "*">("*");
  const [period, setPeriod] = useState<Period>("all");
  // The last graph read, with the filters it was read for. It stays on
  // screen while the next filters' reading is on its way; when that reading
  // fails, a graph read for other filters goes, so it never stands as the
  // new filters' answer.
  const [read, setRead] = useState<{ key: string; graph: Graph } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [pending, setPending] = useState(true);
  // Only the newest reading is shown: an older answer arriving late is dropped.
  const track = useLatestRead();

  const key = `${folder}\n${kind}\n${period}`;
  useEffect(() => {
    setPending(true);
    const since = period === "all" ? null : now() - Number(period) * DAY_MS;
    void track(
      api.graphVault(folder === "*" ? null : folder, kind === "*" ? [] : [kind], since),
      (g) => {
        setRead({ key, graph: g });
        setError(null);
        setPending(false);
      },
      (e) => {
        setRead((r) => (r?.key === key ? r : null));
        setError(e);
        setPending(false);
      },
    );
  }, [api, key, folder, kind, period, version, now, track]);

  // A folder removed elsewhere stops being the filter.
  useEffect(() => {
    if (folder !== "*" && folder !== "" && !folders.some((f) => f.id === folder)) setFolder("*");
  }, [folders, folder]);

  const folderOptions = useMemo(
    () => [
      { value: "*", label: t("graph:all_folders") },
      { value: "", label: t("graph:no_folder") },
      ...folderNames(folders).map((f) => ({ value: f.id, label: f.name })),
    ],
    [folders, t],
  );
  const kindOptions = useMemo(
    () => [{ value: "*" as const, label: t("graph:all_kinds") }, ...GRAPH_KINDS.map((k) => ({ value: k, label: t(`graph:kind_${k}`) }))],
    [t],
  );
  const periodOptions = PERIODS.map((p) => ({ value: p, label: t(`graph:period_${p}`) }));

  const graph = read?.graph ?? null;
  const summary = graph ? graphSummary(t, graph, "linked") : "";

  return (
    <section aria-label={t("graph:title")} style={{ display: "flex", flexDirection: "column", gap: 8, height: "100%", padding: "12px 16px", boxSizing: "border-box" }}>
      <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
        <h2 className="qn-headline" style={{ margin: 0, flex: 1 }}>{t("graph:title")}</h2>
        <span className="qn-caption qn-muted" aria-live="polite">{pending ? t("graph:loading") : summary}</span>
      </div>
      <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
        <Select dense label={t("graph:folder")} value={folder} onChange={setFolder} options={folderOptions} />
        <Select dense label={t("graph:kind")} value={kind} onChange={setKind} options={kindOptions} />
        <Select dense label={t("graph:period")} value={period} onChange={setPeriod} options={periodOptions} />
      </div>
      {error && (
        <Alert severity="error" onClose={() => setError(null)}>
          {error}
        </Alert>
      )}
      {graph && graph.nodes.length === 0 && !pending && <p className="qn-text qn-muted">{t("graph:empty")}</p>}
      {graph && graph.nodes.length > 0 && (
        <div style={{ flex: 1, minHeight: 0 }}>
          <GraphCanvas graph={graph} folders={folders} onOpenNote={onOpenNote} label={summary} />
        </div>
      )}
    </section>
  );
}
