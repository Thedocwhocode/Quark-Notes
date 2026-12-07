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
#   - uma restauração que falha no meio deixa o banco exatamente como estava;
#   - os dados voltam iguais, a geração do registro volta vazia (nova) e a geração
#     de escrita sobe acima da de antes;
#   - uma cópia sem a soma ao lado é recusada, a não ser com QN_RESTORE_NO_SHA256=1,
#     que restaura uma cópia boa sem conferir;
#   - uma cópia de um servidor anterior às migrações da geração também volta, num
#     banco vazio ou num já migrado e com dados (sem sobras do banco de antes);
#   - o servidor sobe sobre os dados restaurados e responde;
#   - com QN_TEST_S3_ENDPOINT (um S3 de teste, como o moto, com credenciais
#     quaisquer em AWS_ACCESS_KEY_ID e AWS_SECRET_ACCESS_KEY), uma cópia maior que
#     uma parte vai ao bucket em partes e volta igual, byte a byte, e a busca
#     da cópia (buscar.sh) recusa uma cópia gravada depois do momento de
#     confiança, um nome com duas versões e um nome com data inventada.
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
big_name=qn_backup_big_$suffix
old_name=qn_backup_old_$suffix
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
  q "$QN_TEST_ADMIN_URL" "DROP DATABASE IF EXISTS $big_name" > /dev/null 2>&1 || true
  q "$QN_TEST_ADMIN_URL" "DROP DATABASE IF EXISTS $old_name" > /dev/null 2>&1 || true
  rm -f -- "$work"/key.txt "$work"/server.log "$work"/sem-leitura.txt "$work"/sem-leitura.err "$work"/copias/*.age "$work"/copias/*.sha256
  rm -f -- "$work"/grande/*.age "$work"/grande/*.sha256 "$work"/baixada
  rm -f -- "$work"/busca/*.age "$work"/busca/*.sha256 "$work"/forjada "$work"/forjada.sha256 "$work"/busca.err
  rm -f -- "$work"/antiga/*.age "$work"/antiga/*.sha256
  rmdir -- "$work/copias" "$work/grande" "$work/busca" "$work/antiga" "$work" 2>/dev/null || true
}
trap cleanup EXIT

# Troca um bit do byte na posição $2 do arquivo $1: o byte sempre muda, seja qual
# for o valor de antes (escrever um "x" fixo não mudaria um byte que já é "x").
flip_byte() {
  local b
  b=$(od -An -tu1 -j "$2" -N1 -- "$1" | tr -d ' ')
  [ -n "$b" ] || fail "o arquivo $1 não tem o byte $2"
  # shellcheck disable=SC2059 # o formato é o próprio byte, em octal
  printf "$(printf '\\%03o' $((b ^ 1)))" | dd of="$1" bs=1 seek="$2" conv=notrunc 2> /dev/null
}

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

# 3b. Com um S3 de teste, o envio em partes: um banco com uns 20 MB que não se
# comprimem, em partes de 5 MiB (o mínimo do S3), num bucket com bloqueio de
# objetos. A cópia baixada do bucket tem que ser a mesma deixada na pasta local.
if [ -n "${QN_TEST_S3_ENDPOINT:-}" ]; then
  bucket=qn-ensaio-$suffix
  aws s3api --endpoint-url "$QN_TEST_S3_ENDPOINT" create-bucket --bucket "$bucket" \
    --object-lock-enabled-for-bucket > /dev/null
  q "$QN_TEST_ADMIN_URL" "CREATE DATABASE $big_name" > /dev/null
  big=$(db_url "$big_name")
  q "$big" "
CREATE TABLE qn_log_generation (value bytea);
CREATE TABLE enchimento AS
  SELECT (SELECT string_agg(md5(random()::text || g || i), '') FROM generate_series(1, 2000) i) AS t
  FROM generate_series(1, 600) g;
" > /dev/null
  QN_BACKUP_DATABASE_URL="$big" QN_BACKUP_AGE_RECIPIENT="$recipient" \
    QN_BACKUP_DIR="$work/grande" QN_BACKUP_S3_BUCKET="$bucket" \
    QN_BACKUP_S3_ENDPOINT="$QN_TEST_S3_ENDPOINT" QN_BACKUP_RETAIN_DAYS=1 \
    QN_BACKUP_PART_MIB=5 "$here/backup.sh"
  local_copy=$(ls "$work"/grande/*.dump.age)
  [ "$(stat -c %s "$local_copy")" -gt $((10 * 1024 * 1024)) ] || fail "a cópia grande ficou pequena demais para ir em partes"
  key="quark-notes/$(basename "$local_copy")"
  aws s3api --endpoint-url "$QN_TEST_S3_ENDPOINT" get-object --bucket "$bucket" \
    --key "$key" "$work/baixada" > /dev/null
  cmp -s -- "$local_copy" "$work/baixada" || fail "a cópia que voltou do bucket difere da enviada"
  # Um objeto enviado em N partes tem ETag terminado em "-N".
  etag=$(aws s3api --endpoint-url "$QN_TEST_S3_ENDPOINT" head-object --bucket "$bucket" \
    --key "$key" --query ETag --output text)
  case "$etag" in
    *-[2-9]\" | *-[1-9][0-9]*\") ;;
    *) fail "a cópia não foi em partes (ETag $etag)" ;;
  esac
  q "$QN_TEST_ADMIN_URL" "DROP DATABASE $big_name" > /dev/null
  echo "testar-backup: envio em partes ok ($etag)"

  # 3c. A busca da cópia, como o operador faz antes de restaurar (buscar.sh): só
  # uma cópia que o provedor gravou antes do momento de confiança, perto da hora
  # do nome, numa versão só e com a soma que confere (CodeRabbit no PR 100).
  name=$(basename "$local_copy")
  later=$(date -u -d '+1 hour' +%Y-%m-%dT%H:%M:%SZ)
  # buscar.sh neste bucket, para a pasta da busca.
  fetch() {
    QN_BACKUP_S3_BUCKET="$bucket" QN_BACKUP_S3_ENDPOINT="$QN_TEST_S3_ENDPOINT" \
      QN_FETCH_DIR="$work/busca" "$here/buscar.sh" "$@"
  }
  # Grava o arquivo $2 na chave quark-notes/$1, como um invasor com a credencial
  # do servidor faria (com o Content-MD5 que o bloqueio de objetos exige).
  put() {
    aws s3api --endpoint-url "$QN_TEST_S3_ENDPOINT" put-object --bucket "$bucket" \
      --key "quark-notes/$1" --body "$2" \
      --content-md5 "$(openssl dgst -md5 -binary "$2" | base64)" > /dev/null
  }
  # A busca de $2 tem que parar, e pelo motivo $1 (QN_RESTORE_BEFORE é "$later",
  # a não ser que o chamador o defina).
  refused() {
    if QN_RESTORE_BEFORE="${QN_RESTORE_BEFORE:-$later}" fetch "$2" 2> "$work/busca.err"; then
      fail "a busca de $2 seguiu; devia parar por \"$1\""
    fi
    grep -q -- "$1" "$work/busca.err" || { cat "$work/busca.err" >&2; fail "a busca de $2 parou por outro motivo, não \"$1\""; }
  }
  QN_RESTORE_BEFORE="$later" fetch "$name"
  cmp -s -- "$local_copy" "$work/busca/$name" || fail "a cópia buscada difere da enviada"
  # O R2 não guarda versões: a data vem de uma consulta ao objeto.
  QN_BACKUP_NO_VERSIONS=1 QN_RESTORE_BEFORE="$later" fetch "$name"
  QN_RESTORE_BEFORE=2000-01-01T00:00:00Z refused "depois de QN_RESTORE_BEFORE" "$name"
  # Num bucket sem versionamento, a versão "null" não prova que ninguém gravou
  # por cima: a busca para (CodeRabbit no PR 100).
  plain=qn-ensaio-sem-versoes-$suffix
  aws s3api --endpoint-url "$QN_TEST_S3_ENDPOINT" create-bucket --bucket "$plain" > /dev/null
  for f in "$name" "$name.sha256"; do
    aws s3api --endpoint-url "$QN_TEST_S3_ENDPOINT" put-object --bucket "$plain" \
      --key "quark-notes/$f" --body "$(dirname "$local_copy")/$f" > /dev/null
  done
  if QN_BACKUP_S3_BUCKET="$plain" QN_BACKUP_S3_ENDPOINT="$QN_TEST_S3_ENDPOINT" QN_FETCH_DIR="$work/busca" \
    QN_RESTORE_BEFORE="$later" "$here/buscar.sh" "$name" 2> "$work/busca.err"; then
    fail "a busca aceitou a versão null de um bucket sem versionamento"
  fi
  grep -q -- "versão null" "$work/busca.err" || { cat "$work/busca.err" >&2; fail "a busca parou por outro motivo, não \"versão null\""; }
  # Um invasor grava uma cópia forjada, com soma que confere, por cima do nome.
  printf 'forjada\n' > "$work/forjada"
  (cd "$work" && sha256sum forjada | sed "s/forjada\$/$name/" > forjada.sha256)
  put "$name" "$work/forjada"
  put "$name.sha256" "$work/forjada.sha256"
  refused "tem 2 versões" "$name"
  # E lista as versões das duas, a cópia e a soma, de uma vez.
  grep -q -- "$name.sha256 tem 2 versões" "$work/busca.err" || { cat "$work/busca.err" >&2; fail "a busca não listou as versões da soma"; }
  # O operador escolhe as versões verdadeiras (as mais antigas) e a busca segue.
  first() {
    aws s3api --endpoint-url "$QN_TEST_S3_ENDPOINT" list-object-versions --bucket "$bucket" \
      --prefix "quark-notes/$1" \
      --query "Versions[?Key=='quark-notes/$1' && IsLatest==\`false\`].VersionId" --output text
  }
  QN_RESTORE_BEFORE="$later" fetch "$name" "$(first "$name")" "$(first "$name.sha256")"
  cmp -s -- "$local_copy" "$work/busca/$name" || fail "a versão escolhida difere da enviada"
  # Só a cópia tem duas versões: a busca mostra a versão única da soma, e o
  # operador pode passar "" no lugar dela (CodeRabbit no PR 100).
  mix=quark-sync-$(date -u +%Y-%m-%dT%H%M%S)Z.dump.age
  (cd "$work" && sha256sum forjada | sed "s/forjada\$/$mix/" > mix.sha256)
  put "$mix" "$work/forjada"
  put "$mix.sha256" "$work/mix.sha256"
  put "$mix" "$work/mix.sha256"
  refused "$mix tem 2 versões" "$mix"
  grep -q -- "$mix.sha256 tem uma versão só: " "$work/busca.err" || { cat "$work/busca.err" >&2; fail "a busca não mostrou a versão única da soma"; }
  QN_RESTORE_BEFORE="$later" fetch "$mix" "$(first "$mix")" ""
  cmp -s -- "$work/forjada" "$work/busca/$mix" || fail "a versão escolhida da cópia difere da gravada"
  # Uma cópia forjada com um nome novo, de data inventada: a data do provedor
  # (agora) não bate com a do nome.
  fake=quark-sync-2020-01-01T000000Z.dump.age
  (cd "$work" && sha256sum forjada | sed "s/forjada\$/$fake/" > forjada.sha256)
  put "$fake" "$work/forjada"
  put "$fake.sha256" "$work/forjada.sha256"
  refused "data inventada" "$fake"
  echo "testar-backup: busca autenticada ok (versão única, data do provedor, soma)"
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
flip_byte "$work/copias/adulterada.dump.age" 100
cmp -s -- "$copy" "$work/copias/adulterada.dump.age" && fail "a cópia adulterada ficou igual à original"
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

# 6a. Uma cópia boa sem a soma ao lado: recusada por isso (e não por outro
# motivo), e restaurada com QN_RESTORE_NO_SHA256=1, que só pula a conferência.
cp -- "$copy" "$work/copias/sem-soma.dump.age"
if "$here/restore.sh" "$work/copias/sem-soma.dump.age" "$work/key.txt" "$dst" 2> "$work/sem-soma.err"; then
  fail "a restauração seguiu sem a soma e sem QN_RESTORE_NO_SHA256=1"
fi
grep -q "sem .*sem-soma.dump.age.sha256 ao lado" "$work/sem-soma.err" \
  || fail "a restauração sem a soma não disse por que parou"
QN_RESTORE_NO_SHA256=1 "$here/restore.sh" "$work/copias/sem-soma.dump.age" "$work/key.txt" "$dst" 2> /dev/null \
  || fail "QN_RESTORE_NO_SHA256=1 não restaurou uma cópia boa sem a soma"
[ "$(dump_data "$src")" = "$(dump_data "$dst")" ] || fail "a cópia sem a soma voltou diferente"

# 6b. Uma restauração que falha no meio não deixa nada pela metade. Uma cópia sem
# .sha256 ao lado (recusada, a não ser com QN_RESTORE_NO_SHA256=1, e então a soma
# não é conferida) e com o último byte trocado: o age só
# percebe no fim, e a transação inteira é desfeita. O banco fica como estava: a
# mesma geração de escrita, uma linha de controle em qn_log_generation que o
# passo 3 da restauração apagaria, e as mesmas atualizações.
gen=$(q "$dst" "SELECT generation FROM qn_writer")
q "$dst" "INSERT INTO qn_log_generation (value) VALUES ('\\xffeeddccbbaa99887766554433221100')" > /dev/null
broken="$work/copias/quebrada.dump.age"
cp -- "$copy" "$broken"
flip_byte "$broken" $(($(stat -c %s "$broken") - 1))
if "$here/restore.sh" "$broken" "$work/key.txt" "$dst" 2> /dev/null; then
  fail "a restauração seguiu sem a soma e sem QN_RESTORE_NO_SHA256=1"
fi
if QN_RESTORE_NO_SHA256=1 "$here/restore.sh" "$broken" "$work/key.txt" "$dst" 2> /dev/null; then
  fail "a restauração aceitou uma cópia corrompida no fim"
fi
[ "$(q "$dst" "SELECT generation FROM qn_writer")" = "$gen" ] || fail "uma restauração que falhou mudou a geração de escrita"
[ "$(q "$dst" "SELECT count(*) FROM qn_log_generation")" = "1" ] || fail "uma restauração que falhou apagou a geração do registro"
[ "$(q "$dst" "SELECT count(*) FROM qn_updates")" = "2" ] || fail "uma restauração que falhou mexeu nas atualizações"
q "$dst" "DELETE FROM qn_log_generation" > /dev/null

# 6c. Uma cópia de um banco sem qn_log_generation e sem qn_writer (um servidor de
# antes dessas migrações) volta num banco vazio, em vez de falhar no fim.
q "$QN_TEST_ADMIN_URL" "CREATE DATABASE $old_name" > /dev/null
q "$(db_url "$old_name")" "CREATE TABLE antiga (x int); INSERT INTO antiga VALUES (42);" > /dev/null
QN_BACKUP_DATABASE_URL="$(db_url "$old_name")" QN_BACKUP_AGE_RECIPIENT="$recipient" \
  QN_BACKUP_DIR="$work/antiga" "$here/backup.sh" > /dev/null
q "$QN_TEST_ADMIN_URL" "DROP DATABASE $old_name" > /dev/null
q "$QN_TEST_ADMIN_URL" "CREATE DATABASE $old_name" > /dev/null
"$here/restore.sh" "$(ls "$work"/antiga/*.dump.age)" "$work/key.txt" "$(db_url "$old_name")" > /dev/null
[ "$(q "$(db_url "$old_name")" "SELECT x FROM antiga")" = "42" ] || fail "a cópia antiga não voltou"
q "$QN_TEST_ADMIN_URL" "DROP DATABASE $old_name" > /dev/null

# 6d. A mesma cópia antiga num banco já migrado e com dados: nenhuma tabela qn_*
# do banco de antes fica (sobrando, as migrações tropeçariam ao rodar de novo), a
# qn_writer volta já acima da geração de antes, e o servidor completa as
# migrações com uma linha só em qn_writer e sobe (CodeRabbit no PR 100).
old_db=$(db_url "$old_name")
q "$QN_TEST_ADMIN_URL" "CREATE DATABASE $old_name" > /dev/null
"$here/restore.sh" "$copy" "$work/key.txt" "$old_db" > /dev/null
start_server "$old_db"
stop_server
gen=$(q "$old_db" "SELECT generation FROM qn_writer")
"$here/restore.sh" "$(ls "$work"/antiga/*.dump.age)" "$work/key.txt" "$old_db" > /dev/null
[ "$(q "$old_db" "SELECT count(*) FROM pg_tables WHERE schemaname = current_schema() AND tablename LIKE 'qn\\_%' AND tablename <> 'qn_writer'")" = "0" ] \
  || fail "ficaram tabelas do banco de antes da cópia antiga"
[ "$(q "$old_db" "SELECT x FROM antiga")" = "42" ] || fail "a cópia antiga não voltou sobre o banco migrado"
start_server "$old_db"
stop_server
[ "$(q "$old_db" "SELECT count(*) FROM qn_writer")" = "1" ] || fail "a qn_writer ficou com mais de uma linha"
[ "$(q "$old_db" "SELECT generation FROM qn_writer")" -gt "$gen" ] || fail "a geração de escrita não subiu sobre a cópia antiga"
q "$QN_TEST_ADMIN_URL" "DROP DATABASE $old_name" > /dev/null

# 7. O servidor sobe sobre os dados restaurados.
start_server "$dst"
stop_server

echo "testar-backup: ok (backup cifrado, recusas, restauração e servidor de pé)"
