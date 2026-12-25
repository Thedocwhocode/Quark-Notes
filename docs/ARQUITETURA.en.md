# Quark Notes architecture

Back to the [README](../README.en.md)

## Architecture

![Quark Notes architecture](diagrams/arquitetura.png)

The architecture follows a simple rule: **every sensitive decision happens on the
device, in Rust**. The React interface only draws; the core decides.

| Piece | Role |
|---|---|
| `apps/desktop` | Tauri 2 shell with the React 19 interface, Material Web and CodeMirror 6. |
| `qn-core` | Notes as Loro documents (CRDT), vault, contacts, roles and the I/O-free sync state machine. |
| `qn-crypto` | Key hierarchy: Argon2id, HKDF, XChaCha20-Poly1305, X25519 with ML-KEM-1024 and Ed25519 with ML-DSA-87. |
| `qn-store` | Local persistence in SQLCipher, with versioned migrations. |
| `qn-semantic` | Search by meaning: passages, vectors from the local model (candle), ranking and fusion with word search. |
| `qn-voice` | Local voice: resampling to 16 kHz, cuts at pauses, Whisper with voice detection, audio file decoding and removal of made-up phrases. |
| `qn-cite` | References for the Scientific tab: CSL-JSON records, DOIs, citation keys, and reading and writing BibTeX, RIS and CSL-JSON. |
| `qn-ask` | Ask your notes, translation, assistant and canvas: the local `llama-server`, the models, the prompts and the citations. |
| `qn-planner` | Tasks, repeats, filters and quick entry in the four languages. |
| `qn-tese` / `qn-ooxml` | The thesis laid out by the ABNT rules, in PDF (Typst) and DOCX; and the parts shared by `.docx` and `.xlsx`. |
| `qn-leitor` / `qn-processo` | PDF reading and thesis typesetting in a separate process, with limits; and how the app starts a copy of itself for a single job. |
| `qn-imagem` / `qn-qr` | Cleaning of attached images; and the QR code maker. |
| `qn-disco` / `qn-antivirus` | Encrypted temporary disk; and the optional check with the computer's antivirus. |
| `qn-canvas` | Infinite canvas in Rust, compiled to WebAssembly. |
| `qn-sync-proto` / `qn-sync-client` | Message format and WebSocket client with reconnection. |
| `qn-sync-server` | axum relay that orders and relays encrypted blobs, on top of Postgres or pgrust. |
| `qn-engine-client` + `engine/` | The `qd-engine` engine, a rewrite of Quarkdown in Rust, runs as a **separate process** and talks through JSON over stdin/stdout. |

Why does the engine live in a separate process? Because it is GPLv3. Talking only through
a message protocol (`engine/protocol/ipc.schema.json`) keeps the engine
open and the rest of the app under the repository's license, the same way a
text editor can call `git` without becoming GPL.

## Sync and sharing

![Sync](diagrams/sincronizacao.png)

![Sharing](diagrams/compartilhamento.png)

**Protocol 2** handles three situations that usually get left for later:

- **Really removing someone.** When you unshare, the note gets a new key (a new "epoch", signed by the owner) and only those who remain receive that key. Whoever left keeps what they had already read, but cannot read anything that comes after.
- **Knowing who you are talking to.** The first time a contact shows up, the app stores their fingerprint (TOFU). You can check it in person, mark it as verified and give the contact a name.
- **Roles enforced on the server.** A viewer cannot write, not even by cheating in the client: the relay only accepts writes from someone with the editor role. Since v0.9.24, each edit is also signed, and the other devices refuse one from anyone who is not an editor. One gap remains, and only with a dishonest server: someone who holds a key of the note from before that change, or who used to be an editor, can still add an edit under the old key. An honest server refuses both ([threat model, in Portuguese](MODELO-DE-AMEACAS.md), finding 1).

## Repository structure

| Folder | What it is | License |
|---|---|---|
| `apps/desktop` | Tauri 2 + React 19 + Material Web + CodeMirror 6 app | proprietary |
| `crates/` | Rust core: cryptography, SQLCipher vault, CRDT (Loro), sync protocol and server, engine client, WASM canvas | proprietary |
| `engine/` | The `qd-engine` engine, a rewrite of Quarkdown in Rust | **GPL-3.0-only** |
| `docs/diagrams` | Diagrams in HTML, SVG and PNG | proprietary |
| `docs/screenshots` | Captures of the real app | proprietary |
| `deploy/` | Docker image of the server, compose with Postgres and the Dokploy guide | proprietary |
| `scripts/` | Non-regression gate and build scripts | proprietary |
