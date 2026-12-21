# Ambiente de teste do Sync na VPS

Este é o roteiro da **fase 0** do [plano de maturidade](../docs/PLANO-DE-MATURIDADE.md):
colocar o servidor de sincronização numa VPS de verdade, com Postgres, TLS e backup,
antes de qualquer usuário externo.

> **Analogia.** É o ensaio geral do teatro: mesmo palco, mesma luz, plateia vazia.
> O que quebrar aqui quebra sem ninguém ver.

## O que tem nesta pasta

| Arquivo | Para que serve |
|---|---|
| `Dockerfile` | Compila o `qn-sync-server` e gera uma imagem pequena, com usuário sem privilégios e checagem de saúde |
| `docker-compose.yml` | Sobe o servidor e um Postgres 17 numa rede interna; o banco nunca fica exposto. Com o perfil `backup`, sobe também o backup imutável |
| `backup/` | Backup cifrado e imutável (`backup.sh`), restauração (`restore.sh`), o ensaio dos dois (`testar.sh`) e a imagem que roda o backup uma vez por dia |
| `sync.env.example` | Modelo das variáveis; a versão preenchida nunca entra no git |

O `.dockerignore` na raiz do repositório deixa de fora `target/`, `node_modules/`, o
frontend e o motor, então o contexto do build fica pequeno.

## Testar no seu computador

Com o Docker instalado, a partir da raiz do repositório:

```bash
cp deploy/sync.env.example deploy/.env
# edite deploy/.env e preencha POSTGRES_PASSWORD (openssl rand -base64 32)
docker network create dokploy-network   # só na primeira vez, fora do Dokploy
docker compose -f deploy/docker-compose.yml up --build -d
docker compose -f deploy/docker-compose.yml ps    # "sync" deve aparecer como healthy
```

O servidor não publica porta no host: no Dokploy quem fala com ele é o Traefik. Para
olhar a checagem de saúde localmente, rode
`docker compose -f deploy/docker-compose.yml exec sync bash -c 'exec 3<>/dev/tcp/127.0.0.1/8787; printf "GET /health HTTP/1.0\r\n\r\n" >&3; cat <&3'`.

## Subir no Dokploy

1. **Projeto.** No painel do Dokploy, crie um projeto (por exemplo `quark-notes`) e,
   dentro dele, um serviço do tipo **Compose**.
2. **Origem.** Aponte para o repositório `Thedocwhocode/Quark-Notes`, ramo `main`, e
   informe `deploy/docker-compose.yml` como caminho do compose.
3. **Variáveis.** Na aba de ambiente, cadastre `POSTGRES_PASSWORD` (gerada com
   `openssl rand -base64 32`) e, se quiser, `QN_SERVER_NAME`. Se você usa o OpenBao
   como nos outros projetos, guarde a senha lá e referencie pelo provedor do Dokploy.
   Nunca coloque o valor no repositório.
4. **Domínio.** Na aba de domínios, ligue um subdomínio de teste (por exemplo
   `sync-teste.<seu-domínio>`) ao serviço `sync`, porta `8787`, com HTTPS e
   certificado do Let's Encrypt. O Traefik cuida do TLS e do WebSocket.
5. **Deploy.** Clique em *Deploy* e acompanhe o log até o `sync` aparecer como saudável.
6. **Conferir.** Abra `https://sync-teste.<seu-domínio>/health`: a resposta deve ser `ok`.
   No app desktop, aponte a sincronização para `wss://sync-teste.<seu-domínio>/v1/sync`.

## Backup imutável do Postgres

