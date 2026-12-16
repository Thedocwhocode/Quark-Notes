// A length of time as a clock, for meetings (phase 20, deliverables 5 and 6):
// the notice, the list and the transcript's times.

/** `seconds` as a clock: "4:05", or "1:02:09" past an hour. */
export function clock(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds));
  const two = (n: number) => String(n).padStart(2, "0");
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  return h > 0 ? `${h}:${two(m)}:${two(s % 60)}` : `${m}:${two(s % 60)}`;
}
