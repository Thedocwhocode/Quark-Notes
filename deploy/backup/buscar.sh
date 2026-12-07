#!/usr/bin/env bash
# Baixa do bucket uma cópia feita por backup.sh e confere que ela é autêntica
# antes da restauração (fase 14, entrega 7b; CodeRabbit no PR 100).
#
# Uso, no seu computador (nunca na VPS), com uma credencial que só LÊ o bucket:
#   QN_RESTORE_BEFORE=2026-12-01T00:00:00Z buscar.sh NOME [VERSAO-DA-COPIA VERSAO-DA-SOMA]
#
# NOME é o nome da cópia, como quark-sync-2026-11-30T030000Z.dump.age. A cópia e o
# .sha256 dela vão para a pasta atual (ou QN_FETCH_DIR).
#
# Por que conferir: a credencial do servidor grava no bucket, e a chave pública do
# age também mora lá. Quem invadir o servidor consegue gravar uma cópia forjada,
# com uma soma que confere, sob um nome que pareça uma cópia nossa. O que ele não
# consegue é mudar o relógio do provedor: a data de gravação (LastModified) de cada
# objeto é o provedor quem marca. Por isso o script só aceita uma cópia que:
#   1. o provedor gravou ANTES de QN_RESTORE_BEFORE, o momento até o qual você
#      confia que nem o servidor nem a credencial de gravação estavam nas mãos de
#      outro (na dúvida, escolha um momento mais antigo);
#   2. o provedor gravou logo depois da hora escrita no nome (até
#      QN_BACKUP_MAX_UPLOAD_HOURS, padrão 6), como o backup.sh faz: um nome com
#      data inventada não bate com a data do provedor;
#   3. tem uma versão só, ela e a soma. Duas versões de um nome querem dizer que
#      alguém gravou por cima (ou antes) da cópia agendada: o script para e lista
#      as versões, e só segue se você disser qual é a verdadeira (VERSAO-DA-COPIA
#      e VERSAO-DA-SOMA), depois de olhar as datas;
#   4. confere com a soma sha256 baixada junto.
# Uma cópia gravada antes da invasão só pode ter vindo do backup agendado, o único
# que tinha a credencial; o que o invasor grava depois sempre leva uma data
# posterior à invasão.
#
# > Analogia: o carimbo do correio. Qualquer um pode escrever uma data no
# > envelope, mas o carimbo é do correio; uma carta carimbada antes do roubo da
# > chave do escritório só pode ter sido postada por quem tinha a chave.
#
# No R2 (Cloudflare), que não guarda versões, defina QN_BACKUP_NO_VERSIONS=1: lá
# é a regra de bloqueio do bucket (bucket lock) que impede gravar por cima, e o
# provedor recusa com 409 qualquer gravação num nome que já existe. Confira antes,
# no painel ou com "wrangler r2 bucket lock list", que uma regra cobre o prefixo
# das cópias; sem ela, o R2 aceitaria a troca, e o script não tem como ver isso.
#
# Variáveis:
#   QN_RESTORE_BEFORE           (obrigatória) data e hora UTC, como 2026-12-01T00:00:00Z
#   QN_BACKUP_S3_BUCKET         (obrigatória) o bucket das cópias
#   QN_BACKUP_S3_PREFIX         pasta dentro do bucket (padrão quark-notes)
#   QN_BACKUP_S3_ENDPOINT       endereço de um S3 compatível (R2, B2, MinIO)
#   QN_BACKUP_NO_VERSIONS       1 no R2 (sem versões, com bloqueio do bucket)
#   QN_BACKUP_MAX_UPLOAD_HOURS  quanto o envio pode levar depois da hora do nome (6)
#   QN_FETCH_DIR                pasta de destino (padrão: a atual)
#   AWS_ACCESS_KEY_ID, AWS_SECRET_ACCESS_KEY, AWS_DEFAULT_REGION: uma credencial
#                               que só lê o bucket, guardada fora do servidor

set -euo pipefail

# Falha com uma linha clara.
fail() {
  echo "qn_buscar: FALHOU: $*" >&2
  exit 1
}

[ "$#" -eq 1 ] || [ "$#" -eq 3 ] || fail "uso: buscar.sh NOME [VERSAO-DA-COPIA VERSAO-DA-SOMA]"
name=$1
want_copy=${2:-}
want_sum=${3:-}
: "${QN_RESTORE_BEFORE:?defina QN_RESTORE_BEFORE (até quando o servidor era confiável, em UTC)}"
: "${QN_BACKUP_S3_BUCKET:?defina QN_BACKUP_S3_BUCKET}"
prefix=${QN_BACKUP_S3_PREFIX:-quark-notes}
dest=${QN_FETCH_DIR:-.}
max_hours=${QN_BACKUP_MAX_UPLOAD_HOURS:-6}
case "$max_hours" in
  *[!0-9]* | "") fail "QN_BACKUP_MAX_UPLOAD_HOURS deve ser um número de horas" ;;
esac

# Só o formato que o backup.sh grava: um nome com barra ou espaço não chega ao
# bucket nem ao disco.
[[ "$name" =~ ^quark-sync-([0-9]{4}-[0-9]{2}-[0-9]{2})T([0-9]{2})([0-9]{2})([0-9]{2})Z\.dump\.age$ ]] \
  || fail "nome fora do formato quark-sync-AAAA-MM-DDTHHMMSSZ.dump.age: $name"
