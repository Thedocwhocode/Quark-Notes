import type { Folder, NoteSummary } from "../lib/types";

/** The folder the reference windows' tests import into. */
export const articles: Folder = { id: "f1", parent_id: null, name: "Artigos", sort: 0, icon: null, color: null, sensitive: false };

/** A text note in that folder, as an import reports one it made. */
export const madeNote = (id: string): NoteSummary => ({
  id,
  folder_id: "f1",
  kind: "doc",
  title: id,
  excerpt: "",
  pinned: false,
  created_at: 0,
  updated_at: 0,
  trashed: false, sensitive: false, guarded: false,
});
