# How to run Quark Notes

Back to the [README](../README.en.md)

This guide runs the app from the code. The installers for Windows, macOS and Linux exist,
but have not been published yet; see [Publishing a version](PUBLICAR-VERSAO.md) (in
Portuguese).

**Prerequisites:** stable Rust (with the `wasm32-unknown-unknown` target and
`wasm-bindgen-cli` at the same version as the crate), Node 22+ with pnpm, and the WebKitGTK
libraries for Tauri on Linux.

```bash
pnpm install
./scripts/stage-engine.sh debug      # builds the engine and places it as a sidecar
./scripts/build-canvas.sh release    # builds the canvas to WebAssembly
pnpm --filter @quark/desktop tauri dev
```

**Ask your notes** needs llama-server next to the app. It is built from llama.cpp's source at a pinned commit (needs CMake and Ninja); the full installer bundles it with the extra configuration:

```bash
./scripts/stage-llama.sh             # processor only (Metal on macOS)
pnpm --filter @quark/desktop tauri build --config src-tauri/tauri.completo.conf.json
```

**Sync server** (optional, in memory for local testing):

```bash
QN_BIND=127.0.0.1:8787 cargo run -p qn-sync-server
```

**Test environment on a VPS:** the containerized sync server with Postgres is in [deploy/README.md](../deploy/README.md) (in Portuguese).

**Demo vaults** (the same ones as the screenshots, password `quark-demo-2026`):

```bash
QN_BIND=127.0.0.1:8787 cargo run -p qn-sync-server &
cargo run -p quark-notes-desktop --example demo_vault -- /tmp/qn-demo 2026-12-22  # the tasks' day, optional
QUARK_NOTES_DIR=/tmp/qn-demo/ana pnpm --filter @quark/desktop tauri dev
```

The example creates four vaults: `ana` (the one in the screenshots), `ana-laptop` (a second
device of Ana's), `bia` (with an invite not yet answered) and `caio` (who accepted
the invite as an editor).

**Non-regression gate**, required before starting any new feature:

```bash
./scripts/check.sh
```

It runs formatting, clippy with `-D warnings` and the tests of both Rust workspaces
(close to 2,700 in December 2026), checks the engine catalog against the frontend, builds
the canvas to WASM and runs typecheck, lint and the frontend tests (close to 1,350).
Finally, it checks code quality, dependency licenses and the publishing scripts. CI runs the
same gate and tests the server against Postgres and pgrust.
