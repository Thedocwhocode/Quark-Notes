#!/usr/bin/env bash
# Builds the GPL engine and places it where Tauri expects the sidecar:
# apps/desktop/src-tauri/binaries/qd-engine-<target-triple>.
# Usage: scripts/stage-engine.sh [debug|release]
set -euo pipefail
cd "$(dirname "$0")/.."
profile="${1:-debug}"
triple="$(rustc -vV | sed -n 's/^host: //p')"
flags=(--locked --manifest-path engine/Cargo.toml -p qd-engine)
[[ "$profile" == release ]] && flags+=(--release)
cargo build "${flags[@]}"
ext=""
[[ "$triple" == *windows* ]] && ext=".exe"
mkdir -p apps/desktop/src-tauri/binaries
cp "engine/target/$profile/qd-engine$ext" "apps/desktop/src-tauri/binaries/qd-engine-$triple$ext"
echo "staged qd-engine-$triple$ext ($profile)"
