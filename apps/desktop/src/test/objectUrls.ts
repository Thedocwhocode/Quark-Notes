// jsdom has no object URLs (`URL.createObjectURL`). This stand-in hands out
// `blob:` addresses and keeps each Blob until its address is freed, so a
// test can read what a picture shows and check that nothing is left behind.
//
// Analogy: a coat check. Each coat gets a numbered ticket; the test can ask
// what hangs on a ticket, and which tickets were never handed back.

const live = new Map<string, Blob>();
let made = 0;

/** Puts the stand-in in place of `URL.createObjectURL` and `revokeObjectURL`. */
export function installObjectUrls(): void {
  URL.createObjectURL = (blob: Blob | MediaSource) => {
    const url = `blob:qn-test/${++made}`;
    live.set(url, blob as Blob);
    return url;
  };
  URL.revokeObjectURL = (url: string) => {
    live.delete(url);
  };
}

/** The text of the Blob behind `url`, or null once it was freed (or never made). */
export async function objectUrlText(url: string): Promise<string | null> {
  const blob = live.get(url);
  return blob ? blob.text() : null;
}

/** How many addresses were made and not freed yet. */
export function liveObjectUrls(): number {
  return live.size;
}
