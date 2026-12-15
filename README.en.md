<div align="center">

# Quark Notes

**[Português](README.md) · English · [Español](README.es.md) · [简体中文](README.zh-CN.md)**

_Translated from the Portuguese README at v0.9.17. If the two differ, the Portuguese version is the reference._

### Write like a book, draw like a whiteboard, and share without handing over the key.

A notes app for people who write seriously: documents with a typographic preview,
an infinite canvas, a library of papers and an AI that runs on your own computer.
Everything is encrypted on the device. The server only carries sealed envelopes.

[![ci](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/ci.yml)
[![security](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/seguranca.yml/badge.svg?branch=main)](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/seguranca.yml)
[![version](https://img.shields.io/badge/version-v0.9.17-3949ab?style=flat-square)](CHANGELOG.en.md)
[![license](https://img.shields.io/badge/license-proprietary-555555?style=flat-square)](#licenses)
[![engine](https://img.shields.io/badge/engine-GPL--3.0-2e7d32?style=flat-square)](engine/LICENSE)
[![zero knowledge](https://img.shields.io/badge/zero-knowledge-c62828?style=flat-square&logo=letsencrypt&logoColor=white)](docs/SEGURANCA.en.md)

[![Rust](https://img.shields.io/badge/Rust-000000?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Tauri 2](https://img.shields.io/badge/Tauri-2-24c8db?style=flat-square&logo=tauri&logoColor=white)](https://tauri.app)
[![React 19](https://img.shields.io/badge/React-19-087ea4?style=flat-square&logo=react&logoColor=white)](https://react.dev)
[![Material Web](https://img.shields.io/badge/Material_Web-6750a4?style=flat-square&logo=materialdesign&logoColor=white)](https://material-web.dev)
[![Loro CRDT](https://img.shields.io/badge/Loro-CRDT-ff7a00?style=flat-square)](https://loro.dev)
[![SQLCipher](https://img.shields.io/badge/SQLCipher-003b57?style=flat-square&logo=sqlite&logoColor=white)](https://www.zetetic.net/sqlcipher/)
[![WebAssembly](https://img.shields.io/badge/WebAssembly-654ff0?style=flat-square&logo=webassembly&logoColor=white)](https://webassembly.org)

**[See the app](#write-documents-not-just-text) · [Get started](#start-in-four-commands) · [Security](docs/SEGURANCA.en.md) · [What's new](CHANGELOG.en.md) · [Contributing](#contributing)**

![Editor with live preview](docs/screenshots/02-editor-e-previa.png)

</div>

---

## Three wishes that usually fight

Notes apps tend to make you pick two out of three: **beautiful writing**
(Notion, Bear), **real privacy** (Standard Notes, Notesnook) and **working
offline** (Obsidian, Logseq). Quark Notes keeps all three.

Picture a padlocked notebook you carry everywhere. It works with no signal. When
someone needs to read a page, you hand them the key to that page, and the
courier who carries the notebook from one device to another never sees what is
written in it.

| 📴 Offline first | 🔐 Zero knowledge | 📐 Documents, not just text | 🧠 AI on your device |
|:---:|:---:|:---:|:---:|
| The vault lives on your computer. The cloud is optional. | The server stores and relays encrypted blobs and never holds a key. | Variables, boxes, columns, tables and formulas in Quarkdown, with a live preview. | Questions, translation, summaries and dictation run here, without sending text to anyone. |

## Write documents, not just text

The editor speaks [Quarkdown](https://github.com/iamgio/quarkdown): the Markdown
you already know, plus functions to build a real document. There is nothing to
memorise; the toolbar buttons write the syntax for you, and the preview shows the
finished page as you type.

| | |
|:---:|:---:|
| ![Typographic preview](docs/screenshots/03-previa.png) | ![Note cover gallery](docs/screenshots/24-galeria-de-capas.png) |
| **Preview.** Boxes, columns, a table, a formula and a loop, drawn by the Quarkdown engine. | **Covers.** Each template already shows the note's own details; the one you pick becomes its thumbnail in the list. |

<details>
<summary><b>Make your own cover template</b></summary>

![Cover template editor with preview](docs/screenshots/25-editor-de-modelo.png)

Write the cover in Quarkdown and watch the live preview, filled with this note's
details. A long title shrinks until it fits and, if it still doesn't, is cut to
the lines that fit, without hiding the authors or the date.

</details>

## Think on an infinite canvas

Next to your notes sits a whiteboard written in Rust and compiled to WebAssembly.
It syncs through the same mechanism as the notes, so two people can draw together
without stepping on each other.

| | |
|:---:|:---:|
| ![Infinite canvas](docs/screenshots/04-quadro-branco.png) | ![Arranging the canvas in words](docs/screenshots/20-organizar-quadro.png) |
| **Canvas.** Shapes, arrows and text, with undo and redo that respect changes from other devices. | **Arrange.** Say in your own words what to connect, align or add; it all goes in at once, and Ctrl+Z undoes it. |
| ![Pasting a Mermaid flowchart](docs/screenshots/18-colar-mermaid.png) | ![The diagram on the canvas](docs/screenshots/19-diagrama-no-quadro.png) |
| **Diagram.** Paste a Mermaid flowchart, or ask for one from a note. | **Result.** It becomes shapes you edit like any other, below what was already drawn. |

## An AI that never leaves your computer

All the AI is optional and runs on this computer (llama.cpp with Gemma 4 or Qwen3, Whisper
and a model for search by meaning). The models are downloaded once and checked by
SHA-256. The cloud only comes in if you turn it on, with your own key.

- **Ask your notes.** The answer comes with citations that open the source note.
- **Search by meaning.** "Hypertension" finds the note that talks about "high blood pressure".
- **Assistant.** Summarises the note, lists its tasks or writes a passage, which only goes where you choose.
- **Translation.** A new note in the language you pick, with the formatting kept.
- **Voice.** Dictate a note or transcribe an audio file.

| | |
|:---:|:---:|
| ![Writing assistant in a note](docs/screenshots/21-assistente.png) | ![Translate note dialog](docs/screenshots/17-traduzir-nota.png) |
| **Assistant.** Summarise, list the tasks or write a passage. | **Translate.** The original stays as it is; the translation goes into the same folder. |

## Your scientific library

For people who live on papers: the Scientific tab turns a folder into a library.

| | |
|:---:|:---:|
| ![A folder's paper library](docs/screenshots/22-biblioteca.png) | ![Paper record open beside the text](docs/screenshots/23-ficha-do-artigo.png) |
| **Library.** The papers in a table, filtered by text, study type and year. | **Record.** Title, authors, journal, DOI and study type, read from the PDF or from the internet, with your permission. |

- **PDFs in the vault**, encrypted like the notes and synced to your other devices.
- **Search inside the PDFs**, by word and by meaning.
- **Structured summary** (PICOT, or the outline that fits the study type), written by the local AI.
- **References** in BibTeX, RIS and CSL-JSON, to and from Zotero, Mendeley or EndNote.
- **Folders with an icon and a colour**, to spot each subject at a glance.
- **Extraction matrix**: one row per article and one column per variable, each answer can carry the page and excerpt that back it up; exports to CSV and spreadsheet.
- **Systematic review screening**: imports the databases' searches (RIS, BibTeX, CSL-JSON), removes duplicates, decides on title and abstract and then on full text, with a reason, and draws the PRISMA 2020 diagram with counts that add up; two reviewers screen blind, with the disagreements side by side, the team's settlement and Cohen's kappa; exports to SVG and CSV.
- **Spaced review of highlights**: a PDF highlight becomes a card in one click, and the Review tab brings it back at the right time, with the FSRS algorithm's schedule and your answer (Forgot, Hard, Good, Easy) deciding when it returns.
- **Manuscript in chapters**: the thesis or article as an outline of notes, one per chapter, section or subsection, each with its words counted and a goal, and the whole's goal on a bar; exports everything in order to one Markdown file.

## Share without handing over the vault's key

Every note has its own key. Sharing means handing over a copy of it, sealed for
the other person. Removing someone changes the key, and whoever left can no
longer read anything that comes after.

| | |
|:---:|:---:|
| ![Sharing a note](docs/screenshots/05-compartilhar.png) | ![Note in read-only mode](docs/screenshots/10-somente-leitura.png) |
| **Roles.** Each person joins as a reader or an editor, with a name only you see. | **Read-only.** The lock is not just visual: the core refuses the edit and the server refuses the write. |

<details>
<summary><b>Contacts, invitations, sync and devices</b></summary>

| | |
|:---:|:---:|
| ![Verified contacts](docs/screenshots/07-contatos.png) | ![Invitation received](docs/screenshots/09-convite.png) |
| **Contacts.** Fingerprints checked in person (trust on first use, TOFU). | **Invitation.** The recipient sees who it came from and whether that person is already known. |
| ![Sync](docs/screenshots/06-sincronizacao.png) | ![Linked devices](docs/screenshots/08-aparelhos.png) |
| **Sync.** Turn it on and off whenever you like. | **Devices.** The account's list, with revocation for a lost device. |

</details>

## A vault that defends itself

Your password opens the vault through Argon2id and never leaves the device. A
weak password is refused, repeated mistakes make you wait, and 24 words recover
everything if you forget the password. Three scanners and 32 attack tests watch
every change.

| | |
|:---:|:---:|
| ![Unlocking the vault](docs/screenshots/01-desbloqueio.png) | ![Weak password refused](docs/screenshots/11-senha-fraca.png) |
| **Unlock.** Nothing sits in plain text on disk. | **Weak password.** The meter explains why, and the button stays locked. |

How the keys fit together, what the server sees and how each attack is stopped:
**[Quark Notes security](docs/SEGURANCA.en.md)**.

## In four languages

| | |
|:---:|:---:|
| ![Choosing the language at sign-in](docs/screenshots/15-escolher-idioma.png) | ![The app in Simplified Chinese](docs/screenshots/16-app-em-chines.png) |
| **Portuguese, English, Spanish and Simplified Chinese**, switched without restarting. | **Your notes don't change.** Only the interface switches language. |

## Everything that already works

<details>
<summary><b>Full feature map</b></summary>

![Feature map](docs/diagrams/funcionalidades.png)

| Area | What already works |
|---|---|
| **Writing** | Quarkdown with a live preview, button-driven editor, a catalogue of the engine's 88 functions, folders with icon and colour, pinned notes, search by word and by meaning, trash and Quarkdown covers. |
| **Infinite canvas** | Shapes, arrows and text in Rust/WASM; undo that respects other devices; diagrams from a note or from Mermaid; requests in words that the canvas checks before applying. |
| **Local AI** | Ask your notes with citations, translation, the editor's Assistant, dictation and transcription with Whisper, structured summaries of papers. Optional cloud, with your key. |
| **Scientific** | Library per folder, encrypted PDFs in the vault, search inside the PDFs, CSL-JSON records, DOI from Crossref or OpenAlex with permission, optional GROBID, BibTeX and RIS. |
| **Tasks** | One-line quick entry in four languages, Inbox, Upcoming, projects as a list or a Kanban board, subtasks, repeats and a 30-day trash, all encrypted and synced. |
| **Today** | The day planner: drag a task onto the 15-minute grid to book its time, pull a block's edge to change its length and see in a bar whether the day still fits your planned hours; also by week. |
| **Pomodoro** | 25-minute focus and 5- and 15-minute breaks, with adjustable times; link a focus to a task and the time goes to it, against the estimate. The clock runs in the vault, so closing the window loses nothing. |
| **QR codes** | A link or a text becomes a QR code as you type, made on this computer; copy it as a picture or save it as PNG or SVG, with four levels of error correction. |
| **Reminders** | Choose when each task reminds you (at the time, minutes before, or days before at a set hour) and the notice comes from the system itself, even with the window minimized; so does the end of a focus. Works offline and can hide the task's text. |
| **Tasks in notes** | Every text note shows the tasks linked to it; `- [ ]` boxes become tasks in one click, without repeats, and so does the Assistant's Task list. In the Tasks tab, one click on the note's name next to a task opens the note it came from. |
| **Tables** | A table note with text, number, date, select and checkbox columns; sort and filter without touching what is stored, and two people can edit different cells at once without losing anything. |
| **Mind maps** | The central idea on the left and branches to the right; Tab adds a child, Enter a sibling, drag to rearrange, fold branches and turn the map into an outline in one click. |
| **Dashboards** | A page built from blocks on a 12-column grid: a note, recent notes, this week's tasks and counters, all kept current on their own and arranged from the keyboard too. |
| **Code notes** | Code snippets colored for 142 languages (Python, R, Julia, SQL, LaTeX and others first), with line numbers and "Copy code"; the app keeps and colors code, never runs it. In Mermaid, the diagram is drawn beside the text. |
| **Security** | SQLCipher vault, key hierarchy with Argon2id and HKDF, BIP39 recovery phrase, passwords wiped from memory. |
| **Sync** | Optional, over WebSocket, with devices linked by a phrase, revocation and history pruning. |
| **Sharing** | Per note, with roles, verified contacts and a key change when someone is removed. |

</details>

## Why not another app?

| App | Offline | End-to-end encrypted | Encrypted sharing | Canvas | Programmable document |
|---|:---:|:---:|:---:|:---:|:---:|
| **Quark Notes** | **Y** | **Y, by default** | **Y, per note and with roles** | **Y** | **Y (Quarkdown)** |
| Obsidian | Y | Optional (paid Sync) | ? | Y (Canvas) | P (plugins) |
| Notion | P | N | N | N | P (databases) |
| Logseq (DB) | Y | Optional | Y (beta) | Y | P (queries) |
| Anytype | Y | Y, by default | Y, the whole space | ? | P (types and blocks) |
| Standard Notes | Y | Y, by default | ? | N | N |

Y = yes · P = partial · N = no · ? = not confirmed. The table with 15 apps, the
sources and where the others are ahead: **[full comparison](docs/COMPARACAO.en.md)**.

## Where it is heading

![Maturity plan phases](docs/diagrams/plano-maturidade.png)

The [maturity plan](docs/PLANO-DE-MATURIDADE.md) (in Portuguese) has twenty-one
phases, each delivering something that works on its own. The next ones bring an
audit of the cryptography, AI models and agents (with a panel to turn on access
for outside agents through MCP and the CLI), a day planner, tools for master's
degrees, PhDs and papers (ABNT references, literature reviews and thesis
assembly) backlinks with a note graph, publishing notes on the web and, last, before
the deploy, local AI that also sees and hears, meeting recording and summaries on
the device, and security controls designed with HIPAA, ISO 27001, SOC 2 and GDPR
in mind. What changes in each version is in the
**[CHANGELOG](CHANGELOG.en.md)**.

## Start in four commands

With stable Rust (plus the `wasm32-unknown-unknown` target and `wasm-bindgen-cli`),
Node 22+ with pnpm and, on Linux, the WebKitGTK libraries:

```bash
pnpm install
./scripts/stage-engine.sh debug      # the Quarkdown engine, as a sidecar
./scripts/build-canvas.sh release    # the canvas, in WebAssembly
pnpm --filter @quark/desktop tauri dev
```

Want to see the app full of content, as in the screenshots? The demo vaults, the
sync server and the local AI are in **[How to run](docs/COMO-RODAR.en.md)**.

## Under the hood

| To learn about | Read |
|---|---|
| How the pieces fit together, from React to the relay | [Architecture](docs/ARQUITETURA.en.md) |
| Keys, threats, scanners and penetration testing | [Security](docs/SEGURANCA.en.md) |
| Building, running, testing and the no-regression gate | [How to run](docs/COMO-RODAR.en.md) |
| The comparison with 15 apps, with sources | [Comparison](docs/COMPARACAO.en.md) |
| The AI, voice and canvas ideas under study | [Next steps](docs/PROXIMOS-PASSOS.en.md) |
| What changed in each version, and why | [CHANGELOG](CHANGELOG.en.md) |

## Contributing

| File | What for |
|---|---|
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | Set up the environment, run the gate and open a pull request |
| [`SECURITY.md`](SECURITY.md) | Report a security flaw privately, without a public issue |
| [`SUPPORT.md`](SUPPORT.md) | Where to ask for help and what never to send (password, recovery phrase) |
| [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) | How we treat each other in issues and pull requests |

## Licenses

The whole repository is proprietary, **except** the `engine/` folder, which is a
separate program under GPL-3.0-only (see [`engine/LICENSE`](engine/LICENSE)). The
app uses the engine only as a separate process, sharing no code with it. The
original Quarkdown is by [iamgio/quarkdown](https://github.com/iamgio/quarkdown);
`qd-engine` is an independent rewrite in Rust. The license of each dependency and
of each downloaded model is in [`docs/LICENCAS.md`](docs/LICENCAS.md).

The meeting recorder and the global dictation shortcut on the way are inspired by
[Meetily](https://github.com/Zackriya-Solutions/meetily), by Zackriya Solutions,
and [OpenWhispr](https://github.com/OpenWhispr/openwhispr), both under the MIT
license. We use the ideas, not the code, and the credit is also in
[`docs/LICENCAS.md`](docs/LICENCAS.md).
