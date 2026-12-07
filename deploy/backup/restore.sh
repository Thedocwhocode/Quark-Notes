#!/usr/bin/env bash
# Restaura no banco do Sync uma cópia feita por backup.sh (fase 14, entrega 7b).
#
# Uso:
#   restore.sh ARQUIVO.dump.age CHAVE-AGE-SECRETA URL-DO-BANCO
#
# A chave secreta é a que fica offline (num pendrive, num gerenciador de senhas);
# ela nunca mora no servidor. Rode com o serviço do Sync PARADO: o script recusa
# um banco com outras conexões abertas.
#
# O que ele faz, na ordem:
#   1. confere a soma sha256, se o arquivo .sha256 estiver ao lado;
#   2. decifra com age e restaura com pg_restore --clean (tabela por tabela);
#   3. deixa a tabela qn_log_generation vazia, para os dados ganharem geração nova;
#   4. sobe a geração de escrita (qn_writer) acima da de antes, para que um
#      servidor antigo ainda vivo não escreva por cima da cópia.
#
# Depois, suba o Sync de novo. No primeiro login, cada aparelho vê a geração nova e
# reenvia sozinho o que a cópia não tem (edições, notas, chaves, remoções).
#
# > Analogia: repor o livro-caixa a partir da fotocópia e carimbar a capa com uma
# > data nova. Cada cliente que vê o carimbo novo entrega de novo os recibos dele.

set -euo pipefail

# Falha com uma linha clara.
fail() {
  echo "qn_restore: FALHOU: $*" >&2
  exit 1
}

[ "$#" -eq 3 ] || fail "uso: restore.sh ARQUIVO.dump.age CHAVE-AGE-SECRETA URL-DO-BANCO"
file=$1
identity=$2
url=$3
[ -f "$file" ] || fail "não achei a cópia $file"
[ -f "$identity" ] || fail "não achei a chave $identity"
# Dentro da imagem do backup o script roda como o usuário postgres, que não lê um
# arquivo 0600 do seu usuário montado de fora: avisa disso antes do age, cuja
# mensagem não diria o motivo.
for f in "$file" "$identity"; do
  [ -r "$f" ] || fail "sem permissão de leitura em $f (rode o contêiner com --user \"\$(id -u):\$(id -g)\", ou dê leitura ao arquivo)"
done

if [ -f "$file.sha256" ]; then
  expected=$(cut -d' ' -f1 "$file.sha256")
  actual=$(sha256sum "$file" | cut -d' ' -f1)
  [ "$expected" = "$actual" ] || fail "a soma sha256 não confere: a cópia mudou ou veio incompleta"
  echo "qn_restore: soma sha256 confere"
else
  echo "qn_restore: aviso: sem $file.sha256 ao lado, a soma não foi conferida" >&2
fi

# Uma consulta no banco de destino, com a resposta crua (sem cabeçalho).
psql_q() {
  psql --dbname="$url" -v ON_ERROR_STOP=1 -X -q -t -A -c "$1"
}

# Ninguém mais conectado: um servidor vivo guardaria em memória o que a cópia
# desfaz, e escreveria por cima dela.
others=$(psql_q "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND backend_type = 'client backend' AND pid <> pg_backend_pid()")
[ "$others" = "0" ] || fail "há $others outras conexões neste banco; pare o serviço do Sync antes"

# A geração de escrita de antes, se o banco já tinha uma.
before=$(psql_q "SELECT COALESCE((SELECT max(generation) FROM qn_writer), 0)" 2>/dev/null || echo 0)
case "$before" in
  "" | *[!0-9]*) before=0 ;;
esac

age -d -i "$identity" "$file" \
  | pg_restore --dbname="$url" --clean --if-exists --no-owner --exit-on-error \
  || fail "age ou pg_restore não terminaram"

psql_q "DELETE FROM qn_log_generation" > /dev/null
psql_q "UPDATE qn_writer SET generation = GREATEST(generation, $before) + 1" > /dev/null

echo "qn_restore: ok. Suba o serviço do Sync; os aparelhos reenviam o que a cópia não tem."
