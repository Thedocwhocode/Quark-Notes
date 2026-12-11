// Fresh ids for the items of a note kept as a keyed element map (the
// table's columns and rows, the mind map's nodes): 12 lowercase letters and
// digits, the only characters the vault takes in an id
// (crates/qn-core/src/keyed.rs).
//
// Analogy: a raffle ticket number drawn at random, long enough that two
// devices never draw the same one.

const ID_CHARS = "abcdefghijklmnopqrstuvwxyz0123456789";

/** A fresh random id of 12 lowercase letters and digits. */
export function newId(): string {
  const bytes = new Uint8Array(12);
  crypto.getRandomValues(bytes);
  return Array.from(bytes, (b) => ID_CHARS[b % ID_CHARS.length]).join("");
}
