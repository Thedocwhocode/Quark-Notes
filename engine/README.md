# qd-engine

A Rust implementation of the [Quarkdown](https://quarkdown.com) typesetting
language: Markdown plus function calls (`.box {Note}`, `.sum {1} {2}`,
`.numbering`, `.tableofcontents`, ...) rendered to HTML and `@page` CSS.

**License: GPL-3.0-only** (see `LICENSE`). This directory is a separate Cargo
workspace and shares no code with the rest of the repository. Quark Notes runs
it as a **separate process** and talks to it only through the JSON-lines
protocol in [`protocol/ipc.schema.json`](protocol/ipc.schema.json).

## Pipeline

```
source ──parse──▶ AST ──evaluate──▶ nodes ──resolve──▶ numbered nodes ──render──▶ HTML + CSS
         block.rs        eval.rs              resolve.rs                render.rs
         inline.rs       stdlib/*
```

* The engine never reads the file system: `.include` and `.bibliography`
  receive their files in the request.
* Output is safe to show in a webview: text is escaped, raw HTML is shown as
  text, links are filtered (`javascript:` and friends are dropped), and CSS
  values from functions are restricted to a small character set.
* Evaluation is bounded (call depth, total calls, loop iterations), so a
  document cannot hang the engine.

## Differences from Quarkdown

* Indented code blocks are not supported (indentation passes function bodies).
* The standard library is a subset; `{"op":"functions"}` lists what exists.
* Themes are not bundled: the host app provides the CSS for
  `.qd-theme-*`/`.qd-layout-*` classes.

## Usage

```bash
cargo run -q -- <<< '{"id":1,"v":1,"op":"render","source":"# Hi\n\n.sum {1} {2}"}'
```

## Tests

```bash
cargo test                      # unit, golden and IPC tests
UPDATE_GOLDEN=1 cargo test      # accept new golden output after reviewing the diff
```
