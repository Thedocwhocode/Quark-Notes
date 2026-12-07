# Roteiro de incidente do Sync

O que fazer quando o servidor de sincronização acusa um alerta, quando alguém suspeita
que ele foi invadido ou quando um aparelho é roubado. Foi escrito antes de precisar,
como pede a fase 14 do [plano de maturidade](PLANO-DE-MATURIDADE.md) (entrega 7).

> **Analogia.** É o plano de evacuação pendurado no corredor do hospital: ninguém o lê
> durante o incêndio, ele vale porque foi escrito, conferido e ensaiado antes. Na hora,
> segue-se a seta.

## O que o servidor guarda e o que ele não pode contar

Antes de decidir a gravidade, lembre o que está em jogo. O servidor guarda só texto
cifrado ponta a ponta: as notas, os anexos e as chaves são selados nos aparelhos, com
chaves que o servidor nunca recebe. Um servidor invadido, ou um banco roubado, **não
abre nota nenhuma** e não forja edições, porque cada edição é assinada pelo aparelho
de quem escreveu. O que ele revela são metadados: tamanhos arredondados, horários,
quantos aparelhos uma conta tem e quais contas compartilham notas entre si
([`METADADOS.md`](METADADOS.md)). Um servidor nas mãos de outra pessoa ainda pode
**reter, atrasar ou apagar** o que guarda; por isso o backup fora do servidor existe.

## Onde olhar

| O quê | Onde | Como |
|---|---|---|
| Registro de eventos de segurança | Log do serviço `sync`, linhas com alvo `qn_security` | `docker compose -f deploy/docker-compose.yml logs sync \| grep qn_security` (no Dokploy, aba de logs do serviço) |
| Alertas | Mesmo log, linhas com alvo `qn_security::alert`, nível `ERROR` | `... logs sync \| grep 'qn_security::alert'` |
| Contadores desde o último início | Página interna `GET /metrics` (formato Prometheus), em `QN_ADMIN_BIND` | No compose ela fica no endereço local do contêiner: `docker compose -f deploy/docker-compose.yml exec sync bash -c 'exec 3<>/dev/tcp/127.0.0.1/9787; printf "GET /metrics HTTP/1.0\r\n\r\n" >&3; cat <&3'` |
| Disco | Log, aviso "stored data passed the disk alarm" | Ver `QN_STORAGE_ALERT_GIB` em `crates/qn-sync-server/src/main.rs` |

Cada linha de segurança traz o tipo do evento (`event`), o número da conexão
(`conn`), o endereço do cliente (`ip`) e o motivo. A exceção é a conexão recusada pelo
limite por endereço antes de abrir: ela ainda não tem número, então a linha traz só
`event`, `ip` e o motivo. Nenhuma linha traz o conteúdo, uma chave ou
um identificador inteiro: uma conta ou nota aparece no máximo pelos 4 primeiros bytes
(`writer`, `doc`), o bastante para separar uma da outra no log. A página interna não
nomeia nada, só conta. Ela nunca vai para a porta pública: os números dizem a quem
sonda o servidor até onde a sondagem chegou.

Os contadores e as janelas ficam na memória do processo e recomeçam quando o
servidor reinicia; o histórico é o log.

## Os quatro alertas

Um alerta sai quando um tipo de evento chega ao teto dentro da janela, somando todas
as contas e todos os endereços. As janelas são fixas, não deslizantes: cada uma começa
no primeiro evento depois que a anterior acabou e zera a contagem ao fim. Uma rajada
que cai metade no fim de uma janela e metade no começo da seguinte pode não alertar,
mesmo passando do teto em poucos minutos; por isso, diante de uma suspeita, olhe o log
e os totais da página interna, não só a falta de alerta. Depois de um alerta, o mesmo tipo fica uma hora sem
alertar de novo (os eventos continuam contados e no log). Os tetos estão em
`AlertRules` (`crates/qn-sync-server/src/watch.rs`).

