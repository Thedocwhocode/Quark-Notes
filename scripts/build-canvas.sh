#!/usr/bin/env bash
# Compila o canvas (crates/qn-canvas) para WebAssembly e põe o pacote em
# apps/desktop/src/canvas/pkg, que o Vite empacota com o app.
# Precisa do alvo wasm32-unknown-unknown e do wasm-bindgen-cli na mesma
# versão do crate wasm-bindgen (veja crates/qn-canvas/Cargo.toml).
# Uso: ./scripts/build-canvas.sh [debug|release]
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
PROFILE="${1:-release}"
FLAG=""
[ "$PROFILE" = "release" ] && FLAG="--release"

WANT="$(grep -E '^wasm-bindgen *=' crates/qn-canvas/Cargo.toml | sed -E 's/.*"=?([0-9.]+)".*/\1/')"
HAVE="$(wasm-bindgen --version 2>/dev/null | awk '{print $2}')"
if [ "$WANT" != "$HAVE" ]; then
  echo "wasm-bindgen-cli $WANT é necessário (encontrado: ${HAVE:-nenhum})." >&2
  echo "Instale com: cargo install wasm-bindgen-cli --version $WANT --locked" >&2
  exit 1
fi

cargo build -p qn-canvas --target wasm32-unknown-unknown --locked $FLAG
OUT=apps/desktop/src/canvas/pkg
rm -rf "$OUT"
wasm-bindgen --target web --no-typescript --out-dir "$OUT" \
  "target/wasm32-unknown-unknown/$PROFILE/qn_canvas.wasm"
echo "Canvas pronto em $OUT ($(du -h "$OUT/qn_canvas_bg.wasm" | cut -f1))"
