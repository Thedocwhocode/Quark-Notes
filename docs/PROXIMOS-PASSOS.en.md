# Quark Notes next steps

Back to the [README](../README.en.md)


The full path is in the [maturity plan](PLANO-DE-MATURIDADE.md) (in Portuguese), in
twenty-one phases (0 to 20) that each deliver something that works on its own. This page sums
up what is already built and what was left for later. How we got here is in the
[history](HISTORIA.en.md).

![Maturity plan phases](diagrams/plano-maturidade.png)

The rule for the AI is still the same: **everything runs on the device, and the cloud only
comes in if you turn it on**.

![AI layer](diagrams/camada-ia.png)

The agent is treated as **one more collaborator**. Just as Bia and Caio edit the same note
without stepping on each other's toes, what it writes goes in through Loro, can be undone with
Ctrl+Z and syncs encrypted like any other edit.

### What is already in the app

| Idea | Where it landed |
|---|---|
| Questions to the notes, with citations, and memories | v0.4.0 and v0.5.0 |
| Summary, task list, translation, diagrams and actions on the canvas | v0.6 and v0.7 |
| Search by meaning in text, attached images and PDF figures | v0.3.0, v0.10.8 to v0.10.11 |
| ABNT references and import from the Zotero on this computer | v0.9.82 and v0.9.83 |
| PDF reader with highlights and spaced review | v0.9.87 to v0.9.92 |
| Extraction matrix, blind screening, and the thesis in PDF and Word | v0.9.86 to v0.9.96 |
| Comments and suggestions pinned to the words | v0.9.97 and v0.9.98 |
| Links, backlinks and graph | v0.9.99 to v0.10.4 |
| Exporting the notes as a website | v0.10.5 |
| Dictation from anywhere, and meetings recorded, transcribed and summarized | v0.10.12 onward |
| Installers and signed updates | v0.11.0 (first public version: v0.11.7) |

### Set aside until after the test

The app goes first to a small group of guests. Nothing on this list is under way: what they
tell us decides what comes in and in which order.

**For outside agents and models (phase 11)**

- An **MCP** server and a **CLI** (`qn`) so agents can use the vault, with a panel that creates tokens per folder and with an expiry date. Everything off at first.
- The **AI of your choice with your own key** (BYOK): OpenAI, Gemini or any compatible address. Today the optional cloud talks only to Anthropic.
- MCP through the cloud only comes in if there is a design in which the server still reads nothing.

**For writing and organizing (phase 11)**

- Folder views as cards, table, kanban and calendar; tags and relations between notes.
- A template gallery, a reading mode and a command palette.
- AI to improve, shorten or continue a text, always as a suggestion.

**For voice and search**

- Asking the notes by speaking, and polishing a dictation with the model.
- "Ask your notes" does not read images yet, only text.
- A screen to choose citation styles other than ABNT, and Zotero's cloud library.

**For distribution**

- The first published version and the paid certificates from Microsoft and Apple.
- The language model on Windows and the lock on the PDF reader on Windows and macOS.
- Paused since December 24, 2026: the sync server on the VPS, the opening gate and the link shortener.
- Publishing a note by link, in a paid cloud version (phase 19).

**Ideas with no phase yet**

| Idea | Why it matters |
|---|---|
| A version timeline for any note | Recover what was deleted; today only the manuscript has a list of versions to go back to |
| Mobile app and capture from the browser | Save an idea away from the computer |
