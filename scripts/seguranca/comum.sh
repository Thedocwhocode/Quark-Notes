# Peças comuns aos scanners. Use com: source "$(dirname "$0")/comum.sh"
#
# Os três scanners são estáticos: leem só os arquivos deste repositório.
# Nenhum deles acessa um endereço publicado, e não devem: nunca aponte um
# scanner para produção (nem para o servidor de sincronização no ar).
set -euo pipefail

ROOT="$(git rev-parse --show-toplevel)"
SEG="$ROOT/scripts/seguranca"
RELATORIOS="$ROOT/relatorios/seguranca"
CONTAINER="${QN_CONTAINER:-docker}"
# shellcheck source=versoes.env
source "$SEG/versoes.env"

titulo() { printf '\n\033[1m== %s ==\033[0m\n' "$*" >&2; }
aviso() { printf '\033[33m%s\033[0m\n' "$*" >&2; }
falha() {
  printf '\033[31m%s\033[0m\n' "$*" >&2
  exit 1
}

# Saída de emergência, sempre visível: QN_SEGURANCA=pular git push
pular_se_pedido() {
  if [ "${QN_SEGURANCA:-}" = "pular" ]; then
    aviso "QN_SEGURANCA=pular: verificação de segurança ($1) NÃO rodou."
    exit 0
  fi
}

# Sem o motor de contêineres o portão falha fechado: um scanner que não
# roda não pode passar por um scanner que não achou nada.
exige_container() {
  if ! command -v "$CONTAINER" >/dev/null 2>&1 || ! "$CONTAINER" info >/dev/null 2>&1; then
    falha "Não encontrei o $CONTAINER rodando, então a verificação de segurança não rodou.
Ligue o Docker (ou defina QN_CONTAINER=podman) e tente de novo.
Para seguir mesmo assim, uma vez: QN_SEGURANCA=pular git <comando>"
  fi
}

prepara_relatorios() { mkdir -p "$RELATORIOS"; }
