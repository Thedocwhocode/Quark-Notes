# syntax=docker/dockerfile:1
# Backup noturno do banco do Sync (fase 14, entrega 7b): pg_dump, cifra com age
# para uma chave pública e envio para um bucket S3 com bloqueio de objetos.
# Build a partir da raiz do repositório:
#   docker build -f deploy/backup/Dockerfile -t quark-notes-backup .
#
# Mesma versão do Postgres do compose (17), para o pg_dump ler o banco.
FROM postgres:17-bookworm

# age cifra, awscli envia; nada além disso.
RUN apt-get update \
 && apt-get install -y --no-install-recommends age awscli ca-certificates \
 && rm -rf /var/lib/apt/lists/*

COPY deploy/backup/backup.sh /usr/local/bin/qn-backup
COPY deploy/backup/restore.sh /usr/local/bin/qn-restore
# Para o operador, no computador dele: baixa e confere uma cópia do bucket.
COPY deploy/backup/buscar.sh /usr/local/bin/qn-buscar

# Sem privilégios: o usuário postgres da imagem, que não é dono de banco nenhum aqui.
USER postgres
WORKDIR /tmp

# Uma cópia ao subir e depois a cada QN_BACKUP_EVERY_HOURS horas (padrão 24). Uma
# falha fica no log com "qn_backup: FALHOU" e a próxima tentativa segue no horário.
# Um intervalo que não seja um número inteiro de horas, de 1 a 9999, para o
# serviço com uma linha clara, em vez de um laço que copia sem parar ou nunca.
ENTRYPOINT ["bash", "-c", "h=${QN_BACKUP_EVERY_HOURS:-24}; if [[ ! $h =~ ^[0-9]{1,4}$ ]] || (( 10#$h == 0 )); then echo \"qn_backup: FALHOU: QN_BACKUP_EVERY_HOURS precisa ser um número inteiro de horas, de 1 a 9999 (veio '$h')\" >&2; exit 1; fi; while :; do qn-backup || true; sleep $(( 10#$h * 3600 )); done"]
