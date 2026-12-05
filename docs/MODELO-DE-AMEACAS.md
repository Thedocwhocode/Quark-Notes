# Modelo de ameaças do Quark Notes

Primeira entrega da [fase 10 do plano](PLANO-DE-MATURIDADE.md#fase-10--auditoria-da-criptografia-ponta-a-ponta):
quem pode tentar ler as suas notas, o que cada um consegue ver hoje e o que ainda
falta fechar. Cada afirmação aponta para o código que a sustenta, para que qualquer
pessoa possa conferir. Escrito a partir do código da v0.9.17 (dezembro de 2026).

## A ideia em uma imagem

Pense num cofre de banco com caixas individuais. O banco (o servidor do Sync) guarda
as caixas, sabe quantas são, quando cada uma foi aberta e quem tem acesso a qual, mas
não tem a chave de nenhuma. Um modelo de ameaças é a lista honesta de quem pode
tentar abrir uma caixa: o próprio banco, um ladrão que leva o cofre inteiro, alguém
que rouba a sua bolsa com a chave dentro, um parente a quem você emprestou uma cópia.
Para cada um, a pergunta é a mesma: **o que ele consegue ver, e o que não consegue?**

## O que está sendo protegido

| Ativo | Onde vive |
|---|---|
| Texto, títulos e quadros das notas | No aparelho, dentro do `notes.db` (SQLCipher); no servidor, só como atualizações cifradas com a chave da nota |
| PDFs e outros anexos | Em pedaços cifrados com uma chave por arquivo (`crates/qn-crypto/src/asset.rs`) |
| Vetores da busca semântica, transcrições de voz, conversas e lembranças do agente | Dentro do `notes.db`; conversas e lembranças são notas de tipo próprio (`crates/qn-core/src/memory.rs`) |
| Nomes de pastas, nomes de anexos, DOIs, modelos de capa | No manifesto, cifrado com uma chave derivada da chave mestra (`crates/qn-crypto/src/sync.rs`, `ManifestKey`) |
| Chave mestra, identidade e chaves das notas | Só na memória enquanto o cofre está aberto; no disco e no servidor, sempre embrulhadas |
| Senha e 24 palavras | Nunca gravadas; a senha passa pelo Argon2id e é apagada da memória (`crates/qn-crypto/src/vault.rs`) |

## Quem pode atacar

Cada linha é um atacante diferente. "Vê" quer dizer o que ele obtém sem quebrar a
criptografia; "não vê" é o que exigiria quebrar XChaCha20-Poly1305, X25519, Ed25519 ou
adivinhar a senha contra o Argon2id.

| Atacante | Vê | Não vê |
|---|---|---|
| **Operador do servidor do Sync** | Quais contas existem, os aparelhos de cada uma, quantos documentos cada conta tem, o tamanho e a hora de cada atualização, quem é membro de qual documento e com que papel, quem mandou convite para quem (tabelas em `crates/qn-sync-server/src/pg.rs`) | Títulos, textos, quadros, anexos, nomes de pastas, chaves. Não consegue forjar um convite (assinado com Ed25519) nem mover uma atualização para outra nota (dados associados ligam nota, versão da chave e id da atualização) |
| **Quem rouba o banco do servidor** | O mesmo que o operador, uma única vez | O mesmo que o operador. O cabeçalho do cofre guardado lá vai selado com uma chave derivada das 24 palavras, então nem dá para tentar adivinhar a senha a partir dele (`LinkSecret` em `vault.rs`) |
| **Quem escuta a rede** | Com `wss://`, só o endereço do servidor e o volume de tráfego. Com `ws://`, que o app só aceita em `localhost` ou rede privada, também as mensagens do protocolo, que já são cifradas por dentro (`crates/qn-core/src/sync.rs`) | Conteúdo, em qualquer dos dois casos |
| **Quem rouba o notebook desligado** | Os arquivos do cofre: `notes.db` cifrado, `vault.json` com as chaves embrulhadas, o contador de erros de senha. Os modelos de IA baixados. Arquivos que você mesmo salvou em Downloads | Nada do conteúdo sem a senha ou as 24 palavras. Cada tentativa de senha custa 64 MiB e 3 passadas de Argon2id, acima do mínimo da OWASP; o app também espera entre tentativas, mas quem copiou o arquivo não passa por essa espera |
| **Quem usa o notebook ligado, com o cofre aberto** | Tudo o que você vê. Um programa malicioso no mesmo usuário pode ler a memória do app e dos processos auxiliares (modelo local, motor do Quarkdown) | Nada fica protegido contra quem já controla o aparelho aberto; trancar o cofre apaga as chaves da memória do núcleo em Rust (`apps/desktop/src-tauri/src/backend.rs`, `lock`) |
| **Quem recebe uma nota compartilhada** | A nota inteira e todo o seu histórico: desde a v0.9.23 o convite leva também as versões antigas da chave, cada uma lacrada sob a mais nova (`NoteKey::seal_older`), como em qualquer documento compartilhado. Quem é convidado de novo depois de uma remoção recebe também as versões do tempo em que esteve fora, ou seja, lê o que foi escrito nesse intervalo. Numa nota que trocou de chave algumas centenas de vezes, o convite leva só as versões mais recentes que cabem no limite do servidor para um envelope (64 KiB), e a parte mais antiga do histórico fica de fora | Outras notas, a sua chave mestra, o seu manifesto. O servidor pode tirar do convite as chaves antigas (a pessoa só não lê o histórico), mas não pode trocá-las nem forjá-las: o convite inteiro é recusado antes de gravar qualquer coisa |
| **Ex-membro, depois de removido** | O que já tinha recebido até a remoção | Edições feitas depois da remoção: a nota troca de chave, o envelope novo não leva o nome dele (`crates/qn-crypto/src/epoch.rs`), e cada editor só envia edições depois de ler a troca. O limite que resta é o do achado 12 |
| **Provedor de IA na nuvem, só se você ligar** | Tudo o que a tarefa pedida envia: a pergunta e até seis trechos das notas, a nota inteira para traduzir ou desenhar, o texto das primeiras páginas de um PDF (`crates/qn-ask/src/cloud.rs`) | Notas que nenhuma tarefa enviou. Com a nuvem desligada, nenhuma tarefa de IA envia conteúdo para fora: o modelo local roda num processo próprio, ligado ao app só por um socket privado |
| **Crossref, OpenAlex, GROBID e Hugging Face** | Crossref e OpenAlex: o DOI que você pediu para buscar, a cada clique. GROBID: as duas primeiras páginas do PDF, só no servidor que você configurou e confirmou pelo nome. Hugging Face: qual modelo foi baixado e de qual endereço | Qualquer outro conteúdo |

## O que já está bem resolvido

Estes pontos foram conferidos no código e não pedem mudança:

- **Um nonce novo de 192 bits por mensagem**, sorteado pelo sistema operacional, de
  modo que aparelhos que ficam semanas desconectados nunca repetem nonce
  (`crates/qn-crypto/src/aead.rs`).
- **Dados associados em tudo:** cada texto cifrado carrega, sem ambiguidade, a nota,
  a versão da chave e o tipo de conteúdo; um pedaço de anexo carrega também a sua
  posição e o total de pedaços (`aad` em `crates/qn-crypto/src/lib.rs`, `asset.rs`).
- **Chaves separadas por função:** a chave mestra só entra no HKDF; notas, anexos,
  manifesto, banco local e identidade usam subchaves diferentes (`keys.rs`).
- **Cabeçalho do cofre com MAC e número de geração:** num aparelho que já registrou
  uma geração mais recente, um servidor que devolva um cabeçalho antigo, ainda aberto
  por uma senha vazada, é recusado (`vault.rs`). Um aparelho novo ainda não tem
  geração registrada, mas também não herda a senha de um cabeçalho antigo (achado 13,
  fechado na v0.9.20).
- **Limites no Argon2id:** um cabeçalho adulterado não consegue nem enfraquecer a
  derivação (os parâmetros entram nos dados associados) nem travar o app com
  gigabytes de memória (teto em `KdfParams`).
- **Convites autenticados:** o envelope usa dois Diffie-Hellman, como o modo Auth do
  HPKE, recusa pontos de ordem baixa e é assinado; quem abre precisa dizer de quem
  espera o convite (`share.rs`).
- **Chaves apagadas da memória:** `Key32` usa `zeroize` e compara em tempo constante;
  as chaves de X25519 e Ed25519 vêm de bibliotecas que também se apagam ao sair. Desde
  a v0.9.20, também as cópias intermediárias, a frase de recuperação interpretada e o
  comando que entrega a chave ao SQLCipher. Desde a v0.9.21, o que o SQLite copia por
  conta própria também é apagado (`cipher_memory_security` ligado, cache de 512 KiB), e
  o limite de despejo de memória fica em zero no app e nos programas que ele inicia,
  quando o sistema aceita a mudança (se recusar, o app avisa no registro e o limite não vale)
  (achado 14, [revisão das primitivas](REVISAO-DAS-PRIMITIVAS.md)). Quando o sistema
  entrega as quedas a um coletor (`core_pattern` com pipe, como systemd-coredump ou
  apport), quem decide o que guardar é o coletor: o app em si segue protegido por se
  marcar como não despejável (se o sistema recusar a marcação, o app avisa no registro), mas os programas que ele inicia ficam a critério do coletor.
- **Disco cifrado para o que precisa ir ao disco:** desde a v0.9.21, todo arquivo que o
  app precise deixar no disco por um tempo passa pelo `qn-disco`, cifrado com uma chave
  que só existe na memória da sessão; a janela não guarda perfil de navegador no disco,
  e as cópias sem cifra que você salva fora do cofre (PDF em Downloads, referências
  exportadas) só saem depois de um aviso. A seleção do quadro copiada para a área de
  transferência ainda sai sem aviso (achado 10).
- **Nada em arquivo temporário:** voz, busca semântica e motor do Quarkdown trabalham
  só em memória; o modelo local recebe o texto por um socket numa pasta `0700`, que é
  apagada ao fechar (`crates/qn-ask/src/sidecar.rs`).
- **Janela sem rede:** a política de segurança da janela só permite falar com o
  próprio app, e o front-end não grava nada em `localStorage` nem em `IndexedDB`.

## Achados

Cada achado tem gravidade (alta, média, baixa ou informativa) e a entrega da fase 10
que o fecha. Nenhum deixa o servidor, sozinho, ler o seu conteúdo. Os que expõem
alguma coisa exigem um servidor desonesto trabalhando junto com quem é ou foi membro
de uma nota, ou acesso ao aparelho aberto. O achado 15, fechado na v0.9.22, deixa uma
janela menor que não depende do servidor: tirar alguém exige conexão, mas, se a conexão
cair antes de a remoção chegar ao servidor, os outros aparelhos do dono só a recebem
quando esse aparelho volta a se conectar, e até lá uma troca de chave feita num deles
ainda inclui a pessoa. Os de gravidade média são lugares onde a
garantia depende de confiar no servidor ou onde um dado apagado ainda existe.

| # | Achado | Gravidade | Onde | Entrega que fecha |
|---|---|---|---|---|
| 1 | **Fechado na v0.9.24.** **O papel de leitor é garantido pelo servidor, não pela criptografia.** Leitor e editor recebem a mesma chave da nota; quem impede o leitor de gravar é o servidor, ao conferir o papel antes de aceitar a atualização. Um servidor desonesto, ou um leitor que conte com a ajuda dele, consegue publicar edições que os outros aparelhos aceitam | Média | `crates/qn-sync-server/src/conn.rs` (`Need::Write`); atualizações não são assinadas por quem escreveu | Fechado: cada edição sai assinada pelo autor (`crates/qn-crypto/src/signed.rs`, `sign_edit`/`open_signed`), e a de um editor leva a carteirinha do dono para aquela nota, versão da chave e editor (`EditorPass`). A carteirinha chega no convite e na troca de chave (`KeyEpoch::create_signed`, lacrada sob a chave nova); a nota passa a aceitar só edições assinadas a partir de `signed_from`, que só se aprende de fontes assinadas pelo dono (nota criada agora, época marcada `signed`, convite, manifesto). Mudar o papel de alguém troca a chave, também quando o rebaixamento vem de um novo convite como leitor; essa troca fica devida até o servidor guardar a época, e é refeita por cima de uma época concorrente de outro aparelho do dono; um convite ainda a caminho, selado de novo sob uma chave mais nova, nunca leva mais que o papel atual da pessoa; um convite para uma nota já presente só vale se vier do dono dela; uma nota compartilhada antiga passa a uma chave assinada na primeira sincronização do dono, depois de ler a lista de membros da conta (`crates/qn-core/src/edits.rs`, `signing_owed`). Testes `a_reader_holding_the_note_key_cannot_write_as_an_editor`, `signed_edits_fail_closed` (teste de propriedade em `crates/qn-crypto/tests/propriedades.rs`), `a_note_made_now_takes_only_edits_its_owner_allowed` e o ponta a ponta `a_reader_and_a_dishonest_server_cannot_slip_an_edit_into_a_note`. Restam dois casos, ambos com o servidor desonesto: quem tem uma chave de antes da troca para a chave assinada (um leitor recebe as chaves antigas desde a v0.9.23) ainda pode acrescentar uma edição sem assinatura sob essa chave, e um ex-editor pode acrescentar uma edição sob uma chave para a qual tinha carteirinha. Um servidor honesto recusa as duas (`Stale`, protocolo 3). Aparelhos com versão anterior do app deixam de receber as edições novas até serem atualizados |
| 2 | **Fechado na v0.9.45.** **Apagar para sempre não apaga no servidor.** O protocolo não tem mensagem de apagar; as cópias cifradas da nota e dos anexos ficam lá | Média | `crates/qn-sync-proto/src/msg.rs` | Fechado: o protocolo 5 tem `ClientMsg::DeleteDoc`. O aparelho que apaga uma nota própria para sempre pede ao servidor que apague o documento dela e o de cada anexo, depois que o manifesto que a tira da lista chegou lá inteiro (um aparelho da conta que estava offline encontra a remoção no servidor quando volta, mesmo que o documento já tenha sido apagado); o pedido fica guardado no cofre (`pending_deletes`), gravado na mesma transação que a mudança do manifesto, e volta a cada conexão até o servidor responder. `Deleted` o tira da fila; `Forbidden` (não é do dono) ou `NotFound` também o descartam, sem nova tentativa. Com o Sync pausado o pedido continua devido; cada pedido guarda o servidor a que pertence, e depois de uma mudança de servidor espera a volta ao antigo em vez de ir ao novo (a mudança deixa no servidor antigo tudo o que o cofre tinha lá, como antes). Só o dono apaga; o servidor apaga o registro inteiro, os membros e os envelopes de convite daquela nota gravados desde a v0.9.45 (os gravados antes não têm a coluna que liga o envelope ao documento e ficam, só com conteúdo cifrado), e guarda uma lápide (o id do documento e o dono, os dois já pseudônimos) para recusar um aparelho que volte com edições feitas offline e tente criar o documento de novo. Quem recebeu a nota fica com a cópia que tinha, só para leitura, como em qualquer remoção, também quando estava offline e só descobre na conexão seguinte. O app nunca apaga uma nota porque o servidor disse `Deleted` ou "não existe": só o manifesto tira uma nota. Testes: `crates/qn-sync-client/tests/apagar_no_servidor.rs` (nenhum blob da nota nem do anexo continua no servidor, o laptop que volta não recria o documento), `doc_deleting` em memória e Postgres (o envelope de outra nota fica) e `deleting_a_doc_leaves_nothing_of_it_in_memory`. O histórico do manifesto deixou de guardar a chave embrulhada e o resto da entrada na v0.9.46 (achado 4, entrega 7b) |
| 3 | **Fechado na v0.9.47.** **Conversas guardam o título de notas apagadas** e respostas que citaram essas notas | Baixa (fica cifrado no aparelho) | `crates/qn-core/src/memory.rs` (`ChatSource`) | Fechado: apagar uma nota para sempre, aqui ou em outro aparelho (pelo manifesto), grava na mesma transação a dívida `chat_forgets`, e `settle_chat_forgets` reescreve no lugar cada conversa que a usou: a resposta tirada dela perde o texto, as citações e a fonte daquela nota (`ChatMessage::forgotten`), as outras fontes e as perguntas ficam. Pelo mesmo caminho, uma lembrança esquecida ou editada leva junto o par "lembre que…" e a confirmação da conversa onde foi pedida (`ChatMessage::fact`; um par sem o id, de antes da v0.9.47, é achado pelo texto no aparelho que a esqueceu). A reescrita usa as mesmas chaves das mensagens, então mescla com o que outro aparelho escreveu ao mesmo tempo e chega aos outros pelo Sync; a dívida só sai quando todas as conversas foram reescritas e volta a ser tentada a cada exclusão, sincronização e abertura do cofre. O modelo deixa de ver essas respostas. Fica o histórico de edições da conversa, cifrado, como o de qualquer nota (limpar o histórico de notas e conversas é a entrega 9 da fase 10). Testes em `crates/qn-core/src/memory.rs` (`a_note_deleted_for_good_leaves_the_conversations` e vizinhos) |
| 4 | **Fechado na v0.9.46.** **O histórico do manifesto pode guardar nomes já apagados.** O manifesto é exportado como retrato do Loro, que costuma levar o histórico de edições; nomes de pastas, anexos e DOIs removidos podem continuar lá, cifrados. É uma inferência sobre a biblioteca, a confirmar com teste | Baixa | `crates/qn-core/src/manifest.rs` | Confirmado e fechado: o histórico do Loro guardava sim cada valor já escrito, inclusive de entradas removidas (o mapa de uma entrada só fica desligado, com os valores dentro). Agora, quando uma entrada sai do manifesto (aqui ou numa atualização de outro aparelho), o aparelho reescreve o histórico com cada valor que o manifesto não mostra mais trocado por nulo, de entradas removidas e de campos sobrescritos, confere que o resultado mostra o mesmo e tem as mesmas mudanças, e guarda só esse retrato (`Manifest::scrubbed`, `maybe_compact_manifest`); uma entrada que volta começa do zero. Com o Sync configurado, quando o servidor já guardou tudo o que o aparelho mandou e nada de outro aparelho está por ler, o aparelho manda `Compact` com o retrato limpo e o servidor descarta o registro anterior e o repassa aos outros aparelhos da conta. Um aparelho que ainda tem o histórico inteiro aceita o retrato limpo (as mudanças em comum só podem diferir por valores que a limpeza esqueceria, nunca pelo valor que vence um campo, que seria outro aparelho com o mesmo peer id) e se limpa também. A dívida da limpeza é gravada antes da mudança que a criou, de modo que uma queda no meio não a perde; um cofre de versão anterior é limpo na primeira abertura; uma mudança entregue de novo depois da limpeza é reconhecida e não volta ao disco inteira; e o cursor do manifesto passa sozinho pelas mudanças do próprio aparelho, que o servidor nunca devolve, para a dobra não ficar esperando para sempre. Ficam os ids das entradas, os ids das contas com quem as notas foram compartilhadas e os nomes dos campos; um manifesto maior que `MAX_BASE` é limpo no aparelho, mas não no servidor; o protocolo passou para a versão 6, para que um app v0.9.45 (que grava a base recebida antes de importá-la) não conecte a um servidor que pode guardar uma dobra limpa e deixe de abrir o cofre. Testes: `crates/qn-sync-client/tests/compactar_manifesto.rs` (servidor real: nenhum blob do manifesto de antes da remoção fica no servidor; o laptop e um aparelho ligado depois não têm o nome no histórico) e os testes de `manifest.rs` e `sync.rs` listados no CHANGELOG da v0.9.46 |
| 5 | **Fechado na v0.9.45.** **Fila de envio sem vínculo com a nota:** uma troca de chave pendente sobrevive a uma nota apagada | Baixa | `crates/qn-store/src/schema.rs` (`outbox`) | Fechado: `Store::purge_note` apaga também a fila de envio da nota e as anotações dela em `meta` (`<o quê>:<id da nota>`, `signed-from/` e `editor-pass/`), sem tocar nas de outra nota, nem numa cujo id termina com o dela, tudo ou nada (testes `purging_a_note_drops_its_queue_and_its_meta_only` e `a_purge_that_fails_half_way_keeps_everything`) |
| 6 | **Tratado na v0.9.41.** **Metadados que o servidor deduz:** tamanho exato de cada anexo (o último pedaço não é preenchido), tamanho e hora de cada edição, quantas notas cada conta tem e quem compartilha com quem. Os convites e as trocas de chave vão ao servidor com o id da nota e o papel em claro; como o id é um UUIDv7, ele revela também quando a nota foi criada | Baixa | `asset.rs`, `share.rs`, `crates/qn-core/src/sync.rs` (`ShareContext`), `crates/qn-core/src/lib.rs` (`new_id`) | Tratado: tudo o que é selado para o servidor (edições, estados inteiros, manifesto, títulos de convite) é preenchido até poucos tamanhos (`crates/qn-crypto/src/pad.rs`: 512 bytes, potências de dois até 4 KiB, Padmé acima), e o último pedaço de um anexo também (até um pedaço inteiro quando o arquivo tem vários); notas, pastas e anexos novos têm ids UUIDv4. Medição, custo e decisões em [METADADOS.md](METADADOS.md); teste `crates/qn-sync-client/tests/metadados.rs`. Ficam à vista, de propósito: a hora de cada edição, quantas notas e anexos a conta tem, quem compartilha com quem e o número de pedaços de um anexo; o id da nota, o papel e a hora do convite foram para dentro da parte cifrada na v0.9.50 (entrega 8b2), e as épocas de chave deixaram de levar o id da nota |
| 7 | **Envelopes guardados hoje poderão ser abertos por um computador quântico grande** ("guardar agora, decifrar depois"), porque usam só X25519 | Baixa hoje, cresce com o tempo | `share.rs`, `epoch.rs`, `kem.rs` | Em andamento. **8a, na v0.9.48:** cada identidade tem uma chave ML-KEM-1024 (FIPS 203) derivada da chave mestra, publicada num `KemCard` assinado pela chave Ed25519 do código de compartilhamento (o código e o número de segurança não mudam; o servidor só carrega o cartão). O `ShareEnvelope` ganhou o identificador de algoritmo (`suite`) e o modo híbrido: o segredo ML-KEM entra no HKDF junto com os dois resultados X25519, e o `info` amarra a suíte, a chave ML-KEM e o hash do texto cifrado (como o X-Wing), então abrir exige quebrar as duas famílias. A assinatura cobre a suíte e os campos ML-KEM, o que barra o rebaixamento. Biblioteca: `ml-kem` 0.3.4 da RustCrypto, Rust puro e sem `unsafe` no próprio crate, testada contra o ACVP do NIST e o Wycheproof, mas sem auditoria independente; o desenho híbrido é o que cobre esse risco (uma falha nela ainda deixa o X25519 no caminho), e um teste de vetor conhecido (`the_ietf_example_seed_gives_the_published_public_key`) trava a derivação das chaves. **8b, na v0.9.49 (protocolo 7):** o servidor guarda os cartões como bytes opacos e cada app confere o cartão pela identidade já fixada antes de fixá-lo no cofre (nunca trocado depois, então um servidor que mande outro cartão mais tarde é ignorado; um servidor que esconda o cartão só atrasa o convite, que espera no aparelho em vez de sair clássico). Convites novos são só híbridos; as épocas são híbridas para quem tem cartão e clássicas para quem ainda não abriu o app atualizado. **8b2, na v0.9.50 (protocolo 8):** id da nota, papel e hora do convite dentro da parte cifrada, e épocas sem o id da nota (achado 6). **Falta:** as assinaturas (ML-DSA-87) |
| 8 | **Fechado na v0.9.30.** **Não há rotação da chave mestra** depois de um comprometimento; trocar a senha só reembrulha a mesma chave | Baixa | Comentário no topo de `vault.rs` | Em andamento: troca completa (chave mestra, identidade e frase novas). Parte 1 na v0.9.25: o servidor encerra a conta antiga a pedido assinado pela identidade dela (`ClientMsg::CloseAccount`, protocolo 4), revoga todos os aparelhos, apaga o que guardava da conta e a recusa daí em diante (testes `account_closing` e `closing_twice_at_once`). Parte 2a na v0.9.26: o app troca toda a árvore de chaves no próprio aparelho, em dois tempos (senha e depois a frase nova digitada de volta) e à prova de queda de energia (`crates/qn-core/src/rotation.rs`), primeiro só em cofres que nunca sincronizaram. Parte 2b na v0.9.27: um cofre que sincroniza passa para a conta nova no mesmo servidor; a primeira conexão encerra a conta antiga com o pedido assinado antes da troca, cada nota ganha uma chave que só a identidade nova recebe, e os outros aparelhos da conta antiga entram de novo com a frase nova (testes em `rotation.rs`, `sync.rs`, `changing_the_keys_moves_the_vault_to_a_new_account_and_closes_the_old_one` e `a_device_revoked_while_offline_still_closes_the_old_account`); o login de encerramento usa uma chave de aparelho feita só para ele, para que uma revogação não o trave; uma conexão aberta durante a troca para; a troca espera os anexos que ainda não chegaram; o mesmo PDF listado com dois ids (adicionado em dois aparelhos ao mesmo tempo) chega à conta nova com as duas entradas e as partes de ambas, também numa mudança de servidor (`a_file_listed_twice_keeps_both_listings_on_the_new_account`, `a_file_listed_twice_reaches_a_new_server_under_both_ids`); Parte 2c-1 na v0.9.28: as notas próprias compartilhadas seguem o dono; as decisões de membros são conferidas com a identidade antiga e assinadas de novo pela nova, cada membro é convidado de novo pela conta nova com um aviso de passagem assinado pelas duas identidades (`IdentityHandover`), e o app de quem recebe só move a nota quando as duas assinaturas conferem, a identidade antiga é a dona que ele conhece e quem sela o convite é a identidade nova; dois avisos que mandam a mesma identidade antiga para lugares diferentes ficam retidos até quem recebe recusar um, e uma mudança seguida decide as seguintes (testes em `crates/qn-core/src/sync/handover.rs` e `a_shared_note_follows_its_owner_to_new_keys`). Quem recebe precisa do app na v0.9.28 ou mais nova para seguir o aviso: um app mais antigo recusa o convite da identidade nova por não vir do dono que conhece, não muda nada e fica com a nota presa à conta encerrada até ser atualizado e receber o convite de novo. A troca também espera enquanto uma nota compartilhada tiver uma chave nova que chegou pelo manifesto antes da época que a anuncia, porque essa época pode ter tirado alguém que este aparelho ainda lista. Quem roubou a chave antiga ainda consegue assinar um aviso; o contato novo começa não conferido, e comparar o número de segurança novo é a defesa. Parte 2c-2 na v0.9.29: as notas que outros compartilharam com o usuário seguem também; depois da troca, cada dono recebe um aviso com o mesmo `IdentityHandover`, mandado pela conta nova, e só o segue quando aceita (`accept_handover`): o app dele confere que quem manda é a identidade nova, que as duas assinaturas valem e que a identidade antiga está numa nota dele, retém avisos rivais como na parte 2c-1, tira a identidade antiga de cada nota com troca de chave e só então compartilha de novo com a nova, com o mesmo papel; as carteirinhas de editor da identidade antiga são apagadas na troca (testes em `crates/qn-core/src/sync/handover.rs` e `a_member_who_changes_keys_is_shared_again_by_the_owner`). O dono precisa da v0.9.29 ou mais nova: um app mais antigo recusa o aviso sem mudar nada, e quem trocou fica sem as edições novas daquela nota até o dono atualizar. Um aviso que o servidor não aceita em cinco conexões é deixado de lado. Quem troca de chaves duas vezes antes de o dono responder precisa ser compartilhado de novo à mão. Convites sem resposta, avisos ainda a mandar e mudanças de membros a caminho do servidor ainda seguram a troca. Parte 3 na v0.9.30: a troca e a resposta ao aviso ganham tela, e um aparelho antigo cuja conta foi encerrada entra na conta nova com a frase nova e a própria senha (`Workspace::relink` em `crates/qn-core/src/sync/carry.rs`), trazendo o que só ele tinha (edições ainda não enviadas, notas novas e anexos), juntado só depois de ler o manifesto da conta nova até o fim; os dois manifestos se juntam só em memória, então uma nota que um aparelho da conta nova removeu continua removida, e um PDF já presente não é duplicado (testes `an_old_device_joins_the_new_keys_and_brings_what_only_it_had` e `joining_the_new_keys_does_not_double_a_pdf_kept_on_both_sides`). Frase ou senha erradas não mudam nada. Limites conhecidos: renomear, mover e fixar feitos só no aparelho antigo em notas que ainda existem não são trazidos (o conteúdo é), nem as capas; notas recebidas esperam o dono aceitar o aviso; os dois aparelhos precisam da v0.9.30 ou mais nova |
| 9 | **Modo nuvem:** com a chave da Anthropic guardada e a nuvem ligada, todas as tarefas de IA passam a usá-la, sem perguntar a cada vez, e o conteúdo sai protegido só pelo TLS | Informativa (escolha sua) | `apps/desktop/src-tauri/src/ask.rs` (`cloud_llm`) | Feito na v0.9.43: o playground (entrega 6) mostra lado a lado o que o Sync receberia, cifrado, e, com a nuvem ligada, avisa que as tarefas de IA mandam o texto à Anthropic protegido só pelo TLS e onde desligar (`PlaygroundDialog`, chave `playground:cloud_on`). A escolha continua sua: a nuvem segue ligada até você desligar |
| 10 | **Cópias fora do cofre por pedido seu:** PDF salvo em Downloads, referências exportadas, seleção do quadro copiada para a área de transferência. Ficam em claro e não somem com "apagar para sempre" | Informativa | `apps/desktop/src-tauri/src/backend.rs` (`save_pdf`, `save_export_with`) | Desde a v0.9.21: salvar a cópia de um PDF pede confirmação e explica que ela sai sem cifra, a tela de exportar referências avisa o mesmo, e o arquivo salvo só pode ser lido pelo seu usuário (`0600`). A seleção copiada do quadro ainda não avisa |
| 11 | **Processos auxiliares sem proteção de memória:** o modelo local e o motor do Quarkdown recebem texto em claro e podem ser inspecionados por outro programa do mesmo usuário; a troca de memória do sistema (swap) também não é bloqueada. O texto mostrado na janela continua na memória do JavaScript, que não dá para apagar, até o app fechar | Informativa (exige o aparelho aberto) | `sidecar.rs`, `crates/qn-engine-client` | Documentado; sem correção planejada |
| 12 | **Fechado na v0.9.20.** **Janela da troca de chave depois de remover alguém.** Um editor que ainda não recebeu a chave nova continua com a antiga e, ao conectar, envia as edições pendentes antes de a troca chegar. Só o aparelho que criou a troca segura as edições da nota até ela passar. Essas edições saem cifradas com a chave antiga, e o ex-membro consegue lê-las se o servidor colaborar com ele e lhe entregar esses textos | Baixa (exige o servidor do lado do ex-membro) | `crates/qn-core/src/sync.rs` (edições seguradas só para trocas na própria fila) | Fechado: o aparelho só envia edições de uma nota depois de ler o registro dela até o topo (`caught_up`); teste `an_editor_back_online_seals_offline_edits_with_the_key_after_a_removal`. A troca feita no mesmo instante de uma edição também está fechada: desde o protocolo 3 o servidor devolve com `Stale` toda edição ou base selada com chave mais velha que a última época. Uma edição devolvida é reenviada sozinha, já com a chave nova; uma compactação devolvida não é reenviada: o app avisa e a pessoa compacta de novo. O servidor também recusa versões que nenhuma época anunciou, desde que a nota já tenha uma época guardada (antes disso não há com o que comparar), e o aparelho pula, com aviso, uma edição assim. Uma remoção feita num aparelho do dono e que chegue atrasada não desfaz um compartilhamento feito depois noutro aparelho: o `Revoke` leva o `seq` da época e o servidor só remove concessões anteriores a ele (testes `a_late_revoke_keeps_a_later_share`, testes `stale_edits_are_turned_back`, `key_changes_under_load_never_let_an_old_key_in` e `hostile_key_epochs_and_edits_are_refused`). Resta o caso de um servidor que esconda a troca ou pule a conferência, fechado junto com o achado 1 (ver `docs/REVISAO-DAS-PRIMITIVAS.md`) |
| 13 | **Fechado na v0.9.20.** **Um aparelho novo aceita um cabeçalho antigo.** Ao entrar com a frase de recuperação, o aparelho novo aceita qualquer cabeçalho que a frase abra, inclusive uma geração anterior a uma troca de senha, porque ainda não tem uma geração registrada para comparar | Baixa (exige o servidor desonesto e não expõe conteúdo; a frase continua a mesma) | `crates/qn-core/src/workspace.rs` (`Workspace::link` chama `Vault::recover` com geração mínima zero) | Fechado por análise e teste: ao entrar, o aparelho sorteia sal novo, embrulha a chave mestra com a própria senha e sobe a geração, então nada do cabeçalho antigo que dependa da senha sobrevive; teste `linking_from_an_old_header_keeps_none_of_its_password` |
| 14 | **Fechado na v0.9.21.** **Memória liberada pelo SQLite.** O SQLite copia o texto de cada comando ao interpretá-lo, inclusive o que entrega a chave, e libera as páginas decifradas do cache sem apagá-las. Só o modo de segurança de memória do SQLCipher apagaria tudo, e ele deixou as operações de banco 3,4 vezes mais lentas na medição | Baixa (exige o aparelho aberto, como o achado 11) | `crates/qn-store/src/lib.rs` (`Store::init`) | Fechado: modo de segurança de memória ligado e cache de 512 KiB (cerca de 40% a mais num cofre de 16 MiB; os 3,4 vezes vinham de testes que só abrem e fecham bancos), limite de despejo de memória em zero quando o sistema aceita a mudança, com aviso no registro quando recusa (com um coletor de quedas, a decisão é dele para os programas iniciados pelo app; o app em si fica não despejável quando o sistema aceita a marcação, e avisa no registro quando não aceita), janela sem perfil de navegador no disco, aviso antes de salvar uma cópia sem cifra e o disco cifrado `qn-disco` para o que precise ir ao disco. Testes `qn-store/tests/memoria.rs` (varre a memória do processo), `qn-disco/tests/disco.rs`, `qn-core/tests/disco_cofre.rs` e `qn-ask/tests/sem_core_dump.rs`. Fica o limite do funcionamento: com o cofre aberto, as páginas em uso estão decifradas na memória ([revisão das primitivas](REVISAO-DAS-PRIMITIVAS.md#achado-14-memória-liberada-pelo-sqlite)) |
| 15 | **Fechado na v0.9.22.** **A lista de membros ficava em cada aparelho.** Quem você convidava num aparelho não aparecia na lista do seu outro aparelho, porque o manifesto levava a chave da nota mas não os membros. Uma troca de chave feita no outro aparelho deixava essa pessoa sem a chave nova | Baixa (o caso comum era perder acesso) | `crates/qn-core/src/sync/members.rs`, `crates/qn-crypto/src/members.rs`, `crates/qn-core/src/manifest.rs` (`members`) | Fechado: cada convite, remoção e mudança de papel feitos pelo dono vão para o manifesto, assinados com a identidade Ed25519 dele (`MemberEvent`), e cada aparelho projeta essas decisões na própria lista (`project_members`). As decisões só crescem, então dois aparelhos decidindo ao mesmo tempo não apagam um ao outro: a pessoa está dentro enquanto o convite mais novo entregou uma chave pelo menos tão nova quanto a remoção mais nova. Uma decisão que não traz a assinatura do dono, ou cujo código de convite nomeia outra conta, é ignorada; uma remoção vale mesmo quando o aparelho não tem registro do convite. Antes de trocar a chave, o aparelho espera ter lido o manifesto (`unshare_note`). Cofres antigos passam a lista ao manifesto uma vez (`backfill_members`), sem sobrescrever decisões já assinadas. Cada decisão tem a própria entrada, e convite e papel levam um `seq` assinado: o papel vale pela decisão mais nova e, no empate entre dois aparelhos, o mais restrito. Uma mudança de papel só vai ao manifesto depois que o servidor a aplicou (`pending_roles`), para que os aparelhos nunca mostrem um papel que o servidor não tem. Uma época de outro aparelho que deixa alguém de fora não vira remoção assinada (ele pode só não saber do convite): o aparelho que a lê mantém a pessoa fora só para si (`members_left_out`), e o aparelho que fez a época entrega a chave nova a quem ela deixou de fora sem decisão do dono (`reshares_owed`). Testes em `sync/members.rs`, em `sync.rs` e o ponta a ponta `a_share_made_on_one_device_survives_a_key_change_on_another`. Fica uma janela menor: tirar alguém exige conexão, mas uma remoção que não chegou ao servidor antes de a conexão cair só chega ao servidor, e dali ao outro aparelho, quando o aparelho que começou a remoção volta a se conectar (reconectar o outro aparelho não basta); até lá, uma troca de chave do outro aparelho ainda a inclui, e a remoção, ao chegar, tira a pessoa da lista e a próxima troca a deixa de fora (como antes, `rotations_owed`) |
| 16 | **Fechado na v0.9.42.** **Conferir uma troca de chave não olhava o conteúdo de cada envelope.** `KeyEpoch::verify` checava a assinatura do dono e os campos de cada envelope que dizem a quem ele pertence, mas não a assinatura do próprio envelope; a do dono cobre a assinatura de cada envelope, não os bytes dele. Um envelope alterado (chave lacrada, chave efêmera ou contexto) passava pela conferência e só era recusado quando o próprio destinatário tentava abri-lo. Nenhuma chave falsa entrava, porque a abertura confere a assinatura, mas os outros membros davam por boa uma época alterada | Baixa (exige o servidor desonesto; o destinatário recusava ao abrir) | `crates/qn-crypto/src/epoch.rs` (`verify`) | Fechado: `verify` confere também a assinatura de cada envelope (`ShareEnvelope::check_signature`, a mesma conferência que a abertura faz), então qualquer mudança em qualquer ponto da época é recusada por todos. Achado pelos testes de propriedade da entrega 5 (`a_changed_key_epoch_is_refused`, em `crates/qn-crypto/tests/propriedades.rs`), com teste direto em `a_forged_or_tampered_epoch_is_refused` |

## Como este documento muda

A cada entrega da fase 10, a linha do achado correspondente ganha a versão que o
fechou, e o teste que prova a correção.

A entrega 2 está feita desde a v0.9.19: `crates/qn-sync-client/tests/nada_em_claro.rs`
grava o tráfego entre dois aparelhos de uma conta, um aparelho de outra pessoa e o
servidor, lê o banco do servidor inteiro (em memória, Postgres 18 e pgrust) e os
arquivos dos três cofres, e procura dezoito frases distribuídas pelos tipos de conteúdo. Uma
única ocorrência reprova a CI. É uma rede de segurança para essas frases, não uma
prova para qualquer texto: um vazamento de outro conteúdo, por um caminho que o
cenário não exercita, passaria. Ele confirma o que a seção "Quem pode atacar" diz
sobre conteúdo; os metadados (tamanhos, horários, quem fala com quem) ficam para a
entrega 4.

A entrega 4 está feita desde a v0.9.41, em [METADADOS.md](METADADOS.md): o que é selado
para o servidor sai preenchido até poucos tamanhos, e os ids novos são sorteados. O
teste `crates/qn-sync-client/tests/metadados.rs` mede o que o servidor guarda e reprova a
CI se um tamanho escapar do preenchimento; ele também confere o que fica à vista de
propósito, para que o documento não envelheça calado.

A primeira parte da entrega 7 (7a) está feita desde a v0.9.45 e fecha os achados 2 e 5:
apagar uma nota própria para sempre apaga no servidor o documento dela e os dos anexos,
e o servidor guarda só uma lápide com o id do documento e o dono, para não deixar um
aparelho que volte offline criá-lo de novo. Essa lápide é um metadado novo, do mesmo
tipo dos que o servidor já via (ids pseudônimos e a conta), e some quando a conta é
encerrada. Envelopes de convite gravados antes da v0.9.45 não dizem a que documento
pertencem e não são apagados com ele; guardam só conteúdo cifrado. A 7b está feita desde a v0.9.46 e fecha o achado 4: uma remoção limpa o histórico do
manifesto no aparelho e, com o Sync, no servidor, que passa a guardar um retrato só com
o que o manifesto mostra (ficam os ids e os nomes dos campos). A 7c está feita desde a
v0.9.47 e fecha o achado 3: as conversas esquecem o título das notas apagadas e as
respostas tiradas delas, aqui e nos outros aparelhos.

A primeira parte da entrega 3 está feita desde a v0.9.20, em
[REVISAO-DAS-PRIMITIVAS.md](REVISAO-DAS-PRIMITIVAS.md): nonces, dados associados,
Argon2id, épocas e assinaturas conferidos, quatro correções, os achados 12 e 13
fechados e o achado 14 aberto. O achado 14 foi fechado na v0.9.21, nas quatro frentes
(memória do SQLite, despejos de memória, janela sem perfil e cópia sem cifra só com
aviso), com o disco cifrado `qn-disco`. O achado 1 foi fechado na v0.9.24, com
edições assinadas pelo autor e a carteirinha do dono da nota para cada editor. A próxima parte
fecha o achado 8, com a troca completa da chave mestra; a primeira etapa, o servidor
encerrar a conta antiga, chegou na v0.9.25, e a segunda, a troca das chaves dentro do
aparelho para cofres que nunca sincronizaram, na v0.9.26, e a terceira, levar um cofre
que sincroniza para a conta nova e encerrar a antiga, na v0.9.27, e a quarta, as notas
próprias compartilhadas seguirem o dono para a identidade nova, na v0.9.28, e a quinta,
as notas que outros compartilharam com o usuário seguirem também, com o aviso ao dono,
na v0.9.29. A última, a tela da troca e a volta dos outros aparelhos com a frase nova
trazendo o que só eles tinham, chegou na v0.9.30 e fechou o achado 8.

A revisão automática do PR da v0.9.20 achou dez pontos na troca de chave feita ao
mesmo tempo em dois aparelhos do dono. Todos foram fechados antes de mesclar: o
servidor guarda uma só época por versão, o aparelho que perde a disputa larga a sua
troca e troca de novo por cima da vencedora, e convites e envelopes que cruzem uma
troca voltam para ser selados com a chave nova ou descartados. O teste
`two_devices_of_the_owner_removing_at_once_end_on_one_key_without_the_person` faz a
disputa acontecer de verdade, num servidor real, três vezes seguidas. Ao investigar
esses pontos apareceu o achado 15, que já existia antes deste PR e será fechado no
próximo.

Uma quarta rodada achou mais quatro pontos, fechados antes de mesclar. A marca da
chave reanunciada num servidor novo (`epoch_reused`) fica enquanto o anúncio está na
fila, então voltar ao servidor antigo antes do Ack, ou retomar uma mudança, não faz o
app apagar a chave em uso diante de uma recusa. Uma mudança de servidor com a troca da
chave mais nova ainda não lida tira da nota, antes de limpar o estado do servidor
antigo, quem estava antes dessa chave (`left_out_before_move`), e avisa: o servidor
novo nunca mostraria a troca. No servidor, cada tomada do banco sobe uma geração
(`qn_writer`), e toda gravação confere na própria transação, com a linha travada para
leitura, que a geração ainda é a sua; se a sessão do lock cair e outro processo assumir,
as gravações do primeiro falham, e ele sai ao perceber a queda. Um servidor que
nunca tomou o banco (embutido sem `claim_sole_writer`) também não grava. E a janela que sobra no
achado 15 ficou descrita e fixada num teste.

Uma terceira rodada da revisão achou nove pontos, fechados antes de mesclar. O
manifesto só leva uma chave depois que o servidor guardou a troca dela
(`unconfirmed_key_from`), uma chave reanunciada num servidor novo e recusada lá não é
apagada (`epoch_reused`), convites e envelopes com uma chave da versão 2 em diante só são selados
quando a troca dela já foi lida do registro (`share_key`; a chave inicial não tem troca a
ler), convites a caminho numa mudança de servidor são
selados de novo com a chave anunciada lá, e dois convites recusados seguidos não deixam
a pessoa na lista. No servidor, a última versão de chave não estoura (`checked_add`) e
um segundo processo sobre o mesmo banco é recusado ao subir (`claim_sole_writer`): o
cache da versão de chave mais nova, a vez de cada nota e os limites ficam na memória de
um processo, então rodar vários sobre um banco exigiria levar essas conferências para
dentro do banco. Essa rodada também corrigiu a gravidade do achado 15: ele não exige
servidor desonesto, e a proteção, até a lista de membros assinada, está nos aparelhos
do dono.

Uma segunda rodada da revisão achou mais três casos, fechados antes de mesclar. Dois
aparelhos do dono que tiram pessoas diferentes ao mesmo tempo não devolvem mais a chave
a quem o outro tirou: cada membro guarda a versão de chave que recebeu primeiro, quem
estava antes de uma troca do dono e ficou de fora dela sai da lista local, e nenhum
aparelho troca a chave antes de ler a troca mais nova do registro. A mudança de servidor
ficou atômica e retomável: nada conversa com o servidor novo antes de ela terminar. E um
convite devolvido por um servidor atrasado espera em vez de se perder. O teste
`two_devices_of_the_owner_removing_two_people_at_once_leave_both_out` repete a disputa
com duas pessoas diferentes, num servidor real.
