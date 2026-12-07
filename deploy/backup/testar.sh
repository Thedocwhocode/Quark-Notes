#!/usr/bin/env bash
# Ensaio do backup e da restauração (fase 14, entrega 7b), rodado no CI e à mão.
#
# Uso:
#   QN_TEST_ADMIN_URL=postgres://postgres:postgres@127.0.0.1:5432/postgres \
#   QN_SYNC_SERVER_BIN=target/debug/qn-sync-server deploy/backup/testar.sh
#
# Precisa de psql, pg_dump, pg_restore, createdb/dropdb (via SQL), age e age-keygen,
# e de um usuário que crie bancos. Monta um banco de origem com o esquema do próprio
# servidor e dados de mentira, faz o backup com backup.sh, restaura com restore.sh
# num banco limpo e confere:
#   - a cópia cifrada não contém o texto marcado que foi gravado no banco;
#   - a restauração recusa um banco com outra conexão aberta e uma cópia adulterada;
#   - os dados voltam iguais, a geração do registro volta vazia (nova) e a geração
#     de escrita sobe acima da de antes;
#   - o servidor sobe sobre os dados restaurados e responde.
#
# > Analogia: o treino de incêndio. Ninguém espera o prédio pegar fogo para
# > descobrir que a escada de emergência está trancada.

set -euo pipefail

: "${QN_TEST_ADMIN_URL:?defina QN_TEST_ADMIN_URL (um usuário que crie bancos)}"
server=${QN_SYNC_SERVER_BIN:-target/debug/qn-sync-server}
here=$(cd "$(dirname "$0")" && pwd)
[ -x "$server" ] || { echo "compile o servidor antes: cargo build -p qn-sync-server" >&2; exit 1; }

# Falha o ensaio com o motivo.
fail() {
  echo "testar-backup: FALHOU: $*" >&2
  exit 1
}

# Uma consulta, com a resposta crua, no banco da URL dada.
q() {
  psql --dbname="$1" -v ON_ERROR_STOP=1 -X -q -t -A -c "$2"
}

# A URL de um banco de teste, a partir da URL de administração.
db_url() {
  printf '%s\n' "${QN_TEST_ADMIN_URL%/*}/$1"
}

suffix=$$
src_name=qn_backup_src_$suffix
dst_name=qn_backup_dst_$suffix
src=$(db_url "$src_name")
dst=$(db_url "$dst_name")
work=$(mktemp -d)
server_pid=""
holder_pid=""

