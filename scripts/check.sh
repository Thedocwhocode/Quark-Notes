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

# 2. O app Tauri precisa do motor como sidecar para compilar.
if [ -d apps/desktop/src-tauri ]; then
  step "Sidecar do motor"
  ./scripts/stage-engine.sh debug
fi

# 3. O catálogo de funções do frontend tem de bater com o do motor.
FIXTURE=apps/desktop/src/test/fixtures/functions.json
if [ -f "$FIXTURE" ]; then
  step "Catálogo do motor x frontend"
  echo '{"id":1,"op":"functions"}' | engine/target/debug/qd-engine | python3 -c '
import json, sys
live = json.loads(sys.stdin.readline())["functions"]
saved = json.load(open(sys.argv[1]))
if live != saved:
    sys.exit("O catálogo do motor mudou. Atualize " + sys.argv[1] + " e as traduções em src/lib/catalog.ts.")
print(len(live), "funções em sincronia")
' "$FIXTURE"
fi

# 4. Workspace proprietário (crates/, server/, apps/desktop/src-tauri).
if [ -f Cargo.toml ]; then
  rust_gate .

  # Os testes ligam `insecure-test-params` (Argon2 sem piso) nas
  # dev-dependencies. Isso nunca pode vazar para o que vai ao usuário.
  step "Build de produção sem parâmetros de teste"
  for pkg in quark-notes-desktop qn-sync-server; do
    # Em duas etapas: se o `cargo tree` falhar, o portão falha junto, em vez
    # de o grep vazio passar por "sem parâmetros de teste".
    if ! tree=$(cargo tree --locked -p "$pkg" -e normal,build --target all -f '{p} {f}'); then
      echo "não consegui listar as dependências de $pkg" >&2
      exit 1
    fi
    if grep -q 'qn-crypto.*insecure-test-params' <<<"$tree"; then
      echo "insecure-test-params entrou no build de produção de $pkg" >&2
      exit 1
    fi
    echo "$pkg: sem parâmetros de teste"
  done
fi

# 5. Canvas em WebAssembly, que o frontend empacota de src/canvas/pkg.
if [ -d crates/qn-canvas ]; then
  step "Canvas (WebAssembly)"
  cargo clippy -p qn-canvas --target wasm32-unknown-unknown --locked -- -D warnings
  ./scripts/build-canvas.sh release
fi

# 6. Frontend (pnpm workspace).
if [ -f pnpm-workspace.yaml ]; then
  step "Frontend"
  pnpm install --frozen-lockfile
  pnpm -r --if-present typecheck
  pnpm -r --if-present lint
  pnpm -r --if-present test
  pnpm -r --if-present build
fi

# 7. Qualidade: código morto, repetido ou sem explicação. Não quebra nada
#    hoje, mas com o tempo deixa o código difícil de manter.
#    Depois do frontend, porque usa as ferramentas que o pnpm instalou.
step "Qualidade"
pnpm exec knip --no-progress            # arquivos, exports e dependências sem uso (TS)
if ! command -v cargo-machete >/dev/null; then
  echo "falta o cargo-machete: cargo install cargo-machete --version 0.10.1 --locked" >&2
  exit 1
fi
cargo machete                           # dependências Rust sem uso
python3 -m unittest -q scripts/qualidade_test.py
python3 scripts/qualidade.py duplicacao  # catraca do jscpd e cópia em código novo
python3 scripts/qualidade.py comentarios # toda função nova com comentário acima
python3 scripts/qualidade.py mortas      # função, chave do api.ts ou comando Tauri que ninguém chama
python3 -m unittest -q scripts/conformidade_test.py
python3 scripts/conformidade.py          # docs/CONFORMIDADE.md só cita teste, arquivo e link que existem

# 8. Licenças: política, modelos revisados e docs/LICENCAS.md em dia.
#    Depois do frontend, porque lê as dependências que o pnpm instalou.
step "Licenças"
python3 -m unittest -q scripts/licencas_test.py
python3 scripts/licencas.py --check

# 9. Publicação: a conferência dos instaladores antes de virarem versão.
step "Publicação"
python3 -m unittest -q scripts/publicar_test.py

step "Tudo verde"
