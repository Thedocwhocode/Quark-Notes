// The mind map note's rules on the screen side (phase 11, deliverable 2):
// a change shown at once the way the vault will keep it, where each node
// is drawn, which node an arrow key leads to, and what a drop means.
//
// The vault checks every change again (crates/qn-core/src/mindmap.rs);
// these rules only spare a round trip and keep what is shown in step.
//
// Analogy: the map is a family tree on index cards. These functions are the
// person who lays the cards out on the table: they never write a card, they
// only decide where each one lies and which one a finger points to next.
import type { MindNode, MindmapOp, MindmapView } from "../lib/types";

/** The central idea's id, always there (same as in mindmap.rs). */
export const ROOT = "root";
/** Limits the vault keeps (same values as in mindmap.rs). */
export const MAX_NODES = 2_000;
export const MAX_TEXT = 1_000;
export const MAX_DEPTH = 64;

/** Width and height of a drawn node, and the gaps between them, in pixels. */
export const NODE_W = 180;
export const NODE_H = 36;
const GAP_X = 56;
const GAP_Y = 12;

/** The map as a tree: each node by id, and each node's children in order. */
interface Tree {
  byId: Map<string, MindNode>;
  kids: Map<string, string[]>;
}

/** Reads the depth-first list into a tree. */
function tree(v: MindmapView): Tree {
  const byId = new Map<string, MindNode>();
  const kids = new Map<string, string[]>();
  for (const n of v.nodes) {
    byId.set(n.id, n);
    kids.set(n.id, []);
  }
  for (const n of v.nodes) if (n.parent !== null) kids.get(n.parent)?.push(n.id);
  return { byId, kids };
}

/** The tree back as the depth-first list, the central idea first. */
function flatten({ byId, kids }: Tree): MindmapView {
  const nodes: MindNode[] = [];
  const todo = [ROOT];
  while (todo.length > 0) {
    const id = todo.pop()!;
    const n = byId.get(id);
    if (!n) continue;
    nodes.push(n);
    todo.push(...[...(kids.get(id) ?? [])].reverse());
  }
  return { nodes };
}

/** `id` and every node below it in `t`. */
function below({ kids }: Tree, id: string): Set<string> {
  const out = new Set([id]);
  const todo = [id];
  while (todo.length > 0) {
    for (const c of kids.get(todo.pop()!) ?? []) {
      if (!out.has(c)) {
        out.add(c);
        todo.push(c);
      }
    }
  }
  return out;
}

/** How many levels hang below `id` in `t` (a leaf has 0). */
function height({ kids }: Tree, id: string): number {
  let most = 0;
  let level = [id];
  while (level.length > 0) {
    level = level.flatMap((n) => kids.get(n) ?? []);
    if (level.length > 0) most++;
  }
  return most;
}

/** How far `id` hangs below the central idea in `t` (the idea itself is 0). */
function depthIn({ byId }: Tree, id: string): number {
  let d = 0;
  for (let n = byId.get(id); n?.parent; n = byId.get(n.parent)) d++;
  return d;
}

/** `list` with `id` placed after `after` (first when absent), `id` taken out first. */
function placed(list: string[], id: string, after?: string): string[] {
  const rest = list.filter((x) => x !== id);
  const at = after === undefined ? 0 : rest.indexOf(after) + 1;
  return [...rest.slice(0, at), id, ...rest.slice(at)];
}

/** The map after `op`, as the vault will keep it. */
export function applyOp(v: MindmapView, op: MindmapOp): MindmapView {
  const t = tree(v);
  const node = t.byId.get(op.id);
  switch (op.op) {
    case "setText":
      if (node) t.byId.set(op.id, { ...node, text: op.text });
      break;
    case "setFold":
      if (node) t.byId.set(op.id, { ...node, fold: op.fold });
      break;
    case "addNode":
      t.byId.set(op.id, { id: op.id, parent: op.parent, text: op.text ?? "", fold: false });
      t.kids.set(op.id, []);
      t.kids.set(op.parent, placed(t.kids.get(op.parent) ?? [], op.id, op.after));
      break;
    case "moveNode":
      if (!node || node.parent === null) break;
      t.kids.set(node.parent, (t.kids.get(node.parent) ?? []).filter((c) => c !== op.id));
      t.kids.set(op.parent, placed(t.kids.get(op.parent) ?? [], op.id, op.after));
      t.byId.set(op.id, { ...node, parent: op.parent });
      break;
    case "removeBlank":
      // As the vault does: only a node with no name and no branches.
      if (!node || node.parent === null || node.text.trim() || (t.kids.get(op.id) ?? []).length > 0) break;
      return applyOp(v, { op: "removeNode", id: op.id });
    case "removeNode":
      for (const id of below(t, op.id)) t.byId.delete(id);
      if (node?.parent) t.kids.set(node.parent, (t.kids.get(node.parent) ?? []).filter((c) => c !== op.id));
      break;
  }
  return flatten(t);
}

/** Where one node is drawn, and what the editor needs to know about it. */
export interface Placed {
  node: MindNode;
  x: number;
  y: number;
  depth: number;
  /** How many nodes its fold hides (0 when open or a leaf). */
  hidden: number;
  /** Its children, in order (also when folded). */
  kids: string[];
}

