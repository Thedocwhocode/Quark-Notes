#!/usr/bin/env bash
# Restaura no banco do Sync uma cópia feita por backup.sh (fase 14, entrega 7b).
#
# Uso:
#   restore.sh ARQUIVO.dump.age CHAVE-AGE-SECRETA URL-DO-BANCO
#
# A chave secreta é a que fica offline (num pendrive, num gerenciador de senhas);
# ela nunca mora no servidor. Rode com o serviço do Sync PARADO: o script recusa
# um banco com outras conexões abertas e, durante a restauração inteira, segura a
# trava que um servidor do Sync precisa para subir.
#
# O que ele faz, na ordem:
#   1. confere a soma sha256 do arquivo .sha256 ao lado; sem ele, para (a não ser
#      com QN_RESTORE_NO_SHA256=1, que diz de propósito que a soma não foi
#      conferida). Baixe a cópia com buscar.sh, que confere também que ela é
#      autêntica (gravada pelo provedor antes da invasão);
#   2. apaga TODAS as tabelas qn_* do banco, inclusive as que a cópia não tem,
#      e restaura a cópia com pg_restore: o banco fica igual à cópia, sem sobras;
#   3. deixa a tabela qn_log_generation vazia, para os dados ganharem geração nova;
#   4. sobe a geração de escrita (qn_writer) acima da de antes, para que um
#      servidor antigo ainda vivo não escreva por cima da cópia.
# Uma cópia de um servidor anterior à migração 13 (sem qn_log_generation) ou à
# trava de escrita (sem qn_writer) também volta, num banco vazio ou num já migrado
# e com dados: o passo 2 tira as tabelas mais novas que a cópia não tem (sobrando,
# elas fariam as migrações tropeçarem ao rodar de novo), o passo 3 pula a tabela
# que não existe, o passo 4 cria a qn_writer já com a geração nova, e o servidor,
# ao subir, completa as migrações (a tabela da geração nasce vazia, o que dá aos
# dados uma geração nova do mesmo jeito).
#
# > Analogia: mudar para a casa da planta antiga. Primeiro se esvazia a casa
# > inteira, até o cômodo que a planta antiga nem tinha; depois os móveis entram
# > pela planta, e a reforma (as migrações) refaz os cômodos novos do zero.
#
# Os passos 2 a 4 vão numa transação só: se qualquer um falha (a cópia corrompida
# no meio, o disco cheio), o banco fica exatamente como estava antes, com a
# geração de escrita de antes, e tentar de novo parte do mesmo ponto.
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
elif [ "${QN_RESTORE_NO_SHA256:-}" = "1" ]; then
  echo "qn_restore: aviso: sem $file.sha256 ao lado, a soma NÃO foi conferida (QN_RESTORE_NO_SHA256=1)" >&2
else
  fail "sem $file.sha256 ao lado; baixe a cópia com buscar.sh, ou defina QN_RESTORE_NO_SHA256=1 para restaurar sem conferir"
fi

# Uma consulta no banco de destino, com a resposta crua (sem cabeçalho).
psql_q() {
  psql --dbname="$url" -v ON_ERROR_STOP=1 -X -q -t -A -c "$1"
}

# Ninguém mais conectado: um servidor vivo guardaria em memória o que a cópia
# desfaz, e escreveria por cima dela.
others=$(psql_q "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND backend_type = 'client backend' AND pid <> pg_backend_pid()")
[ "$others" = "0" ] || fail "há $others outras conexões neste banco; pare o serviço do Sync antes"

# A chave da trava de quem escreve no banco ("QNSYNC" em ASCII), a mesma do servidor;
# um teste do servidor confere que as duas não se separam.
writer_lock=89396847660611
# E a do esquema ("QNMIGR"), que o servidor segura enquanto lê a versão do banco e
# roda as migrações: um servidor que suba no meio espera a restauração acabar e
# migra o banco restaurado, em vez de ler a versão do banco que está sendo trocado
# e pular os passos de que uma cópia mais antiga ainda precisa.
schema_lock=89396745946962

