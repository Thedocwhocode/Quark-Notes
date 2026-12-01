// Tags for the jobs that hold the local model (a translation, a diagram).
// A stop names the job it is for, so one that arrives after that job ended
// cannot stop whatever took the model meanwhile. One counter for every
// dialog, so two of them never hand out the same tag.
let last = 0;

/** A tag no other job in this window has had. */
export function nextJob(): number {
  last += 1;
  return last;
}
