#!/usr/bin/env bash
# Liga os ganchos de segurança neste clone (só neste; nada global).
#   ./scripts/seguranca/ativar.sh            liga
#   ./scripts/seguranca/ativar.sh --desligar desliga
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
if [ "${1:-}" = "--desligar" ]; then
  git config --unset core.hooksPath || true
  echo "Ganchos de segurança desligados neste clone."
  exit 0
fi
chmod +x .githooks/* scripts/seguranca/*.sh
git config core.hooksPath .githooks
echo "Ganchos ligados: pre-commit (TruffleHog) e pre-push (Semgrep e Trivy)."
echo "Na primeira vez o Docker baixa as três imagens fixadas em scripts/seguranca/versoes.env."
