// What the app knows about a note's saves beyond the editor that is open on
// it: the ordered writers still saving it (an editor closed mid-save leaves
// its writer running) and whether the vault refused one of its changes that
// the person has not yet discarded. Kept here, outside the editor, so
// picking another note and coming back neither forgets a refusal nor lets
// an export start before an earlier editor's saves have landed.
//
// Analogy: the front desk's logbook for each file. Clerks come and go, but
// the logbook says which clerks are still on an errand for that file and
// whether one came back with a refusal nobody has signed off yet.
/** What this logbook needs of an ordered writer (see orderedWriter.ts). */
interface Saver {
  /** Settles once every queued write has gone; what it settles with
   * (some writers say whether all were accepted) is not needed here. */
  flush(): Promise<unknown>;
  readonly pending: boolean;
}

interface NoteEntry {
  /** Writers of this note that may still be saving. */
  writers: Set<Saver>;
  /** Goes up with every change queued for this note, by any writer. */
  pushes: number;
  /** A change was refused and the person has not discarded it. */
  refused: boolean;
  /** A change was lost and its screen has said so (a board): "saved" would
   * not be true until the note is read again. */
  missed: boolean;
  /** The last thing done to the note was not kept, such as a file that did
   * not go in; the next change starts clean. */
  failed: boolean;
  /** Someone already waits for the saves under way, to tell the screens. */
  awaited: boolean;
}

/** How a note's saves stand: nothing changed since the app opened, a change
 * on its way, everything kept, or a change the vault refused. */
export type SaveState = "untouched" | "saving" | "saved" | "refused";

const notes = new Map<string, NoteEntry>();
const listeners = new Set<() => void>();

/** The note's entry, made the first time it is needed. */
function entry(noteId: string): NoteEntry {
  let e = notes.get(noteId);
  if (!e) {
    e = { writers: new Set(), pushes: 0, refused: false, missed: false, failed: false, awaited: false };
    notes.set(noteId, e);
  }
  return e;
}

/** Sets the refusal mark and tells the screens watching it. */
function mark(noteId: string, refused: boolean) {
  const e = entry(noteId);
  if (e.refused === refused) return;
  e.refused = refused;
  tell();
}

/** Tells the screens watching the logbook that something in it changed. */
function tell() {
  for (const l of listeners) l();
}

/** Tells the screens that note `noteId` is being saved, and again once it is. */
async function follow(noteId: string) {
  const e = entry(noteId);
  if (e.awaited) return;
  e.awaited = true;
  // The writer starts right after it says a change was queued.
  await Promise.resolve();
  tell();
  // A change that came right as the wait ended is waited for too.
  do await noteSaves.settle(noteId);
  while (noteSaves.busy(noteId));
  e.awaited = false;
  tell();
}

export const noteSaves = {
  /** Counts `w` among the note's writers until `leave` takes it out. */
  join(noteId: string, w: Saver) {
    entry(noteId).writers.add(w);
  },

  /** Takes `w` out once everything it was given is stored or refused. */
  leave(noteId: string, w: Saver) {
    void w.flush().then(() => entry(noteId).writers.delete(w));
  },

  /** Notes that a change was queued for the note. */
  pushed(noteId: string) {
    const e = entry(noteId);
    e.pushes++;
    e.failed = false;
    void follow(noteId);
  },

  /** Counts `job`, a one-off write to the note such as a file going in, as
   * one of its writers until it ends, well or not; gives `job` back. */
  during<T>(noteId: string, job: Promise<T>): Promise<T> {
    let pending = true;
    const over = job.then(
      () => void (pending = false),
      () => {
        pending = false;
        noteSaves.lost(noteId);
      },
    );
    const w: Saver = {
      flush: () => over,
      get pending() {
        return pending;
      },
    };
    noteSaves.join(noteId, w);
    noteSaves.leave(noteId, w);
    noteSaves.pushed(noteId);
    return job;
  },

  /** What was just done to the note was not kept, and its screen says so: a
   * file that did not go in, a cell with a value it cannot hold. */
  lost(noteId: string) {
    entry(noteId).failed = true;
    tell();
  },

  /** A change of the note was lost, and its own screen tells the person. */
  miss(noteId: string) {
    entry(noteId).missed = true;
    tell();
  },

  /** The note's screen was read again from the vault: it shows what is kept. */
  reread(noteId: string) {
    entry(noteId).missed = false;
    tell();
  },

  /** Changes whenever a change is queued for the note, by any editor. */
  version(noteId: string): number {
    return entry(noteId).pushes;
  },

  /** Whether any of the note's writers is still saving. */
  busy(noteId: string): boolean {
    return [...entry(noteId).writers].some((w) => w.pending);
  },

  /** Resolves once every writer of the note, past editors' included, has
   * stored or refused what it was given. */
  async settle(noteId: string) {
    while (noteSaves.busy(noteId)) {
      // A writer that finishes meanwhile leaves the set; a Set walk skips it.
      for (const w of entry(noteId).writers) await w.flush();
    }
  },

  /** Waits for every save under way, of any note, and says whether all was
   * kept: what was waited for, and the notes with an editor open now, such as
   * a card's beside its board or one picked during the wait. */
  async allKept(): Promise<boolean> {
    const asked = new Set<string>();
    for (;;) {
      const busy = [...notes.keys()].filter((id) => noteSaves.busy(id));
      if (busy.length === 0) break;
      for (const id of busy) {
        asked.add(id);
        await noteSaves.settle(id);
      }
    }
    for (const [id, e] of notes) if (e.writers.size > 0) asked.add(id);
    return ![...asked].some((id) => noteSaves.state(id) === "refused");
  },

  /** The vault refused one of the note's changes. */
  refuse(noteId: string) {
    mark(noteId, true);
  },

  /** The person accepts that the refused change is gone. */
  discard(noteId: string) {
    mark(noteId, false);
  },

  /** Whether a refused change of the note waits to be discarded. */
  refused(noteId: string): boolean {
    return notes.get(noteId)?.refused ?? false;
  },

  /** How the note's saves stand now. */
  state(noteId: string): SaveState {
    const e = notes.get(noteId);
    if (e?.refused || e?.missed || e?.failed) return "refused";
    if (!e || e.pushes === 0) return "untouched";
    return e.awaited || noteSaves.busy(noteId) ? "saving" : "saved";
  },

  /** Calls `l` whenever a refusal mark or a note's save changes; returns the undo. */
  subscribe(l: () => void) {
    listeners.add(l);
    return () => void listeners.delete(l);
  },

  /** Forgets everything; between tests, so one test's refusal stays its own. */
  reset() {
    notes.clear();
  },
};
