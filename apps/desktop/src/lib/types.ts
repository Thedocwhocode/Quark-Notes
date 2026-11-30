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
  /** Found by meaning only: none of the typed words is in the note. */
  meaning: boolean;
}

/** The "Busca por sentido" settings, as Rust reports them. */
export interface SemanticStatus {
  installed: boolean;
  enabled: boolean;
  ready: boolean;
  loading: boolean;
  /** [bytes done, bytes total] while downloading. */
  downloading: [number, number] | null;
  indexed: number;
  total: number;
  download_bytes: number;
  error: string | null;
}

export interface VoiceModel {
  id: string;
  label: string;
  note: string;
  bytes: number;
  installed: boolean;
}

export type VoiceLanguage = "pt" | "en" | "es" | "zh" | "auto";

export interface VoiceStatus {
  models: VoiceModel[];
  /** The model in use, when one is chosen. */
  chosen: string | null;
  language: VoiceLanguage;
  /** A model is loaded and answering. */
  ready: boolean;
  loading: boolean;
  /** [model, bytes done, bytes total] while downloading. */
  downloading: [string, number, number] | null;
  recording: boolean;
  /** This build can use a microphone. */
  microphone: boolean;
  error: string | null;
}

/** Pushed from Rust while dictating. */
export type VoiceEvent =
  | { kind: "text"; text: string }
  | { kind: "error"; message: string };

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
  /** This account's devices, when the server just listed them. */
  devices?: DeviceView[] | null;
}

export type Role = "editor" | "reader";

/** Someone we shared with or got a share from (trust on first use). */
export interface Contact {
  code: string;
  fingerprint: string;
  first_seen: number;
  verified: boolean;
  /** Given by the user, kept only in this vault; empty if none. */
  name: string;
}

export interface DeviceView {
  id: string;
  created_at: number;
  last_seen: number;
  revoked: boolean;
  this_device: boolean;
}

export type SyncEvent =
  | ({ kind: "status" } & SyncInfo)
  | ({ kind: "changes" } & SyncChanges);

export interface IncomingShare {
  id: number;
  title: string;
  kind: string;
  from_code: string;
  from_fingerprint: string;
  role: Role;
  /** We have dealt with this person before. */
  known_sender: boolean;
  /** Fingerprint compared and marked verified. */
  verified_sender: boolean;
  /** The name the user gave the sender; empty if none. */
  from_name: string;
}

export interface Member {
  code: string;
  fingerprint: string;
  role: Role;
  /** The name the user gave this person; empty if none. */
  name: string;
}

/** How a candidate vault password fares against the rule Rust enforces. */
export interface PasswordCheck {
  /** 0 (trivial) to 4 (very strong). */
  score: number;
  /** True when the password may be used for a vault. */
  ok: boolean;
  /** Why it is refused, in Portuguese, or null when it is fine. */
  message: string | null;
  /** Set by the UI when Rust could not be asked; such a check is never ok. */
  unavailable?: boolean;
}
