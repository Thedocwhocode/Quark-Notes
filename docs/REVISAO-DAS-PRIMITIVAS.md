# Revisão das primitivas criptográficas

Terceira entrega da [fase 10 do plano](PLANO-DE-MATURIDADE.md#fase-10--auditoria-da-criptografia-ponta-a-ponta),
primeira parte. O [modelo de ameaças](MODELO-DE-AMEACAS.md) disse quem pode atacar; esta
revisão abre o `qn-crypto` peça por peça e confere se cada uma faz o que promete.
Escrita a partir do código da v0.9.19 (dezembro de 2026); as correções entraram na v0.9.20.

## A ideia em uma imagem

Se o modelo de ameaças é a planta do cofre com a lista de quem pode tentar arrombá-lo,
esta revisão é o chaveiro chamado para testar cada fechadura: a combinação é longa o
bastante? Uma chave serve só na porta dela? Quando alguém devolve a chave, ela é
destruída ou fica esquecida numa gaveta? Cada resposta abaixo aponta o código e o teste
que a sustentam.

## O que foi conferido e está certo

| Ponto | O que foi lido | Teste que garante |
|---|---|---|
| **Nonces nunca repetidos** | Todo texto cifrado usa XChaCha20-Poly1305 com nonce de 192 bits sorteado pelo sistema operacional a cada mensagem (`crates/qn-crypto/src/aead.rs`). Com 192 bits, a chance de dois nonces iguais em bilhões de mensagens é desprezível, mesmo com aparelhos semanas sem rede e sem contador compartilhado | `nonces_do_not_repeat_across_many_messages` |
| **Dados associados ligando cada texto ao dono e à versão** | `aad(domain, fields)` em `lib.rs` prefixa `qn/v1/`, o domínio e cada campo com o seu tamanho, então dois contextos nunca produzem os mesmos bytes. Conteúdo de nota leva id, versão da chave e tipo; pedaço de anexo leva id, versão, posição e total; cabeçalho do cofre leva versão, id do cofre, geração, parâmetros do Argon2id e sal | `aad_is_unambiguous`, `note_ciphertext_cannot_be_moved_between_notes_kinds_or_keys`, `updates_cannot_be_replayed_into_another_note_or_relabelled`, `every_field_of_the_vault_header_is_authenticated` |
| **Domínios de assinatura separados** | Convites e épocas assinam bytes montados por `aad` com domínios próprios (`share/sig`, `key-epoch`); certificado de aparelho, revogação e login assinam um SHA-256 com rótulo próprio. Uma assinatura feita para um fim não vale para outro | `share_envelopes_resist_forgery_redirection_and_relabelling`, `key_epochs_resist_forgery_splicing_and_relabelling` |
| **Argon2id e a OWASP** | O padrão (64 MiB, 3 passadas, 1 faixa) atende todas as linhas da tabela da OWASP lida em dezembro de 2026 (46 MiB com 1 passada, 19 MiB com 2, 12 MiB com 3, 9 MiB com 4, 7 MiB com 5) e coincide com a segunda recomendação da RFC 9106. O piso para cofres novos (19 MiB, 2 passadas) é uma das linhas da OWASP, e o teto (1 GiB, 16 passadas, 8 faixas) impede que um cabeçalho hostil trave o app | `the_production_kdf_default_meets_every_owasp_minimum`, `a_hostile_header_cannot_make_the_kdf_exhaust_memory_or_time`, `weakening_the_kdf_in_the_header_only_breaks_the_unlock` |
| **Troca de chave por época** | Cada `KeyEpoch` é assinada pelo dono, traz um envelope por membro e lacra a chave anterior sob a nova; a versão nova tem de ser exatamente a anterior mais um | `key_epochs_resist_forgery_splicing_and_relabelling`, `a_replayed_old_epoch_is_authentic_but_carries_its_old_version` |
| **Convites** | Dois Diffie-Hellman (como o modo Auth do HPKE), recusa de pontos de ordem baixa, assinatura e remetente esperado | `a_low_order_key_cannot_force_a_known_shared_secret` |

## O que a revisão corrigiu

1. **Cópias de chave esquecidas na memória.** `Key32` já se apagava ao sair, mas várias
   cópias intermediárias não: a saída do Argon2id, a entropia da frase de recuperação,
   os bytes da chave mestra, do segredo de vínculo, das chaves de nota e de anexo e da
   chave do aparelho, enquanto eram convertidos de `Vec` para `[u8; 32]`. Agora todas
   passam por `Zeroizing` (`vault.rs`, `note.rs`, `asset.rs`, `sync.rs`, e
   `device_key` em `crates/qn-core/src/sync.rs`).
2. **A frase de recuperação interpretada não se apagava.** O `bip39::Mnemonic`, que guarda
   os 24 índices de palavra (que são a própria entropia), só se apaga com o recurso
   `zeroize` da biblioteca, que estava desligado. Ficou ligado em `Cargo.toml`, e o
   teste `every_secret_wipes_itself_when_dropped` deixa de compilar se alguém o
   desligar, ou o de `x25519-dalek` e `ed25519-dalek`.
3. **A chave do SQLCipher em texto.** O comando `PRAGMA key` era montado com `format!`,
   que deixava duas cópias da chave em hexadecimal na memória liberada. Agora é montado
   num `Zeroizing<String>` com espaço reservado de antemão, que nunca realoca
   (`pragma_key` em `crates/qn-store/src/lib.rs`, testado por
   `the_key_pragma_spells_the_raw_key_in_hex`). O que o próprio SQLite copia ao ler o
   comando é o achado 14, abaixo.
4. **Versão de época que dava a volta.** `KeyEpoch` conferia `old.version + 1` com
   soma que dá a volta: depois da versão 4.294.967.295 viria a 0. Na prática ninguém
   chega lá, mas uma época da versão máxima para a zero passava na conferência. Agora a
   soma é verificada (`checked_add` em `epoch.rs`) e o teste do arquivo cobre o caso.

## Achados do modelo de ameaças fechados

### Achado 12: a janela depois de remover alguém

**O problema.** Ana remove Bia de uma nota. A nota ganha chave nova, e a troca (a
época) viaja no próprio registro da nota no servidor. Caio, outro editor, estava sem
rede e escreveu. Ao voltar, o aparelho dele enviava as edições pendentes antes de ler o
registro, ainda com a chave antiga, que Bia conhece.

**A correção.** Pense num carteiro que só sai para entregar depois de ler os avisos do
dia: "mudou a fechadura da casa 12". Agora o aparelho só envia edições de uma nota depois
que o servidor confirma que entregou todo o registro dela até o topo (`Subscribed`, que
chega depois do atraso na mesma conexão). A época nova, se existir, foi lida antes, e as
edições saem com a chave nova. A mesma espera vale para compactar o histórico
(`caught_up` em `crates/qn-core/src/sync.rs`). Se a leitura parar numa edição feita com
uma chave que o aparelho ainda não tem (a nota fica estacionada), a nota não conta como
lida, e nem edições nem compactação saem.

**O teste.** `an_editor_back_online_seals_offline_edits_with_the_key_after_a_removal`
(`crates/qn-sync-client/tests/e2e.rs`) monta exatamente a cena acima com um servidor de
verdade e confere, nos bytes guardados pelo servidor, que as edições de Caio saíram na
versão 2 da chave e nenhuma na versão 1. Sem a correção, o teste falha.

**A troca no mesmo instante, fechada no servidor.** A primeira correção cobria a troca
que já estava no registro quando Caio reconectou. Sobrava a corrida de sempre: se Ana
remove Bia no exato momento em que Caio digita, a época chega ao vivo e cruza com uma
edição que já saiu com a chave antiga. Pense numa fechadura trocada enquanto o carteiro
está a caminho: a carta ainda foi lacrada com o selo velho. A partir do protocolo 3, o
servidor confere o selo na porta. Dentro da vez da nota (o mesmo trinco que ordena as
gravações), ele compara a versão de chave que viaja em claro no começo de cada edição com
a maior versão entre as épocas já guardadas. Se a edição é mais velha, ou curta demais
para ter versão, ele a devolve com `ServerMsg::Stale` e não grava nada. O aparelho guarda
a versão pedida (`awaiting_key`), segura as edições daquela nota até ter a chave e as
reenvia com o mesmo id, agora seladas com ela; como o servidor descarta duplicatas por
(aparelho, id), nada é gravado duas vezes. A compactação passa pela mesma porta.

E a remoção só vai ao servidor depois que ele guarda a época nova. Antes, o `Revoke` saía
junto com a época, e se a época fosse recusada, ou ficasse presa atrás de uma nota ainda
não lida até o topo, o servidor removeria a pessoa sem conhecer a chave nova e aceitaria
uma edição velha de outro editor. Agora a remoção fica anotada no cofre
(`pending_revokes`), na mesma transação da época; sai quando chega o `Ack` da época, é
reenviada a cada conexão e só é esquecida quando o servidor responde `Revoked`. Como o
`Revoke` é idempotente no servidor, mandar de novo não faz mal. Testes:
`a_removal_goes_only_after_the_server_stores_the_new_key_and_until_it_confirms` (época
recusada, reconexão, queda antes da confirmação) e
`a_removal_waits_for_its_epoch_on_a_note_not_caught_up`.

O servidor nunca lê conteúdo para isso: a versão da edição é o prefixo de 4 bytes e a da
época é o campo `version` do JSON assinado, ambos já em claro. Uma época sem `version`
legível é recusada com `BadRequest`. O número fica em cache no `DocHub` e é relido do
registro depois de um reinício (`Repo::newest_key_version`).

Os testes, todos contra servidor de verdade, em memória, Postgres 18 e pgrust:

- `stale_edits_are_turned_back`: edição velha, curta e vazia voltam como `Stale`; a mesma
  edição reselada entra; uma época antiga repetida não abaixa a versão; a compactação
  velha volta e a nova entra.
- `a_restarted_server_reads_the_newest_key_from_the_log`: o servidor reiniciado continua
  recusando a chave velha.
- `key_changes_under_load_never_let_an_old_key_in` (carga): 8 editores fazem 320 edições,
  metade sempre uma versão atrás, enquanto o dono troca a chave 5 vezes a cada 10 ms. Os
  editores são devolvidos, reenviam, e no fim nenhuma edição guardada tem versão menor que
  a época anterior a ela, e cada edição aparece uma vez só.
- `hostile_key_epochs_and_edits_are_refused` (ataque): um editor tenta anunciar uma troca
  (`Forbidden`); o cliente do dono envia épocas malformadas, com 100 mil colchetes
  aninhados, versão em texto, fracionária, negativa, acima de 32 bits, duplicada, ausente,
  bytes aleatórios e vazia (todas `BadRequest`, nada gravado); o membro removido tenta
  editar (`Forbidden`); um editor ainda membro tenta passar pela chave velha com versão
  antiga, zero, três bytes e vazio (`Stale`) e depois mil vezes seguidas. No fim o
  registro tem só a época e a edição honesta.
- No aparelho, `an_edit_turned_back_as_stale_waits_for_the_new_key_and_goes_again_under_it`
  falha se a espera pela chave for retirada.

**Os limites que ficam.** O primeiro continua aberto; o segundo e o terceiro foram
fechados nesta mesma versão.

1. *Servidor desonesto.* Ele pode esconder a época de Caio e dizer que o registro acabou,
   e pode simplesmente não fazer a conferência. Fechar isso exige que Caio saiba, por
   outro caminho assinado, qual é a versão mais nova; entra junto com o achado 1, quando
   cada edição passar a ser assinada contra a lista de membros do dono.
2. *Editor hostil com versão inventada.* Um editor ainda membro pode enviar uma edição com
   um prefixo de versão absurdo, maior que qualquer época, para que os outros aparelhos
   estacionem a nota esperando uma chave que nunca virá. Isso não expõe conteúdo, é uma
   forma de atrapalhar, e com servidor honesto está **fechado**, em três camadas:
   - *O servidor recusa.* Dentro da vez da nota, `Push` e `Compact` recusam com
     `BadRequest`, sem gravar nada, um dado ou uma base com versão acima da última época
     guardada (`seal_check` em `crates/qn-sync-server/src/conn.rs`). A versão é lida antes
     de gravar, então uma leitura que falhe para o envio inteiro, e uma nova tentativa
     grava e avisa os outros aparelhos normalmente. Numa nota que nunca trocou de chave o
     servidor não tem época com que comparar (ele não distingue uma nota de um anexo ou do
     manifesto), e quem segura é a terceira camada.
   - *Nenhum aparelho honesto sela à frente.* Antes isso não podia ser recusado, porque o
     segundo aparelho do dono recebe a chave nova pelo manifesto antes de a época chegar
     ao registro e ficaria preso num ciclo de recusas. Agora cada aparelho guarda, por
     nota, a maior versão que uma época guardada pelo servidor anunciou (`epoch_seen`: ao
     aceitar uma época do registro, ao receber o `Ack` da própria época ou um `Stale`), e
     `sealing_key` sela só com a chave mais nova até essa versão. Uma chave que chegou só
     pelo manifesto espera a época; se o servidor já a tiver, ele devolve com `Stale` e o
     aparelho sela de novo com ela.
   - *O aparelho pula em vez de esperar.* Uma edição com versão acima de toda época que o
     aparelho viu anunciada é pulada, com aviso, e a nota continua sincronizando. Se a
     época existe e só a chave ainda não chegou, o aparelho espera, como antes.

   O que resta é de novo o servidor desonesto: ele pode deixar de recusar e entregar a
   edição inventada, e então ela só é pulada e avisada. Assinar as edições (achado 1)
   permite apontar o autor, mas não impede, sozinha, que um editor autorizado assine uma
   versão inventada; quem recusa é a conferência acima, feita no servidor e repetida em
   cada aparelho.

   Testes: no servidor, `stale_edits_are_turned_back` envia edições com as versões 3, 9 e
   a máxima e uma base com a versão 7 depois de uma época 2 (todas `BadRequest`, nada
   gravado, e a edição honesta continua entrando). No aparelho,
   `a_new_key_is_used_only_once_the_server_stored_its_epoch`,
   `a_key_known_from_the_manifest_waits_for_its_epoch_in_the_log` e
   `an_update_under_a_key_never_announced_is_skipped_not_waited_for`. Cada proteção foi
   conferida retirando-a: o teste correspondente falha.

3. *Recompartilhar antes de a remoção ser confirmada.* Se o dono compartilhasse a nota de
   novo com a mesma pessoa antes de o servidor confirmar a remoção, a remoção pendente
   chegaria depois do convite novo e o desfaria. `share_note` agora recusa compartilhar
   uma nota enquanto houver remoção dela a caminho, com um aviso para tentar de novo em
   instantes (`sharing_waits_until_a_removal_is_confirmed`). Pelo mesmo motivo,
   compactar a nota espera a época nova ser guardada: antes disso a base sairia com a
   chave velha, que a pessoa removida conhece.

   Essa trava vive num aparelho só. Com dois aparelhos do dono, o aparelho A podia ter a
   remoção a caminho enquanto o aparelho B, que ainda não sabia dela, compartilhava a
   nota de novo com a mesma pessoa; o `Revoke` atrasado de A desfazia o convite de B. A
   ordem agora é decidida no servidor: cada `Grant` grava a cabeça do registro naquele
   momento (`granted_at`, sob a vez da nota), e o `Revoke` leva o `seq` em que a época de
   A foi guardada (`before`). O servidor só tira quem foi convidado antes desse ponto; um
   convite feito depois da época foi decidido depois da remoção e fica. O dono recebe
   `Revoked` nos dois casos, para parar de reenviar. Um `Revoke` sem `before` (de antes
   desta mudança) remove como antes. Teste `a_late_revoke_keeps_a_later_share`, em
   memória e no Postgres; retirando a condição, ele falha.

   Manter o acesso não basta se a chave entregue for a velha: B podia selar o convite
   com a chave anterior à época de A, que deixa a pessoa de fora, e ela ficaria dentro
   sem conseguir ler nada novo. Agora o `Grant` de um convite diz a versão da chave que
   entrega (`key_version`); sob a vez da nota, o servidor recusa com `GrantStale` se já
   houver época mais nova, e nada muda. O envelope com a chave só sai depois do
   `Granted`, guardado no cofre até o servidor responder `Sent` e reenviado a cada
   conexão, então uma recusa nunca deixa uma chave velha na caixa da pessoa. Recusado,
   o aparelho tira a pessoa da lista local (se ela não era membro antes) e pede para
   compartilhar de novo depois de sincronizar. Testes `a_share_under_an_old_key_is_turned_back`
   (memória e Postgres), `a_share_hands_over_its_key_only_after_the_server_grants_access`,
   `a_share_under_a_key_another_device_replaced_is_undone_not_delivered`,
   `removing_someone_drops_a_share_to_them_still_on_its_way` e, com dois computadores da
   mesma conta, a destinatária e um servidor real,
   `a_share_from_another_computer_after_a_removal_hands_over_the_new_key`.

### Achado 13: um aparelho novo e um cabeçalho antigo

**O problema.** Um aparelho novo, que entra com as 24 palavras, ainda não tem uma geração
de cabeçalho registrada, e por isso aceita qualquer cabeçalho que a frase abra, inclusive
um de antes de uma troca de senha.

**Por que não expõe nada.** A frase que abre o cabeçalho antigo é a frase atual da conta
(uma frase trocada não abriria o cabeçalho de agora, e a antiga não abriria este). E
`Workspace::link` não guarda a senha do cabeçalho recebido: chama `set_password`, que
sorteia sal novo, recalcula o Argon2id com os parâmetros do aparelho, embrulha de novo a
chave mestra e sobe a geração. Do cabeçalho velho não sobra nada que dependa da senha
antiga. O pior que um servidor desonesto consegue é fazer o aparelho novo nascer com uma
geração menor que a dos outros, e o próprio servidor honesto recusa esse cabeçalho como
mais antigo, sem prejuízo para a conta.

**O teste.** `linking_from_an_old_header_keeps_none_of_its_password`
(`crates/qn-core/tests/workspace.rs`) troca a senha num aparelho, entra noutro com o
cabeçalho de antes da troca e confere que o aparelho novo tem a mesma identidade, sal e
embrulho novos, e que a senha antiga não o abre.

## Novo achado

### Achado 14: memória liberada pelo SQLite

O SQLCipher guarda a chave do banco numa área própria que apaga ao liberar. Mas o
SQLite, por baixo dele, faz cópias curtas do texto de cada comando ao interpretá-lo,
inclusive do `PRAGMA key`, e libera as páginas decifradas do cache sem apagá-las. Ficam
na memória liberada até serem reaproveitadas.

Só o modo `cipher_memory_security` do SQLCipher apagaria tudo isso. Medimos: com ele
ligado, os testes do `qn-store`, que só fazem operações de banco, ficaram 3,4 vezes mais
lentos (de 0,16 s para 0,55 s por rodada). Chamar a função de chave do SQLCipher direto,
sem passar pelo interpretador, exigiria código `unsafe`, que o projeto proíbe.

**Gravidade baixa:** ler memória liberada do processo exige o aparelho aberto, e quem tem
isso já lê a chave viva e as notas na tela (achado 11).

**Fechado na v0.9.21.** O modo `cipher_memory_security` agora fica ligado e o cache caiu
para 512 KiB. A medição de 3,4 vezes vinha de testes que só abrem e fecham bancos; num
cofre de 16 MiB, abrir, buscar e salvar ficaram cerca de 40% mais lentos (de 26 a 34 ms
para 36 a 47 ms), imperceptível no uso. Um teste de ataque varre a memória do próprio
processo e não acha o texto nem a chave depois de fechar o cofre; a chave em texto nunca
aparece. Junto vieram o limite de despejo de memória em zero quando o sistema aceita a
mudança, com aviso no registro quando recusa (quando o sistema entrega as
quedas a um coletor, quem decide é o coletor; o app em si fica não despejável quando o sistema aceita a marcação, e avisa no registro quando não aceita), a janela
sem perfil de navegador no disco, aviso antes de salvar uma cópia sem cifra fora do cofre
(a seleção do quadro copiada ainda não avisa) e o disco cifrado `qn-disco` para tudo o
que precise ir ao disco. Fica o limite do funcionamento: com o cofre aberto, as páginas
em uso estão decifradas na memória.

## O que fica para as próximas partes da entrega 3

- **Achado 1, edições assinadas.** Cada atualização passa a ser assinada com a
  identidade Ed25519 de quem escreveu, e os aparelhos conferem a assinatura contra a
  lista de membros assinada pelo dono. Assim um leitor, mesmo com a ajuda do servidor,
  não consegue publicar edições. A mesma lista resolve o limite do achado 12.
- **Achado 8, rotação da chave mestra.** Hoje a identidade (X25519 e Ed25519) é derivada
  da chave mestra. O primeiro desenho separava as duas para trocar só a chave mestra,
  mas isso não protege depois de um comprometimento: quem copiou a chave mestra também
  copiou a identidade, e com ela continua lendo os convites e assinando como você.
  A escolha foi a troca completa: chave mestra, identidade e frase de recuperação novas,
  as notas reenviadas sob chaves novas, os compartilhamentos refeitos com um aviso de
  passagem assinado pelas duas identidades, e a conta antiga encerrada no servidor.
  A parte 1, na v0.9.25, é o encerramento no servidor (protocolo 4,
  `ClientMsg::CloseAccount`): só a identidade da conta assina o pedido, o servidor
  revoga todos os aparelhos e apaga cabeçalhos, notas, participações e caixa de
  entrada da conta, e recusa a conta daí em diante; o que ela já entregou a outros
  fica com eles. A parte 2a, na v0.9.26, é a troca no aparelho
  (`Vault::rotate_master` e `crates/qn-core/src/rotation.rs`): cabeçalho novo
  guardado ao lado do cofre até a frase nova ser digitada de volta; o banco copiado
  sob a chave nova com `sqlcipher_export`, as chaves de notas e arquivos e o
  manifesto refeitos dentro da cópia, e a cópia posta no lugar num `rename`, com a
  próxima abertura terminando ou descartando uma troca interrompida. A parte 2b, na
  v0.9.27, leva um cofre que sincroniza para a conta nova: antes da troca o app guarda
  o que encerra a conta antiga (uma chave de aparelho feita só para esse login, o
  certificado dela pela identidade antiga e a assinatura de `account_close_bytes` pela
  identidade antiga). A assinatura de encerramento não serve para assinar mais nada,
  mas a chave e o certificado entram na conta antiga: até o servidor confirmar o
  encerramento, quem copiasse o registro (guardado só dentro do banco cifrado) poderia
  entrar nela como um aparelho, ver o que ela tem cifrado e encerrá-la, nada além do
  que a identidade antiga já permitia; se o encerramento nunca chegar ao servidor,
  essa janela não fecha. A chave é nova, e não a deste aparelho, porque outro aparelho
  pode ter revogado este enquanto estava desligado, e uma chave revogada nunca mais
  entra, o que deixaria o encerramento travado para sempre; a chave antiga deste
  aparelho não fica guardada depois da troca. A chave mais nova de cada nota sobe uma versão, e a época que a
  entrega vai só para a identidade nova e sela a chave anterior sob a nova, então quem
  tem a chave mestra antiga não chega às chaves novas; a primeira conexão entra como a
  conta antiga só para encerrá-la, e a seguinte enche a conta nova. As chaves dos
  arquivos são só embrulhadas de novo: um arquivo não muda depois de adicionado, então
  quem tinha a chave antiga já podia lê-lo. Cofres com compartilhamentos ainda são
  recusados até a parte 2c. A parte 2c-1, na v0.9.28, traz o aviso de passagem
  (`IdentityHandover`, `crates/qn-crypto/src/handover.rs`): as identidades antiga e
  nova assinam, cada uma com sua chave Ed25519, a mesma mensagem com rótulo próprio
  (`aad("identity-handover", ...)` sobre as quatro chaves públicas), então a assinatura
  não pode ser confundida com nenhuma outra do app, nenhum dos lados pode ser trocado
  sem invalidá-la e a mesma identidade não passa para si mesma. O aviso prova que a
  chave antiga concordou, não que o dono legítimo concordou: quem roubou a chave antiga
  também assina um. Por isso o app de quem recebe só segue um aviso para o dono que
  já conhece daquela nota, retém dois avisos rivais até a pessoa escolher, deixa uma
  mudança seguida decidir as seguintes e começa o contato novo como não conferido.
  As decisões de membros do manifesto são conferidas com a identidade antiga antes de
  serem assinadas pela nova, para que a troca não dê valor a uma entrada forjada. A
  parte 2c-2, na v0.9.29, usa o mesmo aviso no sentido contrário: a conta nova o manda
  a cada dono de nota recebida, sem selar (só chaves públicas e as duas assinaturas),
  e o app do dono só o aceita se a conta de quem manda for a da identidade nova, se as
  duas assinaturas conferirem e se a identidade antiga estiver numa nota dele. Aceitar
  tira a identidade antiga com troca de chave, como qualquer remoção, antes de
  compartilhar de novo com a nova, então a chave antiga roubada não abre o que vier
  depois. A parte 3, na v0.9.30, dá tela à troca e ao aviso e traz de volta um aparelho
  antigo cuja conta foi encerrada: ele abre o cabeçalho novo com a frase nova, confere
  de novo a própria senha e sela outra vez com a chave mestra nova o que só ele tinha.
  Uma nota que ele devolve e a conta nova nunca viu ganha a primeira chave derivada da
  chave mestra nova e do id da nota (`MasterKey::carried_note_key`, com rótulo próprio),
  igual em todo aparelho que a devolva, para que dois aparelhos fazendo isso ao mesmo
  tempo não deem duas chaves à mesma nota. O manifesto antigo, que nomeia a identidade
  e as chaves antigas, só é lido em memória e nunca gravado de novo.