/** Every shown node with where it is drawn: depth sets the column, and
 * each leaf takes the next row, a parent sitting in the middle of its
 * children. Nodes under a fold are left out. Also the drawing's size. */
export function layout(v: MindmapView): { placed: Map<string, Placed>; width: number; height: number } {
  const t = tree(v);
  const placedMap = new Map<string, Placed>();
  // Ids in the order they are met, parents before children, which is the
  // order the tree is read in by a screen reader.
  const order: string[] = [];
  let row = 0;
  let deepest = 0;
  // Visits a node after its children, so its row is theirs averaged.
  const visit = (id: string, depth: number): number => {
    const node = t.byId.get(id)!;
    const kids = t.kids.get(id) ?? [];
    order.push(id);
    deepest = Math.max(deepest, depth);
    let y: number;
    if (node.fold || kids.length === 0) {
      y = row++ * (NODE_H + GAP_Y);
    } else {
      const ys = kids.map((c) => visit(c, depth + 1));
      y = (ys[0] + ys[ys.length - 1]) / 2;
    }
    const hidden = node.fold ? below(t, id).size - 1 : 0;
    placedMap.set(id, { node, x: depth * (NODE_W + GAP_X), y, depth, hidden, kids });
    return y;
  };
  // An explicit stack would be needed past MAX_DEPTH; the vault keeps maps
  // within it, so plain recursion stays shallow.
  if (t.byId.has(ROOT)) visit(ROOT, 0);
  return {
    placed: new Map(order.map((id) => [id, placedMap.get(id)!])),
    width: (deepest + 1) * (NODE_W + GAP_X),
    height: Math.max(row, 1) * (NODE_H + GAP_Y),
  };
}

/** The node an arrow key leads to from `id`: left to its parent, right to
 * its first child (when open), up and down to its siblings. */
export function step(v: MindmapView, id: string, key: string): string {
  const t = tree(v);
  const node = t.byId.get(id);
  if (!node) return ROOT;
  const kids = t.kids.get(id) ?? [];
  const siblings = node.parent === null ? [id] : (t.kids.get(node.parent) ?? []);
  const at = siblings.indexOf(id);
  switch (key) {
    case "ArrowLeft":
      return node.parent ?? id;
    case "ArrowRight":
      return !node.fold && kids.length > 0 ? kids[0] : id;
    case "ArrowUp":
      return siblings[at - 1] ?? id;
    case "ArrowDown":
      return siblings[at + 1] ?? id;
    default:
      return id;
  }
}

/** Where a dragged node lands on another: before or after it among its
 * siblings, or as its last child. */
export type DropZone = "before" | "after" | "child";

/** The zone of a drop at height `y` inside a node drawn from `top` with
 * `height`: the top quarter is before, the bottom quarter after, the rest
 * a child. A node with no height (not drawn yet) takes it as a child. */
export function zoneAt(y: number, top: number, height: number): DropZone {
  if (height <= 0) return "child";
  const f = (y - top) / height;
  return f < 0.25 ? "before" : f > 0.75 ? "after" : "child";
}

/** The change a drop makes, or `null` when it is not allowed: the central
 * idea stays put and has no siblings, a node never lands below itself, and
 * no branch ends up deeper than the vault keeps. */
export function dropOp(v: MindmapView, dragged: string, target: string, zone: DropZone): MindmapOp | null {
  const t = tree(v);
  if (dragged === ROOT || below(t, dragged).has(target)) return null;
  const goal = t.byId.get(target);
  if (!goal || !t.byId.has(dragged)) return null;
  const parent = zone === "child" ? target : goal.parent;
  if (parent === null) return null;
  if (depthIn(t, parent) + 1 + height(t, dragged) > MAX_DEPTH) return null;
  if (zone === "child") {
    const last = (t.kids.get(target) ?? []).findLast((c) => c !== dragged);
    return { op: "moveNode", id: dragged, parent: target, after: last };
  }
  const siblings = (t.kids.get(parent) ?? []).filter((c) => c !== dragged);
  const at = siblings.indexOf(target);
  const after = zone === "after" ? target : siblings[at - 1];
  return { op: "moveNode", id: dragged, parent, after };
}

/** The change that moves `id` one place up (`-1`) or down (`1`) among its
 * siblings, or `null` at the end of the row. */
export function shiftOp(v: MindmapView, id: string, by: -1 | 1): MindmapOp | null {
  const t = tree(v);
  const node = t.byId.get(id);
  if (!node || node.parent === null) return null;
  const siblings = t.kids.get(node.parent) ?? [];
  const at = siblings.indexOf(id) + by;
  if (at < 0 || at >= siblings.length) return null;
  const rest = siblings.filter((c) => c !== id);
  return { op: "moveNode", id, parent: node.parent, after: rest[at - 1] };
}

/** How far `id` hangs below the central idea (the idea itself is 0). */
export function depthOf(v: MindmapView, id: string): number {
  return depthIn(tree(v), id);
}