named=$(date -u -d "${BASH_REMATCH[1]} ${BASH_REMATCH[2]}:${BASH_REMATCH[3]}:${BASH_REMATCH[4]}" +%s) \
  || fail "a data do nome não existe: $name"
before=$(date -u -d "$QN_RESTORE_BEFORE" +%s) || fail "QN_RESTORE_BEFORE não é uma data: $QN_RESTORE_BEFORE"

endpoint=()
if [ -n "${QN_BACKUP_S3_ENDPOINT:-}" ]; then
  endpoint=(--endpoint-url "$QN_BACKUP_S3_ENDPOINT")
fi

# Uma chamada ao S3 neste bucket, com o endereço do provedor se houver.
s3() {
  aws s3api "${endpoint[@]}" "$@"
}

# A versão de $1 a baixar, conferida, no stdout ("" no R2). $2 é a versão que o
# operador escolheu, se escolheu. Para quando o objeto falta, tem mais de uma
# versão sem escolha, ou o provedor o gravou fora da janela que a autenticidade
# pede (ver o começo do arquivo).
check_object() {
  local key=$1 chosen=$2 rows count when version
  if [ "${QN_BACKUP_NO_VERSIONS:-}" = "1" ]; then
    [ -z "$chosen" ] || fail "no R2 não há versões a escolher"
    when=$(s3 head-object --bucket "$QN_BACKUP_S3_BUCKET" --key "$key" \
      --query LastModified --output text) || fail "não achei $key no bucket"
    version=""
  else
    # Uma linha por versão (a data do provedor, um tab e o id), só desta chave
    # exata: o --prefix também traz nomes mais longos.
    rows=$(s3 list-object-versions --bucket "$QN_BACKUP_S3_BUCKET" --prefix "$key" \
      --output json \
      | python3 -I -c '
import json, sys
key = sys.argv[1]
data = json.load(sys.stdin)
for v in data.get("Versions") or []:
    if v.get("Key") == key:
        print(v["LastModified"] + "\t" + v["VersionId"])
for m in data.get("DeleteMarkers") or []:
    if m.get("Key") == key:
        print(m["LastModified"] + "\tapagado")
' "$key") || fail "não consegui listar as versões de $key (no R2, use QN_BACKUP_NO_VERSIONS=1)"
    count=$(printf '%s\n' "$rows" | grep -c . || true)
    [ "$count" -ge 1 ] || fail "não achei $key no bucket"
    if [ -n "$chosen" ]; then
      when=$(printf '%s\n' "$rows" | awk -F'\t' -v v="$chosen" '$2 == v { print $1 }')
      [ -n "$when" ] || fail "$key não tem a versão $chosen"
      version=$chosen
    elif [ "$count" -eq 1 ]; then
      when=$(printf '%s\n' "$rows" | cut -f1)
      version=$(printf '%s\n' "$rows" | cut -f2)
    else
      {
        echo "qn_buscar: $key tem $count versões; alguém gravou por cima ou antes da cópia agendada:"
        printf '%s\n' "$rows" | sed 's/^/  /'
        echo "qn_buscar: escolha a verdadeira pela data (a do backup agendado, antes da invasão) e rode de novo com as versões da cópia e da soma."
      } >&2
      exit 1
    fi
    [ "$version" != "apagado" ] || fail "a versão escolhida de $key é uma marca de apagado"
  fi
  local at
  at=$(date -u -d "$when" +%s) || fail "data do provedor ilegível para $key: $when"
  [ "$at" -lt "$before" ] \
    || fail "o provedor gravou $key em $when, depois de QN_RESTORE_BEFORE ($QN_RESTORE_BEFORE): pode ser do invasor"
  [ "$at" -ge $((named - 60)) ] && [ "$at" -le $((named + max_hours * 3600)) ] \
    || fail "o provedor gravou $key em $when, longe da hora do nome: um nome com data inventada"
  printf '%s\n' "$version"
}

# Baixa $1 (na versão $2, se houver) para o arquivo $3.
download() {
  local version=()
  [ -z "$2" ] || version=(--version-id "$2")
  s3 get-object --bucket "$QN_BACKUP_S3_BUCKET" --key "$1" "${version[@]}" "$3" > /dev/null \
    || fail "o download de $1 não terminou"
}

copy_version=$(check_object "$prefix/$name" "$want_copy")
sum_version=$(check_object "$prefix/$name.sha256" "$want_sum")
mkdir -p -- "$dest"
download "$prefix/$name" "$copy_version" "$dest/$name"
download "$prefix/$name.sha256" "$sum_version" "$dest/$name.sha256"
expected=$(cut -d' ' -f1 "$dest/$name.sha256")
actual=$(sha256sum -- "$dest/$name" | cut -d' ' -f1)
[ "$expected" = "$actual" ] || fail "a soma sha256 não confere: a cópia mudou ou veio incompleta"
echo "qn_buscar: ok $name (gravada pelo provedor antes de $QN_RESTORE_BEFORE, versão única ou escolhida, soma confere)"