O volume `quark-pg` guarda os dados cifrados das notas (o servidor nunca vê texto em
claro). Mesmo assim, perder o volume, ou um invasor apagar o banco, é perder o que o
servidor guarda. O serviço `backup` deste compose resolve as duas coisas: uma vez por
dia faz um `pg_dump`, cifra a cópia com o [age](https://age-encryption.org) para uma
chave **pública** e a envia para um bucket S3 com **bloqueio de objetos** (*object
lock*). A chave que abre fica fora do servidor, e a credencial do bucket só grava:
quem invadir a VPS não lê as cópias, não as troca e não as apaga.

> **Analogia.** É o cofre de depósito noturno do banco. O lojista enfia o envelope
> pela fenda, mas não tem a chave para tirar nada de lá; o ladrão que assaltar a loja
> também não tem.

### Preparar uma vez

1. **A chave, longe do servidor.** Num computador seu (não na VPS), rode
   `age-keygen -o quark-backup.key`. O arquivo guarda a chave secreta: imprima-o ou
   copie-o para um pendrive guardado e para o seu gerenciador de senhas. A linha
   `# public key: age1...` é a chave pública, a única que vai para o servidor. Sem a
   secreta, nenhuma cópia abre; por isso guarde duas cópias dela, em lugares
   diferentes. Para que duas pessoas possam abrir, gere uma chave para cada uma e
   ponha as duas públicas em `QN_BACKUP_AGE_RECIPIENT`, separadas por espaço.
2. **O bucket com bloqueio.** Crie um bucket só para isto num S3 compatível
   (Cloudflare R2, Backblaze B2, AWS S3) com bloqueio de objetos ligado e retenção
   padrão de 30 dias. No R2, a retenção é uma regra do bucket (*Bucket lock rules*);
   no B2 e no S3, ligue o *object lock* ao criar o bucket e, se quiser, defina também
   `QN_BACKUP_RETAIN_DAYS`, que pede a retenção em modo `COMPLIANCE` a cada cópia.
3. **A credencial que só grava.** Crie uma chave de acesso limitada a esse bucket e
   à permissão de gravar objetos (`PutObject`), sem listar, ler nem apagar. No R2, é
   um token de API com *Object Read & Write* restrito ao bucket, e é o bloqueio do
   bucket que impede o apagamento; no S3, uma política com só `s3:PutObject` (e
   `s3:PutObjectRetention`, se usar `QN_BACKUP_RETAIN_DAYS`).
4. **As variáveis.** Cadastre no Dokploy (ou no OpenBao) as variáveis da tabela
   abaixo e acrescente `COMPOSE_PROFILES=backup`, que liga o serviço. Sem esse
   perfil, o serviço `backup` não sobe.

### Conferir

- O log do serviço `backup` termina cada rodada com `qn_backup: ok` e o nome da
  cópia, ou com `qn_backup: FALHOU:` e o motivo. Um dia sem `qn_backup: ok` é um
  alerta: veja o [roteiro de incidente](../docs/ROTEIRO-DE-INCIDENTE.md).
- No bucket, cada cópia vem com um `.sha256` ao lado, para conferir que nada mudou.
- O ensaio completo roda no CI a cada PR (`deploy/backup/testar.sh`): faz um backup,
  confere que a cópia não traz nenhum texto do banco em claro, que uma chave secreta
  no lugar da pública é recusada, que uma cópia adulterada é recusada, que uma
  restauração que falha no meio deixa o banco como estava, que restaurar num banco
  limpo traz os mesmos dados e deixa o servidor subir sobre eles, que uma cópia de
  um servidor antigo também volta, que uma cópia maior que uma parte vai a um S3 de
  teste em partes e volta igual, e que o `buscar.sh` recusa uma cópia gravada
  depois do momento de confiança, um nome com duas versões e um nome com data
  inventada.
- Uma cópia vai ao bucket em partes de 512 MiB (`QN_BACKUP_PART_MIB`): uma gravação
  só no S3 cabe até 5 GB, e o banco pode passar disso. Cada parte leva a sua soma
  MD5 e o bloqueio vale para a cópia inteira. Ponha no bucket uma regra de ciclo de
  vida que apague envios em partes incompletos depois de 1 dia
  (*AbortIncompleteMultipartUpload*): a credencial que só grava não consegue apagar
  as partes de um envio que parou no meio.
- O bloqueio guarda cada **versão** de um arquivo até a data dela: nem a credencial
  do servidor nem quem a roubar apaga essa versão antes da hora. Mas essa credencial
  grava, e a chave pública do age mora no servidor: quem o invadir pode gravar uma
  versão nova por cima de um nome, ou uma cópia forjada (com a soma que confere) sob
  um nome novo. O que ninguém forja é a data em que o **provedor** gravou cada
  objeto. Por isso a restauração só usa uma cópia que o `buscar.sh` aceita: gravada
  pelo provedor antes do momento até o qual você confia no servidor, logo depois da
  hora escrita no nome, numa versão só e com a soma que confere (veja "Restaurar").

### Restaurar

O roteiro completo, com o que avisar às pessoas, está em
[Restaurar o backup](../docs/ROTEIRO-DE-INCIDENTE.md#restaurar-o-backup). Em resumo:

Os passos 2 a 5 rodam **na VPS**, por SSH, porque o banco só existe na rede
interna do compose (ele nunca fica exposto). Um `docker compose` rodado no seu
computador falaria com um banco local, não com o de produção.

1. **No seu computador**, com uma credencial sua que só **lê** o bucket (nunca a do
   servidor), baixe e confira a cópia mais recente de antes do problema com o
   `buscar.sh` (precisa de `aws`, `python3` e das versões GNU de `date` e
   `sha256sum`: no macOS, as do Homebrew `coreutils` com o `gnubin` à frente no
   `PATH`; ou rode-o na imagem do backup, como `qn-buscar`, logo abaixo). Em `QN_RESTORE_BEFORE`, ponha o momento mais antigo em que o
   servidor ou a credencial dele podem ter caído em outras mãos; na dúvida, um
   momento anterior:

   O seu computador não lê o `sync.env` da VPS: passe a ele as mesmas
   `QN_BACKUP_S3_BUCKET`, `QN_BACKUP_S3_ENDPOINT` (no B2, no R2 ou num MinIO; sem
   ela o `aws` procura o bucket na AWS) e `QN_BACKUP_S3_PREFIX` (quando não for o
   padrão, `quark-notes`), além da sua credencial de leitura:

   ```bash
   export AWS_ACCESS_KEY_ID=... AWS_SECRET_ACCESS_KEY=... AWS_DEFAULT_REGION=...
   QN_RESTORE_BEFORE=2026-12-01T00:00:00Z QN_BACKUP_S3_BUCKET=SEU-BUCKET \
     QN_BACKUP_S3_ENDPOINT=https://s3.us-west-004.backblazeb2.com \
     deploy/backup/buscar.sh quark-sync-AAAA-MM-DDTHHMMSSZ.dump.age
   ```

   Ou, sem instalar nada além do Docker, na imagem do backup (a cópia fica na
   pasta `copia/`, com o seu usuário como dono):

   ```bash
   docker build -f deploy/backup/Dockerfile -t quark-notes-backup .
   mkdir -p copia
   docker run --rm --user "$(id -u):$(id -g)" -e HOME=/tmp -v "$PWD/copia:/out" -w /out \
     -e AWS_ACCESS_KEY_ID -e AWS_SECRET_ACCESS_KEY -e AWS_DEFAULT_REGION \
     -e QN_RESTORE_BEFORE=2026-12-01T00:00:00Z -e QN_BACKUP_S3_BUCKET=SEU-BUCKET \
     -e QN_BACKUP_S3_ENDPOINT=https://s3.us-west-004.backblazeb2.com \
     --entrypoint qn-buscar quark-notes-backup quark-sync-AAAA-MM-DDTHHMMSSZ.dump.age
   ```

   (Na AWS, deixe `QN_BACKUP_S3_ENDPOINT` de fora.) O Docker não repassa as
   variáveis do seu terminal sozinho: com um prefixo fora do padrão, ou no R2, junte
   ao `docker run` `-e QN_BACKUP_S3_PREFIX=SEU-PREFIXO` e `-e QN_BACKUP_NO_VERSIONS=1`,
   ou ele procura no prefixo padrão e pede versões que o R2 não guarda. Ele baixa a cópia e o
   `.sha256`, cada um exatamente na versão que conferiu, e para se o provedor gravou
   qualquer um dos dois depois desse momento, longe da hora do nome (uma data
   inventada) ou em mais de uma versão, e também se o bucket não guarda versões (a
   versão aparece como `null`: ligue o versionamento). Duas versões num nome podem
   ser obra de alguém com a credencial do servidor (trate como incidente), ou de
   duas cópias rodadas no mesmo segundo, como um backup manual junto do agendado. Ele lista as
   versões da cópia e as da soma, de uma vez; só siga escolhendo a verdadeira de
   cada uma pela data do provedor (`buscar.sh NOME VERSAO-DA-COPIA VERSAO-DA-SOMA`;
   quando só uma das duas tem várias versões, o script mostra a versão única da
   outra; passe-a, ou `""` no lugar dela).

   **No R2**, que não guarda versões, confirme antes que a regra de bloqueio do
   bucket cobre o prefixo das cópias e que o prazo dela alcança a cópia que você
   vai baixar (`npx wrangler r2 bucket lock list SEU-BUCKET`, ou o painel): é ela
   que recusa, com 409, qualquer gravação num nome que já existe, mas só dentro do
   prazo; uma cópia mais velha que ele pode ter sido trocada. Depois rode o
   `buscar.sh` com `QN_BACKUP_NO_VERSIONS=1` e `QN_BACKUP_S3_ENDPOINT` apontando
   para o R2; ele lê a data e a etiqueta (ETag) do provedor sem pedir versões, e o
   download leva essa etiqueta, então um arquivo trocado entre a conferência e o
   download é recusado. Num provedor sem versões e sem essa regra, nada impede a
   troca de uma cópia antes da conferência, e o script não tem como perceber.

   Leve a cópia e a chave para a VPS numa pasta só sua, que some no fim, e anote o
   caminho que aparece:

   ```bash
   pasta=$(ssh vps 'mktemp -d') && echo "$pasta"    # nasce só do seu usuário (700)
   scp quark-sync-AAAA-MM-DDTHHMMSSZ.dump.age* quark-backup.key "vps:${pasta:?}/"
   ```

   Se a cópia veio pelo Docker, ela está na pasta `copia/`; troque a linha do `scp`
   por esta:

   ```bash
   scp copia/quark-sync-AAAA-MM-DDTHHMMSSZ.dump.age* quark-backup.key "vps:${pasta:?}/"
   ```

   A chave secreta passa pela VPS durante a restauração: quem controlar a VPS nessa
   hora a leva, e com ela abre todas as cópias. Restaure numa VPS limpa (refeita
   depois da invasão), nunca na que foi invadida; o passo 5 tira a chave de lá.
2. **Na VPS** (`ssh vps`), a sessão nova não conhece a variável do seu computador:
   defina `pasta` com o caminho anotado no passo 1. Os comandos abaixo usam
   `${pasta:?}`, que para com um erro se ela estiver vazia, em vez de apontar para
   a raiz do disco:

   ```bash
   pasta=/tmp/tmp.XXXXXXXXXX    # o caminho que o passo 1 mostrou
   ls -- "${pasta:?}"           # a cópia, o .sha256 e a chave
   ```

   Ache o projeto do compose que o Dokploy subiu: o `docker compose ls` mostra o
   nome (`NAME`) e o arquivo (`CONFIG FILES`). Use os dois em todos os comandos
   abaixo, para falar com os mesmos contêineres e a mesma rede. Pare **todo**
   servidor do Sync que use este banco: o `sync` deste projeto
   (`docker compose -p NOME -f ARQUIVO stop sync`, ou "Stop" no painel do Dokploy) e
   qualquer outro que aponte para ele (um deploy antigo, uma segunda réplica, um de
   teste). A restauração recusa um banco com outras conexões abertas e, do começo
   ao fim, segura as travas que um servidor precisa para subir: um que suba no meio
   espera ela acabar, e só então completa as migrações do banco restaurado e passa
   a gravar. A espera vai até 30 minutos; se a restauração demorar mais, esse
   servidor para com um erro no log, e basta subi-lo de novo quando ela terminar.
3. **Na VPS**, rode `qn-restore` na imagem do backup, com a cópia, a chave e a URL
   do banco. O `--user` faz o contêiner rodar com o seu usuário, que lê a chave
   guardada só para você; sem ele, o script para e diz que não lê o arquivo. A
   senha do banco vem de `POSTGRES_PASSWORD`, a mesma cadastrada no Dokploy,
   definida no seu terminal (nunca escrita no comando):

   ```bash
   docker compose -p NOME -f ARQUIVO --profile backup run --rm \
     --user "$(id -u):$(id -g)" \
     -v "${pasta:?}:/restaurar:ro" --entrypoint qn-restore backup \
     /restaurar/quark-sync-AAAA-MM-DDTHHMMSSZ.dump.age /restaurar/quark-backup.key \
     "postgres://quark:${POSTGRES_PASSWORD:?defina POSTGRES_PASSWORD}@db:5432/quark"
   ```

   Sem o `.sha256` ao lado da cópia, o `qn-restore` para (a não ser com
   `QN_RESTORE_NO_SHA256=1`, que diz de propósito que a soma não foi conferida). A
   restauração é uma transação só: se ela falha no meio (uma cópia cortada, o
   disco cheio), o banco fica exatamente como estava, e tentar de novo parte do
   mesmo ponto.
4. **Na VPS**, suba o `sync` de novo (`docker compose -p NOME -f ARQUIVO start sync`).
   Ele recebe uma geração nova do registro, e cada aparelho, ao entrar, percebe a
   troca e reenvia sozinho o que tinha e a cópia não tem.
5. **Na VPS, tire a chave e a cópia**, pelo nome, e a pasta vazia:

   ```bash
   shred -u -- "${pasta:?}"/quark-sync-*.dump.age* "${pasta:?}"/quark-backup.key \
     && rmdir -- "${pasta:?}"
   ```

   No seu computador, apague a cópia baixada.

## Pronto quando

- [ ] Dois aparelhos diferentes editam a mesma nota pela internet.
- [ ] O servidor reinicia (`docker compose restart sync`) sem perder nada.
- [ ] O serviço `backup` grava uma cópia cifrada por dia no bucket com bloqueio, e
      uma delas é restaurada (com `qn-restore`) num banco limpo, com dois aparelhos
      voltando a sincronizar e um aparelho novo lendo as notas.
- [ ] O teste de penetração local (`scripts/seguranca`) passa também contra o
      endereço da VPS.

## Variáveis

| Variável | Padrão | O que faz |
|---|---|---|
| `POSTGRES_PASSWORD` | (obrigatória) | Senha do usuário `quark` no Postgres |
| `QN_SERVER_NAME` | `quark-notes-teste` | Nome assinado em cada login; os aparelhos conferem |
| `QN_CLIENT_IP_HEADER` | `X-Forwarded-For` | Cabeçalho com o endereço real do cliente, preenchido pelo Traefik |
| `RUST_LOG` | `info` | Nível de log do servidor; o registro de segurança sai com o alvo `qn_security`. A linha de conta apagada (`qn_security::account_deleted`) sai sempre, qualquer que seja o nível |
| `QN_ADMIN_BIND` | `127.0.0.1:9787` (no compose) | Página interna com os contadores de segurança (`/metrics`), só dentro do contêiner; o que fazer com um alerta está no [roteiro de incidente](../docs/ROTEIRO-DE-INCIDENTE.md) |
| `COMPOSE_PROFILES` | (vazio) | `backup` liga o serviço de backup imutável |
| `QN_BACKUP_AGE_RECIPIENT` | (obrigatória com o backup) | Chave pública age (`age1...`) para a qual as cópias são cifradas; mais de uma, separadas por espaço. Nunca a secreta: o backup a recusa |
| `QN_BACKUP_S3_BUCKET` | (obrigatória com o backup) | Bucket com bloqueio de objetos que recebe as cópias |
| `QN_BACKUP_S3_ENDPOINT` | (vazio: AWS S3) | Endereço de um S3 compatível, por exemplo `https://<conta>.r2.cloudflarestorage.com` |
| `QN_BACKUP_S3_KEY_ID`, `QN_BACKUP_S3_SECRET` | (obrigatórias com o backup) | A credencial que só grava objetos nesse bucket |
| `QN_BACKUP_S3_REGION` | `auto` | Região do bucket (`auto` no R2) |
| `QN_BACKUP_S3_PREFIX` | `quark-notes` | Pasta das cópias dentro do bucket |
| `QN_BACKUP_RETAIN_DAYS` | (vazio) | Dias de retenção em modo `COMPLIANCE` pedidos a cada cópia (B2, S3); no R2, use a regra do bucket |
| `QN_BACKUP_EVERY_HOURS` | `24` | Intervalo entre duas cópias |