# O SQL da cópia (pg_restore -f -) e os dois ajustes de geração vão juntos para um
# só psql em --single-transaction: tudo é gravado junto, ou nada. Se age ou
# pg_restore falham, o que chega ao psql termina num erro de propósito, que desfaz
# a transação inteira (uma cópia cortada no meio nunca vira meia restauração).
#
# > Analogia: trocar todas as páginas do livro-caixa de uma vez, por baixo de
# > um pano. Ou o livro novo aparece inteiro, ou o velho continua lá intacto.
#
# O primeiro comando da transação toma a mesma trava do servidor do Sync
# (claim_sole_writer em crates/qn-sync-server/src/pg.rs, a chave "QNSYNC") até o
# fim: um servidor que suba no meio da restauração não consegue a trava e para,
# em vez de escrever no banco antes de a geração nova chegar. E se um servidor já
# a tem (subiu depois da conferência de conexões acima), a restauração desiste.
{
  printf '%s\n' "DO \$\$ BEGIN IF NOT pg_try_advisory_xact_lock($writer_lock) THEN RAISE EXCEPTION 'um servidor do Sync está usando este banco; pare todos antes de restaurar'; END IF; END \$\$;"
  printf '%s\n' "DO \$\$ BEGIN IF NOT pg_try_advisory_xact_lock($schema_lock) THEN RAISE EXCEPTION 'um servidor do Sync está migrando este banco; espere ele terminar e pare-o antes de restaurar'; END IF; END \$\$;"
  # A geração de escrita de antes, lida só agora, com as duas travas na mão: um
  # servidor que tomou a trava entre a conferência de conexões e este ponto (e
  # caiu) já subiu a geração, e a restauração precisa ficar acima dela, senão a
  # conferência de geração desse servidor aceitaria escritas no banco restaurado
  # até ele perceber que perdeu a sessão (CodeRabbit no PR 100). Fica numa tabela
  # temporária da transação, que o DROP das tabelas qn_* abaixo não alcança.
  printf '%s\n' "CREATE TEMP TABLE restore_before ON COMMIT DROP AS SELECT 0::bigint AS g;"
  printf '%s\n' "DO \$\$ BEGIN IF to_regclass('qn_writer') IS NOT NULL THEN UPDATE restore_before SET g = (SELECT COALESCE(max(generation), 0) FROM qn_writer); END IF; END \$\$;"
  # Passo 2: nenhuma tabela qn_* do banco de antes fica. pg_restore --clean só
  # apaga o que a cópia tem; uma tabela mais nova que ela sobraria com as linhas e
  # colunas de depois, e a migração que a cria de novo tropeçaria nela (uma
  # segunda linha em qn_writer, uma coluna que já existe em qn_deleted_docs). Os
  # avisos de cada DROP em cascata ficam de fora do log (client_min_messages).
  printf '%s\n' "SET LOCAL client_min_messages = warning;"
  printf '%s\n' "DO \$\$ DECLARE t text; BEGIN FOR t IN SELECT tablename FROM pg_tables WHERE schemaname = current_schema() AND tablename LIKE 'qn\\_%' LOOP EXECUTE format('DROP TABLE %I CASCADE', t); END LOOP; END \$\$;"
  if age -d -i "$identity" "$file" | pg_restore --clean --if-exists --no-owner -f -; then
    # O SQL do pg_dump esvazia o search_path; o RESET o devolve ao do usuário,
    # onde o servidor criou as tabelas.
    # Cada tabela só se existir (uma cópia de antes da migração 13 não tem a
    # qn_log_generation): o PL/pgSQL só procura a tabela de um comando quando
    # chega nele. Sem qn_writer (uma cópia de antes da trava de escrita), ela
    # nasce aqui já acima da geração de antes, como o servidor a cria; a migração
    # dele só põe a linha inicial quando a tabela está vazia.
    printf '%s\n' \
      "RESET search_path;" \
      "DO \$\$ BEGIN" \
      "  IF to_regclass('qn_log_generation') IS NOT NULL THEN DELETE FROM qn_log_generation; END IF;" \
      "  IF to_regclass('qn_writer') IS NOT NULL THEN UPDATE qn_writer SET generation = GREATEST(generation, (SELECT g FROM pg_temp.restore_before)) + 1;" \
      "  ELSE CREATE TABLE qn_writer (generation BIGINT NOT NULL); INSERT INTO qn_writer (generation) SELECT g + 1 FROM pg_temp.restore_before; END IF;" \
      "END \$\$;"
  else
    printf '%s\n' "DO \$\$ BEGIN RAISE EXCEPTION 'age ou pg_restore não terminaram'; END \$\$;"
  fi
} | psql --dbname="$url" -v ON_ERROR_STOP=1 -X -q --single-transaction > /dev/null \
  || fail "a restauração não terminou; o banco ficou como estava"

echo "qn_restore: ok. Suba o serviço do Sync; os aparelhos reenviam o que a cópia não tem."
