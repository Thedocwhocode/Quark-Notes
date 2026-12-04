// How the translation check reads a key built from a template, such as
// t(`ask:model_${slug}_note`). Only the literal parts are known, so the key
// becomes a pattern: each `${...}` stands for one key segment (letters,
// digits, "_" or "-"), and every literal part, the end included, must
// match. A key such as "ask:model_old_tip" no longer counts as used just
// because it shares the "ask:model_" start. Matched by hand, without
// building a RegExp from text.

const SEGMENT = /^[A-Za-z0-9_-]$/;

/** Whether `key` fits a template's literal parts, each `${...}` between them standing
 * for one or more key segment characters. */
function fits(quasis, key) {
  const [head, ...rest] = quasis;
  if (!key.startsWith(head)) return false;
  const tail = key.slice(head.length);
  if (rest.length === 0) return tail === "";
  // One `${...}`: at least one segment character, then the rest must fit.
  for (let i = 0; i < tail.length && SEGMENT.test(tail[i]); i++) {
    if (fits(rest, tail.slice(i + 1))) return true;
  }
  return false;
}

/** The keys a template could produce, from its literal parts in order. */
export function templateKeyPattern(quasis) {
  return { test: (key) => fits(quasis, key) };
}
