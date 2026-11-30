import { useCallback, useEffect, useMemo, useState, lazy, Suspense } from "react";
import { Alert, Box, CircularProgress, Snackbar, Typography } from "@mui/material";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { buildCatalog, type CatalogEntry } from "../lib/catalog";
import type { Folder, NoteKind, NoteSummary } from "../lib/types";
import { Sidebar, type Place } from "../components/Sidebar";
import { NoteList } from "../components/NoteList";
import { NameDialog, ConfirmDialog } from "../components/NameDialog";
import { DocEditor } from "../editor/DocEditor";

const CanvasEditor = lazy(() => import("../canvas/CanvasEditor").then((m) => ({ default: m.CanvasEditor })));

type Dialog =
  | { kind: "new-folder"; parentId: string | null }
  | { kind: "rename-folder"; folder: Folder }
  | { kind: "delete-folder"; folder: Folder }
  | { kind: "purge"; note: NoteSummary }
  | null;

export function WorkspaceScreen({ onLocked }: { onLocked: () => void }) {
  const api = useApi();
  const [catalog, setCatalog] = useState<CatalogEntry[]>([]);
  const [folders, setFolders] = useState<Folder[]>([]);
  const [place, setPlace] = useState<Place>({ kind: "all" });
  const [notes, setNotes] = useState<NoteSummary[]>([]);
  const [snippets, setSnippets] = useState<Record<string, string>>({});
  const [selected, setSelected] = useState<string | null>(null);
  const [dialog, setDialog] = useState<Dialog>(null);
  const [error, setError] = useState<string | null>(null);

  const fail = useCallback((e: unknown) => setError(errorText(e)), []);

  useEffect(() => {
    api.functions().then((f) => setCatalog(buildCatalog(f)), fail);
    api.folders().then(setFolders, fail);
  }, [api, fail]);

  const loadNotes = useCallback(async () => {
    try {
      if (place.kind === "search") {
        const hits = await api.search(place.query);
        setNotes(hits.map((h) => h.note));
        setSnippets(Object.fromEntries(hits.map((h) => [h.note.id, h.snippet])));
        return;
      }
      setSnippets({});
      if (place.kind === "trash") setNotes(await api.trashed());
      else if (place.kind === "folder") setNotes(await api.notes(place.id));
      else if (place.kind === "root") setNotes(await api.notes(""));
      else setNotes(await api.notes(null));
    } catch (e) {
      fail(e);
    }
  }, [api, place, fail]);
  useEffect(() => {
    void loadNotes();
  }, [loadNotes]);

  const selectedNote = useMemo(() => notes.find((n) => n.id === selected) ?? null, [notes, selected]);
  const [openNote, setOpenNote] = useState<NoteSummary | null>(null);
  useEffect(() => {
    if (selectedNote) setOpenNote(selectedNote);
  }, [selectedNote]);

  // Keep the list in step with edits (title, excerpt, order) without reloading it.
  const onSummary = useCallback((n: NoteSummary) => {
    setNotes((list) => {
      const rest = list.filter((x) => x.id !== n.id);
      const pinned = rest.filter((x) => x.pinned);
      const others = rest.filter((x) => !x.pinned);
      return n.pinned ? [n, ...pinned, ...others] : [...pinned, n, ...others];
    });
  }, []);

  const title =
    place.kind === "all"
      ? "Todas as notas"
      : place.kind === "trash"
        ? "Lixeira"
        : place.kind === "search"
          ? `Busca: ${place.query}`
          : place.kind === "root"
            ? "Sem pasta"
            : (folders.find((f) => f.id === place.id)?.name ?? "Pasta");

  const create = async (kind: NoteKind) => {
    try {
      const folderId = place.kind === "folder" ? place.id : null;
      const n = await api.createNote(folderId, kind);
      setNotes((list) => [n, ...list]);
      setSelected(n.id);
    } catch (e) {
      fail(e);
    }
  };

  const lock = async () => {
    try {
      await api.vaultLock();
    } finally {
      onLocked();
    }
  };

  const editorFor = (n: NoteSummary) =>
    n.kind === "canvas" ? (
      <Suspense fallback={<CircularProgress size={24} sx={{ m: "auto" }} />}>
        <CanvasEditor key={n.id} noteId={n.id} onSummary={onSummary} />
      </Suspense>
    ) : (
      <DocEditor key={n.id} noteId={n.id} catalog={catalog} onSummary={onSummary} />
    );

  return (
    <Box sx={{ height: "100%", display: "grid", gridTemplateColumns: "240px 300px minmax(0, 1fr)" }}>
      <Sidebar
        folders={folders}
        place={place}
        onPlace={(p) => setPlace(p)}
        onNewFolder={(parentId) => setDialog({ kind: "new-folder", parentId })}
        onRenameFolder={(folder) => setDialog({ kind: "rename-folder", folder })}
        onDeleteFolder={(folder) => setDialog({ kind: "delete-folder", folder })}
        onLock={lock}
      />
      <NoteList
        title={title}
        notes={notes}
        snippets={snippets}
        selectedId={selected}
        folders={folders}
        inTrash={place.kind === "trash"}
        canCreate={place.kind !== "trash" && place.kind !== "search"}
        onSelect={setSelected}
        onCreate={create}
        onPin={(n) => api.pinNote(n.id, !n.pinned).then(() => loadNotes(), fail)}
        onMove={(n, folderId) => api.moveNote(n.id, folderId).then(() => loadNotes(), fail)}
        onTrash={(n) =>
          api.trashNote(n.id).then(() => {
            if (selected === n.id) {
              setSelected(null);
              setOpenNote(null);
            }
            return loadNotes();
          }, fail)
        }
        onRestore={(n) => api.restoreNote(n.id).then(() => loadNotes(), fail)}
        onPurge={(note) => setDialog({ kind: "purge", note })}
      />
      <Box sx={{ minWidth: 0, height: "100%", display: "flex", flexDirection: "column", bgcolor: "background.paper" }}>
        {openNote && place.kind !== "trash" ? (
          editorFor(openNote)
        ) : (
          <Box sx={{ m: "auto", textAlign: "center", color: "text.secondary", px: 4 }}>
            <Typography sx={{ fontWeight: 650, mb: 0.5 }}>{place.kind === "trash" ? "Notas na lixeira não podem ser editadas" : "Nenhuma nota aberta"}</Typography>
            <Typography sx={{ fontSize: 14 }}>
              {place.kind === "trash" ? "Restaure a nota para voltar a editá-la." : "Escolha uma nota ou crie uma nova. Suas notas ficam cifradas neste computador."}
            </Typography>
          </Box>
        )}
      </Box>

      <NameDialog
        open={dialog?.kind === "new-folder"}
        title="Nova pasta"
        confirm="Criar"
        onClose={() => setDialog(null)}
        onSubmit={async (name) => {
          if (dialog?.kind !== "new-folder") return;
          try {
            const f = await api.createFolder(name, dialog.parentId);
            setFolders((list) => [...list, f]);
          } catch (e) {
            fail(e);
          }
          setDialog(null);
        }}
      />
      <NameDialog
        open={dialog?.kind === "rename-folder"}
        title="Renomear pasta"
        initial={dialog?.kind === "rename-folder" ? dialog.folder.name : ""}
        confirm="Salvar"
        onClose={() => setDialog(null)}
        onSubmit={async (name) => {
          if (dialog?.kind !== "rename-folder") return;
          try {
            const f = await api.renameFolder(dialog.folder.id, name);
            setFolders((list) => list.map((x) => (x.id === f.id ? f : x)));
          } catch (e) {
            fail(e);
          }
          setDialog(null);
        }}
      />
      <ConfirmDialog
        open={dialog?.kind === "delete-folder"}
        title="Apagar pasta?"
        body="As notas e subpastas dela não são apagadas: as notas vão para “Sem pasta” e as subpastas sobem um nível."
        confirm="Apagar pasta"
        onClose={() => setDialog(null)}
        onConfirm={async () => {
          if (dialog?.kind !== "delete-folder") return;
          try {
            await api.deleteFolder(dialog.folder.id);
            setFolders(await api.folders());
            if (place.kind === "folder" && place.id === dialog.folder.id) setPlace({ kind: "all" });
            else await loadNotes();
          } catch (e) {
            fail(e);
          }
          setDialog(null);
        }}
      />
      <ConfirmDialog
        open={dialog?.kind === "purge"}
        title="Apagar para sempre?"
        body="A nota e todo o histórico dela serão apagados deste computador. Isso não pode ser desfeito."
        confirm="Apagar"
        onClose={() => setDialog(null)}
        onConfirm={async () => {
          if (dialog?.kind !== "purge") return;
          try {
            await api.purgeNote(dialog.note.id);
            await loadNotes();
          } catch (e) {
            fail(e);
          }
          setDialog(null);
        }}
      />
      <Snackbar open={!!error} autoHideDuration={6000} onClose={() => setError(null)}>
        <Alert severity="error" variant="filled" onClose={() => setError(null)}>
          {error}
        </Alert>
      </Snackbar>
    </Box>
  );
}