| Alerta (`event`) | Teto | O que costuma ser | Primeira olhada | O que fazer |
|---|---|---|---|---|
| `login_refused` | 20 em 5 min | Alguém tentando entrar com login forjado, repetido ou assinado para outro servidor; um aparelho revogado insistindo | Os `ip` das linhas: um endereço só ou muitos? O motivo é sempre o mesmo? | Um endereço com 10 logins de assinatura inválida ou sem certificado em 15 min já fica barrado pelo próprio servidor. Os outros motivos (aparelho revogado, aparelho já ligado a outra identidade) entram no alerta mas não nesse bloqueio; se um deles se repete muito do mesmo endereço, bloqueie-o na borda. Se continua de muitos endereços, bloqueie na borda (Cloudflare ou Traefik). "A revoked device tried to log in" repetido é um aparelho roubado ainda ligado: a revogação já funciona, nada a fazer além de confirmar com a pessoa. |
| `quota_exceeded` | 30 em 10 min | Uma conta que encheu (alguém importando muitos PDFs) ou usando o servidor como depósito | O `writer` e o `doc` das linhas. O `writer` é quem enviou: a cota do dia é dele, mas as de espaço e de itens são do dono do documento, que pode ser outra conta quando alguém edita uma nota compartilhada. O campo `limit` diz qual cota foi: `Daily` é a do dia de quem enviou; `Storage` ou `Items` é a do dono do documento. Leia sempre `limit` antes de culpar alguém: vários `writer` no mesmo `doc` só apontam para o dono cheio quando o `limit` é `Storage` ou `Items`; com `Daily`, cada um passou do próprio dia, e o dono pode estar longe do teto. | Se for uso honesto, nada: o app pausa o envio e avisa a pessoa. Se for abuso, baixe a cota (`QN_QUOTA_*`) e, no limite, encerre a conta de quem abusa, que nem sempre é o `writer`. |
| `closed_by_error` | 50 em 5 min | Um app antigo depois de uma mudança de protocolo; um cliente quebrado; alguém mandando lixo ao servidor | Coincide com um deploy recente? O motivo é "frame that does not decode" ou "too many mistakes"? | Depois de um deploy com protocolo novo, é esperado até os aparelhos atualizarem. Sem deploy, olhe os `ip` e trate como `rate_limited`. Um "work limit" repetido é alguém tentando ocupar o servidor: abra uma tarefa para entender qual mensagem custa tanto. |
| `rate_limited` | 50 em 5 min | Inundação de conexões, consultas de link ou contas novas | Quantos endereços diferentes? | O servidor já recusa cada endereço acima do limite. Se a inundação vem de muitos endereços, ligue a proteção da borda (modo de ataque do Cloudflare, limite no Traefik). |

## Gravidade

Classifique nos primeiros minutos, e reclassifique quando souber mais.

1. **Grave:** sinal de que o servidor, o banco ou um segredo do deploy está nas mãos de
   outra pessoa (processo estranho no contêiner, papel novo no Postgres, senha do banco
   vista fora do OpenBao, dados apagados ou trocados no banco).
2. **Ataque em curso sem acesso:** alertas que não param, mas o servidor segue de pé e
   nada indica acesso.
3. **Ruído:** um alerta isolado com causa conhecida (deploy, app antigo, uma pessoa
   enchendo a própria conta).

## Grave: servidor ou banco possivelmente invadido

Na ordem, sem pular:

1. **Guarde as provas antes de mexer.** Exporte o log do `sync` e do `db` desde o último
   deploy e faça uma cópia do volume `quark-pg` (ou um `pg_dump`) para fora da VPS.
   Anote a hora de cada passo daqui em diante.
2. **Tire o serviço do ar.** No Dokploy, pare o serviço (ou tire o domínio). Os
   aparelhos continuam funcionando sozinhos e guardam o que for escrito; eles
   sincronizam quando o servidor voltar.
3. **Troque os segredos.** Comece pela senha do banco: gere uma senha **nova** (num
   gerenciador de senhas, por exemplo), nunca o valor que está hoje no OpenBao, que é
   justamente o que pode ter vazado. Use esse mesmo valor novo nos três lugares, nesta
   ordem. Primeiro no próprio Postgres, porque `POSTGRES_PASSWORD` só vale quando o
   volume é criado e mudar a variável depois não troca nada: abra o `psql` interativo,
   `docker compose -f deploy/docker-compose.yml exec db psql -U quark -d quark`, e
   digite `\password quark`. Ele pede a senha nova sem eco, e ela não fica no histórico
   do shell nem nos argumentos do processo, como ficaria num `ALTER ROLE ... PASSWORD
   '...'` na linha de comando. Depois grave o mesmo valor no OpenBao e, por fim, na
   variável do serviço. Em seguida troque o token do OpenBao usado
   pelo deploy e qualquer chave de acesso à VPS e ao destino do backup. Não reutilize
   nenhum. Numa VPS nova com volume novo, a variável basta.
