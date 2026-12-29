<div align="center">

<img src="docs/logo.webp" width="260" alt="Quark Notes logo: an open book under a black hole, surrounded by the symbols of medicine, artificial intelligence, science, physics, mathematics and neural networks">

# Quark Notes

**[Português](README.md) · English · [Español](README.es.md) · [简体中文](README.zh-CN.md)**

_Translated from the Portuguese README at v0.11.7. If the two differ, the Portuguese version is the reference._

### Write like a book, research like a lab, and share without handing over the key.

A notes app for people who write seriously: documents with a typographic preview,
an infinite canvas, the day's tasks, the whole literature review up to an ABNT
thesis, and an AI that runs on your own computer. Everything is encrypted on the
device. The server only carries sealed envelopes.

[![ci](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/ci.yml)
[![security](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/seguranca.yml/badge.svg?branch=main)](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/seguranca.yml)
[![version](https://img.shields.io/badge/version-v0.11.7-3949ab?style=flat-square)](CHANGELOG.en.md)
[![license](https://img.shields.io/badge/license-proprietary-555555?style=flat-square)](#licenses)
[![engine](https://img.shields.io/badge/engine-GPL--3.0-2e7d32?style=flat-square)](engine/LICENSE)

[![zero knowledge](https://img.shields.io/badge/zero-knowledge-c62828?style=flat-square&logo=letsencrypt&logoColor=white)](docs/SEGURANCA.en.md)
[![post-quantum](https://img.shields.io/badge/post--quantum-ML--KEM%20%C2%B7%20ML--DSA-6a1b9a?style=flat-square)](docs/SEGURANCA.en.md)
[![offline first](https://img.shields.io/badge/offline-first-00695c?style=flat-square)](#three-wishes-that-usually-fight)
[![local AI](https://img.shields.io/badge/AI-on%20device-ef6c00?style=flat-square)](#an-ai-that-never-leaves-your-computer)
[![platforms](https://img.shields.io/badge/Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-desktop-37474f?style=flat-square)](#requirements)
[![languages](https://img.shields.io/badge/languages-pt%20%C2%B7%20en%20%C2%B7%20es%20%C2%B7%20zh-1565c0?style=flat-square)](#in-four-languages)

[![Rust](https://img.shields.io/badge/Rust-000000?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Tauri 2](https://img.shields.io/badge/Tauri-2-24c8db?style=flat-square&logo=tauri&logoColor=white)](https://tauri.app)
[![React 19](https://img.shields.io/badge/React-19-087ea4?style=flat-square&logo=react&logoColor=white)](https://react.dev)
[![Material Web](https://img.shields.io/badge/Material_Web-6750a4?style=flat-square&logo=materialdesign&logoColor=white)](https://material-web.dev)
[![Loro CRDT](https://img.shields.io/badge/Loro-CRDT-ff7a00?style=flat-square)](https://loro.dev)
[![SQLCipher](https://img.shields.io/badge/SQLCipher-003b57?style=flat-square&logo=sqlite&logoColor=white)](https://www.zetetic.net/sqlcipher/)
[![WebAssembly](https://img.shields.io/badge/WebAssembly-654ff0?style=flat-square&logo=webassembly&logoColor=white)](https://webassembly.org)
[![llama.cpp](https://img.shields.io/badge/llama.cpp-local-333333?style=flat-square)](https://github.com/ggml-org/llama.cpp)
[![Typst](https://img.shields.io/badge/Typst-239dad?style=flat-square&logo=typst&logoColor=white)](https://typst.app)

[![Download for Windows](https://img.shields.io/badge/%E2%AC%87%20Windows-0067b8?style=for-the-badge)](https://github.com/Thedocwhocode/Quark-Notes/releases/download/v0.11.7/Quark-Notes_0.11.7_x64-setup.exe)
[![Download for Mac with an Apple chip](https://img.shields.io/badge/%E2%AC%87%20Mac%20%C2%B7%20Apple-333333?style=for-the-badge)](https://github.com/Thedocwhocode/Quark-Notes/releases/download/v0.11.7/Quark-Notes_0.11.7_aarch64.dmg)
[![Download for Mac with an Intel processor](https://img.shields.io/badge/%E2%AC%87%20Mac%20%C2%B7%20Intel-333333?style=for-the-badge)](https://github.com/Thedocwhocode/Quark-Notes/releases/download/v0.11.7/Quark-Notes_0.11.7_x64.dmg)
[![Download for Linux (Ubuntu and Debian)](https://img.shields.io/badge/%E2%AC%87%20Linux-2e7d32?style=for-the-badge)](https://github.com/Thedocwhocode/Quark-Notes/releases/download/v0.11.7/Quark-Notes_0.11.7_amd64.deb)

**[Download and install](#download-and-install) · [See the app](#write-documents-not-just-text) · [Research](#from-search-to-thesis-without-leaving-the-vault) · [Requirements](#requirements) · [Run from the code](#start-in-four-commands) · [Security](docs/SEGURANCA.en.md) · [What's new](CHANGELOG.en.md) · [How it was made](#how-we-built-it)**

![Editor with live preview](docs/screenshots/02-editor-e-previa.png)

</div>

---

## Download and install

No terminal and no programming needed: click the file for your computer, open what you
downloaded and follow the screen.

| Your computer | Click to download | Size |
|---|---|---|
| **Windows** 10 or 11 | **[Download for Windows](https://github.com/Thedocwhocode/Quark-Notes/releases/download/v0.11.7/Quark-Notes_0.11.7_x64-setup.exe)** (`.exe`) | 38 MB |
| **Mac with an Apple chip** (M1 or newer) | **[Download for Apple Mac](https://github.com/Thedocwhocode/Quark-Notes/releases/download/v0.11.7/Quark-Notes_0.11.7_aarch64.dmg)** (`.dmg`) | 64 MB |
| **Mac with an Intel processor** | **[Download for Intel Mac](https://github.com/Thedocwhocode/Quark-Notes/releases/download/v0.11.7/Quark-Notes_0.11.7_x64.dmg)** (`.dmg`) | 69 MB |
| **Linux**: Ubuntu or Debian | **[Download for Ubuntu and Debian](https://github.com/Thedocwhocode/Quark-Notes/releases/download/v0.11.7/Quark-Notes_0.11.7_amd64.deb)** (`.deb`) | 73 MB |
| **Linux**: other distributions | **[Download for other Linux](https://github.com/Thedocwhocode/Quark-Notes/releases/download/v0.11.7/Quark-Notes_0.11.7_amd64.AppImage)** (`.AppImage`) | 145 MB |

**Which Mac do I have?** Open the Apple menu, in the corner of the screen, and click *About
This Mac*. If it says "Chip: Apple", it is the first one; if it says "Intel", the second.

**The system will be wary the first time, and that is expected.** The project does not have
the paid certificates from Microsoft and Apple yet, so the computer says it does not know
the maker. It is like a doorman asking you to confirm a new visitor. Go on only if you
downloaded from this page.

<details>
<summary><b>Windows, step by step</b></summary>

1. Open the `.exe` file you downloaded. If the browser asks, choose *Keep*.
2. On the blue screen "Windows protected your PC", click *More info* and then *Run anyway*.
3. Follow the installer and open Quark Notes from the Start menu.

On Windows, questions to your notes, summaries and translation with the local AI do not work
yet. Everything else does.

</details>

<details>
<summary><b>Mac, step by step</b></summary>

1. Open the `.dmg` file and drag Quark Notes to the *Applications* folder.
2. Try to open the app once. macOS will refuse.
3. Go to *System Settings > Privacy & Security* and click *Open Anyway*.

</details>

<details>
<summary><b>Linux, step by step</b></summary>

- **Ubuntu or Debian (`.deb`):** double-click the file, click *Install* and type your
  password. If nothing opens, use the file for other distributions.
- **Other distributions (`.AppImage`):** right-click the file, open *Properties*, mark it as
  allowed to run and double-click it.

</details>

**It is free**, for personal use, study or work. What you may and may not do is in the
[license](LICENSE).

**The first time you open it**, you create a password and the app shows 24 words. Write them
on paper and keep them safe: if you forget the password, only they open your vault.

## Three wishes that usually fight

Notes apps usually make you pick two of three: **beautiful writing** (Notion,
Bear), **real privacy** (Standard Notes, Notesnook) and **working offline**
(Obsidian, Logseq). Quark Notes keeps all three.

Think of a padlocked notebook you carry everywhere. It works with no signal.
When someone needs to read a page, you hand that person the key to that page,
and the courier who carries the notebook from one device to another never sees
what is written.

| 📴 Offline first | 🔐 Zero knowledge | 🎓 Built for research | 🧠 AI on your device |
|:---:|:---:|:---:|:---:|
| The vault lives on your computer. The cloud is optional. | The server stores and relays encrypted blobs without ever holding a key. | From PRISMA screening to an ABNT thesis, with citations checked. | Questions, summaries, dictation and meetings run here, sending text to no one. |

![Feature map](docs/diagrams/funcionalidades.png)

## Write documents, not just text

The editor speaks [Quarkdown](https://github.com/iamgio/quarkdown): the Markdown
you already know, plus functions to build a real document. The toolbar buttons
write the syntax for you, and the preview shows the finished page as you type.
Comments pinned to the words and suggested changes, with accept and reject, let
two people review the same text.

| | |
|:---:|:---:|
| ![Typographic preview](docs/screenshots/03-previa.png) | ![Note cover gallery](docs/screenshots/24-galeria-de-capas.png) |
| **Preview.** Boxes, columns, a table, a formula and a loop, drawn by the Quarkdown engine. | **Covers.** Each template already shows the note's own data; the chosen one becomes the list thumbnail. |

<details>
<summary><b>Make your own cover template</b></summary>

![Cover template editor with preview](docs/screenshots/25-editor-de-modelo.png)

Write the cover in Quarkdown and see the live preview with this note's data. A
long title shrinks until it fits and, if it still doesn't, is cut at the lines
that fit, without hiding the authors or the date.

</details>

## Each idea in the shape it needs

Not everything is a paragraph. A note can be a table, a mind map, a dashboard, a
piece of code or an infinite canvas, and each one is encrypted and synced like the
others. Two people edit at the same time without stepping on each other.

| | |
|:---:|:---:|
| ![Table note](docs/screenshots/31-tabela.png) | ![Mind map](docs/screenshots/32-mapa-mental.png) |
| **Table.** Text, number, date, select and checkbox columns; sorting and filtering never touch what is stored. | **Mind map.** Tab makes a child, Enter a sibling; drag to rearrange and turn it into an outline in one click. |
| ![Dashboard with blocks](docs/screenshots/33-painel.png) | ![Mermaid diagram beside the code](docs/screenshots/34-mermaid.png) |
| **Dashboard.** Blocks on a 12-column grid: a note, recent notes, the week's tasks and counters. | **Code and Mermaid.** Colors for 142 languages; in Mermaid, the diagram is drawn beside the text. |

<details>
<summary><b>The infinite canvas</b></summary>

| | |
|:---:|:---:|
| ![Infinite canvas](docs/screenshots/04-quadro-branco.png) | ![Arranging the canvas in words](docs/screenshots/20-organizar-quadro.png) |
| **Canvas.** Shapes, arrows, text and notes as cards, in Rust compiled to WebAssembly. | **Arrange.** Say in your own words what to link, align or add; Ctrl+Z undoes it. |
| ![Pasting a Mermaid flowchart](docs/screenshots/18-colar-mermaid.png) | ![The diagram on the canvas](docs/screenshots/19-diagrama-no-quadro.png) |
| **Diagram.** Paste a Mermaid flowchart, or ask for one from a note. | **Result.** It becomes shapes you edit like the others. |

</details>

## Link your ideas

Type `[[` and pick a note: the link is born there, and the target note gets the
list of who points to it. The graph shows the whole network, with filters by
folder, kind and date, and suggests similar notes that don't know each other yet.
When you want to show the result, export the notes as a static website that opens
in any browser.

![Note graph](docs/screenshots/35-grafo.png)

## Your day, in the same vault

A full planner, encrypted like the notes and needing no internet.

| | |
|:---:|:---:|
| ![Tasks on a Kanban board](docs/screenshots/26-tarefas-quadro.png) | ![The day's agenda](docs/screenshots/27-hoje.png) |
| **Tasks.** One-line quick entry in four languages ("Send the summary friday #Thesis p2"), projects as a list or Kanban, subtasks and repeats. | **Today.** Drag a task onto the 15-minute grid and see whether the day still fits the planned hours. |
| ![Pomodoro](docs/screenshots/28-pomodoro.png) | ![Note tasks](docs/screenshots/30-tarefas-da-nota.png) |
| **Pomodoro.** Focus tied to a task, against its estimate; closing the window doesn't lose the count. | **Note tasks.** `- [ ]` boxes become tasks in one click, and each task opens the note it came from. |

<details>
<summary><b>Reminders and QR codes</b></summary>

![QR code](docs/screenshots/29-qr-code.png)

**Reminders** arrive through the system itself, even with the window minimized or
the vault locked (then without saying which task). **QR codes** from a link or
text, made on this computer, as PNG or SVG.

</details>

## From search to thesis, without leaving the vault

For people who live on papers: each step of the literature review has its own
tool, and what comes out of one goes into the next.

![From search to thesis](docs/diagrams/pesquisa.png)

| | |
|:---:|:---:|
| ![Systematic review screening](docs/screenshots/38-triagem.png) | ![PRISMA 2020 diagram](docs/screenshots/39-prisma.png) |
| **Screening.** Imports searches (RIS, BibTeX, CSL-JSON), removes duplicates and decides on title, abstract and full text, with the abstract written under the title; two blind reviewers, with Cohen's kappa. | **PRISMA 2020.** The diagram draws itself with counts that add up; export as SVG and CSV. |
| ![PDF reader with a highlight](docs/screenshots/36-leitor-pdf.png) | ![Extraction matrix](docs/screenshots/37-matriz.png) |
| **PDF reader.** The PDF stays encrypted in the vault; a highlight becomes a note or a review card, and Ctrl+F (⌘F on a Mac) searches the whole file. | **Extraction matrix.** One row per paper, one column per variable, each answer with its page and passage; the local AI can suggest. |
| ![Spaced review](docs/screenshots/40-revisao.png) | ![Manuscript in chapters](docs/screenshots/41-manuscrito.png) |
| **Spaced review.** A highlight comes back at the right time, on the FSRS schedule, and the card asks before it shows the passage. | **Manuscript.** The thesis in chapters, with word goals, versions to compare and output as an ABNT PDF (Typst) and DOCX. |

![Check references](docs/screenshots/42-conferir-referencias.png)

**Check references** finds citations with no reference, references never cited and
retracted papers (from the Retraction Watch database, downloaded only with your
permission). Cite by typing `@doi:` or `@pmid:`, bring in your Zotero library and
build the list in ABNT style. The day of each search goes in the way you write it, in
your language's order or as 2026-12-24, and the app repeats it in words so you can check.

<details>
<summary><b>The paper library</b></summary>

| | |
|:---:|:---:|
| ![Paper library of a folder](docs/screenshots/22-biblioteca.png) | ![Paper record open beside the text](docs/screenshots/23-ficha-do-artigo.png) |
| **Library.** The papers in a table, filtered by text, study type and year. | **Record.** Title, authors, journal, DOI and study type, read from the PDF or from the internet, with your permission. |

</details>

## An AI that never leaves your computer

All AI is optional and runs on this computer: llama.cpp with Gemma 4 or Qwen3,
Whisper for voice and EmbeddingGemma 2 for search by meaning. Models are
downloaded once and checked by SHA-256. The cloud only comes in if you switch it
on, with your own key.

> **On Windows**, the language model server (Gemma 4 or Qwen3) does not run yet:
> questions, summaries and translation need Linux or macOS, or the cloud with your
> own key. Meeting summaries, which never go to the cloud, need Linux or macOS.
> Dictation, meeting transcripts and search by meaning (with e5-small) work on
> Windows too.

- **Ask your notes.** The answer comes with citations that open the source note. "Remember that…" keeps a memory in the vault for the next conversations.
- **Search by meaning.** "Hypertension" finds the note that says "high blood pressure", and "survival curve" finds the figure inside the PDF.
- **Assistant and translation.** Summarizes, lists tasks, writes a passage or translates the note, always in a copy you choose where to place.
- **Dictation from anywhere.** A shortcut records, Whisper writes, and the text becomes a note or goes to the clipboard.
- **Meetings.** Microphone and system sound on separate channels, live transcript, numbered voices and a summary with decisions and tasks.

![The meeting never leaves your computer](docs/diagrams/reuniao.png)

| | |
|:---:|:---:|
| ![Voice window](docs/screenshots/43-voz.png) | ![Meeting window](docs/screenshots/44-reuniao.png) |
| **Voice.** Models, the global shortcut and the voice separator (28 MB), all downloaded and deleted here. | **Meeting.** Consent before recording, a notice fixed on screen and the sound erased on the deadline you choose. |

<details>
<summary><b>Assistant and translation</b></summary>

| | |
|:---:|:---:|
| ![Text assistant in the note](docs/screenshots/21-assistente.png) | ![Translate note window](docs/screenshots/17-traduzir-nota.png) |
| **Assistant.** Summarize, task list or write a passage. | **Translate.** The original stays as it is; the translation goes into the same folder. |

</details>

## Share without handing over the vault's key

Each note has its own key. Sharing means handing over a copy of it, sealed for the
other person. Removing someone changes the key, and whoever left reads nothing that
comes after.

Sharing and linking a second device go through a sync server. There is no public one yet:
anyone who wants this part runs their own, following the
[step by step](docs/COMO-RODAR.en.md). Everything else in the app works without it.

| | |
|:---:|:---:|
| ![Sharing a note](docs/screenshots/05-compartilhar.png) | ![Note in read-only mode](docs/screenshots/10-somente-leitura.png) |
| **Roles.** Each person joins as a reader or an editor, with a name only you see. | **Read-only.** The lock is not just visual: the core refuses the edit and the server refuses the write. |

<details>
<summary><b>Contacts, invites, sync and devices</b></summary>

| | |
|:---:|:---:|
| ![Verified contacts](docs/screenshots/07-contatos.png) | ![Invite received](docs/screenshots/09-convite.png) |
| **Contacts.** Fingerprints checked in person (trust on first use, TOFU). | **Invite.** The recipient sees who sent it and whether that person is already known. |
| ![Sync](docs/screenshots/06-sincronizacao.png) | ![Linked devices](docs/screenshots/08-aparelhos.png) |
| **Sync.** Turn it on and off whenever you like. | **Devices.** The account's list, with revocation of a lost device. |

</details>

## A vault that defends itself

The password opens the vault with Argon2id and never leaves the device; 24 words
recover everything if it is forgotten. Invites use a hybrid envelope (X25519 with
ML-KEM-1024) and a double signature (Ed25519 with ML-DSA-87), so that a quantum
computer of the future cannot open what travels today.

| | |
|:---:|:---:|
| ![Locked sensitive note](docs/screenshots/45-nota-sensivel.png) | ![Access diary](docs/screenshots/46-diario-de-acesso.png) |
| **Sensitive notes.** A locked drawer inside the vault: the clinical case asks for the password again, stays out of search and previews, and never goes to the cloud AI. | **Access diary.** Each opening, export or share of a sensitive note becomes a line, and the diary shows whether any was tampered with. |

![What the server sees of this note](docs/screenshots/47-playground.png)

**What the server sees.** A playground shows, side by side, the note and the
sealed envelope that actually travels.

- **Idle lock**: the vault closes by itself after the time you choose, and the keys leave memory.
- **Export everything and delete the account**: all notes in a folder, in open formats, and the account deleted in the app and on the server, with a receipt.
- **Retention deadlines**: a meeting's sound and transcript erase themselves on the chosen day; if the vault is locked that day, the next time it is opened.
- **PDFs in a separate process** and images redrawn without metadata, to keep a malicious file away from the vault. On Linux the system also locks that process down (seccomp and, on kernels that have it, Landlock); on macOS it has file and processor limits, and on Windows that lock is still missing.
- **Keys changed when you need it**: 24 new words if you think the old ones leaked, and "Forget earlier versions" to clean a note's history.
- **The computer's own antivirus**: if ClamAV or Microsoft Defender is there, the app can ask it before saving a copy of an attachment. Defender may send the file to Microsoft, depending on how Windows is set up, and in that case the app asks you first.

Controls designed with HIPAA, ISO 27001, SOC 2 and GDPR/LGPD in mind are mapped in
**[Compliance](docs/CONFORMIDADE.md)** (in Portuguese); this is not a
certification. How the keys fit together and how each attack is stopped:
**[Quark Notes security](docs/SEGURANCA.en.md)**.

<details>
<summary><b>Unlocking and weak passwords</b></summary>

| | |
|:---:|:---:|
| ![Vault unlock](docs/screenshots/01-desbloqueio.png) | ![Weak password refused](docs/screenshots/11-senha-fraca.png) |
| **Unlock.** Nothing is left in plain text on disk. | **Weak password.** The meter explains why, and the button stays locked. |

</details>

## In four languages

| | |
|:---:|:---:|
| ![Choosing the language at the start](docs/screenshots/15-escolher-idioma.png) | ![The app in Simplified Chinese](docs/screenshots/16-app-em-chines.png) |
| **Portuguese, English, Spanish and Simplified Chinese**, switched without restarting. | **Notes don't change.** Only the interface switches language. |

## Requirements

The first time the AI is opened, the app measures the memory and the processor's cores
and suggests the model that fits, like a car that switches to eco mode by itself.
Without AI, it runs on any recent computer.

| System | Version |
|---|---|
| **Windows** | 10 or 11, 64-bit (WebView2 ships with the system) |
| **macOS** | 11 or newer, Intel or Apple Silicon; system sound in meetings needs macOS 14.6+ |
| **Linux** | x64 with WebKitGTK 4.1 (Ubuntu 22.04+, Fedora 38+); sound through PulseAudio or PipeWire |

| To use | Memory | Extra disk |
|---|---|---|
| Notes, vault, tasks and Sync | 4 GB | ~150 MB |
| Search by meaning (EmbeddingGemma 2 or e5-small) | 4 to 8 GB | 0.3 to 0.5 GB, plus 0.55 GB to find images |
| Dictation and meetings (Whisper) | 4 GB | 61 to 575 MB, plus 28 MB to tell voices apart |
| Light AI · Gemma 4 E2B (Linux and macOS) | 8 GB | ~2.8 GB |
| Default AI · Gemma 4 E4B (Linux and macOS) | 16 GB | ~4.6 GB |

On a computer with an Intel or AMD processor, the language model needs the AVX2
instructions, present in Intel chips since 2013 and AMD chips since 2015; if they are
missing, the app says so. The installer uses the graphics card on macOS (Metal) and only
the processor on Linux. To use Vulkan or CUDA, compile the model server as the
[contributing guide](CONTRIBUTING.md#ia-local-em-modo-de-desenvolvimento) (in Portuguese)
explains. The full table, with Qwen3 and speed estimates, is in the
[maturity plan](docs/PLANO-DE-MATURIDADE.md#requisitos-para-rodar) (in Portuguese).

## Updates and opening

**Signed updates.** The app looks for a new version at most every 12 hours and shows a
card in the corner of the screen. You click to download and click again to restart. It is
like a sealed medicine box: the package only opens if the seal is Quark Notes' own and the
batch is the one announced. The notice can be turned off in **Security > App version**.

How each version comes out and is signed is in
**[Publishing a version](docs/PUBLICAR-VERSAO.md)** (in Portuguese).

**The opening.** When the app opens, a black hole lights up and a magic book releases six
symbols: medicine, artificial intelligence, science, physics, mathematics and neural
networks. The password field is already waiting behind it, and the first key or click ends
the scene. It does not play if your system asks for less motion.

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

The [maturity plan](docs/PLANO-DE-MATURIDADE.md) (in Portuguese) split the work into phases,
each delivering something that works on its own. What is already in the app:

| Area | What you can already do |
|---|---|
| **Write** | Documents with a preview, whiteboard, table, mind map, dashboard and code; comments, suggestions and links between notes. |
| **Research** | From PRISMA screening and the extraction matrix to the ABNT thesis, in PDF and Word. |
| **Organize the day** | Tasks, schedule, pomodoro and QR code. |
| **Use AI on the device** | Questions with citations, summaries, translation, dictation and meetings (the local language model does not run on Windows yet). |
| **Protect and share** | An encrypted vault and sharing by note, with roles. Sharing needs a sync server, which today each person runs on their own. |
| **Take it out** | A folder of notes becomes a site, with no server. |

**Now it is the testers' turn.** The app stays closed and goes first to a small group of
guests; what they tell us decides what comes next. The ideas set aside are in
**[Next steps](docs/PROXIMOS-PASSOS.en.md)**, and what changes in each version is in the
**[CHANGELOG](CHANGELOG.en.md)**.

## Start in four commands

With stable Rust (plus the `wasm32-unknown-unknown` target and `wasm-bindgen-cli`),
Node 22+ with pnpm 10 and, on Linux, the WebKitGTK libraries:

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
| Keys, threats, scanners and penetration testing | [Security](docs/SEGURANCA.en.md) · [Threat model](docs/MODELO-DE-AMEACAS.md) (pt) |
| The HIPAA, ISO 27001, SOC 2 and GDPR/LGPD controls | [Compliance](docs/CONFORMIDADE.md) (pt) |
| Building, running, testing and the no-regression gate | [How to run](docs/COMO-RODAR.en.md) |
| Dates, repeats and the tasks' quick entry | [Planner](docs/PLANEJADOR.md) (pt) |
| The comparison with 15 apps, with sources | [Comparison](docs/COMPARACAO.en.md) |
| How an installer comes out and how it is signed | [Publishing a version](docs/PUBLICAR-VERSAO.md) (pt) |
| What changed in each version, and why | [CHANGELOG](CHANGELOG.en.md) |
| The project's path, decision by decision | [History](docs/HISTORIA.en.md) |

## Contributing

| File | What for |
|---|---|
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | Set up the environment, run the gate and open a pull request |
| [`SECURITY.md`](SECURITY.md) | Report a security flaw privately, without a public issue |
| [`SUPPORT.md`](SUPPORT.md) | Where to ask for help and what never to send (password, recovery phrase) |
| [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) | How we treat each other in issues and pull requests |

## Licenses

**Using it is free**, for study and work too; selling it, redistributing it or reusing the code
is not allowed. The full text is in the **[license](LICENSE)**.

The whole repository is proprietary, **except** the `engine/` folder, which is a
separate program under GPL-3.0-only (see [`engine/LICENSE`](engine/LICENSE)). The
app uses the engine only as a separate process, sharing no code with it. The
original Quarkdown is by [iamgio/quarkdown](https://github.com/iamgio/quarkdown);
`qd-engine` is an independent rewrite in Rust. The license of each dependency and
of each downloaded model is in [`docs/LICENCAS.md`](docs/LICENCAS.md).

The meeting recorder and the global dictation shortcut are inspired by
[Meetily](https://github.com/Zackriya-Solutions/meetily), by Zackriya Solutions,
and [OpenWhispr](https://github.com/OpenWhispr/openwhispr), both under the MIT
license. We use the ideas, not the code. The voice separator uses the CAM++ model
from 3D-Speaker, distributed by [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx),
both under Apache-2.0. The credits are also in [`docs/LICENCAS.md`](docs/LICENCAS.md).

## How we built it

Quark Notes was written by one person and one AI (Claude Code), in conversation. It is
like a building site with an owner and a master builder: the owner says what the house
needs and approves each stage; the builder proposes, builds and shows that the wall is
straight. Between v0.1, on November 30, 2026, and v0.11.7, on December 26, 2026, the
[Portuguese CHANGELOG](CHANGELOG.md) records 173 versions.

### The path and the decisions

| When | What came in | The problem | What was decided, and why |
|---|---|---|---|
| Nov 30 · v0.1 | Encrypted vault, document engine, canvas, sync | The engine is GPL and the app is not | The engine runs as a separate process and talks through messages, sharing no code |
| Nov 30 · v0.2 | Roles, key change, revocation | Whoever left a note kept reading what came next | Removing someone now changes the note's key |
| Nov 30 · v0.2.8 | The maturity plan | A lot to do, in no order | Phases that each deliver something that works on its own |
| Nov 30 and Dec 1 · v0.3 to v0.5 | Search by meaning, voice, questions to the notes, memory | The plan called for C extensions inside the database | A model in pure Rust and an ordinary table, because the project forbids `unsafe` code; the app searches first and the model answers after, with citations |
| Dec 1 and 2 · v0.6 to v0.8 | Four languages, assistant, diagrams | A small model makes mistakes | The model proposes, the core checks and one Ctrl+Z undoes it; the cloud only with the person's own key |
| Dec 2 · v0.9.0 to v0.9.16 | Scientific library | A PDF may carry another paper's data | Every piece of data says where it came from, and the internet only with permission |
| Dec 3 to 6 · v0.9.18 to v0.9.57 | Encryption audit | Rules enforced only by the server | A threat model before the code: signed edits, post-quantum keys, deleting for real |
| Dec 6 and 7 · v0.9.58 to v0.9.67 | Defense against files | A PDF can attack whoever reads it | The server never interprets files; the device reads PDFs in a separate process |
| Dec 7 to 11 · v0.9.68 to v0.9.79 | Tasks, table, mind map, dashboard, code | The inspiration for the tasks is AGPL | Clean room: first the [specification](docs/PLANEJADOR.md) (in Portuguese), then the code, copying nothing |
| Dec 11 to 14 · v0.9.82 to v0.9.98 | ABNT, PDF reader, PRISMA, thesis | The ready-made ABNT style followed the 2002 standard | Our own style, and Typst to lay out the thesis pages |
| Dec 14 and 15 · v0.9.99 to v0.10.5 | Links, graph, website | A link can give away the title of a secret note | The link stores only the note's code; publishing starts with exporting a website, for free |
| Dec 15 to 22 · v0.10.6 to v0.10.31 | Gemma 4, meetings, sensitive notes | Which model should be the default? | Measure: 50 questions on three models, on the same machine, and the result decides |
| Dec 22 to 26 · v0.10.32 to v0.11.7 | End-to-end test, brand, installers | Host the server now or not | No VPS for now: the app runs on each person's computer, with an installer and signed updates |

### Who did what

| The person | The AI | The machines |
|---|---|---|
| Says what the app needs, and in what order | Researches the options and writes the plan | The gate runs formatting, tests and licenses on every change |
| Chooses when there is more than one way | Writes the code, the tests and these texts | Three scanners look for secrets, dangerous code and vulnerable dependencies |
| Approves each new dependency | Audits its own work and records what it found | An automatic reviewer (CodeRabbit) comments on the pull requests |
| Authorizes what enters `main`, and publishes | Fixes, with a test that fails without the fix | A fuzzer tries broken inputs, every week and on every change |

The rule that holds it all up is the test rule: a fix only counts if there is a test that
fails when the fix is undone. Without that, "fixed" would only be the word of whoever fixed it.

### Mistakes that taught us

- **Passing the test is not the same as working in the app.** The Mermaid diagram showed up in the tests and failed in the installed app (v0.10.32). Later, using the app from end to end found what the tests did not see: the list froze for 15.8 seconds with 2,000 papers, and "1.500", which is one thousand five hundred in Portuguese, became 1.5 in a table (v0.10.34).
- **Measuring finds defects too.** When we compared models, all three got the same two questions wrong. The fault was in the search, not in them (v0.10.6).
- **The obvious may belong to someone else.** The DOI printed in a PDF could be that of a cited paper, and the app refused the file as a duplicate. Now only the DOI in the PDF's own data counts (v0.9.5).
- **Promises get checked.** "Delete forever" still left encrypted copies on the server. The audit found it, and v0.9.45 started deleting them there too.

The long version, with the options that were left out, is in **[The story of Quark
Notes](docs/HISTORIA.en.md)**.
