#!/usr/bin/env bash
# Backup noturno do banco do Sync (fase 14, entrega 7b).
#
# Faz um pg_dump do banco, cifra com age para uma chave PÚBLICA (a chave que abre
# fica fora do servidor, guardada offline) e envia para um bucket S3 com bloqueio de
# objetos (object lock). A credencial do bucket só grava: nem ela, nem quem invadir o
# servidor, consegue apagar ou trocar uma cópia já enviada.
#
# > Analogia: um cofre de depósito noturno de banco. O lojista enfia o envelope pela
# > fenda; ele não tem a chave para tirar nada de lá, e o ladrão que roubar a loja
# > também não.
#
# A tabela qn_log_generation vai sem dados: os dados que voltarem desta cópia ganham
# uma geração nova, e cada aparelho reenvia o que a cópia não tem (protocolo 14).
#
# Variáveis:
#   QN_BACKUP_DATABASE_URL   (obrigatória) URL do Postgres, por exemplo
#                            postgres://quark:${POSTGRES_PASSWORD:?defina POSTGRES_PASSWORD}@db:5432/quark
#   QN_BACKUP_AGE_RECIPIENT  (obrigatória) uma ou mais chaves públicas age (age1...),
#                            separadas por espaço
#   QN_BACKUP_S3_BUCKET      bucket de destino; sem ele, só QN_BACKUP_DIR
#   QN_BACKUP_S3_PREFIX      pasta dentro do bucket (padrão quark-notes)
#   QN_BACKUP_S3_ENDPOINT    endereço de um S3 compatível (R2, B2, MinIO)
#   QN_BACKUP_RETAIN_DAYS    dias de retenção por objeto (modo COMPLIANCE), para
#                            provedores que aceitam; no R2, use a regra do bucket
#   QN_BACKUP_DIR            pasta local onde também deixar a cópia cifrada
#   AWS_ACCESS_KEY_ID, AWS_SECRET_ACCESS_KEY, AWS_DEFAULT_REGION: a credencial
#                            que só grava (PutObject), nunca a que apaga

set -euo pipefail

# Falha com uma linha que o log e o alerta reconhecem.
fail() {
  echo "qn_backup: FALHOU: $*" >&2
  exit 1
}

: "${QN_BACKUP_DATABASE_URL:?defina QN_BACKUP_DATABASE_URL}"
: "${QN_BACKUP_AGE_RECIPIENT:?defina QN_BACKUP_AGE_RECIPIENT (chave pública age1...)}"
if [ -z "${QN_BACKUP_S3_BUCKET:-}" ] && [ -z "${QN_BACKUP_DIR:-}" ]; then
  fail "defina QN_BACKUP_S3_BUCKET ou QN_BACKUP_DIR: a cópia precisa de um destino"
fi

# O MD5 de um arquivo em base64, como o cabeçalho Content-MD5 pede: o md5sum dá
# hexadecimal, que vira bytes pelo printf e depois base64.
md5_b64() {
  local hex
  hex=$(md5sum -- "$1" | cut -d' ' -f1)
  printf '%b' "$(printf '%s' "$hex" | sed 's/../\\x&/g')" | base64
}

# Só chaves públicas: uma chave secreta aqui abriria todas as cópias.
recipients=()
for r in $QN_BACKUP_AGE_RECIPIENT; do
  case "$r" in
    age1*) recipients+=(-r "$r") ;;
    *) fail "QN_BACKUP_AGE_RECIPIENT deve ter só chaves públicas age1..., nunca a secreta" ;;
  esac
done

stamp=$(date -u +%Y-%m-%dT%H%M%SZ)
name="quark-sync-$stamp.dump.age"
work=$(mktemp -d)
# Apaga só os arquivos deste backup, pelo nome, e a pasta vazia.
cleanup() {
  rm -f -- "$work/$name" "$work/$name.sha256"
  rmdir -- "$work" 2>/dev/null || true
}
trap cleanup EXIT

# O dump vai direto para o age: o texto do banco nunca toca o disco sem cifra.
pg_dump --dbname="$QN_BACKUP_DATABASE_URL" --format=custom --no-owner \
  --exclude-table-data=qn_log_generation \
  | age "${recipients[@]}" -o "$work/$name" \
  || fail "pg_dump ou age não terminaram"

size=$(stat -c %s "$work/$name")
# Um dump vazio cifrado tem algumas centenas de bytes; menos que isso é erro.
[ "$size" -gt 200 ] || fail "a cópia cifrada ficou pequena demais ($size bytes)"
(cd "$work" && sha256sum "$name" > "$name.sha256")
sum=$(cut -d' ' -f1 "$work/$name.sha256")

if [ -n "${QN_BACKUP_DIR:-}" ]; then
  mkdir -p -- "$QN_BACKUP_DIR"
  cp -- "$work/$name" "$work/$name.sha256" "$QN_BACKUP_DIR/"
fi

if [ -n "${QN_BACKUP_S3_BUCKET:-}" ]; then
  prefix=${QN_BACKUP_S3_PREFIX:-quark-notes}
  endpoint=()
  if [ -n "${QN_BACKUP_S3_ENDPOINT:-}" ]; then
    endpoint=(--endpoint-url "$QN_BACKUP_S3_ENDPOINT")
  fi
  lock=()
  if [ -n "${QN_BACKUP_RETAIN_DAYS:-}" ]; then
    case "$QN_BACKUP_RETAIN_DAYS" in
      *[!0-9]* | "") fail "QN_BACKUP_RETAIN_DAYS deve ser um número de dias" ;;
    esac
    until=$(date -u -d "+$QN_BACKUP_RETAIN_DAYS days" +%Y-%m-%dT%H:%M:%SZ)
    lock=(--object-lock-mode COMPLIANCE --object-lock-retain-until-date "$until")
  fi
  # Uma gravação por arquivo, sem listar nem apagar nada: a credencial só grava.
  # O Content-MD5 vai em cada envio: o S3 o exige de quem grava num bucket com
  # bloqueio de objetos, e o bucket recusa um arquivo que chegou diferente.
  aws s3api put-object "${endpoint[@]}" --bucket "$QN_BACKUP_S3_BUCKET" \
    --key "$prefix/$name" --body "$work/$name" --content-md5 "$(md5_b64 "$work/$name")" \
    --metadata "sha256=$sum" "${lock[@]}" > /dev/null \
    || fail "o envio da cópia para o bucket não terminou"
  aws s3api put-object "${endpoint[@]}" --bucket "$QN_BACKUP_S3_BUCKET" \
    --key "$prefix/$name.sha256" --body "$work/$name.sha256" \
    --content-md5 "$(md5_b64 "$work/$name.sha256")" "${lock[@]}" > /dev/null \
    || fail "o envio da soma de conferência não terminou"
fi

echo "qn_backup: ok $name ($size bytes, sha256 $sum)"