# Para o servidor e a conexão de teste, apaga os bancos e só os arquivos deste
# ensaio, pelo nome.
cleanup() {
  [ -n "$server_pid" ] && kill "$server_pid" 2>/dev/null || true
  [ -n "$holder_pid" ] && kill "$holder_pid" 2>/dev/null || true
  wait 2>/dev/null || true
  q "$QN_TEST_ADMIN_URL" "DROP DATABASE IF EXISTS $src_name" > /dev/null 2>&1 || true
  q "$QN_TEST_ADMIN_URL" "DROP DATABASE IF EXISTS $dst_name" > /dev/null 2>&1 || true
  rm -f -- "$work"/key.txt "$work"/server.log "$work"/copias/*.age "$work"/copias/*.sha256
  rmdir -- "$work/copias" "$work" 2>/dev/null || true
}
trap cleanup EXIT

# Sobe o servidor sobre o banco $1 e espera ele responder; deixa o pid em server_pid.
start_server() {
  local port=$((20000 + suffix % 20000))
  QN_DATABASE_URL="$1" QN_BIND="127.0.0.1:$port" QN_SERVER_NAME=ensaio RUST_LOG=warn \
    "$server" > "$work/server.log" 2>&1 &
  server_pid=$!
  for _ in $(seq 1 100); do
    if (exec 3<>"/dev/tcp/127.0.0.1/$port" && printf 'GET /health HTTP/1.0\r\n\r\n' >&3 && grep -q '^ok' <&3) 2>/dev/null; then
      return 0
    fi
    kill -0 "$server_pid" 2>/dev/null || { cat "$work/server.log" >&2; fail "o servidor parou ao subir"; }
    sleep 0.1
  done
  fail "o servidor não respondeu em 10 s"
}

# Para o servidor que start_server subiu.
stop_server() {
  kill -INT "$server_pid"
  wait "$server_pid" 2>/dev/null || true
  server_pid=""
}

q "$QN_TEST_ADMIN_URL" "CREATE DATABASE $src_name" > /dev/null
q "$QN_TEST_ADMIN_URL" "CREATE DATABASE $dst_name" > /dev/null

# 1. O esquema vem do próprio servidor (as migrações rodam ao subir).
start_server "$src"
stop_server

# 2. Dados de mentira, com um texto marcado que a cópia cifrada não pode mostrar.
marker=segredo-que-nao-pode-vazar
q "$src" "
INSERT INTO qn_accounts (id, identity, created_at) VALUES ('\\x01', '\\x02', 1);
INSERT INTO qn_docs (id, owner, head, created_at) VALUES ('\\x0a', '\\x01', 2, 1);
INSERT INTO qn_updates (doc, seq, device, update_id, data, created_at)
  VALUES ('\\x0a', 1, '\\x03', '\\x04', convert_to('$marker um', 'UTF8'), 1),
         ('\\x0a', 2, '\\x03', '\\x05', convert_to('$marker dois', 'UTF8'), 2);
INSERT INTO qn_log_generation (value) VALUES ('\\x00112233445566778899aabbccddeeff');
UPDATE qn_writer SET generation = 7;
" > /dev/null

# 3. O backup, para uma pasta local (no deploy, para o bucket).
age-keygen -o "$work/key.txt" 2> /dev/null
recipient=$(grep -o 'age1[0-9a-z]*' "$work/key.txt" | head -n1)
QN_BACKUP_DATABASE_URL="$src" QN_BACKUP_AGE_RECIPIENT="$recipient" \
  QN_BACKUP_DIR="$work/copias" "$here/backup.sh"
copy=$(ls "$work"/copias/*.dump.age)
[ -f "$copy.sha256" ] || fail "a soma sha256 não foi gravada"
if grep -q "$marker" "$copy"; then fail "a cópia cifrada mostra o texto do banco"; fi
# Uma chave secreta no lugar da pública é recusada.
if QN_BACKUP_DATABASE_URL="$src" QN_BACKUP_AGE_RECIPIENT="AGE-SECRET-KEY-1XYZ" \
  QN_BACKUP_DIR="$work/copias" "$here/backup.sh" 2> /dev/null; then
  fail "o backup aceitou uma chave secreta"
fi

# 4. A restauração recusa um banco com outra conexão aberta (um servidor vivo).
psql --dbname="$dst" -X -q -c "SELECT pg_sleep(30)" > /dev/null 2>&1 &
holder_pid=$!
for _ in $(seq 1 50); do
  [ "$(q "$QN_TEST_ADMIN_URL" "SELECT count(*) FROM pg_stat_activity WHERE datname = '$dst_name' AND backend_type = 'client backend'")" -ge 1 ] && break
  sleep 0.1
done
if "$here/restore.sh" "$copy" "$work/key.txt" "$dst" 2> /dev/null; then
  fail "a restauração aceitou um banco em uso"
fi
kill "$holder_pid" 2>/dev/null || true
wait "$holder_pid" 2>/dev/null || true
holder_pid=""
q "$QN_TEST_ADMIN_URL" "SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = '$dst_name' AND pid <> pg_backend_pid()" > /dev/null

# 5. E recusa uma cópia adulterada.
cp -- "$copy" "$work/copias/adulterada.dump.age"
cp -- "$copy.sha256" "$work/copias/adulterada.dump.age.sha256"
printf 'x' | dd of="$work/copias/adulterada.dump.age" bs=1 seek=100 conv=notrunc 2> /dev/null
if "$here/restore.sh" "$work/copias/adulterada.dump.age" "$work/key.txt" "$dst" 2> /dev/null; then
  fail "a restauração aceitou uma cópia adulterada"
fi

# 5b. E diz por que para quando não lê a chave (só fora do root, que lê tudo).
if [ "$(id -u)" != "0" ]; then
  cp -- "$work/key.txt" "$work/sem-leitura.txt"
  chmod 000 "$work/sem-leitura.txt"
  if "$here/restore.sh" "$copy" "$work/sem-leitura.txt" "$dst" 2> "$work/sem-leitura.err"; then
    fail "a restauração seguiu sem ler a chave"
  fi
  grep -q "sem permissão de leitura" "$work/sem-leitura.err" \
    || fail "a restauração não disse que não lê a chave"
fi

# 6. A restauração de verdade.
"$here/restore.sh" "$copy" "$work/key.txt" "$dst"
dump_data() {
  pg_dump --dbname="$1" --data-only --no-owner --inserts \
    --exclude-table-data=qn_log_generation --exclude-table-data=qn_writer \
    | grep -v '^--' | grep -v '^SET ' | grep -v '^SELECT pg_catalog' | grep -v '^\\' | sed '/^$/d'
}
[ "$(dump_data "$src")" = "$(dump_data "$dst")" ] || fail "os dados restaurados diferem da origem"
[ "$(q "$dst" "SELECT count(*) FROM qn_updates")" = "2" ] || fail "as atualizações não voltaram"
[ "$(q "$dst" "SELECT count(*) FROM qn_log_generation")" = "0" ] || fail "a geração do registro voltou da cópia"
[ "$(q "$dst" "SELECT generation FROM qn_writer")" -gt 7 ] || fail "a geração de escrita não subiu"

# 7. O servidor sobe sobre os dados restaurados.
start_server "$dst"
stop_server

echo "testar-backup: ok (backup cifrado, recusas, restauração e servidor de pé)"
