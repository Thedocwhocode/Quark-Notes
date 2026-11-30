#!/usr/bin/env bash
# Semgrep (código) e Trivy (dependências e configuração). Roda no pre-push.
#
#   ./scripts/seguranca/rapido.sh            só o que é novo em relação à main
#   ./scripts/seguranca/rapido.sh --tudo     o repositório inteiro
#
# Precisa de rede: o Semgrep baixa as regras do registro (a licença delas
# não deixa copiá-las para cá) e o Trivy, a base de vulnerabilidades. Os
# relatórios ficam em relatorios/seguranca/, fora do git.
source "$(dirname "${BASH_SOURCE[0]}")/comum.sh"
pular_se_pedido "Semgrep e Trivy"
exige_container
prepara_relatorios

tudo=false
[ "${1:-}" = "--tudo" ] && tudo=true

# Semgrep compara com o ponto onde o ramo saiu da main: achado antigo não
# trava o push de ninguém, achado novo trava.
base=()
if ! $tudo; then
  git fetch --quiet origin main 2>/dev/null || aviso "Não consegui atualizar origin/main; comparo com a cópia local."
  if mb="$(git merge-base HEAD origin/main 2>/dev/null)"; then
    base=(--baseline-commit "$mb")
  else
    aviso "Sem origin/main para comparar: o Semgrep olha o repositório inteiro."
  fi
fi

titulo "Código (Semgrep)"
"$CONTAINER" run --rm \
  --user "$(id -u):$(id -g)" -e HOME=/tmp -e SEMGREP_SEND_METRICS=off \
  -v "$ROOT:/src" -w /src "$SEMGREP_IMAGE" \
  semgrep scan \
  --config p/rust --config p/typescript --config p/react \
  --config scripts/seguranca/semgrep-local.yml \
  --exclude target --exclude node_modules --exclude 'pkg' \
  --metrics off --disable-version-check --error \
  --sarif-output relatorios/seguranca/semgrep.sarif \
  "${base[@]}"

titulo "Dependências e configuração (Trivy)"
"$CONTAINER" run --rm \
  -v "$ROOT:/src:ro" -v quark-notes-trivy-cache:/root/.cache/trivy \
  -v "$RELATORIOS:/relatorios" \
  "$TRIVY_IMAGE" fs \
  --scanners vuln,misconfig \
  --severity HIGH,CRITICAL --ignore-unfixed \
  --skip-dirs '**/target' --skip-dirs '**/node_modules' \
  --ignorefile /src/.trivyignore.yaml \
  --exit-code 1 \
  /src
# Uma segunda passada só para o relatório completo (todas as severidades),
# sem travar nada: serve para ver o que vem por aí.
"$CONTAINER" run --rm \
  -v "$ROOT:/src:ro" -v quark-notes-trivy-cache:/root/.cache/trivy \
  -v "$RELATORIOS:/relatorios" \
  "$TRIVY_IMAGE" fs --quiet --skip-db-update \
  --scanners vuln,misconfig \
  --skip-dirs '**/target' --skip-dirs '**/node_modules' \
  --ignorefile /src/.trivyignore.yaml \
  --format json --output /relatorios/trivy.json \
  /src || aviso "O relatório completo do Trivy não foi gerado (o portão acima já valeu)."
