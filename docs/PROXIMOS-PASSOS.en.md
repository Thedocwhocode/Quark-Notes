# Quark Notes next steps

Back to the [README](../README.en.md)


The full path until the app is mature enough to be opened up is in the
[maturity plan](PLANO-DE-MATURIDADE.md), in twenty-one phases (0 to 20) that each
deliver something that works on its own. One of them, phase 9, brings the **Scientific** tab: an
article library where the local AI fills in the metadata and a structured summary
(PICOT or another suitable framework), with folders customized by icons and colors
and covers made in Quarkdown.

![Maturity plan phases](diagrams/plano-maturidade.png)

The next frontier is an **AI layer that respects zero knowledge**: the
default is to run everything on the device, and the cloud only comes in if you turn it on.

![Planned AI layer](diagrams/camada-ia.png)

The central idea is to treat the agent as **one more CRDT collaborator**. Just
as Bia and Caio edit the same note without stepping on each other's toes, the agent writes
through Loro: every change goes into the history, can be undone with Ctrl+Z and
syncs encrypted like any other edit.

### 1. Agents with Rig

- **[`rig`](https://github.com/0xPlaygrounds/rig) 0.47** as the orchestrator: agents with typed tools, streaming and more than 20 providers, among them **Ollama** and **llama.cpp** for local models. The optional cloud (Anthropic, with the person's own key) talks to the API directly, through the same HTTP client as the downloads.
- The agent's tools are Rust functions from the core itself (read a note, insert a passage, create an element on the canvas, search), not free access to the disk.
- An **MCP** server (`rig-rmcp`, on top of `rmcp`) so that external agents can use the vault, always with the permission of whoever has the vault open.
- Planned (phase 11): in Settings, turn on the local CLI or cloud MCP for agents, and pick the AI you prefer with your own key (BYOK): Anthropic, OpenAI, Gemini or any OpenAI-compatible endpoint. Everything starts off, and the key is stored encrypted only on the device and sent only to the chosen provider.
- Noted caution: Rig is still pre-1.0 and breaks its API between versions, so it sits behind a trait of our own.
- Done in v0.4.0: Rig's llama.cpp provider answers the questions to your notes, behind the `Llm` trait of the `qn-ask` crate. The agent with tools is still to come.

### 2. Smart writing by voice

Local dictation and audio transcription have been in the app since v0.3.1. What is left is connecting voice to the questions of phase 4 and to the polishing step.

- Local transcription with **[`whisper-rs`](https://github.com/tazz4843/whisper-rs)** (whisper.cpp). The `small` model takes about 466 MiB and covers Brazilian Portuguese well.
- A lighter alternative with **Parakeet TDT 0.6B v3** via `parakeet-rs` or `transcribe-rs`. Caveat: it was trained on European Portuguese, so the Brazilian accent needs to be measured before it becomes the default.
- The flow is "dictate, transcribe, polish": the raw text goes into the note and the agent proposes the revised version as a suggestion that you accept or reject.

### 3. Chart-making agent on the canvas

- The model does not draw pixels or HTML. It emits **typed actions** (create shape, connect, align, group) that `qn-canvas` validates before applying, in the same spirit as tldraw's agent starter kit.
- For diagrams, the model can emit Mermaid, which is converted into editable elements, as in Excalidraw's "text to diagram", with a repair loop when the syntax fails.
- A snapshot of the visible area goes in only as context, and the source of truth is the JSON of the shapes.

### 4. Semantic search and citations

- Local embeddings with **[`fastembed`](https://github.com/Anush008/fastembed-rs) 7.8** and multilingual models (multilingual-e5, bge-m3), with the index stored inside the encrypted vault.
- Citations with **[`hayagriva`](https://github.com/typst/hayagriva)**: ABNT reference list done in v0.9.82; a screen to pick other CSL styles is still missing. Zotero import through the local API done in v0.9.83; the Web API (Zotero's cloud library) comes later.

### Other features the research suggests

| Feature | Why it matters | Fit in the architecture |
|---|---|---|
| Backlinks and graph | Foundation for people who organize knowledge | Local index derived from the CRDT (phase 18) |
| Version timeline | Recover what was deleted | Loro already stores the history |
| Threaded comments | Review between editor and viewer | Comments as another CRDT document of the note |
| Encrypted attachments and PDF annotation | Scientific reading | Key per file, like the notes |
| Flashcards with spaced repetition | Studying (for example, medicine) | Cards generated from the notes |
| Web publishing | Show a note to someone who does not use the app | Export HTML from the engine and publish by link (phase 19, evaluation first) |
| Meetings and AI that sees and hears | Record, transcribe and summarize meetings and search figures and audio | Local Gemma 4 and EmbeddingGemma 2, Whisper with speaker separation and controls for HIPAA, ISO 27001, SOC 2 and GDPR (phase 20, inspired by Meetily) |
| Mobile app and web clipper | Capture on the phone and in the browser | Tauri 2 already supports mobile |
| Markdown mirror and paginated PDF | Not locking anyone into a closed format | Export through the engine |
