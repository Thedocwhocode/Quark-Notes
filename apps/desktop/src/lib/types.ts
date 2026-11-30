// Shapes returned by the Rust commands (src-tauri/src/commands.rs).

export interface Folder {
  id: string;
  parent_id: string | null;
  name: string;
  sort: number;
}

export type NoteKind = "doc" | "canvas";

export interface NoteSummary {
  id: string;
  folder_id: string | null;
  kind: NoteKind;
  title: string;
  excerpt: string;
  pinned: boolean;
  created_at: number;
  updated_at: number;
  trashed: boolean;
}

export interface NoteContent {
  note: NoteSummary;
  body: string;
  /** The version of `body`; edits made on it are sent with it. */
  version: string;
}

/** An edit's answer: the summary and the version of what the editor shows. */
export interface Edited {
  note: NoteSummary;
  version: string;
}

export interface SearchHit {
  note: NoteSummary;
  snippet: string;
}

/** Offsets are UTF-16 (converted from the engine's bytes on the Rust side). */
export interface Diagnostic {
  severity: "error" | "warning";
  message: string;
  start: number;
  end: number;
}

export interface OutlineEntry {
  level: number;
  number: string | null;
  text: string;
  id: string;
  start: number;
  end: number;
}

export interface Rendered {
  html: string;
  css: string;
  meta: { doctype?: string; title?: string | null; [k: string]: unknown };
  outline: OutlineEntry[];
  diagnostics: Diagnostic[];
}

export interface FunctionInfo {
  name: string;
  category: string;
  signature: string;
  summary: string;
  snippet: string;
  block: boolean;
}

export interface TextEdit {
  from: number;
  to: number;
  insert: string;
}

export type VaultStatus = "none" | "locked" | "unlocked";

export interface CanvasElement {
  id: string;
  json: string;
}

export type SyncState = "off" | "connecting" | "online" | "offline";

export interface SyncInfo {
  enabled: boolean;
  server: string | null;
  state: SyncState;
  error: string | null;
  retry_in_secs: number | null;
  share_code: string;
  fingerprint: string;
}

/** What a sync round changed, so the window refreshes only that. */
export interface SyncChanges {
  notes: string[];
  tree: boolean;
  shares: boolean;
  errors: string[];
}

export type SyncEvent = ({ kind: "status" } & SyncInfo) | ({ kind: "changes" } & SyncChanges);

export interface IncomingShare {
  id: number;
  title: string;
  kind: string;
  from_code: string;
  from_fingerprint: string;
}

export interface Member {
  code: string;
  fingerprint: string;
}
