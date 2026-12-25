// The mind map note's editor (phase 11, deliverable 2): a central idea in
// the middle of the left edge and its branches growing to the right, saved
// node by node in the vault (crates/qn-core/src/mindmap.rs).
//
// The keyboard does most of the work: Tab adds a child, Enter a sibling,
// typing goes on from one idea to the next (Enter opens another beside it,
// Tab one under it), Delete removes, F2 edits, the arrows walk the tree, Alt with an arrow
// moves a node among its siblings and Space folds a branch. A node can also
// be dragged onto another: onto its top edge to go before it, its bottom
// edge to go after it, its middle to become its last child. The map turns
// into an outline, copied or made into a text note.
//
// Analogy: a family tree on a corkboard. Pinning a card under another makes
// it a child; sliding it beside one makes it a sibling; folding a branch
// tucks its cards behind their parent without taking them off the board.
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type DragEvent, type KeyboardEvent } from "react";
import { Alert, Icon, IconButton, Tooltip } from "../ui";
import { NoteLoading } from "../components/NoteLoading";
import { focusTarget } from "../ui/Feedback";
import { useApi } from "../lib/context";
import { errorText } from "../lib/api";
import { newId } from "../lib/newId";
import { useOrderedView, type KeyedEditorProps } from "../lib/useOrderedView";
import { useT } from "../i18n";
import { NoteShareButtons } from "../components/ShareButton";
import { KeyedNotices } from "../components/KeyedNotices";
import type { MindmapOp, MindmapView, NoteSummary } from "../lib/types";
import {
  MAX_DEPTH,
  MAX_NODES,
  MAX_TEXT,
  NODE_H,
  NODE_W,
  ROOT,
  applyOp,
  depthOf,
  dropOp,
  layout,
  shiftOp,
  step,
  zoneAt,
  type DropZone,
} from "./model";

/** The mind map of note `noteId`. Another device's change comes in when
 * `remoteVersion` goes up; `readOnly` shows it (folds may still be opened,
 * on this screen only) without letting anything change. `makeNote` is
 * handed the call that makes a text note from the map's outline (it first
 * waits for the pending saves, and gives `null` if one was refused), so the
 * screen can tell whether the person moved on before it was made. */
