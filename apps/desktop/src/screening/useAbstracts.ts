// The abstracts of the records on screen, to decide by title and abstract
// without leaving the screening. They are read from the vault a page at a
// time, since a long search brings thousands of records, and dropped the
// moment the drawer of sensitive notes opens or closes: what each side of
// it may show is the vault's to say.
//
// Analogy: the assistant who lays out the abstracts of the cards on the
// table, not of the whole filing cabinet.
import { useEffect, useRef, useState } from "react";
import { useApi } from "../lib/context";
import { useSensitiveOpen } from "../lib/sensitive";

/** The most the vault reads at once (MAX_ABSTRACTS in screening.rs). */
const BATCH = 100;

/** What is known of the abstracts, by record id: the text, empty when the
 * article has none, null when it could not be read; no entry, still coming. */
export type Abstracts = ReadonlyMap<string, string | null>;

const NONE: Abstracts = new Map();

/** The abstracts of `records` (ids) of screening `noteId`, each read once
 * for each `version` of the articles. A change to them, and the drawer
 * opening or closing, drops every text at once and asks again: an article
 * may have been marked sensitive, and each opening of the drawer has its
 * own line in the access diary to write before a text shows. */
export function useAbstracts(noteId: string, records: string[], version = 0): Abstracts {
  const api = useApi();
  const drawer = useSensitiveOpen();
  const [known, setKnown] = useState<{ round: string; texts: Abstracts }>({ round: "", texts: NONE });
  // The screening, the side of the drawer and the version the answers are
  // for: those asked for in another round are not shown, however late they
  // come.
  const round = `${noteId}:${drawer ? "open" : "shut"}:${version}`;
  const asked = useRef({ round: "", ids: new Set<string>() });
  const wanted = records.join(" ");
  useEffect(() => {
    if (asked.current.round !== round) {
      asked.current = { round, ids: new Set() };
      // Dropped here too, not only left unshown: the next opening of the
      // drawer is a round of the same name.
      setKnown({ round, texts: NONE });
    }
    const { ids } = asked.current;
    const missing = wanted.split(" ").filter((id) => id && !ids.has(id));
    for (const id of missing) ids.add(id);
    /** Adds what came for `batch` to what this round knows. */
    const keep = (batch: string[], text: (id: string) => string | null) => {
      if (asked.current.ids !== ids) return;
      setKnown((k) => ({ round, texts: new Map([...(k.round === round ? k.texts : NONE), ...batch.map((id) => [id, text(id)] as const)]) }));
    };
    for (let i = 0; i < missing.length; i += BATCH) {
      const batch = missing.slice(i, i + BATCH);
      api.screeningAbstracts(noteId, batch, !drawer).then(
        (got) => keep(batch, (id) => got[id] ?? ""),
        () => keep(batch, () => null),
      );
    }
  }, [api, noteId, drawer, round, wanted]);
  return known.round === round ? known.texts : NONE;
}
