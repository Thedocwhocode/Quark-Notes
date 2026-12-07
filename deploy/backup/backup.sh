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
#   QN_BACKUP_PART_MIB       tamanho de cada parte do envio em MiB (padrão 512,
#                            mínimo 5); a pasta temporária precisa de uma parte livre
#   AWS_ACCESS_KEY_ID, AWS_SECRET_ACCESS_KEY, AWS_DEFAULT_REGION: a credencial
#                            que só grava (PutObject, que cobre o envio em partes),
#                            nunca a que apaga. Uma regra de ciclo de vida no bucket
#                            (AbortIncompleteMultipartUpload, 1 dia) limpa um envio
#                            em partes que parou no meio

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
  rm -f -- "$work/$name" "$work/$name.sha256" "$work/parte"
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
  part_mib=${QN_BACKUP_PART_MIB:-512}
  case "$part_mib" in
    *[!0-9]* | "") fail "QN_BACKUP_PART_MIB deve ser um número de MiB" ;;
  esac
  [ "$((10#$part_mib))" -ge 5 ] || fail "QN_BACKUP_PART_MIB precisa ser 5 ou mais (o mínimo do S3)"
  part_bytes=$((10#$part_mib * 1024 * 1024))

  # Uma chamada ao S3 neste bucket, com o endereço do provedor se houver.
  s3() {
    aws s3api "${endpoint[@]}" "$@"
  }

  # Desiste do envio em partes $2 da chave $1. Sem permissão para abortar, a regra
  # de ciclo de vida do bucket limpa as partes que ficaram.
  abort_upload() {
    s3 abort-multipart-upload --bucket "$QN_BACKUP_S3_BUCKET" --key "$1" \
      --upload-id "$2" > /dev/null 2>&1 || true
    return 1
  }

  # Envia o arquivo $1 para a chave $2 em partes (envio multipart), com o resto dos
  # argumentos na criação (metadados). Uma gravação só cabe até 5 GB no S3, e o
  # banco pode passar disso; em partes, cabe até 5 TB. O bloqueio de objetos vale
  # para o objeto final, e cada parte leva o seu Content-MD5: o S3 o exige de quem
  # grava num bucket com bloqueio, e recusa uma parte que chegou diferente. Uma
  # parte de cada vez vai para o disco, nunca a cópia inteira de novo.
  #
  # > Analogia: a mudança de um piano por partes. Ele não passa inteiro pela
  # > porta; cada peça vai numerada e conferida, e só é piano de novo lá dentro.
  upload() {
    local file=$1 key=$2 id total n=0 offset=0 want etag parts=""
    shift 2
    total=$(stat -c %s -- "$file")
    id=$(s3 create-multipart-upload --bucket "$QN_BACKUP_S3_BUCKET" --key "$key" \
      "${lock[@]}" "$@" --query UploadId --output text) || return 1
    while [ "$offset" -lt "$total" ]; do
      n=$((n + 1))
      want=$((total - offset < part_bytes ? total - offset : part_bytes))
      # Uma parte que saiu curta (o disco encheu) iria com um MD5 que confere com
      # ela mesma; o tamanho é o que denuncia.
      # dd lê só esta parte, sem cano: um "tail | head" quebraria o pipefail
      # quando o head fecha a ponta antes do fim do arquivo.
      dd if="$file" of="$work/parte" bs=1M iflag=skip_bytes,count_bytes \
        skip="$offset" count="$part_bytes" status=none \
        && [ "$(stat -c %s -- "$work/parte")" -eq "$want" ] \
        || abort_upload "$key" "$id" || return 1
      etag=$(s3 upload-part --bucket "$QN_BACKUP_S3_BUCKET" --key "$key" \
        --upload-id "$id" --part-number "$n" --body "$work/parte" \
        --content-md5 "$(md5_b64 "$work/parte")" --query ETag --output text) \
        || abort_upload "$key" "$id" || return 1
      # O ETag já vem entre aspas, pronto para o JSON.
      parts+="${parts:+,}{\"ETag\":$etag,\"PartNumber\":$n}"
      offset=$((offset + part_bytes))
    done
    rm -f -- "$work/parte"
    s3 complete-multipart-upload --bucket "$QN_BACKUP_S3_BUCKET" --key "$key" \
      --upload-id "$id" --multipart-upload "{\"Parts\":[$parts]}" > /dev/null \
      || abort_upload "$key" "$id"
  }

  # Uma gravação por arquivo, sem listar nem apagar nada: a credencial só grava.
  upload "$work/$name" "$prefix/$name" --metadata "sha256=$sum" \
    || fail "o envio da cópia para o bucket não terminou"
  # A soma vai num PUT simples, só depois de a cópia terminar: num envio em
  # partes, a data que o provedor marca é a do início do envio, não a do fim, e
  # o buscar.sh precisa de uma data que diga quando a soma foi de fato gravada.
  # Assim, uma cópia começada antes de uma invasão e terminada pelo invasor com
  # outro conteúdo nunca confere com uma soma gravada antes dela.
  s3 put-object --bucket "$QN_BACKUP_S3_BUCKET" --key "$prefix/$name.sha256" \
    --body "$work/$name.sha256" --content-md5 "$(md5_b64 "$work/$name.sha256")" \
    "${lock[@]}" > /dev/null \
    || fail "o envio da soma de conferência não terminou"
fi

echo "qn_backup: ok $name ($size bytes, sha256 $sum)"
