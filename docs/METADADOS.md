# Metadados: o que o servidor ainda deduz

Quarta entrega da [fase 10 do plano](PLANO-DE-MATURIDADE.md#fase-10--auditoria-da-criptografia-ponta-a-ponta).
O [teste "nada em claro"](../crates/qn-sync-client/tests/nada_em_claro.rs) prova que o
servidor do Sync nunca lê o que você escreve. Esta entrega mede o que ele ainda consegue
**deduzir sem ler nada**, decide o que esconder e registra, com o motivo, o que fica à
vista. Fecha o achado 6 do [modelo de ameaças](MODELO-DE-AMEACAS.md). Escrita a partir
do código da v0.9.41 (dezembro de 2026).

## A ideia em uma imagem

Pense no carteiro. Ele não abre as cartas, mas vê o tamanho do envelope, a hora em que
você o pôs na caixa, quantas cartas você manda e para quem. Com isso, sem ler uma
linha, ele já adivinha bastante: um envelope grosso toda sexta-feira para o mesmo
endereço conta uma história. Metadados são isso: tudo o que o envelope revela por fora.

Duas defesas existem, e cada uma tem preço:

- **Envelopes de poucos tamanhos** (preenchimento): todo envelope vai num de poucos
  formatos, e o carteiro não distingue um bilhete de três linhas de um parágrafo. Custa
  um pouco de papel a mais.
- **Mandar em lotes, ou mandar envelopes vazios de vez em quando**: esconde a hora e a
  quantidade. Custa atraso e muito mais papel.

## O que o servidor via até a v0.9.40

| Metadado | Como o servidor via | Gravidade |
|---|---|---|
| Tamanho de cada edição e de cada estado inteiro de uma nota | O texto cifrado tinha exatamente o tamanho do conteúdo, mais 60 bytes fixos | Baixa: dá para estimar quanto cada pessoa escreve, e reconhecer uma nota de tamanho conhecido |
| Tamanho exato de cada anexo | O último pedaço de um PDF não era preenchido; somando os pedaços, o servidor sabia o tamanho ao byte | Média: o tamanho exato de um PDF público costuma bastar para identificar qual é, numa base de artigos |
| Quando cada nota foi criada | O id da nota era um UUIDv7, que leva os milissegundos da criação, e esse id ia em claro no envelope de um convite e nas épocas de chave | Baixa: revela a data de notas compartilhadas |
| Tamanho de cada entrada do manifesto | Igual às edições: renomear uma pasta e criar uma nota com chave embrulhada tinham tamanhos diferentes | Baixa |
| Hora de cada edição | O servidor recebe cada edição quando ela chega | Baixa |
| Quantas notas e quantos anexos cada conta tem | Cada nota, cada anexo e o manifesto são um documento no servidor | Baixa |
| Quem compartilha com quem, com que papel | Os convites passam pelo servidor, que precisa saber quem pode ler cada documento para aplicar a regra | Baixa |

## O que mudou na v0.9.41

### 1. Preenchimento de tudo o que é selado para o servidor

Antes de cifrar, o conteúdo cresce até um de poucos tamanhos
(`crates/qn-crypto/src/pad.rs`):

- até **511 bytes** de conteúdo (o marcador do fim ocupa o último byte), tudo vira 512:
  uma edição de uma letra e um parágrafo curto têm o mesmo tamanho;
- daí até **4 KiB**, a próxima potência de dois (1, 2 ou 4 KiB);
- acima disso, o **Padmé** (Nikitin e colegas, PETS 2019): guarda só os bits mais altos
  do tamanho, desperdiça no máximo cerca de 12% e deixa o servidor com informação da
  ordem de log log n bits sobre o tamanho.

O formato é o da ISO/IEC 7816-4: o conteúdo, um byte `0x80` e zeros. Ler de volta é
cortar os zeros do fim e o marcador; isso só acontece depois de a etiqueta do AEAD
conferir, então ninguém sem a chave consegue fabricar um preenchimento.

Desde a v0.9.55, cada edição de nota começa com as duas assinaturas do autor (Ed25519 e
ML-DSA-87) e, na de um editor, o passe do dono: uns 4,7 KiB a mais, ou até 12 KiB, sempre
do mesmo tamanho para o mesmo autor com o mesmo passe. Arredondar a edição inteira a
levaria para a faixa do Padmé, onde os degraus são finos (256 bytes perto de 5 KiB), e o
servidor voltaria a distinguir uma edição de 5 caracteres de uma de 150. Por isso essa
parte fixa fica fora do arredondamento (`pad_after`, `NoteKey::seal_update_after`): só o
que vem depois dela cai nas faixas acima, e a parte fixa é somada de volta como é. O
tamanho dela diz duas coisas ao servidor. Se a edição é do dono ou de um editor, o que
ele já sabe pela conta que a mandou e pela conta dona do documento. E o formato do passe
do editor: clássico (de antes da v0.9.55), híbrido sem a chave ML-DSA do editor, ou
híbrido com ela, então quem olha os tamanhos sabe se o dono já tinha o cartão novo
daquele editor quando trocou a chave. Esse formato só muda numa troca de chave, que o
servidor também vê; o texto da edição continua escondido nas faixas.

Vale para as edições e os estados inteiros das notas (`NoteKey::seal_update`), para o
manifesto (`ManifestKey::seal`) e para os títulos que vão dentro de um convite
(`NoteKey::encrypt`). O preenchimento nunca empurra um texto cifrado para além do limite
que o servidor aceitava antes: uma edição que cabia nos 8 MiB continua cabendo, e um
estado inteiro maior que isso cresce no máximo até o limite de 16 MiB
(`sync_ceiling`). Um conteúdo que já ocupa o limite inteiro, sem lugar nem para o
marcador, é selado como antes, sem preenchimento, e chega ao servidor com o tamanho de
sempre.

Nos **anexos**, o arquivo continua em pedaços de 1 MiB, e só o último muda: num arquivo
de um pedaço, ele é preenchido como qualquer conteúdo; num arquivo de vários pedaços,
ele é preenchido até um pedaço inteiro. O servidor passa a saber só "este PDF tem entre
2 e 3 MiB", não onde dentro do terceiro megabyte ele termina.

**Compatibilidade.** O que foi selado com preenchimento usa dados associados novos
(`sync/update/padded`, `sync/manifest/padded`, `note/content/padded`,
`asset/piece/padded`). Na abertura, o app tenta a forma nova e, se ela não confere, a
antiga, então tudo o que já está no servidor continua abrindo. O preenchimento vale
para o que for gravado a partir da v0.9.41: o que já está no servidor guarda o tamanho
antigo até ser regravado (uma nova edição, a compactação ou um anexo enviado de novo). Um texto preenchido
nunca abre como um antigo, nem o contrário. Aparelhos com a v0.9.40 ou mais antiga não
abrem o que a v0.9.41 sela: **todos os aparelhos e as pessoas com quem você compartilha
precisam atualizar juntos**, como nas trocas de protocolo anteriores.

### 2. Ids aleatórios

Notas, pastas e anexos novos ganham ids UUIDv4, sorteados (`crates/qn-core/src/lib.rs`,
`new_id`). O id de uma nota nova que vai num convite não diz mais quando ela foi
criada; as notas criadas antes continuam com o id UUIDv7, que ainda mostra essa hora.
Nenhuma lista do app ordenava só pelo id; ele era só desempate depois da data. As notas
já existentes mantêm o id que têm, porque trocar o id de uma nota sincronizada mudaria
o documento dela no servidor e o que os outros aparelhos e membros conhecem.

## A medição

O teste [`crates/qn-sync-client/tests/metadados.rs`](../crates/qn-sync-client/tests/metadados.rs)
cria oito notas, de vazia a 20 mil caracteres, e três PDFs (um de cerca de 300 KB, outro
poucos kilobytes maior e um de 2,3 MiB), sincroniza tudo com um servidor de verdade e
olha o que o servidor guardou. Ele reprova a CI se:

- algum texto cifrado guardado tiver um tamanho que o preenchimento não produz;
- os dois PDFs vizinhos tiverem tamanhos cifrados diferentes;
- o último pedaço do PDF grande não for um pedaço inteiro;
- uma nota nova tiver id que não seja UUIDv4;
- o número de documentos no servidor deixar de ser notas + anexos + manifesto (o que
  fica à vista de propósito, abaixo, também é conferido, para que este documento não
  fique desatualizado sem ninguém perceber).

Na v0.9.41, o servidor guardou isto (cada tamanho já inclui os 60 bytes fixos de
cabeçalho, nonce e etiqueta de uma edição, ou os 48 de um pedaço de anexo). Desde a
v0.9.55, cada edição do dono soma a isso 4.762 bytes de assinaturas, sempre os mesmos:
as quatro notas mais curtas ficam todas com 5.334 bytes, a de 450 caracteres com 5.846, a
de 1.500 com 6.870, a de 6.000 com 10.966 e a de 20.000 com 25.302 (o teste mede de novo
a cada execução).

| O que foi escrito | Tamanho no servidor |
|---|---|
| Nota vazia | 572 bytes |
| Nota de 5 caracteres | 572 bytes |
| Nota de 40 caracteres | 572 bytes |
| Nota de 150 caracteres | 572 bytes |
| Nota de 450 caracteres | 1.084 bytes |
| Nota de 1.500 caracteres | 2.108 bytes |
| Nota de 6.000 caracteres | 6.460 bytes |
| Nota de 20.000 caracteres | 20.540 bytes |
| PDF de 300.422 bytes | 303.152 bytes |
| PDF de 301.422 bytes | 303.152 bytes (igual ao anterior) |
| PDF de 2.397.576 bytes | três pedaços: dois de 1.048.624 bytes e um de 1.048.625 |

Antes, cada uma dessas linhas tinha um tamanho próprio, ao byte. Agora as quatro notas
mais curtas são indistinguíveis entre si, os dois PDFs vizinhos também, e o PDF grande
diz só que tem três pedaços. As notas maiores continuam em faixas diferentes, mas cada
faixa cobre muitos tamanhos: a de 20.540 bytes, por exemplo, recebe qualquer conteúdo
entre 19 e 20 KiB.

## O que fica à vista, e por quê

| Metadado | Decisão | Motivo |
|---|---|---|
| **Hora de cada edição** | Fica | Mandar em lotes atrasaria a edição a dois em tempo real, que depende de cada mudança chegar em segundos. O servidor já vê a hora da conexão de qualquer forma. Pode voltar como opção ("modo discreto", que junta edições em intervalos) se alguém pedir |
| **Quantas notas e quantos anexos** | Fica | Esconder pediria documentos falsos, que custam espaço e tráfego para sempre e complicam a compactação. Reavaliar na versão em nuvem paga, onde o servidor é de outra pessoa (fase 14) |
| **Quem compartilha com quem, e com que papel** | Fica | O servidor precisa saber quem pode ler e quem pode gravar cada documento para aplicar a regra. Esconder isso exigiria outra arquitetura (por exemplo, credenciais anônimas), fora do escopo de um caderno pessoal |
| **Campos em claro do convite**: id da nota, papel, hora, e na troca de chaves da conta a ligação entre a identidade antiga e a nova | Resolvido na v0.9.50 | Na entrega 8b2 esses campos foram para uma parte cifrada do convite, preenchida a um tamanho mínimo único (16 KiB desde a v0.9.53, para caber o cartão de mudança com as assinaturas ML-DSA), então a parte cifrada de convites de leitor e de editor, com ou sem mudança de identidade, tem o mesmo tamanho. O convite inteiro ainda difere entre clássico e híbrido (o híbrido leva também `recipient_kem` e `kem_ct`), mas a suíte já aparece em claro. As épocas de chave também deixaram de levar o id da nota. O servidor ainda sabe o documento e o papel pela permissão que aplica (linha "Quem compartilha com quem"), e anota junto de cada convite guardado quem mandou, para quem e a hora em que o recebeu |
| **Número de pedaços de um anexo** (cerca de um por MiB) | Fica | Preencher o arquivo inteiro com o Padmé esconderia mais, mas mudaria a contagem de pedaços que o manifesto e os aparelhos com arquivos antigos esperam. O ganho é pequeno: o tamanho já fica só na faixa do megabyte |
| **Ids de notas antigas** (UUIDv7) | Fica | Trocar mudaria o documento de cada nota no servidor. Desde a v0.9.50 não aparecem mais em convites novos nem em épocas novas; só nos convites e épocas guardados antes |
| **O que sobra de uma conta apagada** (desde a v0.10.27) | Fica só o id | Apagar a conta tira do servidor as notas da conta, os aparelhos, a identidade, o cartão, o uso, a caixa de entrada e os convites que ela mandou e ainda esperavam. Ficam o id da conta, marcado como fechado (sem data), para os outros aparelhos dela ouvirem que ela acabou em vez de criá-la de novo e mandar a cópia de volta; a linha do log `event="account_deleted"` com esse id, para apagá-la de novo se uma cópia de antes for restaurada; e as edições que ela fez em notas de outras pessoas, que são conteúdo dessas notas, cifrado e com o id de um aparelho que o servidor já não liga a conta nenhuma |
| **Tamanho do cabeçalho do cofre e das épocas** | Fica | Têm tamanho praticamente fixo e não dizem nada do conteúdo. O número de chaves antigas que um convite carrega mostra quantas vezes a chave da nota mudou |

## O custo

O preenchimento gasta espaço no servidor e tráfego. No aparelho, as notas continuam
guardadas sem preenchimento; os anexos, não, porque o cofre guarda os mesmos pedaços
cifrados que vão para o servidor, e o gasto deles aparece nos dois lugares.

| Conteúdo | Quanto cresce |
|---|---|
| Edição pequena (até 512 bytes) | Até 512 bytes no total, por edição. As edições de uma nota se juntam na compactação, então o gasto não se acumula para sempre |
| De 512 bytes a 4 KiB | No máximo o dobro, ou seja, até 2 KiB a mais |
| Acima de 4 KiB | No máximo cerca de 12%; em média, perto de 6% |
| PDF de um pedaço (até 1 MiB) | Como o conteúdo acima: os dois PDFs de 300 KB cresceram 0,9% e 0,6% |
| PDF de vários pedaços | Até 1 MiB a mais, uma vez por arquivo: o de 2,3 MiB cresceu 31%; um de 10 MiB cresce no máximo cerca de 10%. O pior caso é um arquivo de pouco mais de 1 MiB, que dobra |

O último item é a escolha mais cara da entrega. A alternativa, preencher o último
pedaço só até a faixa do Padmé, gastaria bem menos, mas deixaria o servidor saber o
tamanho de um PDF grande com precisão de poucos kilobytes, o bastante para reconhecer
um artigo conhecido. Como o gasto tem teto de 1 MiB por arquivo, a entrega fica com a
opção que esconde mais. Se o espaço pesar, ela pode virar ajuste nas configurações.
