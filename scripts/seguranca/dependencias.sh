#!/usr/bin/env bash
# Dependências Rust (fase 10, entrega 5): falhas conhecidas (RustSec),
# pacotes sem manutenção ou retirados do registro, licenças que não servem
# a um app fechado e pacotes vindos de fora do crates.io. As regras e as
# exceções, cada uma com motivo e data, estão em deny.toml na raiz.
#
# Uso: ./scripts/seguranca/dependencias.sh
# Instala o cargo-deny na versão de versoes.env se ainda não estiver lá.
source "$(dirname "$0")/comum.sh"
pular_se_pedido "dependências"

# Confere se o cargo-deny instalado é exatamente o da versão fixada.
versao_ok() {
  [ "$(cargo deny --version 2>/dev/null | awk '{print $2}')" = "$CARGO_DENY_VERSION" ]
}

if ! versao_ok; then
  titulo "Instalando cargo-deny $CARGO_DENY_VERSION"
  cargo install cargo-deny --version "$CARGO_DENY_VERSION" --locked
fi

titulo "cargo deny check (falhas conhecidas, licenças, origens, banidos)"
cd "$ROOT"
# --deny index-failure: se o índice do crates.io não puder ser lido, o
# cargo deny só avisaria e a checagem de versões retiradas passaria pela
# metade. Aqui isso vira erro: checagem incompleta não conta como limpa.
cargo deny --log-level error check --deny index-failure
