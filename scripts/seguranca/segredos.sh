#!/usr/bin/env bash
# TruffleHog: procura chaves, tokens e senhas antes que entrem no histórico.
#
#   ./scripts/seguranca/segredos.sh            só o que está no stage (pre-commit)
#   ./scripts/seguranca/segredos.sh --historico todo o histórico do git
#
# Roda sem rede (--network none) e sem verificar as credenciais achadas:
# testar uma chave contra o serviço dela seria usá-la. Um falso positivo se
# cala com o comentário "trufflehog:ignore" na linha.
source "$(dirname "${BASH_SOURCE[0]}")/comum.sh"
pular_se_pedido "segredos"
exige_container

modo="${1:-stage}"
comum=(--no-verification --no-update --fail)
if [ "$modo" = "--historico" ]; then
  titulo "Segredos no histórico (TruffleHog)"
  # Monta o banco do git (o comum a todas as worktrees), não a pasta: numa
  # worktree o .git é só um ponteiro para fora, e o clone lá dentro falhava.
  # Mesmo dono do repositório dentro do contêiner, para o git não recusar a
  # cópia por "dubious ownership".
  banco="$(git rev-parse --path-format=absolute --git-common-dir)"
  "$CONTAINER" run --rm --network none --user "$(id -u):$(id -g)" -e HOME=/tmp \
    -v "$banco:/repo/.git:ro" "$TRUFFLEHOG_IMAGE" \
    git file:///repo "${comum[@]}"
  exit
fi

mapfile -d '' arquivos < <(git diff --cached --name-only -z --diff-filter=ACMR)
[ "${#arquivos[@]}" -eq 0 ] && exit 0
titulo "Segredos no que vai ser commitado (TruffleHog)"
# Exporta a versão do stage, não a da pasta: é ela que entra no commit.
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
git checkout-index --prefix="$tmp/" -- "${arquivos[@]}"
"$CONTAINER" run --rm --network none -v "$tmp:/scan:ro" "$TRUFFLEHOG_IMAGE" \
  filesystem /scan "${comum[@]}" || {
  status=$?
  [ "$status" -eq 183 ] && falha "O TruffleHog achou o que parece um segredo (acima). Tire do commit; se for falso positivo, marque a linha com trufflehog:ignore."
  exit "$status"
}
