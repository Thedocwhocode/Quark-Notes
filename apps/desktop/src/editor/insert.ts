// Where a draft from the text tools goes in a note. It lands as a block of
// its own: after the line the cursor is on, with a blank line on each side,
// and never inside a code or formula block (where it would turn into code)
// nor between the lines of one table, quote or list item, which it would
// split in two. Like a sheet slipped between two pages, not glued over a
// line.
//
// The blocks are followed as the core's translation does
// (`crates/qn-ask/src/translate.rs`, `Blocks`): a fence opened inside a
// quote ends with the quote, one opened right after a list item's mark
// ends with the item, `$$$` closes at the next line that starts with
// `$$$`, and three backticks with a backtick after them are inline code.

type Kind = { code: string; n: number } | "math3" | "math2";

/** How far a line is indented, counting a tab as four spaces. */
function indentWidth(line: string): number {
  let w = 0;
  for (const c of line) {
    if (c === " ") w += 1;
    else if (c === "\t") w += 4;
    else break;
  }
  return w;
}

/** What a fence opens with: its character and how many, as CommonMark reads it. */
function fenceOf(line: string): { c: string; n: number } | null {
  const t = line.trimStart();
  const c = t[0];
  if (c !== "`" && c !== "~") return null;
  let n = 0;
  while (t[n] === c) n += 1;
  // A backtick fence's info string has no backtick: ```npm i``` is inline code.
  if (c === "`" && t.slice(n).includes("`")) return null;
  return n >= 3 ? { c, n } : null;
}

/** How many quote levels open the line, and what follows them. */
function quoteSplit(line: string): [number, string] {
  let i = line.length - line.trimStart().length;
  if (i > 3 || line[i] !== ">") return [0, line];
  let depth = 0;
  while (line[i] === ">") {
    depth += 1;
    i += 1;
    if (line[i] === " ") i += 1;
  }
  return [depth, line.slice(i)];
}

/** The code or formula block a line opens, if any: a fence, `$$$` or a lone `$$`. */
function openedBy(content: string): Kind | null {
  const t = content.trim();
  if (t.startsWith("$$$")) return "math3";
  if (t === "$$") return "math2";
  const f = fenceOf(content);
  return f ? { code: f.c, n: f.n } : null;
}

/** Whether a line closes a block of `kind`: the same fence character, at least as many
 * and nothing else, or the matching math line. */
function closedBy(kind: Kind, content: string): boolean {
  const t = content.trim();
  if (kind === "math3") return t.startsWith("$$$");
  if (kind === "math2") return t === "$$";
  const f = fenceOf(content);
  return !!f && f.c === kind.code && f.n >= kind.n && [...t].every((x) => x === kind.code);
}

/** The column where a list item's words start, and the index where they start. */
function listItem(content: string): [number, number] | null {
  const lead = content.length - content.replace(/^[ \t]+/, "").length;
  const rest = content.slice(lead);
  const digits = /^[0-9]*/.exec(rest)![0].length;
  let mark: number;
  if ("-*+".includes(rest[0] ?? "x")) mark = 1;
  else if (digits >= 1 && digits <= 9 && ".)".includes(rest[digits] ?? "x")) mark = digits + 1;
  else return null;
  let gap = 0;
  while (rest[mark + gap] === " ") gap += 1;
  if (gap === 0) return null;
  // Five spaces or more after the mark: the words start after one.
  if (gap > 4) gap = 1;
  return [indentWidth(content) + mark + gap, lead + mark + gap];
}

/** Follows code and formula blocks line by line. */
class Blocks {
  /** The block, its quote depth and its list item's column (0 outside one). */
  open: { kind: Kind; depth: number; column: number } | null = null;

  /**
   * Steps over `line`. True when the line belongs to a block that was
   * already open (it sits inside it or closes it); false when the line is
   * outside, maybe opening a block of its own.
   */
  step(line: string): boolean {
    const [depth, inner] = quoteSplit(line);
    if (this.open) {
      const { kind, depth: at, column } = this.open;
      if (depth < at) {
        // The quote ended, and the block with it.
        this.open = null;
      } else {
        if (at > 0 && depth > at) return true;
        const content = at === 0 ? line : inner;
        if (column > 0 && content.trim() !== "" && indentWidth(content) < column) {
          // The list item ended, and the block with it.
          this.open = null;
        } else {
          if (closedBy(kind, content)) this.open = null;
          return true;
        }
      }
    }
    const item = listItem(inner);
    const itemKind = item ? openedBy(inner.slice(item[1])) : null;
    if (item && itemKind) {
      this.open = { kind: itemKind, depth, column: item[0] };
      return false;
    }
    const kind = openedBy(inner);
    if (kind) this.open = { kind, depth, column: 0 };
    return false;
  }
}

/**
 * Whether `next` carries on what `line` started, so a draft must not go
 * between them: the rows of one table, the lines of one quote, or an
 * indented line under a list item or a block call.
 */
function continues(line: string, next: string): boolean {
  if (line.trim() === "" || next.trim() === "") return false;
  if (line.trimStart().startsWith("|") && next.trimStart().startsWith("|")) return true;
  if (quoteSplit(line)[0] > 0 && quoteSplit(next)[0] > 0) return true;
  return indentWidth(next) > 0;
}

/**
 * Where to put `text` in `doc` for a cursor at `cursor`, and the text to
 * insert there, padded so it stands apart from what is around it.
 */
export function placeBlock(doc: string, cursor: number, text: string): { from: number; insert: string } {
  const lines = doc.split("\n");
  const ends: number[] = [];
  let at = 0;
  for (const line of lines) {
    at += line.length;
    ends.push(at);
    at += 1;
  }
  const bare = (i: number) => (lines[i].endsWith("\r") ? lines[i].slice(0, -1) : lines[i]);
  const blocks = new Blocks();
  let i = 0;
  while (i < lines.length - 1 && ends[i] < cursor) blocks.step(bare(i++));
  blocks.step(bare(i));
  let from: number | null = null;
  while (from === null) {
    if (blocks.open) {
      // Inside a block: the draft goes after it, or at the end of the note
      // when it is never closed.
      if (i + 1 >= lines.length) {
        from = doc.length;
      } else if (blocks.step(bare(i + 1))) {
        i += 1;
      } else {
        // The block ended with its quote or list item, before this line.
        from = ends[i];
      }
    } else if (i + 1 < lines.length && continues(bare(i), bare(i + 1))) {
      i += 1;
      blocks.step(bare(i));
    } else {
      from = ends[i];
    }
  }
  const before = doc.slice(0, from);
  const after = doc.slice(from);
  const lead = before === "" || before.endsWith("\n\n") ? "" : before.endsWith("\n") ? "\n" : "\n\n";
  const tail = after === "" ? "\n" : after.startsWith("\n\n") ? "" : after.startsWith("\n") ? "\n" : "\n\n";
  return { from, insert: `${lead}${text.trim()}${tail}` };
}
