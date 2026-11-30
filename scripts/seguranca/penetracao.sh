#!/usr/bin/env bash
# Teste de penetração local: tenta ler, forjar, repetir, voltar e enfraquecer
# a criptografia, e ataca o servidor de sincronização com logins forjados e
# mensagens hostis. Tudo roda em memória e em 127.0.0.1; nunca aponte estes
# testes (nem nada parecido) para o servidor publicado.
#
#   ./scripts/seguranca/penetracao.sh
#
# O portão (scripts/check.sh) já roda estes testes; este atalho serve para
# olhar só para eles. A semente do fuzz sai no log para repetir uma falha.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
cargo test --locked -p qn-crypto --test ataques -- --nocapture
cargo test --locked -p qn-sync-server --test ataques -- --nocapture