export function MindmapEditor({
  noteId,
  onSummary,
  remoteVersion = 0,
  readOnly = false,
  onShare,
  onPlayground,
  makeNote,
}: KeyedEditorProps & {
  makeNote?: (make: () => Promise<NoteSummary | null>) => Promise<void>;
}) {
  const api = useApi();
  const { t } = useT();
  const read = useCallback((id: string) => api.mindmapRead(id), [api]);
  const apply = useCallback((id: string, ops: MindmapOp[]) => api.mindmapApply(id, ops), [api]);
  const { view, error, setError, write, flush, refused, discard, reload, stale } = useOrderedView<MindmapView, MindmapOp>({
    noteId,
    read,
    apply,
    applyOp,
    onSummary,
    remoteVersion,
  });
  const [chosen, setChosen] = useState(ROOT);
  const [editing, setEditing] = useState<{ id: string; draft: string } | null>(null);
  // The map taken off the screen while an idea is being named (the note
  // closed, or its sensitive drawer shut) gets no blur in every webview:
  // the name typed is kept as leaving the field would. A layout cleanup
  // runs before the map's writer lets go, so the change still joins its
  // queue. Set to the newest `commit` below, on every render.
  const commitRef = useRef<() => unknown>(() => {});
  useLayoutEffect(() => () => void commitRef.current(), []);
  const [notice, setNotice] = useState<string | null>(null);
  // Folds opened or closed on this screen only, when the map may only be read.
  const [peek, setPeek] = useState<Record<string, boolean>>({});
  const [hover, setHover] = useState<{ id: string; zone: DropZone } | null>(null);
  const dragged = useRef<string | null>(null);
  const items = useRef(new Map<string, HTMLDivElement>());
  const toolbar = useRef<HTMLDivElement>(null);
  // The node focus should move to once it is drawn, when the keyboard
  // moved the choice.
  const follow = useRef<string | null>(null);
  // The idea being named, until its edit is saved or dropped, so the blur
  // that follows the input's removal does not save it a second time (or save
  // a dropped one, or end the edit of the idea opened next).
  const open = useRef<string | null>(null);
  // The idea just added and not named yet: left with no name, it goes away.
  const fresh = useRef<string | null>(null);
  // The last drop worked out while dragging, so a pointer that keeps moving
  // over the same zone does not rebuild the tree on every dragover.
  const lastDrop = useRef<{ view: MindmapView; key: string; op: MindmapOp | null } | null>(null);

  const shown = useMemo(() => {
    if (!view) return null;
    if (!readOnly) return view;
    return { nodes: view.nodes.map((n) => (n.id in peek ? { ...n, fold: peek[n.id] } : n)) };
  }, [view, readOnly, peek]);
  const drawing = useMemo(() => (shown ? layout(shown) : null), [shown]);
  // A node removed elsewhere, or folded away, hands the choice back to the idea.
  const selected = drawing?.placed.has(chosen) ? chosen : ROOT;

  useEffect(() => {
    // Waits for the render that shows the node chosen; an effect left over
    // from an earlier render can run first and must not use it up.
    // A node folded or removed before it was drawn takes focus no more.
    if (follow.current !== null && !drawing?.placed.has(follow.current)) follow.current = null;
    if (follow.current === null || follow.current !== selected) return;
    follow.current = null;
    items.current.get(selected)?.focus();
  }, [selected, drawing, editing]);

  useEffect(() => {
    // A map that turns read-only drops the edit and drag under way, which
    // the vault would refuse anyway.
    if (!readOnly) return;
    open.current = null;
    dragged.current = null;
    setEditing(null);
    setHover(null);
  }, [readOnly]);

  if (!view || !shown || !drawing) {
    return <NoteLoading error={error} label={t("mindmap:loading")} />;
  }

  /** Moves the choice to `id` and, when the keyboard asked, focus with it. */
  const choose = (id: string, byKeyboard = true) => {
    follow.current = byKeyboard ? id : null;
    setChosen(id);
  };

  /** Starts editing node `id`, its text as it stands. */
  const edit = (id: string, draft: string) => {
    open.current = id;
    choose(id, false);
    setEditing({ id, draft });
  };

  /** Adds an empty node under `parent` after `after` (last when absent),
   * opening a folded parent, and starts editing it. */
  const addUnder = (parent: string, after?: string) => {
    if (view.nodes.length >= MAX_NODES) return setError(t("mindmap:full", { max: MAX_NODES }));
    if (depthOf(view, parent) + 1 > MAX_DEPTH) return setError(t("mindmap:too_deep", { max: MAX_DEPTH }));
    const place = after ?? drawing.placed.get(parent)?.kids.at(-1);
    const id = newId();
    const ops: MindmapOp[] = [{ op: "addNode", id, parent, after: place, text: "" }];
    if (view.nodes.find((n) => n.id === parent)?.fold) ops.unshift({ op: "setFold", id: parent, fold: false });
    write(ops);
    // The new node's input takes focus by itself; focus follows once it closes.
    fresh.current = id;
    edit(id, "");
  };
  const addChild = (id = selected) => addUnder(id);
  /** Adds a node right after `id`; the central idea has no siblings, so
   * there it adds a child. */
  const addSibling = (id = selected) => {
    const parent = drawing.placed.get(id)?.node.parent;
    if (parent) addUnder(parent, id);
    else addChild(id);
  };
  /** Removes node `id` with its branches; the choice goes to a neighbor,
   * or up to the parent. */
  const remove = (id = selected) => {
    const node = drawing.placed.get(id)?.node;
    if (!node?.parent) return;
    const siblings = drawing.placed.get(node.parent)?.kids ?? [];
    const at = siblings.indexOf(node.id);
    write([{ op: "removeNode", id: node.id }]);
    choose(siblings[at + 1] ?? siblings[at - 1] ?? node.parent);
  };
  const toggleFold = (id: string) => {
    const p = drawing.placed.get(id);
    if (!p || p.kids.length === 0) return;
    if (readOnly) setPeek((m) => ({ ...m, [id]: !p.node.fold }));
    else write([{ op: "setFold", id, fold: !p.node.fold }]);
  };
  /** Takes off the idea just added that was left with no name, and goes back
   * to the one before it. False when `id` is not one, or got a name or a
   * branch from another device meanwhile: nothing is done. */
  const dropFresh = (id: string): boolean => {
    const p = drawing.placed.get(id);
    if (fresh.current !== id || !p?.node.parent || p.kids.length > 0 || p.node.text.trim()) return false;
    const siblings = drawing.placed.get(p.node.parent)?.kids ?? [];
    write([{ op: "removeBlank", id }]);
    choose(siblings[siblings.indexOf(id) - 1] ?? p.node.parent);
    return true;
  };
  /** Ends the edit under way, keeping what was typed. Gives the idea when it
   * had no name before and has one now: the person is writing the map, and
   * the next idea may follow. */
  const commit = (): string | null => {
    if (!editing || open.current !== editing.id) return null;
    open.current = null;
    setEditing(null);
    if (readOnly) return null;
    const node = view.nodes.find((n) => n.id === editing.id);
    // A node is one line: a pasted tab or other control character becomes a
    // space, since the vault refuses them and would drop the whole edit.
    const text = editing.draft.replace(/\p{Cc}/gu, " ");
    if (!text.trim() && fresh.current === editing.id) {
      // Nothing was typed: a name that came from another device stays.
      if (!dropFresh(editing.id)) choose(editing.id);
      fresh.current = null;
      return null;
    }
    fresh.current = null;
    if (node && text !== node.text) write([{ op: "setText", id: editing.id, text }]);
    choose(editing.id);
    return node && !node.text.trim() && text.trim() ? editing.id : null;
  };
  commitRef.current = commit;

  const copyOutline = async () => {
    try {
      if (!(await flush())) return;
      await navigator.clipboard.writeText(await api.mindmapOutline(noteId));
      setNotice(t("mindmap:copied"));
    } catch (e) {
      setError(errorText(e));
    }
  };
  // The screen gets the whole job, waiting for the pending saves included,
  // so it marks where the person was before anything waits: picking another
  // note during the save or the conversion keeps the new note listed.
  const toNote = async () => {
    try {
      await makeNote?.(async () => ((await flush()) ? api.mindmapToNote(noteId) : null));
    } catch (e) {
      setError(errorText(e));
    }
  };

  /** The map's shortcuts, pressed on node `id`. */
  const onKey = (e: KeyboardEvent<HTMLDivElement>, id: string) => {
    const arrow = e.key.startsWith("Arrow");
    if (arrow && e.altKey && !readOnly && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
      e.preventDefault();
      const op = shiftOp(view, id, e.key === "ArrowUp" ? -1 : 1);
      if (op) write([op]);
      choose(id);
      return;
    }
    if (arrow) {
      e.preventDefault();
      choose(step(shown, id, e.key));
      return;
    }
    if (e.key === " ") {
      e.preventDefault();
      toggleFold(id);
      return;
    }
    if (e.key === "Escape") {
      // A way out of the map for the keyboard, since Tab adds a child.
      // The toolbar's buttons are Material elements: their control sits in
      // a shadow root, which a plain query does not reach.
      if (toolbar.current) focusTarget(toolbar.current)?.focus();
      return;
    }
    if (readOnly) return;
    if (e.key === "Tab" && !e.shiftKey) {
      e.preventDefault();
      addChild(id);
    } else if (e.key === "Enter") {
      e.preventDefault();
      addSibling(id);
    } else if (e.key === "Delete" || (e.key === "Backspace" && !drawing.placed.get(id)?.kids.length)) {
      // Backspace takes only a leaf, so a stray key cannot take a branch.
      e.preventDefault();
      remove(id);
    } else if (e.key === "F2") {
      e.preventDefault();
      edit(id, drawing.placed.get(id)?.node.text ?? "");
    } else if ([...e.key].length === 1 && (e.getModifierState("AltGraph") || !(e.ctrlKey || e.metaKey || e.altKey))) {
      // Letters typed on a chosen idea go on its name, never nowhere.
      e.preventDefault();
      edit(id, `${drawing.placed.get(id)?.node.text ?? ""}${e.key}`.slice(0, MAX_TEXT));
    } else if (e.key === "Dead" || e.key === "Process") {
      // An accent, or an input method, under way: it ends in the field.
      edit(id, drawing.placed.get(id)?.node.text ?? "");
    }
  };

  /** What dropping the dragged node on `id` at this pointer height would do. */
  const dropAt = (e: DragEvent<HTMLDivElement>, id: string) => {
    const from = dragged.current;
    if (!from) return null;
    const box = e.currentTarget.getBoundingClientRect();
    const zone = zoneAt(e.clientY, box.top, box.height);
    const key = `${from}|${id}|${zone}`;
    const hit = lastDrop.current;
    const op = hit && hit.view === view && hit.key === key ? hit.op : dropOp(view, from, id, zone);
    lastDrop.current = { view, key, op };
    return op ? { op, zone } : null;
  };

  const all = Array.from(drawing.placed.values());
  const root = drawing.placed.get(ROOT)!;
  const chosenNode = drawing.placed.get(selected)?.node;

  return (
    <div className="qn-mindmap-editor">
      <div className="qn-mindmap-bar" ref={toolbar}>
        <span className="qn-mindmap-title">{root.node.text || t("mindmap:untitled")}</span>
        {!readOnly && (
          <>
            <Tooltip title={t("mindmap:add_child_hint")}>
              <IconButton size="small" icon="subdirectory_arrow_right" label={t("mindmap:add_child")} onClick={() => addChild()} />
            </Tooltip>
            <Tooltip title={t("mindmap:add_sibling_hint")}>
              <IconButton size="small" icon="add" label={t("mindmap:add_sibling")} onClick={() => addSibling()} />
            </Tooltip>
            <Tooltip title={t("mindmap:remove_hint")}>
              <IconButton
                size="small"
                icon="delete"
                label={t("mindmap:remove")}
                disabled={!chosenNode?.parent}
                onClick={() => remove()}
              />
            </Tooltip>
          </>
        )}
        <Tooltip title={t("mindmap:copy_outline")}>
          <IconButton size="small" icon="content_copy" label={t("mindmap:copy_outline")} onClick={() => void copyOutline()} />
        </Tooltip>
        {makeNote && (
          <Tooltip title={t("mindmap:to_note")}>
            <IconButton size="small" icon="note_add" label={t("mindmap:to_note")} onClick={() => void toNote()} />
          </Tooltip>
        )}
        <NoteShareButtons onShare={onShare} onPlayground={onPlayground} />
      </div>
      <p className="qn-mindmap-hint">{readOnly ? t("mindmap:hint_read") : t("mindmap:hint")}</p>
      <KeyedNotices
        error={error}
        onClose={() => setError(null)}
        refused={refused}
        refusedText={t("mindmap:refused")}
        onDiscard={() => void discard()}
       stale={stale} onReload={() => void reload()} />
      {notice && (
        <Alert severity="success" onClose={() => setNotice(null)}>
          {notice}
        </Alert>
      )}
      <div className="qn-mindmap-scroll">
        <div
          className="qn-mindmap-canvas"
          role="tree"
          aria-label={root.node.text || t("mindmap:untitled")}
          style={{ width: drawing.width, height: drawing.height }}
        >
          <svg className="qn-mindmap-lines" width={drawing.width} height={drawing.height} aria-hidden="true">
            {all.map((p) => {
              const from = p.node.parent === null ? undefined : drawing.placed.get(p.node.parent);
              if (!from) return null;
              const x1 = from.x + NODE_W;
              const y1 = from.y + NODE_H / 2;
              const x2 = p.x;
              const y2 = p.y + NODE_H / 2;
              const mid = (x1 + x2) / 2;
              return <path key={p.node.id} d={`M${x1},${y1} C${mid},${y1} ${mid},${y2} ${x2},${y2}`} />;
            })}
          </svg>
          {all.map((p) => {
            const { node } = p;
            const isEditing = editing?.id === node.id;
            const siblings = node.parent === null ? [node.id] : (drawing.placed.get(node.parent)?.kids ?? []);
            const zone = hover?.id === node.id ? hover.zone : undefined;
            return (
              <div
                key={node.id}
                ref={(el) => {
                  if (el) items.current.set(node.id, el);
                  else items.current.delete(node.id);
                }}
                role="treeitem"
                tabIndex={node.id === selected ? 0 : -1}
                aria-level={p.depth + 1}
                aria-setsize={siblings.length}
                aria-posinset={siblings.indexOf(node.id) + 1}
                aria-selected={node.id === selected}
                aria-expanded={p.kids.length > 0 ? !node.fold : undefined}
                aria-label={node.text || (node.parent === null ? t("mindmap:untitled") : t("mindmap:empty_node"))}
                className={[
                  "qn-mindmap-node",
                  node.parent === null ? "qn-mindmap-root" : "",
                  node.id === selected ? "qn-mindmap-chosen" : "",
                  zone ? `qn-mindmap-drop-${zone}` : "",
                ].join(" ")}
                style={{ left: p.x, top: p.y, width: NODE_W, height: NODE_H }}
                title={node.text}
                draggable={!readOnly && node.parent !== null && !isEditing}
                onClick={() => choose(node.id, false)}
                onDoubleClick={() => !readOnly && edit(node.id, node.text)}
                onKeyDown={isEditing ? undefined : (e) => onKey(e, node.id)}
                onFocus={() => setChosen(node.id)}
                onDragStart={(e) => {
                  dragged.current = node.id;
                  e.dataTransfer.effectAllowed = "move";
                  e.dataTransfer.setData("text/plain", node.text);
                }}
                onDragOver={(e) => {
                  const drop = dropAt(e, node.id);
                  if (!drop) return;
                  e.preventDefault();
                  e.dataTransfer.dropEffect = "move";
                  if (hover?.id !== node.id || hover.zone !== drop.zone) setHover({ id: node.id, zone: drop.zone });
                }}
                onDragLeave={() => hover?.id === node.id && setHover(null)}
                onDrop={(e) => {
                  e.preventDefault();
                  const drop = dropAt(e, node.id);
                  setHover(null);
                  dragged.current = null;
                  if (!drop || readOnly) return;
                  // A node dropped into a folded one opens it, so it stays in sight.
                  const into = drop.zone === "child" && p.node.fold;
                  write(into ? [{ op: "setFold", id: node.id, fold: false }, drop.op] : [drop.op]);
                }}
                onDragEnd={() => {
                  dragged.current = null;
                  setHover(null);
                }}
              >
                {isEditing ? (
                  <input
                    className="qn-mindmap-input"
                    autoFocus
                    value={editing.draft}
                    maxLength={MAX_TEXT}
                    placeholder={t("mindmap:placeholder")}
                    aria-label={t("mindmap:text_label")}
                    onChange={(e) => setEditing({ id: node.id, draft: e.target.value })}
                    onFocus={(e) => e.currentTarget.setSelectionRange(e.currentTarget.value.length, e.currentTarget.value.length)}
                    onBlur={() => void commit()}
                    onKeyDown={(e) => {
                      // The keys that add or walk nodes only type while editing.
                      e.stopPropagation();
                      // Enter that picks a word in an input method is not a save.
                      if (e.nativeEvent.isComposing) return;
                      if (e.key === "Enter" || e.key === "Tab") {
                        e.preventDefault();
                        const named = commit();
                        if (named && !e.shiftKey) (e.key === "Enter" ? addSibling : addChild)(named);
                      } else if (e.key === "Escape") {
                        open.current = null;
                        setEditing(null);
                        if (!dropFresh(node.id)) choose(node.id);
                        fresh.current = null;
                      }
                    }}
                  />
                ) : (
                  <span className={node.text ? "qn-mindmap-text" : "qn-mindmap-text qn-mindmap-empty"}>
                    {node.text || (node.parent === null ? t("mindmap:untitled") : t("mindmap:placeholder"))}
                  </span>
                )}
                {p.kids.length > 0 && (
                  <button
                    type="button"
                    tabIndex={-1}
                    className="qn-mindmap-fold"
                    aria-label={node.fold ? t("mindmap:unfold", { count: p.hidden }) : t("mindmap:fold")}
                    onClick={(e) => {
                      e.stopPropagation();
                      toggleFold(node.id);
                    }}
                  >
                    {node.fold ? <span>{p.hidden}</span> : <Icon name="chevron_left" size={14} />}
                  </button>
                )}
              </div>
            );
          })}
        </div>
      </div>
      <p className="qn-mindmap-count">{t("mindmap:count", { count: view.nodes.length })}</p>
    </div>
  );
}
