#!/usr/bin/env bash
# Fuzzing guiado por cobertura (cargo-fuzz e libFuzzer) nos leitores de
# dados que chegam de fora: quadros do Sync, blobs selados, edições
# assinadas, o JSON de convites, trocas de chave e cabeçalho do cofre, e as
# imagens anexadas a uma nota.
# Complementa os testes de propriedade: estes geram entradas às cegas; o
# libFuzzer vê quais ramos do código cada entrada abriu e insiste nelas.
#
# Uso: ./scripts/seguranca/fuzz.sh [segundos por alvo]   (padrão: 60)
# Instala o cargo-fuzz de versoes.env e o nightly de fuzz/rust-toolchain.toml
# se faltarem. Uma entrada que derruba um alvo fica em fuzz/artifacts/.
source "$(dirname "$0")/comum.sh"
pular_se_pedido "fuzz"

SEGUNDOS="${1:-60}"

# Confere se o cargo-fuzz instalado é exatamente o da versão fixada.
versao_ok() {
  [ "$(cargo fuzz --version 2>/dev/null | awk '{print $2}')" = "$CARGO_FUZZ_VERSION" ]
}

if ! versao_ok; then
  titulo "Instalando cargo-fuzz $CARGO_FUZZ_VERSION"
  cargo install cargo-fuzz --version "$CARGO_FUZZ_VERSION" --locked
fi

cd "$ROOT/fuzz"
titulo "Corpus inicial (exemplos válidos de cada formato)"
cargo +stable run --locked -q -p qn-fuzz-semear

# Lista os alvos numa atribuição própria: dentro do `for`, uma falha do
# `cargo fuzz list` (o nightly que não baixou, por exemplo) viraria uma lista
# vazia e o script terminaria verde sem ter rodado nada.
if ! alvos="$(cargo fuzz list)" || [ -z "$alvos" ]; then
  echo "cargo fuzz list falhou ou não achou nenhum alvo em fuzz/" >&2
  exit 1
fi

for alvo in $alvos; do
  titulo "Fuzz: $alvo ($SEGUNDOS s)"
  # Sem --release: o cargo-fuzz já otimiza e assim mantém as checagens de
  # estouro de inteiro e os debug_assert!, que viram falha quando disparam.
  # -timeout: uma entrada que leva mais de 10 s é um travamento a investigar.
  cargo fuzz run "$alvo" -- \
    -max_total_time="$SEGUNDOS" -timeout=10 -rss_limit_mb=2048 -print_final_stats=1
done
