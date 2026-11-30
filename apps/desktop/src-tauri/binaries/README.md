`qd-engine-<target-triple>` is copied here by `scripts/stage-engine.sh` before a
Tauri build. It is the GPL-3.0 engine, built from `engine/`, shipped as a separate
executable and spoken to only over the JSON protocol in `engine/protocol/`.
