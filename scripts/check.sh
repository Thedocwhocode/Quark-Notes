#!/usr/bin/env bash
# Portão de não regressão do Quark Notes.
# Roda tudo o que existe no repositório; cada parte só entra quando já existe.
# Uso: ./scripts/check.sh
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

step() { printf '\n\033[1m== %s ==\033[0m\n' "$*"; }

rust_gate() {
  local dir="$1"
  step "Rust: $dir"
  (cd "$dir" && cargo fmt --all -- --check)
  (cd "$dir" && cargo clippy --all-targets --locked -- -D warnings)
  (cd "$dir" && cargo test --all-targets --locked)
}

# 1. Motor GPL (workspace próprio, isolado do app).
rust_gate engine

# 2. Workspace proprietário (crates/, server/, apps/desktop/src-tauri).
if [ -f Cargo.toml ]; then
  rust_gate .
fi

# 3. Frontend (pnpm workspace).
if [ -f pnpm-workspace.yaml ]; then
  step "Frontend"
  pnpm install --frozen-lockfile
  pnpm -r --if-present typecheck
  pnpm -r --if-present lint
  pnpm -r --if-present test
fi

step "Tudo verde"