4. **Reconstrua de uma imagem limpa.** Faça o deploy de novo a partir do `main`, numa
   VPS nova se a invasão foi da máquina e não só do contêiner.
5. **Decida sobre o banco.** Se ele pode ter sido apagado ou adulterado, restaure o
   último backup de antes do incidente (veja "Restaurar o backup"). Atenção: o que foi
   confirmado pelo servidor entre o backup e o incidente **não volta sozinho**. Cada
   aparelho guarda a nota inteira e lembra até onde o servidor já confirmou; ele não
   reenvia o que já foi confirmado, então essas edições ficam só nos aparelhos que as
   viram. Até o reenvio automático chegar (backup imutável, parte b desta entrega),
   avise as pessoas que o servidor voltou a uma data e confira, na restauração, se uma
   edição feita depois do backup está mesmo no servidor (veja como em "Restaurar o
   backup").
6. **Avise as pessoas** (veja "Comunicação").

## Aparelho roubado ou perdido

O dono resolve sozinho, de outro aparelho da mesma conta:

1. Na tela do Sync, revogar o aparelho: a partir daí o servidor recusa os logins dele e
   corta as conexões que ele tiver abertas.
2. Se a frase de recuperação ou a senha do cofre podem ter vazado junto, fazer a troca
   completa de chaves (chave-mestra, identidade e frase novas), que fecha a conta antiga
   no servidor ([`MODELO-DE-AMEACAS.md`](MODELO-DE-AMEACAS.md), achado 8), e trocar
   também a senha do cofre: a troca de chaves mantém a senha, e é ela que abre a
   chave-mestra nova em cada aparelho, então uma senha vazada abriria a cópia nova do
   cofre em qualquer aparelho ou cópia de segurança que caísse em outras mãos.

Quem administra o servidor não precisa fazer nada, e não consegue: o servidor não sabe
de quem é cada conta.

## Comunicação

- Avise as pessoas afetadas em linguagem simples: o que aconteceu, o que **não** foi
  exposto (o conteúdo das notas segue cifrado), o que pode ter sido visto (os
  metadados acima) e o que elas devem fazer (normalmente nada; num roubo de aparelho,
  revogá-lo).
- Os metadados são dados pessoais. Num incidente que possa trazer risco ou dano
  relevante às pessoas, a comunicação à ANPD e aos titulares segue a Resolução CD/ANPD
  nº 15/2024 (prazo de três dias úteis a partir do conhecimento do incidente). Registre
  a decisão de comunicar ou não, com o motivo.

## Restaurar o backup

Enquanto o backup imutável fora do servidor (próxima parte desta entrega) não chega,
vale o procedimento do [guia do deploy](../deploy/README.md#backup-do-postgres): um
`pg_restore` num Postgres limpo. Depois, confira em duas etapas:

1. Dois aparelhos que já usavam a conta voltam a sincronizar entre si. Isso prova que o
   servidor responde, e só isso: eles mostram as edições que já tinham guardadas, com ou
   sem o servidor.
2. A prova de que uma edição feita **depois** do backup está no servidor vem de um
   aparelho que nunca a recebeu: ligue à conta um aparelho novo (ou uma instalação
   limpa, sem dados, na mesma conta) e abra a nota. Esse aparelho só tem o que o
   servidor lhe entrega. Se a edição não aparece nele, é o limite descrito no passo 5
   de "Grave": ela está nos aparelhos que a viram, não no servidor.

## Depois do incidente

Escreva um registro curto, guardado fora do repositório público:

- quando começou, quando foi percebido e quando terminou;
- o que aconteceu e como foi percebido (qual alerta, qual linha do log);
- o que foi feito, na ordem, com a hora de cada passo;
- o que foi exposto e quem foi avisado;
- o que muda para não repetir, e o teste que falha sem a mudança.

Uma vez por trimestre, e depois de cada mudança no deploy, ensaie este roteiro: dispare
um alerta de propósito (logins assinados para outro servidor, como no teste
`a_burst_of_refused_logins_raises_one_alert_on_the_internal_page`) e siga a seta até a
página interna e o log.
