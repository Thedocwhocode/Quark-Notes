# Changelog

**Português · [English](CHANGELOG.en.md) · [Español](CHANGELOG.es.md) · [简体中文](CHANGELOG.zh-CN.md)**

Todas as mudanças relevantes do Quark Notes ficam registradas aqui, da mais nova
para a mais antiga. O formato segue o [Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/).

Cada versão abre com **Em linguagem simples**: o que mudou para quem usa o app e
por quê, sem jargão. Depois vêm as seções técnicas (Adicionado, Mudado, Corrigido),
com os nomes dos arquivos e das funções. Cada correção tem um teste que falha sem ela.

## [v0.9.67] - 2026-12-07

### Em linguagem simples

#### Adicionado

- **Se o servidor voltar de uma cópia de segurança, os aparelhos devolvem sozinhos o que ele perdeu.** Até aqui, o que um aparelho já tinha entregado ao servidor depois da última cópia ficava só nos aparelhos que viram, se um dia fosse preciso restaurá-la. Agora o servidor carimba os seus dados com uma marca que a cópia não leva; os dados restaurados recebem uma marca nova, e cada aparelho, ao entrar, percebe a troca e reenvia tudo o que tem: as edições, as notas novas, as chaves das notas dele, os convites de quem participa delas, as pessoas que ele removeu, os aparelhos que ele revogou, as notas que ele apagou para sempre e as limpezas de histórico ("esquecer versões antigas") que a cópia tinha desfeito. O que o servidor já tinha não muda nada. É como a loja cujo livro de registro pegou fogo e voltou pela fotocópia do mês passado: cada cliente que nota o carimbo novo na capa entrega a cópia de todos os recibos que guarda, e os que o livro já lista são deixados de lado.
- **Um aparelho revogado continua barrado, mesmo que a cópia não o conhecesse.** Se você revogou um aparelho que ainda não tinha entrado no servidor desde a cópia, o servidor restaurado passa a guardá-lo como revogado e o recusa quando ele tentar entrar. E uma chave antiga reenviada degrau a degrau só vai para quem já estava na nota naquela época, nunca para quem entrou depois. É como a portaria que recebe de novo a lista de crachás cancelados: o crachá é barrado mesmo que o porteiro novo nunca o tenha visto, e a chave da sala antiga não vai para o funcionário que chegou depois.
- **O aparelho também desconfia de um registro curto demais.** Se os dados voltarem de uma cópia de outro jeito, sem a marca nova, mas o registro do servidor terminar antes do ponto que o aparelho já tinha lido, ele faz o mesmo reenvio. É como o leitor que encontra o livro com menos páginas do que a página em que parou: ele sabe que algo foi arrancado.
- **Uma cópia de segurança por dia, num cofre que nem quem invadir o servidor consegue abrir ou apagar.** Quem administra o servidor pode ligar um serviço que, uma vez por dia, copia o banco, cifra a cópia para uma chave guardada fora do servidor e a envia para um depósito na nuvem que não deixa apagar nem trocar o que recebeu antes do prazo. É o cofre de depósito noturno do banco: o lojista enfia o envelope pela fenda e não tem a chave para tirar nada de lá, e o ladrão que assaltar a loja também não tem.
- **A restauração é ensaiada a cada mudança no código.** Um teste automático faz uma cópia, confere que ela não traz nada legível, que uma cópia adulterada é recusada e que restaurar num banco vazio devolve os mesmos dados e deixa o servidor subir. Como o simulado de incêndio: o plano só vale se foi testado antes do dia.
- **Atualize o servidor e todos os aparelhos juntos.** Esta versão conversa com o servidor por um protocolo novo (14). Um aparelho antigo, diante de um servidor restaurado, ficaria esperando o registro crescer de novo até o ponto em que parou, sem ver o que foi escrito depois da restauração.

### Adicionado

- `crates/qn-core/src/sync/restore.rs`: o reenvio depois de um backup restaurado. `generation_seen` guarda a geração do registro dada no `Welcome` (`sync_log_generation`) e, quando ela muda, marca `sync_restored`; `log_shorter` faz o mesmo quando o `Subscribed` de um documento traz um `head` abaixo do cursor guardado. `finish_restore` zera os cursores, volta a pôr na fila tudo o que o aparelho tem (como na troca de servidor, mas na mesma conta), anuncia de novo as chaves mais novas das próprias notas e convida de novo quem participa delas, e passa a dever de novo o que o servidor tinha confirmado e uma cópia anterior perderia, guardado uma chave por item sob `restore_done:` (as remoções de pessoas das próprias notas, menos a saída desta conta da nota de outra pessoa; as revogações de aparelhos; as exclusões de documentos próprios, com o `behind_index` de cada uma, por `deletion_confirmed`; as dobras do histórico de notas próprias e da lista de pastas feitas depois de uma limpeza, por `owe_folds` e `MANIFEST_FOLD_DONE`): as remoções e revogações vão para `restore_owed:`, as exclusões voltam a `pending_deletes` e as dobras a `NOTE_FOLDS` e `MANIFEST_FOLD`. Compartilhar a nota de novo com quem foi removido esquece a remoção (`removal_undone`, na mesma transação do compartilhamento), e `clear_sync_state` apaga os dois prefixos numa troca de servidor ou de conta (a restauração os guarda). Cada passo pode rodar de novo, e a sessão termina pedindo nova conexão (`reconnect`). `restore_owed_msgs` reenvia a cada login o que ainda é devido, e `removal_confirmed` e `device_revoke_confirmed` tiram cada item quando o servidor responde. `climb_epochs` anuncia as chaves degrau a degrau quando o registro restaurado parou algumas chaves antes (`reannounce_epoch`, marcas `REUSED_STEP`); cada degrau vai só para os membros cujo `since` não passa da versão dele, e só eles entram como editores do degrau.
- `Repo::revoke_device`: um aparelho que o servidor não conhece, revogado pela própria conta, vira uma lápide (revogado, sem certificado, nunca visto), recusada no primeiro login; o de outra conta continua `NotFound`. Até `MAX_DEVICES` (1024) aparelhos por conta, para que revogações assinadas de chaves inventadas não encham o banco. Em memória e no Postgres.
- Protocolo 14: `ServerMsg::Welcome { generation }`. `Repo::log_generation`: em memória, gerada no primeiro uso; no Postgres, a tabela `qn_log_generation` (passo 13 das migrações), lida a cada login e criada sob o mutex dos contadores, numa transação cercada pela trava de servidor único, quando falta ou não tem exatamente uma linha de 16 bytes. `MemRepo::restored_copy` para os testes (uma cópia dos dados com geração nova). `Store::outbox_first_at` e `Store::meta_prefixed` (prefixo com `%`, `_` e `\` escapados).
- `deploy/backup/`: `backup.sh` (`pg_dump --format=custom --no-owner --exclude-table-data=qn_log_generation` direto para o `age`, só para chaves públicas `age1...`; recusa uma cópia com 200 bytes ou menos; soma `.sha256`; `aws s3api put-object` com `Content-MD5` e, com `QN_BACKUP_RETAIN_DAYS`, retenção `COMPLIANCE`, sem listar nem apagar; cópia opcional numa pasta, `QN_BACKUP_DIR`; `qn_backup: ok` ou `qn_backup: FALHOU:` no log), `restore.sh` (confere a soma, recusa um banco com outras conexões de cliente, `age -d | pg_restore --clean --if-exists --no-owner --exit-on-error`, apaga `qn_log_generation` e sobe `qn_writer.generation` acima da anterior), `testar.sh` (o ensaio contra um Postgres de verdade: cópia sem o texto marcado, chave secreta recusada, banco em uso recusado, cópia adulterada recusada, restauração com os mesmos dados, geração vazia, trava acima da anterior e o servidor de pé sobre eles) e o `Dockerfile` (Postgres 17 com `age` e `awscli`, usuário `postgres`, uma cópia a cada `QN_BACKUP_EVERY_HOURS`, que precisa ser um número inteiro de 1 a 9999 horas, senão o serviço para com uma linha clara). O `restore.sh` diz que não lê a cópia ou a chave antes de chamar o `age` (o contêiner roda como `postgres`; o guia manda rodar com `--user` do próprio usuário).
- `deploy/docker-compose.yml`: serviço `backup`, no perfil `backup`, na rede interna, com disco só de leitura, `/tmp` em memória, nenhuma capability e `no-new-privileges`.
- CI: job `backup`, que roda o `testar.sh` contra um Postgres 17 e confere a imagem (versões do `age`, do `aws` e do `pg_dump`, a recusa sem variáveis e a recusa de um intervalo de 0 horas); o ensaio também confere que a restauração para dizendo que não lê uma chave sem permissão.
- Testes: em `restore.rs`, a geração nova que reenvia tudo, o registro mais curto que o lido, remoções e revogações reenviadas até a resposta e só as remoções das próprias notas; em `tests/server.rs`, a geração estável entre logins e servidores e nova na cópia restaurada, em memória e no Postgres (uma linha apagada dá uma geração nova); em `qn-sync-client/tests/e2e.rs`, `a_server_restored_from_a_backup_gets_back_what_it_lost`: com um servidor trocado no meio por um restaurado de uma cópia anterior a uma edição, uma nota nova, duas remoções, uma chave e uma revogação, tudo volta ao servidor sozinho, e um celular ligado depois lê as duas notas, e uma nota apagada depois da cópia é apagada de novo (o teste falha sem `climb_epochs`). Da revisão local: exclusões e dobras devidas de novo, a saída da nota de outra pessoa não guardada, a troca de servidor que esquece tudo, o compartilhamento que esquece a remoção, o degrau que pula quem entrou depois e, em `tests/server.rs`, a lápide de aparelho (no `device_revocation`) e o teto de `MAX_DEVICES`, em memória e no Postgres.

### Mudado

- `crates/qn-core/src/sync.rs`: o `Welcome` passa pela geração e o `Subscribed` pelo teste do registro mais curto; a confirmação de uma remoção e a de uma revogação são guardadas; o reanúncio da chave mais nova vira `reannounce_epoch`, e as marcas de chave reaproveitada passam a ser lidas por prefixo (`reused_marks`). `Store::clear_sync_state` também esquece a geração. A resposta `Deleted` passa por `deletion_confirmed`. `history::owe_folds` e a dobra da lista de pastas (`workspace.rs`) guardam a marca de dobra feita.
- `deploy/README.md`: "Backup imutável do Postgres" (a chave criada fora do servidor, o bucket com bloqueio, a credencial que só grava, `COMPOSE_PROFILES=backup`, a conferência e a restauração com `qn-restore`, rodado com `--user` do próprio usuário), as variáveis na tabela e o "Pronto quando". `deploy/sync.env.example`: as variáveis do backup.
- `docs/ROTEIRO-DE-INCIDENTE.md`: o backup em "Onde olhar"; "Restaurar o backup" reescrito (escolher a cópia, parar o Sync, `qn-restore`, subir, conferir) com os limites (aparelho desligado só reenvia quando liga; o fechamento de uma conta feito depois da cópia volta atrás; o convite aparece de novo; a revogação e a exclusão só são reenviadas pelo aparelho que as fez, e o aparelho revogado fica barrado mesmo que a cópia não o conhecesse; uma restauração sem o `qn-restore` que não encurte o registro não é percebida); o passo 5 de "Grave" diz que os aparelhos reenviam sozinhos.
- `docs/PLANO-DE-MATURIDADE.md`: fase 14, entrega 7 feita.
## [v0.9.66] - 2026-12-07

### Em linguagem simples

#### Adicionado

- **O servidor de sincronização agora tem um livro de ocorrências.** Cada vez que alguém tenta entrar com um login falso, que uma conta passa do espaço dela, que um aparelho manda algo fora das regras ou que um endereço bate na porta vezes demais, o servidor anota: a hora, o tipo, o endereço de onde veio e o motivo. Nunca anota o que havia dentro, nenhuma chave nem o identificador inteiro de uma conta ou nota (no máximo o começo dele, para separar uma da outra). É como o livro do porteiro da noite: ele registra cada batida numa porta trancada e de que porta veio, nunca o que o visitante levava na bolsa.
- **Quando as batidas se acumulam, acende um alarme.** Se um mesmo tipo de ocorrência passa de um limite em poucos minutos (por exemplo, 20 logins recusados em 5 minutos, somando todos), o servidor escreve um alerta em destaque no seu registro. Para que uma noite inteira de batidas não acorde o zelador a cada cinco minutos, o mesmo alarme fica uma hora quieto depois de tocar; as ocorrências continuam sendo anotadas.
- **Um painel interno mostra os números, longe da porta da rua.** Quem administra o servidor pode ver quantas ocorrências de cada tipo houve desde que ele ligou, numa página que só existe num endereço interno, nunca no endereço público que os aplicativos usam: os números contariam a quem está sondando até onde a sondagem chegou.
- **Um roteiro para os dias ruins, escrito antes de precisar.** O novo [roteiro de incidente](docs/ROTEIRO-DE-INCIDENTE.md) diz o que cada alarme costuma significar, o que olhar primeiro e o que fazer, e também o passo a passo se o servidor parecer invadido ou se um aparelho for roubado. Como o plano de evacuação do hospital, vale porque foi escrito e ensaiado com calma.
- **O roteiro é franco sobre o que um backup antigo não devolve.** Se um dia for preciso voltar o servidor a uma cópia de segurança de ontem, o que os aparelhos já tinham entregado depois dela não volta sozinho para o servidor: continua guardado nos aparelhos que viram, mas eles não reenviam o que o servidor já tinha recebido. O roteiro manda avisar as pessoas e conferir isso na restauração, e o reenvio automático entra junto com o backup imutável, a próxima parte desta entrega. É como o carteiro que já entregou a carta: se a agência perde o registro, ele não sabe que precisa levar de novo.
- **Nada muda para quem usa o app nem na sincronização.** As notas seguem cifradas de ponta a ponta, e o servidor não passou a ver nada novo. Esta versão conversa com servidores e aparelhos da v0.9.65.

### Adicionado

- `crates/qn-sync-server/src/watch.rs`: `Event` (`LoginRefused`, `QuotaExceeded`, `ClosedByError`, `RateLimited`), `AlertRules` (um `Rate` por tipo, como nos limites por endereço, e `quiet`, padrão 1 h) e `Watch`, que conta cada evento (`record`), dispara o alerta quando a janela fixa do tipo chega ao teto e o silêncio desde o último alerta já passou (`record_at`, testável com o instante), escreve o alerta com o alvo `qn_security::alert` depois de soltar o lock e monta a página de métricas em texto Prometheus (`qn_security_events_total` e `qn_security_alerts_total` por `kind`, sem endereço, conta nem documento). Padrões: 20 logins recusados em 5 min, 30 itens barrados em 10 min, 50 conexões fechadas por erro em 5 min e 50 pedidos barrados em 5 min.
- `qn_sync_server::apps` e `Apps { public, admin }`: os dois apps HTTP sobre o mesmo estado; `admin` serve `GET /metrics` e `GET /health` e nunca é montado na porta pública (`app_with` devolve só o `public`). `Options::alerts`. `main.rs` lê `QN_ADMIN_BIND` (padrão desligado) e serve o `admin` nesse endereço; o `deploy/docker-compose.yml` o deixa em `127.0.0.1:9787`, lido com `docker compose exec`.
- `docs/ROTEIRO-DE-INCIDENTE.md`: onde olhar, os quatro alertas (teto, causa comum, primeira olhada, o que fazer), gravidade, servidor possivelmente invadido (provas, tirar do ar, trocar segredos, imagem limpa, banco), aparelho roubado, comunicação (Resolução CD/ANPD nº 15/2024), restauração e registro do incidente.
- Testes: `watch.rs` (alerta ao chegar ao teto, nada com eventos espalhados em janelas encerradas, uma hora de silêncio entre alertas do mesmo tipo, página com todos os tipos e nada mais) e, em `tests/ataques.rs`, `a_burst_of_refused_logins_raises_one_alert_on_the_internal_page` (quatro logins assinados para outro servidor dão quatro eventos e um alerta de cada tipo envolvido na página interna, que não cita o endereço, e a porta pública responde 404 em `/metrics`).

### Mudado

- `crates/qn-sync-server/src/conn.rs`: `Conn::security` escreve o evento com o alvo `qn_security` (conexão, endereço, tipo e motivo) e o conta. Passam por ele o login com assinatura recusada, sem o certificado ML-DSA-87, em conflito com a identidade registrada ou de aparelho revogado (`LoginRefused`), as consultas de link e as contas novas acima do limite (`RateLimited`) e o fim de uma conexão por quadro de texto, quadro que não decodifica, erro do servidor ao pedido, cinco erros ou tempo máximo (`ClosedByError`; o fim sem erro novo, cliente que saiu ou erro do banco, não conta). `over_quota` escreve com o mesmo alvo e conta `QuotaExceeded`; `ws_handler` conta a conexão barrada pelo limite (`RateLimited`).
- `deploy/README.md`: `QN_ADMIN_BIND` e o alvo do registro de segurança na tabela de variáveis.
- `serde_json` 1.0.154 → 1.0.157 nos três `Cargo.lock` (RUSTSEC-2026-0649 e RUSTSEC-2026-0650, publicados hoje: `RawValue` vindo de um `Map` pulava a validação e podia estourar a pilha).
- `qn-leitor`: `wait_or_kill` só aceita a resposta de um leitor que o app viu terminar antes do limite de tempo (a espera é cortada no limite). Antes, com a máquina ocupada, o app podia encontrar depois do limite um leitor que já tinha terminado e aceitar a resposta; isso deixava o teste `a_reader_past_its_time_is_killed_and_gives_nothing` instável.
- `tests/sem_leitores.rs`: a guarda das rotas passa a aceitar exatamente `/metrics` e `/health` no app interno e `/v1/sync` e `/health` no público, e nada mais.
- `docs/PLANO-DE-MATURIDADE.md`: fase 14, entrega 7 feita em parte (falta o backup imutável fora do servidor, com a restauração testada).
- Revisão local e CodeRabbit no PR 99: `wait_or_kill` lê a hora depois que `try_wait` responde, nunca antes (uma pausa entre os dois dataria um fim tardio cedo demais); a linha de `ws_handler` para a conexão barrada pelo limite traz `event="rate_limited"` como as outras, com teste novo em `tests/ataques.rs` (`a_connection_refused_by_the_limit_is_named_in_the_security_log`, que lê o próprio registro). O roteiro passa a dizer que as janelas dos alertas são fixas (uma rajada dividida entre duas pode não alertar), que só a assinatura inválida e a falta de certificado entram no bloqueio de logins por endereço, que o `writer` de `quota_exceeded` é quem enviou e não necessariamente o dono da cota cheia (o campo `limit` diz se foi a cota do dia, de quem enviou, ou a de espaço ou itens, do dono), que a senha do banco se troca por uma senha nova, gerada na hora e não lida do OpenBao, e entra primeiro no Postgres, depois no OpenBao e por fim na variável, pelo `\password quark` do `psql` interativo, que não deixa a senha no histórico do shell nem nos argumentos do processo (`POSTGRES_PASSWORD` só vale ao criar o volume), que restaurar um backup não traz de volta o que o servidor confirmou depois dele (e que só um aparelho que nunca recebeu a edição, ligado à conta depois da restauração, prova que ela está no servidor), e que a troca completa de chaves mantém a senha do cofre, que também deve ser trocada se vazou.

## [v0.9.65] - 2026-12-07

### Em linguagem simples

#### Adicionado

- **"Salvar cópia" pode pedir ao antivírus do computador para olhar o arquivo antes.** O app não traz antivírus próprio: ele sabe bater na porta do que já está instalado. Se o computador tem o ClamAV rodando (Linux ou macOS) ou o Microsoft Defender (Windows), o diálogo de salvar mostra a opção "Verificar com o ClamAV antes de salvar" (ou com o Defender). É como pedir ao segurança do prédio para olhar um pacote antes de ele sair pela porta: o app não contrata um segurança, só chama o que já trabalha ali.
- **Com o ClamAV, o arquivo não sai do computador, e a verificação já vem marcada.** O app conversa com o ClamAV pelo canal local dele, e só confia num canal guardado numa pasta do sistema ou do próprio antivírus, onde nenhum outro usuário nem grupo algum pode escrever, para que nenhum outro programa se passe pelo antivírus para ler o arquivo. É como uma caixa de correio: ela só é segura se o corredor onde fica for trancado. O dono do canal também tem de ser de confiança por si só (o sistema, a conta do ClamAV ou você mesmo), e o caminho inteiro até ele é conferido, inclusive os atalhos no meio, para que ninguém troque um atalho por outro que leve a um canal seu. O app também guarda o endereço verdadeiro do canal que conferiu (e não um atalho para ele, que alguém poderia apontar para outro lugar depois), e cada passo da conversa, até a conexão, tem prazo. Um antivírus travado também não acumula tentativas presas: no máximo quatro tentativas de conexão com ele esperam ao mesmo tempo, presas ou não, mesmo que muitas verificações comecem juntas (uma conversa já conectada não ocupa vaga). Uma verificação nova espera a vez dentro do próprio prazo, e se as quatro estão presas ela desiste na hora, como quem não liga de novo para um número que só dá ocupado enquanto quatro ligações anteriores ainda tocam.
- **Com o Defender, o app avisa quando o arquivo pode ir para a Microsoft.** Conforme a configuração do Windows (proteção na nuvem e envio de amostras), o Defender pode mandar o arquivo para a Microsoft analisar. O app lê essa configuração a cada vez que o diálogo abre; se o envio for possível, diz isso com essas palavras e deixa a verificação desmarcada, para a pessoa marcar só se concordar, daquela vez. O texto também é honesto sobre um limite: a proteção em tempo real do Windows segue as mesmas regras e pode olhar a cópia assim que ela é salva no disco, marcada ou não; a opção do app pede uma verificação explícita, ela não impede o Windows de fazer o trabalho dele. Se o Defender está desligado, se outro antivírus o colocou em modo passivo (ou em outro modo que não o normal), ou se o app não consegue ler em que modo ele está, o app não o usa. A cópia que o Defender lê fica numa pasta do próprio app (não na pasta temporária comum), que só é criada quando o Defender precisa dela, e é apagada ao fim; se o app for fechado à força no meio, a sobra é apagada por uma verificação do Defender feita mais de dez minutos depois.
- **O botão de salvar espera o app saber se há antivírus.** Enquanto procura (no Windows, ler a configuração do Defender leva alguns segundos), o diálogo diz "Procurando o antivírus deste computador…" e o botão fica travado, para que um clique rápido não pule uma verificação que viria marcada. Se a procura em si falhar e o app não conseguir saber se há antivírus, o diálogo diz isso e o botão passa a dizer "Salvar sem verificar", em vez de agir como se simplesmente não houvesse antivírus. Já um ClamAV instalado que não responde ao chamado conta como antivírus nenhum: o diálogo mostra o botão de salvar comum, como num computador sem antivírus.
- **Se o antivírus desconfiar, nada é salvo, e a pessoa decide.** O app diz o que o antivírus achou (com o nome da ameaça, quando ele dá) e oferece "Salvar mesmo assim", porque pode ser um alarme falso; não apaga nada sozinho. O mesmo vale quando o arquivo não pôde ser verificado (grande demais para o antivírus, ou o antivírus não respondeu): o app avisa e oferece "Salvar sem verificar". Uma resposta cortada no meio conta como resposta nenhuma, nunca como "limpo", como um bilhete rasgado antes da assinatura. Se a pessoa já tiver trocado de nota (ou aberto a biblioteca, a lixeira ou um quadro), ou se o arquivo tiver sido removido em outro aparelho, quando a resposta chega, o aviso aparece mesmo assim. Quando a verificação foi barrada porque poderia enviar o arquivo à Microsoft, o aviso lembra que a proteção em tempo real do Defender segue a mesma configuração, antes de a pessoa escolher salvar sem verificar. O Defender dá a mesma resposta para "achei algo" e "não consegui terminar", e o app diz exatamente isso, sem fingir que sabe qual dos dois foi.
- **Nada muda na sincronização.** Esta versão conversa com servidores e aparelhos da v0.9.64.

### Adicionado

- `crates/qn-antivirus`, sem nenhuma dependência: `find` acha o antivírus (ClamAV primeiro, depois o Defender) e `Scanner::scan` devolve um `Verdict` (`Clean`, `Flagged` com o nome da assinatura, `Doubtful` e `Unchecked` com `TooBig` ou `Failed`). `src/clamd.rs` (Unix): o socket vem da linha cuja chave é exatamente `LocalSocket` nos `clamd.conf` usuais (`LocalSocketGroup` e `LocalSocketMode` antes dela não a escondem) ou dos caminhos padrão do Debian, do Fedora e do Homebrew; `trusted` devolve o caminho real do socket, links seguidos, só se o dono dele for de confiança por si só (`trusted_owner`: `root`, o próprio usuário do app, lido sem código inseguro da linha `Uid:` de `/proc/self/status` no Linux (o dono de `/proc/self` vira `root` quando o app se marca como não despejável) e do dono da pasta pessoal nos outros, ou uma conta `clamav`, `clamscan`, `clamupdate` ou `_clamav` do `/etc/passwd`) e se cada pasta acima dele e acima de cada passo do nome dado, links seguidos (`folders_safe`), passar em `safe_folder` (dono `root` ou o dono do socket, nenhuma escrita para o grupo nem para outros, nem mesmo para o grupo 0, que no macOS é o `wheel` e pode ter outros usuários; um socket em `/tmp` é recusado), e `Clamd` guarda e usa esse caminho conferido, nunca o nome dado; `PING` antes de usar (5 s no total); `INSTREAM` com a moldura `z`, pedaços de 64 KiB com o tamanho em 4 bytes big-endian e o pedaço vazio no fim, prazo de 120 s para a varredura inteira, conexão incluída (o `connect` roda numa thread e o app para de esperar no prazo, já que a biblioteca padrão não tem prazo para conectar a um socket local; `connect_with` não começa nada com o prazo vencido e só abre a thread depois de pegar um lugar em `Places` (contador sob um `Mutex` com um `Condvar`): existem no máximo `MAX_CONNECTS` (4) threads de conexão ao mesmo tempo, presas ou não, mesmo com muitas verificações simultâneas; quem acha os lugares tomados por conexões vivas espera a vez dentro do próprio prazo (conexões que respondem a tempo nunca são recusadas), e quem acha todos tomados por conexões já abandonadas falha na hora com `WouldBlock`; cada thread devolve o lugar, e a marca de abandonada, sob o mesmo lock, quando o kernel a responde; `send` e `reply` recalculam o tempo que resta antes de cada escrita e de cada leitura) e resposta lida até o NUL (no máximo 4 KiB), e uma resposta sem o NUL é erro (`UnexpectedEof`), nunca veredito: um `stream: OK` cortado não passa por limpo, e cada leitura pede só os bytes que ainda cabem no limite, para que um NUL além dele nunca seja lido, seja qual for a divisão da resposta; um daemon que fecha no meio do envio ainda tem a resposta lida (o `size limit exceeded` vira `TooBig`). `src/defender.rs`: `MpCmdRun.exe` mais novo (pasta `Platform` por versão, depois `Program Files`), `-Scan -ScanType 3 -File <cópia> -DisableRemediation` numa cópia (`ScratchFile`) na pasta `antivirus` dos dados locais do app, criada por `own_folder` (0700 no Unix) só quando o Defender a usa, apagada ao fim, com `sweep` apagando antes de cada arquivo novo os `qn-antivirus-*` com mais de 10 minutos que uma queda tenha deixado, saída 0 como limpo e 2 como `Doubtful` (a Microsoft documenta o 2 tanto para ameaça não removida quanto para erro de varredura), prazo de 120 s, saída do `MpCmdRun` descartada; `AntivirusEnabled` e `AMRunningMode` de `Get-MpComputerStatus` e `MAPSReporting` e `SubmitSamplesConsent` de `Get-MpPreference`, lidos pelo PowerShell do `System32` numa linha separada por `|` (o Defender só é usado ligado e no modo `Normal`; modo vazio é Defender antigo, que só tem o normal; "Passive Mode", "SxS Passive Mode" e "EDR Block Mode" o deixam de fora); só nuvem desligada (0) ou amostras nunca enviadas (2) contam como "não envia" (linha sem as quatro partes, ou com o estado vazio ou diferente de "True", como `||0|2` quando a leitura do estado falha, deixa o Defender de fora, pois o modo dele fica desconhecido e pode ser o passivo; o modo vazio só vale como "Normal" ao lado de um estado lido); o que o PowerShell imprime vai para um arquivo na mesma pasta, lido (no máximo 4 KiB) depois que ele termina, sem nenhuma thread presa lendo um cano que um processo filho poderia manter aberto. O nome da ameaça é limpo de caracteres de controle e cortado em 120. Testes: um `clamd` de mentira num socket real, dentro do crate e montado direto num `Clamd` para valer em qualquer pasta temporária (limpo, marcado com a marca partida entre dois pedaços, vazio, grande demais, daemon que some, socket sem daemon, programa que não é clamd, daemon mudo que estoura o prazo e daemon real que nunca aceita, com a fila cheia (só no Linux, onde a fila de espera do socket enche de forma previsível): as conexões presas param em quatro e as seguintes falham na hora; também prazo vencido que não começa conexão, várias conexões lado a lado que respondem a tempo, nenhuma recusada, e doze verificações começadas juntas contra um daemon travado, das quais só quatro abrem conexão); `safe_folder` com donos e permissões sintéticos (pasta com escrita do grupo recusada, a do grupo 0 inclusive); `trusted_owner` com um `/etc/passwd` sintético (o socket de outro usuário numa pasta só dele é recusado); de fora do crate, um daemon que responde `PONG` numa pasta aberta a todos recusado por `Clamd::at`, e um link para um socket de confiança recusado quando está numa pasta aberta a todos e aceito numa pasta só do usuário (na pasta de build ou, se as pastas acima dela não forem seguras, na pasta pessoal; sem nenhuma das duas o teste falha e diz por quê, em vez de passar sem verificar); as sobras varridas, a pasta nova 0700 e o arquivo 0600, a leitura da configuração em cada modo do Defender, as respostas, os códigos de saída, a escolha do `MpCmdRun.exe`, o processo lento encerrado, a saída lida mesmo com um filho segurando o arquivo e o teto de 4 KiB.
- `apps/desktop/src-tauri`: comando `antivirus_info` (nome e se pode enviar o arquivo para fora); `attachment_save` ganha `scan` e `allow_send` e devolve `SaveOutcome` (`saved`, `flagged`, `doubtful` ou `unchecked` com o motivo); `check_copy` recebe qualquer `Antivirus` (trait implementado por `Scanner`) e não verifica nada que possa sair do computador sem `allow_send`; `antivirus_scratch` dá a pasta aos dois comandos, que só a passam ao crate (a pasta não é criada para o ClamAV); testes `a_check_that_may_send_the_file_away_runs_only_when_agreed` (com um antivírus de mentira) e `only_a_clean_verdict_lets_the_copy_be_saved`; o teste da cópia 0600 voltou a ser só do Unix.
- `apps/desktop/src/components/Attachments.tsx`: no `SaveCopyDialog`, a opção de verificar (marcada quando o arquivo fica no computador, desmarcada quando o Defender pode enviá-lo) com o texto que diz para onde o arquivo vai; o diálogo "Salvar mesmo assim?" (`heldText`) quando o resultado não é limpo, que salva a mesma cópia sem verificar só se a pessoa pedir; o botão de salvar travado até a resposta sobre o antivírus; uma falha ao procurar o antivírus mostrada (`scan_info_failed`) com o botão "Salvar sem verificar"; o resultado retido avisado por `onError` quando outra nota já está aberta, quando a barra já fechou (nota de quadro, biblioteca ou lixeira) ou quando o arquivo saiu da lista, conferido contra a lista lida mais recente (`listRef`) e, se a nota for lida de novo sem o arquivo com o diálogo já aberto, fechando o diálogo e avisando (`heldRef`), com testes para as duas ordens; o aviso de `would_send` lembra a proteção em tempo real; frases nos quatro idiomas e testes.
- `docs/PLANO-DE-MATURIDADE.md`: fase 14, entrega 6 feita.

## [v0.9.64] - 2026-12-07

### Em linguagem simples

#### Mudado

- **Os PDFs agora são lidos numa sala à parte.** Para preencher a ficha de um artigo, buscar no texto, resumir ou fazer a cópia limpa, o app precisa abrir o PDF por dentro, e um PDF pode ter sido feito para travar quem o lê: um arquivo que pede memória sem fim ou que faz o leitor girar em falso. Antes, isso acontecia dentro do próprio app, e o travamento levava junto as notas abertas. Agora cada leitura acontece num processo separado, que o app abre só para aquele arquivo e fecha em seguida. É como a caixa de luvas de um laboratório: o material perigoso fica lá dentro, a pessoa mexe nele pelas luvas, e se algo der errado fica tudo do lado de dentro do vidro.
- **A sala tem tamanho e relógio.** No Linux, antes de ler o arquivo, esse processo limita a si mesmo: memória de acordo com o tamanho do arquivo, 30 segundos de processador, nenhum arquivo gravado no disco, nenhum programa novo aberto, e os programas comuns do mesmo usuário não podem espiar a memória dele (um programa com privilégio de depuração do sistema ainda pode). No macOS valem os limites de arquivos e de processador (o limite de memória também é pedido, mas não contamos com ele: conforme a versão, o macOS pode recusá-lo ou não cumpri-lo, e isso ainda não foi testado num Mac). Se o sistema recusar algum dos outros limites, o leitor não lê o arquivo, em vez de ler sem ele. Em todos os sistemas, se passar de 60 segundos, o app o encerra. Se a leitura falhar ao importar um PDF, nada é guardado e o app pede para tentar de novo, em vez de guardar o arquivo como se ele não tivesse DOI; na busca, o PDF fica com os trechos que já tinha e é lido de novo quando o app abrir outra vez. O mesmo vale para um PDF trazido de antes de uma troca de chaves: ele espera a próxima abertura do app, em vez de ser tentado a cada sincronização e prender o app por até um minuto em cada uma.
- **No Linux, a sala também é trancada.** Com o arquivo já recebido e antes de começar a ler, o processo se tranca com duas travas do próprio sistema. Uma (seccomp) deixa só as poucas operações de que ele precisa para ler e responder; num processador que ela não conhece, o leitor se recusa a ler. A outra (Landlock) tira dele todo acesso a arquivos, as conexões de rede TCP e o alcance aos outros programas quando o kernel a tem (os outros tipos de conexão, a primeira já recusa): num kernel antigo ela vale em parte ou não vale, e a primeira segue valendo. Mesmo um PDF que achasse uma falha no leitor não teria o que abrir, para onde mandar nada nem o que executar. No Windows, por enquanto, valem só a sala separada e o relógio.
- **O que sai da sala ainda é aceito como verdade.** A caixa de luvas protege o app, mas o app acredita na resposta que vem pelas luvas: um erro na lógica do interpretador, ou um leitor tomado por uma falha nele, poderia devolver uma ficha, um texto ou uma cópia "limpa" errados. O código do próprio app proíbe Rust inseguro, mas as bibliotecas de fora que ele usa para ler o PDF (como a lopdf) não estão sob essa regra, então a falha pode estar nelas, na lógica do interpretador ou no compilador. No Linux, as trancas não deixam o leitor fazer mais nada enquanto isso.
- **Nada muda para quem usa o app nem na sincronização.** As fichas, a busca, os resumos e a cópia limpa dão os mesmos resultados de antes. Esta versão conversa com servidores e aparelhos da v0.9.63.

### Adicionado

- `crates/qn-leitor`: o leitor isolado. `serve_if_asked` transforma o programa no leitor quando ele é aberto com `--qn-leitor-pdf` (responde a um pedido pelo stdin e sai); `use_helper` faz `read_pdf`, `first_pages_texts`, `first_pages_text`, `first_pages_pdf` e `clean_pdf` usarem um leitor por chamada (sem ele, leem no processo, como nos testes). `Reader::ask` manda o pedido e o arquivo e lê a resposta em duas threads, mata o leitor depois de `Limits::wall` e confere a resposta (`parse_reply`: marca, tamanho exato e teto; `texts_from_json`: páginas em ordem, dentro das pedidas e do limite de caracteres). O leitor aplica a si mesmo `RLIMIT_FSIZE`, `RLIMIT_CORE`, `RLIMIT_NOFILE` e (Linux) `RLIMIT_NPROC` antes do pedido, e `RLIMIT_AS` e `RLIMIT_CPU` com o pedido (`nix`, que o qn-ask já usa). `src/tranca.rs` (Linux): `lock_down` com Landlock (todos os direitos de arquivo e rede da ABI 10 e os escopos de sinal e soquete abstrato, sem nenhuma regra que os devolva, em melhor esforço) e seccomp (`write` só nos descritores 1 e 2, `mmap` nunca executável, memória, futex, relógio, `getrandom`, sinais e saída; o resto devolve `EPERM`); sem o seccomp o leitor não lê nada. No Windows, o leitor trabalha na pasta `System32`, onde o usuário não grava, e não na pasta temporária, para ninguém plantar ali uma biblioteca que ele carregaria. Testes: `a_locked_reader_cannot_open_write_or_start_anything` (o próprio binário de teste, trancado, não lê nem grava arquivo, não abre soquete nem programa, e ainda aloca e escreve na saída) e, em `tests/leitor.rs`, as mesmas respostas do processo para um PDF escrito à mão, um leitor sem memória, um fora do tempo, um programa que não é leitor e um que não existe.
- `qn_leitor::try_read_pdf` e `try_first_pages_texts` (e os mesmos em `Reader`) separam o leitor que falhou (`None`) do arquivo sem nada a ler; `read_pdf` e `first_pages_texts` do `Reader` são esses com o padrão no lugar da falha. `AttachmentError::ReaderFailed` (mensagem `attachment_reader_failed`, nos quatro idiomas) recusa o PDF cuja leitura falhou ao importar, anexar ou trazer de antes de uma troca de chaves, sem guardar nada; na troca, o arquivo trazido espera a próxima abertura do cofre.
- Teste `crates/qn-core/tests/leitor_falho.rs`: com um leitor que não abre, importar e anexar recusam com `ReaderFailed`, nada fica guardado e `pdf_passages` dá `None`.
- Dependências novas, aprovadas pelo usuário: `landlock` 0.4.8 (MIT ou Apache-2.0) e `seccompiler` 0.5.0 (Apache-2.0 ou BSD-3-Clause), só no Linux, com `enumflags2` trazida pelo landlock.

### Mudado

- `crates/qn-core`: `attachment.rs` (ficha ao importar, DOI de um PDF e `attachment_copy`) e `pdf_search.rs` (`pdf_passages`) leem pelo `qn_leitor`. `pdf_passages` passa a devolver `Option`: `None` quando o leitor falhou, e o indexador então não grava nada no lugar dos trechos que o PDF já tinha.
- `apps/desktop/src-tauri/src/semantic.rs`: um PDF em que o leitor falhou fica de fora do indexador até o app abrir de novo (`pdf_unread`), para um arquivo que sempre derruba o leitor não segurar os outros.
- `crates/qn-leitor`: o leitor se marca como não depurável (`prctl(PR_SET_DUMPABLE, 0)`, recurso `process` do `nix` que o qn-ask já usa) antes de ler o pedido; num processador que o seccompiler não conhece, `lock_down` falha e o leitor não lê (antes, seguia só com o Landlock); o DOI volta exatamente como o leitor o leu (ler o item CSL o limpava de novo, e um `%25` virava `%`). O teste de memória curta só exige a falha no Linux, onde o limite de memória vale.
- Documentação do `qn-leitor`, do plano e dos changelogs: o que vale em cada sistema (Linux: limites, não depurável, seccomp e Landlock quando o kernel tem; macOS: limites de arquivos e de CPU, e o de memória pedido sem garantia, porque varia com a versão e ainda não foi testado num Mac; Windows: só o processo separado e o tempo) e que o que o leitor devolve é aceito como verdade.
- `apps/desktop/src-tauri`: `main` chama `qn_leitor::serve_if_asked` antes de tudo e `run` chama `use_helper` com o próprio executável (sem ele, os leitores não abrem e o PDF não dá nada, nunca lê no processo); `ask.rs` (ficha pelo modelo, GROBID, verificação e resumo) lê pelo `qn_leitor`.
- `qn-leitor`: `limit_self_early` e `limit_self` devolvem `Result`; um `setrlimit` recusado faz o leitor sair com o código 3 sem ler nada, exceto o `RLIMIT_AS` no macOS, cujo resultado continua sem checagem.
- `crates/qn-core`: um arquivo trazido de antes de uma troca de chaves em que o leitor falhou entra em `Workspace::carry_unread` e o `carry_owed` o pula até o cofre abrir de novo, guardando os pedaços; antes, cada poll tentava de novo e podia segurar o cofre por até 60 s. `read_details` junta as duas leituras da ficha (importar e trazer) e tem um gancho de teste (`fail_pdf_reader`). Teste novo `a_carried_file_the_reader_fails_on_waits_for_the_next_session`.
- Documentação do `qn-leitor`, do plano e dos changelogs, depois da revisão: não depurável barra só a inspeção comum do mesmo usuário (`CAP_SYS_PTRACE` ainda inspeciona); o Landlock limita só TCP (bind e connect), e o seccomp recusa os outros sockets; o `RLIMIT_NOFILE` de 4 deixa um descritor livre (o 3, para o Landlock), antes das trancas; a regra de Rust seguro (`unsafe_code = forbid`) vale só para os crates do workspace, não para lopdf e encoding_rs, e uma resposta errada pode vir também de erro de lógica.
- `docs/PLANO-DE-MATURIDADE.md`: fase 14, item 8 e entrega 5 com o leitor isolado e o que fica em aberto no macOS e no Windows.

## [v0.9.63] - 2026-12-07

### Em linguagem simples

#### Mudado

- **"Salvar cópia" agora entrega uma cópia limpa.** Um PDF pode carregar, além das páginas, coisas que um leitor de PDF executa: scripts, ações que rodam ao abrir, formulários, links e até outros arquivos escondidos dentro dele. A cópia que vai para Downloads leva todas as páginas do artigo e deixa tudo isso de fora. Quem precisar do arquivo exatamente como foi guardado marca "Salvar o arquivo original", e o app diz o que ele pode trazer. É como receber um livro sem os encartes e bolsos escondidos: as páginas para ler continuam todas lá.
- **Um PDF que não pode ser limpo avisa.** Se o arquivo for cifrado, estiver danificado ou for grande demais para reescrever, o app diz que não dá para fazer a cópia limpa e só o salva como original, se a pessoa marcar essa opção.
- **O nome salvo perde terminações de programa.** O nome já não podia ter pastas, nomes reservados do Windows nem o caractere que inverte o texto, e sempre terminava em `.pdf`. Agora, uma terminação de programa escondida no nome também sai: `artigo.pdf.exe` vira `artigo.pdf`, e `leia-me.exe` vira `leia-me.pdf`, para que uma terminação de programa conhecida não fique escondida atrás do `.pdf`; uma terminação repetida ou disfarçada com espaço ou caractere proibido também sai.
- **Nada muda na sincronização.** Esta versão conversa com servidores e aparelhos da v0.9.62.

### Mudado

- `crates/qn-cite/src/pdf.rs`: `clean_pdf`, a cópia do arquivo inteiro com os mesmos cortes de `first_pages_pdf` (catálogo, páginas e todo dicionário: `Names`, `OpenAction`, `AA`, `AcroForm`, `AF`, `Annots`, `Metadata` e afins); `CUT_FROM_PAGE` passa a tirar também `PresSteps`, os passos de apresentação cujos nós podem levar um script.
- `crates/qn-core/src/attachment.rs`: `Workspace::attachment_copy(id, clean)` (o original aberto é apagado da memória com `Zeroizing` depois da cópia) e o erro `AttachmentError::CannotClean`; teste `a_saved_copy_is_clean_unless_the_original_is_asked_for` (um PDF com JavaScript ao abrir, script nos passos de apresentação e arquivo associado sai sem eles e com o texto, o original volta igual, e um falso PDF não tem cópia limpa).
- `apps/desktop/src-tauri`: `attachment_save` ganha `original` e usa `attachment_copy`; `save_pdf` limpa o nome primeiro (`sanitized`, o mesmo de `save_export_with`) e só então tira toda terminação de programa (`RUNNABLE`, com os pacotes `msix`/`appx`) com `without_runnable`, antes e depois do corte de tamanho (`a.exe.scr.pdf`, `a.ex?e.pdf` e `a.exe .pdf` viram `a.pdf`), com testes; a mensagem `attachment_cannot_clean` nas quatro línguas.
- `apps/desktop/src/components/Attachments.tsx`: `SaveCopyDialog`, com a opção do original desmarcada a cada vez e o texto que diz o que cada escolha leva; testes.
- `docs/PLANO-DE-MATURIDADE.md`: fase 14, item 8 e entrega 5 em parte, com o achado de que hoje nenhum anexo de outra conta chega pela sincronização; o glisse entra no backlog da fase 12.

## [v0.9.62] - 2026-12-07

### Em linguagem simples

#### Mudado

- **O servidor não fica preso a um pedido que demora demais.** Cada mensagem que chega ao servidor de sincronização tem agora um tempo máximo de trabalho: 30 segundos lendo e gravando no banco e conferindo assinaturas. Um pedido feito para prender o servidor (por exemplo, um que force uma busca enorme) é cortado nesse prazo, e a conexão é fechada; o aparelho se conecta de novo e continua de onde parou. O tempo em que o servidor só espera o aparelho receber o que mandou não entra na conta, e quem pede para acompanhar milhares de notas de uma vez (um aparelho novo) tem o prazo contado nota por nota. O corte nunca acontece no meio de um passo já começado, como gravar uma edição e avisar os outros aparelhos dela: esse passo termina primeiro. É como o relógio de xadrez: corre enquanto o servidor pensa, para enquanto ele espera a vez do outro, e um lance já começado é jogado até o fim.
- **Quem para de ler é desligado.** Um aparelho que deixa de receber o que o servidor manda, por cinco minutos, é desconectado, em vez de ficar ocupando o servidor para sempre. Um aparelho só lento, mas recebendo, não é afetado.
- **Um anexo anunciado além de 100 MB é ignorado pelo aparelho.** O app nunca guarda um arquivo maior que 100 MB, e cada arquivo vai em pedaços de 1 MB. Se a lista de arquivos da conta disser que vem um arquivo maior que isso, ou com um número de pedaços que não bate com o tamanho (o que só um aparelho roubado ou com defeito escreveria), o aparelho não espera esse arquivo, não o mostra como "chegando" e não guarda nenhum pedaço dele. Assim, um número inventado de milhões de pedaços não custa nada.
- **Nada muda no protocolo.** Esta versão conversa com servidores e aparelhos da v0.9.61.

### Mudado

- `crates/qn-sync-server/src/conn.rs`: `WORK_LIMIT` (30 s) por mensagem, medido por `Budget` (um relógio que para enquanto `Conn::send` espera vaga na fila para o cliente, `wait_begins`/`wait_ends`, e recomeça a cada documento de um `Subscribe`, `restart`); um passo que grava e depois avisa as conexões ao vivo (`Push`, `Grant`, `Revoke`, `SendEnvelope`, `RevokeDevice`, `CloseAccount`, `Compact`, `DeleteDoc`) segura o relógio com `Budget::hold`, e o limite espera ele acabar, para nunca cortar entre a gravação e o aviso; `within` roda `Conn::handle` até acabar ou gastar o limite, e então a conexão fecha com um aviso no log. A escrita para o cliente saiu para `write_out`, que desiste de um cliente que leva mais de `SEND_STALL` (5 min) para aceitar um quadro, inclusive no `close`, fechando a fila da conexão. O `IDLE` (90 s) já cobria a chegada de uma mensagem inteira, o que agora está escrito. Testes com o tempo pausado: `work_past_the_limit_is_stopped`, `waiting_on_the_client_and_a_new_unit_of_work_do_not_count`, `a_held_step_finishes_before_the_limit_stops_the_work` e `the_writer_gives_up_on_a_client_that_stops_reading`.
- `crates/qn-core/src/attachment.rs`: `ManifestAttachment::fits` (tamanho até `MAX_ATTACHMENT_BYTES` e `pieces == piece_count(size)`); `awaited_files` deixa de fora quem não cabe, e `Workspace::take_piece` (`sync.rs`) recusa pedaços dele no lugar do antigo `MAX_PIECES`, que saiu. Teste `a_file_listed_past_the_ceiling_is_not_awaited` com um anúncio de `u32::MAX` pedaços, um com um pedaço a mais e um de 100 MB + 1 byte.
- `crates/qn-sync-server/Cargo.toml`: `tokio` com `test-util` só nos testes (sem crate nova).
- `docs/PLANO-DE-MATURIDADE.md`: fase 14, item 3 e entrega 3 feitos.

## [v0.9.61] - 2026-12-06

### Em linguagem simples

#### Mudado

- **O servidor de sincronização continua sem ler o que guarda, e agora isso é conferido.** Os PDFs e as notas chegam ao servidor cifrados, em pedaços, e ele só os guarda e repassa. Um arquivo feito para atacar quem o abre (um PDF malicioso, por exemplo) não tem com o que atacar no servidor, porque lá não existe nenhum programa que abra PDF, imagem, arquivo compactado ou documento do Office. Agora um teste quebra a montagem do app no dia em que alguém, sem querer, trouxer para o servidor um leitor desses, fizer o servidor gravar arquivos no disco ou criar um endereço que entregue um arquivo pelo navegador. É como uma agência dos Correios que não tem abridor de cartas no balcão: se ninguém pode abrir os envelopes ali, uma carta com veneno dentro não faz mal a quem trabalha lá.
- **Ninguém mexe no que é de outra conta, nem forjando o endereço.** Testes novos fazem um estranho, alguém que só lê e alguém que edita tentarem, com o identificador de uma nota de outra pessoa, apagá-la, trocar o conteúdo dela, compartilhá-la, tirar alguém dela, publicar uma chave nova ou mandar uma chave falsa aos membros. Tudo é recusado e a nota fica como estava. Também ficou provado que quem só lê não consegue se promover, que ninguém tira um convite da caixa de outra pessoa mesmo sabendo o número dele, que ninguém desliga o aparelho de outra conta e que quem fica tentando é desconectado na quinta recusa.
- **Nada muda para quem usa o app.** O servidor já se comportava assim; esta versão só trava esse comportamento com testes. Conversa com servidores e aparelhos da v0.9.60.

### Mudado

- `crates/qn-sync-server/tests/sem_leitores.rs` (novo): `the_server_builds_no_reader_of_file_formats` roda `cargo tree --frozen -e normal` no servidor e falha se aparecer uma crate de `FORMAT_READERS` (leitores de PDF, imagem e fonte, arquivos compactados, descompressão, Office e XML, áudio e vídeo, adivinhação de tipo), conferindo antes que a lista trouxe `qn-sync-server`, `tokio` e `axum` (um comando quebrado não passa vazio); `no_piece_becomes_a_file_on_disk` falha se o código de `src/` (em qualquer subpasta) tiver, fora de comentários, os identificadores `fs`, `File`, `OpenOptions`, `DirBuilder`, `Mmap` ou `MmapMut` (pegando também `use std::{fs}` e `use tokio::fs as disk`); `no_route_hands_out_a_file` lê cada `.route("…")`, mesmo várias na mesma linha, exige que sejam só `/v1/sync` e `/health`, e recusa à parte `route_service`, `nest`, `nest_service`, `fallback`, `merge`, `ServeDir` e `ServeFile`; `the_guards_catch_what_slips_past_a_plain_search` confere as guardas em código feito para escapar de uma busca simples.
- `crates/qn-sync-server/tests/server.rs`: `forged_ids_reach_nothing_of_another_account`, na memória e no Postgres (`database`): estranho, leitor e editor mandam, cada pedido numa conexão própria, `Push` de dados (menos o editor), `Push` de época de chave, `Compact`, `DeleteDoc`, `Grant`, `Revoke`, `Settle` e `SendEnvelope` citando o documento, e o estranho também `Subscribe` sem sal; cada um recebe `Forbidden` (ou `BadRequest` quando o pedido concede ou tira a própria conta). Depois: o leitor que se concede `Editor` recebe `BadRequest`; `AckEnvelope` com o id de um envelope de outra conta não o apaga; `RevokeDevice` assinado por outra identidade sobre o aparelho da dona dá `NotFound` e o aparelho continua entrando; o histórico, os membros e os papéis seguem iguais; e a quinta recusa encerra a conexão (`MAX_STRIKES`). O histórico é lido por um aparelho que não escreveu nele (a leitura de recuperação deixa de fora o que o próprio aparelho mandou) e pela leitora, conferindo os três itens.
- `docs/PLANO-DE-MATURIDADE.md`: fase 14, itens 1 e 5 feitos.

## [v0.9.60] - 2026-12-06

### Em linguagem simples

#### Mudado

- **O PDF que ainda está chegando aparece na nota.** Quando outro aparelho anexa um PDF, ele agora aparece na hora na fila de anexos da nota, meio apagado, com quanto já chegou ("Chegando… 40%"). Antes ele só aparecia quando chegava inteiro, e quem abria a nota não sabia que havia um arquivo a caminho.
- **Um envio que não terminou é dito com todas as letras.** Se o aparelho que mandou o PDF parou antes de terminar e o servidor esvaziou o envio depois de 30 dias (v0.9.59), a nota mostra "Envio não concluído", e passar o mouse explica: o PDF chega quando aquele aparelho se conectar de novo, se ainda tiver o arquivo. É como o rastreio da encomenda dizer "devolvida ao remetente" em vez de deixar você esperando na janela. O aviso some quando chega a este aparelho o primeiro pedaço enviado depois do esvaziamento, e o progresso volta. Um leitor de tela também é avisado, uma vez, quando o envio para e quando volta, sem ler cada pedaço.
- **Nada muda no servidor nem no protocolo.** Esta versão conversa com servidores e aparelhos da v0.9.59.

### Mudado

- `crates/qn-store`: `mark_upload_interrupted`, `upload_interrupted`, `interrupted_uploads` e `clear_upload_interrupted`, guardados na tabela `meta` como `upload_interrupted:<id>` (sem migração); a marca sai quando o arquivo é guardado (`insert_attachment` recebido), quando o que veio dele é descartado (`drop_inbox`), quando ele sai do manifesto antes de chegar qualquer pedaço (`Workspace::finish_inbox`) e em `clear_sync_state`.
- `crates/qn-core/src/sync.rs`: `document_reaped`, no caso do aparelho que só espera o arquivo (nem guardado, nem cópia), marca o envio como não concluído se o arquivo está no manifesto e o cursor do documento não passou do esvaziamento (um aviso repetido depois de o reenvio começar não volta a marcar), e avisa a janela; `receive` tira a marca só quando guarda um pedaço de depois do esvaziamento (um pedaço recusado move o cursor mas não diz que o envio voltou), na mesma transação que avança o cursor (uma parada entre os dois não deixa o aviso preso), e avisa a janela a cada pedaço guardado, para o progresso andar. Quando chega uma mudança do manifesto, as notas cuja lista de arquivos a caminho mudou (arquivo listado antes do primeiro pedaço, ou tirado antes de chegar) também vão em `incoming` (`changed_notes`). Esses avisos vão no campo novo `SyncChanges::incoming`, que só faz a fila de anexos da nota ler de novo: `attachments` continua só para arquivo que chegou ou saiu, e assim a ficha da referência (que também lê de novo com ele) não interrompe um preenchimento a cada pedaço. A lista dos arquivos a acompanhar passa a vir de `Workspace::awaited_files`.
- `crates/qn-core/src/attachment.rs`: `IncomingAttachment` e `Workspace::incoming_attachments`, os PDFs da nota ainda a caminho, com pedaços recebidos, total de pedaços e a marca; `awaited_files`, a mesma regra que o Sync usa para saber o que buscar (listado, nota presente, nem guardado nem guardado com outro id).
- App: o comando `attachments_incoming`, `api.incomingAttachments` e o tipo `IncomingAttachment`; `AttachmentsBar` lê as duas listas em separado (uma falha não esconde a outra) e mostra cada PDF a caminho com `cloud_sync` e a porcentagem, ou `cloud_off`, "Envio não concluído" e a explicação, sem salvar nem remover; ler de novo a mesma nota não esvazia a lista nem fecha uma pergunta de salvar ou remover aberta (só a troca de nota, ou o arquivo sumir, fecha); uma região `role="status"` sempre presente diz a um leitor de tela quando um PDF a caminho para ou volta (`incomingNews`), e nunca cada pedaço; `Workspace` lê de novo só essa fila quando chega `incoming`; textos em pt-BR, en, es e zh-CN.
- Testes: `an_awaited_file_left_unfinished_says_so_until_it_is_sent_again` (`qn-core`: progresso, marca no esvaziamento, pedaço recusado que não tira a marca, marca tirada pelo reenvio, aviso repetido ignorado, arquivo guardado no último pedaço), `a_file_listed_or_taken_off_elsewhere_tells_its_note` e `changed_notes_names_every_note_whose_awaited_files_changed`, a marca em `qn-store` (`clear_sync_state`, recebimento, `drop_inbox`) testes de `Attachments.test.tsx` (os dois estados, a lista guardada que aparece mesmo se a outra falhar, a pergunta que fica aberta enquanto chegam pedaços e fecha se o arquivo some, e o aviso ao leitor de tela) e um de `Sync.test.tsx` (`incoming` lê de novo a fila e não a ficha).
- `docs/PLANO-DE-MATURIDADE.md`: fase 14, o aviso que ficou de limite na v0.9.59.

## [v0.9.59] - 2026-12-06

### Em linguagem simples

#### Mudado

- **Envios interrompidos não ocupam espaço para sempre.** Quando um aparelho começava a mandar um arquivo grande e nunca mais voltava (perdido, formatado, desinstalado), os pedaços que já tinham subido ficavam no servidor contando no espaço da conta até ela ser encerrada. Agora o servidor guarda cada arquivo novo como "a caminho" até um aparelho confirmar que ele chegou inteiro, e esvazia o que ficou 30 dias a caminho sem ninguém mexer, devolvendo o espaço à conta. É como a encomenda que fica no balcão dos Correios: se ninguém vem buscar no prazo, ela volta ao remetente e libera a prateleira, mas quem tem o recibo pode mandá-la de novo.
- **Nada se perde por isso.** Cada aparelho confirma o arquivo assim que todos os pedaços e a lista de anexos da conta estão no servidor, e um aparelho que recebeu o arquivo também confirma, então basta um deles voltar. Se o servidor esvaziou um envio, o aparelho que ainda guarda o arquivo manda tudo de novo na próxima conexão, sozinho, e só confirma depois. Uma confirmação antiga, de antes de o servidor esvaziar, não vale: o servidor pede o envio de novo.
- **Arquivos já enviados ficam como estão.** O que subiu antes desta versão conta como confirmado e nunca é esvaziado.
- **Quem hospeda escolhe o prazo.** A variável `QN_ORPHAN_DAYS` muda os 30 dias (`0` desliga a limpeza); o servidor confere uma vez por hora.
- **Servidor e apps precisam ser atualizados juntos.** O protocolo do Sync passa a ser o 13, porque um app de antes não saberia confirmar os arquivos e o servidor esvaziaria os envios dele.
- **Limites.** Um aparelho que só acompanha um arquivo esvaziado (sem tê-lo inteiro) ainda não mostra que o envio não foi concluído: isso vem numa versão próxima. Se o aparelho que mandou cair no instante entre o último pedaço e a confirmação, e nenhum outro aparelho receber o arquivo em 30 dias, o envio é esvaziado; quando ele voltar, manda de novo.

### Mudado

- `crates/qn-sync-proto`: `PROTOCOL_VERSION` passa a 13. `Sub.intent` (`SubIntent::{Plain, Upload, Follow}`): quem manda um arquivo (`Upload`) cria o documento como provisório e renova o prazo dele a cada inscrição; quem só espera o arquivo (`Follow`) não renova. `ClientMsg::Settle { doc, reaped_seen }` confirma um arquivo inteiro e é respondido com `ServerMsg::Settled { doc }`, ou com `ServerMsg::Reaped { doc, head }` quando o servidor esvaziou o documento depois do esvaziamento que o aparelho viu.
- `crates/qn-sync-server/src/pg.rs` e `repo.rs`: migração que acrescenta a `qn_docs` as colunas `provisional`, `touched_at` e `reaped_head` e o índice `qn_docs_provisional` (os documentos de antes ficam com `provisional = false`); `create_doc(doc, owner, intent)`, `Repo::settle` (`Settling`), `reaped_head`, `provisional_before` e `reap`, que apaga as atualizações, devolve o uso à conta, guarda `reaped_head = head`, mantém a linha e a cabeça (um envio novo continua a numeração) e limpa os ids vistos, também no repositório em memória.
- `crates/qn-sync-server/src/lib.rs` e `main.rs`: `Options.orphan_after` e `Options.reap_every`; a tarefa `reaper` roda a cada hora (`reap_untouched`, de 100 em 100 documentos, com a trava do documento no hub) e para quando o servidor fecha; `QN_ORPHAN_DAYS`. `hub.rs`: `Live::Reaped` avisa na hora quem acompanha o documento. `conn.rs`: o pedido `Settle` (só o dono; documento que não existe responde `Settled`) e o `Reaped` mandado logo depois de `Subscribed` a uma inscrição `Upload` ou `Follow` de um documento esvaziado e ainda não confirmado.
- `crates/qn-store`: migração 13 com a tabela `attachment_unsettled` (preenchida com os arquivos que ainda têm pedaços por subir e as cópias na fila) e o gatilho que a limpa quando o anexo sai; `settles_ready`, `unsettled_reaped_seen`, `settled` (só tira a linha se o esvaziamento citado for o último visto) e `reaped` (volta todos os pedaços a não enviados, na mesma transação); `insert_attachment`, `put_copy_pieces`, `drop_copies` e `clear_sync_state` mantêm a tabela.
- `crates/qn-core/src/sync.rs`: `all_targets` inscreve com `Upload` os arquivos a mandar e as cópias, e com `Follow` os listados que faltam; `settles_owed` confirma quando o arquivo não tem pedaço por subir nem cópia na fila, o índice da conta está todo no servidor e o cofre não está mudando de conta; `document_reaped` volta os pedaços à fila (ou põe de novo na fila a cópia de um arquivo recebido, `Workspace::queue_copy`) e ignora um aviso repetido de um esvaziamento já tratado; uma confirmação (`Ack`) de um pedaço anterior ao esvaziamento não marca o pedaço como enviado.
- Testes: `orphans_are_emptied_on` (memória e Postgres: renovação por `Upload`, nenhuma por `Follow`, uso devolvido, confirmação antiga recusada), `an_emptying_is_told_and_the_upload_goes_again` (ponta a ponta no servidor, memória e Postgres), a migração do protocolo 13 em `a_migration_fences_the_previous_version`; `settles_wait_for_every_piece_and_follow_emptyings` e `a_vault_from_before_settles_only_what_it_still_sends` em `qn-store`; `an_upload_is_settled_and_sent_again_after_an_emptying` e `a_received_file_settles_and_fills_an_emptied_upload` em `qn-core`; ponta a ponta `a_settled_upload_outlives_the_emptying_pass` (`crates/qn-sync-client/tests/pedacos_orfaos.rs`: servidor real que esvazia a cada 100 ms o que ficou 1 s parado; o PDF confirmado pelos dois aparelhos continua inteiro para um terceiro).
- Revisão (CodeRabbit): `reap` mantém as épocas de chave (`KeyEpoch`) e recalcula o uso pelo que sobrou; `compact` também conta como atividade no Postgres; `reap_every` zero cai no padrão de 1 hora; as tarefas de fundo (`storage_alarm` e `reaper`) seguram o estado por `Weak` e terminam quando o app é solto; no cliente, `SyncSession::release` devolve um `Settle` não enviado, `settles_owed` emite no máximo `SETTLE_SCAN` por vez e um `Reaped` não mais novo que o último `Settled` é ignorado; o teste de compatibilidade decodifica um quadro gravado do protocolo 12 e o de ponta a ponta espera um envio sentinela ser esvaziado em vez de uma pausa fixa.
- `docs/PLANO-DE-MATURIDADE.md`: fase 14, entrega 2, os pedaços órfãos de envios interrompidos.

## [v0.9.58] - 2026-12-06

### Em linguagem simples

#### Mudado

- **Cada conta tem um teto de espaço no servidor do Sync.** Até aqui, uma conta podia mandar quanto quisesse e encher o disco do servidor, travando todo mundo. Agora o servidor conta, por conta, quanto ela guarda (5 GiB e um milhão de itens por padrão) e quanto manda por dia (2 GiB), e recusa o que passaria do teto. É como um condomínio que dá a cada apartamento um box na garagem: ninguém deixa o carro do vizinho sem vaga. Quem hospeda o servidor muda os tetos com `QN_QUOTA_STORAGE_MIB`, `QN_QUOTA_ITEMS` e `QN_QUOTA_DAILY_MIB`, e o servidor avisa no log quando o total guardado passa de `QN_STORAGE_ALERT_GIB` (50 GiB por padrão).
- **Uma conta cheia não fica muda.** Itens pequenos (edições de texto, até 64 KiB) ganham uma folga além do teto, para você ainda poder apagar coisas e escrever enquanto libera espaço. O índice da conta (a lista de pastas e de notas) tem um espaço só dele para mudanças pequenas (até 256 MiB e 100 000 itens no histórico do próprio índice), então apagar uma nota não espera por espaço, mesmo numa conta já cheia. Se nem o histórico do índice tem mais espaço (uma conta de antes deste limite, com o índice já acima dele), o app dobra o índice no servidor numa cópia só, que já leva a exclusão, e a nota é apagada depois que essa cópia chega. Se nem a dobra couber (um índice grande demais, ou que mesmo dobrado não cabe), a nota é apagada antes da mudança no índice, porque é ela que libera o espaço; junto com a exclusão vai um recibo selado com a chave da sua conta, que o servidor guarda e entrega aos seus outros aparelhos: os que acompanham a nota a tiram na hora (um aparelho que ainda espera a chave dela a tira quando voltar a acompanhá-la), mesmo que o aparelho que apagou desligue antes de mandar a mudança do índice (aí é o próximo aparelho que a manda). Exceção: uma exclusão que já estava na fila de uma versão anterior do app continua esperando a mudança do índice, como antes, e só sai quando o espaço for liberado de outro jeito. É como o cartório que guarda a certidão: qualquer herdeiro pode mostrá-la, e ninguém de fora consegue forjar uma, nem o próprio servidor, que não tem a chave. As trocas de chave nunca são recusadas por falta de espaço, para uma remoção de membro sempre valer.
- **O app avisa e espera, sem perder nada.** Quando o servidor recusa um envio por falta de espaço, o app avisa uma vez, guarda o que não subiu e tenta de novo em 15 minutos, mesmo que a conexão caia e volte nesse meio-tempo (se o aparelho não conseguir guardar ou ler a pausa, pode tentar uma vez antes; o servidor confere a cota de novo e recusa se ainda não houver espaço). Antes disso, só quando o servidor confirma que uma nota ou um anexo removido daquela conta cheia foi apagado: apagar texto não adianta a nova tentativa, e uma pausa pelo envio do dia sempre espera o seu tempo. Se foi um anexo grande, só os grandes esperam; o texto continua indo. O espaço é cobrado do dono de cada nota: se uma nota compartilhada com você mora numa conta cheia, as mudanças das notas daquele dono esperam (não só as daquela nota), e as suas notas continuam subindo. Uma limpeza do histórico recusada por falta de espaço continua devida e sai sozinha depois. O aviso aparece no máximo uma vez por hora, mesmo que a conexão caia e volte (se o aparelho não conseguir ler ou guardar a hora do último aviso, ele pode aparecer de novo na conexão seguinte).
- **A janela de sincronização mostra o espaço usado.** Uma barra mostra quanto da sua cota está ocupado, quantas alterações estão guardadas e quanto você mandou hoje, com um aviso quando o espaço ou as alterações passam de 90%.
- **Anexos removidos saem do servidor.** Até aqui, tirar um arquivo de uma nota apagava só a cópia deste aparelho: os pedaços cifrados continuavam no servidor ocupando espaço. Agora o app pede ao servidor que apague esses pedaços. Limite: arquivos removidos em versões anteriores continuam no servidor, e apagar a nota deles não os remove, porque o app já não sabe que existem; saem quando a conta é encerrada.
- **Servidor e apps precisam ser atualizados juntos.** O protocolo do Sync passa a ser o 12, porque um app de antes não entenderia a resposta "sem espaço" e pararia a sincronização.

### Mudado

- `crates/qn-sync-proto`: `PROTOCOL_VERSION` passa a 12; `ClientMsg::Usage`, `ServerMsg::Usage(Usage)`, `ServerMsg::OverQuota { doc, update, limit }` e `QuotaLimit { Storage, Items, Daily }`; `SMALL_ITEM` (64 KiB), o tamanho até o qual um item ganha a folga, compartilhado por servidor e cliente.
- `crates/qn-sync-server/src/limits.rs`: `Quotas` (tetos e folgas, com `manifest_grace` e `manifest_items_grace`: o espaço próprio, 256 MiB e 100 000 itens, do histórico do índice da conta para itens pequenos), `Ceiling` (os tetos que valem para um item, com a folga se ele for pequeno, e `own_log`: um item pequeno do índice que a conta recusa ainda entra se o histórico do próprio índice, com ele, couber nesse espaço; esse é o espaço do log do próprio índice, não um teto da conta: uma conta já acima dos tetos, por tetos mais baixos ou pela recontagem do protocolo 12, ainda aceita mudanças pequenas do índice enquanto esse log couber, e os bytes delas somam no total dela), `Quotas::check` (armazenamento e dia de pelo menos 16 MiB, o maior item aceito, e ao menos 1 item: o servidor não inicia com tetos em que um item nunca caberia), `Quotas::manifest_ceiling`, `passed` (qual teto foi passado) e `DailyBudget` (o envio do dia, em memória, por conta, numa janela de 24 h; recomeça quando o servidor reinicia). `take` devolve um recibo (`Taken`) e `give_back` só devolve bytes ao mesmo dia em que foram reservados.
- `crates/qn-sync-server/src/pg.rs`: migração que acrescenta `used_bytes` e `used_items` a `qn_accounts` e os preenche a partir do que cada dono já guarda; `add_usage` confere e grava o uso na mesma instrução (`UPDATE ... WHERE used_bytes + $n <= teto`, só para a medida que cresce, com os parâmetros fixados em `int8`), dentro da transação que grava o item, para dois envios ao mesmo tempo não passarem juntos do teto; a ordem das travas é sempre a linha da conta e depois a do documento (`append`, `compact`, `delete_doc`, `close_account`). Uma dobra (`compact`) só é limitada na medida que aumenta e desconta o que apaga; apagar uma nota desconta o registro dela. A contagem a partir dos registros (`RECOUNT_USAGE`) é a mesma na migração e no teste que confere os contadores. Cada passo de migração depois do que cria `qn_writer` aumenta antes a geração do escritor, então um servidor da versão anterior ainda rodando perde o direito de gravar e não escreve sem contar o uso. O espaço próprio do índice é conferido só quando a conta recusa: o uso entra primeiro (o que trava a linha da conta), depois a linha do documento, e o tamanho do histórico é lido; sem espaço, a transação é desfeita.
- `crates/qn-sync-server/src/repo.rs`: `RepoError::OverQuota`, `append`/`compact` recebem o `Ceiling`, `usage` e `total_stored`, também no repositório em memória, que guarda o total de cada documento (`Doc.kept`) em vez de percorrer todos os itens a cada envio.
- `crates/qn-sync-server/src/conn.rs`: o uso é cobrado do dono da nota; o envio do dia, de quem escreve. Uma recusa é respondida com `OverQuota` e não conta como falta do cliente. Um envio repetido que o servidor já guardou recebe a confirmação mesmo com o dia esgotado. Uma dobra que passaria do teto recebe `OverQuota` (o app a mantém devida), e as dobras contam no dia de quem escreve, com os bytes devolvidos se a dobra não entrar. O índice da conta do dono usa `manifest_ceiling`. Os envelopes contam no dia de quem manda (`DailyBudget::count`), mas não são recusados pelo envio do dia nem pelos tetos de espaço: convites e trocas de chave não esperam espaço. Ainda são recusados quando grandes demais e pelo que pode esperar (`EnvelopeCaps`): no máximo 1 000 envelopes na caixa de entrada de cada destinatário (`INBOX_FULL`) e 512 MiB esperando de cada remetente, somadas todas as caixas (`SENT_FULL`, cerca de 16 000 convites de 32 KiB), para uma conta não encher o disco espalhando envelopes por muitas caixas. Os limites por endereço não valem para eles. Os dois tetos são conferidos na mesma etapa que grava o envelope (`Repo::push_envelope` com `EnvelopeCaps`, dentro da trava em memória e da trava dos contadores com a transação no Postgres, com um índice novo por remetente), então envios ao mesmo tempo não passam deles; `envelope_count` saiu. O app trata a recusa como a de caixa cheia: o convite fica guardado no aparelho e sai de novo na próxima conexão (`PendingShare`). O log da recusa separa quem escreveu do documento. `ClientMsg::Usage` responde com o uso, o envio do dia e os tetos.
- `crates/qn-sync-server/src/lib.rs` e `main.rs`: `Options.quotas` e `Options.storage_alert`; `storage_alarm` confere o total guardado a cada hora e para quando o servidor fecha; as variáveis `QN_QUOTA_*` e `QN_STORAGE_ALERT_GIB`, com erro claro para um valor que não é número ou para tetos abaixo de um item. O alarme soma o que as contas guardam (`used_bytes`), não o disco: o espaço livre do disco fica para o monitoramento de quem hospeda.
- `crates/qn-core/src/sync.rs`: `SyncSession` pausa os envios depois de um `OverQuota`, por dono do documento (`PauseFor::Owner`) ou pelo dia (`PauseFor::Day`) (`QuotaPause`, `Workspace::hold_for_quota`): só os itens grandes quando um item grande foi recusado, todos os de dados quando um pequeno foi recusado; as dobras quando uma dobra foi recusada (a dobra do histórico não é paga e sai de novo). Itens pequenos do índice da conta não esperam pelos tetos do próprio dono; trocas de chave nunca esperam. A pausa é conferida antes de assinar e cifrar (`quota_holds` em `poll_into` e `push_pieces`), para não refazer a cifra a cada rodada. Uma pausa por dono acaba em 15 minutos ou quando o servidor confirma a remoção de um documento daquele dono; uma pausa pelo dia só acaba no tempo dela. Os envios guardados então voltam à fila. As pausas ficam no cofre (`sync_quota_pauses`, com o servidor a que se referem) e são lidas uma vez por conexão (`quota_pauses_loaded`), sem passar do tempo de uma pausa nova: cair e voltar não encurta a espera. Se o cofre não puder ser lido ou gravado, a conexão seguinte começa sem elas e pode tentar uma vez antes da hora; o servidor confere a cota de novo, e a pausa recomeça se ele recusar (o log avisa quando a gravação falha). Uma mudança para uma conta nova, no mesmo servidor ou em outro, apaga as pausas guardadas com o resto do estado do Sync (`Store::clear_sync_state`), para a conta nova não esperar o espaço ou o dia da antiga. Uma dobra pedida por um comando (`compact_note_paying`) é recusada durante a pausa das dobras; nada é limpo nem selado, e o comando deve ser pedido de novo depois da pausa. Uma recusa pelo dia de um item pequeno pausa também as dobras, e a de uma dobra pequena pausa também os dados; uma dobra recusada do índice volta a ser devida (`fold_sizes` guarda o tamanho da dobra mais nova de cada documento). O aviso sai no máximo uma vez por hora (`sync_quota_said_at` no cofre; se o cofre não puder ler ou gravar essa hora, o aviso pode sair de novo a cada conexão), e o app pede o uso quando uma pausa começa (`sync_usage`, `SyncChanges.usage`).
- `crates/qn-core/src/sync.rs`, índice sem espaço: quando o servidor recusa por tetos da conta uma mudança nossa ao índice, `SyncSession::manifest_full` faz `manifest_fold_owed` dobrar o índice mesmo sem dívida e com mudanças na fila (nenhuma ainda a caminho), com elas na base, e parar de mandá-las uma a uma; `Compacted` marca como enviadas as mudanças que a dobra levou (`Store::mark_manifest_synced_through`, só até a última que existia quando a dobra foi feita) e pede uma nova rodada, e a exclusão da nota, que espera o índice todo no servidor, vai depois. Uma dobra recusada volta ao envio uma a uma, e uma mudança recusada tenta a dobra de novo quando a pausa das dobras acaba. Quando a dobra para ganhar espaço não pode ajudar (a base passa do que o servidor aceita, `SyncSession::fold_base_cap`, ou o servidor a recusa pelos tetos da conta), `SyncSession::deletes_before_index` deixa, até o fim da conexão, as exclusões devidas saírem antes das mudanças do índice que as tiram (`deletes_owed`): é a exclusão que libera o espaço, e a mudança continua na fila. Isso vale para a nota nossa, que o recibo tira dos outros aparelhos; um anexo removido sozinho (`PendingDelete.behind_index`) continua esperando a mudança do índice, a única coisa que conta aos outros aparelhos que ele saiu. Uma exclusão posta na fila por uma versão anterior, sem esse campo, é lida como esperando (`waits_behind_index`), como todas iam antes, mesmo quando o índice não cabe nem dobrado: ela fica em `deletes_owed` até o espaço ser liberado de outro jeito; teste `a_deletion_queued_by_an_older_version_waits_for_the_index`. `erase_note` põe na fila o documento da nota nossa antes dos anexos dela, então o recibo chega aos outros aparelhos antes de qualquer anexo sair do servidor, e uma conexão que cai no meio não deixa a nota listada com um anexo já apagado; teste `erasing_a_note_queues_it_ahead_of_its_files`. Um índice grande demais para dobrar fica marcado na conexão (`manifest_fold_oversize`), e uma recusa posterior por espaço já deixa as exclusões irem antes. Quando a base de uma dobra é respondida antes de uma mudança anterior de outro aparelho ser lida, o lugar dela fica com os nossos (`manifest_folded`), e o cursor passa por ela quando essa mudança é lida.
- Recibo de exclusão (protocolo 12): `ClientMsg::DeleteDoc` e `ServerMsg::Deleted` ganham `receipt`, até `MAX_DELETE_RECEIPT` (128 bytes). `ManifestKey::seal_receipt`/`opens_receipt` (`crates/qn-crypto/src/sync.rs`) selam uma mensagem vazia com a chave do índice da conta, presa ao id do documento num domínio que nenhuma entrada do índice usa; só quem tem a chave mestra da conta faz um, e o servidor ou o membro de uma nota compartilhada não. O servidor guarda o recibo com o id apagado (`qn_deleted_docs.receipt`, `Repo::delete_doc(.., receipt)`, `Repo::deletion_receipt`, só para o dono), o repassa no aviso aos aparelhos do dono que seguem a nota (`Live::Deleted(receipt)`) e o manda logo depois do erro `DOC_DELETED` a um aparelho do dono que segue a nota de novo; recusa um recibo grande demais. No app, `deletes_owed` sela o recibo em cada exclusão, e `Workspace::deletion_proven` apaga aqui (`erase_note`) a nota nossa daquele documento quando o recibo abre, com a mudança do índice que a tira; recibo que não abre, de outro documento, ou nota compartilhada conosco não mudam nada. Assim um aparelho que apaga com o índice cheio e cai antes de mandar a mudança do índice não deixa a nota listada para sempre nos outros.
- `crates/qn-core/src/sync.rs`: a dobra pedida por um comando (`compact_note_paying`), que sai sem passar por `hold_for_quota`, também guarda o tamanho em `fold_sizes`, para uma recusa pelo dia separar dobra grande de pequena e não parar as edições pequenas que ainda cabem. Teste `a_fold_asked_for_by_a_command_records_its_size`.
- `crates/qn-core/src/attachment.rs`: `remove_attachment` grava a mudança do manifesto e o pedido de apagar os pedaços no servidor na mesma transação, e tenta desfazer os dois se apagar a cópia local falhar, com o pedido restaurado na mesma transação do manifesto (`store_pending_deletes`, `server_deletes_without`).
- `crates/qn-sync-client`: `usage()`. App: comando `sync_usage`, `api.syncUsage`, o resumo de uso em `SyncDialog` (`UsageSummary`, com as alterações guardadas, aviso a partir de 90%) nas quatro línguas, o uso esquecido quando o Sync é desligado ou passa a outro servidor ou conta, e `src/lib/size.ts` (o tamanho em KB, MB ou GB, antes só em `Attachments.tsx`).
- Testes: `quotas_hold`, `the_account_index_has_room`, `the_day_has_a_ceiling`, `items_have_a_ceiling` e `usage_is_counted_on` (dois envios ao mesmo tempo com espaço para um, o envio de outra conta cobrado do dono, conta fechada, e, em `inbox_cap_holds_on`, quatro envelopes ao mesmo tempo para dois lugares na caixa de entrada e um remetente que espalha envelopes por cinco caixas e para no seu teto em bytes), em memória e no Postgres; `a_full_account_still_changes_its_folder_list_on` (conta já acima dos tetos, espaço próprio do índice, dois envios ao mesmo tempo, dobra que devolve o espaço), em memória e no Postgres; `counters_match_a_recount` e `a_migration_fences_the_previous_version` no Postgres; `ceilings_below_one_item_are_refused`; `bytes_given_back_after_the_day_turned_leave_the_new_day_alone`; `a_full_account_pauses_sending_until_space_comes_free`, `the_pause_tells_large_items_from_small_ones_and_ends`, `a_full_owner_holds_back_only_their_documents` e `a_fold_refused_for_space_stays_owed_and_waits_for_room`, `a_refusal_for_the_day_holds_back_what_no_longer_fits` e `a_refused_index_fold_waits_for_the_pause_and_goes_again` e `a_full_index_folds_to_let_a_deletion_through` (o histórico do índice já acima do espaço dele: a mudança que tira a nota vai dentro da dobra, e a exclusão só depois da resposta) e `a_full_index_that_cannot_fold_lets_the_deletion_go_first` (base grande demais, ou dobra recusada pelos tetos) em `qn-core`; ponta a ponta `a_full_index_still_lets_an_erased_note_go` (`crates/qn-sync-client/tests/indice_cheio.rs`: servidor real reiniciado com tetos que a conta já passou e o espaço do índice já cheio; a nota apagada sai do servidor, o índice vira uma base só e o uso cai) e `a_note_deleted_by_a_device_that_drops_off_still_leaves_the_other` (dois aparelhos; uma porta na frente do servidor recusa toda mudança do índice, o primeiro apaga e cai logo depois da exclusão, e o segundo tira a nota pelo recibo e manda ele mesmo a mudança do índice; falha sem `deletion_proven`); `a_proven_deletion_drops_the_note_without_waiting_for_the_index` e `a_deletion_receipt_speaks_for_one_document_of_one_account`; o recibo guardado, repassado e recusado quando grande demais em `crates/qn-sync-server/tests/server.rs`; `removing_a_file_deletes_its_pieces_on_the_server_too`; ponta a ponta `a_removed_file_leaves_the_server_and_frees_its_space` (servidor e Postgres reais); o resumo de uso na tela de sincronização, que some quando o servidor muda.
- `docs/PLANO-DE-MATURIDADE.md`: fase 14, entrega 1 feita, com os limites.

## [v0.9.57] - 2026-12-06

### Em linguagem simples

#### Mudado

- **O texto que você apagou some também das versões antigas.** Cada nota e cada conversa guardam, cifrado, o histórico de todas as edições: é ele que deixa juntar o que dois aparelhos escreveram ao mesmo tempo. Só que, até aqui, uma frase apagada continuava nesse histórico, e quem tinha a chave da nota (outro aparelho seu, um membro, alguém convidado depois) podia lê-la olhando versões antigas. Agora o app reescreve o histórico trocando cada letra apagada por um espaço em branco do mesmo tamanho. É como passar corretivo nas páginas antigas de um caderno sem arrancá-las: a numeração das páginas continua igual, então o caderno ainda se encaixa com a cópia de quem tem uma, mas o que foi apagado não se lê mais.
- **Quando isso acontece.** Sozinho, a cada 200 mudanças de uma nota (o que também devolve o espaço que as assinaturas pós-quânticas ocupavam), quando uma conversa esquece algo, uma vez em cada nota quando você abre o cofre pela primeira vez nesta versão, e quando você escolhe "Esquecer versões anteriores" na janela de compartilhamento da nota.
- **Chega ao servidor e a quem tem a nota.** Numa nota sua, o histórico limpo vai para o servidor, que apaga o registro antigo e o repassa aos seus aparelhos e a quem recebeu a nota. Quem ainda guarda o texto confere que a única diferença é o que a nota já não mostra, junta só o que lhe falta e se limpa também. O app só manda quando o servidor já guardou todas as suas edições daquela nota e nada de outro aparelho está por ler, para nenhuma edição se perder.
- **Servidor e apps precisam ser atualizados juntos.** O protocolo do Sync passa a ser o 11, porque um app de antes não saberia juntar o histórico limpo e pararia em toda sincronização.
- **Limites.** Um membro limpa só a própria cópia: o histórico no servidor só é limpo pelo dono da nota. Até a próxima limpeza, quem for convidado ainda lê o que foi apagado desde a anterior. Os bancos de dados apagam as linhas antigas, mas o espaço (cifrado) só é sobrescrito quando o banco o reaproveita. Se o servidor recusar o histórico limpo de uma nota por ser grande demais, o app avisa, e as versões anteriores continuam lá até uma limpeza posterior caber. Numa nota compartilhada com você, "Esquecer versões anteriores" limpa só a cópia deste aparelho, e a dica do botão agora diz isso.

### Mudado

- `crates/qn-core/src/history.rs` (novo): as dívidas `note_scrubs` (notas cujo histórico neste aparelho deve uma limpeza, pagas 16 por vez ao abrir o cofre e a cada olhada do Sync, `settle_note_scrubs`) e `note_folds` (notas nossas cujo histórico no servidor deve uma dobra limpa, com um número por pedido para a resposta a uma dobra antiga não quitar um pedido novo), gravadas antes da mudança que as cria; `Workspace::forget_note_versions`; `note_history_seeded` faz cada nota de um cofre antigo dever uma limpeza uma vez. `json_meta`/`set_json_meta` juntam a leitura de dívidas em JSON (usadas também em `memory.rs`).
- `crates/qn-core/src/doc.rs`: `NoteDoc::scrubbed` reescreve o histórico com cada letra que a nota não mostra mais trocada por U+FFFD (U+10FFFD fora do plano básico, para o tamanho em UTF-16 não mudar) e cada valor de mapa raiz não mostrado trocado por nulo, mantendo id, lugar e tamanho de cada mudança, e confere que o resultado mostra o mesmo e tem as mesmas mudanças; as atualizações ainda não enviadas são refeitas a partir dele (`same_changes`). `NoteDoc::import` devolve o que guardar quando a atualização chega limpa e o aparelho tem o texto; `NoteDoc::load` carrega um retrato limpo com atualizações antigas. Testes `a_full_copy_takes_a_scrubbed_fold_and_refuses_a_forged_one`, `a_copy_fed_key_by_key_takes_a_scrubbed_fold` e `unsent_updates_are_scrubbed_too`.
- `crates/qn-core/src/scrub_merge.rs` (novo, a partir do código do manifesto da v0.9.46): junta um histórico limpo de um lado e não do outro comparando as mudanças em comum passo a passo (cada contador do Loro), e não operação por operação, porque duas cópias agrupam as mesmas mudanças de formas diferentes (um histórico lido de volta junta o que um aparelho recebeu separado). Uma letra só pode diferir por um branco que aquele lado não mostra mais; um valor de mapa só por um nulo que não vence o campo; o resto tem de ser igual. As remoções são contadas como o Loro as fatia (um backspace agrupado conta os lugares para baixo e os ids do fim), e um passo de remoção é sempre escrito para a frente, porque um backspace sozinho chega assim. Só o que falta é importado. Teste `steps_do_not_depend_on_where_operations_were_cut`, que corta o histórico onde o próprio Loro corta (e falha se a conta do backspace estiver errada). O manifesto usa o mesmo código.
- `crates/qn-core/src/sync/folds.rs` (novo): `history_folds_owed` manda a dobra limpa (`Compact`) só quando a nota não tem atualização sem confirmar e nenhuma edição nossa passou do cursor, para o pedido cobrir todas; uma grande demais para o servidor é dispensada e dita. `crates/qn-core/src/sync/own.rs` (novo): `note_own` guarda, por nota, as posições das nossas edições que o servidor confirmou (ele nunca as devolve) para o cursor passar por elas, como o manifesto já fazia; `OWN_PLACES_MAX` (4 096) vale para os dois. O retrato que o servidor guarda de uma dobra nossa conta como posição nossa.
- `crates/qn-core/src/workspace.rs`: `import_remote` junta em memória antes de gravar e guarda o que de fato entrou; um retrato limpo de outro aparelho faz a cópia daqui dever a limpeza. `memory.rs`: a conversa reescrita para esquecer deve a limpeza (e a dobra, se for nossa). `crates/qn-store`: `has_unsynced` e `replace_update`.
- `crates/qn-sync-proto`: `PROTOCOL_VERSION` passa a 11.
- App: "Esquecer versões anteriores" na janela de compartilhamento (`note_forget_versions`, `noteForgetVersions`), nas quatro línguas.
- Teste ponta a ponta `forgetting_earlier_versions_reaches_the_server_and_every_member` (servidor e Postgres reais): a dona apaga uma palavra e esquece as versões; o histórico decifrado da dona, de um membro e de alguém convidado depois não tem a palavra.
- `docs/PLANO-DE-MATURIDADE.md` (entrega 9 feita, com os limites) e `docs/MODELO-DE-AMEACAS.md` (achado 17, e o achado 3 sem a ressalva do histórico).
- Revisão local, antes do CI: a comparação por operação recusava uma dobra legítima quando o Loro agrupava as mudanças de outro jeito (achado pelo teste ponta a ponta, que deixava o membro sem sincronizar), e um backspace sozinho (+1) não batia com o mesmo passo dentro de um backspace agrupado (−1); os dois corrigidos e cobertos por teste. O protocolo subiu para 11 pelo mesmo motivo da v0.9.46.
- Revisão local independente, antes do CI, e o que ela mudou:
  - um cofre de versão anterior nunca dobraria (o cursor não passava das próprias edições): o servidor agora lê até onde vai o registro **antes** de mandar o que falta (`crates/qn-sync-server/src/conn.rs`), e `Workspace::note_subscribed` (`sync/own.rs`) passa o cursor até ali, pois tudo até esse ponto que não veio é nosso (o servidor guarda cada envio e o fim do registro na mesma transação, sob a mesma trava);
  - a resposta a uma edição nossa chegada com a nota estacionada (esperando uma chave) era perdida: `SyncSession::follows_note` conta a nota estacionada;
  - uma nota cuja dobra falhava travava as dobras de todas: agora cada falha é dita e só aquela nota espera (`Fold`, `history_fold`);
  - uma dobra que não confere parava o Sync inteiro: agora estaciona só aquela nota, com o cursor guardado, e as outras seguem;
  - a dívida de limpeza entra na mesma transação da atualização guardada, e uma dobra que não acrescenta nada não grava linha vazia;
  - a fusão lê o histórico de cada lado uma vez só (eram quatro leituras).
  - Testes novos: `an_older_vault_steps_over_its_own_edits_when_followed_again`, `an_answer_while_the_note_is_parked_still_counts`, `a_note_that_fails_to_fold_does_not_hold_the_others`, `an_update_that_does_not_match_the_copy_here_parks_only_its_note` e `a_fold_that_adds_nothing_is_not_stored`.
- Revisão do CodeRabbit no PR, corrigida antes de mesclar:
  - a limpeza e o pedido de dobra no servidor entram na mesma transação (`scrub_note_history(id, fold)`), em "Esquecer versões anteriores" e na limpeza a cada 200 mudanças (`maybe_compact`, que também deixa a limpeza e a dobra devidas quando a limpeza falha e o histórico é dobrado como está); a conversa reescrita grava a mudança e as duas dívidas numa transação só (`forget_in_chat`);
  - os números dos pedidos de dobra nunca se repetem (`note_fold_count`), para a resposta atrasada a uma dobra paga não quitar um pedido novo;
  - a marca de um cofre antigo não é gravada se o dono de uma nota não puder ser lido (o erro sobe e a marca espera);
  - ao ligar o Sync, toda nota nossa que ainda deve a limpeza deve também a dobra no servidor (`owe_folds_for_owed_scrubs`, em `seed_sync`), porque ela sobe com o histórico inteiro;
  - notas cuja limpeza falha vão para o fim da fila na sessão (`Workspace::scrub_failed`), e as outras seguem; entre as que falharam, vai antes a que falhou há mais tempo, para elas se revezarem e uma que voltou a ser legível não ficar presa atrás das outras (teste `failed_notes_take_turns`, que falha sem a correção);
  - a mescla de históricos limpos de um lado só (`scrub_merge`) compara também de que passos cada passo vem logo depois (as dependências da mudança no primeiro passo, o passo anterior do mesmo par nos outros): duas cópias com o mesmo id de par que escreveram o mesmo valor depois de históricos diferentes não passam mais por iguais, já que o campo que cada uma mostra difere (teste `the_same_step_after_another_history_is_turned_back`, que falha sem a correção);
  - quando a fila de compartilhamentos devidos a identidades novas não pode ser salva, o que já foi montado volta para a sessão (`handovers_owed`), para nenhuma dobra de nota ficar presa até a conexão cair; o compartilhamento segue devido para a próxima rodada (teste `shares_owed_whose_queue_is_not_saved_are_given_back`);
  - um nulo no lugar de um contêiner nunca conta como limpeza (`scrub_merge::compare`);
  - a resposta a uma assinatura de nota que outra mais nova substituiu (a nota estacionou e foi seguida de novo) não move o cursor: `SyncSession::subscribing` guarda a fila das assinaturas e `subscription_answered` diz se a resposta é da mais nova;
  - toda dobra de uma nota, venha da olhada, de um compartilhamento ou do pedido direto (`SyncHandle::compact`), fica registrada até a resposta (`SyncSession::folds_in_flight`, `compact_note_paying`), e nenhuma outra dobra da nota sai antes, porque o `Compacted` não diz a qual dobra responde; só a resposta à dobra que deve um pedido o paga; um compartilhamento que falha ao gravar devolve a dobra;
  - as dobras montadas numa olhada voltam para a fila se a baixa das dívidas falhar;
  - os testes de `doc.rs` repetem o que a fusão devolve sobre a cópia de **antes** da dobra, e as atualizações reescritas são aplicadas sobre a base de antes delas;
  - a dica de "Esquecer versões anteriores" diz, nas quatro línguas, que numa nota compartilhada com você só a cópia deste aparelho é limpa.
  - limpeza do código: a recusa "conecte-se ao servidor" de sete comandos virou uma função só (`SyncSession::connected_to`), e os testes repetidos de compartilhamento e dobra ganharam ajudantes (`synced_and_shared_with_bia`, `shared_then_replaced`, `forgotten_and_polled`, `first_answer_then_the_owed_fold`); a linha de base de duplicação do Rust caiu de 1 539 para 1 504 linhas.
  - Testes novos: `a_fold_number_is_never_given_twice`, `notes_that_keep_failing_do_not_hold_back_the_others`, `a_note_owed_a_scrub_when_sync_is_set_up_is_owed_a_fold`, `many_changes_to_a_synced_note_owe_its_server_fold`, `a_null_over_a_container_is_not_a_scrub` (falha sem a correção), `an_answer_to_a_replaced_subscription_leaves_the_cursor`, `a_fold_on_its_way_holds_the_others_and_pays_only_its_own_request` e `a_fold_not_sent_after_all_goes_on_a_later_poll`.

## [v0.9.56] - 2026-12-06

### Em linguagem simples

#### Mudado

- **Quem ainda não tinha o app atualizado recebe a chave nova assim que atualiza.** Quando o dono troca a chave de uma nota (por exemplo, ao tirar alguém dela), o app não espera o cartão pós-quântico de cada membro: quem ainda não tem o cartão recebe a chave nova pelo caminho clássico, para a remoção valer na hora. Era uma fresta: essa chave ficava guardada no servidor protegida só pela criptografia clássica. Agora, assim que o cartão dessa pessoa chega, o app do dono troca a chave das notas em que ela está, e a chave nova vai para ela pelo caminho híbrido. É como trocar a fechadura na hora em que alguém sai e, quando o cofre novo do vizinho chega, trocar de novo para guardar a cópia dele lá dentro.
- **Um editor com cartão antigo ganha o passe completo sozinho.** Se o cartão de um editor ganha a chave pós-quântica de assinatura, as notas em que ele edita e que exigem as duas assinaturas trocam de chave, e o passe novo já leva essa chave. Até aqui, quem não tinha o cartão dele conferia as edições dele só com a assinatura clássica (o limite da v0.9.55); com o passe novo, todo mundo confere as duas.
- **Um limite que continua.** As chaves que a pessoa já tinha recebido antes do cartão continuam protegidas só pelo caminho clássico, então o que foi escrito antes da troca segue com essa proteção para ela.

### Mudado

- `crates/qn-core/src/sync.rs`: `owe_rekeys_for_member` grava, na mesma transação que fixa o cartão, uma troca de chave devida em cada nota nossa em que a conta é membro (com `editors_only`, só onde ela edita e a nota tem `edits-pq-from`), na fila `ROLE_REKEYS`, que já refaz uma troca que falha ou perde para a época de outro aparelho; `with_rekeys_owed` junta a fila para ela e para `role_rekeys_owing`. `role_rekeys_owed`, na olhada seguinte, faz a troca.
- `crates/qn-core/src/sync/cards.rs`: `card_received` chama `owe_rekeys_for_member` quando o cartão é fixado pela primeira vez e, com `editors_only`, quando um cartão de antes do ML-DSA dá lugar ao completo (só se a troca no cofre aconteceu).
- `crates/qn-store/src/lib.rs`: `our_notes_with_member` acha, numa consulta só, as notas nossas (sem dono em `shared_notes`) em que a conta é membro, com o papel dela, para um cartão que chega não varrer todas as notas do cofre. Teste `our_notes_with_member_lists_only_our_notes_they_are_on`.
- Testes: `a_first_card_changes_the_key_of_the_notes_they_are_on`, `a_card_owes_key_changes_only_on_our_notes_they_are_on` e `a_card_that_gains_ml_dsa_changes_the_key_only_where_they_edit`.
- `docs/PLANO-DE-MATURIDADE.md` e `docs/MODELO-DE-AMEACAS.md` (achado 7): a fresta da entrega 8b fechada, com os limites (chaves antigas seguem clássicas; com dois aparelhos do dono pode haver uma troca a mais).

## [v0.9.55] - 2026-12-05

### Em linguagem simples

#### Mudado

- **Cada edição numa nota compartilhada passa a sair com as duas assinaturas.** Até aqui, quem editava uma nota de outra pessoa assinava a edição só com a assinatura clássica (Ed25519). Agora assina também com a pós-quântica (ML-DSA-87), as duas sobre o mesmo texto. Pense num cheque assinado com duas tintas diferentes: falsificar uma delas não basta, porque o banco confere as duas.
- **O passe de editor também ganhou as duas assinaturas.** O passe é a autorização que o dono da nota dá a quem pode editar. O dono agora o assina com as duas chaves e, quando conhece a chave pós-quântica do editor, coloca essa chave dentro do passe e responde por ela. Assim, quem recebe uma edição sabe com que chave conferir a segunda assinatura mesmo sem nunca ter visto o cartão do editor.
- **Cada nota passa a exigir as duas a partir de um ponto marcado.** Uma nota criada agora já nasce exigindo. Uma nota compartilhada antes desta versão passa a uma chave nova numa sincronização do dono, assim que nenhuma outra troca de chave dela estiver a caminho, e a partir dessa chave toda edição precisa das duas assinaturas. O que foi escrito antes continua valendo com a assinatura clássica, como sempre valeu. A exigência só vale onde o app já conhece a chave pós-quântica do dono.
- **Quem edita com um passe antigo espera um momento.** Um editor que ainda só tem o passe clássico guarda as edições no aparelho e as envia assim que chega o passe novo, que o app do dono emite sozinho na troca de chave. Nada se perde.
- **Servidor e apps precisam ser atualizados juntos.** O protocolo do Sync passa a ser o 10, porque um app de antes leria a edição nova como uma assinatura ruim e a pularia. Com o passe maior, a parte escondida de todo convite passou a ter pelo menos 32 KB, e o servidor passou a aceitar envelopes de até 128 KB, para o convite continuar levando as chaves antigas de notas com muitas trocas.
- **As assinaturas novas não denunciam o tamanho do que você escreveu.** Cada edição ficou uns 5 KB maior por causa da segunda assinatura. Sem cuidado, isso empurraria as edições curtas para uma faixa de tamanhos mais fina, e o servidor voltaria a distinguir uma edição de 5 letras de uma de 150. O app agora deixa a parte das assinaturas fora do arredondamento, e as edições curtas continuam todas do mesmo tamanho.
- **Um limite que continua.** Um editor cuja chave pós-quântica ninguém conhece (sem cartão novo e sem a chave no passe) tem as edições conferidas só com a assinatura clássica. O passe dele continua protegido pelas duas assinaturas do dono. É o mesmo critério que as trocas de chave já seguem para quem ainda não tem o cartão novo.

### Mudado

- `crates/qn-crypto/src/signed.rs` e `epoch.rs`: edição híbrida (`sign_edit_hybrid`, tipo 2, as duas assinaturas sob a etiqueta `sync/signed-edit/2`; `open_signed` devolve um `PqProof` para quem recebe conferir) e passe híbrido (`EditorPass::issue_hybrid`, `verify_pq`, `editor_dsa`). `KeyEpoch` ganhou `edits_pq`, marcado por `create_signed(&[PassFor])` (`PassFor` = identidade e chave ML-DSA conhecida do editor), coberto pela assinatura da época. Testes `an_epoch_from_before_hybrid_passes_still_reads` (bytes gravados pela v0.9.54 em `src/fixtures/epoch-with-pass-v0.9.54.json`, só chaves de teste), `hybrid_passes_cut_short_or_padded_are_refused` e, em `propriedades.rs`, `hybrid_edits_fail_closed`; `ataques.rs` refaz o ataque do passe copiado com edições híbridas.
- `crates/qn-core/src/edits.rs`: cada nota guarda desde que versão de chave exige as duas assinaturas (`edits-pq-from/{nota}`, que só desce: aprendido da época marcada, do convite em `ShareContext.edits_pq_from`, do manifesto, da própria época confirmada pelo servidor e da criação da nota). `check_incoming` confere toda assinatura ML-DSA que dá para conferir (a do passe sob a chave do dono; a da edição sob a chave do dono, a do passe ou a do cartão do autor) e, quando a nota exige (`pq_strict`: chave do dono conhecida e versão a partir da marcada), recusa com `PQ_MISSING` a edição sem a segunda assinatura ou de um editor sem passe híbrido conferido. `sign_outgoing` sempre assina híbrido e espera o passe novo quando a nota exige. `keep_editor_pass` recusa um passe híbrido que não confere sob a chave do dono e um passe clássico onde a nota já exige o híbrido. O texto do passe usa `to_hex`/`from_hex` (novo em `qn-sync-proto`, com teste) e aceita os três tamanhos válidos.
- `crates/qn-core/src/sync.rs` e `workspace.rs`: o convite leva o passe híbrido e `edits_pq_from`; `apply_epoch`, a confirmação da troca de chave e o manifesto baixam a marca; `signing_owed` passa a trocar a chave de uma nota compartilhada antes até ela exigir as duas assinaturas. `crates/qn-store`: apagar uma nota apaga também a marca.
- `crates/qn-sync-proto`: `PROTOCOL_VERSION` passa a 10 e `MAX_SMALL_BLOB` a 128 KiB. `crates/qn-crypto/src/share.rs`: `HIDDEN_FLOOR` passa a 32 KiB (o maior contexto, com o passe híbrido, tem cerca de 28 KiB); com 64 KiB o convite de uma nota com 600 trocas levaria só 45 chaves antigas.
- `crates/qn-crypto/src/pad.rs`: `pad_after` e `seal_padded_after` deixam fora do arredondamento uma parte fixa no começo do conteúdo; `NoteKey::seal_update_after` sela uma edição assim, e `qn-core` usa `edits::seal_edit` (a parte fixa é tudo o que vem antes dos dados do CRDT: as assinaturas e o passe) para toda edição e retrato. Sem isso, as assinaturas levavam uma edição curta à faixa do Padmé, com degraus de 256 bytes, e o teste `metadados` pegou que as notas de 0, 5, 40 e 150 caracteres deixavam de ter o mesmo tamanho no servidor (agora 5 334 bytes todas). Leitura igual (`unpad` só procura o marcador). `hybrid_edit_overhead` diz o tamanho dessa parte, e `docs/METADADOS.md` explica e traz as medidas novas. Teste `a_fixed_head_is_left_out_of_the_rounding`.
- Fuzz: `edicoes_assinadas` aceita os três tamanhos de passe, e o semeador gera edições e passes híbridos.
- Testes: `an_invited_editor_signs_with_both_keys_under_a_hybrid_pass`, `a_classic_pass_where_hybrid_ones_are_needed_is_not_kept`, `a_signed_note_from_v0_9_54_moves_to_a_key_for_edits_with_both_signatures`, e `a_note_made_now_takes_only_edits_its_owner_allowed` ampliado (passe clássico, chave ML-DSA errada no passe, passe híbrido).
- `docs/PLANO-DE-MATURIDADE.md` e `docs/MODELO-DE-AMEACAS.md` (achado 7): parte c3 feita; o achado 7 fica fechado, com o limite do editor sem chave ML-DSA conhecida.
- Custo conhecido: cada edição passa a levar uma assinatura ML-DSA de 4 627 bytes, e a de um editor também o passe híbrido (até 7 348 bytes), cerca de 12 KiB a mais por atualização do CRDT. A entrega 9 (limpar o histórico de edições) junta esse histórico num retrato e devolve a maior parte desse espaço.
- Revisão local (independente, antes do CI): nenhum furo de segurança. Corrigidos antes de abrir o PR: um passe que responde por uma chave ML-DSA que não é a do editor deixa de ser guardado (antes, todas as edições sob ele iriam e seriam recusadas por quem lê; agora esperam no aparelho), o texto de `needs_pq`, a leitura do passe em hexadecimal num só lugar (`parse_pass_hex`), as duas marcas por nota baixadas pela mesma função de um só comando (`lower_mark`), uma condição redundante em `apply_epoch`, `sign_edit` e `EditorPass::issue` (só para ler e testar o formato antigo) fora da documentação pública, e trechos de teste repetidos juntados em funções (a base de duplicação caiu de 1 561 para 1 548 linhas).

- Revisão do CodeRabbit no PR 88, corrigida antes de mesclar: uma edição sem assinatura nenhuma passa a ser recusada (`PQ_MISSING`) onde a nota exige as duas assinaturas, mesmo que a marca das edições assinadas, aprendida à parte, falte ou seja mais alta; o manifesto só baixa as marcas `signed_from` e `edits_pq_from` (`set_lower`), nunca as sobe nem apaga, e guarda cada baixa também numa chave só dela, para duas baixas feitas ao mesmo tempo em aparelhos diferentes se fundirem pela menor (teste `marks_lowered_on_two_devices_at_once_keep_the_lowest`); ao anunciar de novo num servidor novo a chave que a nota já usa (`restart_on_new_server`), a época leva só as marcas que a nota já tinha daquela chave em diante (`KeyEpoch::create_signed_marked`, com passes clássicos quando não marcada `edits_pq`), para o histórico escrito sob ela, sem assinatura ou só com a Ed25519, não passar a ser recusado (o mesmo valia para a marca de edições assinadas desde a v0.9.40); o teste `metadados` compara com os 4 762 bytes medidos à mão, não com a função que ele confere; `docs/METADADOS.md` diz que o tamanho da parte fixa mostra o formato do passe; e o modelo de ameaças dá o limite novo de um envelope no servidor (128 KiB). Testes `the_signed_edit_marks_only_move_down`, `a_key_announced_again_carries_only_the_marks_the_note_had`, `an_epoch_can_be_signed_without_the_pq_mark`, `edit_head_is_the_measured_one` e um caso novo em `a_note_made_now_takes_only_edits_its_owner_allowed`.

## [v0.9.54] - 2026-12-05

### Em linguagem simples

#### Mudado

- **O servidor passou a exigir a segunda assinatura para entrar na conta, tirar um aparelho e fechar a conta.** Até aqui, a assinatura pós-quântica (ML-DSA-87) era conferida pelos apps, entre as pessoas. O servidor só olhava a clássica (Ed25519). Agora, assim que o servidor recebe o cartão da sua conta com a chave ML-DSA, ele guarda essa chave enquanto a conta existir e passa a pedir as duas assinaturas em três momentos: no certificado de cada aparelho que entra, ao tirar um aparelho da conta e ao fechar a conta antiga depois de uma troca de chaves. Pense no porteiro de um prédio que, depois de cadastrar o seu segundo documento, não deixa mais entrar quem mostra só o primeiro, mesmo que seja uma cópia perfeita.
- **A chave guardada não troca nem some.** Um cartão que chega depois sem a chave ML-DSA, ou com outra, é recusado. Assim, ninguém consegue "rebaixar" a sua conta para a assinatura antiga. Se a sua conta já tinha mandado o cartão antes desta versão, o servidor guarda a chave no primeiro login de um app atualizado, desde que esse cartão já traga a chave ML-DSA (os da v0.9.51 em diante trazem). Um cartão da v0.9.50 ou anterior não tem essa chave: ela só é guardada quando o app atualizado manda o cartão novo, logo depois de entrar, e até lá o servidor confere só a assinatura clássica. Enquanto a conta existir, a chave guardada não troca nem some; só fechar a conta a apaga.
- **Servidor e apps precisam ser atualizados juntos.** O protocolo do Sync passa a ser o 9. Um app da v0.9.53 ou anterior não conecta num servidor da v0.9.54, e o contrário também não.
- **Um cuidado para quem trocou as chaves do cofre na v0.9.53 ou antes e ainda não sincronizou depois disso.** O pedido de fechamento da conta antiga, guardado no aparelho, foi feito sem a assinatura nova, e a identidade antiga não existe mais para assiná-lo. Na maioria dos casos ele ainda fecha a conta antiga, porque o servidor só guarda a chave ML-DSA de uma conta quando um app atualizado entra nela. Mas, se o servidor já guarda a chave dessa conta antiga, ele recusa o pedido. Para não ficar travado, o app desiste de fechar a conta antiga e passa a sincronizar pela nova. A conta antiga fica aberta no servidor com o que foi guardado nela antes da troca, sempre cifrado. O app avisa isso na tela do Sync, e o aviso fica lá até você tocar em "Entendi". Se outro aparelho seu ainda estiver na conta antiga, a tela do Sync dele oferece "Entrar com as palavras novas".
- **Um limite que continua.** O servidor guarda a chave ML-DSA da primeira vez que a vê. Quem tivesse forjado a assinatura clássica antes disso poderia fazer o servidor guardar a chave dele. É a mesma confiança no primeiro uso que os apps já têm com o cartão de cada pessoa.

### Mudado

- `crates/qn-sync-proto`: `PROTOCOL_VERSION` passa a 9. `Auth` ganhou `cert_pq` (o certificado ML-DSA-87 do aparelho), e `RevokeDevice` e `CloseAccount` ganharam `pq_signature`, todos com `#[serde(default)]`, para uma mensagem sem eles ser lida com o campo vazio. O servidor responde igual a uma assinatura ausente e a uma errada (`PQ_SIGNATURE_REQUIRED`); o campo vazio só diz a um login sem `cert_pq` que não fixe a chave. Novas mensagens de erro: `PQ_SIGNATURE_REQUIRED` e `DSA_KEY_PINNED`.
- `crates/qn-crypto/src/sync.rs`: `certify_device_pq`, `sign_device_revoke_pq` e `sign_account_close_pq`, as gêmeas ML-DSA das assinaturas de aparelho, revogação e fechamento, sobre os mesmos bytes. `DsaKey::verify` passou a ser pública, para o servidor conferir.
- `crates/qn-sync-server`: `PutKemCard` confere o cartão da própria conta (`checked_card`, com `qn-crypto`) e recusa um cartão de outra identidade, ilegível ou com meia chave ML-DSA. A primeira chave ML-DSA que chega fica fixada (`dsa_key`, `pin_dsa_key`, coluna `dsa_key` em `qn_accounts`); um cartão sem ela ou com outra recebe `Forbidden` `DSA_KEY_PINNED`. No Postgres, a troca do cartão e a fixação são um `UPDATE` só, com a condição no `WHERE`. Fechar a conta apaga a chave fixada junto com o cartão (uma conta fechada nunca mais entra, e um registro de fechamento antigo então ouve "conta fechada" em vez de uma recusa). No login que traz `cert_pq`, um cartão guardado antes do protocolo 9 tem a chave fixada (`pinned_dsa`), se ele conferir e trouxer uma chave ML-DSA (um cartão da v0.9.50 não traz, e a chave só é fixada no `PutKemCard` seguinte); um login sem `cert_pq` não fixa nada, para o registro de fechamento de um app de antes ainda fechar uma conta não fixada. Com a chave fixada, `auth`, `RevokeDevice` e `CloseAccount` exigem a assinatura ML-DSA (`pq_signed`); sem ela ou errada, `AuthFailed` `PQ_SIGNATURE_REQUIRED`.
- `crates/qn-core/src/sync.rs`: o login manda `cert_pq`, a revogação manda `pq_signature`, e o registro de fechamento (`AccountClose`) guarda as assinaturas ML-DSA da conta antiga. Um registro recusado com `PQ_SIGNATURE_REQUIRED` é apagado e a próxima sessão entra pela conta nova: o da v0.9.53, sem elas, com `OLD_ACCOUNT_LEFT_OPEN`; um com elas (o servidor fixou outra chave para a conta antiga) com `OLD_ACCOUNT_KEY_FOREIGN`. Os outros erros deixam o registro para a próxima tentativa. Antes de apagar o registro, o app grava um aviso que fica até a pessoa dispensá-lo (`OldAccountNotice`, `old_account_notice`, `dismiss_old_account_notice`).
- `apps/desktop`: `SyncInfo` ganhou `old_account_notice`; o comando `sync_dismiss_old_account_notice` dispensa o aviso. A tela do Sync mostra o aviso até "Entendi" e, com o Sync ligado e a conta não encerrada, sempre oferece "Entrar com as palavras novas", para o aparelho que ficou na conta antiga sair dela. O texto do diálogo de entrar com as palavras novas (`keys:relink_intro`, nas quatro línguas) deixou de afirmar que a conta antiga foi encerrada, porque ela pode continuar aberta. Testes `the_old_account_notice_stays_until_dismissed` (Tauri) e dois em `Sync.test.tsx` (um confere que o diálogo não fala em conta encerrada).
- Bytes gravados das versões antigas, em vez de formatos refeitos pelo código de hoje: `crates/qn-sync-proto/src/fixtures/protocol-8.hex` (`Auth`, `RevokeDevice` e `CloseAccount` codificados pela v0.9.53), `crates/qn-core/src/sync/fixtures/account-close-v0.9.53.json` (registro de fechamento sem as assinaturas ML-DSA) e `crates/qn-sync-server/tests/fixtures/kem-card-v0.9.50.json` (cartão sem chave ML-DSA). Só chaves de teste.
- Testes do servidor: `closed()` passou a exigir que o servidor encerre a conexão (antes, ficar calado por 5 s também passava); depois de cada revogação recusada, a lista de aparelhos confirma que o aparelho continua ativo. `nada_em_claro.rs`: a exceção da auditoria vale só para chaves ML-DSA que estão dentro de cartões guardados e passaram pelo tráfego, e o teste exige ao menos uma.
- Testes: `messages_without_the_ml_dsa_signatures_still_read`, `the_ml_dsa_twins_sign_the_same_bytes`, `a_close_record_from_before_ml_dsa_gives_way`, e no servidor `kem_cards` (refeito), `a_pinned_ml_dsa_key_is_required`, `a_card_from_before_is_pinned_at_login` e `the_ml_dsa_key_is_pinned_once`, em memória e no Postgres. `propriedades.rs` passa a sortear também `Auth` e `RevokeDevice` com os campos novos. Seis sabotagens (assinatura nunca exigida, assinatura vazia aceita, sem fixação no login, repositório em memória ignorando a fixação, cartão não conferido, condição do `UPDATE` removida) foram pegas pelos testes.
- `docs/PLANO-DE-MATURIDADE.md` e `docs/MODELO-DE-AMEACAS.md` (achado 7): parte c2 feita, com os limites; falta a c3 (edições e passes de editor).
- Revisão do PR (local e CodeRabbit, 16 pontos, todos corrigidos antes de mesclar: o aviso fixo, o "Entrar com as palavras novas", os bytes gravados, os testes mais estritos e estes textos). Na revisão local: fixar a chave já no login sem o certificado ML-DSA deixaria aberta, para sempre, a conta antiga de quem trocou as chaves na v0.9.53; e um registro com as assinaturas novas recusado travaria o cofre fora da conta nova. Os dois foram corrigidos antes de mesclar, e os testes de propriedade passaram a cobrir os campos novos de `Auth` e `RevokeDevice`.

## [v0.9.53] - 2026-12-05

### Em linguagem simples

#### Mudado

- **O cartão de mudança de endereço também ganhou a segunda assinatura.** Quando alguém troca as chaves do cofre, o app manda aos contatos um "cartão de mudança": a identidade antiga assina "minha nova identidade é esta" e a nova assina a mesma frase. Até aqui, só com a assinatura clássica (Ed25519). Agora cada uma das duas assina também com a pós-quântica (ML-DSA-87). Quem já tem o cartão novo da pessoa (com a chave ML-DSA) passa a exigir essa segunda assinatura: um cartão de mudança sem ela não move nota nenhuma. É o mesmo cuidado que a v0.9.52 trouxe para convites e trocas de chave, agora no documento que mais vale falsificar, porque é ele que diz "siga esta pessoa para outro lugar".
- **A lista de quem participa das suas notas fica com uma assinatura só, de propósito.** Essa lista viaja trancada num cofre que só os seus aparelhos abrem, com uma chave simétrica, do tipo que computadores quânticos não ameaçam. Uma segunda assinatura ali dentro só aumentaria o tamanho, sem proteger de ninguém.
- **Um cuidado para quem trocou as chaves do cofre na v0.9.51 ou na v0.9.52.** O cartão de mudança feito nessas duas versões não tem a assinatura nova, e a identidade antiga não existe mais para assinar de novo. Quem já tinha o seu cartão novo vai recusar essa mudança. O que fazer depende de quem é o dono da nota:
  - **Se você é o dono:** para essas pessoas a nota fica na conta antiga. Peça que, antes de apagar, copiem para outro lugar o que tiverem escrito nela sem internet e ainda não tenha subido; depois, que apaguem a cópia antiga de vez (também da lixeira). Então você compartilha a nota de novo a partir da sua identidade nova, e ela entra para eles como nota nova.
  - **Se você participa da nota de outra pessoa:** o app do dono recusa o aviso de mudança. Mande ao dono o seu novo código de compartilhamento: ele tira a sua identidade antiga da nota e compartilha de novo com a nova. Ninguém precisa apagar nada, e você continua lendo a sua cópia enquanto isso.
  - **Quem trocou antes da v0.9.51** só é afetado se a mudança ainda não tinha sido aceita quando o outro lado recebeu o seu cartão novo (com a chave ML-DSA); os mesmos passos resolvem.
- **Uma mudança aceita e interrompida no meio não fica pendurada.** Se a resposta a um aviso de mudança foi cortada no meio e o cartão deixou de valer (por exemplo, pelo motivo acima), o app desfaz a parte que não começou e termina só o que já tinha começado, em vez de deixar uma pendência que travava para sempre a troca das suas próprias chaves.
- **Todo convite ficou maior.** Com as assinaturas novas, o cartão de mudança passou de 1 KB para cerca de 13 KB. Para o servidor não descobrir pelo tamanho qual convite traz uma mudança (ou que papel ele dá), a parte escondida de todo convite agora tem pelo menos 16 KB, e não mais 1 KB, e por isso tem o mesmo tamanho em convites de leitor e de editor, com ou sem mudança. O convite inteiro ainda varia num ponto que o servidor já via: o convite pós-quântico é maior que o clássico.
- **Quem entra numa nota com muitas trocas de chave lê o texto todo.** Com a parte escondida maior, sobra menos espaço no convite para as chaves antigas de uma nota (num teste com 600 trocas, cabem 122 em vez de 195). Sem elas, quem entra poderia não ler o que foi escrito sob as chaves que ficaram de fora, às vezes o texto inteiro. Agora, quando o convite a quem ainda não participa da nota não consegue levar todas, o app primeiro junta o histórico da nota no servidor num único retrato, trancado com a chave que o convite entrega, e só então convida: a pessoa lê a nota como ela está, com o histórico dentro do retrato. Quem já participa da nota e já recebeu o convite tem as chaves antigas, então um novo convite para essa pessoa não junta nada; se o convite anterior ainda não chegou até ela, o novo junta o histórico do mesmo jeito.
- **Nada muda na sua tela, e não precisa atualizar tudo junto.** O protocolo do Sync continua o 8; um app de antes ignora as assinaturas novas e confere as antigas, como sempre.

### Mudado

- `crates/qn-crypto/src/handover.rs`: `IdentityHandover` ganhou `old_pq_sig` e `new_pq_sig`, as assinaturas ML-DSA-87 das duas identidades sobre os mesmos bytes que as Ed25519 cobrem (ausentes nos cartões de antes, e fora do JSON quando vazias). `create` assina com as quatro chaves. `verify(old_dsa, new_dsa)` confere as duas identidades com `Signatory`: a assinatura ML-DSA de cada uma passa a ser obrigatória quando quem lê conhece a chave ML-DSA dela.
- `crates/qn-core/src/sync/handover.rs`: `handover_holds` lê a chave ML-DSA de cada identidade pelo cartão fixado (`signer_dsa`) e confere o cartão de mudança com elas; `move_in_invite` (o dono que mudou, num convite) e `notice_in_row` (o membro que mudou, num aviso) passam por ela. Uma falha ao ler o cofre é erro, nunca um cartão que não confere.
- `crates/qn-crypto/src/share.rs`: `HIDDEN_FLOOR` passa de 1 KiB para 16 KiB, para o maior contexto de convite (passe de editor e cartão de mudança com as duas assinaturas ML-DSA, 13 267 bytes com o id da nota) continuar cabendo e a parte escondida de todo convite manter o mesmo tamanho (achado 6; o envelope híbrido continua maior que o clássico por `recipient_kem` e `kem_ct`, e a suíte já vai em claro); `the_largest_invite_context_fits_under_the_hidden_floor` pegou o estouro. É só preenchimento: um app de antes abre a parte maior como abria a menor. Sobra menos espaço sob `MAX_SMALL_BLOB` para as chaves antigas (`an_invite_with_a_long_key_history_fits_the_envelope_limit`: 122 de 600, antes 195).
- `crates/qn-core/src/sync.rs`: `share_payload_full` diz se alguma chave antiga ficou de fora por falta de espaço (`share_payload` continua devolvendo só os bytes). Quando ficou, e a pessoa ainda não está na nota, `share_note` junta antes o histórico da nota no servidor (`compact_note`, sob a chave que o convite entrega), para que quem entra leia a nota atual mesmo sem as chaves antigas que não couberam. O `Grant` só sai depois do `Compacted` do servidor (`folded_shares_released`): o compartilhamento guarda no disco que deve um retrato (`PendingShare::fold`), então um retrato recusado (por exemplo, grande demais) ou uma conexão que caiu antes da resposta nunca deixa o convite sair sozinho; na conexão seguinte o retrato vai de novo, uma vez por conexão (`fold_ready`, `grant_or_fold`), e um convite selado de novo sob uma chave mais nova volta a pedir o retrato se deixar chaves de fora. Um histórico que ainda não pode ser juntado (nota ainda sincronizando) para o compartilhamento antes de gravar qualquer coisa. Depois do `Grant`, um envelope recusado porque outro aparelho trocou a chave e selado de novo deixando chaves de fora também espera o retrato (`reseal_envelopes` passa por `grant_or_fold`, que para um compartilhamento já concedido manda o envelope em vez do `Grant`). Um retrato montado e não enviado (`SyncSession::release`) sai de novo na mesma conexão; uma falha no meio dos convites retidos (`grants_released`, `shares_owed`) devolve o que montou e mantém retidos todos os que esperavam; uma nota apagada aqui com retrato devido manda o convite como está, em vez de fazer toda sincronização falhar. Quem conta como já tendo as chaves é guardado à parte (`PendingShare::keys_held`, via `holds_keys`), e não lido de `was_member`: um compartilhamento substituído antes de o servidor confirmar o envelope (`Sent`), concedido ou não, não entregou chave nenhuma, e o servidor listar a pessoa (um `Grant` que passou) não muda isso; o novo convite herda a resposta do anterior e junta o histórico se deixar chaves de fora. Teste `an_invite_that_leaves_older_keys_out_folds_the_history_first`, com recusa, reconexão, envelope recusado depois do `Grant`, novo convite antes do `Sent`, retrato não enviado, falha no meio, nota apagada e confirmação (cada sabotagem pega).
- `crates/qn-core/src/sync/handover.rs`: `drop_unstarted_moves`. Um aviso de mudança recusado (pela pessoa em `decline_handover`, ou porque deixou de valer em `incoming_handovers`/`accept_handover`) tira os recompartilhamentos devidos (`HANDOVERS_OWED`) das notas em que a identidade antiga ainda está, onde a remoção nunca aconteceu; os já começados terminam. Antes, uma resposta cortada no meio e depois recusada deixava essa dívida para sempre, e ela travava a troca das próprias chaves. `old_still_listed` reúne a conferência que `handovers_owed` já fazia. Teste `a_move_cut_halfway_stops_cleanly_when_its_notice_no_longer_holds` (sabotagem pega).
- Testes: `a_known_ml_dsa_key_makes_its_signature_required`, `a_card_from_before_ml_dsa_still_reads` (agora com um cartão gravado pela própria v0.9.52, `crates/qn-crypto/src/fixtures/handover-v0.9.52.json`, e não feito pelo código de hoje) e `a_card_without_its_second_signatures_needs_no_ml_dsa_key` (`qn-crypto`), e `a_handover_without_the_known_ml_dsa_signature_moves_nothing` (`qn-core`, convite e aviso, e a saída para um cartão recusado: apagar a cópia de vez e receber a nota de novo; sabotagem pega). `pin_card_of` virou ajudante compartilhado dos testes do Sync.
- `docs/PLANO-DE-MATURIDADE.md` e `docs/MODELO-DE-AMEACAS.md` (achado 7): a parte c foi dividida em c1 (este cartão), c2 (certificados de aparelho, revogação e fechamento de conta, que o servidor confere) e c3 (edições e passes de editor). As decisões sobre membros ficam só com a Ed25519, com o motivo registrado. `docs/METADADOS.md` registra o novo tamanho da parte escondida.
- Revisão local antes de abrir o PR: o teste do tamanho da parte escondida pegou o cartão de mudança maior antes de qualquer convite sair com tamanho diferente.
- Revisão do PR (CodeRabbit), 18 pontos resolvidos antes de mesclar, em quatro rodadas: o histórico juntado antes de um convite que não leva todas as chaves antigas (e, na segunda rodada, o convite que espera a confirmação desse retrato, mesmo depois de uma recusa ou de uma conexão perdida); a pendência de uma mudança cortada no meio; o cartão de antes testado com uma gravação da v0.9.52; na terceira rodada, o envelope selado de novo depois do convite, que também espera o retrato, o retrato não enviado, a falha no meio dos convites retidos, a nota apagada com retrato devido e a leitura dos participantes que falha ao recusar um aviso (`old_still_listed` agora devolve o erro, e o aviso fica sem resposta para tentar de novo); na quarta, o novo convite feito antes de o anterior chegar, que também junta o histórico; e o texto (o caso de quem participa da nota de outra pessoa, quem trocou antes da v0.9.51, guardar o que foi escrito sem internet antes de apagar a cópia antiga, o retrato só para quem ainda não participa, o "pelo menos 16 KB" e o tamanho igual só da parte escondida, aqui, nas outras línguas e em `docs/METADADOS.md` e `docs/MODELO-DE-AMEACAS.md`).

## [v0.9.52] - 2026-12-05

### Em linguagem simples

#### Mudado

- **A segunda assinatura agora é exigida de quem já atualizou.** Na v0.9.51 o app passou a escrever uma segunda assinatura, ML-DSA-87, nos convites e nas trocas de chave, mas ainda só conferia a antiga. Agora exige as duas: num convite, assim que o app conhece a chave nova de quem o mandou (pelo cartão dessa pessoa); numa troca de chave de uma nota, a partir da primeira troca daquela nota que o aparelho vê com as duas assinaturas (veja o item abaixo). É como o cartório que, depois de começar a usar um segundo carimbo à prova de falsificação, passa a recusar escritura nova com só o carimbo antigo.
- **O cartão de cada pessoa é trocado pelo completo, nunca o contrário.** Quem você já conhecia tem guardado no seu cofre o cartão de antes, sem a chave nova. O app pede o cartão de novo e, quando vem o mesmo cartão com a chave nova, guarda esse no lugar. Um servidor que depois mande o cartão sem a chave nova é ignorado.
- **O que foi assinado antes de a pessoa atualizar continua valendo, com dois cuidados.** As trocas de chave antigas de uma nota seguem aceitas só com a assinatura antiga. A regra das duas começa, em cada aparelho, na primeira troca de chave daquela nota que ele vê com as duas assinaturas (no aparelho do dono, na primeira troca que ele mesmo faz depois de atualizar); dali em diante, nenhuma troca daquela versão para frente passa só com a antiga. Uma troca de chave cuja assinatura nova foi arrancada antes de o aparelho vê-la pela primeira vez parece uma de antes da atualização, e passa só com a antiga: é o limite honesto desta parte.
- **Convite de um aparelho ainda não atualizado.** Um convite que alguém mandou antes de atualizar, e que ainda esperava na sua caixa, é recusado se você já tem o cartão novo dessa pessoa. Basta um aparelho dela atualizar para o cartão novo chegar até você; se ela reenviar de outro aparelho que ainda está na v0.9.50 ou anterior, o convite sai de novo sem a assinatura nova e é recusado outra vez. Peça para ela atualizar o aparelho de onde manda antes de reenviar. Com as trocas de chave é parecido, mas a régua é outra: uma troca feita de um aparelho do dono ainda antigo é recusada pelos aparelhos que já viram uma troca daquela nota com as duas assinaturas (inclusive os aparelhos do próprio dono que já fizeram uma depois de atualizar); quem ainda não viu nenhuma a aceita só com a antiga. Para não ter troca recusada, atualize todos os seus aparelhos antes de mexer em quem participa das suas notas.
- **Nada muda na sua tela, e não precisa atualizar tudo junto.** O protocolo do Sync continua o 8.

### Mudado

- `crates/qn-core/src/sync/cards.rs`: `card_received` troca um cartão fixado sem a chave ML-DSA pelo mesmo cartão com ela (`is_upgrade`: mesma identidade, mesma chave ML-KEM, só o novo tem a chave ML-DSA), nunca o contrário. `card_need` faz `cards_owed` pedir de novo o cartão de quem só tem o antigo fixado (`CardNeed::Legacy`), além de quem não tem nenhum (`CardNeed::Missing`). `pick_card_fetches` escolhe quem entra nos 64 pedidos de cada login: primeiro os convites esperando, depois quem não tem cartão e quem tem o antigo, com cerca de um quarto reservado para os antigos, e cada grupo lido como um anel que avança uma janela por login (contador `card_fetch_turn`), para nenhum começo fixo da lista segurar a cota. `pinned_card` lê e confere o cartão fixado num lugar só (usado por `recipient_for`); `signer_dsa` e `account_dsa` dão a chave ML-DSA de quem assinou: a nossa sempre, a dos outros pelo cartão fixado.
- `crates/qn-core/src/sync.rs`: `open_payload` confere o convite com o `Signatory` do remetente, híbrido quando o cartão dele tem a chave ML-DSA. `check_epoch` recebe uma `EpochRule` (dono, chave ML-DSA do dono e a marca `epoch_pq` da nota) montada por `epoch_rule`, e devolve uma `CheckedEpoch`, que diz se a assinatura ML-DSA foi conferida; `apply_epoch` baixa a marca `epoch_pq:{nota}` para a versão dela quando foi (`lower_epoch_pq`: a marca guarda a versão mais antiga conferida com ML-DSA e nunca sobe, então uma época mais nova tomada depois não solta as anteriores da regra). No aparelho do dono, o `Ack` da própria troca de chave também baixa a marca quando a época enviada traz a assinatura ML-DSA e ela confere com a nossa chave (`signed_with_our_dsa`): uma época sem ela é recusada antes de o registro da nota ser lido de volta. Uma época que ficou na fila desde a v0.9.50 ou antes não traz a assinatura ML-DSA e não mexe na marca (teste `an_old_queued_key_change_leaves_the_ml_dsa_boundary_alone`, sabotagem pega). Uma época da versão da marca em diante sem a assinatura ML-DSA, ou com uma que não confere, é recusada; uma anterior confere só a Ed25519, a não ser que traga a ML-DSA, que então tem de valer. `check_epoch` virou função associada (não lê o cofre). `open_payload` passou a chamar `try_open_payload`, que separa a falha de ler o cofre (o cartão do remetente; erro de fora) da falha do próprio convite (erro de dentro, de `open_parsed`): `incoming_shares` só recusa o convite pela segunda; pela primeira, devolve o erro e deixa o convite sem resposta, para aparecer na próxima olhada.
- `crates/qn-store/src/lib.rs`: `upgrade_contact_card`, troca condicional do cartão fixado (só se ainda for o que foi lido); `lower_meta_u32`, o contrário de `raise_meta_u32` (só desce, zero é "sem marca"), num só comando; e `meta_u32`, a leitura dos contadores de `raise_meta_u32`, que passa a servir `epoch_seen`, `epoch_read`, `epoch_pq_seen` e `signed_from` no lugar de quatro cópias da mesma conversão.
- Testes: `a_card_from_before_ml_dsa_gives_way_to_the_full_card_never_back`, `an_epoch_must_carry_the_ml_dsa_signature_once_one_was_taken` (agora também confere que a versão 4 continua exigida depois de a 5 ser tomada), `our_own_key_change_sets_the_ml_dsa_boundary_once_the_server_stores_it`, `an_invite_must_carry_the_ml_dsa_signature_once_the_senders_card_is_known`, `a_failed_read_of_the_vault_leaves_an_invite_unanswered`, `card_requests_never_leave_anyone_out_for_good`, `a_lowered_boundary_keeps_the_earliest_version` e a troca condicional no teste do cofre. Os ajudantes de teste `invite_payload` e `owner_bia_and_note` tiram seis linhas repetidas.
- `docs/PLANO-DE-MATURIDADE.md` e `docs/MODELO-DE-AMEACAS.md` (achado 7): ML-DSA parte b feita, com o limite de que a proteção das épocas de uma nota começa, em cada aparelho, na primeira época que ele confere com a assinatura ML-DSA do dono (no aparelho do dono, na primeira troca de chave que ele faz depois de atualizar).
- Revisão do CodeRabbit no PR #85: a marca guardava a versão mais nova conferida (soltava as anteriores), o aparelho do dono não ligava a regra na própria troca de chave, uma falha local recusava convites válidos, os pedidos de cartão antigo podiam deixar sem pedido quem não tem cartão, uma troca de chave que ficou na fila antes da atualização ligava a regra sem trazer a assinatura nova, e os textos prometiam mais do que o código faz. Tudo corrigido antes de mesclar.

## [v0.9.51] - 2026-12-05

### Em linguagem simples

#### Adicionado

- **Uma segunda assinatura, pensada para o futuro, nos convites e nas trocas de chave.** Cada convite e cada troca de chave de uma nota compartilhada já vinham assinados por você (Ed25519), e é essa assinatura que impede o servidor de forjar um convite em seu nome. Um computador quântico grande, um dia, poderia imitá-la. Agora eles levam também uma segunda assinatura, ML-DSA-87, de uma família de matemática que esse computador não quebra. É como assinar a mesma página duas vezes, com duas letras diferentes: quem forjar precisa imitar as duas. Se um dia a primeira cair, a segunda denuncia a falsificação; se a nova tiver um defeito ainda desconhecido, a antiga continua de pé.
- **O seu cartão de chaves leva a nova chave de assinatura.** A chave ML-DSA tem 2592 bytes, longa demais para o código de compartilhamento, então vai no mesmo cartão da chave pós-quântica de cifrar (v0.9.48), assinado pela sua identidade. O código de compartilhamento e o número de segurança não mudam.

#### Mudado

- **Nada muda na sua tela, e não precisa atualizar tudo junto.** O protocolo do Sync continua o 8: a assinatura antiga fica exatamente como era e a nova vai num campo à parte, que um app da v0.9.50 simplesmente ignora. Por enquanto o app só escreve a segunda assinatura; a próxima parte o faz exigi-la de quem já tem o cartão novo, e assim tirar a assinatura nova de um convite deixa de servir para alguma coisa.

### Adicionado

- `crates/qn-crypto/src/dsa.rs`: `DsaKey` (a chave pública ML-DSA-87, 2592 bytes, recusada em qualquer outro tamanho), `DsaSecret` (derivada da chave mestra por `identity/ml-dsa-87`, apagada da memória ao sair) e `Signatory`, que diz quem deve ter assinado: só a identidade (`From<&PublicIdentity>`, confere só a Ed25519, como antes) ou a identidade com a chave ML-DSA (`Signatory::hybrid`, que exige a assinatura ML-DSA; sem ela, recusa). Assinatura determinística, com contexto vazio, porque cada mensagem já começa com a própria etiqueta de domínio. Biblioteca `ml-dsa` 0.1.2 (RustCrypto; Apache-2.0 ou MIT; sem `unsafe`). Teste de vetor conhecido com a semente do rascunho da IETF (`the_ietf_example_seed_gives_the_published_public_key`).
- `KemCard`: campos `dsa`, `dsa_signature` (Ed25519 sobre suíte, identidade, chave ML-KEM e chave ML-DSA) e `dsa_proof` (ML-DSA sobre os mesmos bytes). Um cartão com só parte disso é recusado; `KemCard::signatory` dá o `Signatory` de um cartão conferido. Um cartão gravado pela v0.9.50 continua conferindo (`a_card_from_before_ml_dsa_still_checks`), e um cartão novo, sem os campos novos, é o cartão antigo byte a byte.
- `KeyEpoch.pq_signature` e `ShareEnvelope.pq_signature` (só nos convites): a ML-DSA sobre os mesmos bytes da Ed25519. Os envelopes de uma época não levam a sua, porque a assinatura da época já cobre cada um. `KeyEpoch::verify`, `open_invite` e `envelope_kek` recebem um `Signatory`.
- `Identity::recipient`: a própria identidade como destinatária híbrida, sem montar e conferir um cartão (três assinaturas) a cada troca de chave.
- Testes: `a_card_carries_a_checked_ml_dsa_key`, `an_epoch_carries_a_required_ml_dsa_signature`, `an_invite_carries_a_required_ml_dsa_signature`, `a_known_key_makes_the_ml_dsa_signature_required` e os de tamanho e adulteração de chave e assinatura; os testes de propriedade de convites e épocas conferem com o `Signatory` híbrido; `qn-core` confere que o cartão novo cabe no limite do servidor. Fora do repositório, um app da v0.9.50 leu e conferiu um cartão, um convite e uma época escritos por esta versão.

### Mudado

- `Identity::kem_card` e `KemCard::issue` devolvem `Result` (a assinatura ML-DSA pode falhar, com chance desprezível). `open_share` recebe só a identidade do remetente: os envelopes que ele abre não levam assinatura ML-DSA própria.
- O cartão passa a ter cerca de 11,8 KiB de JSON, abaixo do `MAX_KEM_CARD` (12 KiB), que não mudou, então um servidor da v0.9.50 guarda o cartão novo. Um convite cresce cerca de 6 KiB e leva um pouco menos de chaves antigas sob o mesmo limite do envelope.
- `KemKey` e `DsaKey` compartilham `Debug` e serde pela macro `public_key_traits` (`crates/qn-crypto/src/b64.rs`).
- `docs/PLANO-DE-MATURIDADE.md` e `docs/MODELO-DE-AMEACAS.md` (achado 7): ML-DSA parte a feita; partes b e c descritas.

## [v0.9.50] - 2026-12-05

### Em linguagem simples

#### Mudado

- **O convite guardado no servidor não diz mais de que nota é, nem com que papel.** Até a v0.9.49, o envelope de um convite levava por fora o id da nota, o papel (leitor ou editor), a hora do convite, a carteirinha de editor e, depois de uma troca de chaves da conta, o aviso que liga a sua identidade antiga à nova. Agora tudo isso vai dentro da parte cifrada, que só quem foi convidado abre. É como uma carta cujo assunto saiu do lado de fora do envelope e foi para a primeira linha, lá dentro. O envelope de um leitor e o de um editor também ficam do mesmo tamanho, então nem o tamanho entrega o papel.
- **A troca de chave de uma nota compartilhada também não diz mais de que nota é.** Quando você tira alguém de uma nota, o app troca a chave e manda ao servidor um aviso com a chave nova para cada membro. Esse aviso levava o id da nota por fora; agora vai sem ele. Quem recebe já sabe de que nota é, porque o aviso chega no histórico daquela nota, e confere a assinatura com o id certo; um aviso trocado de nota pelo servidor não passa.
- **O que o servidor ainda sabe, de propósito:** para aplicar a regra de quem lê e quem edita, ele continua recebendo, num pedido à parte, qual documento foi compartilhado com qual conta e com que papel. E, junto de cada envelope que espera na caixa de entrada até a pessoa abrir o app, o servidor anota quem mandou, para quem, a que documento ele se refere e a hora em que o recebeu. O que muda é o conteúdo do envelope: o id da nota, o papel, a hora escrita pelo app, a carteirinha e a ligação entre identidades não ficam mais à vista.
- **Atualize o servidor do Sync e todos os aparelhos juntos.** O protocolo do Sync passa a ser o 8. Um app da v0.9.49 não abriria um convite novo e o recusaria sem avisar; por isso ele não conecta num servidor novo até ser atualizado. Convites antigos, que já esperavam na caixa de entrada, continuam abrindo.

### Adicionado

- `crates/qn-crypto/src/share.rs`: `seal_invite` e `open_invite`. `seal_invite` recebe o que vai escondido num `InviteInside` (id da nota e contexto). O convite novo leva o campo `hidden`: o id da nota e o contexto, cada um com o tamanho na frente (`frame_hidden`), preenchidos até pelo menos `HIDDEN_FLOOR` (1024 bytes, acima do maior contexto que o app escreve, cerca de 890 bytes com carteirinha e aviso de troca) e selados com a mesma chave que sela a chave da nota (KEK), com AAD própria (`share/hidden`, versão, suíte e chave ML-KEM). `note_id` e `context` ficam vazios por fora. A assinatura cobre o texto cifrado depois de um marcador (`hidden`), então um envelope com parte escondida nunca tem a mesma transcrição de um envelope comum; um envelope que tenha parte escondida e id ou contexto por fora é recusado (`check_signature`). A chave da nota fica amarrada ao id escondido (`key_aad`), de modo que uma parte escondida reescrita para outra nota, mesmo assinada de novo pelo remetente, não abre. `open_invite` também abre os convites de antes, com o id por fora; `open_share` recusa um convite com parte escondida. `envelope_kek` reúne as conferências que as duas aberturas fazem antes de decifrar.
- `crates/qn-crypto/src/epoch.rs`: `KeyEpoch::to_wire` e `KeyEpoch::from_wire`. A época vai ao servidor sem o `note_id`, nela e em cada envelope (os campos vazios saem do JSON). Quem lê a época devolve o id da nota do log em que ela chegou antes de conferir; as assinaturas continuam cobrindo o id, então a mesma época lida como de outra nota falha na verificação. Uma época de antes, com o id por fora, ainda é lida; uma que nomeie outra nota é recusada já na leitura. Testes `the_wire_form_leaves_the_note_id_out` e `an_older_epoch_with_its_note_id_still_reads` (com uma época assinada gravada pela v0.9.49 e guardada no teste como estava); o alvo de fuzz `json_de_fora` lê épocas por `from_wire` e tenta `open_invite`.
- Testes: `an_invite_hides_its_note_and_context`, `the_hidden_part_has_one_size_for_every_role`, `a_changed_hidden_part_is_refused`, `the_key_is_bound_to_the_hidden_note`, `open_invite_reads_an_older_plain_invite` (inclusive o envelope congelado da v0.9.47), `a_malformed_hidden_part_is_refused`; o teste de propriedade `a_changed_share_envelope_never_opens` passa a sortear também convites com parte escondida (uma mudança nunca abre nem nomeia outra nota), e `arbitrary_bytes_never_open` tenta `open_invite`; `the_largest_invite_context_fits_under_the_hidden_floor` (`qn-core`) falha se o contexto crescer além do piso, como vai acontecer com as assinaturas ML-DSA; e o ponta a ponta `a_stored_invite_shows_no_note_role_or_time` (`crates/qn-sync-client/tests/metadados.rs`), que lê o convite guardado no servidor: sem id da nota, papel, hora, id do envelope nem carteirinha; nos convites de leitor e de editor, o JSON do envelope tem o mesmo tamanho e o título selado (`meta`) o mesmo número de bytes; e a pessoa ainda recebe os dois com o papel certo; depois de tirar a pessoa de uma nota, nada que o servidor guarda tem o id de qualquer das duas notas. O ajudante de teste `pushed_epoch` (`qn-core`) confere em cada teste que a época enviada não leva o id da nota. As mutações que tiram o marcador da assinatura ou a amarração da chave ao id escondido são pegas.
- `MemRepo::inbox_of` e `MemRepo::has_kem_card` (`crates/qn-sync-server/src/repo.rs`), para testes que olham a caixa de entrada guardada.

### Mudado

- Protocolo 8 (`crates/qn-sync-proto/src/lib.rs`, `PROTOCOL_VERSION = 8`): as mensagens são as mesmas, mas um app da v0.9.49 não abre o convite novo.
- `crates/qn-core/src/sync.rs`: `share_payload` sela com `seal_invite`; `open_payload` abre com `open_invite` e deixa no `note_id` do envelope devolvido o id que o convite autenticou, escondido ou por fora, para que quem chama leia de um lugar só. As épocas saem por `to_wire` e são lidas por `from_wire` com o id da nota do log; `check_epoch` deixa para `from_wire` a recusa de uma época de outra nota. Uma época que um app de antes deixou na fila de envio, com o id por fora, sai na forma nova (`an_epoch_queued_before_the_update_leaves_without_its_note_id`).
- `ShareEnvelope.note_id` e `KeyEpoch.note_id` saem do JSON quando vazios.
- `docs/METADADOS.md`, `docs/MODELO-DE-AMEACAS.md` (achados 6 e 7) e `docs/PLANO-DE-MATURIDADE.md`: entrega 8b2 feita; a próxima parte da entrega 8 são as assinaturas ML-DSA-87.

## [v0.9.49] - 2026-12-05

### Em linguagem simples

#### Adicionado

- **Os convites novos saem com as duas fechaduras.** Na v0.9.48 cada identidade ganhou uma chave pós-quântica (ML-KEM-1024), guardada num cartão assinado. Agora o servidor do Sync guarda esse cartão, o seu app publica o seu e busca o de quem você convida. O cartão só vale se a assinatura conferir com o código de compartilhamento que você já tem da pessoa: é como receber pelo correio a chave de um cadeado novo, conferida pelo selo que você já conhece. A partir daí, cada convite novo vai num envelope fechado pelas duas fechaduras (X25519 e ML-KEM-1024), e quem copiar o servidor hoje não consegue abri-lo nem com um computador quântico no futuro.
- **O cartão de cada pessoa fica fixado no seu cofre.** O primeiro cartão que confere é guardado, cifrado, junto com o contato, e nunca é trocado depois. Um servidor desonesto que mais tarde mande outro cartão é ignorado.
- **Convite à espera.** Se a pessoa ainda não abriu o Quark Notes atualizado, ela ainda não tem cartão no servidor. Em vez de mandar o convite com uma fechadura só, o app guarda o convite e mostra na lista de quem tem acesso: "Convite à espera do cartão de chave da pessoa; sai sozinho assim que ele chegar". Assim que o cartão dela aparece (o app olha de novo a cada minuto enquanto está conectado, e a cada nova conexão), o convite sai sozinho. Tirar a pessoa ou mudar o papel dela enquanto o convite espera só muda o convite guardado, sem trocar a chave da nota.

#### Mudado

- **Atualize o servidor do Sync e todos os aparelhos juntos.** O protocolo do Sync passa a ser o 7. Um app antigo não conecta num servidor novo (e o contrário também), então quem ficar na versão anterior para de sincronizar até atualizar.
- **Nas trocas de chave, quem já tem cartão recebe as duas fechaduras.** Quando você tira alguém de uma nota, a chave nova vai para cada pessoa que ficou: com as duas fechaduras para quem já tem cartão fixado, e com a fechadura clássica, como antes, para quem ainda não abriu o app atualizado. A sua própria cópia sempre vai com as duas. Compartilhar de novo com quem já está na nota, para mudar o papel, também vale na hora, do mesmo jeito: a pessoa já tem a chave, e esperar o cartão deixaria um editor editando enquanto não atualizasse.
- **O que ainda falta:** o id da nota, o papel e a hora do convite continuam visíveis ao servidor ao lado do envelope; passam para dentro da parte cifrada na próxima parte (8b2).

### Adicionado

- Protocolo 7 (`crates/qn-sync-proto/src/msg.rs`, `PROTOCOL_VERSION = 7`): `ClientMsg::PutKemCard { card }` e `ClientMsg::FetchKemCard { account }`, com as respostas `ServerMsg::KemCardStored` e `ServerMsg::KemCard { account, card }`, e o limite `MAX_KEM_CARD` (12 KiB; um cartão tem cerca de 2,3 KB).
- Servidor (`crates/qn-sync-server`): `Repo::put_kem_card` e `Repo::kem_card`. O servidor guarda o cartão como bytes opacos, sem conferir (quem confere é cada app, contra a identidade fixada), limita o tamanho (`ErrorCode::TooLarge`), guarda o mais novo e o apaga ao fechar a conta; uma conta fechada não guarda cartão (`RepoError::Closed`, `ErrorCode::AccountClosed`). Postgres: migração 7, coluna `qn_accounts.kem_card`, gravada sob o mesmo mutex e a mesma cerca de escrita que o fechamento da conta.
- Armazenamento local (`crates/qn-store`): migração 12, coluna `contacts.kem_card`, com `pin_contact_card` (grava só onde ainda não há cartão: `kem_card IS NULL`) e `contact_card`.
- `crates/qn-core/src/sync/cards.rs`: `recipient_for` (cartão fixado e conferido dá destinatário híbrido; sem cartão, clássico), `own_recipient` (a própria conta, sempre híbrida), `cards_owed` (a cada conexão, publica o próprio cartão e pede os que faltam de convites à espera, contatos e membros das notas que são suas, até `MAX_CARD_FETCHES` = 64 por conexão), `card_received` (a identidade vem do que já conhecemos, nunca do cartão; tamanho, leitura e assinatura conferidos antes de fixar, numa transação com o contato), e a fila `shares_awaiting_card` (`await_card`, `awaiting_owed`, `cancel_awaiting`, `set_awaiting_role`, `awaiting_members`). Um convite à espera pede o cartão de novo a cada `CARD_ASK_AGAIN_MS` (60 s) enquanto conectado; ao sair da fila, uma recusa passageira (`CoreError::Invalid`) o mantém e uma nota que sumiu (`NotFound`) o descarta, como em `reshares_owed`.
- `Member::waiting` (`qn-core`, `MemberDto` no app, `Member` em `types.ts`) e a frase `share:waiting` nos quatro idiomas, mostrada na janela de compartilhar.
- Testes: `an_invite_waits_for_the_card_and_then_goes_hybrid`, `a_card_that_does_not_check_is_refused` (cartão de outra pessoa, lixo e cartão grande demais), `a_waiting_invite_is_changed_or_dropped_here_only`, `cards_are_published_and_asked_for_sparingly`, `a_key_change_is_hybrid_for_whoever_has_a_card`, `a_contacts_key_card_is_pinned_once`, `kem_cards` (servidor, em memória e no Postgres), os casos de cartão em `closing_is_refused_the_second_time_on`, o ponta a ponta `an_invite_waits_for_the_person_s_key_card_and_goes_out_hybrid` (o servidor guarda um texto cifrado ML-KEM para o convite) e o teste da tela `shows an invite waiting for the person's key card`. Cada teste novo foi conferido com uma mutação que ele pega (cartão substituível, assinatura não conferida, destinatário sempre clássico, pedido a cada rodada).

### Mudado

- `share_payload`, `rotate` e `restart_on_new_server` selam com `recipient_for` e `own_recipient`. `share_note` põe o convite na fila quando a pessoa ainda não tem cartão fixado e não está na nota (quem já está recebe o novo papel na hora, como numa troca de chave); `unshare_note` lê a lista de pessoas antes de mexer na fila, e `set_member_role` muda primeiro a fila. Um convite que nunca vai sair (nota apagada ou que deixou de ser sua, pessoa já adicionada por outro aparelho) sai da fila na rodada seguinte (`still_wanted`), e a lista de pessoas não mostra ninguém duas vezes. Testes: `sharing_again_with_a_member_does_not_wait`, `a_waiting_invite_that_cannot_go_out_is_dropped`, `a_bad_contact_row_does_not_block_the_card`. Um compartilhamento direto feito depois que o cartão chegou tira da fila, na mesma transação, o convite que esperava por aquela pessoa naquela nota (`awaiting_without` e `AwaitingLeft`, que `cancel_awaiting` também usa), e o convite que sai da fila marca a lista de pessoas como mudada (`changes.tree`), o que faz a janela de compartilhar aberta (`ShareDialog`, prop `version`) ler a lista de novo. Testes: `a_card_pinned_later_sends_the_invite_and_says_so`, `a_direct_share_replaces_a_waiting_invite` e, na interface, o de convite à espera em `Sync.test.tsx`.
- `crates/qn-sync-server/src/pg.rs`: as 14 escritas que abriam a transação com cerca repetindo as mesmas três linhas passam a usar a macro `fenced_tx!`, e `set_role` e `put_kem_card` usam `write_locked`. A linha de base da duplicação caiu.
- `docs/PLANO-DE-MATURIDADE.md` e `docs/MODELO-DE-AMEACAS.md`: entrega 8b feita; o achado 6 (id da nota, papel e hora dentro da parte cifrada) vira a 8b2.

## [v0.9.48] - 2026-12-05

### Em linguagem simples

#### Adicionado

- **Seu cofre ganhou uma segunda fechadura para os convites, pensada para o futuro.** Quando você compartilha uma nota, a chave dela vai num envelope fechado com a sua identidade (X25519). Quem copiar esses envelopes do servidor hoje poderia tentar abri-los daqui a muitos anos, com um computador quântico grande. Agora cada identidade tem também uma chave ML-KEM-1024, o padrão pós-quântico do NIST, tirada da mesma chave mestra (então a frase de recuperação continua bastando). O envelope novo é fechado pelas duas fechaduras ao mesmo tempo: para abrir, é preciso quebrar as duas, que usam matemáticas diferentes. Se uma delas um dia falhar, a outra ainda segura.
- **O código de compartilhamento e o número de segurança não mudam.** A chave nova tem 1568 bytes, longa demais para colar numa mensagem. Por isso ela viaja num cartão assinado com a sua identidade: o servidor só carrega o cartão e não consegue trocá-lo por um dele sem a assinatura falhar.

#### Mudado

- **Por enquanto, os convites continuam com uma fechadura só.** Esta versão prepara a identidade e o formato do envelope. Os convites passam a usar as duas fechaduras quando o servidor do Sync guardar os cartões (próxima parte, que pede atualizar servidor e aparelhos juntos). Nada muda no uso do app, e os convites que você já tem continuam abrindo.
- **O plano ganhou a entrega 9 da fase 10:** limpar também o histórico de edições das notas e das conversas, para que um texto apagado não fique nem nas versões antigas.

### Adicionado

- `crates/qn-crypto/src/kem.rs`: ML-KEM-1024 (FIPS 203) com o crate `ml-kem` 0.3.4 da RustCrypto, Rust puro e sem `unsafe` no próprio crate, testado contra os vetores ACVP do NIST e o Wycheproof, mas nunca auditado de forma independente; o desenho híbrido cobre esse risco. `KemKey` (chave pública conferida ao ler: tamanho e verificação de módulo do FIPS 203), `KemSecret` (a chave secreta, apagada da memória ao sair de uso), `KemCard` (suíte, identidade dona, chave e assinatura Ed25519 sobre `aad("kem-card", …)`) e `Recipient` (para quem selar: só pela identidade, envelope clássico, ou por um cartão conferido com `KemCard::verify`, envelope híbrido; não há como anexar uma chave ML-KEM que ninguém assinou).
- `Identity::from_master` deriva a semente ML-KEM das etiquetas `identity/ml-kem-1024/d` e `identity/ml-kem-1024/z`; `Identity::kem_key` e `Identity::kem_card`.
- `ShareEnvelope` com identificador de algoritmo (`suite`: `SUITE_CLASSIC` = 0, `SUITE_HYBRID` = 1), `recipient_kem` (resumo SHA-256 da chave ML-KEM do destinatário) e `kem_ct` (o texto cifrado ML-KEM, 1568 bytes). O envelope híbrido junta o segredo ML-KEM aos dois resultados X25519 no HKDF e amarra no `info` a suíte, a chave ML-KEM e o hash do texto cifrado, como o X-Wing. A assinatura cobre a suíte e os dois campos novos, então transformar um envelope híbrido em clássico (rebaixamento) é recusado; um envelope clássico com campos ML-KEM acrescentados também. Um envelope clássico é escrito exatamente como antes (os campos novos ficam fora do JSON), e o KDF clássico não mudou.
- `KeyEpoch::create` e `create_signed` recebem `&[Recipient]`, então uma época pode misturar envelopes clássicos e híbridos. O `qn-core` continua selando envelopes clássicos até a entrega 8b.
- Testes: `the_ietf_example_seed_gives_the_published_public_key` (vetor conhecido: a semente de exemplo do rascunho da IETF dá a chave pública publicada), `a_key_of_the_wrong_size_or_out_of_range_is_refused`, `encapsulation_round_trips_and_a_changed_ciphertext_gives_another_secret`, `a_card_opens_only_for_its_owner_with_its_signature`, `a_hybrid_envelope_opens_only_for_its_recipient`, `a_classic_envelope_is_written_exactly_as_before`, `a_hybrid_envelope_cannot_be_downgraded`, `a_changed_hybrid_field_is_refused`, `the_key_depends_on_the_ml_kem_secret`, `every_hybrid_input_changes_the_kek`, `an_unknown_suite_is_refused_even_when_signed`, `an_epoch_carries_hybrid_envelopes` e a propriedade `a_changed_share_envelope_never_opens`, que agora também roda com envelopes híbridos. O alvo de fuzzing `json_de_fora` lê também cartões ML-KEM, e o corpus inicial ganhou um envelope híbrido e um cartão.

### Mudado

- `docs/MODELO-DE-AMEACAS.md` e `docs/PLANO-DE-MATURIDADE.md`: entrega 8a feita, com a escolha da biblioteca e o que ainda falta (8b); entrega 9 da fase 10 (limpar o histórico de edições) no plano. `docs/LICENCAS.md`: as dependências novas (`ml-kem`, `kem`, `module-lattice`, `sha3`, `shake`, `keccak`, `sponge-cursor`), todas MIT ou Apache-2.0.

## [v0.9.47] - 2026-12-05

### Em linguagem simples

#### Adicionado

- **As conversas com as suas notas esquecem o que você apagou.** Quando você pergunta às notas, a conversa guarda cada resposta junto com o título das notas de onde ela veio. Antes, apagar uma nota para sempre deixava esse título e essa resposta nas conversas, como o índice remissivo de um livro que continua citando um capítulo já arrancado. Agora, cada resposta tirada daquela nota perde o texto e o título dela, e no lugar aparece um aviso de que ela citava uma nota apagada. Suas perguntas ficam como você escreveu, e as outras notas que a resposta usou continuam lá para abrir. Vale também para uma nota apagada em outro aparelho seu, e o modelo deixa de ver essas respostas quando você continua a conversa.
- **Uma lembrança esquecida sai também da conversa onde você a pediu.** Quando você diz "lembre que…", o assistente guarda a lembrança e a conversa guarda o pedido e a confirmação. Antes, esquecer ou editar a lembrança deixava as palavras antigas nesse par de mensagens. Agora o par sai da conversa, aqui e nos seus outros aparelhos, e o resto da conversa fica como estava. A conversa aberta na janela também se atualiza quando você volta da tela de lembranças.

#### Mudado

- **Use a v0.9.47 em todos os aparelhos.** Cada aparelho limpa as próprias conversas e manda a versão limpa aos outros. Um aparelho com a versão anterior recebe essas conversas já limpas, mas não limpa sozinho uma resposta que ele mesmo tenha dado com a nota antes de saber que ela foi apagada.
- **O que fica:** como acontece com qualquer nota, o histórico de edições da conversa, cifrado no aparelho e no servidor, ainda guarda o texto antigo. Limpar o histórico das notas é um passo à parte.

### Adicionado

- `ChatMessage::forgotten` (`crates/qn-core/src/memory.rs`): uma resposta tirada de uma nota apagada para sempre perde o texto, as citações e a fonte daquela nota; as outras fontes ficam. Versões anteriores leem o campo como resposta vazia.
- `ChatMessage::fact`: a resposta que guardou uma lembrança passa a levar o id dela (`keep_exchange`, no app). Quando a lembrança é esquecida ou editada, o par pergunta e confirmação sai da conversa; um par gravado antes da v0.9.47, sem o id, é achado pelo texto da lembrança no aparelho que a esqueceu, e a limpeza chega aos outros pelo Sync.
- Dívida `chat_forgets` (`CHAT_FORGETS`, um mapa JSON do id ao texto da lembrança, quando conhecido): `erase_note` (para uma nota, `NoteKind::is_note`, ou uma lembrança), `write_fact` ao editar uma lembrança e `project_manifest` gravam o id na mesma transação que tira a nota da lista, e `settle_chat_forgets` paga a dívida reescrevendo cada conversa no lugar, mensagem por mensagem sob as mesmas chaves (`forget_change`), num só update. A reescrita mescla com mensagens que outro aparelho escreveu ao mesmo tempo e chega aos outros aparelhos pelo Sync como qualquer edição. A dívida só sai quando todas as conversas foram reescritas; uma falha a mantém, e a próxima exclusão, sincronização ou abertura do cofre tenta de novo (reescrever de novo não muda nada). O título e o trecho são refeitos sem mudar o lugar da conversa na lista (`after_quiet_change`), e o trecho pula uma resposta esquecida.
- Mensagens novas cujas fontes já foram apagadas (uma resposta que terminou depois da exclusão) são gravadas já esquecidas (`forget_gone_sources`, em `add_chat_messages`). As chaves novas partem da maior chave da conversa mais um (`next_position`), e não do número de mensagens, para que uma troca nova fique depois das antigas mesmo quando um par de lembrança saiu.
- `settle_chat_forgets` refaz o título e o trecho sempre que eles mudariam (`summarize` agora devolve o erro), e só então solta a dívida; uma falha avisa no log (`settle_chat_forgets_or_say`) e fica para a próxima vez. Cada rodada do Sync (`sync_poll`, depois de edições locais e no timer) tenta pagar a dívida, mesmo sem mudança nova no manifesto, e uma lembrança apagada em outro aparelho leva o texto dela para a dívida (`fact_texts`), achando também os pares gravados antes da v0.9.47; se a lembrança não puder ser lida, a projeção para e só a apaga numa próxima vez, quando o texto vier junto. Essa próxima vez não depende de outra mudança no manifesto: a mudança recebida grava a dívida `manifest_project` antes de ser guardada, e cada `sync_poll` refaz a projeção inteira (notas, membros e arquivos, `project_manifest_change`) até ela dar certo, sem segurar o resto do Sync. Se o cofre fechar antes, `drop_unlisted_memories` guarda o texto da lembrança na dívida das conversas na mesma transação que a apaga, e mantém a que não puder ser lida.
- A janela de perguntas lê a conversa de novo ao voltar das lembranças (`backFromMemory`): a resposta ao vivo que mostrava uma lembrança sai, e uma resposta que a conversa não conseguiu guardar continua à vista.
- O histórico mandado ao modelo (`turns_of`, no app) deixa de fora as respostas esquecidas, como já deixava as lembranças. A janela mostra `ask:forgotten` no lugar delas (`answerShown`), nos quatro idiomas.
- Testes: `a_note_deleted_for_good_leaves_the_conversations` (só a nota apagada sai, o lugar na lista fica, uma nota que a conversa nunca citou não muda nada), `a_note_deleted_on_another_device_leaves_the_conversations_here`, `a_rewrite_that_fails_stays_owed_until_the_vault_opens_again`, `a_conversation_forgets_without_losing_what_another_device_added`, `forgetting_a_memory_takes_its_exchange_out_of_the_conversations`, `editing_a_memory_takes_the_old_wording_out_of_the_conversations`, `a_memory_forgotten_on_another_device_takes_its_exchange_out_here`, `a_memory_forgotten_leaves_the_conversation_that_saved_it` (no app), `remember_and_forgotten_turns_are_left_out_of_the_history`, `a_rewrite_that_fails_during_a_sync_is_tried_again_by_the_next_one`, `a_rewrite_that_fails_is_tried_again_by_a_poll_without_a_new_manifest`, `a_memory_that_could_not_be_read_is_not_erased_until_it_is`, `a_projection_that_failed_is_tried_again_by_the_next_poll`, `a_memory_not_projected_before_the_vault_closed_goes_when_it_opens`, `a_title_that_could_not_be_remade_keeps_the_debt_until_it_is`, `an_answer_kept_after_its_note_was_deleted_is_kept_forgotten`, `a_new_exchange_sorts_after_the_older_ones_once_some_were_forgotten`, o teste de `turnsOf`/`answerShown` e os dois testes da janela ao voltar das lembranças. Cada parte da correção foi conferida por mutação: tirá-la derruba um desses testes.

### Mudado

- `docs/MODELO-DE-AMEACAS.md`: achado 3 fechado. `docs/PLANO-DE-MATURIDADE.md`: entrega 7c feita, e com ela a entrega 7.

## [v0.9.46] - 2026-12-05

### Em linguagem simples

#### Adicionado

- **O índice da sua conta agora esquece o que você apagou.** O Quark Notes guarda um índice cifrado de tudo o que a conta tem: notas, pastas, anexos, capas e com quem cada nota foi compartilhada. Esse índice é um caderno em que nada se apaga: para tirar uma pasta, ele risca a linha, mas o nome continua legível embaixo do risco, junto com a chave da nota apagada e a lista de quem a recebia. Agora, quando algo sai do índice, o aparelho passa corretivo nessas linhas na hora: guarda que ali houve uma pasta, mas não mais o nome dela. Na mesma limpeza, esquece também o valor antigo de um campo que mudou (o nome de uma pasta antes de ser renomeada, a chave anterior de uma nota). Esse valor antigo não some no momento da troca, e sim na limpeza seguinte: depois de uma remoção, quando o histórico chega a 200 mudanças ou na primeira abertura com esta versão. Um cofre que você já tinha é limpo assim na primeira vez que você o abre com a v0.9.46, sem esperar a próxima vez que algo for apagado.
- **O servidor do Sync também esquece.** Depois da limpeza, o aparelho espera o servidor ter guardado tudo o que ele mandou e manda um índice novo, já limpo, para ficar no lugar do caderno inteiro. O servidor descarta o caderno antigo e passa esse índice limpo aos seus outros aparelhos, que fazem a mesma limpeza. Um aparelho que você ligar à conta depois disso já baixa o índice limpo. Se um outro aparelho seu escreveu algo que este ainda não leu, ele espera: limpar antes apagaria a mudança do outro.

#### Corrigido

- **Mudanças feitas com o Sync pausado podiam se perder.** Com o Sync pausado, o app às vezes contava como já enviadas as mudanças guardadas na fila, e elas nunca chegavam ao servidor quando você religava. Agora só um cofre que nunca teve um servidor configurado faz isso; pausado, tudo fica na fila até voltar.

#### Mudado

- **Atualize o servidor e todos os aparelhos juntos.** O servidor e o app passam a falar a versão 6 do protocolo; um aparelho com versão anterior do app não conecta a um servidor atualizado, e vice-versa, até os dois estarem na mesma versão. É isso que protege o aparelho antigo: ele não sabe ler o índice limpo e, se o recebesse, poderia não conseguir mais abrir o cofre.
- **O que fica:** o índice ainda guarda os códigos (ids) das notas, pastas e pessoas, e os nomes dos campos, como sempre guardou. Um índice grande demais para uma mensagem do Sync (raro) é limpo no aparelho, mas não no servidor.

### Adicionado

- `Manifest` (`crates/qn-core/src/manifest.rs`): `scrubbed`, `scrubbed_snapshot` e `scrubbed_doc` reescrevem o histórico com cada valor que o manifesto não mostra mais trocado por nulo (entradas removidas, campos sobrescritos), e conferem que o resultado mostra o mesmo e tem as mesmas mudanças; `take_removed` diz se uma entrada saiu desde a última pergunta, aqui ou por uma atualização de outro aparelho (`subscribe_root` com `removes_an_entry`); `import` diz se a atualização trouxe alguma mudança nova (uma entregue de novo, ou uma base dobrada de mudanças que já estão aqui, não traz nenhuma e não é guardada de novo); `import_scrubbed` aceita um histórico, ou uma atualização entregue de novo (comparada sobre o histórico em que se apoia, com `fork_at`), que difere deste só por valores que um dos lados pode ter esquecido (o Loro recusa a importação com `UsedOpID`): `compare` acha os campos em que um lado tem nulo e o outro um valor, e `may_be_scrubbed` só aceita o nulo de um valor que a limpeza esqueceria (entrada removida ou campo escrito de novo), nunca o que vence o campo (`winners`, pela ordem do Loro: tempo de Lamport e depois o peer), que seria dois aparelhos com o mesmo peer id; a limpeza só fica devida se o outro lado esqueceu um valor que este ainda guarda; `remove_members` tira as decisões sobre as pessoas de uma nota apagada; uma entrada que volta depois de removida começa do zero (`entry`). `Manifest::load` abre também um histórico guardado com as duas cópias, e deixa a limpeza devida.
- `Workspace` (`crates/qn-core`): uma remoção, local ou recebida, grava `manifest_scrub` na mesma transação e chama `maybe_compact_manifest`, que guarda o retrato limpo, reescreve as atualizações ainda não enviadas a partir dele (`Store::replace_manifest_update`) e, com o Sync configurado, deixa devida a dobra no servidor (`manifest_fold`, com um marcador aleatório). Uma limpeza devida é feita também ao abrir o cofre, e a primeira abertura de um cofre de versão anterior deixa uma devida (`manifest_scrubbed`). Uma mudança recebida que remove algo grava a dívida antes de ser guardada; se não puder ser guardada, o manifesto em memória volta ao que está no disco. Só as atualizações que uma dobra pode levar contam para dobrar (`foldable`): com o Sync pausado, as que esperam envio não dobram a nota nem o manifesto a cada edição.
- Sync (`crates/qn-core/src/sync.rs`): `manifest_fold_owed` manda `ClientMsg::Compact` com o retrato limpo, selado como qualquer mudança do manifesto, quando o manifesto está lido até o fim, nada falta enviar e o cursor passou do último envio deste aparelho (`manifest_pushed`); uma por conexão até a resposta, e nunca acima de `MAX_BASE`. `Compacted` paga a dobra só se o marcador ainda for o mesmo. Cada `Ack` do manifesto guarda a maior posição enviada e as posições nossas além do cursor (`manifest_own`), e o cursor passa por cima delas quando chega até elas (`manifest_skip_own`), também depois de ler a mudança de outro aparelho que ficou antes das nossas e chegou depois das respostas, numa conexão posterior inclusive: o servidor nunca manda a um aparelho as mudanças dele mesmo.
- Testes: `crates/qn-sync-client/tests/compactar_manifesto.rs` (servidor real: nenhum blob do manifesto de antes da remoção continua no servidor, o laptop esquece o nome e um aparelho ligado depois nunca o recebe), doze testes do `Manifest` (o que se esquece e o que fica, mudança entregue de novo depois da limpeza já está aqui, nulo escrito sob um id reaproveitado é recusado, histórico inteiro que chega a um aparelho já limpo não deixa limpeza devida, entrada criada e removida na mesma atualização deixa a limpeza devida, aparelho limpo e aparelho com o histórico inteiro ainda se juntam, entrada que volta inteira, remoção notada aqui e de fora, as pessoas de uma nota saem sem levar as de outra, base dobrada chega a um aparelho que guardava parte do histórico, histórico guardado com as duas cópias abre, histórico que difere por mais que uma limpeza é recusado), e `a_removal_folds_the_manifest_once_the_server_holds_it_all`, `the_manifest_fold_waits_for_what_another_device_wrote`, `a_newer_manifest_fold_outlives_the_answer_to_an_older_one`, `a_removal_without_sync_scrubs_the_vault_and_owes_nothing`, `a_removal_with_sync_paused_keeps_what_is_owed`, `opening_a_vault_does_the_scrub_it_owes`, `the_cursor_steps_over_our_changes_on_a_later_connection`, `a_removal_from_elsewhere_that_fails_to_store_stays_owed`, `a_long_paused_sync_does_not_fold_on_every_change` e `a_vault_from_before_the_scrub_is_scrubbed_on_its_first_opening`.

### Corrigido

- `maybe_compact` (notas) e `maybe_compact_manifest` contavam como enviadas as atualizações de um cofre com o Sync só pausado (`sync_enabled` ausente), e elas se perdiam. Agora olham `sync_server` (`sync_set_up`): só um cofre que nunca teve servidor dobra tudo. `seed_sync` apaga `manifest_pushed` junto.

### Mudado

- `PROTOCOL_VERSION` (`crates/qn-sync-proto`) passa de 5 para 6. As mensagens não mudam, mas uma dobra limpa reaproveita ids de mudança que o histórico antigo usou para outro conteúdo; o app v0.9.45 grava a base recebida antes de importá-la, o import falha (`UsedOpID`) e o cofre deixa de abrir na partida seguinte. Com a versão nova, um app antigo não conecta a um servidor que pode guardar uma base assim (achado do CodeRabbit na revisão do PR #79).
- `docs/MODELO-DE-AMEACAS.md`: achado 4 fechado. `docs/PLANO-DE-MATURIDADE.md`: entrega 7b feita.
- `crates/qn-sync-client` ganha `loro` como dependência só de teste, para ler o histórico do manifesto de um aparelho no teste novo (o crate já estava na árvore).

## [v0.9.45] - 2026-12-05

### Em linguagem simples

#### Adicionado

- **Apagar uma nota para sempre agora apaga também no servidor do Sync.** Antes, a nota sumia dos seus aparelhos, mas as cópias cifradas dela e dos anexos continuavam guardadas no servidor, como cartas rasgadas em casa cujas cópias lacradas seguem no cofre do banco. Agora o aparelho onde você apaga pede ao servidor que destrua o registro inteiro da nota e o de cada arquivo anexado. Antes, ele manda ao servidor a lista de notas sem aquela nota, para que um aparelho seu que estava offline encontre lá a remoção quando se conectar. Se a internet cair no meio, guarda o pedido e repete na próxima conexão; com o Sync pausado, guarda até você religar. Se você trocar de servidor antes de o pedido sair, ele fica esperando você voltar ao servidor antigo: o novo nunca recebe pedido que não é dele.
- **Uma nota apagada não volta.** Se um notebook que estava offline voltar com edições feitas naquela nota, o servidor recusa recriá-la e a nota sai do notebook também. Para isso o servidor guarda só uma lápide: o código do documento e o dono, os dois já pseudônimos, sem nada do conteúdo.
- **Quem recebeu a nota compartilhada fica com a cópia que tinha, só para leitura**, como acontece quando você tira alguém de uma nota, mesmo que o aparelho dessa pessoa estivesse offline na hora. Só o dono apaga no servidor.

#### Mudado

- **Atualize o servidor e todos os aparelhos juntos.** O servidor e o app passam a falar a versão 5 do protocolo; um aparelho com versão anterior do app não conecta a um servidor atualizado, e vice-versa, até os dois estarem na mesma versão.
- **Ainda falta uma parte:** o histórico da lista de notas da conta (o manifesto, também cifrado) ainda guarda o nome e a chave da nota apagada. Isso vem na próxima entrega.
- **Convites enviados antes desta versão ficam no servidor.** Eles não dizem a que nota pertencem, então o servidor não tem como achá-los quando a nota é apagada. Continuam cifrados, como sempre estiveram, e quem aceitar um deles depois vê que a nota não existe mais.

### Adicionado

- Protocolo 5 (`crates/qn-sync-proto`): `ClientMsg::DeleteDoc { doc }` e `ServerMsg::Deleted { doc }`, e a constante `DOC_DELETED`. Só o dono apaga; `Deleted` responde também quando o documento já não existe, e chega a cada aparelho do dono que o segue; um membro recebe `Revoked`.
- Servidor (`crates/qn-sync-server`): `Repo::delete_doc` (`Deletion::{Gone, Missing, NotOwner}`) em memória e no Postgres. Apaga registro, membros e envelopes de convite ligados ao documento (coluna nova `qn_envelopes.doc`) e grava a lápide em `qn_deleted_docs` (migração 6); `create_doc` recusa um documento com lápide (`Conflict(DOC_DELETED)`, que chega ao cliente como `NotFound`). `close_account` usa o mesmo apagador (`delete_doc_rows`) e leva as lápides da conta. `Live::Deleted` avisa as conexões que seguem o documento.
- App (`crates/qn-core`): fila `pending_deletes` no cofre, cada pedido com o servidor a que pertence (`PendingDelete`). `erase_note` grava o documento da nota (quando é própria) e o de cada anexo na mesma transação que guarda a mudança do manifesto (`write_manifest_with`), sempre que o cofre tem um servidor configurado, mesmo com o Sync pausado; `deletes_owed` manda só os pedidos do servidor em uso, depois que todo o manifesto está lá e fora de uma mudança de conta ou servidor, um por conexão. `Deleted` tira o pedido da fila e deixa de seguir o documento, sem nunca apagar a nota localmente; `Forbidden` ou `NotFound` para um pedido o descarta; qualquer outra resposta o mantém para a próxima conexão. Um `NotFound` com `DOC_DELETED` ao seguir um documento é silencioso; um `NotFound` ao seguir uma nota compartilhada conosco a deixa só leitura, como `Revoked`.
- Testes: `crates/qn-sync-client/tests/apagar_no_servidor.rs` (servidor real; nenhum blob da nota nem do anexo continua lá, a cópia de quem recebeu vira só leitura, o laptop que volta offline não recria o documento), `doc_deleting` em memória e Postgres, `deleting_a_doc_leaves_nothing_of_it_in_memory`, `an_erased_note_is_deleted_on_the_server_after_the_manifest`, `erasing_without_sync_queues_no_deletion`, `a_refused_deletion_is_dropped_and_an_unsent_one_goes_again` `purging_a_note_drops_its_queue_and_its_meta_only`, `a_purge_that_fails_half_way_keeps_everything`, `erasing_a_note_drops_its_signing_entries`, `erasing_with_sync_paused_still_owes_the_deletion`, `a_deletion_owed_to_the_old_server_waits_for_it`, `an_erase_whose_queue_cannot_be_written_changes_nothing`, `a_shared_note_deleted_while_away_stays_here_read_only` e `forgetting_one_doc_spares_it_while_in_use`. Sementes novas do fuzzer para as duas mensagens.
- Limite conhecido: envelopes de convite gravados antes da v0.9.45 não têm `qn_envelopes.doc` (a migração não tem como preenchê-la) e não são apagados com o documento; só guardam conteúdo cifrado.

### Corrigido

- `Store::purge_note` apaga também a fila de envio da nota (`outbox`) e as anotações dela em `meta` (`<o quê>:<id>`, `signed-from/<id>` e `editor-pass/<id>`), que não tinham vínculo com a nota e sobreviviam a ela (achado 5). Tudo dentro de um savepoint, que também funciona dentro da transação de quem chama: uma falha no meio não deixa a nota apagada com o resto guardado.
- Servidor: `DeleteDoc` confere o acesso antes de criar o estado vivo do documento no hub, e o descarta depois de apagar (`Hub::forget_if_idle`), para que pedidos com ids inexistentes não façam a memória crescer enquanto a conexão durar.

### Mudado

- `docs/MODELO-DE-AMEACAS.md`: achados 2 e 5 fechados, com a lápide descrita como metadado novo. `docs/PLANO-DE-MATURIDADE.md`: a entrega 7 dividida em 7a (feita), 7b (histórico do manifesto) e 7c (conversas).
- Testes de sincronização: `Dev::pair` monta uma conta com dois aparelhos ligados.

## [v0.9.44] - 2026-12-04

### Em linguagem simples

#### Adicionado

- **Um fuzzer agora vasculha os dados de outras pessoas e do servidor, aprendendo com cada tentativa.** Os testes da v0.9.42 já tentavam milhares de entradas estragadas, mas às cegas, como quem testa mil chaves ao acaso. O novo teste é o serralheiro que encosta o ouvido na fechadura: quando uma entrada faz o código seguir por um caminho novo, ele a guarda e varia a partir dela, entrando cada vez mais fundo. Ele roda nas mensagens do Sync, nos dados cifrados, nas edições assinadas e nos convites e trocas de chave; os PDFs que vêm de fora ainda não entram. Nas primeiras rodadas foram mais de 15 milhões de entradas, sem nenhuma falha.
- **Ele roda sozinho no GitHub:** um minuto por leitor em cada mudança e dez minutos toda segunda de manhã. É ferramenta de quem desenvolve: não entra no app nem muda nada para quem usa.

### Adicionado

- `fuzz/`: workspace próprio do `cargo-fuzz` (libFuzzer, `libfuzzer-sys` 0.4.13, Rust nightly fixado em `fuzz/rust-toolchain.toml`), fora do workspace do app. Quatro alvos em `fuzz/fuzz_targets/`: `quadros_sync` (`ClientMsg` e `ServerMsg` decodificam e recodificam igual; `sealed_key_version`), `blobs_selados` (nenhum abridor de blob aceita bytes forjados; `unpad` devolve um prefixo), `edicoes_assinadas` (`open_signed` nunca devolve `Signed::Edit` de bytes crus; `EditorPass::from_bytes` só com `PASS_LEN`, e nenhum passe lido passa em `verify`) e `json_de_fora` (`ShareEnvelope` forjado não abre, `KeyEpoch` forjada não passa na assinatura do dono, `RecoveryPhrase::parse`).
- `fuzz/semear/`: gera o corpus inicial com um exemplo válido de cada formato, no Rust estável.
- `scripts/seguranca/fuzz.sh [segundos]`: instala o `cargo-fuzz` fixado (`CARGO_FUZZ_VERSION=0.13.2` em `versoes.env`), semeia e roda cada alvo com as checagens de estouro de inteiro ligadas; falha se a lista de alvos vier vazia.
- Job `fuzz` em `.github/workflows/seguranca.yml`: formato e clippy dos alvos, 60 s por alvo em PR e push, 600 s na rodada semanal, entradas que derrubam um alvo como artefato.
- `docs/FUZZING.md`: como rodar, sementes, o que fazer quando um alvo cai.

### Mudado

- `Cargo.toml`: `fuzz` no `exclude` do workspace. `scripts/qualidade.py`: os alvos e o gerador entram na checagem de comentários, duplicação e código morto.
- `docs/PLANO-DE-MATURIDADE.md`: o `cargo-fuzz` aprovado e feito na entrega 5 da fase 10 e no item 3 da fase 14 (faltam o tempo máximo por mensagem e o teto de pedaços dos anexos).

## [v0.9.43] - 2026-12-04

### Em linguagem simples

#### Adicionado

- **Uma tela mostra o que o servidor recebe de cada nota.** No editor, o botão de olho abre "O que o servidor vê desta nota": à esquerda, a nota como você a vê; à direita, o que o servidor do Sync receberia por ela. É como segurar um envelope lacrado ao lado da carta que vai dentro. O envelope não é um desenho: o app assina e cifra uma cópia inteira da nota pelo mesmo caminho de cada edição, mostra os bytes e joga fora; nada é enviado. Dá para ver o que vai em claro (a versão da chave, um número sorteado da peça, o nome do documento no servidor, que é um código, e a conta, que é um pseudônimo) e o que vai lacrado (o texto e sua assinatura). "Cifrar de novo" lacra outra vez e todos os bytes mudam, com o mesmo tamanho.
- **A própria tela confere o envelope.** Três checagens rodam nos bytes de verdade: o envelope abre de volta com a chave da nota, não abre com outra chave e nenhuma palavra da nota aparece em claro no que iria ao servidor. Se alguma falhar, a tela mostra o alarme.
- **A tela avisa quando a IA na nuvem está ligada.** Nesse caso, as tarefas de IA (perguntar, resumir, traduzir) mandam o texto à Anthropic protegido só pelo TLS, como qualquer site seguro, e não por este envelope. A tela diz isso com todas as letras e que se desliga em Pergunte às notas. Com o Sync desligado, ela avisa que nada sai do aparelho.

### Adicionado

- `crates/qn-core/src/playground.rs`: `Workspace::playground(id)` lê a nota, sela o estado inteiro (`note_snapshot`) com `sign_outgoing` e `NoteKey::seal_update`, codifica o `ClientMsg::Push` e devolve `Playground` (texto, documento e conta em hex, `Sealed` com versão, id da peça, nonce, os primeiros `CIPHER_HEAD` = 96 bytes do texto cifrado e seu tamanho, etiqueta e os tamanhos em claro, assinado, blob e quadro, `Checks` e `sync_on`/`cloud_on`). `Held::ReadOnly` para nota compartilhada só para leitura e `Held::AwaitingPass` para editor sem o passe do dono. As conferências (`check_blob`) abrem com a chave, tentam outra chave da mesma versão e procuram no blob até 64 palavras de 4 letras ou mais. Testes em `playground.rs`, `tests/playground.rs` e `the_playground_holds_back_a_note_shared_to_read` (`sync.rs`).
- `qn_sync_proto::to_hex`, usado por `Fixed::to_hex` e pelo playground.
- Comando Tauri `note_playground` e `Backend::playground`.
- `apps/desktop/src/components/PlaygroundDialog.tsx` (com testes), `PlaygroundButton` no editor de documento e no quadro, textos em `i18n/locales/*/playground.json` nos quatro idiomas e estilos `.qn-pg-*`.

### Mudado

- `ShareButton.tsx`: os quatro botões do editor (compartilhar, traduzir, assistente e playground) usam um só `NoteToolButton`; `DocEditor` ganhou `afterFlush`, que grava o texto pendente antes de abrir tradução, assistente ou playground, no lugar da mesma lógica repetida.
- `sync.rs` (testes): `owner_bia_and_note` monta o dono, a Bia e uma nota para quatro testes de compartilhamento que repetiam as mesmas cinco linhas; a duplicação em Rust caiu de 1662 para 1639 linhas e a base de `scripts/qualidade-base.json` acompanhou.
- `docs/PLANO-DE-MATURIDADE.md`: entrega 6 da fase 10 feita. `docs/MODELO-DE-AMEACAS.md`: achado 9 com a mitigação feita.

## [v0.9.42] - 2026-12-04

### Em linguagem simples

#### Mudado

- **Os testes agora tentam milhares de entradas estragadas em tudo o que chega de fora.** Antes, os testes de ataque experimentavam golpes conhecidos, um por um. Agora, cada coisa que o app abre vinda do servidor, do disco ou de outra pessoa (edições, a lista de notas, PDFs, convites, trocas de chave, o cabeçalho do cofre e as mensagens do Sync) passa por milhares de versões alteradas: um bit trocado, um pedaço cortado, bytes a mais. A regra é simples: nenhuma abre e nenhuma derruba o app. É como testar uma fechadura não só com as cinco gazuas que o chaveiro conhece, mas com milhares de chaves quase certas. Quando uma passa, o teste guarda a menor versão dela para rodar sempre.
- **Esses testes já acharam um ponto real, corrigido nesta versão.** Ao conferir uma troca de chave, o app olhava a assinatura do dono e a quem cada envelope pertencia, mas não o conteúdo de cada envelope. Um servidor desonesto podia alterar o envelope de uma pessoa e os outros membros davam a troca por boa; só a própria pessoa recusava, ao tentar abrir. Nenhuma chave falsa entrava, mas agora qualquer mudança é recusada por todos.
- **A CI confere as bibliotecas que o app usa.** A cada mudança e toda segunda-feira, uma checagem nova procura falhas conhecidas nas bibliotecas, bibliotecas abandonadas ou retiradas do ar, licenças que não servem a um app fechado e bibliotecas vindas de fora do registro oficial. Na primeira rodada, a biblioteca de hash `sha2` estava numa versão retirada pelos autores e voltou para a anterior, que está madura. Os avisos que não afetam o app ficaram anotados um por um, com o motivo e quando saem.

### Adicionado

- `crates/qn-crypto/tests/propriedades.rs` (12 testes de propriedade com `proptest`): preenchimento (ida e volta, tamanhos crescentes, no máximo 12% acima de 4 KiB, `unpad` nunca entra em pânico), qualquer mudança num texto selado, em edições, manifesto, conteúdo e pedaços de anexo é pega, bytes arbitrários nunca abrem em nenhum leitor, envelope de compartilhamento, época e cabeçalho do cofre alterados no JSON só valem se voltarem a ser o original, edições assinadas e parâmetros de derivação acima do teto recusados em menos de 1 s. Substitui os três laços aleatórios de `tests/ataques.rs` (`Rng`), agora com redução ao menor caso e `propriedades.proptest-regressions`.
- `crates/qn-sync-proto/tests/propriedades.rs` (9 testes): ida e volta de mensagens do cliente e do servidor com campos arbitrários; quadros alterados ou aleatórios nunca derrubam o decodificador e, se decodificam, voltam a si mesmos; comprimento enorme declarado em poucos bytes (byte string, texto, lista, mapa) recusado sem reservar memória; aninhamento de 100 mil níveis recusado sem estourar a pilha; quadro acima de `MAX_FRAME` recusado antes de ler; `sealed_key_version` e `key_epoch_version` nunca entram em pânico.
- `deny.toml` e `scripts/seguranca/dependencias.sh`: `cargo deny check` (RustSec com `yanked = "deny"`, `unmaintained` e `unsound`; lista de licenças permitidas; só crates.io; curingas proibidos). Exceções com motivo: os nove avisos de `heapless` 0.7 (o Loro, via `postcard`, usa só `Vec` e `String`, que nenhum aviso cita), `atomic-polyfill`, `paste` e `chrono` sem manutenção e sem falha conhecida, e `pin-project-lite` 0.2.18, retirado em 2/12/2026, até a 0.2.19 completar duas semanas em 16/12/2026.
- `.github/workflows/seguranca.yml`: jobs `dependências (cargo deny)` e `propriedades (16x mais casos)`, este com `PROPTEST_CASES=4096`.
- `proptest` 1.12.0 (dev-dependency de `qn-crypto` e `qn-sync-proto`, sem os recursos padrão), para gerar e reduzir entradas; não vai no app.

### Corrigido

- `crates/qn-crypto/src/epoch.rs`: `KeyEpoch::verify` confere a assinatura de cada envelope (`ShareEnvelope::check_signature`, a mesma que `open_share` usa), não só os campos de destino. Teste novo em `a_forged_or_tampered_epoch_is_refused` (chave lacrada, chave efêmera e contexto alterados); com a conferência retirada, ele e `a_changed_key_epoch_is_refused` falham. Achado 16 em `docs/MODELO-DE-AMEACAS.md`.

### Mudado

- `Cargo.toml`: `sha2` de 0.11.2 (retirada pelos autores) para 0.11.1.
- `crates/qn-crypto/tests/ataques.rs`: saem `Rng` e os laços `random_bytes_never_panic_any_parser_or_opener`, `random_bytes_never_open_as_an_older_key` e `signed_plaintexts_fail_closed_under_fuzz`, cobertos por `propriedades.rs`; a parte da marca rebaixada a edição antiga fica em `a_flip_in_the_signed_magic_demotes_the_edit_to_legacy`.
- `docs/PLANO-DE-MATURIDADE.md`: entrega 5 da fase 10 feita, com o motivo de usar só o `cargo deny` (o `cargo audit` lê a mesma base RustSec); o `cargo-fuzz` segue dependendo de aprovação.

## [v0.9.41] - 2026-12-04

### Em linguagem simples

#### Mudado

- **O servidor do Sync deixou de saber o tamanho do que você escreve.** A criptografia já escondia o que cada nota diz, mas não o tamanho: um texto cifrado tinha exatamente o comprimento do conteúdo, e o servidor sabia quanto cada nota e cada edição tinham, ao byte. Agora, antes de cifrar, tudo cresce até um de poucos tamanhos, como envelopes vendidos só em poucos formatos: até 511 bytes, tudo vira 512 (o último byte guarda o marcador do fim), então uma edição de uma letra e um parágrafo curto são iguais por fora; depois, 1, 2 e 4 KiB; acima disso, faixas que crescem no máximo cerca de 12%. Vale para as edições, os estados inteiros das notas, a lista de notas e pastas e os títulos que vão nos convites.
- **O tamanho exato dos PDFs também sumiu.** O último pedaço de cada arquivo passa a ser preenchido: um PDF pequeno vai para uma faixa, e um de vários megabytes mostra só quantos pedaços tem. Antes, o tamanho ao byte bastava para reconhecer um artigo público conhecido.
- **Notas, pastas e anexos novos ganham ids sorteados.** O id antigo levava a hora em que a nota foi criada, e ele vai visível num convite; agora não diz nada. As notas que já existem mantêm o id que têm, que ainda mostra quando foram criadas.
- O documento [docs/METADADOS.md](docs/METADADOS.md) mostra o que o servidor via antes, o que mudou, o que fica à vista e por quê, e quanto isso custa. Um teste novo mede o que o servidor guarda e reprova a CI se algum tamanho escapar do preenchimento.

#### Limites conhecidos

- **Todos os aparelhos e as pessoas com quem você compartilha precisam atualizar juntos.** O que a v0.9.41 sela não abre na v0.9.40 nem antes. O que já está no servidor continua abrindo na versão nova, mas guarda o tamanho antigo até ser regravado: o preenchimento vale para o que for gravado a partir da v0.9.41. Um conteúdo que já ocupa o limite inteiro de tamanho vai sem preenchimento, como antes.
- Ficam à vista, de propósito: a hora de cada edição (mandar em lotes atrasaria a edição a dois em tempo real), quantas notas e quantos anexos a conta tem, quem compartilha com quem, o número de pedaços de um anexo e os campos que o convite ainda leva em claro, que passam para dentro da parte cifrada na entrega 8.
- O preenchimento gasta espaço: até 512 bytes por edição pequena, no máximo cerca de 12% nas notas grandes, e até 1 MiB a mais por PDF de vários pedaços, no servidor e no aparelho.

### Adicionado

- `crates/qn-crypto/src/pad.rs`: `padded_len` (piso de 512 bytes, potência de dois até 4 KiB, Padmé acima), `pad`, `pad_to`, `unpad` (formato ISO/IEC 7816-4, `0x80` e zeros), `seal_padded` e `open_padded`, que tenta os dados associados novos e cai nos antigos.
- `crates/qn-crypto/src/asset.rs`: `ASSET_PIECE_MAX` (um pedaço inteiro mais o marcador); o último pedaço é preenchido com `pad_to`, e `open_file` decide pela forma do pedaço 0 se o arquivo é preenchido.
- `crates/qn-sync-client/tests/metadados.rs`: oito notas de 0 a 20 mil caracteres e três PDFs sincronizados num servidor de verdade; confere que todo texto guardado tem tamanho de faixa, que as quatro notas curtas e os dois PDFs vizinhos são iguais por fora, que o PDF grande termina num pedaço inteiro, que os ids são UUIDv4 e a contagem de documentos.
- `docs/METADADOS.md`: medição, decisões, o que fica à vista e o custo.

### Mudado

- `crates/qn-crypto/src/sync.rs`: `NoteKey::seal_update`/`open_update` e `ManifestKey::seal`/`open` com preenchimento sob `sync/update/padded` e `sync/manifest/padded`, abrindo também os antigos (`sync/update`, `sync/manifest`); `sync_ceiling` impede que o preenchimento passe um texto do limite de 8 MiB (edição) ou 16 MiB (estado inteiro) que ele respeitava.
- `crates/qn-crypto/src/note.rs`: `NoteKey::encrypt`/`decrypt` sob `note/content/padded`, com `note/content` na leitura.
- `crates/qn-core/src/lib.rs`: `new_id` gera UUIDv4; `Cargo.toml` troca a feature `v7` do `uuid` por `v4`.
- `crates/qn-core/src/attachment.rs`: `MAX_SEALED_PIECE` acompanha `ASSET_PIECE_MAX`.
- `docs/MODELO-DE-AMEACAS.md`: achado 6 tratado; `docs/PLANO-DE-MATURIDADE.md`: entrega 4 da fase 10 feita.
- Revisão do CodeRabbit no PR 74: `seal_padded` recebe também os dados associados antigos e sela sem preenchimento o conteúdo que não deixa lugar para o marcador (`plain.len() >= ceiling`), então um texto no limite exato de 8 MiB continua sendo aceito; `sync_ceiling` passa a usar `len + BLOB_OVERHEAD <= MAX_UPDATE` (teste da fronteira exata, abrindo cada texto); o texto preenchido fica em `Zeroizing` em `seal_padded` e no último pedaço dos anexos; os testes de compatibilidade abrem textos de referência gravados pela versão anterior (`sealed_before_padding`, `META_BEFORE_PADDING`, `SMALL_BEFORE_PADDING`, `EMPTY_BEFORE_PADDING`), em vez de recriar a forma antiga com o código novo; `tests/metadados.rs` espera a fila de pedaços esvaziar, confere o formato de cada documento pelo tipo (anexo ou nota) e calcula as faixas com uma fórmula própria, independente de `padded_len`.

## [v0.9.40] - 2026-12-04

### Em linguagem simples

#### Mudado

- **Toda função antiga agora tem um comentário que diz o que ela faz.** Nada muda no app para quem usa: as telas, a sincronização, os arquivos gravados e o que vai pela rede são os mesmos, porque só entraram comentários. Faltava explicação em 584 funções antigas, espalhadas pelo app (os comandos que as janelas chamam, a sincronização, as chaves, a voz, a busca por sentido, o "Pergunte às notas"), pelas janelas, pelo banco local, pelas referências bibliográficas e pelo servidor de sincronização. Cada uma ganhou de uma a três linhas em palavras simples: o que devolve, quando falha e o porquê do que não é óbvio, escritas depois de ler a função. Seis comentários que tinham ficado soltos, longe da função ou do tipo que explicam, voltaram para o lugar certo. Quem for mexer no código acha a explicação logo acima de cada função, e a linha de base caiu de 584 para 0: daqui em diante nenhuma função fica sem comentário.

### Mudado

- `apps/desktop/src-tauri/src`: comentários em 236 funções, entre elas os 98 comandos de `lib.rs` e as de `backend.rs` (46), `ask.rs` (28), `sync.rs` (25), `voice.rs` (14), `semantic.rs` (10), `cover.rs`, `keys.rs`, `mic.rs`, `main.rs` e `msg.rs`.
- `apps/desktop/src` e `apps/desktop/scripts`: comentários JSDoc em 121 funções (editor, `i18n/index.ts`, `lib/`, telas, janelas, quadros, prévia, `ui/` e os scripts `.mjs`). Em `lib/folderStyle.ts`, `screens/Workspace.tsx`, `components/PasswordFields.tsx` e `lib/types.ts`, seis comentários soltos foram para cima da função ou da interface que descrevem (`folderColor`, `withoutNote`, `NewPasswordField`, `ImportReport`, `DiagramOutcome`, `ToolOutcome`).
- `crates/`: comentários `///` em `qn-ask` (48), `qn-cite` (45), `qn-store` (39), `qn-sync-server` (37), `qn-voice` (18), `qn-semantic` (12), `qn-sync-proto` (9), `qn-sync-client` (9) e `qn-engine-client` (7).
- Só comentários: nenhuma linha de código mudou, e `cargo fmt`, `cargo clippy`, `pnpm typecheck` e `pnpm lint` passam como antes.
- `scripts/qualidade-base.json`: funções sem comentário de 584 para 0; a duplicação em Rust cai de 1.671 para 1.668 linhas, porque os comentários separam alguns blocos parecidos.

## [v0.9.39] - 2026-12-04

### Em linguagem simples

#### Mudado

- **O resto do código repetido em Rust saiu.** Nada muda no app para quem usa: as telas, a sincronização, os arquivos gravados e o que vai pela rede são os mesmos. Trechos copiados no servidor de sincronização (a checagem de conta encerrada, a conferência das assinaturas de remover um aparelho e de encerrar a conta, as recusas de uma edição selada com a chave errada, a lista de quem ouve cada conta), no cliente de sincronização, nas referências bibliográficas (a data e as partes de teste dos PDFs), no banco local, nos quadros e nas preparações repetidas dos testes agora vivem num lugar só, com nome e explicação. Os testes de sincronização e do núcleo ganharam um módulo comum com o aparelho de teste, o cofre de teste e o PDF de teste. Quando um desses trechos precisar mudar, muda uma vez. A duplicação contada em Rust caiu de 2.827 para 1.671 linhas, e a linha de base travou o novo número.

#### Limites conhecidos

- Algumas repetições ficam de propósito: os modelos locais de "Pergunte às notas", da busca por sentido e da voz (estão em pacotes diferentes, e juntá-los pediria um pacote novo), os construtores de PDF de teste copiados entre pacotes, o começo das escritas no Postgres (trava os contadores, abre a transação e confere a vez; juntar pediria passar a transação por fechamentos), o laço que repassa o tráfego nos testes de sincronização (um segura o tráfego, o outro grava), as mensagens de erro das janelas de quadro e de Mermaid (parecem iguais, mas são listas diferentes) e passos curtos repetidos dentro de um mesmo teste, que fica mais claro lido inteiro.

### Mudado

- `crates/qn-sync-server/src`: `hub.rs` ganha `on_channel`, que acha ou cria o canal de uma conta e age nele (`subscribe_inbox`, `subscribe_account`, `inbox`, `account`); `repo.rs` passa a ter o único `now()`, que `pg.rs` importa; `pg.rs` ganha `account_closed`, a checagem de conta encerrada dentro da transação, em `create_doc`, `push_envelope` e na concessão de acesso, na mesma ordem; `conn.rs` ganha `account_signed` (assinatura conferida com a chave da identidade guardada, em `RevokeDevice` e `CloseAccount`, com os mesmos erros e o mesmo `Fatal` sem identidade), `send_stale` e `refuse_unannounced` (soltam a vez da nota e respondem, nos dois caminhos de envio de edição).
- `crates/qn-sync-client/src/lib.rs`: `poll_and_send` junta os dois ramos do laço (o "logo" e o relógio de varredura) que liam o cofre e mandavam o que havia.
- `crates/qn-sync-client/tests/common/mod.rs` (novo): `TestHost`, `Dev` (criar, ligar com a frase, ligar e parar o cliente, esperar com `until`, `write`, `reads`, `sent`, `invited`, `code`), `header_blob` e `pdf_with_content`, usados por `e2e.rs` e `nada_em_claro.rs`. Em `e2e.rs`: `online`, `two_devices_then_one_offline`, `share_editor_and_reader`, `when_ready`, `holds_pdf` e métodos de `Dev` (`delivered`, `devices`, `learns_account_closed`, `nothing_left_to_bring`, `new_note`, `posted_note`, `folder_names`); `change_keys` passa a servir a todas as trocas de chave.
- `crates/qn-core/tests/common/mod.rs` (novo): `FAST`, `PW`, `fresh`, `note` e `pdf`, usados por `ask.rs`, `cover.rs`, `disco_cofre.rs`, `pdf_search.rs`, `semantic.rs`, `summary.rs` e `workspace.rs`. O `pdf` foi reescrito e conferido byte a byte com o antigo.
- `crates/qn-core/src/sync.rs` (testes): `invite`, `one_edit_acked` (46 usos) e `share_as_editor`.
- `crates/qn-cite`: `Reference::issued_literal` (em `bibtex.rs` e `ris.rs`); `csl::date_value` (antes `issued_value`) também escreve o `accessed` do BibTeX; nos testes de `pdf.rs`, `icc`, `unit_form`, `saved_with_catalog` e `saved_in_object_streams`; em `registry.rs`, `titles_read_as`.
- `crates/qn-sync-server/tests/server.rs`: `Client::grant` (22 usos), `Client::revoke` (7) e `Client::subscribe_with`, que serve a `subscribe` e `subscribe_full`.
- `crates/qn-store/src/lib.rs`: `update_row`, `piece_row` e `Store::ids`.
- `crates/qn-canvas`: nos testes, `crosses` (`mermaid.rs`) usa `segment_hits` e `arrow_to_box_at` (`actions.rs`) desenha a seta de teste.
- `apps/desktop/src-tauri/tests/common/mod.rs`: `pdf_of` e `pages_pdf`, conferidos byte a byte com os antigos, usados por `reference.rs`, `summary.rs` e `semantic.rs`.
- `scripts/qualidade-base.json`: duplicação em Rust de 2.827 para 1.671 linhas; funções sem comentário de 587 para 584.

## [v0.9.38] - 2026-12-04

### Em linguagem simples

#### Mudado

- **As janelas do app perderam o código repetido.** Nada muda no app para quem usa: as telas, os textos e os botões são os mesmos. Trechos copiados entre as janelas que entregam um trabalho ao modelo (traduzir, desenhar um diagrama, arrumar um quadro, as ferramentas de texto, preencher a ficha e resumir um estudo) agora vivem num lugar só: o número do trabalho em andamento, o "Parar" que alcança só esse trabalho, o aviso de que o modelo está carregando e a barra de progresso. O mesmo vale para a leitura do estado dos modelos que se atualiza a cada segundo (em "Pergunte às notas" e em "Voz"), para a moldura e a barra de download de cada modelo, para as telas de recuperar o cofre e de ligar outro computador e para as preparações repetidas dos testes. Quando um desses trechos precisar mudar, muda uma vez. A duplicação contada no app caiu de 938 para 297 linhas em TSX e de 11 para 0 em TypeScript, e a linha de base travou os novos números.

#### Limites conhecidos

- Algumas repetições ficam de propósito: passos curtos repetidos dentro de um mesmo arquivo de teste (cada teste fica mais claro lido inteiro), a leitura do estado da busca por sentido (ela não descarta uma resposta atrasada como as outras, e juntá-las mudaria o que aparece), as listas de estados de janelas parecidas e o topo das linhas de modelo de "Pergunte às notas" e de "Voz", que mostram campos diferentes.

### Mudado

- `apps/desktop/src/lib/modelJob.ts`: `useModelJob` guarda o número do trabalho do modelo em andamento, o "Parar" (`stop`) que alcança só ele e a parada do trabalho que ainda roda quando a janela sai da tela; `isCancelled` reconhece o `question_cancelled`; `useAskEvents` ouve os eventos "carregando" e "pronto" e passa os outros adiante; `useModelDialog` junta o estado de uma janela de um trabalho por vez (estado do modelo lido a cada abertura, `running`, `loading`, `error`, número da abertura) e `run`, que só mostra o que volta se a janela ainda está na mesma abertura, não foi parada (salvo `keepAfterStop`, usado na tradução, que nunca leu a marca de parada) e `still` vale (o trancamento do cofre em "Organizar"). Substituem os blocos copiados de `ArrangeDialog`, `DiagramDialog`, `ToolsDialog` e `TranslateDialog`; `ReferencePanel`, `SummaryPanel` e `AskDialog` usam as partes menores.
- `apps/desktop/src/lib/polledStatus.ts`: `usePolledStatus` lê um estado a cada segundo com a janela aberta, guarda só a leitura mais nova e roda os botões (`act`); usado por `AskDialog` e `VoiceDialog`.
- `apps/desktop/src/lib/alive.ts`: `useAlive` (antes local em `Attachments.tsx`) diz se o componente ainda está na tela; usado também por `CloudPanel`, `GrobidPanel`, `MemoryPanel`, `RelinkDialog` e `RotateKeysDialog`.
- `apps/desktop/src/components/JobProgress.tsx` (a barra e a linha de um trabalho do modelo) e `components/modelRows.tsx` (`ModelFrame` e `DownloadProgress` das linhas de modelo).
- `screens/Vault.tsx`: `usePhraseForm` junta as palavras, a senha nova e o envio de `Recover` e `LinkDevice`. `canvas/CanvasEditor.tsx`: `readerOutcome` lê a contagem ou a queixa do leitor do quadro em `insertMermaid` e `applyActions`. `components/CoverDialog.tsx`: `changeGallery` serve a `save` e `remove`.
- Testes: `src/test/askStatus.ts` (estado pronto do modelo), `src/test/app.ts` (`fakeApi` e `off`), `onlineEvent` e `openContacts` em `Sync.test.tsx`, e `ui/tokens.test.ts` passa a usar o `contrast` de `lib/folderStyle.ts`.
- `scripts/qualidade-base.json`: duplicação em TSX de 938 para 297 linhas e em TypeScript de 11 para 0; funções sem comentário de 588 para 587.

## [v0.9.37] - 2026-12-04

### Em linguagem simples

#### Mudado

- **O app e a parte que conversa com o modelo perderam o código repetido.** Nada muda no app para quem usa. Trechos copiados em várias tarefas do modelo (traduzir, desenhar um diagrama, arrumar um quadro, as ferramentas de texto, ler a referência de um PDF e resumir um estudo) agora vivem num lugar só: a fila que deixa uma tarefa por vez usar o modelo, a checagem de que o cofre não foi trancado no meio e a leitura da resposta com limite de tamanho. O mesmo vale para a busca do cabeçalho do cofre ao ligar outro computador e para as preparações repetidas dos testes. Quando um desses trechos precisar mudar, muda uma vez. A duplicação contada em Rust caiu de 4.035 para 2.827 linhas, e a linha de base travou o novo número.

#### Limites conhecidos

- Algumas repetições ficam de propósito: os modelos de teste e os construtores de PDF de teste copiados entre pacotes diferentes (juntar pediria um pacote novo só para testes), a ordenação dos melhores resultados de busca no núcleo (cada uma desempata de um jeito, e juntá-las mudaria a ordem do que aparece) e um modelo de teste que responde e falha de forma diferente dos outros.

### Mudado

- `apps/desktop/src-tauri/src/ask.rs`: `Backend::admit_job` admite uma tarefa do modelo que a janela pode parar (sob o lock do cofre, recusando com `question_cancelled` um pedido já parado e com `busy` se outra tarefa usa o modelo) e `Backend::release_job` solta o modelo e devolve o estado ainda preso, para o quadro checar trancamento e parada na mesma trava, como antes. Substituem os blocos copiados de `note_translate_as`, `note_diagram_as`, `board_arrange_as`, `note_tool_as`, `reference_read_as` e `summary_make_as`. A pergunta (`ask_in`) continua à parte, porque não tem parada antes de começar nem volta o trabalho a `Answering`. `Backend::in_session` lê o cofre só se a sessão da tarefa ainda vale (`vault_was_locked`), e `Backend::still_wanted` recusa a resposta depois de um trancamento ou de uma parada, na mesma ordem de antes. `record_and_pdf`, `reference_of` e `first_pdf` juntam as checagens de nota na lixeira, nota só de leitura, nota sem ficha e nota sem PDF.
- `apps/desktop/src-tauri/src/sync.rs`: `linked_header_blob` busca no servidor o cabeçalho deixado para a frase de recuperação, usado por `link_device` e por `relink_device` (`keys.rs`).
- `crates/qn-ask/src/llm.rs`: `capped_reply` pede a resposta longa e para o modelo assim que o texto passa do limite, em `diagram`, `board`, `tools`, `metadata` e `summary`; cada um continua decidindo o que fazer com uma resposta cortada. A macro `long_reply_is_whole!` escreve o `complete_long` dos modelos de teste que não usam orçamento próprio.
- Testes: `crates/qn-ask/src/test_support.rs` (modelo `Replies` de `board`, `diagram` e `tools`), `apps/desktop/src-tauri/tests/common/mod.rs` (cofre de teste e modelos feitos de uma função: `never`, `held`, `replies`, `waiting`) e ajudantes em `tests/sync.rs` (`Pc::has`, `Pc::the_invite`, `ana_and_bia`, `both_online`).
- `scripts/qualidade-base.json`: duplicação em Rust de 4.035 para 2.827 linhas.

## [v0.9.36] - 2026-12-04

### Em linguagem simples

#### Mudado

- **O núcleo das notas perdeu o código repetido.** Nada muda no app para quem usa. Trechos que apareciam copiados em dois ou mais lugares do núcleo (abrir o cofre com a senha, trocar as chaves, anexar um PDF, mandar os pedaços dos arquivos para o servidor, selar de novo um compartilhamento) agora vivem num lugar só, com um nome e uma explicação. Quando um deles precisar mudar, muda uma vez. A duplicação contada em Rust caiu de 4.741 para 4.035 linhas, e a linha de base travou o novo número.

#### Limites conhecidos

- No código do app em si sobrou uma repetição de 7 linhas, de propósito: as duas assinaturas de membros de uma nota parecem iguais, mas assinam registros diferentes, e juntá-las misturaria o que cada uma garante.
- Nos testes, só as preparações mais repetidas viraram ajudantes. O resto da repetição dos testes fica para depois, porque cada teste lido sozinho, do começo ao fim, também vale.

### Mudado

- `crates/qn-core/src/guard.rs`: `guard::counted` e `guard::guess` contam uma tentativa errada de senha ou frase (só `CryptoError::Decrypt` conta e vira o erro pedido; outro erro passa sem contar) e `guess` limpa a contagem num acerto. Substituem os `match` copiados em `Workspace::unlock`, `change_password`, `rotate_recovery` (`workspace.rs`), `begin_master_rotation`, `confirm_master_rotation` (`rotation.rs`) e na entrada de outro dispositivo nas chaves novas (`sync/carry.rs`), que usa `counted` para a senha e `guess` para a frase, para a contagem só limpar com as duas certas, como antes. `Workspace::recover` ficou como estava (a frase pode abrir o cabeçalho novo de uma troca pela metade).
- `crates/qn-core/src/rotation.rs`: `Workspace::rename_copy_in` fecha o banco, troca a cópia pelo original e, se a troca falhar, roda o desfazer recebido e reabre o original (ou tranca o cofre). Usada por `swap_in` e por `sync/carry.rs`, que passa como desfazer apagar o cabeçalho novo e a cópia, na mesma ordem de antes.
- `crates/qn-core/src/attachment.rs`: `require_attachable` (nota de documento, fora da lixeira, que o cofre pode mudar, nessa ordem) em `attach_pdf` e `attach_carried`; `read_unless_kept` (o mesmo arquivo já guardado, depois os dados do PDF e o mesmo artigo pelo DOI) em `add_pdf` e `attach_pdf`.
- `crates/qn-core/src/sync.rs`: `push_piece` manda um pedaço de arquivo, para os anexos e para as cópias listadas (o leitor do pedaço entra como parâmetro); `seal_share_again` sela de novo um compartilhamento com papel, versão da chave e nonce novos, em `grant_ready` e `reseal_envelopes`; `outbox_epochs` lista as épocas de chave na fila, em `restart_on_new_server`, `rotations_owed`, `signing_owed` e `role_rekeys_owed`. `queued_key_changes` continua à parte, porque deixa de fora as épocas reaproveitadas.
- `crates/qn-core/src/workspace.rs`: `load_doc` (usado por `doc` e `peek_doc`) e `folder_row` (as duas passadas de pastas de `project_manifest`).
- Testes: `note_and_person` em `sync/members.rs` (21 testes) e `edit_acked_and_someone` e `granted` em `sync.rs` (16 e 29 usos).
- `scripts/qualidade-base.json`: duplicação em Rust de 4.741 para 4.035 linhas.

## [v0.9.35] - 2026-12-04

### Em linguagem simples

#### Mudado

- **Saiu o código que ninguém usava.** Nada muda no app para quem usa. Uma faxina tirou 13 funções antigas que nada chamava, 4 pedidos do app ao núcleo que a tela já não fazia (mover pasta, trocar o texto inteiro de uma nota e pôr ou tirar uma forma do quadro uma por uma; a tela usa hoje os caminhos que mandam as mudanças juntas) e os 4 atalhos do app que levavam a eles. São 180 linhas a menos para ler e manter.
- **E agora isso é vigiado.** A checagem automática ganhou uma regra nova: reprova quando aparece uma função pública do Rust que ninguém chama, um atalho do app sem uso ou um pedido ao núcleo que a tela nunca faz. Quando algo fica parado de propósito (um recurso a caminho), entra numa lista com o motivo escrito. A lista começa vazia.

#### Limites conhecidos

- A regra procura o nome da função no resto do código. Uma função que só os testes usam conta como usada, porque muitas delas são ganchos que os testes precisam (para trocar o modelo de IA por um falso, por exemplo).
- Os mesmos princípios vão ser aplicados aos outros repositórios, um de cada vez.

### Removido

- Funções sem chamada: `Ask::ask_stop` (`src-tauri/src/ask.rs`), `Store::note_chunk_vectors` e `Store::add_member` (`qn-store`; os testes usam `add_member_with_role(.., "editor")`, o caminho do app), `force_revoke` de `PgRepo` e de `MemRepo` (`qn-sync-server`), `Workspace::add_chat_message` (os testes usam `add_chat_messages`, como o app; `start_chat` virou só de teste), `Workspace::compact_manifest_remote` (o app usa `compact_note`), `Editor::clear_selection` (`qn-canvas`; os testes chamam `selection.clear()`), `audio::to_pcm` (`qn-voice`; o `decode.rs` já faz a mistura e a reamostragem), `prompt::user_message` (`qn-ask`; os testes usam `user_message_with` sem contexto) e `Call::positional` no motor (`engine/qd-engine/src/ast.rs`).
- Comandos Tauri que o frontend não chamava, do `generate_handler!` e da função: `folder_move`, `note_set_text`, `canvas_put` e `canvas_remove`, com os métodos `Backend::move_folder` e `Backend::canvas_remove` (o teste usa `canvas_apply`). Do `api.ts`, as chaves `moveFolder`, `setNoteText`, `canvasPut` e `canvasRemove`.
- Ficaram de propósito: `Backend::set_note_text` e `Backend::canvas_put` (dão o texto ou a forma inicial nos testes do app), `Workspace::move_folder` (a regra contra ciclos, testada, para quando a barra lateral arrastar pastas), `Workspace::import_update` e a API `gravar`/`ler`/`apagar`/`quantos` do `qn-disco` (a fase 11 vai usá-la). Ficaram também os ganchos de teste já explicados no código (`use_llm`, `use_embedder`, `use_transcriber` e os outros `use_*`, `load_generation`, `voice_generation`, os `*_for_tests` do Postgres e as sondas do `Store`).

### Adicionado

- `scripts/qualidade.py mortas`, com 21 testes novos em `scripts/qualidade_test.py`. Reprova (1) uma função `pub` do Rust em `crates/` ou `apps/desktop/src-tauri` cujo nome não aparece em nenhum outro lugar fora da definição e de comentários (linhas inteiras, fim de linha depois de `//` e blocos `/* */`, mesmo os que atravessam linhas e, no Rust, os aninhados; `//` e `/*` dentro de aspas, mesmo num texto que atravessa linhas, são texto) (o frontend conta, porque chama pelo nome o que o `#[wasm_bindgen]` exporta; testes contam); (2) uma chave do objeto `api` de `apps/desktop/src/lib/api.ts` sem uso nos arquivos do app fora os testes; (3) um comando do `generate_handler!` que nenhum arquivo de `apps/desktop/src` chama pelo nome entre aspas. Exceções vão em `mortas_permitidas` de `scripts/qualidade-base.json`, cada uma com o motivo; item sem motivo ou que voltou a ter uso também reprova. Roda na etapa "Qualidade" do `scripts/check.sh`.
- `scripts/qualidade-base.json`: `funcoes_sem_comentario` de 597 para 588 e duplicação em Rust de 4.747 para 4.741 linhas.

## [v0.9.34] - 2026-12-04

### Em linguagem simples

#### Mudado

- **O editor de quadros ganhou comentários.** Nada muda no app para quem usa. É a terceira parte da faxina: as 177 funções sem explicação do editor de quadros (o que guarda as formas, desenha, responde ao mouse e ao teclado, desfaz e refaz, transforma diagramas Mermaid em formas e conversa com a página) agora dizem, logo acima, o que fazem. As funções antigas sem comentário caíram de 774 para 597, e a linha de base travou o novo número.

#### Limites conhecidos

- Faltam 597 funções antigas: o app e o restante, nas próximas partes.

### Mudado

- Comentários de documentação (`///`) acima das 177 funções sem comentário de `crates/qn-canvas`: `editor.rs` (69), `web.rs` (42), `mermaid.rs` (21), `model.rs` (19) e `actions.rs`, `geom.rs`, `zindex.rs` e `render.rs` (27 juntos). Nenhuma linha de código mudou.
- `scripts/qualidade-base.json`: `funcoes_sem_comentario` de 774 para 597.

## [v0.9.33] - 2026-12-04

### Em linguagem simples

#### Mudado

- **O núcleo das notas ganhou comentários.** Nada muda no app para quem usa. É a segunda parte da faxina: as 161 funções sem explicação do núcleo (o que abre o cofre, guarda e lista as notas, mantém a lista que vai para os outros aparelhos, sincroniza, compartilha e monta as capas) agora dizem, logo acima, o que fazem. As funções antigas sem comentário caíram de 935 para 774, e a linha de base travou o novo número.

#### Limites conhecidos

- Faltam 774 funções antigas: o editor de quadros, o app e o restante, nas próximas partes.

### Mudado

- Comentários de documentação (`///`) acima das 161 funções sem comentário de `crates/qn-core`: `workspace.rs` (37), `sync.rs` (39), `manifest.rs` (23), `cover.rs` (12), `doc.rs` (8), `sync/members.rs` (7), `sync/handover.rs` (5), `guard.rs` e `memory.rs` (4 cada), `medida.rs` e `summary.rs` (3 cada) e as demais. Nenhuma linha de código mudou.
- `scripts/qualidade-base.json`: `funcoes_sem_comentario` de 935 para 774.

## [v0.9.32] - 2026-12-04

### Em linguagem simples

#### Mudado

- **As funções antigas da criptografia e do disco cifrado ganharam comentários.** Nada muda no app para quem usa. É a primeira parte da faxina prometida na v0.9.31: as 105 funções sem explicação das duas partes mais sensíveis do código (a que cifra notas, chaves e o cofre, e a que guarda cópias temporárias cifradas no disco) agora dizem, logo acima, o que fazem e por quê. Quem mexer nelas depois, pessoa ou agente, entende antes de mudar. As funções antigas sem comentário caíram de 1.040 para 935, e a linha de base travou o novo número.

#### Limites conhecidos

- Faltam 935 funções antigas, que entram nas próximas partes: o núcleo das notas, o editor de quadros, o app e o restante.

### Mudado

- Comentários de documentação (`///`) acima das 78 funções sem comentário de `crates/qn-crypto` (`asset.rs`, `b64.rs`, `epoch.rs`, `handover.rs`, `identity.rs`, `keys.rs`, `members.rs`, `note.rs`, `share.rs`, `signed.rs`, `sync.rs`, `vault.rs`) e das 27 de `crates/qn-disco/src/lib.rs` (as funções de AAD e leitura do formato, `limpar_com` e as duas versões do módulo `at`, Unix e as demais). Os comentários dizem o que cada AAD amarra e por quê, o que cada verificação recusa e o que cada auxiliar de arquivo segue ou não segue. Nenhuma linha de código mudou.
- `scripts/qualidade-base.json`: `funcoes_sem_comentario` de 1.040 para 935.

## [v0.9.31] - 2026-12-04

### Em linguagem simples

#### Novidade

- **O código passou a ser vigiado contra repetição, desperdício e falta de explicação.** Nada muda no app para quem usa. A cada mudança, a checagem automática agora também procura código repetido (o mesmo trecho em dois lugares), código redundante ou ineficiente (cópias desnecessárias, voltas que não fazem nada, partes que ninguém usa) e funções novas sem um comentário dizendo o que fazem. Código assim funciona hoje, mas com o tempo vira um "monstro" difícil de manter; pegar cedo sai mais barato.
- **Como funciona a vigilância.** O que já existe ganhou uma linha de base: hoje há 5.696 linhas repetidas e 1.040 funções antigas sem comentário. Esses números só podem cair: uma mudança que aumente qualquer um deles reprova, e quem tira repetição ou comenta funções antigas trava o ganho. Código novo é mais exigente: copiar um trecho que já existe ou criar uma função sem comentário reprova na hora, mesmo que o total continue abaixo da linha de base.
- **Uma primeira faxina.** Para as regras novas passarem, cerca de 330 pontos do código foram ajustados sem mudar o que o app faz: cópias de dados que não precisavam existir, desvios repetidos, textos montados de um jeito mais lento, 31 itens exportados que ninguém usava de fora e duas dependências que nada usava (uma em Rust e uma no app).

#### Limites conhecidos

- As 1.040 funções antigas sem comentário vão ganhar os comentários aos poucos, em mudanças próprias, parte por parte do código, para cada uma ser revisada com calma.
- As 5.696 linhas repetidas de hoje (a maior parte em testes) também saem aos poucos. A regra garante que não aumentam.
- A checagem de comentários olha funções. Uma regra difícil de entender no meio de uma função ainda depende de quem revisa.

### Adicionado

- `scripts/qualidade.py`, com testes em `scripts/qualidade_test.py`, e a linha de base em `scripts/qualidade-base.json`. `duplicacao` roda o jscpd 5.4.3 (Rust, TypeScript, TSX e JavaScript em `crates/`, `apps/desktop/src`, `apps/desktop/src-tauri/src`, `apps/desktop/src-tauri/tests` e `apps/desktop/scripts`, mínimos de 5 linhas e 50 símbolos) e reprova se as linhas duplicadas de uma linguagem passarem da base ou se um lado de um trecho repetido for todo feito de linhas que a mudança acrescentou. `comentarios` reprova se o total de funções sem comentário acima passar da base ou se uma função nova (ou cuja assinatura mudou) não tiver comentário; ficam de fora testes (`#[test]`, `#[tokio::test]`, `#[cfg(test)]`, `mod tests`, pastas `tests/` e arquivos `.test.ts(x)`), métodos de `impl Trait for Tipo` e, no TypeScript, o que fica dentro de outra função. Os dois aceitam `--atualizar` para regravar a base. "Mudança" é a diferença para `QN_BASE` (na CI, `HEAD^1` do commit de merge do PR, ou o commit antes do push em `main`) ou, localmente, para o ponto em que o ramo saiu de `origin/main`, com a árvore de trabalho e os arquivos novos fora do git.
- `knip.jsonc` (knip 6.51.1): arquivos, exports e dependências do TypeScript que ninguém usa. Cada exceção diz por que o knip não vê o uso (fontes pelo `@import` do CSS, pacotes de ícones lidos pelo `scripts/folder-icons.mjs`, o jscpd chamado pelo script Python).
- `apps/desktop/.oxlintrc.json` (oxlint 1.96.0): regras de código redundante e ineficiente no frontend (`no-useless-*`, `no-lonely-if`, `no-else-return`, `no-duplicate-imports`, `prefer-set-has`, `no-accumulating-spread`, `jsx-no-useless-fragment`, `jsx-no-constructed-context-values`, as regras dos hooks do React e outras). Roda no `pnpm lint` do app, depois do `i18n-check`.
- `[workspace.lints.clippy]` no `Cargo.toml`: 27 lints de redundância e eficiência (`match_same_arms`, `branches_sharing_code`, `redundant_clone`, `implicit_clone`, `assigning_clones`, `or_fun_call`, `format_push_string`, `needless_collect`, `unnecessary_wraps`, `trivially_copy_pass_by_ref`, `large_types_passed_by_value` e outros), que o portão roda com `-D warnings`. Valem para todas as crates do workspace proprietário; o motor (`engine/`) tem portão próprio.
- `scripts/check.sh` ganha a etapa "Qualidade" (knip, cargo-machete 0.10.1, os testes e os dois portões de `qualidade.py`), depois do frontend. Na CI, o job `gate` passa a clonar o histórico inteiro (`fetch-depth: 0`), define `QN_BASE` e instala o cargo-machete na versão fixa.

### Mudado

- Correções do que as regras novas acharam, sem mudar comportamento: `clone_from`/`clone_into` no lugar de atribuir um clone, `unwrap_or_else`/`or_else` no lugar de calcular o valor padrão sempre, `write!`/`writeln!` no lugar de `push_str(&format!(..))`, braços de `match` iguais juntados, clones redundantes tirados, funções que não usavam `self` viraram associadas (`Scan::shape`, `Scan::link` em `qn-canvas/src/mermaid.rs`, `verify_model` em `src-tauri/src/ask.rs`), `hardening_warnings` recebe `Hardening` por valor. Onde a regra não cabe há `#[allow]` com o motivo (o `serialize_with` do serde em `qn-core/src/summary.rs`; o `serde_bytes` que `qn-sync-client` não declara; o `collect` de `qn-store/tests/primeira_abertura.rs`, que abre todas as threads antes do primeiro `join`: tirá-lo, como o `needless_collect` sugere, faz a primeira thread esperar para sempre na barreira, e a checagem local travou assim antes da correção).
- Frontend: `else` depois de `return` tirado, imports de tipo juntados, `FILLED` em `StylePanel` virou `ReadonlySet`, o efeito do `Popover` guarda o elemento antes da limpeza, e os efeitos que de propósito não seguem todas as dependências dizem por quê ao lado da lista (`oxlint-disable-next-line react-hooks/exhaustive-deps -- motivo`).
- Exports sem uso de fora viraram locais (31, de `MAX_REQUEST` a `STATIC_TOKENS`), e saíram o `fmt()` solto de `src/i18n/index.ts` (o `useT()` já entrega `fmt`), `MIN_PASSWORD` (a regra de tamanho vive no Rust, `MIN_PASSWORD_CHARS`), a dependência `serde` de `qn-semantic` e `@lezer/markdown` do app.

## [v0.9.30] - 2026-12-04

### Em linguagem simples

#### Novidade

- **Agora dá para trocar a chave mestra pelo app.** Um botão novo na barra lateral, "Trocar a chave mestra", guia a troca em três passos: você confirma a senha, anota as 24 palavras novas e as digita de volta. Só no último passo algo muda; cancelar antes deixa as palavras antigas valendo. Serve para quando as palavras antigas podem ter vazado: as chaves novas não saem delas, e o app pede ao servidor de sincronização que encerre a conta antiga quando este aparelho consegue falar com ele. Até o servidor confirmar, a conta antiga continua lá; se a conexão cair antes, o app pede de novo na próxima. Um aparelho que ainda não entrou nas chaves novas e uma cópia do cofre feita antes da troca continuam abrindo com as palavras antigas, e o que alguém já viu ou copiou antes da troca não volta a ficar protegido.
- **Os outros aparelhos voltam com as palavras novas e trazem o que só eles tinham.** Um computador que estava desligado durante a troca encontra a conta antiga encerrada. Ele mostra "Conta encerrada" e abre sozinho uma janela pedindo as 24 palavras novas e a senha dele. Ao entrar, traz o que só ele tinha: edições que ainda não tinham saído, notas novas e PDFs anexados. Uma nota que outro aparelho apagou de propósito continua apagada, e um PDF que os dois tinham não fica duplicado. Palavras ou senha erradas não mudam nada. Se as chaves mudarem de novo antes de o aparelho terminar de trazer tudo, o que faltava vai junto para as chaves mais novas, e duas versões diferentes do mesmo artigo ficam as duas. O que fica de fora (capas, organização das notas, edições em notas que outros compartilharam com você) está nos limites abaixo.
- **O aviso de "um membro trocou de chaves" ganhou tela.** Quando alguém de uma nota sua troca de chaves, o aviso aparece na caixa "Compartilhados comigo", com o número de segurança novo e as notas em que a pessoa está. Aceitar tira a identidade antiga dessas notas (com chave nova) e compartilha de novo com a nova; recusar descarta o aviso. Aceitar precisa de conexão, e um aviso disputado por outro só pode ser recusado.

- **O que o aparelho traz sobe logo.** Depois de voltar com as palavras novas, o que só ele tinha começa a subir para os outros aparelhos logo depois de cada leitura do servidor, em vez de esperar o relógio de 5 segundos da sincronização uma ou mais vezes; quanto demora para chegar depende da conexão. O mesmo vale para edições feitas sem internet: saem assim que a nota é lida no servidor.

#### Limites conhecidos

- O que o aparelho antigo fez só na organização das notas que ainda existem (renomear, mover de pasta, fixar) não é trazido; o conteúdo é. Capas de notas também não são trazidas.
- Notas que outras pessoas compartilharam com você esperam o dono aceitar o seu aviso e compartilhar de novo. As edições que você fez nelas e ainda não tinham saído só vêm junto se o dono compartilhar de novo com você como editor; se ele compartilhar só para leitura, ou parar de compartilhar, elas não chegam à nota.
- No Windows, trocar a chave mestra e voltar com as palavras novas ainda não funcionam: lá o app ainda não consegue confirmar que o arquivo novo chegou ao disco, e prefere recusar a arriscar um cofre que não abre depois de uma queda de energia. Isso entra no trabalho de levar o app ao Windows.
- Os dois aparelhos precisam da v0.9.30 ou mais nova.
- Ligar um aparelho novo logo depois de ligar a sincronização pode levar alguns segundos: o app só deixa as palavras abrirem o cofre em outro aparelho quando a lista de notas inteira já está no servidor. Se aparecer "O servidor não conhece essas palavras", é só tentar de novo.

### Adicionado

- Achado 8 do modelo de ameaças, parte 3. `crates/qn-core/src/sync/carry.rs`: `Workspace::relink` leva um aparelho cuja conta foi encerrada pela troca (`account_closed_here`, gravado quando o servidor responde `ErrorCode::AccountClosed`) para a conta nova, com o cabeçalho que o aparelho da troca deixou no servidor (achado com a frase nova por `link_lookup`), a frase nova e a senha deste aparelho conferida de novo. O banco novo é montado ao lado do antigo e entra no lugar com um único `rename`, à prova de queda de energia como a troca (`rotation::finish`). Antes disso, `build_carry` guarda no banco novo a "bagagem": cada nota própria com o histórico inteiro (snapshot Loro), as notas recebidas com edições ainda não enviadas, os anexos das notas próprias (partes seladas de novo com a chave nova) e o manifesto que este aparelho conhecia. `carry_owed` (em `sync_poll`) desfaz a bagagem só depois de ler o manifesto da conta nova até o fim: junta os dois manifestos só em memória (`merged_manifest`, nada do manifesto antigo é gravado, porque ele nomeia a identidade e as chaves antigas), põe de volta, com o mesmo id, nota e pasta que nenhum aparelho da conta nova viu (`make_note_as`, `recreate_folder`), mantém removida a que um aparelho que a tinha visto removeu, manda só as edições que faltam a uma nota que a conta nova já tem e devolve cada anexo sem duplicar um PDF que já está lá (mesma impressão digital). Uma nota trazida de volta ganha a primeira chave por `MasterKey::carried_note_key` (`crates/qn-crypto/src/note.rs`), igual em todo aparelho que a traga. `carry_left` conta o que falta. A falha de um item o deixa para a próxima conexão e não para as outras.
- Telas (`apps/desktop`): `RotateKeysDialog` (senha, 24 palavras novas com a confirmação de que foram anotadas, palavras digitadas de volta; cancelar depois de ver as palavras chama `master_rotation_cancel`), `RelinkDialog` (abre sozinha uma vez quando `SyncInfo.account_closed`, e de novo pelo botão na janela de sincronização) e os avisos de troca de chaves em `InboxDialog`. Comandos em `src-tauri/src/keys.rs`: `master_rotation_begin`, `master_rotation_pending`, `master_rotation_cancel`, `master_rotation_confirm` (para o cliente de sincronização antes e o reinicia na conta nova), `vault_relink`, `carry_left`, `handovers_incoming`, `handover_accept` e `handover_decline`. Textos novos (`keys.json` e chaves em `sidebar`, `sync` e `inbox`) nos quatro idiomas.
- Testes: `the_old_account_is_closed_in_a_session_of_its_own` em `crates/qn-core/src/sync.rs` agora confere quando o cabeçalho sai; com servidor de verdade, `an_old_device_joins_the_new_keys_and_brings_what_only_it_had` (aparelho desligado edita uma nota, cria outra e anexa um PDF enquanto o outro apaga uma nota de vez e troca as chaves; senha errada recusada sem mudar nada; tudo chega, a nota apagada continua apagada, um só anexo, edições seguintes vão e voltam) e `joining_the_new_keys_does_not_double_a_pdf_kept_on_both_sides` em `crates/qn-sync-client/tests/e2e.rs`; `a_change_of_keys_on_one_computer_and_the_other_joining` em `apps/desktop/src-tauri/tests/sync.rs`; oito testes de tela em `src/screens/Sync.test.tsx`. Dez sabotagens de propósito na parte central, todas pegas (bagagem nunca desfeita, manifesto juntado ignorando o novo, edição não juntada, anexos não devolvidos, senha não conferida, conta encerrada não registrada, cabeçalho antes de o manifesto sair, cabeçalho antes de o manifesto ser lido, cabeçalho a cada consulta e PDF duplicado); as das correções estão contadas em cada uma abaixo.

### Mudado

- Quando um documento é lido até o fim (`ServerMsg::Subscribed` de um documento seguido, que entra em `caught_up`), a `SyncSession` marca `poll_wanted`, e o cliente (`qn-sync-client`) roda `sync_poll` 250 ms depois (`PUSH_DELAY`) em vez de esperar o `POLL_EVERY` de 5 s. Cada passo que esperava uma leitura (seguir as notas que o manifesto lista, juntar uma nota trazida, mandar uma edição feita sem internet) agora sai logo; antes, cada um esperava um tique de 5 s. No teste `joining_the_new_keys_does_not_double_a_pdf_kept_on_both_sides`, esse passo caiu de cerca de 5 s para cerca de 0,26 s, e o teste agora exige menos de 4 s; sem a mudança no cliente ele falha. O mesmo teste falhou uma vez na checagem local por outro motivo, já corrigido: ele esperava a nota existir em B, não o texto dela, e com a máquina carregada B escrevia numa nota ainda vazia; essa escrita virava uma segunda cópia do texto, sem relação com a de A, e o merge guardava as duas. A espera agora confere o texto exato (20 de 20 rodadas com a máquina carregada). Teste novo `a_document_read_to_its_end_asks_for_a_poll_once`.
- O cabeçalho para ligar aparelhos (`PutHeader`) só sai quando o manifesto foi lido até o fim e todas as mudanças dele já saíram; antes podia sair com um manifesto ainda a caminho, e um aparelho que entrasse naquele instante (ou um aparelho antigo voltando com a frase nova) tomaria como apagada uma nota ainda não enviada. Por isso, ligar um aparelho novo logo depois de ligar a sincronização pode pedir alguns segundos; a mensagem de erro já diz para tentar de novo. O cabeçalho agora vai uma vez a cada conexão para cada geração dele (uma troca de senha faz uma geração nova), e não mais uma vez para sempre: o servidor não responde quando o guarda, e um cabeçalho perdido numa conexão que caiu deixaria os outros aparelhos sem como voltar depois de uma troca. Ele para quando o servidor diz que tem um mais novo de outro aparelho da conta (`HEADER_OLDER`, meta `header_superseded`), sem mostrar erro.

### Corrigido

- Um envelope ou convite para a conta encerrada de outra pessoa (um contato que trocou de chaves) recebe do servidor o mesmo código `AccountClosed`; o app tomava isso como a própria conta encerrada, mostrava "Conta encerrada" e abria a janela das palavras novas sem saída. Agora só a mensagem sobre a própria conta (`OWN_ACCOUNT_CLOSED`, em `qn-sync-proto`, as mesmas palavras que os servidores desde a v0.9.25 mandam) marca o aparelho, e o erro sobre outra conta aparece como "essa pessoa trocou de chaves" (teste `only_our_own_closed_account_marks_this_device_closed`, sabotagem pega). Achado da revisão local antes do PR.
- Um aparelho cuja conta outro aparelho encerrou podia começar a própria troca de chaves, criando uma terceira identidade e dividindo o cofre entre duas contas. A troca agora é recusada nesse estado, e o botão da barra lateral abre a janela para entrar com as palavras novas (testes `a_device_whose_account_was_closed_does_not_change_the_keys_again` e "offers joining the new keys, not a third change", sabotagem pega). Achado da revisão local.
- Se a tarefa que liga o aparelho às chaves novas falhasse por pânico, a sincronização ficava parada; agora ela recomeça em qualquer caso.
- As janelas de troca de chaves e de entrar com as palavras novas mudavam o próprio estado depois de fechadas, quando a resposta do app chegava depois de o cofre trancar. Agora só atualizam enquanto estão abertas (achado do Kody no PR #63).
- Uma resposta atrasada sobre "há uma troca começada" podia sobrescrever a de uma abertura mais nova da janela, e o mesmo valia para as leituras da caixa de entrada (convites e avisos de membros), que podem terminar fora de ordem. Cada leitura agora é numerada e só a mais nova aparece (achado do Kody no PR #63, teste em `src/components/RotateKeysDialog.test.tsx`, sabotagem pega).
- Se apagar o histórico de uma nota já juntada falhasse, o laço parava antes de regravar a lista do que falta trazer, e a lista ficava pela metade. Agora a nota fica na lista e a próxima tentativa, que não acrescenta nada, termina a limpeza; o mesmo para os pedaços de um anexo (achado do Kody no PR #63; não há teste porque o banco não tem como forçar essa falha).
- Uma segunda troca de chaves antes de um aparelho desfazer a bagagem da primeira perdia o que só estava nela: `build_carry` montava a bagagem nova só com as notas e anexos vivos. Agora a bagagem pendente vai inteira para a nova: notas ainda não desfeitas (juntando o histórico com o da nota viva, quando existe), marcas de lixeira e fixação, anexos com as partes e a chave embrulhada de novo pela chave mestra nova, e o manifesto juntado (achado do CodeRabbit no PR #63; teste com servidor de verdade `what_was_not_unpacked_yet_survives_a_second_change_of_keys`, com edição, nota só do aparelho, nota na lixeira e PDF passando por duas trocas; sabotagem pega).
- Um PDF trazido com o mesmo DOI de outro já presente, mas com bytes diferentes (duas versões do mesmo artigo), era tomado por duplicado e descartado. A bagagem agora usa `attach_carried` (`crates/qn-core/src/attachment.rs`), que só pula um arquivo com a mesma impressão digital e guarda o resto como arquivo próprio (achado do CodeRabbit no PR #63; teste `a_carried_pdf_is_kept_beside_another_file_of_the_same_article`, sabotagem pega).
- Uma nota que só existia no aparelho antigo e estava na lixeira (ou fixada) podia voltar ativa se a junção do histórico falhasse depois de a nota ser recriada: a nova tentativa via a nota e não refazia a lixeira. A marca `carry_made/<id>` guarda isso até a junção dar certo, e só então a nota vai para a lixeira ou é fixada (achado do CodeRabbit no PR #63; o teste veio depois, com a correção da marca herdada de uma troca anterior, mais abaixo).
- Uma falha passageira do banco não descarta mais o que só existe na bagagem: ler as partes de um anexo ao montar a bagagem agora interrompe a religação (o banco antigo fica e dá para tentar de novo), e uma falha ao conferir se a nota compartilhada ainda aceita edição deixa a nota na fila em vez de dá-la por terminada; só a resposta "só leitura" encerra (achados do CodeRabbit no PR #63; a parte de achar a nota ganhou teste depois, mais abaixo).
- O cabeçalho novo da troca e o da religação agora só contam como gravados quando a pasta do cofre também foi gravada em disco (`sync_folder`); se não der, a troca ou a religação para antes de mexer no banco e apaga o cabeçalho pela metade, para nenhuma tela oferecer terminar uma troca cujas palavras ninguém viu (achado do CodeRabbit no PR #63; teste `a_new_header_not_made_durable_starts_no_change`, sabotagem pega).
- Cabeçalho para ligar aparelhos: um cabeçalho devolvido sem ter saído (quando a chamada seguinte ao `sync_poll` falha) bloqueava o envio até reconectar, e a marca de "o servidor tem um mais novo" podia gravar uma geração que nunca saiu, se a senha mudasse no meio. `SyncSession.headers_unanswered` guarda, em ordem, as gerações enviadas que ainda não tiveram resposta; `release` tira a que não saiu, e cada `HEADER_OLDER` marca a mais antiga delas. Como o servidor só responde para recusar e responde na ordem em que recebeu, a recusa é dessa geração ou de uma posterior, nunca de uma anterior: uma geração nova (troca de senha) que sai antes da resposta à antiga não é marcada por engano e, se se perder com a conexão, sai de novo na próxima (achados do CodeRabbit no PR #63; `the_old_account_is_closed_in_a_session_of_its_own` estendido com as duas ordens, três sabotagens pegas).
- Uma nota trazida de volta na lixeira ou fixada: se uma tentativa anterior mudou a linha da nota e parou antes do manifesto, a nova tentativa via a nota já na lixeira, pulava `trash_note` e apagava a marca `carry_made/`, e os outros aparelhos continuavam vendo a nota fora da lixeira. `finish_made` agora regrava o manifesto a partir da linha (`mirror_note`) antes de apagar a marca (achado do CodeRabbit no PR #63; teste `a_retry_puts_in_the_manifest_what_an_earlier_try_left_only_in_the_row` em `crates/qn-core/src/sync/carry.rs`, sabotagem pega).
- `sync_folder` fora do Unix dava a gravação como confirmada sem gravar a pasta. Agora, fora do Unix (Windows incluído), ele dá a gravação como não confirmada: no Windows, gravar a pasta (`FlushFileBuffers` num identificador de pasta) não é documentado como garantia de que um `rename` anterior sobrevive a uma queda de energia, e o app não afirma o que não verificou. Com isso, a gravação do cabeçalho não sobe o piso do cabeçalho mais antigo aceito, e a troca de chaves e a religação param antes de substituir o banco. O teste novo `a_relink_whose_header_may_not_be_on_disk_changes_nothing` cobre esse caminho na religação (o da troca já tinha teste): nada muda, nada fica ao lado do cofre, e com o disco respondendo a mesma religação passa. O trabalho de levar o app ao Windows deve trazer um `rename` documentado como gravado em disco (`MoveFileExW` com `MOVEFILE_WRITE_THROUGH`), testado num executor Windows (achado do CodeRabbit no PR #63).
- O aviso "Conta encerrada" agora chega à tela pelo evento de status assim que o servidor responde, sem esperar a próxima leitura do estado (`SyncChanges.account_closed`; achado do CodeRabbit no PR #63; `a_change_of_keys_on_one_computer_and_the_other_joining` espera esse evento, sabotagem pega).
- As 24 palavras novas e as do cofre criado passam ao app num tipo que se apaga da memória ao ser descartado (`Words`, com `Zeroize`), e não mais numa lista comum (achado do CodeRabbit no PR #63).
- A caixa de entrada guarda a lista que deu certo quando a outra leitura falha (convites ou avisos de membros) e mostra o erro da que falhou (achado do CodeRabbit no PR #63).
- Textos: a janela de religar não promete mais que "nada se perde" em notas compartilhadas, e o aviso das palavras antigas diz que elas continuam abrindo aparelhos que não entraram nas chaves novas e cópias feitas antes da troca (achados do CodeRabbit no PR #63). O teste da lixeira em `joining_the_new_keys_does_not_double_a_pdf_kept_on_both_sides` confere que a nota está na lixeira dos dois aparelhos, e não só fora da lista de ativas (achado do CodeRabbit).
- Revisão seguinte do CodeRabbit no PR #63, onze pontos, todos corrigidos; cada teste abaixo foi conferido desfazendo a correção de propósito, e ele falhou:
  - Um anexo guardado aqui mas fora do manifesto (uma tentativa anterior gravou a linha, falhou no manifesto e falhou ao desfazer) é listado da próxima vez que os mesmos bytes chegam: pela bagagem (`attach_carried`) ou pela pessoa anexando o mesmo PDF de novo (`already_kept`, que mostra o arquivo como já guardado e por isso precisa que ele chegue aos outros aparelhos). As duas chamam `list_left_out`, que não mexe em arquivo já listado nem em nota compartilhada com você. Teste `a_file_kept_but_not_listed_is_listed_when_it_comes_again`.
  - `rotation::finish` só apaga o cabeçalho novo ao lado do cofre (`vault.json.next`) quando o cabeçalho no lugar está confirmado em disco; até lá, ele é a única cópia que o próximo desbloqueio tem certeza de achar, e esse desbloqueio termina de novo (`settle`). `master_rotation_pending` não conta como troca esperando a frase um cabeçalho ao lado que não é mais novo que o em uso, e o desbloqueio seguinte o apaga. Teste `the_new_header_stays_beside_the_vault_until_it_is_on_disk` (duas sabotagens pegas).
  - Uma troca de chaves feita neste aparelho antes de ele terminar de desfazer a bagagem de uma religação embrulha de novo, pela chave mestra nova, as chaves dos anexos que ainda esperam (`carry::rewrap_carried_files`, dentro da transação de `build_rekeyed_copy`); antes elas ficavam presas à chave mestra antiga e os PDFs não voltavam. Teste `a_change_of_keys_here_keeps_the_waiting_files_open`.
  - Se recolocar no manifesto uma nota trazida falhar, a marca `carry_made/` herdada de uma troca anterior não é mais apagada: só a marca criada nesta tentativa sai. A nova tentativa ainda põe a nota na lixeira, aqui e no manifesto. Teste `a_mark_from_an_earlier_change_survives_a_failed_try`.
  - `carry_file` só dá um anexo por terminado quando a nota dele não existe aqui (`StoreError::NotFound`); uma falha ao ler a nota o deixa para a próxima consulta, porque as partes podem ser a única cópia. Teste `a_carried_file_waits_while_its_note_cannot_be_read`.
  - Notas e anexos postos de volta pela bagagem agora avisam a tela aberta (`SyncChanges.notes`, `tree` e `attachments`), como qualquer nota que mudou; antes a tela só via na próxima leitura. O cliente de sincronização entrega esses avisos depois de cada `sync_poll` do relógio e do atalho de 250 ms. O teste com servidor de verdade `an_old_device_joins_the_new_keys_and_brings_what_only_it_had` agora espera o aviso da nota e do anexo trazidos (o envio que falha logo depois é o item seguinte).
  - `sync_poll` que falha no meio devolve à sessão o que já tinha reservado (o cabeçalho de uma geração, envios a caminho, documentos seguidos, convites retidos), para a próxima consulta da mesma conexão mandar de novo; antes, um cabeçalho reservado numa consulta que falhou só saía na conexão seguinte. `the_old_account_is_closed_in_a_session_of_its_own` estendido com uma consulta que falha.
  - No app (`apps/desktop/src-tauri/src/sync.rs`), uma resposta "conta encerrada" vista pela sincronização enquanto o estado do cofre era lido não é mais apagada por essa leitura, se a identidade é a mesma; com outra identidade (depois de entrar com as palavras novas), vale a resposta do cofre. Teste `a_closure_seen_while_the_vault_was_read_stays_for_the_same_identity`.
  - O teste de tempo de `joining_the_new_keys_does_not_double_a_pdf_kept_on_both_sides` agora mede a partir de antes de B ligar, e não depois.
  - Textos das versões: as notas não prometem mais que nada se perde (capas, organização e edições em notas de outros ficam de fora) nem entrega em menos de um segundo.
- Terceira revisão do CodeRabbit no PR #63: das onze correções, ele confirmou oito e apontou três casos que ainda escapavam (e, na releitura, um quarto: a cópia ilegível). Todos foram corrigidos, e cada teste foi conferido desfazendo a correção de propósito:
  - O desbloqueio (`rotation::settle`) também só apaga o cabeçalho novo ao lado do cofre quando ele já está em uso e a pasta confirma em disco o cabeçalho no lugar. Antes, um desbloqueio feito logo depois da troca, com a gravação ainda não confirmada, lia o cabeçalho novo, abria o banco e apagava a cópia; uma queda de energia podia então trazer de volta o cabeçalho antigo ao lado de um banco que só o novo abre. Um cabeçalho ao lado que não pode ser lido naquele momento também fica, porque pode ser essa cópia; só um que se sabe mais novo que o em uso (troca que nunca passou da primeira renomeação) sai sem esperar a pasta. O teste `the_new_header_stays_beside_the_vault_until_it_is_on_disk` agora desbloqueia com a pasta sem confirmar, com a cópia legível e com ela ilegível, confere que ela fica nos dois casos e que o desbloqueio seguinte, com a pasta respondendo, a apaga.
  - O cabeçalho para ligar aparelhos é selado antes de a sessão marcar a geração dele como enviada (`header_owed`). Antes, um selo que falhava deixava a geração marcada sem mensagem nenhuma para devolver, e as consultas seguintes da mesma conexão pulavam esse cabeçalho. O teste `the_old_account_is_closed_in_a_session_of_its_own` agora faz o selo falhar uma vez (opção só de teste) e confere que a consulta seguinte manda o cabeçalho.
  - O cliente de sincronização (`qn-sync-client`) avisa a tela do que mudou aqui antes de enviar, nos três caminhos (mensagem do servidor, consulta do relógio e atalho de 250 ms), e de novo quando a sessão termina por qualquer motivo. Antes, um envio que falhava encerrava a sessão e levava junto o registro do que a bagagem tinha acabado de pôr de volta, e a tela ficava desatualizada até outra leitura. O teste novo com servidor de verdade `what_comes_back_reaches_the_screen_when_the_send_fails` faz falhar o envio que segue o passo que pôs a nota de volta (uma opção `test-faults` só para testes, que o app não liga) e confere que a tela recebe o aviso e que a nota chega ao outro aparelho quando os envios voltam. O teste falha se as duas proteções forem tiradas; com só uma delas, ele passa, porque cada uma basta para o aviso não se perder.

## [v0.9.29] - 2026-12-04

### Em linguagem simples

#### Preparação

- **Quinto passo para trocar a chave mestra: as notas que outras pessoas compartilharam com você também seguem você.** Um cofre com notas recebidas de outros agora pode trocar de chaves. Depois da troca, o app manda a cada dono dessas notas um aviso assinado pela sua identidade antiga e pela nova, o mesmo "cartão de mudança de endereço" da versão anterior, agora no sentido contrário. Você continua lendo a sua cópia enquanto isso.
- **O dono decide.** O aviso chega ao dono como um pedido separado, não como um convite. Ao aceitar, o app dele tira a sua identidade antiga da nota (a nota ganha uma chave nova, então quem roubou a chave antiga não lê nada escrito dali em diante) e compartilha de novo com a sua identidade nova, com o mesmo papel. Você recebe esse convite como uma mudança do dono que já conhece, aceita, e as edições voltam a ir e vir. O contato novo herda o nome que o dono deu a você, mas começa não conferido.
- **Os mesmos cuidados contra uma chave roubada.** Dois avisos que mandam a mesma pessoa para identidades diferentes ficam retidos até o dono recusar o errado; um aviso com assinatura que não confere, enviado por outra conta que não a identidade nova, ou de alguém que não está em nenhuma nota do dono, é descartado sem mudar nada.
- **A troca espera os avisos chegarem.** Enquanto um aviso seu ainda não chegou ao servidor, ou o dono ainda não terminou de compartilhar de novo uma nota depois de aceitar o aviso de alguém, uma nova troca de chaves fica para depois. Um aviso que o servidor nunca aceita (a conta do dono pode ter sido encerrada) é deixado de lado depois de cinco conexões.
- **Ainda sem tela.** Tanto a troca quanto a resposta ao aviso ainda não têm tela no app; elas chegam na parte 3. Quem recebe o aviso precisa do Quark Notes na v0.9.29 ou mais nova: um app mais antigo recusa o aviso sem mudar nada, e quem trocou de chaves fica sem as edições novas daquela nota até o dono atualizar.

### Adicionado

- Achado 8 do modelo de ameaças, parte 2c-2 (as notas que outros compartilharam com o usuário). `crates/qn-core/src/sync/handover.rs`: `notify_owners_after_account_move` (chamado em `finish_account_move` depois de `reshare_after_account_move`) guarda em `meta` (`identity_notices_owed`) um aviso por dono de nota recebida e ainda não retirada; `notices_owed` (em `sync_poll`) manda cada um como `ClientMsg::SendEnvelope` sem documento, uma vez por sessão (`SyncSession.notices_sent`), e larga o aviso depois de `NOTICE_TRIES` (5) sessões ou quando o aviso guardado não é da identidade em uso; `notice_sent` tira o aviso da fila no `Sent` do servidor. O aviso é `{"identity_handover": IdentityHandover}` em JSON, sem selar: só tem chaves públicas e as duas assinaturas. Do lado do dono, `incoming_handovers` lista os avisos (`IncomingHandover`: códigos novo e antigo, número de segurança novo, nome dado ao contato, títulos das notas e se está disputado) e recusa os que não valem (`notice_in_row`: conta de quem manda igual à da identidade nova, nenhuma das duas identidades é a nossa, as duas assinaturas conferem e a identidade antiga está em ao menos uma nota nossa); `accept_handover` exige o servidor e a lista de membros lida, recusa um aviso disputado, confere `members_settled` em todas as notas antes de mexer em alguma, guarda em `meta` (`identity_handovers_owed`) cada nota a compartilhar de novo antes das remoções, tira a identidade antiga de cada nota com `remove_and_rotate` e lembra a mudança (`remember_move`, o mesmo registro de `identity_moves_taken` da parte 2c-1); `handovers_owed` (em `sync_poll`) chama `share_note` com o código novo e o papel antigo só quando a remoção daquela nota já foi confirmada e a identidade antiga não está mais listada; `decline_handover`. `SyncHandle::accept_handover` em `qn-sync-client`.
- Testes em `crates/qn-core/src/sync/handover.rs`: `a_member_who_changed_keys_tells_the_owner_who_shares_again` (aviso uma vez por sessão e sem repetir dono, carteirinha de editor da identidade antiga apagada, aviso fora da lista de convites, aceitar exige servidor e lista lida, identidade antiga removida com chave nova, compartilhar de novo esperando a remoção e a identidade antiga sair da lista, convite de editor para a identidade nova, contato com o nome e não conferido, `Sent` limpa o aviso, a troca segura enquanto há aviso ou recompartilhamento devido), `a_notice_the_server_never_takes_is_given_up`, `a_notice_that_asks_nothing_is_dropped` (assinatura errada, conta errada, ninguém nas notas, mudança para o próprio dono) e `a_rival_notice_waits_for_the_user`; com servidor de verdade, `a_member_who_changes_keys_is_shared_again_by_the_owner` em `crates/qn-sync-client/tests/e2e.rs` (Bia, editora de uma nota de Ana, troca de chaves; Ana aceita o aviso, fica só com a identidade nova de Bia na lista, como editora e com o nome, e as edições vão e voltam). Dezesseis sabotagens de propósito: quinze foram pegas pelos testes (não mandar o aviso e não compartilhar de novo, pelo teste com servidor de verdade); a que tira a espera pela remoção confirmada não muda nada observável, porque `share_note` já recusa compartilhar enquanto a remoção está a caminho, e a checagem em `handovers_owed` fica como segunda barreira que evita uma tentativa e um aviso no log a cada conexão.

### Mudado

- `sharing_holds_rotation`: notas recebidas de outros não seguram mais a troca; seguram avisos ainda a mandar e recompartilhamentos ainda devidos. Na troca, `build_rekeyed_copy` apaga as carteirinhas de editor das notas recebidas (`editor-pass/{nota}`): elas nomeiam a identidade antiga, e a nova recebe a sua com o convite novo do dono. `incoming_shares` não lista os avisos como convites.
- `handovers_owed` só larga um recompartilhamento devido quando a nota sumiu ou deixou de ser nossa; uma falha ao ler a nota o mantém para a próxima conexão. Antes, uma nota apagada ficava devida para sempre (e segurava toda troca de chaves seguinte) e uma falha de leitura apagava o devido sem aviso (achado do Kody no PR #62, teste `a_share_owed_for_a_deleted_note_is_dropped`, sabotagem pega).
- Limite conhecido: quem troca de chaves duas vezes antes de o dono responder ao primeiro aviso deixa um aviso que não vale mais (a identidade nova do primeiro já não é a usada) e precisa ser compartilhado de novo à mão. Um convite para uma conta já encerrada continua sendo tentado a cada conexão (limitação anterior a esta versão).

## [v0.9.28] - 2026-12-04

### Em linguagem simples

#### Preparação

- **Quarto passo para trocar a chave mestra: as notas que você compartilha seguem você para a identidade nova.** Um cofre que compartilha notas suas com outras pessoas agora também pode trocar de chaves. Depois da troca, o app convida de novo, a partir da conta nova, cada pessoa que estava nas suas notas, com o mesmo papel (leitor ou editor) e a chave nova da nota. Quem estava na sua lista continua nela, nos seus outros aparelhos também.
- **O convite leva um cartão de mudança de endereço.** Dentro do convite vai um aviso assinado duas vezes, pela sua identidade antiga e pela nova, dizendo "minha identidade nova é esta". O app de quem recebe confere as duas assinaturas e confere que a identidade antiga é mesmo a dona daquela nota. Na caixa de entrada, o convite aparece como uma mudança da pessoa que já está ali, com o nome que ela deu a você; ao aceitar, a nota passa para a conta nova sem virar uma cópia, e as edições voltam a ir e vir. O contato novo herda o nome, mas começa como não conferido: comparar o número de segurança novo pessoalmente continua sendo o que prova que foi você.
- **Duas mudanças que se contradizem ficam esperando.** Quem roubasse a sua chave antiga poderia assinar um cartão mandando seus contatos para outra identidade. Se chegarem dois convites que mudam a mesma pessoa para lugares diferentes, nenhum é aceito até quem recebe recusar o errado; e depois que uma mudança foi seguida, qualquer outra para a mesma identidade antiga fica retida. Um cartão com assinatura que não confere, de alguém que não é o dono da nota, ou enviado por outra pessoa que não a identidade nova, não muda nada.
- **Quem recebe precisa estar com o app atualizado.** Para seguir a mudança, a outra pessoa precisa do Quark Notes na v0.9.28 ou mais nova. Um app mais antigo recusa o convite, porque ele não vem da identidade que conhece, e ela fica com a nota presa à conta antiga até atualizar e receber o convite de novo.
- **Ainda não para notas que outras pessoas compartilharam com você.** Avisar os donos dessas notas da sua identidade nova é a parte seguinte (2c-2). Até lá, a troca continua recusada nesse caso, com uma mensagem clara, e também enquanto houver convite sem resposta, uma mudança de membros ainda a caminho do servidor ou uma nota compartilhada cuja lista de pessoas este aparelho ainda não conferiu com o servidor (basta conectar).

### Adicionado

- Achado 8 do modelo de ameaças, parte 2c-1 (as notas próprias compartilhadas seguem o dono). `crates/qn-crypto/src/handover.rs`: `IdentityHandover` (identidade pública antiga e nova e as assinaturas das duas sobre `aad("identity-handover", [antiga.x25519, antiga.ed25519, nova.x25519, nova.ed25519])`); `create` e `verify` recusam a mesma identidade dos dois lados. `crates/qn-core/src/rotation.rs`: num cofre que sincroniza, `build_rekeyed_copy` cria o aviso de passagem e o guarda em `meta` (`identity_handover`) dentro da cópia; `rewrite_manifest_keys` refaz as decisões de membros assinadas pelo dono (`Manifest::resign_members` e `MemberRecord` em `crates/qn-core/src/manifest.rs`): cada uma é conferida com a identidade antiga e só então assinada pela nova, então uma entrada que a identidade antiga nunca assinou continua sem valer. `crates/qn-core/src/sync/handover.rs`: `own_handover` (só o aviso da identidade em uso), `reshare_after_account_move` (chamado no fim de `finish_account_move`: um `PendingShare` por membro de cada nota própria, no documento novo, com a chave mais nova e o papel que tinha, sem repetir um que já está na fila), `move_in_invite`, `move_disputed`, `take_move` (dono da nota, mudanças seguidas em `identity_moves_taken` e contato novo com o nome do antigo numa transação só) e `sharing_holds_rotation`. `ShareContext` ganhou `handover`, preenchido por `share_payload`; `IncomingShare` ganhou `moved_from_code`, `moved_from_name` e `move_disputed`. Em `accept_share`, um convite que move a nota passa o dono para a conta nova, guarda a chave nova, volta o cursor do documento novo ao começo e espelha a nota no manifesto para os outros aparelhos; uma mudança disputada é recusada sem responder o convite.
- Testes: `a_handover_signed_by_both_holds`, `a_stranger_cannot_be_put_on_the_card` e `an_identity_cannot_hand_itself_over` em `qn-crypto`; em `crates/qn-core/src/sync/handover.rs`, `an_owners_shared_notes_follow_them_to_the_new_identity` (membro reassinado e o forjado ainda fora, convite novo no documento novo com a chave nova, caixa de entrada mostrando a mudança com o nome antigo, nota movida, contato com o nome e não conferido, manifesto com o dono novo), `a_rival_move_of_the_same_identity_waits_for_the_user` e `a_handover_that_does_not_hold_moves_nothing`; `what_sharing_cannot_carry_yet_holds_the_rotation` em `rotation.rs`, no lugar do teste que recusava qualquer compartilhamento; e, com servidor de verdade, `a_shared_note_follows_its_owner_to_new_keys` em `crates/qn-sync-client/tests/e2e.rs` (Ana compartilha com Bia como editora, troca de chaves, Bia aceita o convite marcado como mudança, lê o que Ana escreveu depois e as edições vão e voltam na conta nova). Doze sabotagens de propósito (não passar o dono da nota para a conta nova, deixar uma mudança já seguida aceitar outra, não conferir as assinaturas do aviso, não conferir que a identidade antiga é a dona, deixar convites rivais passarem, não segurar a troca com remoções a caminho, não levar o nome do contato, reassinar uma decisão forjada, deixar as decisões com a assinatura antiga, não convidar de novo depois da mudança, não reler a nota no documento novo, mandar o convite sem o aviso) foram pegas pelos testes; as duas últimas também pelo teste com servidor de verdade.

### Mudado

- `refuse_for_now` usa `sharing_holds_rotation`: membros nas notas próprias não seguram mais a troca; notas recebidas de outros, convites sem resposta e compartilhamentos, remoções e mudanças de papel ainda a caminho do servidor seguram, nas duas etapas. Também segura a troca uma nota própria com membros cuja chave mais nova chegou pelo manifesto antes da época (`members_settled` falso): a época pode ter tirado alguém que este aparelho ainda lista, e a mudança daria a chave nova a essa pessoa e a convidaria de novo (achado do CodeRabbit no PR #61, teste em `what_sharing_cannot_carry_yet_holds_the_rotation`, sabotagem pega). `shares_anything` saiu. Um convite para uma nota que já está aqui, vindo de quem não é o dono, só é recusado quando não traz uma mudança válida do dono.

## [v0.9.27] - 2026-12-04

### Em linguagem simples

#### Preparação

- **Terceiro passo para trocar a chave mestra: o cofre que sincroniza passa para a conta nova.** A troca de chaves agora vale também para cofres que já sincronizaram. A primeira conexão depois da troca só encerra a conta antiga no servidor, com um pedido que o app assinou antes da troca, enquanto ainda tinha a identidade antiga em mãos. Em seguida o app se reconecta sozinho, e é essa segunda conexão que entra como a conta nova e envia tudo para ela. Cada uma das suas notas ganha uma chave nova, que só a identidade nova recebe, e este aparelho ganha uma chave de aparelho nova. A frase antiga deixa de vincular aparelhos; a nova passa a vincular.
- **Seus outros aparelhos precisam entrar de novo.** Quando a conta antiga é encerrada, os outros aparelhos dela são desconectados e passam a mostrar que a conta foi encerrada. Para continuar sincronizando neles, vincule-os de novo com a frase nova. A tela que guia isso chega na parte 3.
- **Uma queda no meio continua sem estragar nada.** Se o aparelho desligar depois da troca e antes de preparar a conta nova, a próxima conexão termina a preparação antes de falar qualquer coisa com o servidor. Se a conexão cair antes de o servidor confirmar o encerramento, o app tenta de novo na próxima.
- **Ainda não para cofres que compartilham notas.** Um cofre que compartilha notas, que recebeu notas de alguém, que tem um compartilhamento a caminho ou um convite sem resposta continua recusando a troca, com uma mensagem clara: passar esses compartilhamentos para a identidade nova é a parte 2c.
- **Trocar de servidor espera o encerramento.** Enquanto a conta antiga não foi encerrada no servidor atual, o app não deixa mudar para outro servidor, porque o pedido de encerramento iria para o lugar errado; basta conectar uma vez ao servidor atual. Uma segunda troca de chaves também espera esse encerramento.
- **Os anexos precisam terminar de baixar antes.** Se algum PDF de outro aparelho ainda não chegou inteiro a este, a troca espera, com uma mensagem clara: encerrar a conta antiga apaga do servidor o que ainda estava lá, e a conta nova não teria como entregar esse arquivo.
- **Um aparelho revogado não trava o encerramento.** Se outro aparelho revogou este enquanto ele estava desligado, o encerramento funciona mesmo assim: o app entra na conta antiga com uma chave feita só para isso, que nenhuma revogação conhece.
- **Uma conexão aberta durante a troca para.** Se o app estiver conectado no momento da troca, essa conexão para em vez de enviar algo da conta nova pela conexão da antiga, e a próxima segue a ordem certa: primeiro encerra, depois entra na nova.
- **Os arquivos guardam a chave que já tinham.** Um PDF não muda depois de adicionado, então quem tinha a chave antiga já podia lê-lo antes da troca e trocar a chave dele não esconderia nada. A chave dele é trancada de novo pela chave mestra nova, e os arquivos adicionados depois da troca ganham chaves novas.
- **O mesmo PDF adicionado em dois aparelhos ao mesmo tempo continua nos dois lugares.** Nesse caso o arquivo aparece duas vezes na lista, com dois nomes internos, mas cada aparelho guarda uma cópia só. Na troca de chaves, e também ao mudar de servidor, as duas entradas passam para o lugar novo, e este aparelho envia de novo, a partir da cópia que tem, as partes da que não guarda. Assim, um aparelho que só tenha a outra continua conseguindo abri-la, mesmo depois que a primeira for apagada. Antes, mudar de servidor deixava essa segunda entrada sem as partes no servidor novo.

### Adicionado

- Achado 8 do modelo de ameaças, parte 2b (a sincronização passa para a conta nova). `crates/qn-core/src/sync.rs`: `AccountClose` (identidade pública antiga, uma chave de aparelho feita só para o login de encerramento, o certificado dela pela identidade antiga e a assinatura de `account_close_bytes`), guardado em `meta` como `account_close`; `Workspace::account_close_record`, `finish_account_move` (esquece o estado de sincronização da conta antiga, mantém o nome do servidor, refaz a fila com `seed_sync` e anuncia a chave mais nova de cada nota com `restart_on_new_server`; pode rodar de novo) e `shares_anything`. Com o registro guardado, o `Challenge` responde com o `Auth` da conta antiga e a sessão fica só para encerrá-la (`Phase::ClosingAwaitWelcome` e `Phase::Closing`): confere que o `Welcome` é da conta antiga, manda `CloseAccount`, ignora o resto, e com `AccountClosed` (ou o erro `AccountClosed`, se ela já estava encerrada) apaga o registro e termina a sessão, para a próxima entrar como a conta nova e enviar o cabeçalho que a frase nova abre. Outro erro deixa o registro para a próxima tentativa. Nenhum poll nem ação sai nessa sessão. `no_move_halfway` termina uma preparação interrompida (`account_moving`) antes de responder qualquer mensagem.
- `crates/qn-core/src/rotation.rs`: num cofre com chave de aparelho, `build_rekeyed_copy` monta o registro de encerramento antes da troca e, dentro da cópia, sobe uma versão a chave mais nova de cada nota própria (embrulhada pela chave mestra nova; a época que a entrega vai só para a identidade nova e sela a chave anterior sob a nova, nunca o contrário), descarta as épocas ainda na fila assinadas pela identidade antiga, gera uma chave de aparelho nova e marca `account_close` e `account_moving`. `swap_in` chama `finish_account_move` logo depois da troca; se falhar, a próxima conexão termina.
- Testes: em `crates/qn-core/src/rotation.rs`, `a_vault_that_syncs_moves_to_a_new_account` (registro com a identidade antiga e uma chave só dele, que cabe no espaço reservado, chave de aparelho nova, cada nota com chave uma versão acima e anunciada uma vez, época antiga da fila descartada, nome do servidor mantido, tudo igual depois de reabrir), `a_second_change_waits_for_the_first_close_to_reach_the_server` (também recusa mudar de servidor), `a_vault_that_shares_notes_is_refused_for_now` (membros e convite sem resposta) e `a_move_cut_short_is_finished_before_the_server_hears_anything`; em `crates/qn-core/src/sync.rs`, `the_old_account_is_closed_in_a_session_of_its_own` (com a confirmação e com o erro de conta já encerrada); em `crates/qn-sync-client/tests/e2e.rs`, `changing_the_keys_moves_the_vault_to_a_new_account_and_closes_the_old_one`, com servidor de verdade (a conta antiga fica encerrada, o outro aparelho dela é avisado e fica com o texto de antes, a frase antiga não acha mais cabeçalho, um aparelho vinculado com a frase nova lê o que foi escrito depois da troca e os dois seguem sincronizando). Nove sabotagens de propósito (não descartar as épocas antigas, não subir as chaves das notas, não terminar a preparação, não terminar uma preparação interrompida, não conferir a conta do `Welcome`, entrar como a conta nova direto, não recusar cofres com compartilhamentos, não recusar a mudança de servidor, não contar convites sem resposta) foram pegas pelos testes.

- Correções da revisão do PR #60, antes de mesclar. (1) `refuse_for_now` também recusa a troca enquanto o manifesto lista um anexo que este aparelho não guarda (`files_still_on_the_server`; o mesmo arquivo guardado com outro id conta como guardado, pela impressão com chave do manifesto), porque o encerramento apagaria as partes que ainda estão no servidor. (2) O registro de encerramento leva uma chave de aparelho gerada só para esse login (`DeviceKey::generate`), certificada pela identidade antiga, em vez da chave deste aparelho: uma chave revogada por outro aparelho enquanto este estava desligado nunca mais entraria, e o encerramento ficaria travado. (3) `SyncSession` guarda a conta do `Welcome`, e `Workspace::same_account` faz `sync_poll`, `sync_handle` e as ações de compartilhar, mudar papel, parar de compartilhar, compactar, listar e revogar aparelhos recusarem uma sessão aberta como outra conta (a sessão que estava conectada durante a troca para, e a próxima encerra a conta antiga primeiro); fora dos testes, uma sessão pronta sem conta também é recusada. (4) `AccountClose` deriva `Zeroize` e `ZeroizeOnDrop`, a chave vai num `[u8; 32]` (ler de volta não faz o buffer crescer e deixar pedaços na memória liberada), o registro é escrito num `Zeroizing<Vec<u8>>` com espaço reservado de antemão e o `clone` saiu. Testes novos: `a_session_open_during_the_change_stops_instead_of_speaking_for_the_new_account` e `files_still_on_the_server_hold_the_change_back` em `rotation.rs`, a verificação do certificado da chave de encerramento em `the_old_account_is_closed_in_a_session_of_its_own`, e `a_device_revoked_while_offline_still_closes_the_old_account` em `e2e.rs` (outro aparelho revoga este enquanto está desligado, a troca acontece, a conta antiga é encerrada e um aparelho vinculado com a frase nova lê a nota). Quatro sabotagens de propósito (não conferir a conta da sessão, não recusar anexos que faltam, não aceitar o arquivo guardado com outro id, voltar a usar a chave deste aparelho no encerramento) foram pegas.
- Achado seguinte do CodeRabbit no PR #60, antes de mesclar: um anexo listado com um id que este aparelho não guarda, mas cujo arquivo ele guarda com outro id (o mesmo PDF adicionado em dois aparelhos ao mesmo tempo), chegava à conta nova com a chave embrulhada e a impressão da conta antiga e sem nenhuma parte no servidor. `Workspace::listed_copies` (`crates/qn-core/src/attachment.rs`) acha essas cópias listadas; `build_rekeyed_copy` embrulha a chave de cada uma de novo pela chave mestra nova e refaz a impressão com o índice novo (`rewrite_manifest_keys` recebe essas entradas e tira do manifesto as que não abrem com a chave do cofre, que nenhum aparelho conseguiria abrir); `queue_listed_copies` sela de novo o arquivo guardado aqui sob a chave e o id da cópia e põe as partes na tabela nova `attachment_copies` (migração 11 em `crates/qn-store/src/schema.rs`, com `put_copy_pieces`, `copy_pieces`, `copy_piece`, `drop_copy_piece`, `drop_copies`, `has_copies` e `copies_to_push`). `finish_account_move` e `finish_server_move` chamam `queue_listed_copies`, o que também corrige a mudança de servidor, que deixava essas cópias sem partes no servidor novo; `clear_sync_state` esvazia a tabela. `push_pieces` envia essas partes depois das dos arquivos guardados, o `Ack` apaga cada uma, uma cópia que saiu da lista é descartada, e `receive` trata a cópia em envio como já guardada. Testes novos: `a_file_listed_twice_keeps_both_listings_on_the_new_account` em `rotation.rs` (entrada com chave e impressão novas, uma entrada que não abre sai, as partes abrem com a chave da cópia e um aparelho que só guarda a cópia a mantém como o arquivo), `a_file_listed_twice_reaches_a_new_server_under_both_ids` em `attachment.rs` e `copies_of_listed_files_wait_until_sent` em `crates/qn-store/tests/store.rs`. Seis sabotagens de propósito (não enfileirar na troca de conta, não enfileirar na troca de servidor, não reembrulhar a cópia, não tirar a entrada que não abre, não apagar a parte confirmada, não descartar a cópia que saiu da lista) foram pegas. Na revisão do Kody, `put_copy_pieces` passou a apagar e inserir dentro de um savepoint (que também funciona dentro de uma transação), para que uma falha no meio devolva as partes que já estavam na fila; teste `a_copy_queued_halfway_keeps_what_was_queued_before`, com sabotagem pega.

### Mudado

- `Workspace::enable_sync` recusa mudar para outro servidor enquanto o encerramento da conta antiga estiver pendente. `refuse_synced_vault` virou `refuse_for_now`, usado no começo e na confirmação da troca: recusa cofres que compartilham algo, uma segunda troca com encerramento pendente e cofres com anexos que ainda não chegaram inteiros.

## [v0.9.26] - 2026-12-04

### Em linguagem simples

#### Preparação

- **Segundo passo para trocar a chave mestra: a troca dentro do próprio aparelho.** O app já sabe trocar toda a árvore de chaves de um cofre: chave mestra nova, identidade nova, frase de recuperação nova, a chave do banco de dados e as chaves de cada nota e de cada arquivo trancadas de novo. A senha continua a mesma. A troca acontece em dois tempos, para que a frase nova seja anotada antes de qualquer coisa depender dela: primeiro o app confere a senha e mostra a frase nova; nada mudou ainda. Depois você digita a frase de volta, o que prova que ela foi anotada, e só então o cofre passa para as chaves novas. A partir daí a frase antiga não abre mais nada neste cofre.
- **Uma queda de energia no meio da troca não estraga o cofre.** O banco é copiado já sob a chave nova, e o original fica intacto até a cópia tomar o lugar dele numa só operação. Se o aparelho desligar antes disso, o cofre abre como era e a troca é descartada; se desligar logo depois, a próxima abertura termina a troca sozinha, com a senha, com a frase nova ou até com a frase antiga.
- **Ainda sem tela, e só para cofres que nunca sincronizaram.** Esta parte está no núcleo do app; o botão chega na parte 3. Um cofre que já sincronizou tem uma conta no servidor ligada à identidade antiga, e levá-lo para a conta nova é a próxima parte (2b); até lá o app recusa a troca nesses cofres com uma mensagem clara. Depois vem a 2c, que avisa os contatos e devolve as notas compartilhadas.

### Adicionado

- Achado 8 do modelo de ameaças, parte 2a (a troca no aparelho). `crates/qn-crypto/src/vault.rs`: `Vault::rotate_master(header, mk, senha)` confere que a senha abre a chave mestra atual (senão `Decrypt`), passa pelo piso do KDF e devolve um cabeçalho novo (mesmo `vault_id`, geração + 1, sal novo, mesma senha e KDF), a chave mestra nova e a frase nova, com embrulhos de senha, de frase e de vínculo refeitos e o MAC selado pela chave nova. `crates/qn-store/src/lib.rs`: `Store::export_rekeyed` (copia o banco inteiro para um arquivo novo sob outra chave com `ATTACH … KEY` e `sqlcipher_export`, leva junto `user_version`, recusa caminho existente, apaga a cópia em caso de erro e faz `fsync`), `set_attachment_key`, `all_note_keys`, `schema_version` e `StoreError::Io`. `crates/qn-core/src/rotation.rs` (novo): `Workspace::begin_master_rotation` (pede a senha mesmo com o cofre aberto, conta erro na mesma espera da porta, grava `vault.json.next` e devolve a frase), `master_rotation_pending`, `cancel_master_rotation` e `confirm_master_rotation` (abre o cabeçalho novo só com a frase digitada de volta, que também conta na espera; recusa se o cofre mudou depois do começo, por exemplo troca de senha; copia o banco para `notes.db.next` sob a chave nova e, dentro da cópia, embrulha de novo as chaves das notas e dos arquivos e reescreve o manifesto com as chaves e as impressões com chave novas; fecha o banco antigo, troca o arquivo num `rename`, que é o momento da troca, e só então põe o cabeçalho novo no lugar). `settle` e `settle_from_next`, chamados por `Workspace::unlock` e `recover`, terminam ou descartam uma troca interrompida: se o banco ainda abre com a chave antiga, a troca nunca passou do primeiro `rename` e é descartada; se só abre com a do cabeçalho novo, ela é terminada. `recover` aceita a frase antiga ou a nova nesse intervalo. Um cofre que já sincronizou (com chave de aparelho) é recusado nesta versão.
- Testes: em `crates/qn-crypto/tests/zero_knowledge.rs`, `rotating_the_master_key_replaces_the_whole_tree` e `rotating_the_master_key_refuses_a_wrong_password_or_key`; em `crates/qn-store/tests/store.rs`, `export_rekeyed_copies_everything_under_the_new_key_only` (a cópia não tem o texto às claras, não abre com a chave antiga, o original continua intacto e a versão do esquema vem junto); em `crates/qn-core/src/rotation.rs`, `the_whole_key_tree_changes_and_everything_still_opens` (notas, chaves antigas de nota, anexos e manifesto abrem sob a chave nova; a identidade, a chave do banco e a frase mudam; a frase antiga não abre nada), `a_change_cut_after_the_database_moved_is_finished_at_unlock` (com a senha, a frase nova e a frase antiga), `a_change_cut_before_the_database_moved_is_dropped`, `a_cancelled_or_restarted_change_leaves_its_phrase_useless`, `a_password_changed_meanwhile_drops_the_change` e `a_vault_that_has_synced_is_refused_for_now`. Três sabotagens de propósito (não embrulhar de novo as chaves das notas, as dos arquivos ou o manifesto) foram pegas pelos testes.
- Revisão do PR (Kody): se a limpeza dos arquivos de diário do banco (`-wal`, `-shm`) falhasse antes da troca do arquivo, o cofre aberto ficava com um banco vazio na memória e as escritas seguintes se perdiam sem aviso. Agora qualquer falha antes do `rename` devolve o cofre ao banco original, e enquanto o arquivo é trocado o cofre segura um substituto que recusa toda escrita (`Store::closed`, com `query_only`), para nada se perder em silêncio. Testes `a_failure_before_the_database_moves_keeps_the_original_in_use` e `a_closed_store_refuses_every_write`, com as duas sabotagens pegas.

## [v0.9.25] - 2026-12-04

### Em linguagem simples

#### Preparação

- **Primeiro passo para trocar a chave mestra da conta.** Hoje, se alguém copiar a sua chave mestra, trocar a senha não adianta: a senha só tranca de novo a mesma chave. A solução escolhida é a troca completa: chave mestra, identidade e frase de recuperação novas, com as suas notas e compartilhamentos levados para a conta nova. Esta versão traz a primeira parte, no servidor: uma conta antiga pode ser encerrada de vez, a pedido assinado por ela mesma. O servidor desconecta todos os aparelhos dela, apaga o que guardava da conta (notas cifradas, cabeçalhos, convites que esperavam por ela) e passa a recusá-la; quem tinha uma nota compartilhada por essa conta fica com a sua cópia, só para leitura, como depois de qualquer remoção, e o que ela já tinha enviado a outras pessoas continua com elas. A troca em si, no app, chega nas próximas versões.
- **Atualize o servidor e todos os aparelhos juntos.** O servidor e o app passam a falar a versão 4 do protocolo; um aparelho com versão anterior do app não conecta a um servidor atualizado, e vice-versa, até os dois estarem na mesma versão.

#### Correções

- **Quem é convidado de novo para uma nota volta a recebê-la sempre.** Se você era removido de uma nota compartilhada e convidado de novo logo em seguida, às vezes o seu aparelho ficava com a nota parada: as edições novas não chegavam e aparecia "não permitido" sem motivo. Agora o aparelho volta a seguir a nota assim que o convite chega, e uma recusa antiga do servidor não aparece mais como erro.

### Adicionado

- Achado 8 do modelo de ameaças, parte 1 (encerrar a conta antiga). `crates/qn-sync-proto`: `ClientMsg::CloseAccount { signature }`, assinatura Ed25519 da identidade sobre `account_close_bytes(conta)` (domínio `account-close`); `ErrorCode::AccountClosed`; `ServerMsg::AccountClosed`; `PROTOCOL_VERSION` 4. `crates/qn-crypto/src/sync.rs`: `Identity::sign_account_close`. `crates/qn-sync-server/src/repo.rs`: `Repo::is_closed`, `owned_docs` e `close_account` (devolve `ClosedAccount` com os aparelhos revogados e, por nota apagada, os membros que a seguiam; `None` se a conta já estava encerrada); `register_device`, `create_doc`, `set_member` e `push_envelope` respondem `RepoError::Closed` para uma conta encerrada. `crates/qn-sync-server/src/pg.rs`: migração 5 (`qn_accounts.closed_at`); `close_account` numa só transação, com a cerca do servidor único, revoga os aparelhos e apaga cabeçalhos, as notas da conta (atualizações, membros e a nota), as participações dela em notas de outros e a caixa de entrada, mantendo os envelopes que ela enviou; as notas são travadas (`FOR UPDATE`) antes de apagar, o que espera uma gravação já em curso e segura a seguinte, e uma gravação que encontre a nota já apagada recebe "no such doc" em vez de deixar atualização órfã; a conferência de conta encerrada em `set_member` e `push_envelope` corre sob o mesmo cadeado dos contadores, para não cruzar com o encerramento. `crates/qn-sync-server/src/conn.rs`: confere a assinatura pela identidade guardada da conta (`verify_strict`); segura a vez de cada nota da conta, em ordem, enquanto ela é apagada; avisa com `Revoked` quem seguia cada nota apagada; responde `AccountClosed` e fecha a sessão, e encerra as outras sessões da conta, que recebem `AccountClosed` em vez de "aparelho revogado"; login, convite e envelope para uma conta encerrada recebem `AccountClosed`. `crates/qn-core/src/sync.rs`: texto do erro novo.
- Testes em `crates/qn-sync-server/tests/server.rs`, na memória e no banco (Postgres 16 e pgrust 0.4 localmente; Postgres 18 e pgrust no CI): `account_closing` (assinatura de outra pessoa recusada sem derrubar a sessão; o outro aparelho é avisado e cai; quem seguia a nota recebe `Revoked`; nem aparelho conhecido nem aparelho novo entram; convite e envelope para a conta encerrada recusados; a nota apagada some; o envelope que a conta enviou antes continua com quem o recebeu), `closing_twice_at_once` (dois aparelhos encerram ao mesmo tempo: um encerra, o outro ouve que já estava encerrada, os dois caem) e `closing_is_refused_the_second_time_*` (no repositório).

### Corrigido

- Teste instável achado na verificação completa (`someone_shared_after_a_key_change_reads_the_whole_note`, em `crates/qn-sync-client/tests/e2e.rs`, falhava sob carga). Depois de um `Revoked`, o poll pedia a nota de novo; o servidor respondia `Forbidden`, e a nota ficava para sempre em `targets` sem ser seguida: o convite seguinte só a tirava da espera, e ela nunca era pedida outra vez. `crates/qn-core/src/sync.rs`: `SyncSession` guarda quando cada pedido de nota saiu (`subscribing`, contado por `unparks`); uma recusa com nota tira a nota de `targets` e de `caught_up`, e a põe em espera só se nenhum convite chegou depois do pedido. A recusa não vira erro na tela quando é antiga ou quando a nota foi removida para nós. Teste determinístico `a_refused_subscription_is_followed_again_after_an_invite`, com a recusa chegando antes e depois do convite (duas sabotagens pegas); a suíte ponta a ponta passou cinco vezes seguidas depois da correção.

## [v0.9.24] - 2026-12-03

### Em linguagem simples

#### Correções

- **Quem só pode ler uma nota compartilhada não consegue mais escrever nela, nem com a ajuda do servidor.** Leitor e editor recebem a mesma chave da nota, então até aqui quem impedia o leitor de escrever era só o servidor. Agora cada edição sai assinada por quem a escreveu, e a edição de um editor leva junto uma "carteirinha" assinada por você, como responsável pela nota, que vale só para aquela nota, aquela chave e aquela pessoa. Os aparelhos aceitam uma edição só se ela vier de você ou trouxer a sua carteirinha; uma edição sem assinatura, sem carteirinha, com carteirinha feita por outra pessoa ou mexida no caminho fica de fora, e a nota segue sincronizando. Ao mudar o papel de alguém, a nota troca de chave, para que a carteirinha de quem virou leitor não valha mais. Notas compartilhadas antes desta versão passam para uma chave assinada na primeira sincronização do seu aparelho; o que foi escrito antes disso continua legível como histórico. Cada edição fica uns 130 bytes maior (uns 260 quando é de um editor).
- **Atualize todos os aparelhos.** Uma versão anterior do app não lê as edições assinadas nem a nova troca de chave; até ser atualizada, as edições novas das notas compartilhadas não aparecem nela, e as edições que ela enviar a uma nota já assinada ficam de fora.
- **Limites que ficam.** Com um servidor desonesto, alguém que tenha uma chave antiga da nota, de antes da troca para a chave assinada, ainda consegue acrescentar uma edição sem assinatura a essa parte antiga do histórico; e um ex-editor consegue acrescentar uma edição sob uma versão antiga da chave para a qual ainda tem carteirinha. Um servidor honesto recusa as duas, porque não aceita edições seladas com chave mais velha que a última troca.

### Corrigido

- Achado 1 do modelo de ameaças (o papel de leitor dependia só do servidor). `crates/qn-crypto/src/signed.rs` (novo): `sign_edit` envolve o texto do CRDT em `qns\x01 ‖ tipo ‖ autor (X25519 e Ed25519) ‖ assinatura Ed25519 ‖ tamanho da carteirinha ‖ carteirinha ‖ dados`, com a assinatura cobrindo nota, versão da chave, id da atualização, a identidade inteira do autor, a carteirinha e os dados (domínio `sync/signed-edit`); `open_signed` devolve `Legacy` para texto sem o prefixo e confere autor e carteirinha. `EditorPass` (128 bytes: dono e assinatura sobre `note/editor-pass`, nota, versão e as duas chaves do editor) vale para uma nota, uma versão e um editor. `crates/qn-crypto/src/epoch.rs`: `KeyEpoch::create_signed` marca a época como assinada (`signed`, dentro da assinatura do dono) e leva as carteirinhas dos editores lacradas sob a chave nova (`passes`, domínio `note/editor-passes`); `editor_passes` abre e confere cada uma; épocas antigas não ganham campo novo no JSON. `crates/qn-core/src/edits.rs` (novo): `signed_from` (a primeira versão da chave que só aceita edições assinadas, que só desce), `sign_outgoing` (a edição de um editor espera enquanto falta a carteirinha da chave em uso) e `check_incoming` (sem assinatura, sem carteirinha, carteirinha de outro dono ou assinatura quebrada: pulada com aviso, cursor adiante). `crates/qn-core/src/sync.rs`: envio e compactação assinam; o recebimento confere antes de importar; o convite leva `signed_from` e a carteirinha do editor dentro do envelope selado pelo dono; a época aplicada ensina `signed_from` e entrega a carteirinha; o Ack de uma época nossa assinada já baixa `signed_from` no próprio aparelho; `set_member_role` troca a chave quando o papel muda (e recusa enquanto a lista de membros não foi lida); `signing_owed` passa uma nota compartilhada antiga para uma chave assinada uma vez, depois de a lista estar lida. `crates/qn-core/src/manifest.rs` e `workspace.rs`: `signed_from` e a carteirinha vão aos outros aparelhos da conta pelo manifesto, conferidos de novo ao chegar; uma nota criada agora começa assinada desde a chave 1.
- Testes: em `signed.rs`, uma edição só abre como foi assinada (outra nota, versão ou id, nome roubado, metade do nome trocada, cada corte, bytes a mais), uma carteirinha só vale para a sua nota, versão e editor, e texto antigo e tipos desconhecidos; em `epoch.rs`, `a_signed_epoch_carries_passes_only_for_its_editors`; os ataques `a_reader_holding_the_note_key_cannot_write_as_an_editor`, `a_real_edit_cannot_be_replayed_under_another_id_note_or_key` e `signed_plaintexts_fail_closed_under_fuzz` (2.000 entradas; o fuzz achou que a metade X25519 do autor ficava fora da assinatura, e isso foi fechado antes do PR) em `crates/qn-crypto/tests/ataques.rs`; em `crates/qn-core/src/sync.rs`, `a_note_made_now_takes_only_edits_its_owner_allowed`, `unsigned_updates_are_taken_only_under_keys_from_before_the_switch`, `a_shared_note_from_before_moves_to_a_signed_key_with_passes_for_editors_only`, `an_editors_edits_go_with_the_owners_pass_and_wait_without_it` e `a_pass_from_the_manifest_is_kept_only_if_it_holds`; e o ponta a ponta `a_reader_and_a_dishonest_server_cannot_slip_an_edit_into_a_note` em `crates/qn-sync-client/tests/e2e.rs`, com servidor real que grava direto no registro uma edição assinada pelo leitor, uma sem assinatura e uma sob chave nunca anunciada: o dono e a editora deixam as três de fora e a edição da editora continua chegando. Seis sabotagens de propósito nas conferências novas foram pegas pelos testes. Dois testes antigos de papel foram ajustados à troca de chave na mudança de papel.
- Recompartilhar alguém cuja remoção foi feita em outro aparelho da conta, sob uma chave que ainda não chegou ao servidor (o aparelho manda uma troca de chave por vez, e agora a mudança de papel também troca a chave), entregava uma chave mais velha que a remoção e o compartilhamento se perdia sem aviso. `share_note` agora recusa com uma mensagem clara até essa chave chegar (`sharing_again_waits_for_the_key_of_a_removal_made_on_another_device`, com sabotagem pega). O ponta a ponta `a_role_confirmed_after_a_removal_does_not_outrank_another_devices_new_share` passou a fazer a remoção e o novo compartilhamento no notebook, e continua provando que um papel decidido antes da remoção não passa por cima do compartilhamento feito depois.
- Revisão do PR (Kody): em `set_member_role`, o papel novo e o pedido ao servidor eram gravados antes da troca de chave; se a troca falhasse, o papel ficava mudado sem chave nova (um editor novo sem carteirinha, um leitor novo ainda com a dele). Agora, se a troca de chave falhar, o papel e a fila de pedidos voltam como estavam, numa só transação, e o erro sobe (`a_role_change_whose_key_change_fails_is_undone`, com falha forçada na gravação da chave e sabotagem pega). Segunda rodada do Kody: uma troca de chave devida que falha numa nota não interrompe mais o `sync_poll`; fica devida e o próximo poll tenta de novo (`an_owed_key_change_that_fails_does_not_stop_the_poll`), e o mesmo vale para a passagem de uma nota antiga à chave assinada (`moving_a_note_to_a_signed_key_that_fails_does_not_stop_the_poll`).
- Revisão do PR (CodeRabbit), cinco caminhos pelos quais uma carteirinha podia sobreviver a um rebaixamento ou uma nota podia ser enganada, todos fechados antes de mesclar: (1) compartilhar de novo como leitor com quem é editor agora troca a chave, como a mudança de papel (`sharing_again_as_a_reader_with_an_editor_changes_the_key`); (2) um compartilhamento ainda a caminho, selado de novo sob uma chave mais nova, nunca leva mais que o papel atual da pessoa, então não dá carteirinha para a chave criada pelo rebaixamento (`a_role_change_waits_for_a_share_still_on_its_way`, ampliado); (3) a troca de chave devida a uma mudança de papel fica guardada (`role_rekeys`, na mesma transação do papel) até o servidor guardar a época; se ela perder para a época de outro aparelho da conta, que pode ainda trazer a carteirinha antiga, a chave troca de novo por cima da vencedora, depois de lê-la (`a_role_change_whose_key_change_lost_changes_the_key_again`); (4) a passagem de notas antigas para chave assinada espera a lista de membros da conta estar lida (`moving_a_note_to_a_signed_key_waits_for_the_list`); (5) um convite para uma nota que o cofre já tem só vale se vier do dono dela, e as próprias notas não aceitam convite (`an_invite_to_a_note_here_counts_only_from_its_owner`). Também: uma época assinada lida de novo depois de uma leitura interrompida ainda chega ao manifesto (`a_signed_epoch_read_again_still_reaches_the_manifest`), e o limite do ex-editor passa a ser descrito pela versão da chave, não pela data. Cada correção tem sabotagem pega pelo teste.

## [v0.9.23] - 2026-12-03

### Em linguagem simples

#### Correções

- **Quem você convida depois de tirar alguém lê a nota inteira.** Quando você tirava alguém de uma nota compartilhada, a nota trocava de chave, e quem você convidava depois recebia só a chave nova: o que tinha sido escrito antes da troca ficava ilegível para essa pessoa. Agora o convite leva também as chaves antigas, cada uma trancada dentro da chave nova, e a pessoa lê todo o histórico, como em qualquer documento compartilhado. Quem já tinha algumas dessas chaves (alguém convidado de novo) fica com as que já tinha e recebe só as que faltam. Um convite cujas chaves antigas foram mexidas no caminho é recusado inteiro, sem gravar nada, e continua aberto para um convite bom. Quem já tinha aceitado um convite de uma versão anterior do app recupera o histórico no próximo convite: o app relê a nota desde o começo. Fica um limite: numa nota que trocou de chave algumas centenas de vezes, o convite leva só as chaves mais recentes, para caber no tamanho que o servidor aceita, e a parte mais antiga do histórico fica de fora.
- **Abrir vários cofres ao mesmo tempo logo ao iniciar não falha mais.** Num teste do CI, de vez em quando um cofre não abria com a mensagem de que a cifra do banco ainda não estava pronta. A causa era uma corrida dentro da biblioteca de banco cifrado: na primeira vez que o app a usa, ela se prepara em duas etapas, e uma segunda abertura que chegasse entre as duas encontrava a cifra ainda sem iniciar. Agora o app espera a biblioteca terminar de se preparar uma vez, antes da primeira abertura, e só então abre cofres.

### Corrigido

- Quem entra depois de uma troca de chave não lia o histórico. `crates/qn-crypto/src/note.rs`: `NoteKey::seal_older` e `open_older` lacram uma versão mais antiga da chave da nota sob a versão mais nova (XChaCha20-Poly1305, AAD `note/older-key` com o id da nota, a versão que lacra e a versão lacrada; só uma versão estritamente mais antiga é aceita). `crates/qn-core/src/sync.rs`: `SharePayload.older` (opcional, `serde(default)`, então convites de versões anteriores continuam abrindo) leva todas as chaves antigas que o cofre do remetente tem; `accept_share` abre todas antes de gravar qualquer coisa (`open_older_keys`, com limite de 4096 chaves e recusa de versão repetida ou de chave que não abre) e grava só as versões que o cofre ainda não tem, sem nunca trocar uma chave já guardada. Testes: `an_invite_after_a_key_change_hands_over_the_older_keys`, `an_invite_whose_older_keys_were_changed_is_refused_and_stays_open` e `an_invite_without_older_keys_still_opens` em `sync.rs`; os ataques `an_older_key_sealed_under_the_newest_opens_only_as_itself` (etiqueta trocada, outra nota, outra chave, estranho, cada bit invertido, cada corte, confusão com edição e metadado) e `random_bytes_never_open_as_an_older_key` (2.000 entradas aleatórias) em `crates/qn-crypto/tests/ataques.rs`; e o ponta a ponta `someone_shared_after_a_key_change_reads_the_whole_note` em `crates/qn-sync-client/tests/e2e.rs`, com servidor real: Dani, convidada depois de a Bia sair, lê o texto escrito antes da troca, escreve e é lida; a Bia, convidada de novo, lê a versão mais nova. Revisão do PR (CodeRabbit): `share_payload` põe as chaves antigas da mais nova para a mais velha e para antes de passar de `MAX_SMALL_BLOB` (64 KiB), o limite do servidor para um envelope, que de outro modo seria recusado depois da concessão e deixaria a pessoa dentro sem chave (teste `an_invite_with_a_long_key_history_fits_the_envelope_limit`, 600 versões); e, quando um convite preenche chaves que faltavam, `accept_share` volta o cursor da nota a zero no cofre, antes de gravar qualquer chave (uma gravação interrompida no meio deixa o convite aberto e a nova tentativa, com uma chave ainda faltando, volta o cursor de novo), e o próximo `sync_poll` segue a nota de novo desde o começo do registro (`reread_wanted`), para que edições puladas sob uma chave que não havia, por exemplo depois de um convite de versão anterior do app, sejam lidas (teste `older_keys_from_a_later_invite_read_the_log_again`).
- Teste instável do desktop no CI (`apps/desktop/src-tauri/tests/cloud.rs`). O log do CI mostrou `sqlcipherCodecAttach: sqlcipher not initialized`: no SQLCipher 4.20, `sqlite3_initialize` marca a biblioteca como iniciada e solta o mutex antes de rodar `sqlcipher_extra_init`, então uma segunda linha que abre um banco nesse intervalo recebe erro no `PRAGMA key`. `crates/qn-store/src/lib.rs`: `sqlcipher_ready` (um `OnceLock` por processo) abre um banco em memória, aplica uma chave e lê `sqlite_master` até dar certo (até 200 tentativas de 10 ms), e `Store::open` e `Store::open_in_memory` passam por ele antes de tudo, em Rust seguro. Revisão do PR (Kody e CodeRabbit): só o sucesso fica guardado; uma falha volta a ser tentada na abertura seguinte, uma linha de cada vez (`ready_with`, teste `a_start_up_that_failed_is_tried_again`). Teste `crates/qn-store/tests/primeira_abertura.rs`: 20 processos novos, cada um abrindo 16 cofres ao mesmo tempo na primeira abertura. A janela é curta e não se abriu numa máquina local de 4 núcleos nem antes da correção (200 de 200 rodadas verdes), então o teste guarda o comportamento mas não prova a corrida; a prova é o log do CI.

## [v0.9.22] - 2026-12-03

### Em linguagem simples

#### Correções

- **Quem você convida aparece em todos os seus aparelhos.** Antes, a lista de pessoas com acesso a uma nota compartilhada ficava só no aparelho onde você fez o convite. Se o outro aparelho trocasse a chave da nota (por exemplo, ao tirar alguém), a pessoa convidada no primeiro ficava sem a chave nova e perdia o acesso sem ninguém perceber. Agora cada convite, remoção e mudança de papel vai junto com a nota, assinado por você, e todos os seus aparelhos chegam à mesma lista. Dois aparelhos decidindo ao mesmo tempo não apagam a decisão um do outro; se os dois mudarem o papel da mesma pessoa ao mesmo tempo, vale o mais restrito (só leitura). Uma decisão que não traz a sua assinatura é ignorada. Uma mudança de papel só aparece nos outros aparelhos depois que o servidor a aplicou, e volta a ser enviada se a conexão cair no meio. Se um aparelho troca a chave sem saber de um convite feito em outro, ele mesmo entrega a chave nova a essa pessoa assim que fica sabendo. Fica um limite: tirar alguém exige conexão, mas, se a conexão cair antes de a remoção chegar ao servidor, os outros aparelhos só a recebem quando esse aparelho volta a se conectar; até lá, uma troca de chave feita em outro aparelho ainda inclui a pessoa, e a remoção, quando chega, a tira da lista na troca seguinte.

### Corrigido

- Achado 15 do modelo de ameaças. `crates/qn-crypto/src/members.rs`: `MemberEvent` (convite, remoção, papel), assinado com a identidade Ed25519 do dono; o código de convite tem de nomear a conta do evento. `crates/qn-core/src/manifest.rs`: o manifesto da nota leva `members`, uma lista que só cresce. `crates/qn-core/src/sync/members.rs`: `project_members` aplica as decisões à lista local (a pessoa está dentro enquanto o convite mais novo entregou uma chave pelo menos tão nova quanto a remoção mais nova) e `backfill_members` passa a lista de cofres antigos ao manifesto uma vez. `unshare_note` espera ter lido o manifesto antes de trocar a chave.
- Revisão do PR (CodeRabbit). Cada decisão tem a própria entrada no manifesto (`a{versão}.{seq}.{id}`, `r{versão}`, `o{versão}.{seq}.{id}`), e convite e papel levam um `seq` assinado, um a mais que o maior lido sobre a pessoa: o papel vale pela decisão mais nova (um convite depois de uma mudança de papel traz o próprio papel) e, no empate, o mais restrito. A mudança de papel fica numa fila (`pending_roles`), é reenviada a cada conexão e só vai ao manifesto no `Granted` do servidor (`role_applied`). O convite vai ao manifesto antes de gravar o `Granted` local, para que uma falha seja repetida pela próxima conexão, e um envelope selado de novo sob chave mais nova registra essa chave no `Sent`. Uma época de outro aparelho que deixa alguém de fora não grava mais uma remoção assinada: o aparelho guarda `members_left_out` só para si, e quem fez a época (`epoch_made`) entrega a chave nova a quem ela deixou de fora sem decisão do dono (`reshares_owed`). A projeção lê a lista de cada nota uma vez, avança a chave de quem recebeu um convite mais novo (`raise_member_since`) e não sobrescreve o papel de uma mudança ainda a caminho. A primeira passagem de cofres antigos não sobrescreve decisões já assinadas e, para um convite a caminho a quem já era membro, registra o papel anterior. Uma falha ao gravar os efeitos de uma época deixa o cursor antes dela (`check_epoch`/`apply_epoch`). A repetição de uma remoção cuja época perdeu não leva a remoção de quem foi convidado de novo depois dela. Revisão do Kody: a confirmação de uma mudança de papel fixa a entrada do manifesto (`seq`, `id`) antes de gravá-la, então uma confirmação repetida ou interrompida regrava a mesma entrada em vez de criar uma decisão nova, e um convite à mesma pessoa tira da fila a mudança de papel ainda a caminho, para que ela não volte depois e desfaça o convite (testes `a_role_confirmation_cut_short_records_one_decision` e `a_share_replaces_a_role_change_still_on_its_way`). Segunda rodada do CodeRabbit: quando o servidor guarda uma época nossa, quem foi listado aqui depois de ela ser montada e antes dessa resposta, e não está nela, também passa a receber a chave nova (`owe_missed_by_epoch`; teste `someone_listed_while_our_epoch_was_on_its_way_gets_its_key`). Terceira rodada do CodeRabbit: o papel vale pela decisão mais nova entre todos os convites e mudanças de papel, seja qual for a chave que cada convite entregou (a chave do convite mais novo só decide quem está dentro; teste `concurrent_shares_take_the_newest_key_and_the_narrower_role`); o envelope selado de novo sob chave mais nova é registrado com o `seq` do próprio convite (`PendingShare.recorded_seq`, `record_member_added_seq`), sem passar à frente de uma mudança de papel feita depois, e um convite concedido por uma versão antiga do app, sem esse registro, entra com `seq` 0 (teste `an_envelope_under_a_newer_key_keeps_a_later_role_change`); uma mudança de papel feita depois de um convite cujo envelope ainda está a caminho continua na fila até o servidor aplicá-la (teste `a_role_change_after_a_granted_share_still_goes_on_reconnect`); e a primeira passagem de cofres antigos só pula quem já tem convite ou remoção assinados, grava o convite com `seq` 0, abaixo de qualquer mudança de papel assinada, e uma entrada sem assinatura válida não decide nada. Convidar e mudar papel passam a esperar, como já esperava a remoção, que o aparelho tenha lido a lista da conta no manifesto (`members_read`), para que a decisão nova seja numerada depois das que outro aparelho já gravou (teste `a_share_waits_for_the_list_and_then_outranks_another_devices_role_change`). Uma falha do cofre ao procurar o dono da nota enquanto chega uma época não é mais tomada por época inválida: o cursor fica antes dela e ela é lida de novo (`check_epoch` recebe o dono já lido; teste `an_epoch_whose_owner_lookup_fails_is_read_again`). Revisão do Kody: uma mudança de papel nova para a mesma pessoa não descarta outra que o servidor já aplicou e cujo registro ficou pela metade; a antiga é terminada primeiro com o próprio papel, e o próximo `seq` conta as entradas já fixadas, então nenhuma decisão nova cai no mesmo `seq` (testes `a_newer_role_change_gets_its_own_entry_after_one_cut_short` e `a_share_is_numbered_after_a_role_change_cut_short`). Quarta rodada do CodeRabbit: a mudança de papel assinada leva também a versão de chave sob a qual foi decidida (a mais nova que o aparelho conhecia, ou a de um convite que ele leu), e, quando um convite traz a pessoa de volta depois de uma remoção, só contam para o papel as decisões sob a chave dessa remoção ou mais nova; assim, um papel decidido antes da remoção num aparelho não vence o convite feito depois em outro aparelho que ainda não tinha lido aquelas decisões, e o manifesto concorda com o servidor (teste `decisions_from_before_a_removal_do_not_outrank_a_later_share`). Uma mudança de papel feita enquanto um convite à mesma pessoa espera a resposta do servidor também espera, nesta conexão e na próxima, e só sai depois do envelope desse convite: a concessão retida atrás de uma troca de chave nossa não chega mais depois de um rebaixamento e devolve o papel antigo (`roles_held`, `roles_released`; teste `a_role_change_waits_for_a_share_still_on_its_way`). Quando o servidor guarda uma época nossa, só uma remoção a caminho na mesma nota deixa alguém de fora de propósito; uma remoção da mesma pessoa em outra nota não a deixa mais sem a chave nova desta (teste `a_removal_on_another_note_does_not_leave_someone_out_of_this_one`). O teste da primeira passagem de cofres antigos confere também o papel gravado na lista local depois da projeção. A mudança de papel guarda, ao entrar na fila, a versão da chave sob a qual foi decidida; uma confirmação que chega depois de uma remoção não a registra mais sob a chave nova, onde passaria à frente de um convite feito depois da remoção (teste `a_role_confirmed_after_a_removal_keeps_the_key_it_was_decided_under`). Quinta rodada do CodeRabbit: um código de convite estragado só invalida os convites da entrada, não a remoção e as mudanças de papel assinadas para a mesma conta (`a_spoiled_share_code_does_not_hide_a_removal`); o papel mostrado na lista e a concessão na fila são gravados numa só transação (`queue_role_with`, `a_role_change_shown_here_and_its_grant_are_saved_together`); o reenvio automático da chave nova espera uma mudança de papel ainda não confirmada e depois leva o papel confirmado (`a_share_owed_by_our_epoch_waits_for_a_role_change_on_its_way`); a remoção só vai ao manifesto junto com a troca de chave que a carrega: uma lista `removals_to_record` é gravada na mesma transação e escrita no manifesto logo depois, a cada `sync_poll` e antes de `project_members` (`a_removal_not_yet_in_the_manifest_is_written_before_it_is_applied`); quem cada época de outro aparelho nosso recebeu fica guardado (`epoch_kept:{nota}`), e um convite sob chave mais antiga lido depois dessa época continua de fora como se tivesse chegado antes (`another_devices_epoch_keeps_out_a_share_read_after_it`); e uma época nossa relida do log antes do Ack (perdido com a conexão) é reconhecida pela fila de saída e não tira ninguém, e o Ack depois deve a chave a quem entrou na lista no meio-tempo (`our_epoch_read_back_before_its_answer_takes_no_one_off`). Uma mudança de papel decidida antes de uma remoção feita depois nunca mais é enviada ao servidor, nem quando outro aparelho convidou a pessoa de novo e ela voltou à lista: enviada aí, devolveria no servidor um papel que o convite novo não deu (`role_outlived`; teste `a_role_change_from_before_a_removal_is_not_sent_after_it`). Dois testes de ponta a ponta, com servidor real e um relé que segura o tráfego: dois aparelhos do dono, a confirmação de uma mudança de papel atrasada até depois da remoção e do convite novo feito no outro aparelho, em duas rodadas (o papel antigo mais amplo e depois mais restrito que o do convite novo), e o papel final conferido nas duas listas e no servidor (`a_role_confirmed_after_a_removal_does_not_outrank_another_devices_new_share`); e um convite de editor retido atrás de uma troca de chave, um rebaixamento a leitor feito depois e a conexão perdida antes de tudo sair, com o servidor terminando com a pessoa como leitora (`a_downgrade_after_a_share_held_behind_a_key_change_ends_as_reader_on_the_server`). O relé de teste ganhou um portão para cada sentido e um corte de conexão, e o repositório em memória do servidor, `roles_of`, para os testes lerem o papel que o servidor aplica. Revisão do Kody: uma falha ao gravar no manifesto as remoções pendentes não interrompe mais o `sync_poll` inteiro (edições, concessões e trocas de chave seguem, e o próximo poll tenta de novo); só o reenvio automático da chave nova espera, porque lê do manifesto quem está dentro e ainda contaria a pessoa removida (teste `a_removal_that_cannot_be_recorded_does_not_hold_up_the_poll`). E, achado ao testar a variante pedida pelo CodeRabbit (Bia já editora, compartilhada de novo e rebaixada): ao aceitar um segundo convite de uma nota que já segue, o aparelho dela não troca mais o papel que o servidor deu (`Subscribed`/`Access`) pelo papel selado no envelope, que pode ser anterior ao rebaixamento; o papel do envelope só vale para nota nova ou depois de uma remoção, até o servidor dizer (testes `an_invite_to_a_note_already_followed_keeps_the_role_the_server_gave` e `a_downgrade_of_an_editor_shared_again_behind_a_key_change_ends_as_reader`).
- Testes: em `crates/qn-core/src/sync/members.rs`, convite, remoção e papel decididos em outro aparelho, remoção que não tira quem foi listado com chave mais nova, remoção que vale mesmo sem convite registrado (`a_removal_with_no_recorded_share_still_takes_them_off`), decisão assinada por outra conta, para outra versão ou arquivada sob outra conta (nenhuma muda nada), e a passagem única de cofres antigos; da revisão, `a_later_share_replaces_an_earlier_role_change`, `decisions_made_at_once_are_all_kept`, `a_newer_share_moves_the_listed_key_forward`, `a_role_change_is_recorded_only_once_the_server_applies_it`, `someone_left_out_of_an_epoch_stays_out_until_shared_again`, `a_share_our_own_epoch_missed_is_owed_the_newest_key` e `the_first_run_keeps_signed_decisions_and_skips_shares_on_their_way`; em `crates/qn-core/src/sync.rs`, `another_devices_epoch_keeps_people_out_here_without_a_manifest_removal`, `someone_our_own_epoch_missed_gets_the_newest_key` e `a_share_after_a_lost_removal_wins_over_its_retry`; em `crates/qn-crypto/src/members.rs`, `a_decision_verifies_only_as_it_was_signed`; e o ponta a ponta `a_share_made_on_one_device_survives_a_key_change_on_another` em `crates/qn-sync-client/tests/e2e.rs`.

## [v0.9.21] - 2026-12-03

### Em linguagem simples

#### Novidades

- **Disco cifrado em Rust.** Uma peça nova, `qn-disco`, passa a ser o único lugar onde o app pode deixar um arquivo no disco por um tempo (uma exportação grande sendo montada, uma página renderizada). Tudo entra cifrado, com uma chave que só existe na memória e morre quando o cofre fecha: o que sobrar no disco depois de uma queda é ruído, e o app tenta apagar a pasta ao fechar e de novo ao abrir (só as sobras do próprio cofre); um arquivo que não sair na hora fica onde está, cifrado, e a próxima abertura tenta de novo. Uma cópia que você escolhe salvar fora do cofre, como um PDF em Downloads, não passa por ele: sai sem cifra, depois de um aviso. Duas janelas abertas no mesmo cofre têm cada uma a sua sessão, e uma nunca apaga os arquivos da outra. Testamos com ataques (um byte trocado, um pedaço cortado, trocado de lugar, trocado com o de outro arquivo ou repetido, um arquivo que diz ter zero pedaços, o arquivo de outra sessão, links comuns e físicos e um pipe plantados para fazer o app apagar, sobrescrever ou travar em arquivos de fora da pasta, a pasta trocada por um link depois de aberta) e com carga (2.000 arquivos gravados e lidos por 8 linhas ao mesmo tempo; 64 MiB gravados em cerca de 0,2 s). Nenhum ataque passou.
- **Nada em claro na pasta do cofre.** Um teste novo escreve uma nota, anexa um PDF, busca, grava no disco cifrado e depois procura o texto em todos os arquivos da pasta do cofre, com ele aberto e depois fechado. Não acha nada.

#### Correções

- Fechamos o achado 14 do modelo de ameaças, nas quatro frentes:
  - **Memória:** o modo de segurança de memória do SQLCipher agora fica ligado, e o cache do banco caiu para 512 KiB. Medimos num cofre de 16 MiB: abrir passou de 34 para 47 ms, buscar de 30 para 41 ms e salvar a cada tecla de 26 para 36 ms, cerca de 40% a mais e imperceptível no uso. A medição anterior, de 3,4 vezes, vinha de testes que só abrem e fecham bancos. Um teste de ataque lê a memória do próprio processo procurando o texto e a chave: depois de fechar o cofre, nenhuma cópia; a chave em texto nunca aparece, nem com o cofre aberto. Fica o limite que vem do próprio funcionamento: com o cofre aberto, as páginas em uso estão decifradas na memória.
  - **Despejos de memória:** uma queda do app, ou de um programa que ele inicia (o motor do Quarkdown, o modelo local), não faz mais o sistema gravar arquivo de despejo com a chave ou o texto das notas: o limite fica em zero e não pode ser subido de novo, quando o sistema aceita a mudança (se recusar, o app avisa no registro e esse limite não vale). Há um limite: quando o sistema entrega as quedas a um programa coletor (systemd-coredump, apport), é o coletor quem decide o que guarda. O próprio app continua protegido, porque o sistema não entrega nada de um processo marcado como não despejável, e o app se marca assim ao iniciar (se o sistema recusar a marcação, o app avisa no registro e essa proteção não vale); para os programas que ele inicia, a decisão fica com o coletor.
  - **Janela sem perfil:** a janela do app não guarda mais cache, cookies nem armazenamento do navegador no disco.
  - **Cópia sem cifra só com aviso:** salvar a cópia de um PDF em Downloads agora pede confirmação e explica que ela sai do cofre sem cifra; o arquivo salvo só pode ser lido pelo seu usuário. A exportação de referências também avisa. A seleção do quadro copiada para a área de transferência ainda não avisa.
- O disco cifrado nunca impede o cofre de abrir: se a pasta de rascunho não abrir, o cofre abre assim mesmo e só o que precisar do rascunho avisa o motivo, sem nunca cair para arquivos em claro.
- O aviso antes de salvar a cópia de um PDF some quando você troca de nota, para não salvar o anexo da nota anterior por engano.
- O cabeçalho do cofre agora é gravado até o disco antes de substituir o anterior, então uma queda de energia no meio não deixa um cabeçalho vazio no lugar.

### Adicionado

- `crates/qn-disco`: `Disco::abrir`, `gravar`, `ler`, `apagar`. Cada arquivo leva um id aleatório de 16 bytes e é cortado em pedaços de 1 MiB, cada um selado com XChaCha20-Poly1305 sob uma `Key32` da sessão, com o id, a posição e o total nos dados associados. Cada disco aberto é uma sessão, numa pasta própria com uma trava (`flock`) segura enquanto ele vive; ao abrir, apaga só sessões cuja trava ninguém segura. A pasta é achada uma vez pelo caminho real e dali em diante tudo passa pela pasta aberta (`openat`, `renameat`, `unlinkat` via `rustix`), sem seguir link (`O_NOFOLLOW`), sem travar em pipe (`O_NONBLOCK`) e sem sobrescrever arquivo com outro nome em outro lugar (`st_nlink`); a pasta fica `0700` e é recusada se for de outro usuário.
- `crates/qn-disco/tests/disco.rs`: 15 testes de uso, carga e ataque, a queda simulada num processo filho que morre de verdade; os de troca de pedaço, lixo no fim, zero pedaços, link físico, pipe, duas sessões e queda foram conferidos retirando a proteção.
- `Workspace::rascunho`: o disco cifrado da sessão, em `<cofre>/rascunho`.
- `crates/qn-core/tests/disco_cofre.rs`: `nothing_the_app_writes_is_in_clear` (UTF-8 e UTF-16, cofre aberto e fechado; um arquivo que não pode ser lido reprova), `a_crash_leaves_scratch_noise_that_the_next_unlock_wipes` (queda num processo filho) e `a_scratch_folder_that_cannot_open_does_not_lock_the_vault`.
- `crates/qn-store/tests/memoria.rs`: o teste de ataque à memória, num processo filho que varre `/proc/self/mem`; um controle com uma cópia viva prova que a varredura enxerga.
- `crates/qn-ask/tests/sem_core_dump.rs` e `crates/qn-core/src/medida.rs` (a medição, ignorada por padrão).
- `.claude/skills/rust-quark-notes`: regras de trabalho para o Rust do projeto.

### Mudado

- `Store::init`: `PRAGMA cipher_memory_security = ON` antes da chave e `cache_size = -512` (`CACHE_KIB`).
- `harden_process` devolve `Hardening` e também zera `RLIMIT_CORE`, flexível e rígido, herdado pelos filhos. `Hardening::crash_collector` diz se o `core_pattern` é um pipe; nesse caso o limite zero não é prometido como proteção para os filhos, e o teste confere o que o kernel garante (o processo não despejável).
- `tauri.conf.json`: `"incognito": true` na janela principal; teste `the_window_keeps_no_browser_profile_on_disk`.
- `save_export_with`: arquivo criado com modo `0600` e `sync_all`; teste `a_copy_saved_outside_the_vault_is_readable_by_this_user_only`. `Attachments.tsx` pede confirmação antes de salvar a cópia.
- `write_header`: `sync_all` no arquivo temporário antes do `rename` e na pasta depois.
- `qn-disco`: a limpeza ao abrir e ao sair segue adiante quando um arquivo deixado por uma queda não pode ser triturado (remove sem os zeros, ou deixa onde está); o que sobra estava selado sob a chave de uma sessão que já morreu (achado do Kody no PR 53). Testes `a_leftover_that_cannot_be_wiped_is_removed_and_the_rest_still_go` e `a_leftover_that_cannot_even_be_removed_does_not_stop_the_rest`.
- Revisão do CodeRabbit no PR 53: `qn-disco` reescrito com sessões travadas e operações pela pasta aberta (acima); `ler` recusa contagem zero de pedaços e reserva de saída o tamanho do arquivo, para o texto em claro nunca mudar de lugar na memória; `quantos` devolve erro de leitura da pasta em vez de contar menos. `Workspace::rascunho` devolve `Result`: se o disco não abrir, o cofre abre e o erro `ScratchUnavailable` vem só quando alguém pede o rascunho. `qn-store`: `set_memory_security` e `set_cache_kib` saem; a medição escolhe o modo antes do primeiro banco abrir (`para_medir`, só com o recurso `medida`, ligado apenas nos testes do `qn-core`). `memoria.rs` reprova se uma parte da memória não puder ser lida; `store.rs` compara com 512 escrito no teste; `sem_core_dump.rs` reprova se não puder ler o `core_pattern`. `Attachments.tsx` descarta a pergunta de salvar ou remover quando a nota muda (teste `drops a pending save or removal question when another note opens`). Segunda rodada: cada trava de sessão leva o id do cofre (`scratch_owner`, guardado dentro do cofre), e a limpeza só apaga sessões do mesmo cofre, então um caminho redirecionado por link antes da abertura não custa nada a outro cofre; uma sessão sem trava só perde a pasta se ela estiver vazia. Ao criar uma sessão, o app confere que a trava que segura ainda tem nome na pasta antes de dar o nome de sessão viva, e refaz a sessão se outra abertura passou na frente (teste `a_sweep_between_making_the_lock_and_taking_it_does_not_leave_a_session_unguarded`). Fora do Unix, onde não se confere quantos nomes um arquivo tem, os arquivos saem sem os zeros. O app registra um aviso quando o sistema recusa fechar a memória ou o limite de despejo (`hardening_warnings`). A varredura de memória do teste pula só o que não pode guardar nada (uma região que deixou de existir, memória de dispositivo, a página de guarda no começo da pilha de uma thread) e reprova qualquer outra região que não consiga ler. Terceira rodada: ler ou gravar a marca do dono (`scratch_owner`) passa a fazer parte da abertura do disco, e uma falha ali só deixa o rascunho indisponível, sem impedir o cofre de abrir (teste `a_scratch_owner_that_cannot_be_saved_is_an_error_and_is_not_used`); uma troca de senha ou de frase cuja pasta não confirmou a gravação do cabeçalho (`sync_all` da pasta falhou) não sobe mais o `seen_generation`, então o cabeçalho anterior ainda abre se uma queda de energia o trouxer de volta (`Written::Unconfirmed`, testes `an_unconfirmed_header_write_does_not_raise_the_floor` e `a_confirmed_header_write_raises_the_floor`); uma sessão do disco cuja limpeza deixou um arquivo para trás guarda a marca do dono, e a próxima varredura tenta de novo (`limpar` devolve se sobrou algo; testes `a_session_with_a_file_that_would_not_go_is_swept_again_later` e `closing_with_a_file_that_would_not_go_keeps_the_marker`); fora do Unix a sessão passa a ser usada pelo nome definitivo depois de renomeada (`at::publish`); uma marca copiada para uma sessão de isca, atrás de uma pasta redirecionada, só custa o que foi plantado lá (teste `a_copied_marker_behind_a_redirected_folder_costs_only_what_was_planted`); os testes de queda saem com um código próprio (`std::process::exit`), sem despejo de memória; e `para_medir` e a abertura de um banco passam a usar a mesma trava, então uma escolha da medição ou vale para todos os bancos ou é recusada (teste `crates/qn-store/tests/medida.rs`).

## [v0.9.20] - 2026-12-03

### Em linguagem simples

#### Novidades

- Terceira entrega da fase 10, primeira parte: uma revisão peça por peça da criptografia, em `docs/REVISAO-DAS-PRIMITIVAS.md`. Conferimos que nenhum número aleatório de cifra se repete, que cada texto cifrado fica preso à sua nota e à sua versão de chave, que o Argon2id que protege a senha atende todas as recomendações atuais da OWASP e que as trocas de chave e as assinaturas não se confundem entre si.

#### Correções

- Quando alguém era removido de uma nota compartilhada, um editor que estava sem rede podia, ao voltar, enviar as edições que fez offline ainda com a chave antiga, que a pessoa removida conhece. Agora o aparelho primeiro lê as trocas de chave que chegaram enquanto estava fora e só depois envia, já com a chave nova (achado 12 do modelo de ameaças). Fica um limite: um servidor desonesto ainda pode esconder a troca ou deixar de fazer as conferências descritas abaixo.
- Fechamos também o caso que sobrava, o de quem estava online: uma troca de chave podia cruzar com uma edição que já estava a caminho, e essa edição ficava guardada com a chave antiga. Agora o servidor recusa qualquer edição selada com uma chave mais velha que a última troca da nota e avisa o aparelho, que espera a chave nova e envia a mesma edição de novo, já com ela. E a remoção de um membro só é enviada depois que o servidor guarda a troca de chave; até o servidor confirmar, ela fica guardada no aparelho e vai de novo a cada conexão, então não sobra janela entre as duas nem se perde se a rede cair no meio. Testamos com servidor real, sob carga (8 editores e 320 edições enquanto a chave troca 5 vezes) e com ataques simulados: membro removido, editor que tenta anunciar uma troca, trocas malformadas e mil edições velhas seguidas. Nenhuma edição com chave velha entrou.
- Fechamos também o truque de um editor ainda membro que mandava uma edição com uma versão de chave inventada, maior que qualquer troca, para deixar os outros aparelhos parados à espera de uma chave que nunca chegaria. Agora o servidor recusa versões que nenhuma troca anunciou, assim que a nota tem uma troca de chave guardada (numa nota que nunca trocou de chave o servidor não tem com o que comparar, e quem barra é o aparelho), cada aparelho só usa uma chave nova depois que o servidor guardou a troca dela, e um aparelho que ainda assim receba uma edição dessas a pula com um aviso e segue sincronizando. Também não dá mais para compartilhar de novo uma nota enquanto uma remoção dela ainda não foi confirmada pelo servidor (a remoção chegaria depois e desfaria o convite), nem compactar o histórico antes de a chave nova estar guardada. E, se você tem dois aparelhos, uma remoção feita num deles que chegue atrasada ao servidor não desfaz mais um compartilhamento que o outro aparelho fez depois: a remoção leva consigo o ponto do histórico em que a chave mudou, e o servidor só tira quem foi convidado antes desse ponto. E o convite feito pelo outro aparelho não entrega mais uma chave velha: ele diz ao servidor qual chave está entregando, o servidor recusa se a nota já tem uma mais nova, e a chave só sai depois que o servidor liberou o acesso. Se for recusado, o app avisa para compartilhar de novo assim que a nota sincronizar.
- A revisão automática do PR achou dez pontos na troca de chave entre dois aparelhos seus, e fechamos todos antes de mesclar. O principal: se dois aparelhos seus trocassem a chave de uma nota no mesmo instante (por exemplo, os dois removendo alguém), podiam ficar duas chaves diferentes para a mesma versão, e um aparelho deixaria de ler o que o outro escreve. Agora o servidor guarda uma só troca por versão; o aparelho que chega depois descarta a sua, pega a do outro e troca a chave de novo por cima, deixando a pessoa removida de fora. Um convite ou uma chave a caminho que cruze com uma troca feita no outro aparelho também não entrega mais uma chave velha: o servidor devolve, e o app sela de novo com a chave nova ou, se a pessoa foi removida nesse meio-tempo, não entrega nada. Mudar o papel de alguém não readmite quem acabou de ser removido, e um convite recusado devolve a pessoa ao papel que ela tinha. Ao trocar de servidor, o app anuncia lá a chave mais nova antes de enviar qualquer edição, para que nada saia com a chave original, que alguém removido ainda conhece. Testamos com um servidor real e dois computadores da mesma pessoa removendo alguém ao mesmo tempo, em três rodadas: a disputa aconteceu em todas, e os dois sempre terminaram com a mesma chave e sem a pessoa removida.
- Uma segunda rodada da revisão achou mais três casos, também fechados antes de mesclar. Se seus dois aparelhos tirassem pessoas diferentes ao mesmo tempo (um tira a Carol, o outro a Bia), a troca de chave refeita por cima podia devolver a chave a quem o outro aparelho tirou. Agora, quando um aparelho lê uma troca feita no outro que deixou alguém de fora, tira essa pessoa da sua lista também, com um aviso, e não troca a chave antes de ler essa troca. Se a mudança para outro servidor parasse no meio (o app fechou, o disco encheu), o app podia conversar com o servidor novo usando o que o antigo tinha confirmado; agora a mudança é retomada do começo antes de qualquer conversa. E um convite devolvido por um servidor atrasado espera e tenta de novo na próxima conexão, em vez de se perder.
- Uma terceira rodada da revisão achou nove pontos, todos fechados antes de mesclar. O manifesto, que leva as chaves das notas para os seus outros aparelhos, só passa a levar uma chave nova depois que o servidor guardou a troca dela; antes, uma chave ainda não confirmada (e que podia ser recusada) já chegava ao outro aparelho. Ao mudar de servidor, se o servidor novo recusar o anúncio da chave que a nota já usa, o app não apaga mais essa chave, com a qual as edições estão seladas. Um convite que o servidor devolveu por causa de uma chave nova feita no outro aparelho só é selado de novo depois que o app lê a troca dessa chave, porque ela pode ter deixado a pessoa de fora; convites novos esperam do mesmo jeito. Um convite ainda a caminho durante uma mudança de servidor vai ao servidor novo selado com a chave anunciada lá, em vez de ser recusado e se perder. Dois convites seguidos à mesma pessoa, ambos recusados, não a deixam mais na lista com o papel do primeiro. No servidor, a última versão de chave possível não estoura mais a conta, e um segundo processo do servidor de sincronização sobre o mesmo banco agora é recusado ao subir, porque as conferências de chave dependem de um só processo por banco (rodar vários, em várias máquinas, fica para quando essas conferências forem feitas dentro do banco). Também conferimos que quem perdeu acesso a uma nota não consegue mais lê-la, e o teste dos dois aparelhos removendo alguém ao mesmo tempo agora força a disputa em toda rodada, em vez de depender do tempo.
- Uma quarta rodada achou mais quatro pontos, também fechados antes de mesclar. Se você mudasse de servidor e voltasse (ou se uma mudança fosse retomada depois de o app fechar) antes de o servidor confirmar o anúncio da chave, o app esquecia que aquela chave já estava em uso e, diante de uma recusa, apagava a chave com que as edições estão seladas; agora a marca fica enquanto o anúncio espera na fila. Se a chave mais nova de uma nota tivesse chegado pelo manifesto antes de o app ler a troca dela, mudar de servidor podia entregar essa chave a quem a troca tinha deixado de fora, porque o servidor novo nunca mostraria a troca; agora, nesse caso, o app tira da nota quem estava antes dessa chave, junto com convites a caminho para essas pessoas, e avisa na próxima conexão para compartilhar de novo com quem deve continuar. No servidor, se o banco derrubar a conexão que garante um só processo de sincronização e um segundo processo assumir, o primeiro não consegue mais gravar nada (cada gravação confere quem assumiu por último) e se desliga sozinho. E deixamos registrado, com um teste, o limite do achado 15 descrito logo abaixo.
- Uma quinta rodada achou mais três pontos, também fechados antes de mesclar. Um convite a caminho enquanto uma remoção de outra pessoa trocava a chave podia ser recusado (e a pessoa tirada da lista) quando a troca chegava primeiro ao servidor, inclusive depois de mudar de servidor; agora o convite espera essa troca ser guardada (ou perder para a de outro aparelho) e vai selado com a chave que valeu. Se você convidasse a mesma pessoa duas vezes seguidas e só o primeiro convite fosse aceito, ela sumia da sua lista embora tivesse acesso; agora fica com o papel que o servidor deu, inclusive quando a resposta ao primeiro convite se perdeu com a conexão e outro aparelho trocou a chave antes de você reconectar (o servidor passa a dizer, ao recusar um convite, que papel a pessoa tem). E uma remoção esperando para refazer a troca de chave não trava mais a sincronização quando uma chave ainda mais nova chega antes da troca dela.
- Fica um ponto em aberto, registrado como achado 15: a lista de membros de uma nota é guardada em cada aparelho e não viaja entre os seus aparelhos. Quem foi convidado num aparelho fica de fora de uma troca de chave feita no outro e perde acesso ao que for escrito depois, até ser convidado de novo. Corrigindo o que dissemos antes, o risco não depende de um servidor desonesto. Enquanto a remoção feita num aparelho ainda não chegou ao servidor, um servidor honesto continua entregando à pessoa removida tudo o que for gravado na nota, inclusive uma troca de chave e edições feitas depois pelo outro aparelho, que ainda a lista. Os seus aparelhos reduzem esse risco, mas não o fecham por inteiro: nenhum guarda uma troca de chave sem ter lido antes a mais nova do registro (se um aparelho tenta uma troca que concorre com outra já guardada, o servidor a recusa, o aparelho lê a vencedora e refaz a troca por cima dela), e quem ficou de fora dela sai da lista. Sobra uma janela. Se o outro aparelho, que ainda lista a pessoa, guardar a troca de chave dele antes que a sua remoção chegue ao servidor, a pessoa recebe essa chave e consegue ler o que for escrito com ela até a troca refeita por cima, que a deixa de fora, ser guardada. O aparelho onde você fez a remoção não escreve nada com essa chave nesse meio-tempo. A correção definitiva (uma lista de membros assinada pelo dono, que viaja no manifesto) vem no próximo PR.
- **Atenção ao atualizar:** o protocolo de sincronização passou para a versão 3. O servidor e o app precisam ser atualizados juntos; um app antigo não conversa com um servidor novo, e o contrário também.
- Várias cópias de chaves ficavam esquecidas na memória depois de usadas: a saída do Argon2id, a frase de recuperação já interpretada, a chave do banco local em texto e as chaves de notas, anexos e do aparelho no meio da conversão. Agora todas são apagadas logo após o uso.
- Confirmamos com um teste que um aparelho novo, se o servidor lhe entregar um cabeçalho de antes de uma troca de senha, não herda a senha antiga: ao entrar, ele sempre lacra a chave com a senha nova (achado 13).
- A revisão abriu um achado novo, de gravidade baixa: o SQLite, por baixo do banco cifrado, solta na memória cópias curtas que não apaga. Apagá-las deixaria o banco três vezes mais lento, então a decisão fica registrada em aberto (achado 14).

### Adicionado

- `docs/REVISAO-DAS-PRIMITIVAS.md`: o que foi conferido (nonces, dados associados, domínios de assinatura, Argon2id, épocas, convites), com o código e o teste de cada ponto, as quatro correções, os achados 12 e 13 fechados, o achado 14 novo e o desenho dos achados 1 e 8.
- `crates/qn-sync-client/tests/e2e.rs`: `an_editor_back_online_seals_offline_edits_with_the_key_after_a_removal` remove um membro enquanto outro editor está offline e confere, nos bytes guardados pelo servidor, que as edições dele saem na versão nova da chave. Falha sem a correção.
- `crates/qn-core/tests/workspace.rs`: `linking_from_an_old_header_keeps_none_of_its_password`.
- `crates/qn-crypto/src/lib.rs`: `every_secret_wipes_itself_when_dropped` deixa de compilar se um tipo que guarda segredo (`Key32`, `RecoveryPhrase`, `bip39::Mnemonic`, as chaves de X25519 e Ed25519) parar de se apagar.
- `MemRepo::logged_updates`: as atualizações guardadas, para o teste ler a versão de chave de cada uma.
- `crates/qn-sync-proto/src/msg.rs`: `ServerMsg::Stale { doc, update, key_version }`, a resposta do servidor a uma edição selada com chave velha; `sealed_key_version` e `key_epoch_version` leem a versão só do que já viaja em claro (o prefixo de 4 bytes e o campo `version` da época).
- `crates/qn-sync-server/src/repo.rs` e `pg.rs`: `Repo::newest_key_version`, a maior versão entre as épocas guardadas de uma nota; `DocHub` guarda esse número em cache e o servidor o relê depois de reiniciar.
- `crates/qn-sync-server/tests/server.rs`: `stale_edits_are_turned_back`, `a_restarted_server_reads_the_newest_key_from_the_log`, `key_changes_under_load_never_let_an_old_key_in` (carga) e `hostile_key_epochs_and_edits_are_refused` (ataques), em memória, Postgres 18 e pgrust.
- `crates/qn-core/src/sync.rs`: `a_new_key_is_used_only_once_the_server_stored_its_epoch`, `a_key_known_from_the_manifest_waits_for_its_epoch_in_the_log`, `an_update_under_a_key_never_announced_is_skipped_not_waited_for` e `sharing_waits_until_a_removal_is_confirmed`; cada um falha quando a proteção que cobre é retirada.
- `crates/qn-core/src/sync.rs`: `an_edit_turned_back_as_stale_waits_for_the_new_key_and_goes_again_under_it`, que falha sem a espera pela chave nova, e `a_fold_turned_back_as_stale_is_reported`; `a_removal_goes_only_after_the_server_stores_the_new_key_and_until_it_confirms` (época recusada, reconexão, queda antes da confirmação) e `a_removal_waits_for_its_epoch_on_a_note_not_caught_up`.

### Mudado

- `crates/qn-core/src/sync.rs`: `SyncSession` marca em `caught_up` as notas cujo registro foi lido até o topo (`Subscribed`); edições e compactação de uma nota esperam por isso. Uma nota estacionada, à espera de uma chave que ainda não chegou, deixa de contar como lida até o topo, e compactá-la é recusado.
- `crates/qn-sync-proto/src/lib.rs`: `PROTOCOL_VERSION` passa para 3.
- `crates/qn-sync-server/src/conn.rs`: dentro da vez da nota, `Push` e `Compact` recusam com `Stale` dados e bases seladas com versão menor que a última época, ou curtas demais para ter versão; uma época sem `version` legível é recusada com `BadRequest`.
- `crates/qn-core/src/sync.rs`: ao receber `Stale`, a sessão guarda em `awaiting_key` a versão pedida, segura as edições da nota até ter essa chave e as reenvia com o mesmo id, já seladas com ela.
- `crates/qn-core/src/sync.rs`: `unshare_note` deixa de devolver o `Revoke`. A remoção fica em `meta` (`pending_revokes`), gravada na mesma transação da época; vai ao servidor quando ele confirma a época (`Ack`), é reenviada a cada `Welcome` e só sai da lista quando o servidor responde `Revoked`. `clear_sync_state` também a esquece.
- `crates/qn-sync-client/src/lib.rs`: `unshare` só grava a remoção e chama `sync_poll`, então uma falha no meio não perde nada.
- `crates/qn-sync-server/src/conn.rs`: `seal_check` também recusa com `BadRequest`, sem gravar, dados e bases com versão acima da última época guardada; a versão é lida antes de gravar (uma leitura que falha não deixa uma época gravada sem aviso aos outros aparelhos), e o cache sobe depois de uma época nova sem outra leitura.
- `crates/qn-core/src/sync.rs`: `epoch_seen` (em `meta`, por nota) guarda a maior versão anunciada por uma época que o servidor guardou (época aceita do registro, `Ack` da própria época, `Stale`); `sealing_key` sela edições e bases só com a chave mais nova até ela. Uma edição recebida com versão acima de toda época vista é pulada com aviso, em vez de estacionar a nota. `share_note` recusa enquanto houver remoção da nota em `pending_revokes`, e `compact_note` recusa enquanto a época nova da nota estiver na fila de saída.
- `crates/qn-sync-server/tests/server.rs`: `key_changes_under_load_never_let_an_old_key_in` segura a primeira edição de cada editor até a época 2 ser guardada (um canal `watch`), então todo editor é devolvido ao menos uma vez, seja qual for o tempo de cada tarefa; `stale_edits_are_turned_back` cobre as versões inventadas.
- `crates/qn-crypto/tests/ataques.rs`: o teste do Argon2id confere a tabela inteira da OWASP e a segunda recomendação da RFC 9106.
- `Cargo.toml`: `bip39` com o recurso `zeroize`.
- `docs/MODELO-DE-AMEACAS.md` e `docs/PLANO-DE-MATURIDADE.md`: achados 12 e 13 fechados, achado 14 novo, entrega 3 em andamento.
- `README.md`: selo de versão na v0.9.20.

### Corrigido

- `crates/qn-crypto/src/vault.rs`, `note.rs`, `asset.rs`, `sync.rs`: cópias intermediárias de chaves em `Zeroizing`.
- `crates/qn-store/src/lib.rs`: `pragma_key` monta o `PRAGMA key` num `Zeroizing<String>` que nunca realoca, no lugar de `format!`.
- `crates/qn-crypto/src/epoch.rs`: a versão da época nova é conferida com `checked_add`, então a versão máxima não volta para zero.
- `crates/qn-sync-server/src/conn.rs`, `repo.rs`, `pg.rs`: um reenvio de edição já guardada antes da troca de chave (o Ack se perdeu com a conexão) recebe o Ack original (`stored_seq`) em vez de `Stale`.
- `crates/qn-store/src/lib.rs`: `raise_meta_u32` sobe o contador `epoch_seen` numa só instrução SQL, sem janela entre ler, comparar e gravar.
- `crates/qn-sync-server/tests/server.rs`: o teste de chaves no Postgres não depende mais de o banco lembrar ids de edições já compactadas.
- `crates/qn-sync-proto/src/msg.rs`, `crates/qn-sync-server/src/conn.rs`, `repo.rs`, `pg.rs`, `crates/qn-core/src/sync.rs`: `Revoke` ganha `before` (o `seq` da época que deixa o membro de fora); cada `Grant` grava `granted_at` com a cabeça do log (migração 3 em `qn_members`), e `remove_member` só remove concessões anteriores a `before`. O aparelho guarda o `seq` do Ack da época em `PendingRevoke.epoch_seq`. Teste novo `a_late_revoke_keeps_a_later_share`, em memória e no Postgres.
- `crates/qn-sync-proto/src/msg.rs`, `crates/qn-sync-server/src/conn.rs`, `crates/qn-core/src/sync.rs`: `Grant` ganha `key_version` e o servidor responde `GrantStale` (sob a vez da nota) quando a nota já tem época mais nova; `share_note` guarda o convite em `pending_shares` e só manda o envelope depois do `Granted`, reenviando a cada conexão até o `Sent`; remover alguém descarta o convite pendente a essa pessoa. Testes `a_share_under_an_old_key_is_turned_back` (memória e Postgres), três testes no aparelho e `a_share_from_another_computer_after_a_removal_hands_over_the_new_key` (dois computadores da Ana, a Bia e um servidor real).
- `crates/qn-sync-server/src/conn.rs`, `crates/qn-sync-proto/src/msg.rs`, `crates/qn-core/src/sync.rs` (revisão do CodeRabbit no PR 52): uma época por versão, sempre a seguinte à mais nova (a primeira de um registro pode trazer qualquer versão a partir de 2); a recusada recebe `EpochStale` e o aparelho larga as suas épocas na fila e as chaves que elas criaram (`abandon_epochs`), aceita a do registro mesmo para uma versão que já tinha (`accept_epoch`) e, quando a chave vencedora chega, troca de novo por cima para as remoções que esperavam (`PendingRevoke.rotate_after`, `rotations_owed`, `rotate`). Uma época por nota a caminho. A chave vai ao manifesto só depois do `Ack` da época, e o manifesto nunca grava por cima de uma chave que já existe (`Store::add_note_key`). `Grant`, `SendEnvelope`, `Granted`, `GrantStale` e `Sent` levam um `nonce`; `SendEnvelope` diz a nota e a versão, e o servidor responde `EnvelopeStale` se a pessoa não é membro ou a versão não é a mais nova (o aparelho sela de novo, `reseal_envelopes`, ou tira a pessoa da lista). `Grant` sem versão só muda o papel de quem já é membro (`Repo::set_role`). `GrantStale` devolve o papel anterior (`PendingShare.prev_role`). `remove_member` no Postgres usa o número de linhas apagadas. Ao trocar de servidor, `restart_on_new_server` põe na fila a época da chave mais nova de cada nota nossa e recomeça os convites pelo `Grant`. Testes: `one_key_epoch_per_version`, `grants_hand_over_the_newest_key`, `a_role_change_neither_adds_nor_outlives_a_removal`, `envelopes_hand_over_the_newest_key_to_members_only` (memória e Postgres), sete testes no aparelho, `a_key_is_added_only_where_none_is_and_forgotten_by_version` e `two_devices_of_the_owner_removing_at_once_end_on_one_key_without_the_person` (servidor real, três rodadas); cada proteção retirada derruba ao menos um deles.
- `crates/qn-core/src/sync.rs`, `crates/qn-store/src/lib.rs`, `schema.rs` (segunda rodada do CodeRabbit no PR 52): cada membro guarda a versão de chave que recebeu primeiro (`note_members.since`, migração 10; quem já estava conta de 0) e `accept_epoch`, numa nota nossa, tira da lista local e dos convites a caminho quem estava antes da época e ficou de fora dela (`drop_members_left_out`). `epoch_read` (em `meta`, por nota) guarda a época mais nova lida do registro ou confirmada para nós; `rotate` recusa enquanto a chave mais nova veio só pelo manifesto (`members_settled`) e `rotations_owed` espera a época vencedora ser lida. `enable_sync` grava o servidor novo, a marca `sync_moving` e a limpeza numa transação e termina a mudança em `finish_server_move`, que pode rodar de novo; `sync_handle` e `sync_poll` terminam uma mudança pela metade antes de responder qualquer coisa e recomeçam a sessão. `GrantStale` com versão abaixo da do convite deixa o convite a caminho. `clear_sync_state` também esquece `epoch_read`. Testes: `two_devices_removing_two_people_hand_the_next_key_to_neither`, `an_epoch_takes_off_only_those_listed_before_it_and_left_out`, `a_grant_turned_back_by_a_server_behind_the_key_waits`, `a_server_move_cut_short_is_finished_before_anything_talks_to_it`, `a_member_keeps_the_key_version_they_got_first`, `members_from_before_count_from_zero_and_read_epochs_carry_over` e `two_devices_of_the_owner_removing_two_people_at_once_leave_both_out` (servidor real, duas rodadas); cada uma das oito proteções retiradas derruba ao menos um deles.
- `crates/qn-core/src/sync.rs`, `workspace.rs` (terceira rodada do CodeRabbit no PR 52): `manifest_note` deixa de fora a versão devolvida por `unconfirmed_key_from` (a menor época própria na fila acima de `epoch_read`) e todas as seguintes; o `Ack` de cada época chama `mirror_note` de novo. Teste `the_manifest_holds_only_keys_the_server_confirmed`.
- `crates/qn-core/src/sync.rs`, `crates/qn-store/src/lib.rs`: `restart_on_new_server` marca em `meta` (`epoch_reused:{nota}`) o id da época que reanuncia a chave em uso, na mesma transação; `abandon_epochs` não esquece essa chave quando o servidor novo recusa o anúncio, e a marca sai no `Ack`, na recusa e em `clear_sync_state`. Teste `a_refused_announcement_of_a_key_held_keeps_it`.
- `crates/qn-core/src/sync.rs`: `share_key` recusa selar convite ou envelope com uma chave de versão 2 ou mais cuja época ainda não foi lida do registro (`epoch_read`); `share_note` avisa para compartilhar de novo depois de sincronizar e `reseal_envelopes` espera. Teste `a_share_waits_for_its_key_epoch_to_be_read`.
- `crates/qn-core/src/sync.rs`: ao mudar de servidor, convites pendentes selados com versão anterior à anunciada são selados de novo com ela (`share_payload`). Teste `a_share_on_its_way_moves_to_the_new_server_under_the_newest_key`.
- `crates/qn-core/src/sync.rs`: um segundo `share_note` à mesma pessoa, com o primeiro ainda sem resposta, herda dele `prev_role` e `was_member`, então a recusa dos dois a deixa como estava antes do primeiro. Teste `two_refused_shares_to_a_newcomer_leave_them_off`.
- `crates/qn-sync-server/src/conn.rs`: a época seguinte é conferida com `checked_add`; na versão `u32::MAX` só passa o reenvio da época guardada. Teste no fim de `one_key_epoch_per_version`.
- `crates/qn-sync-server/src/pg.rs`, `main.rs`: `claim_sole_writer` toma um `pg_try_advisory_lock` de sessão (chave `0x514E_5359_4E43`) numa conexão separada do pool e mantida enquanto o processo vive; um segundo processo sobre o mesmo banco sai com erro. Teste `one_server_process_per_database`.
- `crates/qn-sync-server/tests/server.rs`: depois da mudança de papel, Bia e Carol pedem `Subscribe` e recebem `Forbidden`.
- `crates/qn-sync-client/tests/e2e.rs`: o notebook fala com o servidor por um relé que o teste fecha enquanto os dois aparelhos removem, então a época dele sempre chega depois e é sempre recusada (a chave sobe exatamente duas versões por rodada); `accept_invites` espera o número de convites devidos, porque um convite ainda a caminho sobrava e era aceito, velho, na rodada seguinte (falhava 1 vez em cerca de 20 sob carga).
- `docs/MODELO-DE-AMEACAS.md`: o achado 15 não depende de um servidor desonesto; até a lista assinada, as conferências dos aparelhos do dono reduzem o risco, mas não o eliminam (sobra a janela descrita no achado).
- `crates/qn-store/src/lib.rs` (quarta rodada do CodeRabbit e do Kody no PR 52): `clear_sync_state` guarda as marcas `epoch_reused:{nota}` cujo id ainda está no outbox, então uma volta ao servidor antigo antes do Ack ou uma mudança retomada (`finish_server_move`) não fazem `abandon_epochs` apagar a chave em uso. Testes `moving_back_before_the_announcement_is_stored_keeps_the_key` e `a_move_finished_again_keeps_the_announcement_mark`.
- `crates/qn-core/src/sync.rs`: `enable_sync`, ao sair de um servidor, chama `left_out_before_move` antes de limpar o estado: em cada nota nossa cuja chave mais nova não passa em `members_settled`, quem foi listado antes dela sai da lista, com os convites pendentes para essas pessoas, na mesma transação que marca a mudança; a marca `move_left_out` vira um aviso no `Welcome` seguinte. Testes `a_move_with_an_unread_epoch_takes_off_whoever_it_may_have_left_out` e `a_move_with_every_epoch_read_keeps_the_members`.
- `crates/qn-sync-server/src/pg.rs`, `main.rs`: migração 4 cria `qn_writer (generation)`; `claim_sole_writer` sobe a geração e cada gravação confere, na própria transação e com a linha travada `FOR SHARE`, que ela ainda é a sua (`fence`), então depois que outro processo assume o banco as gravações do primeiro falham; as gravações que eram instruções soltas passaram a ser transações. `SoleWriter::lost` diz se a sessão do lock caiu, e o servidor sai quando vê isso. Teste `a_server_whose_claim_was_lost_cannot_write` (encerra a sessão com `pg_terminate_backend`), no Postgres 18 e no pgrust. A conexão do lock sai do pool antes de pegar o lock, então uma reivindicação que falha no meio fecha a sessão e não devolve ao pool uma conexão com o lock preso (teste `a_claim_that_fails_halfway_lets_go_of_the_lock`). Um `PgRepo` que não tomou o banco também tem as gravações recusadas (falha fechada), então um servidor embutido por `app` sem `claim_sole_writer` não grava ao lado do que tomou; só testes que dirigem o armazenamento direto usam `writing_without_claim_for_tests` (teste `an_unclaimed_server_does_not_write`).
- `crates/qn-core/src/sync.rs`: o teste `a_removal_that_lost_leaves_a_window_until_the_key_changes_again` fixa a janela do achado 15: a chave vencedora abre para a pessoa removida até a chave 3 ser guardada, e uma edição feita nesse meio-tempo só sai com a chave 3.
- `crates/qn-core/src/sync.rs` (quinta rodada do CodeRabbit no PR 52): o convite pendente ganha `superseded` (grants que ele substituiu sem resposta, com nonce, papel e versão); um `Granted` para um deles passa `prev_role`/`was_member` ao papel concedido, um `GrantStale` para um deles só o tira da lista, e numa conexão nova os que nomeiam a mesma chave vão de novo antes do grant do convite (`grants_of`). `grant_ready` segura o grant enquanto há troca de chave nossa na fila para a nota (`queued_key_changes`, sem contar o reanúncio de chave já em uso num servidor novo) ou remoção esperando refazer a troca (`rotate_after`), e o sela de novo, com nonce novo, quando a época de uma chave mais nova foi lida; `shares_owed` guarda os segurados em `SyncSession::grants_held` e `grants_released` os solta no `sync_poll`. `rotations_owed` também espera `members_settled`, então uma chave mais nova vinda pelo manifesto não faz `rotate` recusar e derrubar o poll. Testes `a_share_waits_behind_a_queued_key_change_and_goes_under_its_key` (no mesmo servidor e depois de mudar), `a_share_behind_a_key_change_that_lost_follows_the_winner`, `a_waiting_removal_does_not_stop_the_poll_while_a_newer_epoch_is_unread`, `a_granted_share_that_was_replaced_survives_the_replacement_refused` e `a_replaced_grant_unanswered_is_asked_again_on_a_new_connection`; cada uma das cinco proteções retirada derruba ao menos um deles.
- `GrantStale` ganha `member_role` (protocolo, servidor e cliente): ao recusar um convite por chave velha, o servidor diz, lido sob o turno do documento, que papel a pessoa tem agora. O cliente passa a usar a resposta do servidor como a verdade sobre `prev_role`/`was_member` (papel informado, ou nenhum), tanto para o convite quanto para um grant que ele substituiu; a última resposta vale. Assim uma remoção feita em outro aparelho antes da recusa tira a pessoa da lista, e um grant aceito cuja resposta se perdeu com a conexão, seguido de uma troca de chave de outro aparelho antes de reconectar, não a tira (achado do CodeRabbit na conversa sobre a quinta rodada). Testes `a_granted_share_whose_reply_was_lost_survives_both_retries_refused`, `a_refused_share_the_server_says_left_no_role_leaves_them_off`, `a_turned_back_share_to_someone_removed_meanwhile_takes_them_off`, `a_removal_between_two_refused_retries_takes_them_off` e o caso do servidor em `grants_hand_over_the_newest_key`; retirar o uso de `member_role` derruba o primeiro, e usá-lo só quando informa um papel derruba os dois de remoção. A lista de membros continua sendo a palavra do servidor; a lista assinada no manifesto (achado 15) fica para o próximo PR.
- `crates/qn-sync-client/tests/e2e.rs`: `two_devices_of_the_owner_removing_two_people_at_once_leave_both_out` passa cada aparelho por um relé e, em cada rodada, segura um deles enquanto os dois removem; confere que a chave sobe exatamente duas versões e que a chave que o aparelho segurado tinha feito para a versão seguinte foi trocada pela vencedora (a dele foi recusada e refeita por cima).
- `docs/MODELO-DE-AMEACAS.md` e changelogs: nenhum aparelho guarda uma troca de chave sem ter lido antes a mais nova (uma troca concorrente é recusada pelo servidor e refeita por cima), a janela do achado 15 não é curta (fica aberta até a troca refeita ser guardada) e `share_key` só exige troca lida da versão 2 em diante.

## [v0.9.19] - 2026-12-03

### Em linguagem simples

#### Novidades

- A segunda entrega da fase 10 é um teste automático que procura vazamentos do que você escreve. A cada mudança no código, a CI monta dois aparelhos de uma pessoa e um de outra, escreve neles frases únicas em cada tipo de conteúdo (nome de pasta, título e texto de nota, texto com acento, quadro, nome e conteúdo de PDF, conversa com a IA, lembrança, referência bibliográfica, modelo de capa, nome de contato, nota compartilhada e a edição de quem a recebeu), sincroniza tudo por um servidor de verdade e grava cada byte que passa pela rede. Depois procura cada frase no tráfego, no banco do servidor e nos arquivos dos três cofres. Uma única ocorrência reprova a mudança. O teste cobre essas frases e esse cenário, não qualquer texto por qualquer caminho, mas é a primeira vez que a promessa de "nada em claro" fica sob vigilância da CI.
- Para não ser um teste que passa por estar cego, ele confere que enxerga: o nome do servidor, que viaja em claro de propósito, precisa ser encontrado, e cada registro de 64 bytes ou mais guardado pelo servidor (os conteúdos cifrados, os cabeçalhos e as chaves) precisa aparecer no tráfego decifrado da camada WebSocket. A identidade de cada conta, que o servidor guarda como duas chaves públicas juntas, vale quando as duas metades aparecem. Também conferimos à mão que ele reprova quando uma frase vaza na rede, no cofre ou no banco.
- O teste roda contra o servidor em memória e contra Postgres 18 e pgrust. Os áudios não entram porque o app nunca os guarda: a voz é transcrita na memória, e o que sobra é o texto da nota, que o teste cobre.

### Adicionado

- `crates/qn-sync-client/tests/nada_em_claro.rs`: um relé TCP grava o tráfego entre os aparelhos e o servidor, um leitor de quadros WebSocket tira a máscara do que o cliente envia, e o teste procura dezoito frases no tráfego (bruto e sem máscara), no que o repositório guarda e em todos os arquivos dos cofres; um arquivo que não puder ser lido reprova o teste. Controles positivos: o nome do servidor e os registros guardados de 64 bytes ou mais. Uma variante roda contra banco real quando `QN_TEST_DATABASE_URL` está definida.
- `MemRepo::stored_bytes` e `PgRepo::stored_bytes`: devolvem o que o servidor guarda, para o teste ler o banco inteiro. O do Postgres lê todas as colunas de todas as tabelas, e um tipo de coluna não previsto faz o teste falhar em vez de ser pulado. O da memória devolve todos os campos de bytes e deixa de fora contadores, sinalizadores e horários, que são números.

### Mudado

- `MemRepo` passa a ser `Clone`, com os dados compartilhados entre as cópias, para o teste olhar dentro dele.
- `.github/workflows/ci.yml`: o job `sync-db` roda o teste também contra Postgres 18 e pgrust.
- `docs/PLANO-DE-MATURIDADE.md` e `docs/MODELO-DE-AMEACAS.md`: a entrega 2 da fase 10 aparece como feita.
- `README.md`: selo de versão na v0.9.19.

## [v0.9.18] - 2026-12-03

### Em linguagem simples

#### Novidades

- Começou a fase 10, a auditoria da criptografia. A primeira entrega é o modelo de ameaças: uma página que lista quem poderia tentar ler as suas notas (o servidor do Sync, quem rouba o banco dele, quem escuta a rede, quem rouba o notebook desligado ou usa o ligado, quem recebe uma nota compartilhada, o provedor de IA na nuvem quando você o liga) e diz, para cada um, o que consegue ver e o que não consegue, apontando o código que sustenta cada resposta.
- A página traz treze achados. Nenhum deixa o servidor, sozinho, ler o seu conteúdo; os que expõem alguma coisa exigem um servidor desonesto trabalhando junto com quem é ou foi membro de uma nota, ou acesso ao aparelho aberto. Os dois mais importantes: o papel de leitor hoje é garantido pelo servidor, e não pela criptografia; e "apagar para sempre" ainda não apaga as cópias cifradas no servidor. Cada achado já aponta a entrega da fase 10 que vai fechá-lo.
- Só documentação: nenhum código do app mudou nesta versão.

### Adicionado

- `docs/MODELO-DE-AMEACAS.md`: ativos protegidos, nove atacantes com o que cada um vê e não vê, o que já está bem resolvido e treze achados com gravidade, arquivo e entrega que fecha cada um.

### Mudado

- `docs/SEGURANCA*.md`: o modelo de segurança aponta para o modelo de ameaças.
- `docs/PLANO-DE-MATURIDADE.md`: a entrega 1 da fase 10 aparece como feita.
- `README.md`: selo de versão na v0.9.18.

## [v0.9.17] - 2026-12-02

### Em linguagem simples

#### Ajustes

- O README virou a vitrine do projeto: abre com o que o Quark Notes faz e por que é diferente, mostra cada parte do app com as capturas (documentos e capas, quadro, IA local, biblioteca científica, compartilhamento, segurança e idiomas) e termina com quatro comandos para começar. Ficou com cerca de um quarto do tamanho.
- As notas de cada versão, que se acumulavam no README, agora moram só aqui no CHANGELOG, na seção "Em linguagem simples" de cada versão. Nada se perdeu: o texto das versões v0.2 a v0.9.16 veio inteiro para cá, e as notas que já estavam traduzidas foram para `CHANGELOG.en.md`, `CHANGELOG.es.md` e `CHANGELOG.zh-CN.md`, que cada README traduzido agora indica.
- As partes longas do README foram para páginas próprias, nos quatro idiomas: arquitetura, segurança, como rodar, comparação com outros apps e próximos passos.
- A comparação com outros apps passa a dizer que a IA e a voz do Quark Notes já funcionam no aparelho; antes ainda dizia "planejado". O resumo abaixo da tabela também foi corrigido: o Joplin, que já aparecia na tabela com compartilhamento cifrado, entra entre os apps que juntam offline, E2EE no compartilhamento e sync próprio.
- O guia de contribuição, o modelo de pull request e o formulário de bug passam a pedir a entrada no CHANGELOG, não mais no README.
- Só documentação: nenhum código do app mudou nesta versão.

### Mudado

- `README.md`, `README.en.md`, `README.es.md` e `README.zh-CN.md` reescritos como página de apresentação, com o selo de versão apontando para o `CHANGELOG.md` (antes mostrava v0.3.0). As traduções passam a dizer que vêm do README em português na v0.9.17.
- Seções movidas para `docs/` (cada uma em `.md`, `.en.md`, `.es.md` e `.zh-CN.md`): `ARQUITETURA` (arquitetura, sincronização e estrutura do repositório), `SEGURANCA` (modelo de segurança e verificação de segurança, com o teste de penetração), `COMO-RODAR`, `COMPARACAO` e `PROXIMOS-PASSOS`.
- `CHANGELOG.md`: cada versão ganhou a seção "Em linguagem simples" com as notas que estavam no README; links internos que apontavam para seções do README passam a apontar para `README.md#contribuir` e `docs/SEGURANCA.md`.
- `docs/COMPARACAO*.md`: as colunas IA e Voz da linha do Quark Notes passam de "planejado" para "S (no aparelho)"; o parágrafo "O que a tabela mostra" passa a citar o Joplin e a dizer "os outros catorze".
- `CHANGELOG.en.md`, `CHANGELOG.es.md` e `CHANGELOG.zh-CN.md` (novos): as notas por versão que já estavam traduzidas nos READMEs inglês, espanhol e chinês, com a entrada da v0.9.17 traduzida; links para seções que saíram dos READMEs passam a apontar para `docs/SEGURANCA.*.md` e para a seção de contribuição de cada README.
- `.github/workflows/traducoes.yml`: o aviso de tradução atrasada passa a vigiar também o `CHANGELOG.md`.
- `CONTRIBUTING.md` (o passo 3 pede também a tradução da seção "Em linguagem simples"), `SECURITY.md`, `SUPPORT.md`, `.github/pull_request_template.md` e `.github/ISSUE_TEMPLATE/bug_report.yml`: referências às seções antigas do README trocadas pelo CHANGELOG e pelas páginas de `docs/`.
- Só documentação: nenhum código do app mudou nesta versão.

## [v0.9.16] - 2026-12-02

### Em linguagem simples

#### Ajustes

- Quatro capturas novas em "O app funcionando", feitas no app real com o cofre de demonstração: a biblioteca de uma pasta, a ficha do artigo, a galeria de capas e o editor de modelo. Elas fecham a fase 9 do plano. O cofre de demonstração ganhou uma pasta Cardiologia com seis artigos inventados, um de cada tipo de estudo, dois com PDF, além de ícones e cores nas pastas e uma capa colorida na nota de aula.
- Na biblioteca, a coluna do título agora fica com o espaço que sobra, e as outras colunas com uma fração da largura. Antes, numa janela estreita, o título ficava espremido em poucas letras por linha. A tabela tem uma largura mínima e rola para o lado quando a janela é menor que ela.
- O filtro "Tipo de estudo" da biblioteca ficou da mesma altura dos campos ao lado, com o nome em cima, como os outros.
- Na galeria de capas, o modelo escolhido é marcado com a cor de seleção do app, a mesma da nota aberta na lista. Antes era um azul que não combinava com o tema.

#### Corrigido (revisão local antes do PR)

- Os modelos "Científica com faixa" e "Nota colorida" cortavam um título comprido: na primeira, a faixa colorida tinha altura fixa e o título saía por baixo dela; na segunda, o espaço acima do título empurrava o fim dele para fora da página. Agora a faixa cresce com o título, e o espaço acima dele é menor.
- Ao trocar de um artigo para outro, a ficha do artigo se repetia: a cada troca aparecia mais uma linha "Ficha do artigo" acima do texto. O erro vinha da v0.9.7 e só aparecia depois de abrir várias notas seguidas.


### Adicionado

- Capturas da fase 9 nos quatro READMEs, em "O app funcionando": `22-biblioteca.png`, `23-ficha-do-artigo.png`, `24-galeria-de-capas.png` e `25-editor-de-modelo.png`, feitas no app real com o cofre de demonstração.
- O cofre de demonstração (`examples/demo_vault.rs`) ganhou os dados da fase 9: ícones e cores nas pastas, uma pasta Cardiologia com seis artigos inventados em CSL-JSON (um de cada tipo de estudo, sem DOI real), dois PDFs gerados na hora e anexados, a capa `nota-cor` na nota de aula e um modelo de capa próprio ("Pôster").

### Mudado

- Biblioteca: o título não tem mais largura fixa e fica com o espaço que sobra; autores, periódico, tipo de estudo e pasta têm uma fração da largura. A tabela tem largura mínima (680 px, ou 760 px com a coluna da pasta) e rola para o lado abaixo disso, sempre com pelo menos 200 px para o título.
- Biblioteca: o filtro "Tipo de estudo" deixou de ser o seletor compacto e usa o rótulo flutuante, da mesma altura que os campos de texto e de ano ao lado.
- Galeria de capas: o modelo escolhido usa `--qn-selected` e `--qn-on-selected`, as cores de seleção do app, em vez de `secondary-container`, que no tema era um azul fora da paleta.

### Corrigido (revisão local antes do PR)

- `cientifica-faixa.qd` e `nota-cor.qd` cortavam um título comprido: o primeiro prendia o título numa faixa de altura fixa (45% da página), e o segundo gastava 248 px, mais de um terço da página, antes dele. A faixa agora cresce com o título, e o espaço antes dele caiu para 160 e 168 px. O teste novo `a_long_title_has_room_on_every_template_of_the_app` confere, em cada modelo embutido, que nenhum container acima do título tem altura fixa e que o espaço acima dele não passa de um terço da página.
- A ficha do artigo se repetia a cada troca de nota: o painel e o editor, irmãos no mesmo pai, tinham a mesma `key` (o id da nota), e o React guardava os painéis antigos. O painel agora usa `record:<id>`. O erro vinha da v0.9.7; o teste novo troca de nota quatro vezes e espera uma ficha só.

### Corrigido (revisão do CodeRabbit no PR #48)

- Um título muito comprido ainda empurrava autores, periódico, ano e DOI para fora da capa, porque a faixa que cresce com o título não tem limite. A miniatura agora mede a página depois de desenhar e, se algo sai por baixo, diminui os títulos (`h1`, `h2`, `h3`) de 10% em 10%, até a metade do tamanho, e para quando diminuir não ajuda mais (a sobra vem de outra coisa). Se a página ainda transborda, o texto é cortado nas linhas que cabem (de seis para uma), terminando em "…": primeiro o título e, se uma linha de título não basta, o que vem depois dele (subtítulo, autores, periódico), o mais alto primeiro, para que nada fique escondido sob a borda da página; quando tudo cabe, o título recupera as linhas para as quais sobrou espaço. Se cortar não ajuda em nada, o texto fica inteiro. Ao conferir isso, apareceu uma segunda causa: a margem do primeiro bloco atravessava o documento e o descia 15 px, de modo que toda capa parecia passar da página. `.qd-doc` agora usa `display: flow-root`. Os testes de `CoverDialog.test.tsx` conferem que o título encolhe até caber, que uma capa que já cabe fica como está, que a redução para na metade, que um título que não cabe nem assim é cortado nas linhas que cabem, que o subtítulo também é cortado quando uma linha de título não basta, que o título recupera as linhas (ou volta inteiro) quando sobra espaço e que uma sobra que não vem do título não mexe em nada.
- A capa de uma nota comum mostrava o título da lista, que para em 120 caracteres, muitas vezes no meio de uma palavra ("a qualidade de v"). A capa agora recebe a primeira linha inteira; acima de 400 caracteres, ela termina na última palavra inteira, com "…". O teste novo `a_long_title_reaches_the_cover_whole_or_cut_at_a_word` confere os dois casos.

## [v0.9.15] - 2026-12-02

### Em linguagem simples

#### Ajustes

- Cada nota pode ter uma capa, desenhada pelo motor do Quarkdown com os dados dela. Um artigo importado já ganha a capa científica (título, autores, revista, ano, tipo de estudo e a cor da pasta); uma nota comum fica sem capa até você escolher uma.
- A lista de notas mostra a miniatura da capa ao lado de cada nota. Só a nota que mudou tem a capa desenhada de novo.
- O botão "Capa", na barra da nota, abre a galeria: Padrão, Sem capa e cada modelo já desenhado com os dados da própria nota. Quatro modelos vêm com o app (científica, científica com faixa, nota e nota colorida).
- Você pode escrever o seu modelo em Quarkdown, com prévia ao vivo e os problemas mostrados por linha e coluna. Os campos da nota entram com `.read {titulo}`, `.read {autores}` e os outros listados no editor. Os modelos e a escolha de cada nota ficam no cofre cifrado e vão para os seus outros aparelhos.
- Os dados da nota entram como texto puro: um título com comandos ou HTML aparece escrito e nunca é executado. A miniatura também não carrega nada de fora do app, nem uma imagem de um endereço que um modelo traga.
- Ainda não: a capa como primeira página do PDF exportado (vem com a exportação da fase 11), a imagem na capa de nota comum e o ícone da pasta na capa científica.
- Correções da revisão, antes de abrir o PR: o modelo científico não desenhava (a faixa colorida do topo não tinha conteúdo, e o motor recusava); a miniatura passou a tirar os endereços de fora em vez de depender só do bloqueio da janela; e, no editor, a linha e a coluna de um problema ficavam erradas enquanto você digitava antes da prévia seguinte.


### Adicionado

- Fase 9, item 6, primeira parte: capas de nota desenhadas pelo motor do Quarkdown. Quatro modelos embutidos (`cientifica`, `cientifica-faixa`, `nota`, `nota-cor`); um artigo importado ganha a capa científica sem precisar escolher, e uma nota comum fica sem capa até alguém escolher uma.
- `qn_core::cover`: `CoverTemplate`, `CoverChoice` (padrão, sem capa, um modelo), `NoteCover`, `CoverContext` e `CoverRequest`, e `Workspace::{cover_templates, save_cover_template, delete_cover_template, note_cover, set_note_cover, cover_request}`. Os modelos escritos aqui (até 50, com nome de até 60 caracteres e até 16 KB de texto) e a escolha de cada nota ficam no manifesto Loro cifrado e sincronizam; apagar um modelo faz as notas que o usavam voltarem ao padrão, e a escolha fica guardada caso ele volte.
- Os dados da nota (título, subtítulo, autores, revista, ano, tipo de estudo, DOI, data, pasta, cor e tinta da pasta) chegam ao motor como arquivos do pedido, lidos no modelo com `.read {campo}`. O motor escreve esses arquivos como texto puro, então um título com comandos do Quarkdown ou HTML aparece escrito e nunca é executado. Todo campo existe, mesmo vazio, para `.read` nunca falhar.
- Comandos `cover_templates`, `cover_save`, `cover_delete`, `note_cover`, `note_cover_set`, `covers` (até 200 notas por chamada) e `cover_preview`. Os problemas de um modelo vêm com a posição contada como o editor conta (UTF-16).
- A lista de notas mostra a miniatura da capa ao lado de cada nota que tem uma. Cada capa é guardada com a versão da nota de que foi desenhada, então só a nota que mudou é desenhada de novo; tudo é desenhado de novo quando mudam as cores das pastas, os modelos, as escolhas ou o idioma. A lixeira não mostra capas.
- Botão "Capa" na barra da nota: a galeria com Padrão, Sem capa e cada modelo desenhado com os dados da própria nota; o editor de modelo com nome, tipo, o texto em Quarkdown, os campos que dá para ler, a prévia ao vivo e os problemas por linha e coluna; editar e apagar (com confirmação) os modelos próprios. Numa nota só de leitura, a escolha fica travada.
- A miniatura fica numa *shadow root*, com o mesmo sanitizador e o mesmo filtro de CSS da prévia, e ainda tira todo endereço que leva para fora: uma imagem de fora some, um link fica só com o texto. Uma capa é desenhada só de olhar a lista, de um modelo que pode ter vindo de outro aparelho, então ela não carrega nada de fora mesmo onde a política de segurança da janela já bloquearia.

### Corrigido (revisão local antes do PR)

- O modelo de capa científica não desenhava: a faixa colorida do topo era um `.container` sem corpo, e o motor respondia "missing body". O teste novo, que desenha cada modelo embutido com os dados de um artigo, pegou o erro; agora a faixa tem um espaço como corpo.
- A miniatura mostrava uma imagem de um endereço de fora que um modelo trouxesse; a janela bloqueia o carregamento, mas a capa não dependia mais só disso. Agora o endereço sai antes de a capa aparecer.
- No editor de modelo, a linha e a coluna de um problema eram contadas no texto que estava na tela, e não no texto que tinha sido desenhado. Quem continuava digitando antes da prévia seguinte via a posição errada (por exemplo, "linha 3, coluna 9" quando o problema estava no começo da linha). Agora a prévia guarda o texto de que foi desenhada e conta nele.

## [v0.9.14] - 2026-12-02

### Em linguagem simples

#### Ajustes

- O [plano de maturidade](docs/PLANO-DE-MATURIDADE.md) ganhou três fases acadêmicas, depois da fase 14. A fase 15 traz referências e ABNT: citações em ABNT e em qualquer estilo CSL formatadas no aparelho, um verificador que aponta citação sem referência e campo que a norma exige, a leitura da biblioteca do Zotero já instalado, citar digitando o DOI ou o PMID e o aviso de artigo retratado.
- A fase 16 cuida da leitura e da revisão de literatura: o destaque no PDF vira nota com a citação e o link para a página, uma matriz compara os estudos com o trecho que sustenta cada célula, a triagem de revisão sistemática gera o diagrama PRISMA 2020, e os destaques podem virar cartões de revisão espaçada.
- A fase 17 é a escrita: modo tese ABNT com capa, folha de rosto, sumário e listas, saída em PDF e DOCX, manuscrito em capítulos com metas de palavras e versões, e comentários e controle de alterações do orientador, cifrados ponta a ponta.
- O estilo ABNT disponível no CSL descreve a norma de 2002, então o plano prevê conferir cada tipo de referência contra a NBR 6023:2018 e a NBR 10520:2023. Bibliotecas novas (a `hayagriva`, para as citações, o PDF.js, para o leitor de PDF dentro do app, e a `fsrs`, para a revisão espaçada) só entram com aprovação.
- A seção "Próximos passos" agora conta as dezoito fases, de 0 a 17, em vez de catorze.
- Correção da revisão do CodeRabbit no PR #46: a tabela do começo do plano passa a dizer que a fase 16 depende da fase 14 para abrir no leitor PDFs de outras pessoas.
- Só documentação: nenhum código do app mudou nesta versão.


### Adicionado

- Fases 15, 16 e 17 no plano de maturidade (`docs/PLANO-DE-MATURIDADE.md`), para mestrado, doutorado e artigos, depois da fase 14. Fase 15, referências e ABNT: motor de citações local em ABNT e estilos CSL (candidata `hayagriva`, MIT, sujeita a aprovação), conferido contra a NBR 6023:2018 e a NBR 10520:2023 porque o estilo ABNT do CSL descreve a norma de 2002; verificador de referências; ponte só de leitura com a API local do Zotero 7; citar por `@doi:` e `@pmid:` com permissão a cada busca; alerta de retratação pela base do Retraction Watch, comparada no aparelho. Fase 16, leitura e revisão de literatura: um leitor de PDF dentro do app (candidato PDF.js, Apache-2.0, sujeito a aprovação; PDFs de outras pessoas só depois do isolamento da fase 14) com destaques que viram notas citáveis, matriz de extração com o trecho de cada célula, triagem de revisão sistemática com diagrama PRISMA 2020 e revisão às cegas a dois, revisão espaçada (candidata `fsrs`, sujeita a aprovação). Fase 17, escrita: modo tese ABNT (NBR 14724) com saída em PDF e DOCX, manuscrito em capítulos com metas e versões, comentários e controle de alterações do orientador, cifrados ponta a ponta.
- Só documentação: nenhum código do app mudou nesta versão.

### Corrigido (revisão local antes do PR)

- A seção "Próximos passos" dos quatro READMEs ainda contava catorze fases (de 0 a 13), mesmo depois da fase 14. Agora conta dezoito (de 0 a 17).

### Corrigido (revisão do CodeRabbit no PR #46)

- A tabela do começo do plano não listava a fase 14 entre as dependências da fase 16, embora o leitor de PDF só possa abrir arquivos de outras pessoas depois do isolamento dela. Agora a tabela diz isso.

## [v0.9.13] - 2026-12-02

### Em linguagem simples

#### Ajustes

- Com a busca por sentido ligada, o app lê o texto de cada PDF anexado uma vez, em segundo plano, depois das notas, e guarda no cofre cifrado os trechos com a página de cada um. A janela da busca por sentido mostra quantos PDFs já foram lidos.
- A barra de busca acha uma nota pelo que está no PDF dela, por palavra ou por sentido, e diz em que página ("no PDF, p. 2"); quando a nota foi achada pela palavra, ela aparece destacada no trecho.
- Na tabela da biblioteca, o filtro de palavras procura também no texto dos PDFs. Um artigo achado assim mostra o trecho e a página abaixo do título; um achado só pelo sentido diz "por sentido". Os filtros de tipo de estudo e de anos continuam valendo.
- Um PDF na lixeira, ou apagado, sai da busca na hora; volta com a nota restaurada. Um PDF feito só de imagens de texto (digitalizado) não tem o que ler, e um arquivo danificado é pulado.
- Limites: até 500 páginas e 300 trechos por PDF. A busca por palavra dentro dos PDFs também depende do modelo, porque é na leitura que o texto entra no índice.
- Correções da revisão, antes de abrir o PR: o limite da busca conta artigos, não trechos, então PDFs que repetem uma palavra comum não escondem os outros; o filtro da biblioteca continua exato, e o que só tem o mesmo sentido aparece quando nenhum artigo tem as palavras; "COVID-19", "IL-6" e outras palavras com pontuação agora são achadas, também nas notas; e os colchetes de citações e links não aparecem mais como destaque.
- Correções da revisão do CodeRabbit no PR #45: uma palavra hifenizada ("follow-up") acha o PDF em que ela foi quebrada entre duas linhas; uma palavra digitada com o acento como sinal separado acha a palavra acentuada, também nas notas.


### Adicionado

- Fase 9, item 4, segunda parte: a busca dentro do texto dos PDFs, por palavras e por sentido. Com a busca por sentido ligada, o indexador em segundo plano lê cada PDF uma vez por modelo, depois das notas e um PDF por vez, e guarda no cofre os trechos com a página de cada um. A trava do cofre só fica presa para tirar o arquivo e para gravar; a leitura do PDF e os vetores são feitos sem ela.
- `qn_semantic::chunk::page_chunks`: trechos de 120 palavras, com 30 de sobreposição, que nunca atravessam uma página, então a página citada é exata. No máximo 300 trechos por PDF (`MAX_PDF_CHUNKS`). Uma palavra partida no fim da linha ("pós-\noperatório") é juntada só quando a linha seguinte começa em minúscula, para não juntar um hífen de verdade ("COVID-\n19").
- Migração 9 do cofre: `attachment_semantic` (qual modelo já leu cada PDF), `attachment_chunks` (trecho, página e vetor) e o índice de palavras `attachment_fts` (FTS5 sem acentos), mantido em dia por gatilhos. Apagar um PDF ou a nota dele apaga em cascata os trechos e as palavras. Um arquivo danificado ou que sumiu é gravado com zero trechos, para o indexador seguir em frente.
- `qn_core::{PdfHit, pdf_passages}` e `Workspace::{pdf_semantic_pending, pdf_for_index, pdf_semantic_save, pdf_semantic_progress, search_pdfs}`: o melhor trecho de cada nota por palavras e por sentido, unidos por *reciprocal rank fusion*. Um trecho que traz as palavras digitadas aparece no lugar de um que só tem o mesmo sentido. PDFs na lixeira ficam de fora, e os vetores de um PDF apagado (aqui ou em outro aparelho) saem da memória na busca seguinte.
- A barra de busca junta três listas (palavras das notas, sentido das notas e PDFs) e `SearchHit.page` diz a página quando o trecho mostrado veio de um PDF; a lista mostra "no PDF, p. 2".
- Comando `pdf_search` e, em `semantic_status`, `pdf_indexed` e `pdf_total`. A janela da busca por sentido mostra "Lendo os PDFs: 1 de 3" depois de preparar as notas, e quantos PDFs foram lidos.
- Na tabela da biblioteca, o filtro de palavras procura também nos PDFs (depois de uma pausa na digitação) e mostra o trecho e a página abaixo do título do artigo; um achado só pelo sentido diz "por sentido". Os filtros de tipo de estudo e de anos continuam valendo, e uma busca que falha deixa a tabela filtrada só pelas fichas.

### Corrigido (revisão local antes do PR)

- Um trecho que atravessava duas páginas citava a primeira, mesmo para palavras impressas na segunda. Agora nenhum trecho atravessa páginas.
- A junção de palavras partidas no fim da linha olhava só o começo da linha seguinte e deixava de juntar uma segunda palavra partida nela.
- O limite da busca por palavras nos PDFs contava trechos, não notas: alguns PDFs que repetem uma palavra comum em todos os trechos tiravam da lista os outros artigos que também a têm. Agora o melhor trecho de cada nota é escolhido antes do limite, que passa a contar notas.
- Na tabela da biblioteca, qualquer filtro mostrava também artigos sem relação, achados só pelo sentido (o mais parecido sempre entra), e a tabela nunca chegava a um resultado exato ou vazio. Agora o filtro continua exato; os artigos achados só pelo sentido aparecem apenas quando nenhum artigo tem as palavras, e a contagem avisa ("nenhum tem essas palavras; estes falam do assunto nos PDFs").
- Uma palavra com pontuação dentro ("COVID-19", "IL-6", "SARS-CoV-2") nunca era achada, nem nas notas nem nos PDFs: virava "COVID19", e o índice guardou "covid" e "19". Agora vira a sequência das partes, na ordem.
- Os colchetes do próprio texto (a citação "[12]" de um artigo, o link "[texto](url)" de uma nota) eram desenhados como destaque no trecho mostrado, e um colchete cortado pelas reticências destacava o pedaço errado. Agora viram parênteses, e só a palavra achada fica destacada.


### Corrigido (revisão do CodeRabbit no PR #45)

- Uma palavra quebrada com hífen no fim da linha de um PDF ("follow-" e "up") é guardada junta ("followup"), mas a busca por "follow-up" procurava só as partes em sequência e não a achava. Agora uma palavra com pontuação no meio procura as duas formas: as partes em sequência e as partes juntas.
- Um acento digitado como sinal separado (o "e" seguido do acento agudo combinante) cortava a palavra em duas na busca, enquanto o índice a guarda inteira. Agora a busca mantém na palavra os acentos que o índice remove, como ele faz, nas notas e nos PDFs.
- O teste da busca por sentido nos PDFs passava só pelas palavras, porque o índice ignora acentos. Agora ele usa uma consulta sem nenhuma palavra do PDF e confere que o trecho veio pelo sentido.
- O README dizia que a palavra aparece destacada em todo trecho; um trecho achado só pelo sentido não tem a palavra. Agora diz que o destaque vale para o que foi achado pela palavra.

## [v0.9.12] - 2026-12-02

### Em linguagem simples

#### Ajustes

- Na lista de notas, "Ver como biblioteca" mostra os artigos da pasta escolhida, e das pastas dentro dela, numa tabela no lugar do editor: título, autores, ano, periódico, tipo de estudo e PDFs. Funciona também para as notas sem pasta e para todas as notas. A coluna da pasta aparece só quando os artigos vêm de mais de uma pasta; as notas sem pasta contam como um grupo.
- Clique no nome de qualquer coluna, inclusive a pasta e os PDFs, para ordenar por ela, e de novo para inverter. Os filtros procuram palavras no título, nos autores, no periódico e no DOI (sem diferença de acentos), por tipo de estudo e por intervalo de anos. Clicar no título abre o artigo.
- A busca por sentido dentro dos PDFs vem na próxima versão.
- Correções da revisão, antes de abrir o PR: um artigo de uma subpasta agora abre pela tabela; editar uma nota que não está na lista não a coloca mais nela; e o erro de uma pasta não fica na tela enquanto outra carrega.
- Correções da revisão do Kody e do CodeRabbit no PR #44: uma leitura que termina depois de a tabela fechar é ignorada; um DOI inválido não entra mais no filtro; a contagem de PDFs se atualiza quando um PDF chega por sincronização ou é adicionado; abrir pelo assistente a nota já selecionada fecha a tabela.


### Adicionado

- Fase 9, item 4, primeira parte: a vista de biblioteca. Na lista de notas, o botão "Ver como biblioteca" troca o editor por uma tabela com os artigos do lugar escolhido (uma pasta com as pastas dentro dela, as notas sem pasta ou todas as notas): título, autores, ano, periódico, tipo de estudo e PDFs, mais a pasta quando os artigos estão em mais de uma. Não aparece na lixeira nem numa busca.
- Ordenação por qualquer coluna, inclusive a pasta e a quantidade de PDFs (um segundo clique inverte; o padrão é o ano, do mais novo ao mais antigo). O que falta numa coluna fica por último nos dois sentidos, e o empate segue a ordem do título.
- Filtros por palavras (todas precisam aparecer no título, nos autores, no periódico ou no DOI, sem diferença de acentos ou maiúsculas), por tipo de estudo (inclusive "sem tipo de estudo") e por intervalo de anos; um artigo sem ano fica de fora quando há limite de ano. A contagem diz quantos passam ("1 de 3 artigos").
- Clicar no título abre a nota do artigo, mesmo quando ela está numa subpasta e não aparece na lista ao lado.
- `qn_core::LibraryEntry` e `Workspace::library`: os artigos (notas de texto com ficha) de uma pasta e das pastas dentro dela, com a ficha e quantos PDFs cada um tem. A árvore de pastas é percorrida com proteção contra ciclos, a lixeira fica de fora, e uma pasta que não existe dá `not_found`.
- Comando `library_list`, que devolve a ficha no mesmo formato da ficha do artigo.
- A busca por sentido dentro do texto dos PDFs, a segunda parte do item 4, vem na próxima versão.

### Corrigido (revisão local antes do PR)

- Um artigo de uma subpasta, aberto pela tabela, não abria: o editor procurava a nota só na lista da pasta escolhida. Agora abre pelo próprio resumo da nota.
- Editar uma nota que a lista ao lado não mostra (aberta pela tabela, ou deixada aberta ao trocar de pasta) a colocava nessa lista até a próxima leitura. Agora a lista só atualiza as notas que já mostra.
- O erro de leitura de uma pasta continuava na tela enquanto a tabela de outra pasta carregava.
- Com a nova ordenação pela pasta (pedida na revisão do CodeRabbit), trocar para um lugar com uma pasta só deixava a tabela ordenada por uma coluna que some. Agora ela volta ao padrão, o ano do mais novo ao mais antigo.

### Corrigido (revisão do Kody no PR #44)

- Uma leitura da tabela que terminasse depois de a tabela fechar ainda tentava atualizá-la. Agora fechar a tabela, ou trocar de lugar, anula a leitura em andamento.

### Corrigido (revisão do CodeRabbit no PR #44)

- Um DOI inválido entrava nas palavras do filtro, embora a ficha o trate como vazio. Agora fica de fora.
- Um PDF que chegava por sincronização, sem outra mudança nas notas, ou que era adicionado a uma nota já existente, não atualizava a contagem de PDFs da tabela aberta. Agora a tabela lê de novo quando os anexos de uma nota mudam.
- As colunas da pasta e dos PDFs não tinham ordenação. Agora têm: a pasta pelo nome (as notas sem pasta formam um grupo) e os PDFs pela quantidade, começando pela maior.
- Abrir pelo assistente de perguntas a nota que já estava selecionada deixava a tabela na tela. O mesmo valia para as outras janelas que abrem uma nota. Agora todas fecham a tabela.
- O README dizia que a coluna da pasta aparece sempre que a vista abrange as notas sem pasta ou todas as notas. Agora diz a regra certa: ela aparece só quando os artigos vêm de mais de uma pasta.

## [v0.9.11] - 2026-12-02

### Em linguagem simples

#### Ajustes

- Abaixo da ficha do artigo, "Resumir pelo PDF" faz o modelo do assistente ler o começo do PDF (até quatro páginas, cerca de 8 mil caracteres) e montar um resumo no roteiro que o tipo de estudo pede: PICOT para ensaios, PECO para estudos observacionais, PIRD para diagnóstico, SPIDER para qualitativos, PCC para revisões de escopo, e objetivo, método, resultados e conclusão para o resto. Se a ficha ainda não tem o tipo de estudo, o modelo classifica antes e anota na ficha; você também pode escolher o roteiro.
- Cada campo mostra a página e o trecho de onde veio. O app confere o trecho nas páginas e, ao redor dele, os números (pelo valor: 31,5 não vira 3,15), pelo menos metade das palavras e se a frase diz "não" onde o artigo diz "não"; o que não confere fica como "não encontrado", nunca inventado.
- Qualquer campo pode ser corrigido, com quebras de linha. Uma nova leitura no mesmo roteiro mantém o que você corrigiu, inclusive uma correção feita em outro aparelho antes de sincronizar; trocar de roteiro recomeça, e o app pergunta antes de descartar as suas correções.
- Correções da revisão, antes de abrir o PR: um número com a vírgula no lugar errado (3,15 em vez de 31,5) ou uma frase que diz o contrário do artigo não passam mais; resumir de novo sem escolher o roteiro não troca de roteiro nem apaga correções; uma correção feita em outro aparelho não se perde; e uma sincronização no meio da leitura não descarta o resumo que chegou.


### Adicionado

- Fase 9, item 3: o resumo estruturado do artigo, numa linha "Resumo estruturado" abaixo da ficha. "Resumir pelo PDF" faz o modelo do assistente ler o começo do PDF (até quatro páginas, cerca de 8 mil caracteres no total) e preencher os campos do roteiro que o tipo de estudo pede: PICOT (intervenção e revisão sistemática), PECO (observacional), PIRD (diagnóstico), SPIDER (qualitativo), PCC (revisão de escopo) ou objetivo, método, resultados e conclusão (os demais). A pessoa também pode escolher o roteiro.
- Sem tipo de estudo na ficha, o modelo classifica o desenho antes, a partir da lista fechada da ficha, e o tipo entra na ficha (só se o campo estava vazio).
- `qn_core::{Outline, Summary, SummaryField}` e `Workspace::{summary, keep_summary, correct_summary}`: o resumo fica na nota, ao lado do texto, sincronizado cifrado com ela, com um campo por item do roteiro, na ordem. Cada campo guarda a página e o trecho de onde veio; textos são cortados em 600 caracteres e trechos em 400. A leitura e a correção de cada campo são entradas separadas (`summary/<roteiro>/read/<campo>` e `summary/<roteiro>/mine/<campo>`), então uma correção feita em outro aparelho sobrevive a uma leitura feita aqui antes da sincronização. A correção guarda as quebras de linha.
- `qn_ask::summary`: cada campo é conferido nas páginas antes de ficar. O trecho citado precisa estar impresso numa delas (a página informada pelo modelo é trocada pela primeira que o traz, se ele errou). Ao redor do trecho (600 caracteres de cada lado), todo número do campo precisa aparecer com o mesmo valor (31,5 e 31.5 batem; 3,15 não; "1,000" vale mil ou um), pelo menos metade das palavras também, e o campo precisa negar o que o trecho nega ("não", "sem", "not", "never", "sin", "不"…; "no" só conta fora do português). Um campo que falha fica vazio, como "não encontrado", e a janela diz quais foram deixados de fora. Uma resposta ilegível é pedida de novo uma vez, com o motivo; na segunda, nada é gravado.
- Correções da pessoa: cada campo tem "Corrigir", e o texto dela fica marcado "(corrigido por você)". Uma nova leitura no mesmo roteiro mantém o que foi corrigido; trocar de roteiro recomeça, e o painel pergunta antes de descartar ("Resumir e descartar", "Manter como está").
- Comandos `summary_get`, `summary_make` e `summary_correct`. A leitura divide o modelo com as outras ferramentas, uma de cada vez (`model_busy_summarizing`), para com "Parar" sem gravar, e não começa em nota na lixeira, só de leitura, sem ficha, sem PDF ou com PDF sem texto (`summary_no_text`).
- `qn_cite::first_pages_texts`: o texto das primeiras páginas separado por página, para cada campo dizer de qual veio.
- `qn_cite::fold_with_offsets`: a mesma dobra de `fold` (sem acentos, pontuação nem maiúsculas), com a posição de cada letra no texto original, para achar o trecho na página e ler o que está ao redor dele.

### Corrigido (revisão local antes do PR)

- Um número com a vírgula deslocada passava (3,15 contra 31,5 impresso), porque a conferência comparava só os dígitos. Agora compara o valor, e um "1,000" ambíguo vale mil ou um.
- Um campo que dizia o contrário do trecho passava ("reduziu a mortalidade" contra "não reduziu a mortalidade"), e números e palavras podiam vir de qualquer parte das páginas. Agora são conferidos ao redor do trecho, e a negação precisa ser a mesma.
- "Resumir pelo PDF" sem roteiro escolhido, com um resumo de outro roteiro já na nota, trocava de roteiro pela classificação e apagava as correções sem perguntar. Agora segue o roteiro que já está lá.
- O painel anunciava que o tipo de estudo entrou na ficha mesmo quando ele já estava lá.
- O resumo inteiro era uma entrada só: uma leitura feita aqui antes de sincronizar apagava a correção feita em outro aparelho. Agora cada campo tem a sua leitura e a sua correção.
- Uma sincronização da nota no meio da leitura fazia o painel jogar fora o resumo que acabara de chegar; e as quebras de linha da correção sumiam. Os dois foram corrigidos.

## [v0.9.10] - 2026-12-02

### Em linguagem simples

#### Ajustes

- O [plano de maturidade](docs/PLANO-DE-MATURIDADE.md) ganhou a fase 14, para uma versão em nuvem: um arquivo enviado não pode tomar o controle do servidor, alcançar o banco, os segredos ou a rede interna, modificar a plataforma nem servir para tirar dados de lá.
- A base é que o servidor nunca abre os arquivos: eles chegam cifrados. O risco fica no aparelho de quem abre, onde um arquivo com armadilha que tome o aparelho age com as chaves e as permissões daquela conta, inclusive em notas compartilhadas em que ela é editora; a cifra não impede isso. Por isso a fase junta cotas por conta, um contêiner sem privilégios e sem saída para a internet, testes que tentam ler arquivos de outra conta e, no aparelho de quem recebe, a leitura do PDF num processo separado e isolado, a cópia limpa e um antivírus local opcional.
- Só documentação: nenhum código do app mudou nesta versão.


### Adicionado

- Fase 14 no plano de maturidade (`docs/PLANO-DE-MATURIDADE.md`): defesa dos arquivos enviados a uma versão em nuvem. A regra central é que o servidor nunca interpreta o conteúdo de um arquivo (os anexos chegam cifrados ponta a ponta), a ser conferida por um teste no CI que ainda não existe; entram cotas por conta e limpeza de pedaços órfãos, fuzzing do leitor do protocolo, isolamento do contêiner com a saída de rede bloqueada e um papel mínimo no Postgres, testes de autorização com identificadores forjados, manifesto assinado com contador guardado em cada aparelho contra versões antigas e arquivos omitidos, limites contra extração por aparelho roubado, a inspeção no aparelho (leitura do PDF em processo separado e isolado, sem rede nem acesso aos arquivos da pessoa, cópia limpa, nome de arquivo limpo, antivírus local opcional), a caixa de areia caso a nuvem um dia processe arquivos, e detecção e resposta com backup imutável.
- Só documentação: nenhum código do app mudou nesta versão.

## [v0.9.9] - 2026-12-02

### Em linguagem simples

#### Ajustes

- Se você roda um servidor GROBID, informe o endereço em "Servidor GROBID (opcional)", ao abrir a ficha do artigo. Aí "Ler com o GROBID" lê as duas primeiras páginas do PDF e preenche só os campos vazios da ficha.
- Só vai uma cópia dessas duas páginas, sem as suas anotações nem os metadados do arquivo, e o GROBID é instruído a não consultar o Crossref por conta própria. Um servidor neste computador não precisa de pergunta; um em outra máquina só recebe as páginas depois que você confirma, a cada leitura, e só por https.
- O que o GROBID devolve passa pelo mesmo filtro do modelo: só fica o que as páginas trazem impresso, e o DOI só entra depois que você confere. O endereço do servidor fica só neste aparelho.
- Correções da revisão: a cópia não leva mais nada desenhado só nas páginas que ficaram de fora (nem por recursos compartilhados, nem por glifos de fontes Type 3), tira arquivos associados, XMP e dados privados de qualquer objeto, e mantém os perfis de cor de que as páginas enviadas precisam. Quando não dá para saber o que a cópia levaria, ela não é feita e nada é enviado.


### Adicionado

- Fase 9, parte H: o GROBID como terceira camada da ficha do artigo, opcional. Quem roda o próprio servidor GROBID (Apache-2.0) informa o endereço em "Servidor GROBID (opcional)", ao abrir a ficha; com ele, "Ler com o GROBID" envia uma cópia das duas primeiras páginas do PDF e preenche só os campos vazios. Um servidor neste computador é usado na hora; um em outra máquina é nomeado numa pergunta antes de cada leitura ("Enviar para grobid.exemplo.org", "Agora não").
- `qn_core::parse_grobid_url` e `Workspace::{grobid_server, set_grobid_server}`: o endereço só aceita http para este computador (`localhost`, `127.x.x.x`, `[::1]`); em outra máquina exige https. Usuário, senha, consulta (`?`), fragmento (`#`) e partes "." ou ".." no caminho são recusados, para o que foi digitado ser o lugar para onde as páginas vão. O endereço fica na tabela `meta` do cofre, cifrado e só neste aparelho, sem sincronizar.
- `qn_cite::first_pages_pdf`: a cópia enviada tem só as primeiras páginas, sem anotações, ações, formulários, anexos embutidos, XMP, dicionário Info, sumário nem árvore de estrutura. Um PDF cifrado não gera cópia, e nada é enviado.
- `qn_ask::grobid` (recurso `consulta`, que reaproveita o `ureq`; nenhuma dependência nova): um POST para `/api/processHeaderDocument` pedindo BibTeX, com `consolidateHeader=0` para o GROBID não consultar o Crossref por conta própria. Sem redirecionamentos, sem proxy para o servidor deste computador, resposta lida até 1 MiB e 90 segundos de limite.
- `qn_ask::metadata::ground`: o que o GROBID devolve passa pelas mesmas regras do modelo. Só fica o que as páginas imprimem, um autor que elas não trazem cai, e o DOI só é oferecido ("Acrescentar à ficha"), nunca gravado direto.
- Comandos `grobid_get`, `grobid_set` e `reference_grobid`. O último recebe o servidor que a pergunta nomeou e não envia nada se o configurado agora é outro (`grobid_server_changed`), se não há servidor, se a nota está na lixeira ou é só de leitura, se não tem PDF ou texto, ou se a ficha já tem título, autores, periódico, ano e DOI. Cada falha nomeia o servidor e não muda a ficha.

### Corrigido (revisão local antes do PR)

- A cópia das páginas levava o identificador do arquivo (`ID`, no trailer), que diria ao servidor de que arquivo ela veio, e ainda o XMP próprio de cada página e os dados privados do programa que fez o PDF (`PieceInfo`). Agora saem os três, com a miniatura e as contas de artigo das páginas, e o `Collection` de um portfólio.
- Trocar ou esquecer o servidor enquanto a pergunta sobre o anterior estava aberta escondia o botão "Ler com o GROBID" até reabrir a nota. A pergunta agora some quando o servidor muda.

### Corrigido (revisão do Kody no PR #41)

- Fechar a ficha enquanto o cofre ainda guardava o endereço do GROBID deixava os campos do painel serem atualizados depois de ele sair da tela. Agora só a ficha, que continua aberta, fica sabendo do servidor guardado (e o botão "Ler com o GROBID" aparece); o painel fechado não é mais tocado.

### Corrigido (revisão do CodeRabbit no PR #41)

- A cópia das primeiras páginas ainda podia levar arquivos anexados ao documento ou a uma página pela chave `AF` (arquivos associados), que não passa por `Names`. Agora `AF` sai do catálogo e de cada página mantida.
- Quando as páginas compartilham um mesmo dicionário de recursos (herdado da árvore de páginas, como muitos programas fazem), um formulário ou uma imagem desenhados só na página três continuavam na cópia, porque ainda eram citados nesse dicionário. Agora cada página mantida, e cada formulário, padrão, máscara ou fonte Type 3 com que ela desenha, fica só com os recursos que o seu conteúdo usa. Uma página cujo desenho não se lê não leva recurso nenhum, e um formulário que não se lê impede a cópia: nada é enviado.
- A poda de recursos tratava qualquer `XObject` como formulário e tentava ler seu conteúdo. Uma imagem JPEG (`DCTDecode`) numa página mantida, que o leitor de PDF não descompacta, impedia a cópia e a leitura pelo GROBID não acontecia. Agora só formulários e padrões de ladrilho são lidos como desenho; imagens, padrões de sombreado e fontes comuns ficam como estão, e uma chave `Resources` avulsa num deles sai, para não manter alcançável o dicionário compartilhado.
- Os espaços de cor `DefaultGray`, `DefaultRGB` e `DefaultCMYK` valem sem ser citados pelo conteúdo: recolorem uma imagem em `DeviceGray` ou o que é pintado com `g`, `rg` ou `k`. A poda os tirava, e a página mantida podia aparecer com outras cores. Agora cada um fica só quando o que é mantido pinta naquele espaço. A leitura acompanha a cor de preenchimento e a de contorno de cada fluxo (com `q`/`Q` e o modo de texto `Tr`) e anota o espaço padrão só quando algo é pintado: o preto inicial conta como cinza, mas uma página que troca para RGB ou CMYK antes de pintar não leva o `DefaultGray`. Um formulário começa nas cores em que foi desenhado, preenchimento e contorno em separado, e só o que ele de fato pinta conta (nos recursos dele, quando tem os seus); um glifo Type 3 pinta nas cores do texto; um padrão ou uma máscara começa no cinza inicial. Uma máscara de imagem pinta na cor de preenchimento; uma imagem comum, um sombreado e um espaço de cor em uso contam só pelo espaço em que pintam, não pelas cores atuais. Um perfil de cor usado só numa página descartada não vai na cópia.
- Uma fonte Type 3 desenha cada glifo com um conteúdo próprio (`CharProcs`), que pode desenhar formulários. A cópia levava todos os glifos, e um glifo mostrado só na página três levava junto o que ele desenha. Agora a leitura anota os códigos que o texto das páginas mantidas mostra com cada fonte e traduz pela codificação da fonte (`Differences`): só esses glifos ficam, e só os recursos deles são seguidos. Quando não dá para saber quais glifos aparecem (texto mostrado antes de o conteúdo escolher uma fonte, ou uma codificação que depende de outra), nenhuma cópia é feita e nada é enviado.
- A tradução dos códigos pela `Differences` levava os dois glifos quando a codificação dava dois nomes ao mesmo código, e ignorava um código mostrado que ela não cita. Os leitores resolvem esses dois casos de jeitos diferentes (para um código sem nome, uns mostram o glifo `.notdef`, outros o da codificação padrão), então agora qualquer um deles impede a cópia e nada é enviado.
- Os glifos de uma fonte Type 3 eram lidos emendados, e um glifo herdava as cores que o anterior trocou; um glifo pintado na cor do texto podia perder o `DefaultGray`. Agora cada glifo é lido do zero, a partir do estado do texto, e um glifo pinta nas cores de preenchimento e de contorno do texto, qualquer que seja o modo `Tr`.
- Uma fonte escolhida por um estado gráfico (`gs` com a entrada `Font` do `ExtGState`) não era seguida, e uma fonte Type 3 escolhida só assim ia com os recursos sem poda. Agora ela é tratada como a escolhida por `Tf`.
- Arquivos associados (`AF`), XMP próprio (`Metadata`) e dados privados do programa (`PieceInfo`) saíam só do catálogo e das páginas, mas também podem estar num formulário, numa imagem, numa fonte ou na lista de propriedades de um conteúdo marcado. Agora saem de todo dicionário da cópia, assim como a referência de um formulário à página de outro arquivo (`Ref`), cujo arquivo pode vir embutido. O desenho fica igual.

## [v0.9.8] - 2026-12-02

### Em linguagem simples

#### Ajustes

- Com um DOI na ficha do artigo, "Buscar na internet" procura o artigo no Crossref ou no OpenAlex e preenche só os campos vazios, agora incluindo volume, número, páginas e editora.
- Antes de cada busca, a ficha pergunta: mostra o DOI que vai sair, avisa que o serviço fica sabendo qual artigo você está lendo e deixa você escolher o serviço. Só o DOI é enviado, sem e-mail nem outro dado da nota, e a pergunta volta toda vez.
- Se o DOI da ficha mudar entre a pergunta e o clique, nada é enviado. Uma resposta sobre outro DOI é descartada, e cada falha (sem internet, DOI desconhecido, serviço pedindo pausa) é explicada sem mexer na ficha.
- Correções da revisão: o DOI é conferido de novo na hora de gravar, fechar o painel durante a busca não deixa a nota desatualizada na lista, os redirecionamentos dividem um só limite de tempo, e títulos com "&#x03B2;" ou "x<y" aparecem certos.


### Adicionado

- Fase 9, parte G: consultar o DOI no Crossref ou no OpenAlex, só com permissão a cada busca. Com um DOI na ficha, "Buscar na internet" mostra antes a pergunta, com o DOI que vai sair, o aviso de que o serviço fica sabendo qual artigo a pessoa está lendo e a escolha do serviço ("Buscar no Crossref", "Buscar no OpenAlex", "Agora não"). Nada é lembrado: a pergunta volta a cada busca. A resposta preenche só os campos vazios da ficha, como o modelo.
- `qn_ask::doi_lookup` (recurso `consulta`, que reaproveita o cliente `ureq` já usado para baixar os modelos; nenhuma dependência nova): envia só o DOI, num GET por HTTPS, com um user agent que diz só "QuarkNotes/versão". Sem e-mail (o Crossref pede um para a fila "educada"; o app não dá), sem cookie, sem outro campo da ficha. Redirecionamentos só são seguidos dentro do mesmo serviço, a resposta é lida até 4 MiB e a busca toda tem 20 segundos. Partes "." ou ".." no DOI são recusadas e o resto é codificado no caminho, para nada no DOI mudar o que é pedido.
- `qn_cite::from_crossref` e `qn_cite::from_openalex` traduzem as respostas para a ficha (CSL-JSON): título sem as marcas do XML do editor ("<i>", "&amp;"), autores (pessoas e organizações), periódico, data com ano plausível, volume, número, páginas e editora. Uma resposta sobre outro DOI é descartada inteira, para nada cair na ficha errada.
- `Workspace::fill_reference` também preenche volume, número, páginas e editora, só quando vazios. O painel mostra esses campos quando existem, sem mudar a contagem "x de 6".
- Comando `reference_lookup`: recebe o DOI que a janela mostrou na pergunta e não envia nada se o DOI da ficha já é outro (`reference_doi_changed`), se a nota está na lixeira ou é só de leitura. Cada falha diz o que houve (sem conexão, DOI desconhecido, serviço pedindo pausa, resposta que não serve) e não muda nada.

### Corrigido (revisão do PR)

- O DOI da ficha é conferido de novo na mesma trava que grava: se mudou enquanto o serviço respondia (sincronização, edição), nada do outro artigo é gravado.
- Fechar o painel durante a consulta, a confirmação do DOI ou a leitura pelo modelo não deixa mais a lista e o editor com a versão antiga da nota.
- Os redirecionamentos dividem um só limite de 20 segundos para a busca inteira, corpo da resposta incluído.
- Títulos: referências numéricas como "&#x03B2;" viram "β" (lidas uma vez só, "&amp;lt;" continua "&lt;"), e comparações como "x<y and z>w" não são mais tomadas por marcação; só tags inteiras de HTML ou com prefixo (jats:, mml:) são retiradas.
- A mensagem de resposta ilegível passa a dizer também que a resposta pode não ter sido lida, nos 4 idiomas.

## [v0.9.7] - 2026-12-02

### Em linguagem simples

#### Ajustes

- Uma nota de artigo com PDF mostra, acima do texto, a "Ficha do artigo": título, autores, periódico, ano, DOI e tipo de estudo. "Preencher pelo PDF" faz o modelo do assistente ler as duas primeiras páginas e preencher os campos vazios.
- O modelo não inventa: só fica o que as páginas trazem impresso, e a janela diz o que ficou de fora por isso. O DOI que o modelo encontra só entra na ficha depois que você confere, porque pode ser o de um artigo citado. O que a ficha já tem nunca é trocado, e o texto da nota só é reescrito se você ainda não mexeu nele.
- Com a nuvem ligada, essas duas páginas vão para o modelo da nuvem, e o botão avisa antes.
- O DOI impresso no PDF, que aparece ao adicionar o arquivo, agora vai para a ficha com "Acrescentar à ficha", depois que você confere que é do artigo.
- Um DOI que não parece um DOI (como "pendente") conta como vazio e pode ser preenchido; e mandar a nota para a lixeira enquanto o modelo lê não grava nada nela.


### Adicionado

- Fase 9, parte F: a segunda camada da ficha do artigo. Uma nota de referência com PDF ganhou, acima do texto, a linha "Ficha do artigo" (`ReferencePanel`): quantos campos estão preenchidos, os campos (título, autores, periódico, ano, DOI e tipo de estudo) quando a pessoa abre a linha, e "Preencher pelo PDF". O modelo do assistente lê as duas primeiras páginas do PDF (`qn_cite::first_pages_text`, até 6 mil caracteres) e devolve um objeto JSON de chaves fixas (`qn_ask::metadata`); a resposta passa por `clean()`, é conferida e, se não serve, é pedida de novo uma vez, com o motivo.
- Nada do que o modelo diz entra sem estar impresso nas páginas: título, periódico e sobrenome de cada autor só ficam se aparecem no texto (comparados sem acentos, maiúsculas nem pontuação, `qn_cite::fold`, e como palavras inteiras quando têm menos de 5 letras); um prenome que as páginas não trazem cai e o sobrenome fica; o ano precisa ser um ano de quatro dígitos impresso; o DOI precisa ser um dos que as páginas imprimem e, mesmo assim, só é oferecido ("Acrescentar à ficha"), porque as primeiras páginas também imprimem os DOIs dos artigos citados. O tipo de estudo é uma escolha de uma lista fixa (intervenção, observacional, acurácia diagnóstica, qualitativo, revisão de escopo, revisão sistemática, outro) e fica guardado na ficha (`quark-study-type`), para o resumo estruturado da parte 3 escolher o roteiro. A janela diz o que foi preenchido e o que ficou de fora por não estar impresso.
- `Workspace::fill_reference`: preenche só os campos vazios da ficha, nunca troca o que ela já tem, seja de quem for. Um título que era só o nome do arquivo do PDF fica marcado (`quark-title-from-file`, que não sai nas exportações) e pode ser trocado pelo título real. O texto da nota é escrito de novo a partir da ficha só enquanto é exatamente o texto gerado da ficha; depois que a pessoa o mudou, ele é dela. A chave de citação não muda, porque a pessoa pode já estar citando o artigo por ela.
- Comandos `reference_get`, `reference_read` (um trabalho do modelo por vez, como as ferramentas de texto, que "Parar" interrompe sem escrever nada) e `reference_use_doi`. A ficha já completa não chama o modelo; uma nota na lixeira, só de leitura, sem ficha, sem PDF ou com um PDF sem texto (imagem escaneada) é avisada antes de o modelo carregar. Com a nuvem ligada, a dica do botão avisa que as duas páginas vão para o modelo da nuvem.
- "Acrescentar à ficha" no diálogo "Adicionar PDF": o DOI que as primeiras páginas imprimem, mostrado desde a v0.9.5 para a pessoa conferir, vai para a ficha quando ela confirma, se a ficha ainda não tem DOI.

### Corrigido (revisão local antes do PR)

- Uma nota mandada para a lixeira enquanto o modelo lia o PDF ainda recebia o que ele achou: o preenchimento agora confere a lixeira de novo, sob a mesma trava da escrita, e não grava nada (`tools_in_trash`).
- Um campo DOI com algo que não é DOI ("pendente") fazia a ficha parecer completa e o botão sumia, embora o núcleo o trate como vazio: a ficha agora diz "não parece um DOI" (`doi_invalid`), o conta como faltando e oferece o preenchimento.
- (Kody) A ficha e o texto da nota eram gravados em duas mudanças: se a segunda falhasse, ficava a ficha nova sob o texto antigo. Agora vão numa mudança só (`Workspace::canvas_put_with_text`): ou ficam as duas, ou nenhuma.
- (CodeRabbit) O DOI escolhido pelo modelo ia direto para a ficha, embora pudesse ser o de um artigo citado. Agora ele fica só oferecido (`doi_to_check`), com o aviso para conferir, e entra quando a pessoa aperta "Acrescentar à ficha".
- (CodeRabbit) Nomes chineses, japoneses e coreanos impressos sem espaço ("李明") eram descartados, porque o sobrenome "李" não aparecia como palavra inteira. Nesses alfabetos o nome é procurado dentro do texto; um sobrenome latino curto ("Li") continua precisando ser palavra inteira, e não acha "Lima".
- (CodeRabbit) Um tipo de estudo `null` ou vazio, vindo de um arquivo importado, impedia o modelo de preencher o tipo. Agora só um valor de verdade conta como preenchido.
- (CodeRabbit) Escolher um modelo na janela do assistente não liberava o botão "Preencher pelo PDF" até trocar de nota. O painel lê de novo se há modelo sempre que essa janela fecha.
- (CodeRabbit) Um sobrenome coreano de uma sílaba ("김") ainda caía: ao comparar, cada sílaba Hangul é decomposta nas suas letras (jamo), que não contavam como escrita sem espaço. Agora contam.
- (Kody) Uma confirmação de DOI ou um preenchimento que terminasse depois de a ficha ser lida de novo (por exemplo, por uma sincronização) trocava a ficha nova pela antiga. Cada resposta agora é numerada e a atrasada é descartada; a lista e o editor ainda são avisados de que a ficha mudou.
- (CI) O teste `a_reply_that_ran_out_of_room_says_so` falhava às vezes: o servidor de mentira tratava como erro o "broken pipe" quando o app desligava logo depois de receber o fim da resposta, antes dos últimos pedaços. Agora essas escritas finais não derrubam o teste; o que o app recebeu continua conferido do lado dele. Sob carga, a falha aparecia em 72 de 960 execuções antes e em nenhuma depois.

## [v0.9.6] - 2026-12-02

### Em linguagem simples

#### Ajustes

- Um PDF anexado numa nota agora aparece nos outros aparelhos da sua conta, inteiro e conferido, e removê-lo num aparelho remove nos outros. Os PDFs guardados antes desta versão também vão.
- O servidor nunca vê o conteúdo do arquivo nem a sua impressão digital: cada PDF vai em pedaços cifrados, sob um nome aleatório, e a impressão digital usa uma chave que só os seus aparelhos têm, então ninguém compara o seu arquivo com uma cópia conhecida por ela. O servidor ainda vê quantos pedaços são, o tamanho de cada um e quando sobem; um PDF de tamanho muito particular pode ser reconhecido por isso.
- Um arquivo que chega diferente do que saiu é descartado e você vê o aviso; o mesmo PDF guardado nos dois aparelhos não é baixado de novo.
- Os PDFs de uma nota compartilhada ainda não chegam a quem recebeu o compartilhamento.

#### Bugs

- O servidor podia derrubar a conexão sempre no mesmo ponto quando um aparelho precisava receber muitas atualizações grandes de uma vez: tudo ia numa mensagem só, maior do que o limite. Agora vai em várias mensagens que cabem no limite.


### Adicionado

- Fase 9, parte E: os PDFs anexados vão para os outros aparelhos da conta. Cada anexo é um documento próprio no servidor de sincronização, de nome aleatório (`asset_salt` do id do anexo), com os pedaços cifrados como itens; cada pedaço sobe com o seu lugar e o total (`piece_blob`), e os dados associados do pedaço já ligam anexo, versão da chave, lugar e total. O id de cada pedaço é um HMAC com chave derivada da Master Key (`AssetIndex::piece_id`), e reenviar um pedaço depois de uma queda é a mesma atualização para o servidor. No máximo 4 pedaços (de até 1 MiB) ficam a caminho ao mesmo tempo. Como o aparelho que envia tem o arquivo inteiro, a confirmação de cada pedaço avança o cursor daquele documento, e uma conexão seguinte não baixa de volta o que ele mesmo enviou. Os PDFs de uma nota compartilhada ainda não chegam a quem recebeu o compartilhamento: a chave do anexo vai só no manifesto de quem anexou.
- O manifesto ganhou a raiz `attachments`: nota, nome, tipo, tamanho, DOI, a chave embrulhada e uma impressão digital com chave (`AssetIndex::fingerprint`, HMAC do SHA-256). O SHA-256 puro nunca sai do cofre, nem dentro do manifesto cifrado; o servidor só vê nomes aleatórios, ids de HMAC e texto cifrado, além do número de pedaços, o tamanho de cada um e a hora em que sobem (um PDF de tamanho muito particular pode ser reconhecido por isso). Guardar, remover e apagar a nota atualizam o manifesto; um cofre de antes desta versão lista seus anexos uma vez ao abrir.
- Ao chegar, os pedaços esperam numa caixa de entrada (`attachment_inbox`, migração 8). Quando todos estão lá e a nota existe, o arquivo é aberto e conferido (chave embrulhada para aquele anexo, cada pedaço no seu lugar, tamanho, impressão digital com chave e PDF de fato) antes de ser guardado; um arquivo que não confere é descartado e o erro aparece. O mesmo arquivo guardado com outro id não é baixado de novo; o cursor desse anexo volta ao início antes de os pedaços saírem da caixa de entrada (se voltar o cursor falhar, os pedaços ficam e a próxima sessão tenta de novo), e se a cópia guardada aqui for removida enquanto ele continua listado, os pedaços dele vêm de novo. Um anexo removido em outro aparelho some aqui. Um arquivo cujos pedaços já chegaram todos é guardado também no começo de cada sessão de sincronização, para o caso de o passo ter parado entre o último pedaço e a gravação. Uma nota apagada em outro aparelho entra em `SyncChanges.attachments`, para a janela não mostrar anexos que já sumiram.
- `SyncChanges.attachments`: as notas cujos anexos mudaram, para a janela ler a lista de novo.

### Corrigido

- Servidor de sincronização: a página de recuperação ia num quadro só, com até 500 itens; itens grandes passavam do limite de 16 MiB, o quadro não podia ser codificado e a conexão caía sempre no mesmo ponto. Agora cada página é dividida em quadros que cabem no limite (`in_frames`). O teto de uma base compactada (`MAX_BASE`) passou ao protocolo, abaixo do limite do quadro; antes era 32 MiB, maior do que um quadro pode levar.

## [v0.9.5] - 2026-12-02

### Em linguagem simples

#### Bugs

- Um PDF cujas primeiras páginas traziam só o DOI de um artigo citado podia ser recusado como repetido, se o cofre já tinha o PDF do citado, ou ficar com o DOI errado e passar a barrar os PDFs do citado. Agora o DOI impresso no texto nunca é tomado como o do artigo: só o DOI dos dados do PDF reconhece o artigo e fica guardado. O impresso aparece na mensagem, para você conferir e acrescentar à ficha se for do artigo, mas só quando os dados do PDF não trazem DOI e as primeiras páginas imprimem um único DOI; quando o PDF já estava no cofre, ele não aparece.
- Um PDF montado de propósito podia fazer o leitor gastar memória além do teto, guardando o tamanho de muitos fluxos dentro de fluxos comprimidos. Esse caminho agora é medido antes da leitura e só ganha um teto próprio, dividido entre esses fluxos, quando juntos passariam de 64 MiB; um PDF comum, mesmo com muitos tamanhos guardados à parte, lê como antes, e a medição nunca demora mais que algumas passadas pelo arquivo.
- Um texto com dezenas de milhares de DOIs diferentes é lido numa passada só, e a busca nas primeiras páginas termina a página em que acha o segundo DOI e não lê outra.


### Corrigido

- PDF dos artigos (fase 9, parte D): um DOI que as primeiras páginas imprimem não é mais tomado como o DOI do artigo, porque pode ser de um artigo citado. Antes, um PDF cujas primeiras páginas traziam só o DOI de um artigo citado era recusado como repetido (se o cofre já tinha o PDF do citado), ou guardava o DOI errado e passava a barrar os PDFs do citado. Agora só o DOI dos metadados do PDF serve para reconhecer o artigo e fica guardado; o impresso volta à parte (`PdfDetails::printed_doi`, `printed_doi` no resultado) só quando os metadados do PDF não têm DOI e as primeiras páginas trazem exatamente um DOI distinto, e a janela o mostra para a pessoa conferir e acrescentar à ficha quando o PDF foi guardado; num resultado de "já está no cofre" ele não aparece.
- Leitor de PDF: o `lopdf` abre sozinho um fluxo de objetos quando o `/Length` de um fluxo está guardado nele, antes do filtro que desconta o orçamento, e o guarda até o fim da leitura. Antes de ler, o arquivo é medido: cada fluxo que o `lopdf` poderia abrir assim (todo `obj` seguido de um fluxo com `/First`, em qualquer ponto do arquivo, com o dicionário lido como o `lopdf` lê) é inflado como o `lopdf` faria, e um que não dá para medir conta o máximo de um fluxo (16 MiB). Se juntos cabem num segundo teto de 64 MiB, o limite de cada fluxo fica o de sempre; só se passam, o teto é dividido entre quantos o `lopdf` pode abrir (no máximo o número de objetos distintos usados como `/Length`, e no máximo o número desses fluxos). Assim um PDF comum com muitos `/Length` guardados à parte não perde mais os seus fluxos de objetos nem as tabelas de referência maiores que a fatia, o que fazia a leitura inteira falhar. As passadas sobre o arquivo antes do `lopdf` são lineares: um comentário cheio de `/Length` é lido uma vez só, não uma vez por nome, mesmo quando a busca por uma referência segue por outros comentários depois dele (o leitor lembra as últimas sequências de comentários que leu, não só a última linha); e a contagem ou a medição que passar de algumas passadas pelo arquivo para e fica com o limite mais estrito (sem a contagem, o teto é dividido por todos os fluxos que o arquivo pode ter). Um arquivo sem `/Length` guardado à parte lê como antes.
- `find_dois` guarda os DOIs já vistos num conjunto, e a busca no texto das primeiras páginas termina a página em que acha o segundo DOI distinto e não lê outra.

## [v0.9.4] - 2026-12-02

### Em linguagem simples

#### Ajustes

- A escolha de ícone das pastas agora mostra uma lista curta, escolhida a dedo e agrupada por tema (pastas e arquivos, marcações, pessoas, saúde, estudo, trabalho, tecnologia, arte, casa e viagem, natureza), em vez dos quatro conjuntos inteiros. São 664 ícones no lugar de cerca de 10 mil, e os desenhos dos ícones que o app carrega caem de cerca de 5,5 MB para 0,6 MB.
- Uma pasta que usava um ícone que saiu da lista não fica sem nada: mostra o ícone de pasta de sempre, com a cor que você escolheu.
- Um teste confere que cada nome da lista existe de fato no conjunto, para um erro de digitação não virar um ícone em branco.


### Alterado

- Ícones das pastas (fase 9, parte C): os catálogos agora levam só uma lista escolhida a dedo (`scripts/folder-icons-list.mjs`), não os conjuntos inteiros. São 664 ícones, cerca de 0,6 MB, no lugar de cerca de 10 mil ícones e 5,5 MB: Tabler 195, Phosphor 156, Lucide 160 e Healthicons 153 (a lista comum mais uma lista própria de saúde). Uma pasta cujo ícone saiu da lista continua mostrando o ícone de pasta de sempre, com a sua cor.
- Teste novo, `folderIcons.test.ts`: as listas não repetem nomes, cada nome existe em algum conjunto (um erro de digitação falha o teste), cada conjunto leva só nomes escolhidos e fica entre 100 e 300 ícones. `folderStyle.test.ts` passou a conferir esses limites no lugar das contagens dos conjuntos inteiros.

## [v0.9.3] - 2026-12-02

### Em linguagem simples

#### Ajustes

- O menu de cada pasta ganhou "Adicionar PDF…", e a barra da nota ganhou "Anexar PDF". O app lê o DOI e os dados do artigo dentro do próprio PDF (metadados ou, se faltarem, o texto das duas primeiras páginas) e põe o arquivo na nota de referência que o cofre já tem para aquele artigo, ou faz uma nota nova com esses dados. O mesmo arquivo, ou o mesmo artigo, nunca é guardado duas vezes: o app diz onde ele já está.
- Cada PDF fica cifrado no cofre com uma chave só dele, guardada embrulhada pela chave mestra, em pedaços de 1 MB que não podem ser trocados de lugar nem cortados sem o app perceber. Ao abrir, o arquivo é conferido; um anexo danificado é recusado, nunca entregue.
- A nota mostra seus PDFs numa linha acima do texto, com o tamanho, "Salvar cópia em Downloads" e "Remover" (com confirmação). O limite é de 100 MB por arquivo, conferido antes de o arquivo ser lido.
- Um PDF malfeito ou hostil não derruba o app: a leitura tem limites de tamanho e qualquer falha vira "sem dados".
- Por enquanto os PDFs ficam só neste aparelho; levá-los aos outros aparelhos do cofre é a próxima parte, sem que o servidor saiba qual arquivo é.
- Correções da revisão, antes de abrir o PR: a cópia salva sempre termina em ".pdf", mesmo que o nome original fosse outro, e um nome sem letras nem números vira "artigo.pdf"; uma nota compartilhada só para leitura não ganha nem perde PDFs; um nome de arquivo mal codificado é recusado em vez de lido pela metade; o nome perde as marcas invisíveis que podem fazer um arquivo parecer outro; e, quando o PDF já está numa nota que foi para a lixeira, o app diz isso e "Abrir nota" leva à lixeira.
- Correções da revisão do PR: um PDF feito de muitos pedaços que se expandem muito tem um teto de memória para o arquivo inteiro, cifrado ou não; um DOI achado no texto só é usado quando as primeiras páginas trazem um só, porque um segundo costuma ser de um artigo citado; títulos com "<" escrito como texto e metadados com aspas simples são lidos certo; "Sobrenome, Nome and Sobrenome, Nome" vira dois autores; a lista de PDFs trava todas as linhas enquanto um é salvo ou removido e não avisa nada depois de fechada; se o PDF não pôde ser guardado e a nota criada para ele não foi para a lixeira, o app diz qual nota sobrou e oferece abri-la; e um PDF danificado pede que seja removido antes de ser anexado de novo.


### Adicionado

- Fase 9, parte D: "Adicionar PDF…" no menu de cada pasta (`PdfDialog`) e "Anexar PDF" na barra da nota (`AttachPdfButton`). O PDF vai para a nota de referência que o cofre já tem para o artigo (mesmo DOI, ou mesmo título, ano e primeiro autor) ou para uma nota nova, feita com os dados lidos do arquivo; sem título dentro, a nota leva o nome do arquivo. A nota mostra seus PDFs numa linha acima do texto (`AttachmentsBar`), cada um com "Salvar cópia em Downloads" e "Remover" (com confirmação).
- `qn-crypto`: `AssetKey` e `WrappedAssetKey`. Cada anexo tem chave própria, embrulhada pela Master Key com uma chave derivada só para anexos (`wrap/assets`); o arquivo é cifrado em pedaços de 1 MiB (`ASSET_CHUNK`), e os dados associados de cada pedaço levam o anexo, a versão da chave, o lugar do pedaço e o total, para um pedaço não ser trocado de lugar, cortado ou levado a outro arquivo. `file_fingerprint` (SHA-256).
- `qn-store`: tabelas `attachments` e `attachment_pieces` (migração 7); o SHA-256 é único, e apagar a nota apaga seus anexos.
- `qn-cite`: `read_pdf` e `looks_like_pdf`. Lê o DOI e a ficha do XMP (`prism:doi`, `dc:title`, `dc:creator` e outros), do dicionário Info e, por último, do texto das duas primeiras páginas, e diz de onde o DOI veio. Um PDF hostil não derruba o app: a descompressão tem limite (16 MiB por fluxo, 4 MiB de texto por página), cada campo tem no máximo 1000 caracteres e qualquer pânico do leitor vira "sem dados".
- `qn-core`: `Workspace::add_pdf`, `attach_pdf`, `attachments`, `attachment_file` e `remove_attachment`; `AttachmentError` e o limite `MAX_ATTACHMENT_BYTES` (100 MiB). Ao abrir, o arquivo é conferido contra o SHA-256 e o tamanho guardados; um anexo que não confere é recusado, nunca entregue.
- Comandos `pdf_add` (o arquivo vai como bytes crus, não como JSON; o nome e a pasta vão em cabeçalhos codificados), `attachments_list`, `attachment_save` e `attachment_remove`.

### Corrigido (antes de abrir, na revisão local)

- `save_pdf`: a cópia salva sempre termina em ".pdf" minúsculo, mesmo que o nome original fosse "leia-me.exe"; um nome sem letras nem números vira "artigo.pdf" em vez de "referencias.txt" ou "pdf".
- `header_text`: um `%` seguido de algo que não é hexadecimal ("%+1") é recusado, em vez de lido como número pelo `from_str_radix`.
- `attach_pdf` e `remove_attachment` recusam uma nota compartilhada só para leitura, e `add_pdf` não põe o PDF numa referência assim: faz uma nota própria.
- Quando o arquivo ou o artigo já está numa nota que foi para a lixeira, o aviso diz isso e "Abrir nota" leva à lixeira; antes, o app dizia que o PDF já estava numa nota que nenhuma lista mostrava.
- O nome guardado perde as marcas que viram a direção do texto (como U+202E, que faz "leia" + marca + "fdp.exe" aparecer como "leiaexe.pdf"); o título feito do nome tira ".pdf" em qualquer caixa (".Pdf").
- Teste da barra lateral: a espera pelo ícone da pasta vai até 4 s, porque abrir o conjunto de ícones pela primeira vez passava de 1 s quando todos os testes rodavam juntos.

### Corrigido (revisão do PR)

- `read_pdf`: os fluxos de objetos (ObjStm) de um arquivo dividem um orçamento só, de 64 MiB; antes, o limite de 16 MiB valia para cada fluxo, e um arquivo com milhares de fluxos pequenos que se expandem muito podia usar memória sem fim. Cada fluxo é expandido uma vez, no filtro de leitura do `lopdf`, e o que passa do orçamento fica de fora, como num arquivo danificado. Num arquivo cifrado, que o `lopdf` lê sem o filtro, o orçamento é dividido pelo número de fluxos que o arquivo pode ter; abaixo de 64 KiB para cada um, o arquivo é guardado mas não lido. O nome `/Encrypt` é achado também escrito com `#xx`, como o `lopdf` lê nomes.
- `read_pdf`: um DOI achado no texto das primeiras páginas só é usado quando é o único DOI ali; um segundo é, muito provavelmente, de um artigo citado. `find_dois` (novo) lista todos, cada um uma vez, e segue depois do fim de cada DOI achado, então uma sequência longa de DOIs sem espaço é lida uma vez só.
- XMP: atributos com aspas simples (`prism:doi='…'`) são lidos; a marcação é recusada antes de as entidades serem lidas, então um `&lt;` no título fica como "<"; a busca do ";" de uma entidade olha no máximo 11 bytes, e uma sequência longa de "&" deixa de custar tempo quadrático.
- `split_authors`: "Smith, John and Doe, Jane" vira dois autores; a regra da vírgula vale dentro de cada parte separada por " and ".
- `AttachmentsBar`: enquanto um PDF é salvo ou removido, os botões de todas as linhas ficam travados; antes, uma ação começada em outra linha podia soltar a trava da primeira. Uma resposta que chega depois de a barra (ou o botão "Anexar PDF") sair da tela não avisa nada.
- `PdfDialog`: quando a referência foi criada, o arquivo não pôde ser guardado e a nota não foi para a lixeira (`import_left_notes`), a janela diz qual nota sobrou, com "Abrir nota", e a lista da pasta é lida de novo; antes, aparecia a frase de uma importação de referências.
- Textos: "Adicionar PDF" diz que nada é guardado quando a nota do artigo já tem um PDF dele; "PDF danificado" diz para removê-lo antes de anexá-lo de novo (o mesmo arquivo é recusado enquanto a cópia danificada está no cofre). Nos quatro idiomas.

### Alterado

- Dependência nova, aprovada: `lopdf` 0.47.0 (MIT), sem os recursos padrão; `docs/LICENCAS.md` regenerado.
- `docs/PLANO-DE-MATURIDADE.md`: item 1 da fase 9 e a primeira camada do item 2 feitos.

## [v0.9.2] - 2026-12-02

### Em linguagem simples

#### Ajustes

- O menu de cada pasta ganhou "Ícone e cor…". Há cerca de 10 mil ícones de quatro conjuntos abertos (Tabler, Phosphor, Lucide e Healthicons, este feito para a saúde), que funcionam sem internet. A busca é pelo nome do ícone, em inglês ("heart", "book"), ou por um dos 12 temas (saúde, estudo, ciência, trabalho e outros), e dá para filtrar por conjunto.
- A cor vem de uma paleta de 11, com um tom para o tema claro e outro para o escuro, todos conferidos em contraste com a barra lateral; ou de uma cor livre, e o app avisa quando ela quase some na barra. "Voltar ao padrão" tira os dois.
- O ícone e a cor ficam guardados com a pasta e chegam aos outros aparelhos do cofre. Um aparelho com uma versão antiga do app não apaga o ícone nem a cor quando mexe na pasta.
- Os ícones são conferidos na hora de montar o app: só entram formas simples de desenho, nunca scripts, links ou imagens. Os créditos e as licenças dos conjuntos estão em [`docs/AVISOS-DE-TERCEIROS.md`](docs/AVISOS-DE-TERCEIROS.md), e o texto de cada licença vai junto com os ícones dentro do app.
- Correções da revisão, antes de abrir o PR: se um dos conjuntos de ícones não abrir, a janela continua avisando que os outros ainda estão carregando; e um nome de cor que não é da paleta nunca é tomado por uma cor dela.
- Correção da revisão do PR: quando o registro que leva as pastas aos outros aparelhos não consegue gravar uma mudança (pasta nova, nome, lugar, ícone ou cor), ela é desfeita também neste aparelho. Antes, este aparelho ficava com a mudança e os outros nunca a recebiam.
- Mais duas correções da revisão do PR: enquanto o ícone e a cor estão sendo salvos, a escolha fica travada, para o que é salvo ser o que aparece na janela; e uma pasta cujo conjunto de ícones não abriu de primeira mostra o ícone assim que o conjunto abre, sem precisar fechar e abrir a barra lateral.


### Adicionado

- Fase 9, parte C: "Ícone e cor…" no menu de cada pasta (`FolderStyleDialog`). Ícones de quatro conjuntos abertos (Tabler, Phosphor, Lucide e Healthicons, 10.137 ao todo), achados pelo nome ou por 12 temas, com filtro por conjunto; 11 cores de paleta, cada uma com um tom para o tema claro e outro para o escuro, e uma cor livre (`input type=color`), com aviso quando ela quase some na barra lateral. A barra lateral desenha o ícone e a cor de cada pasta (`FolderIcon`).
- Build: `scripts/folder-icons.mjs`, um plugin do Vite que lê os SVG dos pacotes e serve cada conjunto como um módulo virtual (`virtual:folder-icons/<conjunto>`), carregado só quando a janela pede. Só passam formas simples (`path`, `circle`, `rect`, `line`, `polyline`, `polygon`, `ellipse`, `g`) com atributos de desenho; um ícone com qualquer outra coisa fica de fora. Os ícones viram dados e são desenhados como elementos SVG do React, sem HTML em texto. O texto da licença de cada conjunto vai junto com os ícones.
- `qn-store`: colunas `icon` e `color` na tabela `folders` (migração 6). `qn-core`: `folder_style` (`valid_icon`, `valid_color`, a paleta), `Workspace::set_folder_style`, e o ícone e a cor no manifesto sincronizado; uma versão antiga do app que regrava a pasta não apaga o ícone nem a cor, e um valor que esta versão não aceita, vindo de outro aparelho, é ignorado. Comando `folder_set_style`.
- `docs/AVISOS-DE-TERCEIROS.md`, com os créditos dos conjuntos de ícones.

### Corrigido (antes de abrir, na revisão local)

- `folderColor`: um nome que todo objeto tem (`constructor`, `toString`) não é mais tomado por cor da paleta (`isPaletteName`, com `Object.hasOwn`).
- `FolderStyleDialog`: quando um conjunto de ícones falha, a janela continua dizendo "Abrindo os ícones…" enquanto os outros ainda carregam, em vez de anunciar a busca como terminada.
- Migração 6: o teste de um cofre da versão 1 agora tem a tabela `folders`, e confere que a pasta antiga ganha ícone e cor vazios.

### Corrigido (na revisão do PR)

- `Workspace::create_folder`, `rename_folder`, `move_folder` e `set_folder_style`: quando o manifesto não grava a mudança, o store volta a como estava (a pasta nova sai), em vez de ficar com uma pasta, um nome, um lugar ou um estilo que os outros aparelhos não recebem (`save_folder`).
- `FolderStyleDialog`: enquanto o salvamento está a caminho, as cores, a cor livre e os ícones ficam desativados, para o que é salvo ser o que a janela mostra; voltam se o salvamento falhar.
- `FolderIcon`: uma pasta cujo conjunto de ícones falhou ao abrir passa a mostrar o ícone assim que outra tentativa do mesmo conjunto dá certo, sem precisar remontar a linha (`onSetLoaded`).

### Alterado

- Dependências novas, aprovadas: `@tabler/icons` 3.52.0 (MIT), `@phosphor-icons/core` 2.1.1 (MIT), `lucide-static` 1.73.0 (ISC) e `healthicons` 3.1.0 (CC0-1.0); `docs/LICENCAS.md` regenerado.
- `docs/PLANO-DE-MATURIDADE.md`: item 7 da fase 9 concluído.

## [v0.9.1] - 2026-12-02

### Em linguagem simples

#### Ajustes

- O menu de cada pasta ganhou "Importar referências…" e "Exportar referências…". Escolha um arquivo exportado do Zotero, do Mendeley ou do EndNote (BibTeX, RIS ou CSL-JSON) e cada artigo vira uma nota na pasta, com a ficha guardada à parte do texto; o que já está no cofre fica de fora e o app diz quantos foram pulados. Para exportar, escolha o formato e use "Copiar" ou "Salvar em Downloads"; um arquivo com o mesmo nome nunca é sobrescrito.
- Uma importação aceita até 2000 referências e 20 MB por vez. Um arquivo maior é recusado antes de ser lido, e um arquivo salvo em outra codificação que não UTF-8 é recusado com o pedido de exportar de novo em UTF-8, para os acentos não entrarem trocados.
- Correções da revisão, antes de abrir o PR: uma quebra de linha no título ou no resumo não cria mais um título falso nem uma lista na nota, e um ponto no meio do título (".csv") não é lido como comando; se a importação falhar no meio, as notas que ela já tinha criado vão para a lixeira; a chave de citação nova não repete a de uma referência na lixeira; um CSL-JSON salvo pelo Bloco de Notas do Windows é lido; um nome de arquivo comprido demais ou reservado no Windows (como "CON") é ajustado, e uma gravação que falha não deixa arquivo pela metade.
- Correção da revisão do PR: um "Copiar" que ainda esperava a área de transferência quando a janela foi fechada não mostra mais "Copiado" nem erro na próxima vez que ela abre.
- Mais correções da revisão do PR: a chave de citação de um CSL-JSON é a que a exportação usa, e continua única no cofre; se alguma nota não puder ir para a lixeira quando a importação falha, o erro diz quantas ficaram; um RIS com cabeçalho longo antes do primeiro TY é reconhecido; um ponto escapado (`\.csv`) aparece no trecho da nota; enquanto "Copiar" espera, nem o formato nem "Salvar" mudam; e "COM0", "COM¹", "LPT³" e "CONOUT$" também ganham prefixo no nome do arquivo.
- Terceira rodada da revisão do PR: um RIS com uma linha de cabeçalho parecida com etiqueta ("UK - based database") antes do primeiro TY é reconhecido; um id que o BibTeX não lê ("a 1") ganha uma chave nova, sem repetir a de outra pasta; e, se alguma nota não puder ir para a lixeira, o diálogo lista todas elas, cada uma com um botão para abrir; depois de abrir uma, as outras continuam listadas no diálogo, até irem para a lixeira.


### Adicionado

- Fase 9, parte B: "Importar referências…" e "Exportar referências…" no menu de cada pasta (`ReferencesDialog`). A importação lê BibTeX, RIS ou CSL-JSON (`qn_cite::detect`/`read`), faz uma nota de texto por referência, com a ficha em CSL-JSON no elemento `csl` da nota, pula o que o cofre já tem (`fingerprint`) e dá a cada nova uma chave de citação que nenhuma outra referência tem. A exportação junta as fichas da pasta no formato escolhido; "Copiar" leva o texto para a área de transferência e "Salvar em Downloads" grava um arquivo novo (`references_save`), com " (2)", " (3)" quando o nome já existe.
- `qn-core`: `Workspace::import_references`, `export_references`, `reference`, `ImportReport`, `ImportError` e os limites `MAX_IMPORT_BYTES` (20 MiB) e `MAX_IMPORT_REFS` (2000); `qn-cite`: `Format`, `detect`, `read`, `write` e `to_csl_item`.

### Corrigido (antes de abrir, na revisão local)

- Uma quebra de linha num título, autor, revista ou resumo não começa mais um bloco novo na nota (título falso, lista numerada), e um ponto no meio do título (".csv", ".box") não vira chamada do Quarkdown; os campos vão para uma linha só e os caracteres especiais do motor são escapados.
- Uma importação que falha no meio desfaz as notas que já tinha feito; uma chave de citação nova não repete a de uma referência que está na lixeira; ler as fichas de uma pasta grande não deixa todas as notas carregadas na memória (`peek_doc`).
- `csl`: arquivo CSL-JSON com BOM (Bloco de Notas do Windows) é lido.
- `save_export`: nome comprido demais é cortado (150 bytes no máximo, sem partir uma letra), nome que o Windows reserva para um aparelho (CON, NUL, COM1, LPT1) ganha `_` na frente, e uma gravação que falha não deixa arquivo pela metade.
- Na janela: arquivo acima de 20 MiB é recusado antes de ser lido, e arquivo que não está em UTF-8 é recusado com uma mensagem que pede para exportar de novo em UTF-8, em vez de entrar com os acentos trocados.

### Corrigido (na revisão do PR)

- `ReferencesDialog`: "Copiar" confere se a janela ainda é a mesma abertura antes de mostrar "Copiado" ou o erro da área de transferência (antes, fechar e abrir de novo enquanto a cópia esperava mostrava o resultado da abertura anterior).
- `ReferencesDialog`: "Copiar" segura o diálogo ocupado até o texto chegar à área de transferência, e o formato fica travado enquanto há exportação em andamento (antes, "Salvar" ou outro formato podiam começar no meio).
- `qn-core::library`: a `citation-key` de um CSL-JSON vira o id da referência antes da escolha de chaves, e o registro guardado leva a chave final; as chaves reservadas incluem a `citation-key` das referências existentes e das que estão na lixeira (antes, duas importações podiam exportar a mesma chave BibTeX).
- `qn-core::library`: quando a importação falha e alguma nota não vai para a lixeira, o erro novo `ImportLeftNotes` diz quantas ficaram (antes a falha do desfazer era engolida); a janela mostra `errors:import_left_notes`.
- `qn-cite::detect`: o RIS é reconhecido pela primeira etiqueta, em qualquer linha, e uma linha "TY  -" dentro de um BibTeX não o torna RIS (antes só as primeiras linhas eram olhadas).
- `qn-core::workspace`: o ponto de chamada sai antes de ler os escapes, então `\.csv` aparece como ".csv" no trecho.
- `backend::windows_device`: COM e LPT com 0 ou com ¹ ² ³, e CONIN$ e CONOUT$, também são nomes reservados.
- `qn-cite::detect`: usa a mesma leitura de etiquetas de `from_ris` (`ris::tagged`, `ris::strict`, `ris::clean`), então um cabeçalho como "UK - based database" antes do TY não impede o reconhecimento (antes, `detect` recusava um arquivo que `from_ris` lia).
- `qn-core::library`: um id que o BibTeX não lê ("a 1") é descartado na importação e ganha uma chave nova, única no cofre (antes, dois desses ids em pastas diferentes exportavam a mesma chave gerada); `qn_cite::unreadable_key` passa a ser público.
- `ImportLeftNotes` leva título e id de cada nota que ficou (`LeftNote`, com o título que a nota tem de fato: vazio se o texto nunca foi gravado). `Msg` ganhou `notes` (`NoteRef`), e o diálogo de importação lista todas essas notas, cada uma com "Abrir"; a lista da pasta é recarregada. A lista fica guardada na área de trabalho, por pasta: abrir uma nota fecha o diálogo, um aviso diz onde estão as outras, e ao reabrir Importar referências elas continuam lá; cada nota sai da lista quando vai para a lixeira. O preenchimento da nota importada passou para `fill_or_trash`.

### Alterado

- `docs/PLANO-DE-MATURIDADE.md`: item 5 da fase 9 concluído.

## [v0.9.0] - 2026-12-02

### Em linguagem simples

#### Ajustes

- Começo da fase 9, a aba Científico: um módulo novo lê e escreve as referências nos três formatos que o Zotero, o Mendeley e o EndNote exportam (BibTeX, RIS e CSL-JSON). Acentos escritos à moda do LaTeX (`{\'e}`) viram letras normais, e meses, editores, páginas e palavras-chave passam de um formato para o outro sem se perder. Ainda não há botão de importar na interface; isso vem nas próximas partes.
- O mesmo artigo não entra duas vezes: o app reconhece a duplicata pelo DOI ou, sem DOI, pelo título, pelo ano e pelo primeiro autor; uma referência sem título nem DOI nunca é tomada por outra. O DOI é achado no meio de um texto e escrito sempre do mesmo jeito, seja `https://doi.org/...`, `doi:` ou só o número.
- Cada referência ganha uma chave de citação no padrão que os gerenciadores usam (sobrenome, ano e primeira palavra do título, como `silva2024memoria`), com `a`, `b`, `c` no fim quando duas coincidem. Uma chave que já existe na lista nunca é tomada por uma chave nova.
- Ida e volta: o CSL-JSON guarda tudo, e o BibTeX e o RIS guardam o que têm campo para guardar; um tipo que eles não conhecem sai como o mais próximo (uma matéria de revista vira artigo). No CSL-JSON ficam o tipo exato (matéria de jornal, verbete, post de blog), as partículas e o sufixo dos nomes ("de Gaulle", "King Jr.") e a data como foi escrita; no BibTeX ficam nota, edição, série, capítulo, data de acesso, PMID, dissertação de mestrado, siglas em maiúsculas (`{DNA}`) e os parágrafos do resumo; o RIS aceita os arquivos tortos que os sites exportam (cabeçalho solto, `ER -`, vários ISSN, linha quebrada). Um mês inválido nunca derruba a exportação, e um arquivo com acentos aninhados demais não trava o app.
- Uma data que não é data ("no prelo") e o dia de uma data completa voltam como estavam, nos três formatos. O RIS reconhece patente, software, mapa, vídeo e outros tipos, junta várias notas numa só e não confunde uma linha de resumo que começa como "CT - guiada" com um campo. Iniciais sem ponto ("Silva, J R") não viram mais sufixo, e um `\{` solto num resumo não estraga o resto do arquivo.
- Terceira revisão, antes de mesclar: uma cadeia de `@string` que dobra de tamanho a cada passo para com erro em vez de encher a memória; um `\{` num nome não junta dois autores; o `day` completa uma data que já tem mês, também no RIS; a dissertação de mestrado com tipo próprio ("Dissertação") continua de mestrado; a chave de citação do CSL vira a chave do BibTeX; uma referência só com a chave não some na exportação; data de acesso escrita como texto volta; palavras-chave com `;` e `,` ao mesmo tempo sobrevivem, e uma chave sem par ("alpha{; beta") não parte a palavra em duas no CSL-JSON, sem mexer nas barras invertidas que outro programa escreveu (`\\servidor\pasta`); um DOI como "N/A" não junta artigos diferentes e `%2F` num link não esconde o DOI; o RIS lê `TY-JOUR` sem espaço, avisa quando o arquivo não tem nenhum registro, guarda a página quando só há a final, escreve a edição numa linha só, devolve "no prelo" no ano e marca a instituição com vírgula no nome ("Johnson & Johnson, Inc.,") como o EndNote faz; as opções de cada nome no CSL (ordem fixa, vírgula antes do sufixo) ficam com o nome certo.
- Tudo isso foi escrito em Rust, sem nenhuma dependência nova; a biblioteca JavaScript que o plano previa ficou dispensada.


### Adicionado

- Fase 9, parte A: crate `qn-cite` (sem dependência nova). `Reference` guardada em CSL-JSON, com os campos desconhecidos preservados em `extra`; `from_csl_json`/`to_csl_json`, `from_bibtex`/`to_bibtex` (chaves, aspas, `#`, `@string`, macros de mês, `@comment`/`@preamble`, acentos e escapes do LaTeX) e `from_ris`/`to_ris` (CRLF, SP/EP, SN como ISBN ou ISSN conforme o tipo); `normalize_doi`/`find_doi`; `Name::parse` (forma com vírgula, partículas, nomes institucionais); `fingerprint` (DOI, ou título + ano + primeiro autor; `None` sem título nem DOI, e aí `dedupe` não junta), `dedupe`, `make_key`/`assign_keys` com sufixos `a`, `b`, `c` (as chaves existentes são reservadas antes de gerar as novas).
- Ida e volta (o CSL-JSON guarda tudo; BibTeX e RIS guardam o que têm campo para guardar, e um tipo sem equivalente sai como o mais próximo, sem voltar como subtipo: `article-magazine` vira `@article`): `Kind::from_csl` guarda subtipos do CSL em `Other` e `Kind::base` dá o tipo mais próximo para BibTeX e RIS; `Name` ganhou `particle`, `dropping` e `suffix` (lidos e escritos no CSL; `Name::parse` reconhece partículas e Jr./III nas ordens do BibTeX e do RIS; `sortable` escreve `Família,` para quem só tem sobrenome); palavras-chave com vírgula são unidas com `;`; a data `issued` original volta como foi lida enquanto não muda; BibTeX guarda note, edition, series, chapter, howpublished, urldate, pmid, pmcid, eprint e type em `extra` com os nomes do CSL, distingue `@mastersthesis`, protege palavras com maiúscula no meio, escreve `--` literal como `-{}-`, chaves literais como `\textbraceleft{}`/`\textbraceright{}` e mantém os parágrafos do resumo; RIS guarda N1, ST, AN e ET, classifica SN pelo formato (ISSN ou ISBN, um por linha) e mantém ED como editor em qualquer tipo.

### Corrigido (antes de abrir, na revisão local)

- `bibtex`: acentos aninhados limitados a 16 níveis (antes um arquivo hostil estourava a pilha); mês 0 ou 13 não derruba mais `to_bibtex` (`Date::valid_month`/`valid_day`, também no `iso()` e no DA do RIS); autores separados por `and` entre quebras de linha ou tabulações; chaves contadas como no BibTeX (`{C:\temp\}`); `url` e `doi` sem os escapes do LaTeX, e chaves em URL escritas como `%7B`/`%7D`.
- `ris`: texto fora de um registro e BOM no meio do arquivo são ignorados; `ER -` com um espaço é aceito; uma linha quebrada que começa como "UK - based" continua o campo de cima; AU sem vírgula é uma instituição.
- Segunda revisão local: `bibtex` só pula `\{`/`\}` quando o campo termina num lugar válido (um `\{` solto num resumo não quebra o arquivo, e `{C:\temp\}` continua lido); `year` que não é data ("in press") e o `day`/`date` da BibLaTeX voltam na ida e volta; `keywords` uma por linha; URL quebrada em duas linhas.
- `name`: iniciais sem ponto ("Silva, J R") não são sufixo; "JR"/"SR" só com ponto e romanos só depois do nome.
- `ris`: num arquivo no formato padrão, só TY e ER podem vir soltos (uma linha "CT - guiada" num resumo é texto); tipos PAT, COMP, CASE, STAT, BILL, HEAR, MAP, ART, VIDEO, MPCT, SOUND, MUSIC, PCOMM, ICOMM, SLIDE e STAND; espaços repetidos nos valores; vários N1 juntos, um por linha; "J. Smith" sem vírgula é pessoa.
- `csl`: listas (`"ISSN": [...]`) lidas inteiras; data sem número ("no prelo") guardada e devolvida; `date-parts` vazio cai no `raw`/`literal`.

### Corrigido (na revisão do PR, antes de mesclar)

- `bibtex` limita a expansão de `@string` (1 MiB por valor, 64 MiB por arquivo); `\{`/`\}` não contam ao separar autores; `day` completa a data que já tem mês; `@mastersthesis`/`@phdthesis` com `type` que diria o contrário guardam o tipo em `custom.bibtex-entry` do CSL; `citation-key` do CSL vira a chave do BibTeX; entrada sem nenhum campo sai com `title = {}`; `urldate` também de `accessed.raw`/`literal`; palavras-chave entre chaves quando têm `;`, `,` ou chaves (`split_grouped`/`join_grouped`). `lib`: `fingerprint` só usa DOI válido. `doi`: `find_doi` decodifica `%2F`. `csl`: chave sem par numa palavra-chave ("alpha{; beta") sai escapada (`\{`) dentro das chaves que agrupam a palavra e não divide a lista na volta; fora dessas chaves nada é desescapado, então barras de outro programa (`\\servidor\pasta`) voltam iguais; `Name.extra` guarda `static-ordering`, `comma-suffix` e outras chaves do nome; ano grande demais em `date-parts` cai no `raw`. `ris`: `XX-` sem espaço fora do formato padrão, erro quando não há registro, `EP` sozinho vira a página, `DA` completa o dia de `PY` com o mesmo mês, só N1 vira várias linhas, `PY` com data literal ("in press") na ida e na volta, instituição com vírgula escrita com vírgula no fim.

### Alterado

- `docs/PLANO-DE-MATURIDADE.md`: item 5 da fase 9 passa a usar o `qn-cite` em Rust no lugar do citation-js, com o que já está feito e o que falta.

## [v0.8.0] - 2026-12-02

### Em linguagem simples

#### Ajustes

- Fase 8 do plano: [`docs/PORTAO-DE-ABERTURA.md`](docs/PORTAO-DE-ABERTURA.md) diz, para cada critério antes de abrir o projeto, se já é verdade, qual é a prova e o que falta. Hoje são 4 de 7: segurança, idiomas, guia da IA local e licenças. Faltam os 30 dias de sync na VPS, a medição em três computadores e a decisão sobre a licença do app, que é do mantenedor.
- Nova lista de licenças em [`docs/LICENCAS.md`](docs/LICENCAS.md): os modelos que o app baixa (Qwen3 em Apache-2.0; multilingual-e5-small, Whisper e Silero em MIT), os programas compilados no instalador e todas as dependências. O portão agora falha se entrar uma dependência com licença copyleft forte, desconhecida ou sem licença, se um modelo novo entrar sem a licença revisada, ou se a lista ficar desatualizada.
- O `CONTRIBUTING.md` ganhou o passo a passo da IA local em modo de desenvolvimento: compilar o llama-server, onde ficam os modelos de um cofre de teste e como rodar os testes com os modelos de verdade, inclusive a avaliação das 50 perguntas sem rede.


### Adicionado

- Fase 8 do plano, o portão de abertura: `docs/PORTAO-DE-ABERTURA.md` diz, para cada um dos sete critérios, se já é verdade, qual é a prova e o que falta (4 de 7 cumpridos; faltam os 30 dias de sync na VPS, a medição em três máquinas e a decisão sobre a licença do app).
- `scripts/licencas.py` (só biblioteca padrão do Python) e `scripts/licencas_test.py`: leem as dependências dos dois workspaces Rust (`cargo metadata`), as do frontend que vão para o app (`pnpm licenses list --prod`) e os modelos dos `model.rs`, e geram `docs/LICENCAS.md`. Política: permissivas liberadas, MPL-2.0 marcada, GPL/LGPL/AGPL só no motor, sem licença ou desconhecida recusada. `--check` falha com licença recusada, modelo novo sem revisão ou arquivo desatualizado.
- `scripts/check.sh`: passo "Licenças" depois do frontend, com os testes da política e o `--check`.
- `CONTRIBUTING.md`: seção "IA local em modo de desenvolvimento" (compilar o llama-server, onde ficam os modelos num cofre de teste, variáveis dos testes com modelos reais, nuvem só com servidor falso).

### Alterado

- `docs/PLANO-DE-MATURIDADE.md`: itens 2, 3, 4 e 6 da fase 8 marcados como cumpridos.

## [v0.7.5] - 2026-12-02

### Em linguagem simples

#### Ajustes

- Quatro capturas novas em "O app funcionando", feitas no app real: colar um fluxograma em Mermaid, o diagrama no quadro, o **Organizar** e o assistente de texto. Elas fecham a fase 7 do plano.
- O nome de um quadro na lista de notas agora vem do texto mais alto do quadro (o título), e não do texto acrescentado por último. Antes, colar um diagrama trocava o nome do quadro pelo rótulo de uma seta. Os quadros salvos antes desta versão ganham o nome certo (e a busca certa) uma vez, ao abrir o cofre, sem mudar de lugar na lista.
- Um diagrama novo não cai mais em cima do que já está desenhado: se o centro da tela estiver ocupado, ele entra logo abaixo, alinhado à esquerda, e a tela vai até ele.
- No diagrama em Mermaid, uma seta que volta a uma etapa anterior (como "ajustar" de Revisar para Rascunho) contorna as caixas por fora, e cada rótulo fica ao lado da sua seta, sem nenhuma linha passando por cima dele. Vale também para a seta com rótulo que o **Organizar** cria. Com várias setas voltando pelas mesmas etapas, cada nova faixa passa por fora do rótulo da anterior, e um rótulo comprido demais para caber entre as linhas é quebrado em duas ou três linhas.
- O contorno azul que marca o botão em foco, nas opções lado a lado (como Resumir / Lista de tarefas / Escrever trecho), aparecia cortado numa lasca; agora fica inteiro, por dentro da borda arredondada.


### Adicionado

- Capturas da fase 7 em `docs/screenshots/` (18 a 21: colar Mermaid, diagrama no quadro, Organizar, Assistente), feitas no app real e inseridas nos quatro READMEs.

### Corrigido

- `qn-core::workspace`: o título e a prévia de um quadro vêm dos textos ordenados por posição (y, depois x, depois id), sem textos apagados nem vazios; o mais alto dá o nome. Antes valia a ordem do mapa de elementos, e colar um diagrama renomeava o quadro com o rótulo de uma seta.
- `qn-canvas::editor`: `insert_mermaid` procura um lugar livre (`free_spot_for`): se o diagrama no centro da vista encostar em algo, ele entra abaixo de tudo, alinhado à esquerda, a 80 unidades de distância.
- `qn-canvas::mermaid`: uma seta entre fileiras vizinhas cujas caixas são as de fora na sua fileira sai pela lateral e corre numa faixa por fora; os laços de uma caixa para ela mesma abrem espaço para o rótulo; o rótulo de cada seta vai ao lado do seu trecho mais longo (`beside`), do lado de fora das faixas. O teste de legibilidade passa a exigir que nenhum trecho de seta cruze um rótulo. A seta com rótulo criada pelo Organizar (`actions`) usa o mesmo posicionamento.
- `qn-canvas::mermaid`: os rótulos das setas são postos depois de todas as setas (`place_label`): se uma linha qualquer, uma caixa ou outro rótulo estiver no caminho, o rótulo desliza pelo trecho, troca de lado ou vai para outro trecho; se nada couber, é quebrado em duas ou três linhas (`fold`). Cada faixa nova fica por fora das faixas das mesmas fileiras e dos rótulos delas (achado da revisão: o rótulo de uma seta de volta era cruzado pela faixa da seguinte).
- `qn-core::workspace`: `backfill_board_titles` refaz uma vez, ao abrir o cofre, o título e o texto de busca dos quadros salvos com a regra antiga, sem mudar `updated_at`; um quadro que não puder ser lido naquela hora fica numa lista de pendentes e é tentado de novo na próxima abertura (achados da revisão).
- `ui/Segmented`: o anel de foco (`md-focus-ring inward`) fica por dentro do botão, com os cantos externos arredondados, em vez de ser cortado pela borda do grupo.

## [v0.7.4] - 2026-12-02

### Em linguagem simples

#### Ajustes

- Fase 7 do plano, última parte: em **Pergunte às notas → Modelos** há uma seção nova, **Nuvem, com a sua chave**. Você cola uma chave da API da Anthropic e, se quiser, liga **Responder pela nuvem**. Aí as perguntas, a tradução, o diagrama, o assistente de texto e o **Organizar** do quadro passam a ser respondidos pelo modelo `claude-opus-5-5`, na nuvem, pago pela sua conta da Anthropic. Sem chave, ou com a chave guardada e a nuvem desligada, tudo continua no seu computador, como antes.
- Sai do computador só o que cada função já mandava ao modelo local: a pergunta e os trechos das notas escolhidos para ela, o texto a traduzir ou reescrever, a lista de formas do quadro. Vai por conexão cifrada (HTTPS), direto para a Anthropic, sem nome de conta, sem outras notas. A busca por sentido continua no aparelho.
- A chave fica cifrada no cofre deste aparelho, como a chave de sincronização: some com a senha do cofre e não vai para os seus outros aparelhos. A janela nunca a lê de volta, e **Esquecer a chave** apaga a chave e desliga a nuvem de uma vez. Uma chave colada com espaços ou quebra de linha é aceita; algo que não começa com `sk-ant-` é recusado na hora, e a chave antiga fica.
- Quando a Anthropic diz não, a janela diz por quê em palavras: chave recusada, conta sem crédito, chave sem permissão, pedidos demais, serviço ocupado, sem conexão ou o modelo preferiu não responder. Uma resposta cortada no meio do caminho é tratada como falha, não como resposta.
- Os pedidos vão com o recurso de reserva da Anthropic ligado: se o modelo principal recusar um pedido pelas regras de segurança dela, outro modelo da Anthropic pode responder no lugar, na mesma conta.
- Nenhuma dependência nova: a nuvem usa o mesmo cliente HTTP que já baixava os modelos. Os testes falam com um servidor falso no próprio computador; nada chega à Anthropic durante os testes.
- O plano da fase 13 agora diz com todas as letras que o link curto cifrado só esconde o destino do servidor se ele entregar sem alteração a página que abre o link; a escolha da defesa (página com hash conferido, abrir pelo próprio app ou outra) fica para o PR do encurtador. A seção do plano no README também passa a contar as catorze fases, de 0 a 13, em vez de onze.
- O painel da nuvem não volta mais a um estado antigo quando uma leitura atrasada chega depois de uma mudança mais nova (por exemplo, mostrar a chave guardada logo depois de você mandar esquecer), e não mexe em nada se a janela fechar no meio de uma mudança.


### Adicionado

- Fase 7 do plano, parte final: a nuvem por escolha explícita, com a chave do próprio usuário. `qn-core::cloud`: a chave da Anthropic e a escolha de usá-la ficam na tabela `meta` do cofre (SQLCipher, sob a Master Key, por aparelho e fora da sincronização). `Workspace::cloud_key` só devolve a chave com a nuvem ligada, em `Zeroizing`; `set_cloud_key` confere o formato (`sk-ant-`, só ASCII visível, de 20 a 256 bytes) e não liga nada; `set_cloud_on(true)` exige chave; `forget_cloud_key` apaga a chave e a escolha.
- `qn-ask::cloud` (recurso `nuvem`): `CloudLlm`, que implementa `Llm` falando HTTP direto com a API de Mensagens da Anthropic, pelo `ureq` que já baixava os modelos (nenhuma dependência nova). Modelo `claude-opus-5-5`, `stream: true`, recurso de reserva (`fallbacks: "default"`, beta `server-side-fallback-2026-07-01`), só HTTPS, `Debug` que esconde a chave. O corpo é lido numa thread à parte e o Parar é conferido a cada 200 ms; largar o receptor fecha a conexão. Só `text_delta` chega à resposta (o raciocínio fica de fora); `max_tokens` e `model_context_window_exceeded` viram `Ended::Cut`; `refusal` é erro mesmo depois de texto; corpo que termina sem `message_stop` é `Unreachable`. `complete_long` soma 16 000 tokens ao limite pedido, porque o raciocínio conta no `max_tokens`. `AskError::Cloud(CloudProblem)` com `KeyRejected`, `NoCredit`, `NotAllowed`, `RateLimited`, `Busy`, `Refused`, `Unreachable` e `Unexpected`, a partir do status HTTP ou do evento `error` do stream.
- Desktop: `Backend::engine` usa a nuvem antes de qualquer modelo local quando ela está ligada, então as cinco funções do modelo a seguem sem mudar. Comandos `cloud_status` (nunca devolve a chave), `cloud_set_key`, `cloud_forget_key` e `cloud_use`; códigos `cloud_key_invalid`, `cloud_key_missing` e os oito de `CloudProblem`. `AskStatus.cloud`. `Backend::use_cloud_maker` para os testes trocarem a Anthropic por um substituto.
- Janela: `CloudPanel` na tela de modelos de **Pergunte às notas** (o que sai do computador, onde fica a chave, campo de senha que se limpa ao guardar, interruptor e **Esquecer a chave**); aviso na conversa com a nuvem ligada; `canAsk` em `lib/jobs.ts` substitui a mesma conta repetida em Traduzir, Assistente, Diagrama e Organizar, que passam a funcionar com a nuvem e sem modelo local. Espaço de frases `cloud`, dez erros novos e os avisos de "sem modelo" mencionando a nuvem, nos quatro idiomas.
- Testes: `qn-core/tests/cloud.rs` (a chave nunca aparece em claro em nenhum arquivo do cofre, nem depois de trancar), sete testes do cliente contra um servidor falso local (texto em pedaços, cabeçalhos e corpo, corte, recusa, status e evento de erro, stream interrompido, Parar antes e durante, só HTTPS), `src-tauri/tests/cloud.rs` (cada função segue a escolha, a chave só sai com a nuvem ligada, a janela nunca lê a chave, cofre trancado, esquecer a chave, cada problema vira o seu código), `CloudPanel.test.tsx` e casos novos em `AskDialog.test.tsx` e `ArrangeDialog.test.tsx`.

### Corrigido

- Plano, fase 13: a promessa de privacidade do link curto cifrado agora vem com a premissa (o servidor entrega a página de abertura sem alteração), no texto da função, no critério de pronto e num risco novo com a defesa em aberto. Achado da revisão do PR #28.
- `CloudPanel`: uma leitura do estado que volta atrasada, depois de uma mudança mais nova, é descartada (cada leitura leva um número, como no `MemoryPanel`), e nada é atualizado depois que o painel fecha. Achados do Kody, com um teste para cada.
- READMEs: a seção do plano contava onze fases; agora conta catorze (0 a 13) e diz que a aba Científico é a fase 9.

## [v0.7.3] - 2026-12-02

### Em linguagem simples

#### Ajustes

- O [plano de maturidade](docs/PLANO-DE-MATURIDADE.md) ganhou a fase 13: abas de planejamento do dia (planejador com a grade do dia, tarefas com repetição e projetos, e um pomodoro ligado às tarefas) e duas ferramentas pequenas, um gerador de QR code que roda no aparelho e um encurtador de link, que pode ser cifrado para o servidor não saber para onde o link leva.
- A ideia vem do OpenTodo, um gerenciador de tarefas de código aberto sob a licença AGPL. Como o Quark Notes é proprietário, a regra é de sala limpa: aproveitamos só quais funções existem e como se usa cada uma, escritas com palavras nossas e feitas do zero em Rust e no Material 3 do app, sem copiar nenhuma linha de código, texto, ícone ou tela.
- Só documentação: nenhum código do app mudou nesta versão.


### Adicionado

- Fase 13 no plano de maturidade (`docs/PLANO-DE-MATURIDADE.md`): planejador do dia, tarefas, pomodoro, gerador de QR code e encurtador de link (público ou cifrado, com a chave depois do `#`). A inspiração é o OpenTodo, que é AGPL-3.0; a fase segue sala limpa: só as funções e o jeito de usar, descritos com palavras nossas, sem copiar código, texto, ícone, tela ou esquema. Núcleo `qn-planner` em Rust, dados no cofre e no Sync cifrado, sete PRs em ordem, riscos de licença, abuso do encurtador, escopo e dependências novas.
- Só documentação: nenhum código do app mudou nesta versão.

## [v0.7.2] - 2026-12-01

### Em linguagem simples

#### Ajustes

- Fase 7 do plano, terceira parte: o botão **Organizar** (o ícone de mosaico na barra do quadro infinito) recebe um pedido em palavras, como "ligue a coleta à análise e alinhe tudo à esquerda", e o mesmo modelo Qwen3 de **Pergunte às notas**, no próprio computador, o transforma em ações: ligar duas formas com uma seta (com ou sem rótulo), alinhar formas por uma borda ou pelo centro, espaçá-las por igual e acrescentar caixas, elipses ou losangos.
- O pedido vale para as formas selecionadas ou, sem seleção, para todas; a janela diz qual dos dois. Setas, linhas, traços livres e formas travadas ficam de fora, e uma caixa com o seu rótulo conta como uma forma só.
- O modelo não mexe no quadro. Ele vê só uma lista numerada das formas (o tipo e as palavras de cada uma) e escreve algumas linhas de ação; o próprio quadro confere cada linha contra essa lista antes de qualquer coisa mudar. Se uma linha não serve, o app pede de novo uma vez, dizendo o motivo; se a segunda também não serve, a janela diz que o modelo não conseguiu transformar o pedido em ações, e nada muda.
- Tudo entra num passo só: um Ctrl+Z desfaz todas as ações, e a mudança fica no histórico e sincroniza cifrada como qualquer edição. As setas são ligadas por último, nas formas já no lugar novo. Se uma forma da lista some ou é travada enquanto o modelo pensa (por exemplo, numa edição de outra pessoa), nada é aplicado e a janela pede para tentar de novo.
- O modelo continua fazendo uma coisa por vez, e **Parar** interrompe o pedido; o que chegar depois do Parar é descartado.
- A revisão local antes do envio corrigiu dois pontos: três frases da janela tinham nomes que a biblioteca de traduções leria como plural; e uma seleção feita só de setas mostrava "vale para as 0 formas selecionadas", em vez de dizer que nada ali pode ser organizado.
- A revisão do PR corrigiu mais alguns pontos antes de mesclar. Uma resposta do modelo cortada pelo tamanho não é mais usada pela metade: o app pede de novo. Uma linha de ação digitada errado no fim da resposta não some mais em silêncio, e a resposta inteira é recusada. O texto escrito com duplo clique numa caixa agora fica preso a ela (andam juntos e contam como uma forma). Se uma forma da lista ganhar ou perder um elemento enquanto o modelo pensa, nada é aplicado. Distribuir formas largas demais as põe lado a lado em vez de sobrepor, setas entre formas muito próximas não saem mais ao contrário, e formas que não se moveram não são gravadas de novo no histórico.
- A segunda leva da revisão do PR corrigiu mais dois pontos. Uma linha de ação digitada errado com um ponto ou uma exclamação no fim (como `MOVE 2.`), ou curta com uma palavra depois do número (como `move 2 right`), também faz a resposta ser recusada, em vez de sumir. E uma resposta do modelo que chega logo depois de você trancar o cofre é descartada, em vez de entrar no quadro.


### Adicionado

- Fase 7 do plano, parte C. `qn-canvas::actions` (`parse`, `Action`, `Problem` com `code()`/`line()`): uma linguagem curta de ações soltas para o quadro, uma por linha, sobre uma lista numerada de formas. `connect A B ["rótulo"]` (também com `->`, `→` ou `to`), `align left|center|right|top|middle|bottom A B…` (duas formas ou mais), `distribute horizontal|vertical A B C…` (três ou mais) e `add box|ellipse|diamond "rótulo"` (a forma nova ganha o próximo número, que só as linhas seguintes podem citar). Marcas de lista e aspas curvas são aceitas. Limites: 4 000 caracteres, 20 ações, 40 formas, rótulos de até 120 caracteres. Uma linha que não é ação, um número fora da lista, uma seta de uma forma para ela mesma e um alinhamento com formas de menos são recusados com o número da linha.
- `Editor::shapes` e `Editor::apply_actions` (e `CanvasApp.shapes`/`apply_actions` no wasm): a lista sai em ordem de leitura (de cima para baixo, depois da esquerda para a direita), com as formas selecionadas ou, sem seleção, todas; um grupo conta uma vez (caixa e rótulo são uma forma) e setas, linhas, traços livres e formas travadas ficam de fora. As ações entram numa transação só do histórico: primeiro as formas novas (numa coluna à direita das formas listadas, ou no centro da vista com o quadro vazio), depois alinhar e espaçar na ordem escrita, por último as setas, que ligam as formas onde elas terminaram. Nada muda se uma linha é recusada, se há um arrasto ou um texto sendo editado (`actions_busy`), ou se uma forma da lista sumiu, foi travada ou entrou em outro grupo enquanto o modelo pensava (`actions_gone`).
- `qn-ask::board` (`arrange`, `prompt`, `extract`, `Arranging`): o modelo local recebe só a lista numerada (o tipo de cada forma e as palavras nela, até 60 caracteres por forma) e o pedido da pessoa (até 500 caracteres), na última linha, e devolve as ações. `extract` tira `<think>`, pega o primeiro bloco cercado ou corta a prosa antes e depois das linhas de ação. O leitor do quadro confere; uma resposta recusada volta uma vez com o motivo; a segunda recusa vira `Failed`. Resposta limitada a 512 tokens e 4 000 bytes.
- `Backend::board_arrange(_as)` e o comando `board_arrange(shapes, request, job)`: divide o modelo com a pergunta, a tradução, o diagrama e o assistente (`Job::Arranging`, código `model_busy_arranging`), recusa formas demais (`board_too_many_shapes`), pedido longo (`board_request_too_long`) e pedido sem palavras (`board_nothing`) antes de carregar o modelo, devolve só as ações (`BoardOutcome`) e não grava nada; é o quadro que as aplica, pelo próprio histórico. `board_failed` quando as duas respostas são recusadas. Marcado pela janela, como os outros trabalhos do modelo.
- `ArrangeDialog` (botão **Organizar** na barra do quadro, ícone `auto_awesome_mosaic`): diz a que formas o pedido vale, pede as ações ao modelo, toma a lista de novo na hora de pedir (os números da resposta apontam para essa lista) e as aplica nas mesmas formas, na mesma ordem. Espaço de frases `arrange` e frases novas em `canvas` e `errors` nos quatro idiomas, `api.boardArrange`.
- Testes: `tests/board.rs` (ações conferidas sem gravar nada, duas recusas, recusas antes do modelo, ocupado nos dois sentidos, Parar), testes de `actions.rs`, `editor.rs` e `board.rs`, `ArrangeDialog.test.tsx` e o caminho inteiro em `CanvasEditor.test.tsx`.

### Corrigido (revisão local antes do envio)

- As chaves de frase `too_many`, `actions_too_many` e `actions_too_few` terminavam como formas de plural (`_many`, `_few`) e o i18next as leria como plural; viraram `too_many_shapes`, `actions_too_many_lines` e `actions_too_few_shapes`, e a janela traduz os dois códigos do núcleo para elas.
- A janela lê se há seleção do próprio quadro na hora de listar, não do último desenho da tela; e quando a seleção só tem setas, linhas ou formas travadas, diz que nada do que está selecionado pode ser organizado, em vez de "vale para as 0 formas selecionadas".

### Corrigido (revisão do PR)

- `qn-ask::board`: uma resposta cortada (`Ended::Cut` ou passada do limite de bytes) não é mais usada até onde chegou; vira motivo para pedir de novo, e um segundo corte é falha. Antes, o pedaço válido do começo passava como se fosse a resposta inteira.
- `extract`: só uma seção `<think>` no começo da resposta sai; a mesma marca dentro de um rótulo fica como está. E uma linha de cara de ação que o leitor não conhece (`move 2`, `MOVE 2`, `group 1 3`), sem ponto final de frase, antes ou depois das ações fica para o leitor recusar, em vez de sumir e deixar o resto passar.
- `actions::parse`: `connect` só aceita `A B` ou `A -> B` (ou `→`, `to`), com rótulo opcional no fim; `connect to 1 2` é recusado.
- `actions::plan`: elipse ou losango sem largura ou altura não dá mais coordenada inválida (`boundary_gap` trata a forma achatada como a linha que ela é); `distribute` com formas largas demais para o espaço as põe lado a lado, sem folga e na mesma ordem, em vez de sobrepor ou inverter; só formas que terminam fora do lugar onde começaram são gravadas de novo (a seleção ainda inclui as que foram citadas); e a folga da seta encolhe entre formas próximas, para a seta não sair ao contrário (formas encostadas ou sobrepostas ganham seta de centro a centro).
- `Editor`: o texto escrito com duplo clique numa forma fica no grupo dela, então os dois andam juntos e contam como uma forma só; um texto solto continua sozinho. `shapes()` monta o índice de grupos e o conjunto da seleção uma vez, em vez de uma busca por elemento. Cada forma da lista leva os elementos que tinha (`members`), e `apply_actions` recusa (`actions_gone`) se algum entrou ou saiu do grupo enquanto o modelo pensava, por exemplo um rótulo vindo da sincronização.
- `Backend::board_arrange_as`: a conferência de cofre trancado e de Parar acontece na mesma trava que libera o modelo, sem janela entre as duas.
- Os READMEs prometiam o número da linha quando a segunda resposta também falha; a janela diz que o modelo não conseguiu, sem linha, e o texto agora diz isso.
- `extract`, de novo: uma linha de ação digitada errado com pontuação no fim (`MOVE 2.`, `algn left 1 2!`) também fica para o leitor recusar, assim como uma linha curta de jeito de comando com um número de forma (`move 2 right`); a regra agora olha se, depois da primeira palavra, a maioria dos termos são números de forma, ou se a linha tem até cinco palavras, um número e a primeira palavra toda em minúsculas ou maiúsculas, e não se a linha termina em ponto. Na dúvida, a linha fica: uma recusa custa uma tentativa a mais. Um título que termina em `:` e uma frase que é quase toda palavra continuam saindo.
- `ArrangeDialog`: uma resposta que chega depois de um pedido para trancar o cofre não entra mais no quadro, mesmo antes de a tela sair. `lib/session.ts` conta os pedidos de trancar (`vaultLocks`), `api.vaultLock` marca o pedido antes de chamar o Rust, e a janela compara a contagem de quando pediu com a de quando a resposta chegou.

## [v0.7.1] - 2026-12-01

### Em linguagem simples

#### Ajustes

- Fase 7 do plano, segunda parte: o botão **Assistente** (a varinha na barra do editor de texto) chama três ferramentas do mesmo modelo Qwen3 de **Pergunte às notas**, no próprio computador: **Resumir** a nota em poucos pontos, montar uma **Lista de tarefas** com as ações que ela pede, e **Escrever trecho**, a partir de um pedido seu em até 400 caracteres.
- O modelo entrega um rascunho, e nada muda até você escolher onde ele vai. **Inserir na nota** põe o texto depois da linha do cursor, separado por linhas em branco e nunca dentro de um bloco de código ou de fórmula; é uma edição como outra qualquer, então um Ctrl+Z tira tudo e a mudança sincroniza cifrada. **Nota nova** cria uma nota na mesma pasta, com um título que diz de onde veio e uma última linha avisando que o modelo local a escreveu; a original fica como está.
- O rascunho passa por uma conferência antes de aparecer: a lista de tarefas guarda só as linhas de lista, todas no formato `- [ ] tarefa`, sem repetidas e com no máximo 20; um resumo ou trecho sem palavras é pedido de novo uma vez, com o motivo; um bloco de código ou fórmula que o modelo deixou aberto é fechado, para não engolir o resto da nota. Se a nota não pede nenhuma ação, a janela diz isso em vez de inventar tarefas.
- Numa nota só de leitura (compartilhada com você como leitor), o rascunho pode virar nota nova, mas não entra na nota.
- O modelo continua fazendo uma coisa por vez, e **Parar** interrompe o rascunho; o que chegar depois do Parar é descartado.
- A revisão local antes do envio corrigiu quatro pontos: um rascunho que o modelo não terminou por falta de espaço perde a última linha, que podia estar pela metade; o texto da nota não consegue mais se passar pelo seu pedido; o rascunho não entra no meio de uma tabela, citação, item de lista ou bloco aberto dentro deles; e uma nota na lixeira não recebe rascunho.
- A revisão automática do PR achou mais um ponto, corrigido antes de mesclar: um clique em **Assistente** ou **Traduzir nota** feito enquanto a última edição ainda ia para o cofre agia sobre outra nota, se você trocasse de nota nesse instante. Agora esse clique é descartado.


### Adicionado

- Fase 7 do plano, parte B. `qn-ask::tools` (`Tool`, `write`, `Writing`, `request_line`, `footer`): três ferramentas de texto do modelo local sobre a nota aberta. `summary` resume em poucos pontos, `tasks` lista as ações que a nota pede e `passage` escreve um trecho a partir de um pedido da pessoa (até 400 caracteres, espaços juntados). A nota vai como material, nunca como instrução, e é cortada em 6 000 caracteres como no diagrama. A resposta tem até 1 024 tokens e 6 000 bytes; `<think>` e uma cerca que embrulha a resposta inteira saem; a lista de tarefas aceita só linhas de lista (`-`, `*`, `+`, `1.`, `1)`, com ou sem caixa) e as normaliza para `- [ ] `/`- [x] `, sem repetidas e com no máximo 20; `NONE` vira "nenhuma tarefa"; um bloco de código ou de fórmula aberto é fechado. Uma resposta recusada volta uma vez com o motivo; a segunda recusa vira `Failed`.
- `Backend::note_tool(_as)` e o comando `note_tool(id, tool, request, job)`: divide o modelo com a pergunta, a tradução e o diagrama (`Job::Writing`, código `model_busy_writing`), recusa quadro (`tools_only_text`), nota sem palavras (`tools_nothing`) e pedido ausente ou longo (`tools_request_missing`, `tools_request_too_long`) antes de carregar o modelo, devolve só o rascunho e se a nota foi cortada (`ToolOutcome`) e não grava nada. `tools_no_tasks` e `tools_failed` quando não há o que entregar. Marcado pela janela, como a tradução e o diagrama, e `ask_cancel_job` para só aquele rascunho.
- `Backend::note_tool_save` e o comando `note_tool_save(id, tool, text, locale)`: guarda o rascunho como nota nova na pasta da original, com título que diz de onde veio (`Resumo: …`, `Tarefas: …`, `Trecho: …` nos quatro idiomas) e uma última linha que nomeia a nota de origem e o modelo local. Confere a ferramenta, o idioma, o texto vazio e o tamanho (20 000 bytes), fecha um bloco aberto e desfaz a nota criada se a escrita falhar.
- `ToolsDialog` (botão **Assistente** na barra do editor de texto, ícone `wand_stars`): escolhe a ferramenta, mostra o rascunho, e só então **Inserir na nota** ou **Nota nova**. `editor/insert.ts` (`placeBlock`) põe o rascunho depois da linha do cursor, com linhas em branco, nunca dentro de cerca de código ou bloco `$$`; a inserção é uma transação do CodeMirror (`userEvent: "input.assistant"`) que segue pela fila de edições até o Loro, então um Ctrl+Z a desfaz. Numa nota só de leitura, só **Nota nova**. Espaço de frases `tools` e erros novos nos quatro idiomas, `api.noteTool`, `api.noteToolSave`.
- Testes: `tests/tools.rs` (rascunho sem gravar nada e guardado como nota nova com corpo exato, bloco aberto fechado, entradas conferidas, recusas antes do modelo, pedido levado ao modelo, `NONE` e duas recusas, Parar antes do começo), testes de `qn-ask::tools`, `insert.test.ts`, `ToolsDialog.test.tsx` e a inserção com Ctrl+Z em `DocEditor.test.tsx`.

### Corrigido (revisão local antes do envio)

- `Llm::complete_long` devolve `Ended` (`Whole` ou `Cut`); `RigLlm` lê o `finish_reason` do servidor (`stream.finish()`), e uma resposta parada por `max_tokens` (`length`) vira `Cut`. As ferramentas de texto tratam `Cut` como corte: a última linha, que pode estar pela metade, sai. Antes, só o limite de 6 000 bytes do app marcava o corte, e uma tarefa cortada no meio entrava na lista como se estivesse inteira.
- `qn-ask::tools`: a nota vai entre `<note>` e `</note>`, com qualquer `<note`/`</note` escrito dentro dela neutralizado (`&lt;`), e os três prompts dizem que só o `Request:` depois de `</note>` vem da pessoa. Antes, uma nota com uma linha `Request: …` podia se passar por pedido. Uma resposta cortada que abriu uma cerca em volta de si (```` ``` ````, `markdown`, `md`, `text`) e não chegou a fechá-la perde essa primeira linha, em vez de virar um bloco de código inteiro. Saiu um fechamento de bloco na lista de tarefas que nunca rodava, e o teste de corte no meio de um caractere passou a cortar de fato dentro de um.
- `editor/insert.ts` segue os blocos como a tradução (`Blocks`): cerca aberta dentro de citação acaba com a citação, cerca aberta logo depois da marca de um item de lista acaba com o item, `$$$` fecha na linha que começa com `$$$` (com id), e ```` ```npm i``` ```` no começo da linha é código em linha, não cerca. O rascunho também não entra entre as linhas de uma tabela, de uma citação, de um item de lista ou do corpo indentado de uma chamada.
- `note_tool_save` recusa quadro (`tools_only_text`) e nota na lixeira (`tools_in_trash`, frase nova nos quatro idiomas), como a janela já fazia; `note_tool` também recusa nota na lixeira antes de carregar o modelo.

### Corrigido (revisão do PR)

- `DocEditor`: os botões **Assistente** e **Traduzir nota** esperam a última edição chegar ao cofre antes de agir; se outra nota abrir (ou o editor fechar) nesse meio-tempo, o clique é descartado. Antes, a janela do assistente podia abrir, ou a tradução começar, sobre a nota recém-aberta.

## [v0.7.0] - 2026-12-01

### Em linguagem simples

#### Ajustes

- Fase 7 do plano, primeira parte: o botão **Diagrama** (o ícone de árvore na barra do quadro infinito) põe um fluxograma no quadro como formas, setas e textos comuns. Depois cada peça se move, muda de cor e se apaga como qualquer desenho feito à mão.
- O diagrama vem de uma nota de texto, esboçado pelo mesmo modelo Qwen3 de **Pergunte às notas**, no próprio computador, ou de um texto Mermaid colado (`flowchart` ou `graph`), que funciona sem modelo nenhum.
- O modelo não desenha. Ele escreve algumas linhas de Mermaid, e o leitor do próprio quadro confere tudo antes de qualquer forma entrar. Se a resposta não serve, o app pede de novo uma vez, dizendo o motivo. Se a segunda também não serve, a janela diz isso e não põe nada no quadro, em vez de inventar um desenho.
- O diagrama inteiro entra num passo só: um Ctrl+Z tira tudo. As formas entram pelo mesmo caminho de qualquer edição, então ficam no histórico e sincronizam cifradas. A nota de origem não muda.
- O leitor recusa, com a linha do problema quando há uma, texto que não é fluxograma, linha que ele não entende, rótulo comprido demais e diagrama grande demais para ler (mais de 60 caixas ou 120 setas).
- Uma nota longa é lida só no começo (6 000 caracteres), e o aviso no fim diz isso.
- O modelo continua fazendo uma coisa por vez: enquanto desenha, uma pergunta ou uma tradução é recusada com o motivo, e o contrário também. **Parar** interrompe o esboço, e sair do quadro no meio também para.
- Antes do envio, uma revisão local corrigiu oito pontos: uma seta que volta para trás (como o "não" do exemplo) ou que pula linhas agora contorna as caixas pelo lado, em vez de cruzar outra caixa ou deitar sobre a seta de ida; `--texto-->` sem espaços é lido como rótulo; texto colado dentro de uma cerca ```mermaid ou com um bloco `---` de configurações em cima é aceito; caixa com rótulo vazio mostra o próprio nome; um `end` sobrando é apontado como erro; **Parar** apertado logo depois de **Desenhar**, ou quando o modelo já tinha terminado, não põe mais o diagrama no quadro; o quadro ocupado com outra edição diz isso e guarda o texto; e o modelo tem o dobro de espaço para responder, para um fluxograma maior não sair cortado.
- A revisão automática do pull request achou mais pontos, todos corrigidos antes de mesclar: o espaço maior de resposta do modelo não chegava ao servidor no app (só nos testes); um **Parar** guardado para um esboço se perdia quando outro trabalho passava antes; três crases dentro de um rótulo cortavam o bloco; uma cerca de quatro crases ou de tis só fecha na marca igual; um subgrafo sem `end` (resposta cortada no meio) é recusado com a linha onde abriu; uma seta para um subgrafo é recusada, em vez de virar uma caixa solta com o nome dele; o `;` dentro de um rótulo de bandeira (`A>sim; não]`) fica no rótulo; uma caixa sem rótulo cujo nome passa de 120 caracteres é recusada; duas setas iguais entre caixas vizinhas, ou duas voltas na mesma caixa, não ficam mais uma sobre a outra; um diagrama grande demais até para o menor zoom abre no começo, não no meio; um desenho abandonado com Esc no meio do traço é desfeito na hora e não entra no Ctrl+Z do diagrama; e o aviso de nota cortada continua quando o diagrama entra na segunda tentativa.
- Limites conhecidos: só fluxogramas, não os outros tipos do Mermaid (sequência, classes, gráficos); molduras de subgrafo e estilos são ignorados, e uma seta para um subgrafo é recusada; a arrumação é em camadas, na direção que o texto pede.


### Adicionado

- Fase 7 do plano, parte A. `qn-canvas::mermaid` (`parse`, `layout`, `Problem` com `code()`/`line()`): lê fluxogramas Mermaid (`flowchart`/`graph`, direções TD/TB/BT/LR/RL, formas de caixa, losango, círculo e outras, setas com rótulo, linhas pontilhadas e grossas), ignora estilos, classes e molduras de subgrafo, recusa outros tipos de diagrama e qualquer linha que não entende com o número da linha, e limita o texto a 20 000 bytes, 60 caixas, 120 setas e rótulos de 120 caracteres. O resultado é arrumado em camadas e vira retângulos, losangos, elipses, textos e setas presas às caixas.
- `Editor::insert_mermaid` e `CanvasApp.insert_mermaid` (wasm): insere o diagrama selecionado, numa transação só do histórico, e as mudanças seguem pelo `take_changes`/`canvas_apply` até o Loro, como qualquer edição; um Ctrl+Z desfaz tudo.
- `qn-ask::diagram` (`draw`, `Drawing`, `note_text`, `drawable`, `extract`): o modelo local recebe a nota (até 6 000 caracteres, cortada em fim de linha) e devolve um bloco Mermaid; `extract` tira `<think>` e acha o bloco; o leitor do quadro confere; uma resposta recusada volta uma vez com o motivo e o texto anterior; a segunda recusa vira `Failed`. Resposta limitada a 8 000 bytes.
- `Backend::note_diagram` e o comando `note_diagram(id)`: admitido sob o lock do cofre, divide o modelo com a pergunta e a tradução (`Job::Drawing`, código `model_busy_drawing`), recusa quadro (`diagram_only_text`) e nota sem palavras (`diagram_nothing`) antes de carregar o modelo, e devolve só o Mermaid e se a nota foi cortada (`DiagramOutcome`); nada é gravado no cofre por ele. Como a tradução da v0.6.3, leva a marca da janela (`note_diagram_as`, `job` no comando), e `ask_cancel_job` só para aquele esboço; a marca vem de um contador único para as duas janelas (`lib/jobs.ts`). Erro `diagram_failed` quando as duas respostas são recusadas.
- `DiagramDialog` (botão **Diagrama** na barra do quadro), espaço de frases `diagram` e frases novas em `canvas` e `errors` nos quatro idiomas, `api.noteDiagram`, ícone `account_tree`.
- Testes: `tests/diagram.rs` (nota vira fluxograma sem gravar nada, duas recusas, recusas antes do modelo, ocupado nos dois sentidos, Parar), testes de `mermaid.rs`, `editor.rs` e `diagram.rs`, `DiagramDialog.test.tsx` e o caminho colado em `CanvasEditor.test.tsx`.

### Corrigido (revisão local antes do envio)

- `mermaid::layout`: `place` devolve também as faixas de cada camada (`Frame`, `Row`), e `Router::route` traça as setas. Só a seta para a camada seguinte é reta (e só a primeira entre um par de caixas); seta para trás, que pula camadas ou repete um par sai pela faixa vazia ao lado da caixa, corre por uma pista além da caixa mais larga das camadas do meio (pistas reaproveitadas quando os trechos não se cruzam) e entra pela faixa ao lado do alvo. Antes, `A→B` e `B→A` ficavam uma sobre a outra e uma volta `C→A` cruzava `B` e seu rótulo, inclusive no exemplo dado ao modelo. O rótulo da seta fica no meio do trecho mais longo (`arrow_mid`). Teste de propriedade: nenhuma seta cruza uma caixa que não é ponta sua, nenhuma fica sobre outra, nenhum rótulo cai dentro de caixa, em TD, LR, BT e RL.
- `mermaid::parse`: `--texto-->` e `==texto==>` sem espaços viram rótulo (`label_run`), em vez de criar uma caixa `opcional` ou recusar `A--sim-->B`; uma cerca ```` ```mermaid ```` e um bloco `---` de configurações no começo são pulados com os números de linha mantidos; rótulo vazio (`A[""]`) volta a ser o id; um `end` sem subgrafo aberto é erro de sintaxe; `split_statements` não deixa a profundidade ficar negativa no `]` da forma `>`, então `A>flag] --> B[a;b]` é lido.
- `Editor::insert_mermaid` devolve `Problem::Busy` (`diagram_busy`, frase nova nos quatro idiomas) no meio de um gesto ou de um texto sendo digitado, em vez de `Ok(0)`, que fechava a janela e jogava fora o Mermaid do modelo.
- **Parar**: `DiagramDialog` guarda que foi apertado e não põe no quadro um diagrama que chega depois; `AskState::early_stop` guarda por 5 s um `ask_cancel_job` que chegou antes de a tradução ou o diagrama com aquela marca tomar o modelo, e o trabalho termina como cancelado sem chamar o modelo.
- `Llm::complete_long(max_tokens, …)` (`RigLlm` manda o limite ao servidor) e `diagram::REPLY_TOKENS = 1024`: o esboço tinha os 512 tokens de uma resposta, e um fluxograma maior era cortado no meio e recusado duas vezes.

### Corrigido (revisão do CodeRabbit no PR #25)

- `Engine` (desktop) não repassava `complete_long`, então o esboço do app usava os 512 tokens de uma resposta e o `REPLY_TOKENS` só valia nos testes. `Llm::complete_long` deixou de ter implementação padrão: todo `Llm`, embrulho ou dublê de teste, diz o que faz com o limite, e o compilador barra um embrulho que esqueça. O teste do `RigLlm` lê a requisição inteira pelo `Content-Length` e compara `max_tokens` como número.
- `AskState::stopped_before_start`: uma parada antecipada para outra marca fica guardada (dentro dos 5 s) em vez de ser gasta pelo trabalho que passou antes.
- `diagram::extract` e `mermaid::parse`: a cerca fecha só numa linha com a mesma marca (`` ` `` ou `~`), pelo menos do mesmo tamanho e nada mais (`fence_open`, `fence_closes`); três crases num rótulo não cortam mais o bloco, e um ```` ``` ```` dentro de uma cerca de quatro é erro, não o fim do texto.
- `mermaid::parse`: subgrafo sem `end` é `Problem::Unclosed { line }` (`diagram_unclosed`, frase nova nos quatro idiomas); seta para o nome de um subgrafo, antes ou depois de declarado, é recusada em vez de virar caixa solta (`subgraph_id`); `split_statements` trata o `>` logo após um id como abertura de bandeira, então `A>sim; não]` mantém o `;`; o rótulo final de cada caixa, inclusive o id que fica no lugar de um rótulo ausente ou vazio, respeita `MAX_LABEL`, com a linha que o deu. Limites documentados em bytes (`MAX_INPUT` de 20 000 e resposta de 8 000, `REPLY_BYTES`).
- `Router::route`: a segunda seta entre caixas de camadas vizinhas cruza a faixa em dois pontos afastados em vez de ir e voltar pelo mesmo traço; voltas repetidas na mesma caixa ficam uma por fora da outra (`loops`). O teste de legibilidade passou a recusar seta que passa duas vezes pelo mesmo ponto.
- `Editor`: Esc ou troca de ferramenta no meio de um gesto desfaz o que ele tinha mudado (`abandon_gesture`), e `insert_mermaid` recusa com `Busy` enquanto houver mudança fora de um passo do histórico; antes, o retângulo largado com Esc entrava no passo do diagrama e o Ctrl+Z levava os dois. Diagrama que não cabe nem no zoom mínimo abre no começo do fluxo (`show_start`).
- `DiagramDialog`: o aviso de nota cortada acompanha o texto do modelo quando o quadro o recusa e ele entra na segunda tentativa; some se o campo for esvaziado para outro texto.
- READMEs: depois de duas respostas recusadas a janela não põe nada no quadro (não mostrava o texto, como diziam).

## [v0.6.3] - 2026-12-01

### Em linguagem simples

#### Bugs

- Um bloco de código aberto logo depois da marca de um item de lista (`- ~~~rust`) não era reconhecido: o código ia para o modelo, o fechamento era lido como abertura e o texto depois do bloco ficava sem tradução. Agora o bloco pertence ao item e termina com ele.
- Uma marca escrita de outro jeito pelo modelo (`⟦01⟧` no lugar de `⟦1⟧`) passava na conferência e podia virar um link do avesso. Agora só vale a marca exata.
- Uma resposta só com as partes protegidas, sem nenhuma palavra, era aceita e o texto da linha sumia. Agora ela é recusada, pedida de novo e, se preciso, a linha fica no original e entra na conta do aviso.
- Numa tabela, o modelo podia levar o código de uma célula para outra mantendo as barras no lugar. Agora cada célula precisa voltar com as suas partes protegidas; espaços e palavras dentro dela podem mudar.
- Uma linha com dezenas de milhares de `[` sem `]` deixava a tradução muito lenta (16 segundos para preparar uma linha). Agora ela é lida poucas vezes.
- O teste da junção dos pedaços em chinês não testava nada: o modelo de teste devolvia o texto igual e a tradução caía no original. Agora cada pedaço volta diferente e o teste confere a junção exata, sem espaço.
- Se você trocasse de pasta enquanto a lista recarregava depois de uma tradução, a lista antiga podia cobrir a pasta nova. Agora a lista só aparece se o lugar ainda é o mesmo. Vindo de uma busca, o aviso só diz que abriu a nota nova depois que a lista de todas as notas carregou.
- O **Parar** da janela de tradução podia, num instante logo depois do fim da tradução, cancelar uma pergunta nova feita em **Pergunte às notas**. Agora ele para só a tradução que começou.


### Corrigido

- Revisão do CodeRabbit depois do PR #22. `Blocks` reconhece uma cerca de código ou fórmula logo depois da marca de um item de lista (`- ~~~rust`, `1. $$`) e a prende ao item: ela fecha no item e acaba quando uma linha volta para a esquerda das palavras do item (`list_item`, `Step::ItemOpen`); `closing_line` fecha uma cerca dessas recuada até o item. Antes, o código ia para o modelo, o fechamento era lido como abertura e o texto depois ficava sem tradução.
- `marks` aceita só a marca escrita do jeito canônico: `⟦01⟧` ou `⟦+1⟧` liam como 1 na contagem, mas não onde o par do link é procurado pelo texto, e a restauração podia virar o link do avesso (`See ](u)the site[`).
- `fits` recusa uma resposta só de marcas para uma linha que tinha palavras (o texto sumia com `kept = 0`); a resposta cai na nova tentativa e, se preciso, a linha fica no original e é contada.
- `fits` compara as marcas de cada célula de tabela (`cell_marks`), não só o total da linha: código levado para outra célula muda de coluna e a resposta é recusada; espaços e palavras dentro da célula podem mudar. A conferência recebe o `Protected` inteiro (`ask`, `one`), que sabe quais marcas são barras (`Protected::is_bar`).
- `Brackets` (índice de parênteses feito uma vez e varreduras de colchetes guardadas) substitui `link_close` e `paren_end`: uma linha com 50 000 `[` sem `]`, ou com `[a](` repetido, era relida a cada colchete (16 s no teste); agora é lida poucas vezes, com escapes e código em linha tratados como antes.
- O teste de junção em chinês devolvia cada pedaço igual, então a tradução caía no original e o teste passava mesmo se a junção pusesse espaço; agora cada pedaço volta com um texto chinês diferente e o teste confere a junção exata e `kept == 0`.
- Janela: `loadNotes` numera cada leitura da lista e só mostra o resultado se o lugar ainda é o mesmo (`placeRef`, atualizado na hora por `go`) e nenhuma leitura mais nova já foi mostrada; devolve se a lista na tela é a dela. Uma lista recarregada depois da tradução não cobre mais a pasta escolhida no meio. Vindo de uma busca, o aviso só diz que abriu a nota nova depois que a lista de todas as notas carregou; se falhar, diz que ela está na lista.
- **Parar** na janela de tradução para só aquela tradução: o diálogo marca cada uma com um número (`job`), `note_translate` o recebe (`Backend::note_translate_as`) e `ask_cancel` com esse número (`Backend::ask_cancel_job`) só para o trabalho que ainda tem essa marca. Um **Parar** que chega depois de a tradução acabar não cancela mais uma pergunta que tomou o modelo nesse meio-tempo. Sem número, `ask_cancel` continua parando o que estiver rodando (o botão de **Pergunte às notas**).

## [v0.6.2] - 2026-12-01

### Em linguagem simples

#### Ajustes

- Três capturas novas em "O app funcionando", feitas no app real: a escolha de idioma na entrada, o app inteiro em chinês simplificado e a janela de traduzir nota. Elas fecham a fase 6 do plano.


### Adicionado

- Capturas `15-escolher-idioma.png`, `16-app-em-chines.png` e `17-traduzir-nota.png` em `docs/screenshots/`, na seção "O app funcionando" dos quatro READMEs, fechando a fase 6.

## [v0.6.1] - 2026-12-01

### Em linguagem simples

#### Ajustes

- Fase 6 do plano, segunda parte: o botão **Traduzir nota** (o ícone de tradução na barra de cima de uma nota de texto) escreve a nota em português, inglês, espanhol ou chinês simplificado com o mesmo modelo Qwen3 de **Pergunte às notas**. Nenhum motor novo, nenhum download extra, e nada sai do computador.
- A tradução entra como uma nota nova, na mesma pasta, e a última linha dela diz de qual nota veio. A original fica como estava.
- A formatação do Quarkdown é preservada: títulos, listas, tarefas, citações e tabelas mantêm suas marcas, e fórmulas, código, chamadas de função (`.função {…}`) e endereços de links nem chegam ao modelo, então voltam exatamente como eram.
- O app confere cada resposta do modelo antes de usar. Se uma linha voltar sem alguma parte protegida, ou com linhas a mais ou a menos, ele pede de novo, depois tenta linha por linha. Uma linha que volta igual, sem tradução, é pedida de novo sozinha, com o aviso de que não foi traduzida. A linha que ainda assim não vier certa fica no idioma original, e o aviso no fim diz quantas foram. Se nenhuma linha der certo, nenhuma nota nova é criada.
- A janela mostra o andamento (parte 1 de 3, por exemplo) e tem o botão **Parar**. O modelo faz uma coisa por vez: um pedido feito enquanto ele traduz ou responde é recusado, não entra numa fila, e a mensagem diz o porquê. Mande de novo quando o trabalho acabar ou depois de pará-lo.
- Se a janela de tradução sair da tela no meio do trabalho, a tradução para, porque ninguém mais poderia acompanhá-la ou pará-la. E se você escolher outra nota enquanto a lista recarrega com a tradução nova, a sua escolha vale.
- Correções da revisão: fórmulas em bloco `$$$` e fórmulas com espaço (`$ x $`) também ficam fora do texto enviado; um bloco de código dentro de uma citação fica como está; um bloco na margem encerra o corpo de um item de lista; o modelo não consegue mais perder os colchetes de um link, esvaziá-lo, nem passar uma marca ou uma barra de tabela de uma linha para outra; uma chamada entre chaves (`{.text …}`) fica inteira; uma linha que já tem os sinais ⟦ ⟧ fica no original e entra na conta do aviso; uma nota só de código é recusada antes de carregar o modelo; um bloco de código deixado aberto é fechado antes do rodapé; um **Parar** que chega depois da última resposta, mas antes de salvar, não cria a nota; e o que você acabou de digitar é salvo antes de a tradução começar.
- A CI traduz uma nota com todo tipo de formatação usando o modelo real (Qwen3 1.7B), confere que nada protegido mudou e que o texto saiu mesmo em inglês, em espanhol e em chinês.
- Correção da CI com o modelo real: pedido em inglês para escrever em chinês, o Qwen3 1.7B devolvia quase toda a nota em português, sem traduzir (7 de 9 linhas). Agora a instrução para o chinês vai escrita em chinês, e a nota sai traduzida; inglês e espanhol seguem com a instrução em inglês, que já funcionava. O modelo também tirava o espaço ao lado das barras de tabela (`|收缩压 |120 |`); agora cada célula volta com os espaços que tinha. E o aviso no fim diz que as linhas "ficaram iguais ao original", porque uma palavra igual nas duas línguas (como "Valor" em espanhol) também volta igual.
- Correções da revisão local, feita antes de mandar para a CI: ```npm i``` no começo da linha é código no meio do texto, não abre um bloco de código; um endereço com parênteses (`…/Foo_(bar)`) fica inteiro; `+ [X]` conta como tarefa feita; `a<b e c>d` é texto, não uma tag HTML; uma linha como `.NET é uma plataforma` ou `[Obs]: tomar o remédio` é traduzida, porque só uma chamada sozinha na linha ou uma referência de link de verdade ficam como estão; uma nota sem título é citada no rodapé como "sem título" no idioma novo; a janela mostra "parte 1 de 3" desde o começo, e não "parte 0"; o aviso só diz que abriu a nota nova quando abriu, senão diz que ela está na lista; uma tag com atributo sem valor, como `<details open>`, fica protegida; uma chamada encadeada (`.sum {1} {2}::multiply {3}`) fica inteira; uma nota de rodapé (`[^nota]`) mantém o nome e só o texto dela é traduzido; e, se salvar a nota nova falhar, a sincronização é avisada mesmo assim.
- Limites conhecidos: notas de quadro infinito não são traduzidas, só as de texto. A ligação com a original é pelo nome, na última linha, porque o app ainda não tem links entre notas.


### Adicionado

- Fase 6 do plano, tradução de notas no aparelho. `qn-ask::translate` (`translate`, `Target`, `Translated`): a nota é dividida em linhas; marcas de bloco (`#`, `- `, `- [ ] `, `> `, `1. `, recuo) ficam fora do texto enviado; blocos cercados, `$$`, chamadas de bloco (`.nome`), regras de tabela, links de referência e código recuado fora de corpo de chamada ou de lista ficam como estão; código em linha, `$…$` (regra do Pandoc, sem pegar dinheiro), chamadas em linha com argumentos, endereços de links, URLs, tags HTML, escapes e barras de tabela viram marcas `⟦n⟧`. Até 24 linhas e 600 caracteres por chamada (cabem nos 512 tokens de resposta), e linhas em branco, código e fórmulas não cortam o grupo, para o modelo ver o título junto do texto; linha maior é cortada em fim de frase e juntada com espaço (sem espaço no chinês). Cada resposta é conferida (mesmo número de linhas, cada marca exatamente uma vez, nenhuma inventada, cerca de código tirada); falhou, mais uma tentativa, depois linha por linha; uma linha que volta igual é pedida de novo sozinha, com uma instrução que diz que ela não foi traduzida; o que ainda falha fica no original e é contado (`kept`). Erro do modelo para a tradução inteira.
- `Backend::note_translate` e o comando `note_translate(id, target)`: admitido sob o lock do cofre como a pergunta, divide o `asking` com "Pergunte às notas" (um trabalho por vez; `ask_cancel` para qualquer um), lê a nota, usa o mesmo `engine()`, avisa o andamento por `AskEvent::Traduzindo { feito, total }` só enquanto dura a sessão, e cria a nota nova na pasta da original com a linha `Target::footer` no fim. Devolve só o id e `kept` (`TranslateOutcome`).
- Códigos `model_busy_translating`, `model_busy_answering`, `translate_only_text`, `translate_nothing` e `translate_failed`, com frases nos quatro idiomas.
- `TranslateDialog` e `TranslateButton` (barra do editor de texto), espaço de frases `translate`, `api.noteTranslate`. O diálogo para a tradução quando sai da tela e não atualiza estado depois disso; `useStamp` (`lib/stamp.ts`) impede que a seleção da nota nova, feita depois de recarregar a lista, desfaça uma escolha mais recente.
- `crates/qn-ask/tests/traducao.rs` e o passo da CI que traduz uma nota de teste com o Qwen3 1.7B real para inglês, espanhol e chinês e confere linhas, marcas, partes protegidas e o idioma de chegada (palavras em inglês e em espanhol; pelo menos 10 caracteres chineses).

### Corrigido

- Revisão do CodeRabbit no PR #22. `Blocks` acompanha blocos cercados, `$$$` (fecha na próxima linha que começa com `$$$`, com ou sem id, como no motor) e `$$` também dentro de citações: a cerca pertence à profundidade de citação em que abriu, fecha só nela e acaba com a citação. Um bloco aberto na margem (recuo < 2, fora de citação) encerra o corpo de item de lista.
- `protect`: `$ x $` com espaço nas duas pontas, como `inline.rs` do motor; os lugares de fechamento de `$` são achados uma vez (`Dollars`), sem reler o resto da linha a cada preço; chamada entre chaves (`{.text {2} script:{sub}}`) vira uma marca só; o `[` ou `![` de um link e o `](endereço)` com o `]` viram marcas próprias, e o par (`Pair`) exige na resposta a abertura antes do fechamento e texto entre eles quando havia.
- A conferência compara as marcas linha a linha (não só o total do grupo) e recusa linha cujo número de `|` sem escape mudou. `hard_split` corta antes de uma marca que passaria do limite. Linha de prosa com ⟦ ou ⟧ literal conta em `lines` e `kept` (`Item::Stuck`/`Seg::Stuck`).
- `translate::translatable` deixa `note_translate` devolver `translate_nothing` sem carregar nem exigir modelo; `translate::closing_line` fecha uma cerca ou fórmula aberta no fim antes do `---` e do rodapé; o ponto sem volta do salvamento confere o pedido de parar sob o mesmo lock de `ask_cancel` e troca a bandeira, então um **Parar** antes dele não cria nota e um depois não deixa nota pela metade.
- `start_engine` anuncia `Carregando` por `publish` (preso à sessão) e não segue se a sessão acabou. O botão de traduzir espera a fila de edições (`EditQueue::flush`) antes de abrir a tradução. Os testes com o modelo que espera usam `recv_timeout` e dizem qual sinal não chegou.
- README: um pedido feito com o modelo ocupado é recusado, não entra em fila.
- CI com o modelo real: pedido em inglês para escrever em chinês, o Qwen3 1.7B devolvia a nota em português (7 de 9 linhas mantidas). `translate::system` e a instrução de insistir agora vão em chinês para `Target::ZhCn`; os outros idiomas mantêm a instrução em inglês. O teste real passa a traduzir também para espanhol e mostra cada chamada (o que foi enviado e o que voltou).
- `Protected::pad_cells`: cada célula de tabela volta com os espaços que tinha ao lado das barras, mesmo quando o modelo os tira ou acrescenta. O aviso de linhas mantidas (`done_kept`) diz "iguais ao original" nos quatro idiomas, porque uma palavra igual nas duas línguas também volta igual.
- Revisão local antes da CI (CodeRabbit sem cota no mês). `fence_of`: uma sequência de crases com outra crase depois na linha é código em linha, não cerca (CommonMark 4.5). O endereço solto em `protect` só termina num `)` sem `(` aberto dentro dele. `split_mark` reconhece `+ [X] `. `is_tag`: entre `<` e `>` sem espaço é tag ou autolink; com espaço, só um nome de tag seguido de atributos com `=` ou de `/`, então `a<b e c>d` é texto. `is_block_call` exige nome em minúscula e nada depois da chamada (`call_end`), então `.NET é uma plataforma` é traduzida. `is_reference` exige um só endereço e, no máximo, um título entre aspas ou parênteses. `Target::footer` usa "sem título"/"Untitled"/"Sin título"/"无标题" quando a nota não tem título.
- Janela: o andamento mostra a parte em curso (`feito + 1`, no máximo o total), não "parte 0 de N". `doneNotice`: o aviso diz que abriu a nota nova só quando abriu; se outra nota ou lugar foi escolhido no meio, diz que ela está na lista (`saved`, `saved_kept`, nos quatro idiomas). `note_translate` avisa a sincronização (`poke`) também quando salvar o texto falha e a nota é removida.
- Segunda revisão local. `is_tag` aceita, depois do nome, só atributos `nome=valor`, `nome="…"` ou da lista dos que o HTML escreve sem valor (`open`, `controls`, `disabled`…), então `<details open>` fica protegida e `x<y e z=0 então w>1` é texto. `call_end` segue chamadas encadeadas (`::multiply {3}`), e `is_block_call` aceita um argumento cuja chave fecha numa linha seguinte. Nota de rodapé: `[^nota]` vira marca em `protect` e `[^nota]: ` faz parte da marca da linha (`split_mark`). `is_reference` exige um endereço com `/`, `:`, `.`, `#` ou entre `<>` e aceita aspas escapadas no título. `loadNotes` diz se a lista foi lida; se falhou, o aviso não diz que abriu a nota nova.

## [v0.6.0] - 2026-12-01

### Em linguagem simples

#### Ajustes

- Fase 6 do plano, primeira parte: a interface inteira existe em português, inglês, espanhol e chinês simplificado. O botão **Idioma**, no alto da barra lateral e na tela do cofre, troca o idioma na hora, sem reiniciar, e o app lembra a escolha. Na primeira abertura ele segue o idioma do sistema, e cai no inglês se o sistema estiver num idioma que ainda não tem.
- Datas, números e plurais seguem o idioma escolhido ("1 nota", "2 notas"; "1 note", "2 notes").
- As mensagens que vêm do núcleo em Rust (erros de senha, de sincronização, de modelo, de microfone) agora saem como códigos, e a janela as põe em palavras no idioma da interface. Assim o Rust não precisa conhecer idiomas, e um idioma novo é só um arquivo de frases.
- As frases ficam em arquivos JSON no formato do i18next (`apps/desktop/src/i18n/locales`), que plataformas de tradução como o Weblate leem sem conversão. O plano pedia a biblioteca `react-i18next`; ficou de fora, porque um módulo pequeno do próprio app faz o mesmo sem dependência nova.
- Uma checagem na CI (`pnpm lint`) falha se uma frase aparecer na interface sem chave, se um idioma tiver uma chave a menos que os outros ou se o Rust usar um código de mensagem sem frase.
- Limites conhecidos: o detalhe técnico de alguns erros internos (o texto de uma biblioteca, por exemplo) continua em inglês dentro da frase traduzida. O Weblate e as sugestões do LibreTranslate ficam para a etapa da VPS, no fim do plano. A tradução de notas com o modelo local chegou na v0.6.1.

**Correções antes de mesclar** (revisão do PR)

- A checagem de segurança barrou o idioma guardado no armazenamento do navegador, que fica em texto puro no disco. Agora quem guarda a escolha é o núcleo em Rust, num arquivo pequeno na pasta do cofre.
- Depois de várias senhas erradas, o aviso de espera aparecia como um código (`errors:too_many_attempts_minutes`) em vez da frase. O número de minutos ia como texto, e a janela não conseguia escolher entre "1 minuto" e "2 minutos".
- Um erro na tela do cofre continuava no idioma antigo quando se trocava o idioma ali mesmo; agora ele acompanha a troca.
- "Lembre que …" mostrava por um instante só o fato, sem o "Vou lembrar disso:", até a resposta terminar de chegar.
- Um download de modelo que falhava por conexão ou disco aparecia como "Erro interno"; agora diz que foi a conexão ou o disco. Um papel de compartilhamento desconhecido mostra qual foi o valor recusado.
- A checagem de traduções também pega textos em `label={aberto ? "Fechar" : "Abrir"}`, em `{ label: "Salvar" }` e em mais atributos, e confere as chaves das ferramentas do quadro uma a uma.
- A checagem de traduções deixava passar uma frase sem uso quando ela só começava igual a uma chave montada (como `ask:model_…`); agora a chave inteira precisa bater, começo e fim.
- A lista de notas criava dois formatadores de data para cada nota a cada desenho da tela; agora cria dois por idioma e reaproveita.
- Se a leitura do idioma salvo travasse ao abrir o app, a janela ficava em branco; agora ela abre em no máximo 0,3 s, e o idioma salvo entra quando chegar (a não ser que você já tenha escolhido outro).
- Duas trocas rápidas de idioma podiam chegar ao disco fora de ordem e deixar salvo o idioma errado; agora cada escolha leva um número de ordem que não depende do relógio, e o app só grava uma escolha mais nova que a última gravada, uma de cada vez, então uma gravação atrasada nunca fica por cima da sua escolha mais recente, e uma gravação que falha no meio não deixa arquivo pela metade.
- Pedaços da resposta de uma pergunta antiga, que ainda chegavam depois de fechar e reabrir a janela de perguntas, eram aceitos pela conversa nova; agora são descartados.


### Adicionado

- Fase 6 do plano, interface em quatro idiomas (pt-BR, en, es, zh-CN). Módulo próprio `apps/desktop/src/i18n` (`useT`, `t`, `tr`, `fmt`, `setLocale`), sem dependência nova: frases em JSON no formato i18next v4 (`locales/<idioma>/<espaço>.json`), `{{variável}}`, plurais por `Intl.PluralRules`, datas, números e listas por `Intl`. A escolha fica no Rust, em `idioma.json` na pasta do cofre (fora do banco cifrado) (comandos `locale_get` e `locale_set`, módulo `locale.rs`), porque o web view não guarda nada; sem ela, o idioma do sistema, ou inglês.
- `LanguageMenu` (botão **Idioma**) na barra lateral e na tela do cofre; trocar re-renderiza a interface sem reiniciar e muda `document.documentElement.lang`.
- `msg::Msg` no desktop (`code`, `params`, `cause`): erros e avisos do Rust saem como códigos estáveis, e `messageText` os traduz pelo espaço `errors`. Código sem frase vira `errors:unknown` com o detalhe.
- `scripts/i18n-check.mjs` (`pnpm lint`, roda no `check.sh`): frase solta em JSX ou em atributo, chaves iguais nos quatro idiomas, mesmos `{{…}}`, chave sem uso e código do Rust sem frase.

### Mudado

- `user_error`, `PasswordCheckDto` (`problem`, `hint`), `SyncInfo.error`, os erros de voz, microfone, modelos de sentido e Pergunte às notas passam a ser `Msg` em vez de frases em português. `qn-core::password` devolve a dica como código.
- Nomes e notas dos modelos de voz e de pergunta vêm das frases pelo id do modelo, com o texto do Rust como reserva.
- A resposta de "Lembre que …" volta só com o fato (`remembered`); a janela monta a frase.

### Corrigido (revisão do PR #21)

- O idioma não fica mais no `localStorage` (barrado pela regra `qn-webview-guarda-dados` do Semgrep): `keepLocaleWith` entrega a escolha ao Rust (`locale.rs`, `locale_get`/`locale_set`), e `restoreLocale` a aplica antes do primeiro quadro.
- `Msg::number`: `count` vai como número JSON (`Value::Number`), então `too_many_attempts_*` escolhe a forma plural em vez de mostrar a chave.
- `Vault.tsx` guarda o erro e o traduz ao desenhar, acompanhando a troca de idioma na mesma tela.
- Evento `AskEvent::Lembrado { fato }` no lugar de `Texto` para "Lembre que …": a janela mostra "Vou lembrar disso:" desde o início.
- `download_cause` (voz, sentido, pergunta): soma de verificação vira `model_checksum`; o resto, `download_interrupted` com o detalhe, em vez de `internal`. `share_role_unknown` mostra `{{role}}`.
- `i18n-check.mjs`: ramos de `?:`/`&&` em atributos de texto, `label:`/`title:` em objetos, mais atributos (`confirm`, `body`, `message`, `tooltip`…); chaves do quadro como `canvas:tool_*`, para a checagem de chave sem uso valer no espaço `canvas`.
- Chave sem uso: uma chave montada vira um padrão com todas as partes fixas (`templateKeyPattern` em `scripts/i18n-keys.mjs`), não só o começo; `ask:model_${slug}_note` não cobre mais `ask:model_qualquer_coisa` (Kody).
- `formatWhen` (lista de notas) reaproveita dois `Intl.DateTimeFormat` por idioma em vez de criar um por nota a cada desenho (Kody).
- `restoreSavedLocale`: a janela abre mesmo se `locale_get` não responder (espera de no máximo 300 ms); um idioma salvo que chega depois só vale se ninguém escolheu outro nesse meio-tempo (Kody).
- Gravação do idioma com um só ponto de ordem, no Rust: cada página da janela recebe do Rust um número próprio (`locale_epoch`, sempre maior que o das páginas anteriores na mesma execução, sem depender do relógio) e cada escolha leva também a sua posição na página (`seq`); `set_locale` segura um único lock sobre a conferência e a gravação inteira e só aceita uma escolha que fique acima da última gravada, então uma gravação antiga e lenta que chega depois de uma nova é descartada, e atrasar o relógio não faz o app descartar escolhas novas. O arquivo novo vai para `idioma.json.novo` e substitui o antigo num `rename`; se algum passo falhar, o arquivo lateral é apagado. Sai a fila com prazo de 3 s e a regravação de `newest`, que deixavam duas gravações se sobreporem (Kody).
- `AskDialog`: os eventos `fontes`/`texto`/`lembrado` só valem para a pergunta da vez (`streaming`), não para uma anterior ao fechar e reabrir ou trocar de conversa (Kody).

## [v0.5.0] - 2026-12-01

### Em linguagem simples

#### Ajustes

- Fase 5 do plano: **Pergunte às notas** virou uma conversa. Fechar o app e abrir de novo retoma a última conversa de onde parou, e uma pergunta como "e o exame?" é entendida pelo que veio antes. **Nova conversa** começa outra, e **Conversas** lista as guardadas, com a opção de apagar.
- Escreva "Lembre que prefiro respostas curtas" e o assistente guarda isso sem chamar o modelo. Em **Lembranças** dá para ver, acrescentar, editar e esquecer cada uma. Ele segue as lembranças como preferências, mas nunca as cita como fonte: os fatos continuam vindo só das suas notas.
- Conversas e lembranças moram no cofre, cifradas, e sincronizam como qualquer nota, mas não aparecem na lista de notas nem na busca, e não podem ser compartilhadas.
- Esquecer é de verdade: a lembrança sai do banco (que sobrescreve o espaço apagado) e dos seus outros aparelhos. Editar troca por uma lembrança nova, para a frase antiga não ficar no histórico da nova.
- O plano pedia a biblioteca `rig-memory`; ficou de fora, porque o cofre já guarda, cifra e sincroniza, e uma dependência a mais só repetiria isso.
- Limites conhecidos: o servidor do Sync guarda as cópias cifradas antigas, que ele não consegue ler, até existir um "apagar no servidor" (fase 10). O histórico do manifesto também guarda a chave da lembrança antiga, protegida pela chave da sua conta; então quem tiver a chave da conta e essas cópias ainda consegue ler a frase antiga. Versões antigas do app mostram conversas e lembranças como notas de texto, então atualize todos os aparelhos.

**Correções antes de mesclar** (revisão do PR)

- Editar uma lembrança que falhasse no meio apagava a original. Agora a nova é gravada primeiro, e a antiga só sai depois.
- Esquecer uma lembrança que falhasse ao avisar os outros aparelhos deixava ela viva neles e sem como tentar de novo aqui. Agora o aviso vai primeiro, e uma falha deixa a lembrança no lugar para tentar outra vez.
- Uma lembrança ou conversa que um aparelho com versão antiga sincronizou como nota volta a ser lembrança ou conversa depois de atualizar, e sai da lista, da busca e do índice.
- Uma pergunta nunca fica salva sem a resposta: as duas são gravadas juntas, e uma resposta longa demais é cortada no limite do cofre.
- "Lembre que …" não grava mais no cofre aberto depois de um bloqueio que chegou no meio.
- **Conversas** e **Lembranças** abrem mesmo sem um modelo baixado, para ler e apagar o que já está guardado.
- Uma conversa que terminava de carregar depois de **Nova conversa** não toma mais o lugar da nova. Ao reabrir, uma conversa apagada em outro aparelho some da tela.
- Em **Lembranças**, uma lista lida antes de uma mudança não esconde mais o que acabou de ser salvo, e uma falha ao esquecer mantém a pergunta aberta para tentar de novo.
- Sem modelo, uma conversa guardada também abre para leitura, e apagar o modelo escolhido na tela de modelos não esconde mais **Conversas** e **Lembranças**. Apagar uma conversa enquanto ela ainda carregava não a traz de volta.
- Uma conversa que falhasse ao gravar não mostra mais na tela mensagens que não ficaram guardadas. Uma lembrança que falhasse ao ser esquecida e fosse esquecida na segunda tentativa agora some também depois de reabrir o cofre. Isso vale mesmo quando reler o estado salvo também falha na primeira vez. Uma lembrança que uma versão antiga guardou como nota volta a ser lembrança ao abrir o cofre, sem esperar outra mudança. Uma edição de lembrança que já tinha chegado aos outros aparelhos e falhava ao limpar a antiga não apaga mais a nova. Uma edição ou conversa já salva não é mais dada como falha quando só a arrumação interna depois dela falha.
- Editar uma lembrança agora troca a antiga pela nova de uma vez: uma falha no meio nunca deixa as duas na lista, e uma cópia antiga que sobrar some ao reabrir o cofre. Uma nota nova que não chegou aos outros aparelhos é desfeita, sem ficar só neste. Dois aparelhos que conversam ao mesmo tempo antes de sincronizar guardam as duas trocas, cada pergunta junto da sua resposta.
- Se a conversa não puder ser gravada, a resposta e a lembrança salva continuam valendo e a tela avisa que a troca não ficou na conversa (antes, tentar de novo duplicava a lembrança). Uma lista de conversas antiga não traz de volta uma conversa apagada, uma resposta atrasada não troca a conversa aberta, e uma conversa apagada em outro aparelho sai da tela quando a resposta abre outra. Em **Lembranças**, uma mudança que falha ainda mostra a lista.
- Uma conversa nova só aparece na lista (e chega aos outros aparelhos) depois que a pergunta e a resposta ficam guardadas, então uma falha nunca deixa uma conversa vazia para trás, e uma conversa já guardada não é dada como perdida só porque reler a lista falhou.
- Uma pergunta como "Lembra que dia é a consulta?" vai para o modelo e não é mais guardada como lembrança. Uma resposta que não pôde ser guardada na conversa continua marcada assim quando sobe para o histórico. Se gravar uma mudança e reler o estado salvo falharem juntos, a tela continua mostrando o estado de antes, e uma edição que falhou assim não some com a lembrança.


### Adicionado

- Fase 5 do plano, memória do assistente. `NoteKind::Chat` e `NoteKind::Memory` em `qn-store`, fora de `notes()`, `trashed()`, da busca FTS, dos trechos e do índice de sentido (`unindex`). Versões antigas leem um tipo desconhecido como `doc`.
- `qn-core::memory`: `remember`, `facts`, `edit_fact` (apaga a nota e cria outra), `forget_fact`, `start_chat`, `chat`, `chats`, `add_chat_message` (uma chave `NNNNNN-uuid` por mensagem no mapa CRDT) e `delete_chat`. `Workspace::erase_note` apaga sem passar pela lixeira, e `purge_note` passa a usá-lo.
- `qn-ask::prompt::Context` e `answer_with`: lembranças (até 20) e as três últimas perguntas (respostas sem `[n]`, cortadas em 600 caracteres) vão antes dos trechos, com as regras 6 e 7 no `SYSTEM`. Sem trecho, o modelo continua sem ser chamado.
- Desktop: `ask_question` recebe a conversa e devolve o id; comandos `ask_conversations`, `ask_conversation`, `ask_delete_conversation`, `memory_list`, `memory_add`, `memory_edit` e `memory_delete`. "Lembre que …" (e em inglês e espanhol) guarda sem chamar o modelo.
- `AskDialog` mostra a conversa, retoma a última ao abrir e ganha **Nova conversa**, **Conversas** e **Lembranças** (`MemoryPanel`, com confirmação antes de esquecer).

### Mudado

- `share_note` recusa conversas e lembranças.

### Corrigido (revisão do PR #20)

- `edit_fact` grava a lembrança nova antes de apagar a antiga, e funciona com a lista cheia.
- `erase_note` grava a remoção no manifesto antes de apagar a linha local, então uma falha deixa a nota para tentar de novo.
- `project_manifest` corrige o tipo de uma linha guardada como `doc` por versão antiga quando o manifesto diz `chat` ou `memory`, e tira ela do FTS e dos vetores.
- `add_chat_messages` grava pergunta e resposta juntas (tudo ou nada); a resposta é cortada em `MAX_MESSAGE_CHARS` antes de salvar.
- "Lembre que …" confere a sessão e grava sob a mesma trava do cofre.
- `AskDialog`: Conversas e Lembranças sem modelo; cargas de conversa antigas descartadas por geração; lista vazia ao reabrir limpa a tela.
- `MemoryPanel`: leituras antigas da lista descartadas; falha ao esquecer mantém a confirmação.
- `AskDialog`: histórico de uma conversa visível sem modelo; apagar o modelo escolhido sai da tela de modelos; excluir uma conversa ainda carregando descarta a carga, em qualquer ordem de conclusão.
- `add_chat_messages` grava todas as mensagens numa só atualização e descarta a cópia em memória se a gravação falhar; `write_manifest` relê o manifesto do armazenamento quando não consegue gravar, para a nova tentativa refazer a mudança; ao abrir o cofre, `retype_from_manifest` corrige o tipo de conversas e lembranças guardadas como nota.
- Se gravar o manifesto e relê-lo falharem juntos, `write_manifest` não faz nova mudança até conseguir reler (`manifest_stale`).
- A compactação depois de uma mudança já gravada (no manifesto e nas notas) virou arrumação: se falhar, a mudança não é dada como perdida e a próxima tenta de novo. `add_chat_messages` dá as mensagens como guardadas assim que a atualização é gravada, mesmo se refazer o título falhar.
- `edit_fact` troca a antiga pela nova numa única mudança do manifesto (`write_fact(text, Some(id))`): antes dela, uma falha tira a nova sem nova escrita no manifesto (`drop_unlisted`); depois dela, apagar a linha antiga é arrumação, e a edição retorna Ok mesmo se essa limpeza falhar (antes devolvia erro, e tentar de novo duplicava a lembrança). `facts()` e o limite contam só lembranças listadas no manifesto, e ao abrir o cofre `drop_unlisted_memories` apaga linhas de lembrança que ele não lista.
- `create_note` desfaz a linha, a chave e o documento quando o manifesto não aceita a nota nova (`make_note` + `mirror_note`).
- Chaves de mensagens de conversa: `{contagem}-{lote}-{posição}` (`message_keys`), então dois aparelhos que respondem no mesmo ponto antes de sincronizar guardam as duas trocas, cada pergunta junto da sua resposta.
- `ask_in`: gravar na conversa é à parte da resposta (`keep_exchange`); se falhar, a resposta e a lembrança salva voltam com `conversation` vazio, e uma conversa recém-criada vazia é apagada. A janela avisa que a resposta não foi guardada na conversa.
- `AskDialog`: a lista de conversas descarta leituras antigas (gerações próprias); a resposta de uma pergunta feita antes de trocar de conversa ou reabrir a janela é ignorada; quando a resposta abre uma conversa nova (a mostrada foi apagada em outro aparelho), as trocas antigas saem da tela.
- `MemoryPanel`: uma mudança que falha relê a lista mantendo o erro; depois de fechado, nada mais é lido nem mostrado, e quem pediu a mudança não mexe mais na tela.
- Conversa nova: `start_chat_with` grava as primeiras mensagens antes de listar a conversa no manifesto; uma falha a tira sem escrita no manifesto (`drop_unlisted`). `chats()` e `chat()` só mostram conversas listadas, e ao abrir o cofre linhas de conversa fora do manifesto são apagadas como as de lembrança. `keep_exchange` usa `start_chat_with` e não precisa mais apagar uma conversa vazia. O resumo devolvido é montado das mensagens guardadas (`chat_title_and_excerpt`, o mesmo cálculo do resumo da lista), sem reler a lista, então uma leitura que falha depois não dá como perdida uma conversa que existe.
- `remember_request` devolve `None` para texto que termina em `?` ou `？`: "Lembra que dia é a consulta?" vai ao modelo. Na janela de perguntas, uma resposta não guardada leva `unsaved` ao subir para o histórico e mostra o aviso ali.
- `write_manifest`: se gravar a mudança e reler o manifesto falharem juntos, a cópia em memória volta ao estado de antes da mudança (`Manifest::at`), o mesmo que o armazenamento guarda; `write_fact` só tira a lembrança nova se o manifesto não a lista.
- `qn-store` ganha o recurso `test-faults` (só para testes) para simular falhas de gravação.

## [v0.4.3] - 2026-12-01

### Em linguagem simples

#### Ajustes

- As capturas de tela deste README foram refeitas com a interface nova em Material Web.

#### Bugs

Estes apareceram enquanto as capturas eram feitas.

- A nota escolhida na lista ficava num azul forte, e a hora e o começo do texto mal se liam sobre ele. Agora a linha escolhida ganha um tom suave da cor da marca, com o texto na cor de sempre. O mesmo vale para as opções escolhidas em grupos de botões e nas abas.
- O título "Quark Notes" na barra lateral quebrava em duas linhas, espremido pelos botões de ferramentas. As ferramentas agora ficam numa linha própria, logo abaixo do título.
- Com uma nota longa aberta, o rodapé da barra lateral, com "Sincronizado" e a Lixeira, saía pela parte de baixo da janela. As três colunas agora ficam sempre dentro da janela, e só a nota rola.
- Em Contatos e aparelhos, depois de escolher Aparelhos, o marcador da aba continuava em Contatos. Agora ele acompanha a aba aberta.
- O aviso de nota somente leitura usava o vermelho dos erros. Agora usa o índigo dos avisos informativos.


### Mudado

- `docs/screenshots/01` a `14` refeitas com a interface em Material Web.
- `ui.css`: linhas, segmentos e abas escolhidos usam `--qn-selected` (14% de `primary` sobre `surface`) e `--qn-on-selected` (`on-surface`) no lugar de `secondary-container`.
- `Sidebar`: as ferramentas saem da linha do título para um grupo próprio (`role="group"`, "Ferramentas").

### Corrigido

- `Workspace`: a grade ganha `gridTemplateRows: minmax(0, 1fr)`, para a linha não crescer com a nota e empurrar o rodapé da barra lateral para fora da janela.
- `Tabs`: o `change` do `md-tabs` é cancelado e o índice ativo é ressincronizado com o valor do pai num microtask, porque o `md-tabs` marca a aba nova antes de avisar.
- `.qn-alert-info` passa a usar `secondary` (índigo) em vez de `primary`, que no esquema da marca fica perto do vermelho de erro.
- `md-tabs` com `--md-primary-tab-container-color: transparent`, para herdar a cor do diálogo ou painel.
- `vite.config.ts`: `test.css.include` processa só `src/ui/ui.css`, lido em `selection.test.ts` para checar contraste.

## [v0.4.2] - 2026-12-01

### Em linguagem simples

#### Ajustes

- Fase 12 do plano, concluída: o MUI e o Emotion saíram do projeto. Avisos curtos, dicas de passar o mouse, alertas e o contador de convites agora são componentes próprios, desenhados com as cores e formas do Material 3, e o layout das telas usa CSS simples sobre esses mesmos tokens.
- O app ficou um pouco mais leve para baixar: somando JavaScript e CSS comprimidos, o pacote caiu de 517,9 kB para 510,4 kB.
- As dicas de passar o mouse também aparecem quando o foco chega pelo teclado e somem com Esc; o aviso curto espera enquanto o mouse ou o foco está sobre ele.

#### Bugs

- Dois testes simulavam a renderização da nota sem o campo de estilos que o app espera. No CI, quando a resposta simulada chegava antes do fim do teste, a pré-visualização quebrava. Os testes agora mandam a resposta completa.
- O nome de um contato não some mais se for digitado no instante em que a lista de contatos acaba de abrir.
- O aviso no rodapé da janela não some mais enquanto o foco do teclado está nele, nem fica preso aberto depois de reaberto.
- As dicas dos botões agora também são lidas por leitores de tela, como a explicação de "Compactar histórico".


### Adicionado

- `src/ui/Feedback.tsx`: Tooltip, Snackbar, Alert e Badge próprios sobre os tokens `--md-sys-*`, com `DarkContext` e `useDark` no lugar do tema do MUI. O Tooltip abre também pelo foco do teclado e fecha com Esc; o Snackbar pausa o tempo enquanto o mouse ou o foco está sobre ele.
- Classes utilitárias em `ui.css` para texto (`qn-text`, `qn-small`, `qn-caption`, `qn-muted`) e layout (`qn-stack`, `qn-row-flex`, `qn-paper`, `qn-outline`).

### Mudado

- Fase 12 do plano, parte 2: Box, Stack, Typography, Paper e as props `sx` viram elementos HTML com `style` e classes sobre os tokens do Material 3. `App` deixa o `ThemeProvider` e o `CssBaseline`; o `styles.css` já tinha a base.
- Bundle de produção (gzip, JS + CSS): 517,9 kB na main, 510,4 kB agora. O CSS cresce 3 kB e o JS cai 10,6 kB.

### Removido

- `@mui/material`, `@emotion/react`, `@emotion/styled` e `src/theme.ts`.

### Corrigido

- Os mocks de `render` em `Sync.test.tsx` e `DocEditor.test.tsx` passam a trazer o campo `css`, como o tipo `Rendered` exige; sem ele, `safeEngineCss` quebrava quando a resposta chegava antes do fim do teste.
- `ContactName` (em `TrustDialog`) acompanha o nome salvo durante a renderização, não num `useEffect`: o efeito também rodava na montagem e podia apagar o que foi digitado antes dele, o que deixava instável o teste "names a contact in the contacts screen".
- `Snackbar` acompanha o ponteiro e o foco separadamente, e esse estado vive numa superfície montada só enquanto a mensagem está aberta: o aviso não fecha mais com o foco dentro dele, e uma nova abertura recomeça a contagem.
- `Tooltip` liga o texto da dica ao controle que recebe o foco como descrição acessível (`aria-describedby` em controle nativo; referência de elemento no controle interno dos botões do Material Web), mantendo o nome e as descrições que já existiam, e pula a descrição quando ela só repete o nome.

## [v0.4.1] - 2026-12-01

### Em linguagem simples

#### Ajustes

- Fase 12 do plano, primeira parte: os botões, campos, janelas, menus, listas, chaves e abas do app agora são os componentes oficiais do Material 3 (Material Web), no lugar dos do MUI. As cores claras e escuras saem das regras do Material 3 e os ícones vão embutidos no app, sem baixar nada.
- Avisos curtos, dicas de passar o mouse e o layout ainda usam o MUI; eles mudam na segunda parte, que também tira o MUI do projeto.

#### Bugs

- O leitor de tela agora anuncia as abas como abas, conta os itens das listas, chama o editor de "Texto da nota" e o quadro de desenho de "Quadro". Antes, alguns desses elementos não tinham nome ou papel.
- O microfone e as ferramentas do quadro não ficam mais com cara de ligados quando a ação não aconteceu (por exemplo, quando ainda não há modelo de voz).
- Enter num campo de uma linha volta a enviar o formulário, como antes da troca: desbloquear o cofre, criar o cofre, renomear e trocar a senha. Com o botão de enviar desligado, Enter não faz nada, e Enter no botão de mostrar a senha só mostra a senha.
- Uma chave, um seletor, uma aba ou um filtro que o app recusa volta ao estado certo na hora, em vez de ficar mostrando a opção recusada.
- O painel **Funções** põe o cursor na busca já na primeira vez que abre, e escolher uma função deixa o cursor no texto, não no botão.
- As pastas com subpastas abrem e fecham pelo teclado: seta para a direita abre, seta para a esquerda fecha, e o leitor de tela diz se a pasta está aberta.


### Adicionado

- Fase 12 do plano, parte 1: `src/ui`, uma camada fina de componentes React sobre o Material Web 2.5.0 (Button, IconButton, TextField, Dialog, Menu, List, Switch, Checkbox, Slider, Divider, Progress, Chip, Tabs, Segmented, Select e Popover), com os tokens do Material 3 (cores claro e escuro geradas pela material-color-utilities, tipo e forma) e os ícones Material Symbols embutidos como SVG, sem fonte de ícones e sem rede.
- `shadow-dom-testing-library` nos testes, para achar os controles dentro do shadow DOM pelo papel e pelo nome acessível; `src/test/dialog.ts` devolve o diálogo aberto inteiro (conteúdo e moldura).

### Mudado

- Botões, campos, diálogos, menus, listas, chaves, barras de progresso, chips, abas, botões segmentados e seletores das 23 telas passam a ser os do Material Web. Tooltip, Snackbar, Alert e o layout (Box, Stack, Typography, Paper) continuam no MUI até a parte 2.
- `@mui/icons-material` sai do projeto: nenhum arquivo o importa mais.
- O painel **Funções** abre num Popover próprio, fora da barra, e o botão **Funções** abre e fecha o painel.

### Corrigido

- Acessibilidade (axe, sem a checagem de contraste, que o jsdom não faz): as abas ganharam o papel `tablist` no contêiner, as linhas de lista ficam em `listitem`, o quadro de desenho tem papel `application` e o editor de texto ganhou o nome "Texto da nota".
- Um botão de alternância (o microfone, as ferramentas do quadro) não troca mais de estado sozinho quando a ação é recusada; quem manda é o estado do React.
- Enter num `TextField` de uma linha envia o formulário dele (o do diálogo, cujo botão fica fora do form, ou o mais próximo), a menos que todos os botões de envio estejam desligados ou a composição de IME esteja ativa. Só vale para o Enter digitado no próprio campo: um botão no slot `trailing` (como "Mostrar a senha") continua com o próprio Enter. O input do Material Web fica no shadow DOM e o navegador não fazia o envio implícito.
- `Switch`, `Select`, `Tabs` e o `Chip` de filtro passam a ser controlados de verdade: o valor que o Material Web troca sozinho antes do evento volta ao valor do pai, e só muda quando o pai muda.
- `Popover`: o foco entra no campo marcado (`data-autofocus` num input nativo, já que o React 19 não deixa o atributo `autofocus` no DOM; `autofocus` nos componentes Material) uma vez por abertura, depois de o painel ficar visível; ao fechar, só volta ao botão se o fechamento não pôs o foco em outro lugar (escolher uma função deixa o foco no editor).
- `ListItem` aceita `onKeyDown` e `aria-expanded`; na barra lateral, pastas com subpastas abrem com seta para a direita e fecham com seta para a esquerda, e a linha anuncia se está aberta.
- `TextField` passa o elemento para um `ref` que muda depois da montagem, sem repetir o foco inicial.

## [v0.4.0] - 2026-12-01

### Em linguagem simples

#### Ajustes

- Fase 4 do plano: o botão **Pergunte às notas**, na barra lateral, responde perguntas com o que está nas suas notas, e cada parte da resposta traz um número, como [1], que abre a nota de onde veio. Quando as notas não têm a resposta, ele diz "Não encontrei isso nas suas notas." em vez de inventar.
- Quem responde é um modelo de linguagem rodando neste computador (Qwen3, licença Apache-2.0), pelo llama-server do llama.cpp (MIT), que vai junto com o app. Na primeira vez, a janela mede a memória do computador, recomenda um de três modelos (Mínimo, Leve e Completo, de 1,8 GB a 5 GB) e baixa o escolhido de um commit fixado, conferindo o SHA-256 antes de usar.
- O modelo nunca passeia pelo cofre: o app escolhe antes até seis trechos (cerca de 3 mil tokens), juntando a busca por palavra e a busca por sentido, e só esses trechos vão para o modelo, junto com as suas lembranças e as últimas trocas da conversa aberta. Notas na lixeira nunca entram, e uma nota longa não ocupa mais de três lugares.
- O servidor do modelo não abre porta de rede nenhuma: ele atende num socket Unix, dentro de uma pasta nova a cada execução que só o seu usuário consegue abrir (0700). Antes da primeira pergunta, o app confere com o sistema operacional que quem atende ali é o próprio processo que ele iniciou, e toda chamada exige uma senha nova a cada execução, guardada só na memória (`zeroize`). Por enquanto, por isso, o recurso roda no Linux e no macOS. Ele sobe na primeira pergunta e sai depois de 10 minutos sem uso, ou na hora em que o cofre é trancado, levando junto os trechos que ainda tinha na memória.
- A resposta aparece enquanto é escrita e pode ser interrompida com **Parar**. Abaixo dela ficam os trechos lidos, cada um levando à sua nota.
- Por enquanto o llama-server que vai com o app usa só o processador. A versão que usa a placa de vídeo (Vulkan) fica como download opcional para depois.
- CI nova: um job compila o llama-server, baixa o modelo Mínimo e faz 50 perguntas sobre 25 notas de exemplo dentro de um espaço de rede sem internet. Passa se a nota certa for citada em pelo menos 80% delas, o que também mostra que nada precisou sair da máquina.
- Correções da revisão: o app confere que quem atende no socket Unix do servidor é o seu próprio llama-server (ele precisa repetir um nome aleatório dado na hora de subir), e não outro programa no lugar dele; trancar o cofre no meio de uma resposta corta a resposta na hora; fechar a janela para a pergunta; uma nota editada depois de indexada não é citada pelo texto antigo; um download que para de mandar dados desiste em 60 segundos em vez de travar; um link como `[1](https://…)` não vira citação; o modelo que não pôde ser apagado do disco continua escolhido; e o arquivo do modelo é conferido pelo SHA-256 antes de carregar.
- Os três modelos ficaram fixados num commit e num SHA-256, e a CI confere o arquivo baixado. Na avaliação de 1º de dezembro de 2026, o modelo Mínimo citou a nota certa em 47 das 50 perguntas (94%).
- O llama-server é compilado com as instruções de processador listadas uma a uma (AVX2, FMA, F16C, BMI2), e o app avisa antes de tentar quando o processador não as tem, em vez de fechar com "instrução ilegal".
- Segunda rodada da revisão: uma pergunta feita no instante em que o cofre tranca não roda depois de destrancar; a resposta final que volta à janela traz só os números das citações (o texto e os trechos vêm pelos eventos, que o trancamento corta); o arquivo do modelo é conferido pelo SHA-256 antes de toda partida do servidor; e trancar o cofre mata o processo do modelo na hora, mesmo no meio de uma resposta. Trancar no meio do carregamento do modelo também mata o processo. Cancelar um download agora sempre vence, mesmo quando chega junto com um erro, com o fim do arquivo ou no último passo, e a leitura que ficou para trás termina sozinha em 60 segundos.
- Terceira rodada da revisão: uma marca de citação com uma parte inválida, como `[0-3]` ou `[1,3-2]`, fica como texto na janela inteira, igual ao que o app usa para a lista de fontes; remover um modelo enquanto outro é escolhido não apaga mais a escolha nova; o erro de uma partida que foi descartada (cofre trancado, modelo trocado) não fica preso na janela; e o script que monta o llama-server se recusa a apagar uma pasta indicada por `LLAMA_SRC` fora da pasta `target/`, para não levar junto o clone de alguém, nem por um link dentro de `target/`; e um número grande demais numa marca de citação não trava mais a janela, e um número grande que o app ainda lê, mas que passa da última fonte, cai sozinho sem apagar o resto da marca.
- Quarta rodada da revisão: remover o modelo escolhido virou um passo que se desfaz (o arquivo vai para o lado, a escolha vazia é gravada e só então o arquivo some; se gravar falhar, o arquivo volta e a escolha fica; e se o app fechar no meio, o modelo volta ao lugar na próxima abertura; se nem isso der certo, a janela avisa e tenta de novo a cada abertura da tela); o aviso de "pronto" sai no mesmo passo que instala o servidor, então um trancamento logo depois não deixa a janela achando que um servidor parado está pronto; uma marca com espaços por dentro, como `[ 1 ]`, vira citação na janela como já contava no app, e uma com sinal, como `[+1]`, fica como texto dos dois lados; e Parar fecha a conexão com o servidor na hora, em vez de deixá-la aberta até a próxima pergunta.
- Canal privado do servidor do modelo: antes ele escutava numa porta de 127.0.0.1, e qualquer programa do computador, inclusive de outro usuário, podia tentar ocupar a porta no lugar dele ou bater nela. Agora ele atende num socket Unix dentro de uma pasta 0700 criada na hora, o app confere pelo sistema operacional, a cada conexão que leva a senha ou um trecho, antes de mandar qualquer byte, que do outro lado está o processo que ele mesmo iniciou, e o servidor nasce com o ambiente vazio, recebendo só o nome; a senha chega por um cano (pipe) que ele lê uma vez ao começar, e não fica guardada onde outros programas leem. É como trocar uma sala com número na porta, que qualquer um no prédio pode procurar, por um cômodo cuja única chave está no seu bolso, e ainda olhar o rosto de quem está lá dentro toda vez que abre a porta: se alguém trocar o arquivo do socket depois que o servidor subiu, a próxima conexão encontra o impostor e o app desliga sem entregar o token nem um trecho. No Linux, o app também pede ao sistema que nenhum outro programa, nem do seu próprio usuário, olhe a memória dele, onde fica a chave do cofre. Só a sondagem da partida, um `GET /health` fixo que não leva nada secreto, vai sem essa conferência. O que fica fora da proteção do app é a memória do próprio servidor, que recebe a senha e os trechos e que o app não consegue fechar: outro programa seu pode olhá-la onde o sistema deixa um programa inspecionar outro (o Ubuntu não deixa, por padrão), e o que um programa malicioso rodando como você já pode fazer de qualquer forma, como trocar arquivos ou registrar teclas; isso nenhum app impede.
- Plano: entra a fase 12, a troca do MUI pelo Material Web (os componentes oficiais do Material 3), depois desta fase.


### Adicionado

- Pergunte às notas (fase 4 do plano): crate `qn-ask` com o llama-server do llama.cpp (MIT, commit fixado) como sidecar num socket Unix dentro de uma pasta 0700 criada a cada execução, com token novo por execução; cliente pelo provedor llama.cpp do Rig 0.47.1 ligado só a esse socket, sem proxy nem redirecionamento; resposta em streaming com citações [n] que abrem a nota; três modelos Qwen3 (Apache-2.0) recomendados pela memória do computador, baixados sob demanda e conferidos por SHA-256.
- `Workspace::ask_passages` no núcleo: até seis trechos por pergunta (cerca de 3 mil tokens), por palavra e por sentido unidos com reciprocal rank fusion, no máximo três por nota e nunca da lixeira.
- Janela **Pergunte às notas** com o assistente de primeiro uso, a resposta ao vivo, o botão Parar e a lista dos trechos lidos.
- Job de CI `perguntas`: compila o llama-server, confere o token do servidor e faz 50 perguntas sobre 25 notas com o modelo de verdade, sem rede (namespace só com loopback), exigindo a nota certa em 80% delas.
- `scripts/stage-llama.sh` e `tauri.completo.conf.json`, para montar o pacote completo com o llama-server.
- Fase 12 no plano de maturidade: migração do MUI para o Material Web, depois da fase 4.

### Mudado

- O servidor do modelo sai depois de 10 minutos sem perguntas e na hora em que o cofre é trancado, para não deixar trechos das notas na memória.
- `scripts/stage-llama.sh` lista as instruções x86_64 uma a uma (SSE4.2, AVX, AVX2, FMA, F16C, BMI2; sem AVX-512) e o app confere o processador antes de subir o servidor.
- Os três modelos Qwen3 ficam fixados em commit e SHA-256; o job `perguntas` confere o arquivo baixado. Avaliação de 2026-12-01: 47 de 50 (94%).

### Corrigido

- Sidecar sem porta de rede: o llama-server atende num socket Unix numa pasta 0700 nova (criada por `mkdir`, que falha se o nome já existe) e é apagada quando ele para; em cada conexão que leva o token ou um trecho, antes de escrever qualquer byte, o app confere pelo sistema operacional (`SO_PEERCRED` no Linux, `LOCAL_PEERPID` no macOS) que o processo do outro lado é o filho que ele iniciou e que ainda roda; antes da primeira pergunta confere também o nome aleatório (`LLAMA_ARG_ALIAS`) e o token. Só a sondagem de partida (`GET /health`, fixa e sem nada secreto) vai sem essa conferência. Trocar o arquivo do socket depois que o servidor subiu não entrega nada ao impostor. O servidor nasce com o ambiente vazio, recebendo só o nome; o token chega pela entrada padrão (`--api-key-file /dev/stdin`), lida uma vez, e não aparece em `/proc/<pid>/environ`. Antes da primeira pergunta o app confere também que o servidor recusa um token errado (um servidor que não leu a chave aceitaria qualquer um). No Linux o app chama `prctl(PR_SET_DUMPABLE, 0)` ao iniciar: outros programas do mesmo usuário não leem a memória nem o ambiente dele, e uma falha não deixa core dump com a chave do cofre. No Windows o servidor ainda não sobe, por falta desse canal. Respostas HTTP incompletas ou grandes demais são rejeitadas.
- Trancar o cofre encerra a sessão de perguntas sob o mesmo trinco do workspace: a resposta em curso para e nada mais é publicado.
- O cliente Rig fala só pelo socket do servidor (nenhum endereço de rede é discado), por um transporte HTTP/1 próprio (hyper) que confere o processo do outro lado em cada conexão antes de enviar o token ou os trechos, e para o streaming assim que a pergunta é cancelada.
- Download: sem dados por 60 segundos, desiste; a leitura roda numa thread à parte para o cancelamento valer na hora. Cada leitura do socket também tem esse limite (`timeout_per_read`), então a thread termina sozinha depois de um Cancelar, e um Cancelar apertado junto com um erro ou com o fim do arquivo vale como cancelamento, sem renomear nada.
- O ranking por sentido ignora notas editadas desde a indexação (`semantic_stale`).
- `[n](url)` e `[n][m]` não viram citação; faixas de citação respeitam o limite de tamanho.
- Remover o modelo escolhido para o servidor antes de apagar o arquivo e só limpa a escolha se o arquivo saiu do disco; a escolha é gravada por arquivo temporário e renomeação.
- `scripts/stage-llama.sh` baixa o llama.cpp de novo quando o cache traz a pasta com um `.git` quebrado, em vez de conferir o commit do repositório em volta.
- Duas escolhas de modelo feitas ao mesmo tempo terminam no mesmo modelo no disco e na memória; gravar a escolha e descartar o carregamento do modelo antigo acontecem num só passo.
- Fechar a janela cancela a pergunta; o arquivo do modelo é conferido por SHA-256 antes de toda partida do servidor, sem atalho por tamanho ou data (um arquivo alterado dentro do mesmo tique do relógio de arquivos passaria). A leitura também aquece o cache de onde o servidor carrega o modelo.
- Trancar o cofre (ou trocar, remover ou largar o modelo) mata o processo do llama-server na hora, mesmo que uma resposta em curso ainda segure o motor; o processo de uma partida é criado e registrado sob a mesma trava que o trancamento usa, então ou o trancamento vem antes e nada é criado, ou encontra o processo ainda carregando e o mata. Uma partida que falha mata o processo que criou, mesmo que alguém ainda o guarde.
- Download: o Cancelar e o último passo (pôr o arquivo conferido no lugar) passam pela mesma trava; um Cancelar que chega durante o `sync_all` vence e nada é renomeado.
- Uma pergunta só entra na fila sob o trinco do cofre, o mesmo que trancar usa: ela nunca pega o número da sessão seguinte e roda depois de destrancar.
- Terceira rodada da revisão: uma marca de citação com qualquer parte inválida (`[0-3]`, `[1,3-2]`, faixa maior que 10) fica como texto na janela, como o backend já fazia; remover um modelo e escolher outro ao mesmo tempo não apaga mais a escolha nova; o erro de uma partida descartada (cofre trancado, modelo trocado) não fica preso no status; `scripts/stage-llama.sh` não apaga mais uma pasta indicada por `LLAMA_SRC` fora de `target/`, nem por um link ou barra final; números acima de 2^53 numa marca de citação não travam mais a janela (o laço conta pela largura da faixa); a janela lê os números como BigInt, igual ao `usize` do backend: um número que cabe em `usize` mas passa da última fonte cai sozinho, e só um acima de 2^64−1 descarta a marca inteira.
- Quarta rodada da revisão: `ask_remove` põe o arquivo de lado (`.apagando`), grava a escolha vazia e só então apaga; se gravar falhar, o arquivo volta e a escolha fica, e uma remoção interrompida (app fechado no meio) é desfeita na primeira leitura da escolha: o `.apagando` volta ao lugar, ou é apagado se o modelo foi baixado de novo, e se isso falhar (inclusive quando a pasta não pode ser lida: só "não encontrado" conta como lugar vazio) a janela recebe o erro e cada leitura seguinte tenta de novo; `Pronto` é emitido sob o mesmo lock que instala o engine; a regex de citação da janela aceita espaços por dentro dos colchetes e conta o limite de 40 em bytes UTF-8, como `parse_inner`; o backend recusa `[+1]` (só dígitos), como a janela; o cliente Rig guarda as tarefas de conexão e, ao fim de cada `complete` (Parar incluído), aborta e espera cada uma dentro do `block_on`, então o socket fecha na hora; o teste do socket trocado exige `NOT_OURS` e tem prazo no `accept`.
- O comando `ask_question` devolve à janela só os números citados; o texto e os trechos chegam apenas pelos eventos, que o trancamento corta.

## [v0.3.1] - 2026-11-30

### Em linguagem simples

#### Ajustes

- Fase 3 do plano: ditado e transcrição com o Whisper rodando neste computador. O botão de microfone na barra da nota grava enquanto você fala, e o texto de cada frase entra no cursor assim que você faz uma pausa. O botão ao lado transcreve um arquivo de áudio (WAV, MP3, M4A, AAC, OGG ou FLAC, até uma hora) e coloca o texto na nota com a hora de cada trecho, como `[01:24] combinamos a entrega`.
- A janela **Voz**, na barra lateral, oferece três modelos (Leve, Equilibrado e Preciso, de cerca de 60 MB a 570 MB) e o idioma da fala. Cada modelo é baixado uma vez e conferido pelo SHA-256 fixado no código, e um detector de voz (Silero) evita que o Whisper invente frases no silêncio. Frases que o Whisper costuma inventar, como "Obrigado por assistir", são descartadas quando são tudo o que ele ouviu, assim como as notas de som, como "[Som de fundo]" ou "(risos)".
- O som nunca vai para o disco: o microfone e o arquivo são lidos na memória, convertidos para 16 kHz e apagados (`zeroize`) assim que viram texto. Guardar o próprio áudio dentro da nota fica para quando o app tiver anexos cifrados.
- No macOS, o sistema pede a permissão do microfone com um aviso que explica esse uso.
- A fase 11 entrou no [plano de maturidade](docs/PLANO-DE-MATURIDADE.md#fase-11--modelos-tipos-de-nota-e-agentes-de-ia): modelos de página (planner, storyboard, Cornell, kanban e outros), novos tipos de nota (código, tabela, Mermaid, mapa mental, painel), IA na escrita e um servidor MCP com CLI para agentes como Cursor, Claude Code e Codex.
- A fase 10 (auditoria da criptografia) ganhou a preparação pós-quântica, pelos princípios da [declaração 1 do CIRG](https://cirg.org/statements/1/): envelopes de compartilhamento híbridos X25519 + ML-KEM-1024, assinaturas Ed25519 + ML-DSA-87, um identificador de algoritmo em cada formato para trocar de esquema por rotação de época, e uma reserva de outra família (SLH-DSA).
- Guia de design para quem trabalha no app: a skill [Material 3 Expressive](.claude/skills/material-expressive-skill/SKILL.md) (licença MIT) fica em `.claude/skills/`. O Claude Code a carrega sozinho quando o trabalho mexe na interface, e ela orienta cores, tipografia, forma, movimento, estados e acessibilidade. Como o app usa Material Web, ela entra pelos tokens `--md-sys-*` ([origem e uso](.claude/skills/material-expressive-skill/ORIGEM.md)).
- Correções da revisão: o texto ditado entra num parágrafo próprio quando o cursor está no fim de um bloco, e não entra numa nota aberta só para leitura (o app avisa em vez de perdê-lo); fechar a nota durante o ditado para a gravação; uma falha no último trecho não apaga o que já tinha sido transcrito; trocar de modelo duas vezes rápido não deixa um carregamento velho vencer; um download interrompido não deixa arquivo pela metade no disco; e "música" ou "risos" ditados de propósito ficam no texto, só a nota de som entre colchetes some; e um arquivo que só tem zumbido ou silêncio é recusado em vez de virar uma frase inventada.
- O motor de voz (whisper.cpp) passa a ser compilado para uma base portátil de processador (AVX2) em vez de só para a máquina que compila; antes, o app gerado numa máquina mais nova podia fechar com "instrução ilegal" num computador mais antigo, como aconteceu na CI.


### Adicionado

- Voz local (fase 3 do plano): crate `qn-voice` com whisper-rs 0.16 e detecção de voz Silero; ditado pelo microfone (cpal) com o texto entrando no cursor a cada pausa; transcrição de arquivo de áudio em memória (symphonia) com marcas de tempo; três modelos baixados sob demanda e conferidos por SHA-256; janela **Voz** e botões na barra da nota.
- Job de CI `voz`, que transcreve uma amostra de domínio público com o modelo de verdade, confere que um minuto de fala é transcrito em menos de um minuto sem placa de vídeo e imprime os checksums fixados no código.
- Fase 11 no plano de maturidade: modelos de página, novos tipos de nota, IA na escrita, servidor MCP e CLI para agentes.
- Preparação pós-quântica na fase 10 do plano, pelos princípios da declaração 1 do CIRG: envelopes híbridos X25519 + ML-KEM-1024, assinaturas Ed25519 + ML-DSA-87, identificador de algoritmo e reserva SLH-DSA.
- Skill Material 3 Expressive em `.claude/skills/material-expressive-skill/` (MIT, cópia do commit ed134a1 de asimawdah/material-expressive-skill), como guia de design da interface.

### Mudado

- O plano previa transcrever áudios anexados à nota; como o app ainda não tem anexos, a transcrição lê um arquivo escolhido pelo usuário e guarda só o texto.

### Corrigido

- O Whisper escrevia notas de som como "[Som de fundo]" quando só ouvia ruído; agora esses tokens são suprimidos e uma nota de som sozinha é descartada.
- Correções da revisão do PR 15: ditado no fim de um bloco vira parágrafo próprio; nota só de leitura não recebe o texto e o app avisa; fechar a nota para o ditado; falha no último trecho não descarta o que já foi transcrito; a troca rápida de modelo não deixa um carregamento velho vencer; download interrompido apaga o arquivo `.part`; "música" e "risos" sem colchetes ficam no texto; áudio sem nenhum trecho acima do limiar de silêncio não chega ao Whisper, que inventava "E aí" num zumbido.
- O whisper.cpp era compilado com `-march=native`, e um binário feito numa máquina com AVX-512/AMX morria com SIGILL em outra (aconteceu na CI, com o cache de outro runner); `.cargo/config.toml` agora define `GGML_NATIVE=OFF` (base AVX2), e a chave do cache da CI mudou para descartar os objetos antigos.

## [v0.3.0] - 2026-11-30

### Em linguagem simples

#### Ajustes

- Fase 2 do plano: a busca acha notas pelo sentido, não só pelas palavras. "Hipertensão" encontra a nota que fala em "pressão alta". O botão **Busca por sentido**, no topo da barra lateral, baixa o modelo uma vez (multilingual-e5-small, licença MIT, cerca de 490 MB), confere cada arquivo pelo SHA-256 fixado no código e liga a busca. Os resultados achados só pelo sentido aparecem com o selo "por sentido".
- O modelo roda neste computador, em Rust puro (candle). Os trechos e os vetores ficam dentro do cofre SQLCipher, cifrados como as notas; um teste confere que nem o texto nem os números aparecem legíveis no arquivo.
- As notas são indexadas em segundo plano, em lotes, só as que mudaram. O cofre fica preso no máximo dezenas de milissegundos por vez (53 ms no teste com 10 mil notas), então a interface não trava. Uma nota editada enquanto era indexada não recebe vetores velhos: ela volta para a fila.
- A barra de busca junta as duas listas, por palavra e por sentido, com *reciprocal rank fusion*: uma nota no topo das duas vem primeiro, e uma achada só pelo sentido ainda aparece.
- Mudança em relação ao plano: em vez do fastembed com ONNX e do sqlite-vec, o modelo roda no candle e os vetores ficam numa tabela comum, comparados um a um em Rust. O motivo é que o projeto proíbe código `unsafe` e extensões em C carregadas no SQLite; a comparação um a um é exata e leva poucos milissegundos no tamanho de um cofre pessoal. O adaptador do Rig fica para a fase 4.
- CI nova: um job baixa o modelo na revisão fixada, confere os hashes e testa a busca por sinônimo com o modelo de verdade.
- Plano: entra a fase 10, uma auditoria da criptografia ponta a ponta depois da aba Científico, com um teste que procura texto em claro em tudo o que sai do aparelho e uma tela que mostra o que o servidor recebe.
- Correções da revisão: a lista por sentido deixa de fora as notas na lixeira antes de ordenar, então uma nota longa apagada não empurra mais uma nota viva para fora; apagar uma nota de vez também tira os vetores dela da memória; um modelo que termina de carregar depois de ser apagado é descartado; se a preferência não puder ser gravada, o app avisa em vez de dizer que deu certo; e um erro de download some da janela quando a nova tentativa funciona.


### Adicionado

- Busca por sentido (fase 2 do plano): modelo multilingual-e5-small baixado sob demanda, conferido por SHA-256 e rodado em Rust puro; trechos e vetores guardados cifrados no cofre (migração 5); indexação em segundo plano só do que mudou; busca híbrida por palavra e por sentido com reciprocal rank fusion; botão "Busca por sentido" e selo "por sentido" nos resultados.
- Job de CI que testa a busca por sinônimo com o modelo de verdade, na revisão fixada do modelo (commit 614241f no Hugging Face).
- Fase 10 no plano de maturidade: auditoria da criptografia ponta a ponta depois da aba Científico.

### Corrigido

- Lista por sentido: notas na lixeira saem antes da ordenação, e cada nota entra com o seu melhor trecho, sem teto de trechos que expulse notas vivas.
- Apagar uma nota de vez (ou pelo manifesto do Sync) tira os vetores dela do cache em memória.
- Um carregamento do modelo que termina depois de "Apagar o modelo" é descartado.
- Falha ao gravar a preferência da busca por sentido é informada ao usuário.
- A janela da busca por sentido limpa o erro de uma ação quando a tentativa seguinte funciona.
- Clippy do Rust 1.100: `as_chunks` no lugar de `chunks_exact`.

### Mudado

- O plano previa fastembed com ONNX e sqlite-vec; a implementação usa candle e uma tabela comum com comparação exata em Rust, porque o projeto proíbe `unsafe` e extensões em C no SQLite.

## [v0.2.9] - 2026-11-30

### Em linguagem simples

#### Ajustes

- Fase 0 do plano: Dockerfile do servidor de sincronização e um compose com Postgres em `deploy/`, com o passo a passo para subir no Dokploy da VPS ([deploy/README.md](deploy/README.md)). O servidor e o banco sobem saudáveis e as notas ficam guardadas no Postgres.
- Fase 1 do plano: README em [inglês](README.en.md), [espanhol](README.es.md) e [chinês](README.zh-CN.md), com uma barra de idiomas no topo. O português continua sendo a referência.
- Fase 9 no plano: a aba Científico, para depois das fases de IA, com ficha e resumo estruturado de artigos pela IA local, ícones abertos (MIT, ISC e CC0) e cores nas pastas e capas em Quarkdown.
- CI nova: monta a imagem do servidor e sobe o compose a cada mudança no servidor, e avisa (sem falhar) quando o README em português muda e as traduções ficam para trás.


### Adicionado

- Ambiente de teste do servidor de sincronização em `deploy/`: Dockerfile, compose com Postgres e guia para o Dokploy (fase 0 do plano).
- README em inglês, espanhol e chinês, com barra de idiomas (fase 1 do plano).
- Fase 9 no plano de maturidade: aba Científico, com ficha e resumo estruturado de artigos pela IA local, ícones abertos e cores nas pastas e capas em Quarkdown.
- CI que monta a imagem do servidor e sobe o compose, e aviso de tradução atrasada quando o README em português muda.

## [v0.2.8] - 2026-11-30

### Em linguagem simples

#### Ajustes

- Novo [plano de maturidade](docs/PLANO-DE-MATURIDADE.md): o caminho em nove fases até o app ficar pronto para ser aberto, com ambiente de teste numa VPS, README em inglês, espanhol e chinês, busca semântica, voz local com Whisper, perguntas às notas, memória do agente, app em quatro idiomas e um portão de abertura.
- Dois diagramas novos: a arquitetura da IA local (`docs/diagrams/ia-local.png`) e o mapa das fases (`docs/diagrams/plano-maturidade.png`).
- Só documentação: nenhum código do app mudou nesta versão.


### Adicionado

- Plano de maturidade em `docs/PLANO-DE-MATURIDADE.md`: ambiente de teste na VPS, README em quatro idiomas, IA local, voz com Whisper, internacionalização do app e portão de abertura.
- Diagramas da arquitetura da IA local e das fases do plano.

## [v0.2.7] - 2026-11-30

### Em linguagem simples

#### Ajustes

- Badges no topo do README: estado da CI e da verificação de segurança, versão, licenças, conhecimento zero e as tecnologias principais, mais uma linha de atalhos.
- Documentos padrão do GitHub: `CONTRIBUTING.md`, `SECURITY.md`, `SUPPORT.md`, `CODE_OF_CONDUCT.md` e `CHANGELOG.md`, apresentados na seção [Contribuir, segurança e suporte](README.md#contribuir).
- Formulários de issue para bug e melhoria (sem issue em branco, com o caminho do relato privado de segurança), modelo de pull request com lista de conferência e `CODEOWNERS`.


### Adicionado

- Documentos padrão do repositório: `CONTRIBUTING.md`, `SECURITY.md`, `SUPPORT.md`, `CODE_OF_CONDUCT.md` e este `CHANGELOG.md`.
- Modelos de issue (bug e melhoria), modelo de pull request e `CODEOWNERS`.
- Badges no topo do README e seções de contribuição, segurança e suporte.

## [v0.2.6] - 2026-11-30

### Em linguagem simples

#### Bugs

- Gerar uma frase de recuperação nova fazia a senha parar de abrir o cofre: a senha fica presa à versão do cabeçalho, e a frase nova subia a versão sem prender a senha de novo. Agora gerar a frase pede a senha atual e a prende à versão nova. Uma senha errada é recusada antes de gravar qualquer coisa e conta para a mesma espera da porta de entrada. Nenhum botão do app usava essa função ainda, então nenhum cofre foi afetado.


### Corrigido

- Gerar uma frase de recuperação nova não faz mais a senha parar de abrir o cofre. ([#9](https://github.com/Thedocwhocode/Quark-Notes/pull/9))

## [v0.2.5] - 2026-11-30

### Em linguagem simples

A primeira varredura completa no GitHub achou dois pontos que já estavam na `main` antes do plugin de segurança, e a revisão automática deste PR achou mais quatro no código da v0.2.3 e da v0.2.4.

#### Bugs

- O app procurava o motor do Quarkdown em três lugares, inclusive numa variável de ambiente e numa pasta de desenvolvimento, mesmo no build de produção. Agora o build de produção só usa o motor que o instalador põe ao lado do app; os outros dois caminhos ficam só no build de desenvolvimento.
- O exemplo que gera o cofre das capturas lê a pasta de saída da linha de comando. É uso legítimo, sem decisão de segurança; ficou marcado com o motivo, para o Semgrep não acusar de novo.
- Atrás de um proxy, o servidor lia o primeiro campo do cabeçalho de endereço, que o próprio cliente pode escrever. Assim dava para trocar de endereço a cada pedido e escapar dos limites de login e de conexão. Agora vale só o último campo, o que o proxy acrescenta.
- Com o cofre aberto em duas janelas, a janela aberta antes ainda aceitava a senha antiga para trocar de senha, e gravava por cima a troca feita na outra. Agora a troca confere a senha no cabeçalho que está no disco e se constrói em cima dele.
- O portão local passava como "sem parâmetros de teste" quando o `cargo tree` falhava. Agora a falha do `cargo tree` derruba o portão.
- O teste de que frases de recuperação erradas contam para a espera usava uma frase inválida, que nem chega a contar. Agora usa uma frase válida de outro cofre e confere que a espera começa.


### Corrigido

- O build de produção só usa o motor do Quarkdown instalado ao lado do app.
- Atrás de um proxy, o servidor lê só o último campo do cabeçalho de endereço.
- Uma janela aberta antes não aceita mais a senha antiga depois de uma troca de senha.
- O portão local cai quando o `cargo tree` falha. ([#8](https://github.com/Thedocwhocode/Quark-Notes/pull/8))

## [v0.2.4] - 2026-11-30

### Em linguagem simples

#### Ajustes

- Teste de penetração da criptografia e do servidor de sincronização: 32 testes de ataque (adulteração, repetição, volta de cabeçalho antigo, rebaixamento do Argon2, envelopes e épocas forjados, logins repetidos, quadros hostis), todos barrados. Detalhes em [Teste de penetração](docs/SEGURANCA.md#teste-de-penetração).
- Os três scanners agora também rodam no GitHub, em todo pull request, na `main` e toda segunda.
- O portão confere que o parâmetro de teste do Argon2 não entra no build do app nem no do servidor.

#### Bugs

- A varredura do histórico com o TruffleHog falhava quando o repositório era uma worktree do git. Agora monta o banco comum do git.

#### Ficou para depois

- Rodar Semgrep e Trivy daqui: o Docker Hub recusou baixar as imagens (limite de downloads). A primeira varredura completa sai pelo workflow do GitHub.


### Adicionado

- Teste de penetração local da criptografia e do servidor: 32 ataques, todos barrados.
- TruffleHog, Semgrep e Trivy rodando no GitHub em todo pull request. ([#7](https://github.com/Thedocwhocode/Quark-Notes/pull/7))

## [v0.2.3] - 2026-11-30

### Em linguagem simples

#### Ajustes

- Três verificações de segurança como ganchos do git, cada uma num contêiner com versão fixa: TruffleHog procura segredos no commit, Semgrep procura código perigoso e Trivy procura dependências com falha conhecida no push. Detalhes em [Verificação de segurança](docs/SEGURANCA.md#verificação-de-segurança).
- README com capturas reais das telas novas de entrada: senha fraca, senha boa, troca de senha e espera depois de erros.

#### Bugs

- O medidor de força da senha subia por cima da dica quando ela ocupava três linhas. Agora fica logo abaixo da dica.
- O login da v0.2.2 tinha sido mesclado na branch das correções, e não na `main`. Este PR o leva para a `main`.
- Uma senha fraca escrita com letras de largura total (como ｐａｓｓｗｏｒｄ) passava na nota de força, mas virava a senha comum na hora de abrir o cofre. Agora a nota é dada à senha já normalizada (NFKC), igual à que deriva a chave.
- Se o relógio do computador voltasse no tempo durante a espera, a espera recomeçava do zero e podia durar mais que o devido. Agora conta a partir da nova hora sem passar do tempo restante.
- Duas tentativas erradas ao mesmo tempo podiam contar como uma só. Agora entram na fila e todas contam.
- No servidor, uma enxurrada de endereços novos fazia o limitador varrer a tabela inteira a cada conexão. Agora varre no máximo uma vez a cada 10 segundos.
- Se o app não conseguisse avaliar a senha, a tela a dava como boa. Agora mostra que não conseguiu, mantém o botão travado e tenta de novo sozinha.
- A tela guardava uma cópia da senha depois de o campo ser apagado. Agora descarta.


### Adicionado

- Plugin de segurança com TruffleHog, Semgrep e Trivy em contêineres de versão fixa. ([#5](https://github.com/Thedocwhocode/Quark-Notes/pull/5))
- Capturas reais das telas de entrada no README. ([#6](https://github.com/Thedocwhocode/Quark-Notes/pull/6))

### Corrigido

- Senha fraca com letras de largura total, tentativas simultâneas e relógio que volta durante a espera. ([#6](https://github.com/Thedocwhocode/Quark-Notes/pull/6))

## [v0.2.2] - 2026-11-30

### Em linguagem simples

#### Ajustes

- Senha nova com pelo menos 12 caracteres e força mínima 3 de 4 (zxcvbn), com medidor na tela que usa a mesma regra do Rust.
- Botão de mostrar e esconder a senha, e preenchimento automático correto (senha nova ou atual) para gerenciadores de senha.
- Depois de 5 erros na senha ou nas 24 palavras, uma espera que dobra de 30 s até 15 min e sobrevive a reiniciar o app.
- Trocar a senha pelo menu lateral, pedindo a atual; as 24 palavras continuam as mesmas.
- No servidor, tetos por endereço para conexões, logins com assinatura falsa, contas novas e buscas de vínculo.

#### Bugs

- Um aviso do clippy em um teste do núcleo quebrava o portão local.


### Adicionado

- Senha nova com força mínima, espera crescente depois de erros e troca de senha. ([#4](https://github.com/Thedocwhocode/Quark-Notes/pull/4))
- Limites por endereço no servidor de sincronização.

## [v0.2.1] - 2026-11-30

### Em linguagem simples

#### No aparelho

- Uma revogação chegava e se perdia se a nota estivesse fora dos alvos ativos. Agora fica marcada mesmo assim.
- Edições que não podiam sair (nota só de leitura, presa atrás de uma chave nova, não seguida) ocupavam o lote e travavam as de outras notas. Agora a fila é lida em páginas e só conta o que de fato sai.
- Remover um membro, gerar a chave nova e enfileirar a época viraram uma operação só: ou acontece tudo, ou nada.
- Aceitar um convite grava a nota, a chave e o dono juntos, numa transação. Antes, uma falha no meio deixava uma nota compartilhada sem dono, que passava por nota sua.
- Uma nova tentativa de aceitar um convite agora refaz também a entrada da nota no índice, caso ela tenha sido a parte que falhou.
- O convite e a resposta são marcados juntos, no fim do aceite.
- Uma nota só de leitura não aceita mais importação.
- Compartilhar ou compactar que falham devolvem as edições que tinham reservado; compactar recusa nota inexistente.
- Convites antigos (protocolo 1) voltaram a abrir; o contexto dos novos continua coberto pela assinatura.

#### No servidor

- O aviso de revogação passa a ser ouvido antes do aparelho se registrar; se o canal atrasa ou fecha, a sessão cai (falha fechado).
- A checagem de escrita e a gravação acontecem na mesma vez do documento que `Grant` e `Revoke`, sem brecha para uma troca de papel no meio.
- A recusa de uma escrita é enviada depois de liberar essa vez. Antes, um cliente que não lia as respostas podia segurar o documento para todos.
- Ao se inscrever num documento, o canal ao vivo e a leitura de acesso acontecem na mesma vez do documento. Antes, revogar e devolver o acesso nesse intervalo podia cortar as atualizações ao vivo.
- Os canais de convites e de conta são inscritos com o mapa travado, sem corrida com a limpeza periódica.

#### Ficou para depois, de propósito

- A varredura das edições pendentes recomeça do início a cada ciclo. Só atrapalha com mais de 16 mil edições presas na frente de uma que pode sair; um cursor que dá a volta resolveria, ao custo de mandar edições de uma nota fora de ordem.


### Corrigido

- Correções da revisão automática do PR #2, no aparelho e no servidor. ([#3](https://github.com/Thedocwhocode/Quark-Notes/pull/3))

## [v0.2] - 2026-11-30

### Em linguagem simples

A v0.1 deixou uma lista honesta de pontos "para depois". Esta versão resolve
quase todos:

| Ponto da v0.1 | Como ficou na v0.2 |
|---|---|
| Quem era removido de uma nota continuava lendo o que vinha depois | Troca de chave ao descompartilhar, com épocas assinadas pelo dono |
| Contatos eram só um código hexadecimal | Impressão digital, verificação TOFU e **nome escolhido por você** |
| Um convite antigo podia ser reapresentado | Convites já vistos ficam registrados (anti-replay) e o cabeçalho tem geração anti-rollback |
| Todo compartilhamento dava poder de edição | Papéis de leitor e editor, validados no núcleo e no servidor |
| O histórico do CRDT só crescia | Compactação do histórico no servidor, a partir de uma base |
| Aparelho perdido continuava com acesso | Lista de aparelhos e revogação assinada pela identidade da conta |
| O servidor só era testado contra Postgres | A CI testa também contra o pgrust |
| Senhas ficavam na memória | `zeroize` em senhas e chaves derivadas |
| Desfazer no quadro quebrava após uma mudança remota | Pilha de desfazer que respeita mudanças de outros aparelhos |
| O botão de compartilhar sumia em janelas estreitas | Botão fixo à direita da barra e no canto do quadro; a barra rola por dentro |
| A lista de notas mostrava marcação crua (`.box`, linhas de tabela) | Resumo em texto limpo, sem código, fórmulas ou chamadas de bloco |
| O editor pintava corpos de chamadas indentados como código | Regra de bloco indentado removida, como no motor |
| O convite continuava aberto depois de respondido | A caixa de convites fecha sozinha quando não sobra nenhum |

Ficaram para uma próxima versão, de propósito:

- **OPAQUE.** Não se aplica aqui: o login entre aparelhos já usa identidades Ed25519 e nenhuma senha chega ao servidor.
- **LISTEN/NOTIFY no relay.** Só faz falta com vários processos de servidor; hoje um hub em memória basta.
- **Rotação da chave mestra.** Exige recifrar o cofre inteiro; entra junto com a troca de senha.
- **Anexos cifrados.** Imagens e PDFs dentro das notas, com chave por arquivo.
- **Nomes de aparelhos.** Hoje a lista mostra o identificador; um nome legível ("notebook do trabalho") é o próximo passo natural.


### Adicionado

- Protocolo 2: troca de chave ao descompartilhar, papéis de leitor e editor, revogação de aparelhos e nomes de contatos. ([#2](https://github.com/Thedocwhocode/Quark-Notes/pull/2))

## [v0.1] - 2026-11-30

### Adicionado

- Cofre cifrado, motor Quarkdown em Rust, quadro infinito e sincronização com conhecimento zero. ([#1](https://github.com/Thedocwhocode/Quark-Notes/pull/1))

[v0.3.0]: https://github.com/Thedocwhocode/Quark-Notes/compare/268bac3...main
[v0.2.9]: https://github.com/Thedocwhocode/Quark-Notes/compare/30cb4ac...268bac3
[v0.2.8]: https://github.com/Thedocwhocode/Quark-Notes/compare/5963743...30cb4ac
[v0.2.7]: https://github.com/Thedocwhocode/Quark-Notes/compare/d9d03cb...5963743
[v0.2.6]: https://github.com/Thedocwhocode/Quark-Notes/pull/9
[v0.2.5]: https://github.com/Thedocwhocode/Quark-Notes/pull/8
[v0.2.4]: https://github.com/Thedocwhocode/Quark-Notes/pull/7
[v0.2.3]: https://github.com/Thedocwhocode/Quark-Notes/pull/6
[v0.2.2]: https://github.com/Thedocwhocode/Quark-Notes/pull/4
[v0.2.1]: https://github.com/Thedocwhocode/Quark-Notes/pull/3
[v0.2]: https://github.com/Thedocwhocode/Quark-Notes/pull/2
[v0.1]: https://github.com/Thedocwhocode/Quark-Notes/pull/1
