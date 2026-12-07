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
| `docker-compose.yml` | Sobe o servidor e um Postgres 17 numa rede interna; o banco nunca fica exposto |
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

## Backup do Postgres

O volume `quark-pg` guarda os dados cifrados das notas (o servidor nunca vê texto em
claro). Mesmo assim, perder o volume é perder o histórico de sincronização.

- **No Dokploy:** use o backup de banco do próprio painel, apontando para um destino S3
  compatível (por exemplo Cloudflare R2), com retenção de 7 dias.
- **Manual, para conferir:**

  ```bash
  docker compose -f deploy/docker-compose.yml exec -T db \
    pg_dump -U quark -d quark --format=custom > quark-$(date +%F).dump
  ```

- **Restauração (obrigatória antes de declarar a fase pronta):** suba um Postgres
  limpo, rode `pg_restore -U quark -d quark --clean quark-AAAA-MM-DD.dump` e confira
  que dois aparelhos voltam a sincronizar.

## Pronto quando

- [ ] Dois aparelhos diferentes editam a mesma nota pela internet.
- [ ] O servidor reinicia (`docker compose restart sync`) sem perder nada.
- [ ] Um backup é restaurado com sucesso.
- [ ] O teste de penetração local (`scripts/seguranca`) passa também contra o
      endereço da VPS.

## Variáveis

| Variável | Padrão | O que faz |
|---|---|---|
| `POSTGRES_PASSWORD` | (obrigatória) | Senha do usuário `quark` no Postgres |
| `QN_SERVER_NAME` | `quark-notes-teste` | Nome assinado em cada login; os aparelhos conferem |
| `QN_CLIENT_IP_HEADER` | `X-Forwarded-For` | Cabeçalho com o endereço real do cliente, preenchido pelo Traefik |
| `RUST_LOG` | `info` | Nível de log do servidor; o registro de segurança sai com o alvo `qn_security` |
| `QN_ADMIN_BIND` | `127.0.0.1:9787` (no compose) | Página interna com os contadores de segurança (`/metrics`), só dentro do contêiner; o que fazer com um alerta está no [roteiro de incidente](../docs/ROTEIRO-DE-INCIDENTE.md) |
