// The engine reports byte offsets (UTF-8); CodeMirror and Loro edits use
// UTF-16 code units. These helpers convert between them.

const enc = new TextEncoder();

/**
 * Converts a UTF-8 byte offset into a UTF-16 index of `text`. An offset
 * that falls inside a character rounds down to that character's start.
 */
export function byteToUtf16(text: string, byte: number): number {
  let bytes = 0;
  let i = 0;
  while (i < text.length) {
    const c = text.charCodeAt(i);
    const pair = c >= 0xd800 && c <= 0xdbff && i + 1 < text.length;
    const step = pair ? 4 : c < 0x80 ? 1 : c < 0x800 ? 2 : 3;
    if (bytes + step > byte) return i;
    bytes += step;
    i += pair ? 2 : 1;
  }
  return text.length;
}

/** Converts a UTF-16 index into a UTF-8 byte offset. */
export function utf16ToByte(text: string, index: number): number {
  return enc.encode(text.slice(0, Math.max(0, Math.min(index, text.length)))).length;
}
