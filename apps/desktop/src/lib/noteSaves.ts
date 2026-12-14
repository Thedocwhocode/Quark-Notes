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
}

const notes = new Map<string, NoteEntry>();
const listeners = new Set<() => void>();

/** The note's entry, made the first time it is needed. */
function entry(noteId: string): NoteEntry {
  let e = notes.get(noteId);
  if (!e) {
    e = { writers: new Set(), pushes: 0, refused: false };
    notes.set(noteId, e);
  }
  return e;
}

/** Sets the refusal mark and tells the screens watching it. */
function mark(noteId: string, refused: boolean) {
  const e = entry(noteId);
  if (e.refused === refused) return;
  e.refused = refused;
  for (const l of listeners) l();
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
    entry(noteId).pushes++;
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

  /** Calls `l` whenever a refusal mark changes; returns the undo. */
  subscribe(l: () => void) {
    listeners.add(l);
    return () => void listeners.delete(l);
  },

  /** Forgets everything; between tests, so one test's refusal stays its own. */
  reset() {
    notes.clear();
  },
};
