// The reader's search over a whole PDF: reads the pages one by one, from the
// one being read to the end and round to the start, and keeps what was found
// and which match the person is on. The text stays in memory, read once per
// page, and goes when the reader closes.
import { useCallback, useEffect, useMemo, useState } from "react";
import type { PdfDoc } from "./engine";
import { foldRuns, matchesIn, patternOf, type Match, type PageText } from "./find";

/** How long to wait for the next letter before searching. */
const TYPING_MS = 200;

/** How often the count is brought up to date while pages are being read. */
const TELL_MS = 150;

/** The matches of one page, with the text they point into. */
export interface PageFinds {
  text: PageText;
  matches: Match[];
}

/** The match the person is on. A new one is made at each step, even to the
 * same match, so the reader brings it back into view. */
export interface FindSpot {
  page: number;
  index: number;
}

interface Results {
  found: ReadonlyMap<number, PageFinds>;
  searching: boolean;
  /** Pages whose text could not be read. */
  unread: number;
  /** The whole file was read and holds no text: its pages are pictures. */
  noText: boolean;
}

const NOTHING: Results = { found: new Map(), searching: false, unread: 0, noText: false };

/** Searches `doc` for `query`, starting at the page `from` gives. */
export function useFind(doc: PdfDoc | null, query: string, from: () => number) {
  const [results, setResults] = useState<Results>(NOTHING);
  const [spot, setSpot] = useState<FindSpot | null>(null);
  // The pages already read, for as long as this file is open.
  const texts = useMemo(() => ({ of: doc, pages: new Map<number, PageText>() }), [doc]);

  useEffect(() => {
    setSpot(null);
    const pattern = patternOf(query);
    if (!doc || !pattern) return setResults(NOTHING);
    setResults({ ...NOTHING, searching: true });
    let alive = true;
    const search = async () => {
      const found = new Map<number, PageFinds>();
      const start = from();
      let unread = 0;
      let noText = true;
      let told = performance.now();
      for (let i = 0; i < doc.pages; i++) {
        const n = ((start - 1 + i) % doc.pages) + 1;
        try {
          let text = texts.pages.get(n);
          if (!text) {
            text = foldRuns(await doc.text(n));
            if (!alive) return;
            texts.pages.set(n, text);
          }
          if (text.folded.trim()) noText = false;
          const matches = matchesIn(text, pattern);
          if (matches.length > 0) {
            if (found.size === 0) {
              setSpot({ page: n, index: 0 });
              told = -Infinity; // the first match is shown at once
            }
            found.set(n, { text, matches });
          }
        } catch {
          if (!alive) return;
          unread++;
        }
        if (performance.now() - told > TELL_MS) {
          told = performance.now();
          setResults({ found: new Map(found), searching: true, unread, noText: false });
        }
      }
      setResults({ found, searching: false, unread, noText: noText && unread === 0 });
    };
    const timer = setTimeout(() => void search(), TYPING_MS);
    return () => {
      alive = false;
      clearTimeout(timer);
    };
  }, [doc, query, texts, from]);

  const { found } = results;
  // The pages with matches, in the file's order: the search may have begun
  // in the middle.
  const pages = useMemo(() => [...found.keys()].sort((a, b) => a - b), [found]);
  const count = useCallback((n: number) => found.get(n)?.matches.length ?? 0, [found]);
  const total = pages.reduce((sum, n) => sum + count(n), 0);
  const position = spot ? pages.filter((n) => n < spot.page).reduce((sum, n) => sum + count(n), 0) + spot.index + 1 : 0;

  /** Goes to the next match (1) or the one before (-1), round the ends. */
  const step = useCallback(
    (by: 1 | -1) =>
      setSpot((now) => {
        if (!now || pages.length === 0) return now;
        const index = now.index + by;
        if (index >= 0 && index < count(now.page)) return { page: now.page, index };
        const at = pages.indexOf(now.page);
        const page = pages[(at + by + pages.length) % pages.length];
        return { page, index: by === 1 ? 0 : count(page) - 1 };
      }),
    [pages, count],
  );

  return { ...results, spot, total, position, step };
}

/** What `useFind` gives back. */
export type Find = ReturnType<typeof useFind>;
