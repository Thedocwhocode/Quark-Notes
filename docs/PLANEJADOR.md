# Planejador: o que cada função faz

Este é o texto de sala limpa da fase 13 (ver
[PLANO-DE-MATURIDADE.md](PLANO-DE-MATURIDADE.md#fase-13--dia-a-dia-planejador-pomodoro-tarefas-e-ferramentas)).
Ele descreve, com palavras nossas, como o planejador do Quark Notes se comporta. O
código em `crates/qn-planner` foi escrito a partir deste texto, sem código, texto,
tela, teste ou esquema de outro gerenciador de tarefas aberto ao lado. A ideia de ter
entrada rápida, repetição e filtros não tem dono; a forma como fazemos cada uma é esta.

> **Analogia.** É a planta da casa desenhada antes da obra. Quem constrói olha a
> planta, não a casa do vizinho.

O núcleo é puro: não lê relógio, rede nem disco. Quem chama passa a data de hoje e o
idioma, e o mesmo pedido dá sempre a mesma resposta. Isso deixa cada regra abaixo
testável com uma data fixa.

## 1. Datas e horas

- Uma data é um dia do calendário, sem fuso: "quarta" é a quarta de quem escreveu,
  onde quer que esteja. Vai de 0001-01-01 a 9999-12-31; somar dias para no primeiro ou
  no último dia em vez de estourar.
- Uma hora é hora e minuto, de 00:00 a 23:59.
- Guardadas como texto ISO (`2026-12-07`, `15:30`), legíveis em qualquer cópia do cofre.
- Somar meses mantém o dia; num mês mais curto, vai para o último dia dele (31 de
  janeiro mais um mês é 28 ou 29 de fevereiro).

## 2. A tarefa

Uma tarefa tem título, projeto (com subprojetos separados por barra, "Tese/Cap2"),
etiquetas, prioridade (P1 a P4, sendo P4 a ausência de prioridade), dia, hora,
estimativa em minutos, tempo já gasto (que o Pomodoro vai somar), regra de repetição,
tarefa mãe (para subtarefas), nota livre, dia em que foi concluída e dia em que foi para
a lixeira.

- **Concluir** uma tarefa comum marca o dia da conclusão.
- **Concluir uma tarefa que repete** não a fecha: ela ganha a próxima data da série e
  continua aberta. Quando a série acaba (passou do "até"), aí sim fecha.
- **Reabrir** desfaz a conclusão.
- **Lixeira:** a tarefa sai das listas e pode ser apagada de vez a partir de 30 dias
  depois, como as notas. Tirar da lixeira a devolve como estava.
- **Atrasada** é a tarefa aberta cujo dia já passou.
- **Progresso** de uma tarefa mãe é quantas subtarefas estão concluídas, de quantas;
  as da lixeira não contam.
- Um campo que esta versão não conhece, vindo de uma versão mais nova, é ignorado na
  leitura, e a tarefa abre do mesmo jeito.

## 3. Repetição

Uma regra tem um intervalo, um relógio e, se quiser, um fim.

**Intervalos:** a cada N dias; dias úteis (segunda a sexta); a cada N semanas, no
mesmo dia da semana da data marcada ou em dias listados; a cada N meses num dia do mês;
a cada N anos num dia e mês. Números fora da faixa são trazidos para dentro (zero vira
um, dia 40 vira 31).

**Dois relógios:**

- **Agendado** (padrão). A série fica presa à data marcada. Ao concluir, a próxima data
  é a primeira da série depois do maior entre a data marcada e o dia da conclusão. Quem
  atrasa três meses uma conta mensal não ganha três repetições vencidas: ganha a
  próxima ainda por vir. Nas semanas a cada N, o ritmo conta da semana da data marcada:
  "a cada 2 semanas na segunda" marcada numa terça volta na segunda da semana +2.
- **Fim do calendário.** Quando a próxima data da série não cabe até 9999-12-31, a série
  acaba; nunca se marca um último dia que a regra não gera.
- **Depois de concluir.** A próxima data conta do dia em que a tarefa foi feita: "regar
  a cada 3 dias depois de concluir", feita no dia 9, volta no dia 12. Num intervalo de
  meses ou anos, o dia do mês passa a ser o da conclusão.

**Fim:** "até" uma data; depois dela, a série acaba e a conclusão fecha a tarefa.

**Descrição:** toda regra sabe se dizer nos quatro idiomas ("toda segunda, quarta e
sexta", "every 2 weeks on monday", "cada mes el día 5", "每个工作日"), e a entrada
rápida entende de volta o que a descrição escreveu.

## 4. Entrada rápida

Uma linha vira uma tarefa. O que é reconhecido sai do título; o resto fica. O
analisador entende as palavras dos quatro idiomas sempre, mesmo misturadas; o idioma
escolhido só decide a ordem de dia e mês numa data com barras (03/04 é 3 de abril em
português, espanhol e chinês, e 4 de março em inglês) e o idioma das descrições.

**O que reconhece:**

- `#projeto` (não só algarismos, para que "#123" continue texto), `@etiqueta` e `p1` a `p4`.
- **Datas:** hoje, amanhã, depois de amanhã; "em 3 dias", "daqui a 2 semanas", "in 1
  month", "dentro de 2 días", "3天后"; "semana que vem" (a segunda da semana seguinte);
  dias da semana (o próximo, hoje incluso), "próxima segunda" e "segunda que vem" (a
  seguinte, hoje não conta), "下周一" (a segunda da semana seguinte); 31/12, 31/12/2026,
  31/12/26 e 2026-12-31 (sem ano, se o dia já passou, é o do ano que vem); "dia 5" (o
  próximo dia 5); "15 de março", "1º de maio de 2027", "March 15" e "5 de enero" (o mês
  por extenso, inteiro, com ou sem ano); "12月25日" e "5号".
- **Palavras de ligação** antes de uma data somem com ela, até duas: "na sexta", "para o
  dia 5", "on friday", "el viernes".
- **Horas:** 15h, 15h30, 15:30, 3pm, 3:30 pm; um número sozinho só depois de "às", "at"
  ou "a las"; "da tarde", "da noite", "in the evening", "de la noche" passam para a
  tarde; meio-dia e meia-noite; "下午3点半", "9点30分".
- **Estimativas:** 30min, 1h30min, 1.5h, 2 horas, 20 minutos, "por 2 horas", "半小时",
  "2小时". "2h" sozinho é hora, não duração.
- **Repetição:** todo dia, todo dia útil, toda semana, todo mês, todo ano; "toda
  segunda e quarta", "every monday and wednesday", "cada lunes y miércoles",
  "每周一和周三"; "a cada 3 dias", "every other week", "每3个月"; "a cada 2 semanas na
  sexta"; "todo dia 5" (todo mês no dia 5); "depois de concluir"; "até 31/12".

**Ordem de leitura.** Em cada posição, nesta ordem: marcador, "depois de concluir",
"até", repetição, data, hora, estimativa. Assim "toda segunda" é repetição antes de ser
data, "até sexta" é fim antes de ser data e "2h" é hora antes de ser duração.

**Cuidados para não engolir texto:**

- Um dia da semana solto, sem "na", "next", "toda" ou "-feira", só vira data no fim da
  linha ou logo antes de uma hora. "Revisar segunda versão" continua texto; "Revisar o
  texto segunda" e "Revisar segunda 10h" marcam a data. Em chinês o dia da semana conta
  sempre, porque a língua não usa palavra de ligação.
- "Segunda" a "sexta" são também ordinais. Só com o artigo antes ("a quinta edição")
  valem como um dia solto, e antes de um substantivo que pede ordinal ("na segunda
  versão", "para a quarta fase") nunca são data. "Na quinta" e "quinta-feira" são.
- Um intervalo ou uma lista de dias ("de 15 a 20 de março", "15 e 16 de março") fica no
  título, sem data: escolher um dos dias seria adivinhar.
- "Marco" sem "de" antes só é mês com cedilha ("capítulo 3 marco teórico"), e "may" e
  "march" em minúsculas, que são também verbos, seguem a regra do dia solto.
- O que está entre aspas é texto, mesmo parecendo data; as aspas somem do título. Uma
  aspa sem par (`5"`) é só um caractere.
- Um número sem unidade não é hora nem duração ("Ler 15 páginas").

**Como as partes se juntam:**

- Uma repetição sem data começa na primeira data da série a partir de hoje ("toda
  quarta" num domingo marca a quarta).
- "Todo mês" e "todo ano" sem dia usam o dia da data marcada ("todo mês no dia 5",
  "todo ano 25/12"), ou o de hoje.
- "Até" sem repetição é prazo e disputa com a outra data pela posição: vale a que vem
  primeiro na linha, e a outra fica no título ("Entregar até sexta amanhã" marca sexta).
- "Depois de concluir" sem repetição não significa nada e fica no título.
- "Todo mês no dia 31" guarda o 31 mesmo quando o primeiro mês é curto: fevereiro cai
  no dia 28, março volta ao 31.
- Hora sem data é para hoje, menos numa repetição que acaba antes da primeira vez: essa
  fica sem data, e não num dia que a regra não gera.
- De cada coisa vale a primeira: uma segunda hora, projeto, prioridade, estimativa ou
  repetição fica no título, como texto.

**Avisos** (aparecem embaixo do campo e não impedem criar): sem título; duas datas
ou dois "até" (vale o primeiro, o outro fica no título; três datas ainda são um aviso só); algo com forma de data que não existe
(31/02), que fica no título.

## 5. Filtros

Uma linha com operadores e termos: `@trabalho & (até amanhã | atrasadas) & !p4`.

- **Operadores:** `!` (não) liga mais forte que `&` (e), que liga mais forte que `|`
  (ou); parênteses agrupam. Até 64 níveis de parênteses e negações, contra filtros feitos
  para estourar a pilha; termos lado a lado, quantos forem, não aprofundam nada.
- **Termos:** `@etiqueta` e `#projeto` (sem acento e sem caixa; o projeto inclui os
  subprojetos, e "#tese" não pega "Teses"; o nome é comparado inteiro, então
  "#segunda-feira" é o projeto Segunda-feira e não o dia); `p1` a `p4`; atrasadas; sem data; feitas;
  recorrentes; "7 dias" ou "próximos 7 dias" (de hoje até daqui a sete); "até sexta",
  "by friday", "hasta el viernes", "周三前" (até a data, atrasadas inclusive); uma data
  sozinha (exatamente aquele dia); um texto entre aspas (procura no título, sem acento
  e sem caixa). As palavras valem nos quatro idiomas.
- **Quem entra:** as concluídas só quando o filtro fala em "feitas"; as da lixeira
  nunca.
- **Erros, cada um com nome:** filtro vazio, parêntese sem par, operador sem termo de
  um dos lados, termo desconhecido (com o texto dele) e aninhamento fundo demais.

## 6. Onde as tarefas moram (entrega 2)

As tarefas ficam no cofre cifrado, como as notas, e vão para os outros aparelhos pelo
mesmo canal cifrado. O servidor continua sem saber o que é nota e o que é tarefa: vê
só documentos cifrados.

> **Analogia.** É um caderno de tarefas guardado no mesmo cofre das notas. O carteiro
> leva o cofre fechado; não sabe que caderno vai lá dentro.

- **Um documento só, de um tipo novo.** Todas as tarefas da conta moram num documento
  do tipo `tasks`, fora da lista de notas, da busca e do compartilhamento (como as
  conversas com o assistente). Se dois aparelhos criarem o seu antes de se falarem,
  os dois ficam: a lista junta o que há em todos, e cada tarefa é escrita no documento
  em que nasceu. Tarefas novas vão para o de menor identificador, o mesmo em todo
  aparelho.
- **Campo por campo.** Cada campo de cada tarefa é um valor separado no documento
  (`t:<id>:<campo>`). Mudar o título num aparelho e concluir a mesma tarefa no outro
  guarda as duas coisas; só o mesmo campo mudado nos dois ao mesmo tempo fica com a
  última escrita. Ao salvar, só vão os campos que mudaram; um campo que ficou vazio
  sai do documento.
- **Campo que não conhecemos fica.** Um campo escrito por uma versão mais nova do app
  não é apagado por esta: ela só escreve o que mudou.
- **Apagar de vez deixa uma lápide.** Apagar tira todos os campos e deixa
  `t:<id>:gone`. Se outro aparelho editar a tarefa ao mesmo tempo, a lápide impede que
  ela volte pela metade. Uma tarefa sem título também não aparece.
- **A lixeira de 30 dias se esvazia sozinha:** ao abrir a lista, o que está na lixeira
  há 30 dias ou mais é apagado de vez.
- **Versão antiga não mexe.** Um app anterior a esta entrega leria o documento de
  tarefas como uma nota de texto vazia, e poderia salvá-lo como nota. Por isso o
  protocolo de sincronização sobe para 15: o servidor e todos os aparelhos se
  atualizam juntos, e um aparelho que ainda guardou o documento como nota o corrige
  pelo que o índice cifrado diz.

## 7. Projetos, ordem e quadro

- **Projetos aninhados** saem do caminho do projeto da tarefa ("Tese/Cap2" fica
  dentro de "Tese"). Um projeto pode existir sem tarefas: basta guardar a forma de
  vê-lo.
- **Cada projeto em lista ou quadro** (`p:view:<caminho>`, "list" ou "board"). No
  quadro, as colunas são do projeto (`p:cols:<caminho>`, uma lista de nomes); a
  tarefa guarda a coluna em que está. A primeira coluna, sem nome guardado, recebe as
  tarefas sem coluna, e a última é sempre "Feitas": soltar uma tarefa ali a conclui.
- **Ordem por arrastar.** Cada tarefa tem uma posição em texto que se ordena letra a
  letra. Pôr uma tarefa entre outras duas gera um texto entre os delas, sem mexer em
  mais nenhuma; assim dois aparelhos que reordenam ao mesmo tempo não se atropelam.
  Duas posições iguais se desempatam pelo identificador. Para quem não arrasta, há
  "subir" e "descer" no teclado.
- **Posições que não crescem sem fim.** Uma tarefa nova no fim ganha a posição mais
  curta depois da última (sobe o primeiro dígito que não é `z`), então o fim cresce
  um caractere a cada 61 tarefas. Quando uma posição nova passaria de 32 caracteres,
  ou quando os vizinhos não deixam espaço (posições iguais vindas de dois aparelhos,
  ou uma posição ausente ou estragada), todas as tarefas ganham posições novas, curtas
  e igualmente espaçadas, na ordem em que aparecem, e a mudança é feita em seguida.
  É a única vez em que mover uma tarefa grava outras.
- **Subtarefas** apontam para a mãe e aparecem logo abaixo dela, com a barrinha de
  progresso (concluídas de quantas, sem contar as da lixeira). Pôr a mãe na lixeira
  leva as filhas junto; tirá-la de lá traz de volta as que foram com ela no mesmo
  dia (a regra é o dia: uma filha posta na lixeira à parte, mas no mesmo dia da mãe,
  também volta). Apagar de vez leva só as filhas que estão na lixeira; uma filha
  ainda aberta, criada em outro aparelho enquanto a mãe estava lá, fica.
- **Nenhuma tarefa aberta some da vista.** Uma subtarefa aberta cuja mãe está
  concluída ou em outro projeto aparece em linha própria; um laço de mães (que só uma
  sincronização ruim produz) mostra uma tarefa do laço, com as outras embaixo, uma
  vez só.
- **Editar grava só o que mudou no formulário**, por cima da tarefa como ela está
  agora: se outro aparelho a concluiu ou moveu enquanto o editor estava aberto, isso
  fica. A base da comparação é a tarefa como o editor a abriu, e não a que uma
  releitura trouxe depois.
- **A vista e as colunas de um projeto** são gravadas na lista principal e apagadas
  das outras listas (as criadas sem rede), para que a escolha mais nova seja a lida.
- **Gravação em mais de uma lista.** Quando uma mudança toca tarefas de duas listas
  (só acontece depois que listas criadas sem rede se juntam), cada lista é gravada à
  parte, e a lista da mudança principal vai por último: a da tarefa nova, ou a da
  tarefa de cima numa ida ou volta da lixeira. Assim uma falha no meio nunca cria a
  tarefa duas vezes, e repetir a ação termina o que faltou. Uma mudança conta como
  salva quando fica guardada; o título e o resumo refeitos depois são só arrumação.

## 8. A aba Tarefas

- **Entrada rápida** no topo: o que se digita é lido pelo mesmo leitor da seção 4, e
  o que ele entendeu aparece como etiquetas antes de salvar. Os avisos (duas datas,
  data que não existe) aparecem ali também. O modelo local não entra nesta entrega.
- **Vistas:** Entrada (abertas sem projeto), Próximos (abertas com dia, agrupadas por
  dia, atrasadas primeiro), Feitas e Lixeira, mais cada projeto.
- **Cada tarefa** se conclui pela caixinha, abre para editar título, nota, dia, hora,
  prioridade, etiquetas e projeto, ganha subtarefas e vai para a lixeira.
- **Só neste aparelho e no cofre:** nada da aba sai do cofre a não ser cifrado.

## 9. A aba Hoje (entrega 3)

> **Analogia.** A aba Tarefas é a lista de compras; a aba Hoje é a agenda de papel aberta
> na página do dia. Tirar um item da lista e escrevê-lo às 10h na agenda é reservar a hora
> dele, e quem olha a página vê de uma vez se o dia ainda cabe na própria página.

- **Bloco.** Uma tarefa com dia e hora aparece na grade daquele dia como um bloco que
  começa na hora marcada e dura a estimativa da tarefa; sem estimativa, dura 30 minutos.
  O bloco é cortado à meia-noite: ele não passa para o dia seguinte, e a tarefa mantém a
  estimativa. O bloco tem a altura exata do seu tempo, para não invadir a faixa ao lado;
  um bloco de menos de uma hora mostra título e hora numa linha só, e um clique (ou Enter)
  nele abre um painel com concluir ou reabrir e tirar da grade. Um bloco de poucos minutos
  não tem a borda de puxar (ela cobriria a linha inteira); a duração dele muda pela lista.
- **Grade de 15 minutos.** Uma tarefa solta sobre a grade ganha aquele dia e a hora do
  espaço de 15 minutos sob o ponteiro, arredondada para baixo. Um bloco arrastado guarda
  o ponto em que foi pego e vai para a borda de espaço mais próxima do seu topo, para
  cair onde foi solto; um bloco solto onde já estava não grava nada. Puxar a borda de
  baixo de um bloco muda a estimativa da tarefa de 15 em 15 minutos contados do início
  do próprio bloco (um bloco às 09:10 cresce para 09:25, 09:40...), com 15 no mínimo.
- **Sem mouse.** Cada tarefa da lista lateral tem um campo de hora (o do próprio sistema,
  que aceita digitar) e uma escolha de duração. A hora digitada também cai no espaço de
  15 minutos e só é gravada ao sair do campo ou apertar Enter, uma vez; apagar o campo
  tira a tarefa da grade sem mudar o dia dela. Duas mudanças rápidas da mesma tarefa são
  gravadas em ordem, cada uma sobre o que a anterior deixou, e as duas pontas do dia
  planejado também, mesmo quando a lista é lida de novo no meio da fila. A borda de puxar é só para mouse e toque:
  pelo teclado, a duração vem da escolha na lista.
- **A lista do dia** mostra as tarefas abertas daquele dia e, quando o dia é hoje,
  também as atrasadas, que vêm primeiro e marcadas. Depois vêm as que têm hora, em
  ordem de hora, e por fim as sem hora, na ordem da lista.
- **O que fica na grade.** Uma tarefa feita continua no seu bloco, apagada em cinza,
  porque aquele tempo foi planejado; ela pode ser reaberta ali. Uma tarefa que se repete
  e ainda tem próxima data é a exceção: concluída, ganha essa data, continua aberta e o
  bloco vai junto; quando a série acaba, ela fica concluída como as outras. Uma tarefa na lixeira
  some da grade. O botão de fechar de um bloco tira só a hora da tarefa.
- **Blocos que se sobrepõem** dividem a largura: cada um ocupa a primeira faixa livre,
  e todos os blocos de um mesmo grupo de sobreposições ficam com a mesma largura.
- **Horas do dia planejado.** Um início e um fim (09:00 a 17:00 se nada foi escolhido)
  sombreiam a grade, e uma barra mostra o tempo reservado no dia contra essas horas,
  ficando vermelha quando passa delas. Na semana, a barra é do dia escolhido, o mesmo
  do título. As horas só aparecem depois da primeira leitura do cofre, para que uma
  mudança feita antes dela nunca grave as horas padrão por cima das salvas. O fim precisa vir depois do início; um par
  invertido é recusado na tela e no núcleo. As horas ficam no documento da lista de
  tarefas, na chave `p:day`, como `{"start":"09:00","end":"17:00"}`, e seguem a regra
  das outras chaves de configuração da seção 7: a lista de casa recebe a escolha nova e
  as outras perdem a sua. Um app antigo ignora a chave, então o protocolo não muda.
- **Semana.** A mesma grade para sete dias, de segunda a domingo; clicar no nome de um
  dia o escolhe para a lista lateral. As setas andam um dia ou uma semana, e um botão
  volta para hoje. Uma tarefa que se repete aparece só na data em que está agora: as
  próximas datas só existem quando a atual é concluída.

## 10. A aba Pomodoro (entrega 4)

> **Analogia.** O timer de cozinha fica na bancada deste aparelho; a folha onde cada
> tomate terminado é riscado fica no caderno compartilhado. Fechar a cozinha não para o
> timer, e dois aparelhos nunca riscam o mesmo tomate duas vezes.

- **Fases.** Foco de 25 minutos, pausa curta de 5 e pausa longa de 15, com uma pausa
  longa a cada 4 focos completos. Os quatro números mudam na própria aba: foco de 1 a
  180 minutos, pausa curta de 1 a 60, pausa longa de 1 a 120, e pausa longa a cada 2 a
  12 focos. Um número fora da faixa é recusado na tela e trazido para dentro dela no
  núcleo. A fase em andamento mantém a duração com que começou.
- **Uma fase por vez.** Começar uma fase com outra no relógio, rodando ou pausada, é
  recusado. A aba sugere a próxima (pausa depois de um foco completo, foco depois de
  uma pausa), destacando o botão dela, mas qualquer uma pode ser escolhida.
- **O relógio é do núcleo, não da tela.** O núcleo guarda instantes, não segundos
  contados: quando a fase começou, quanto tempo ficou pausada e desde quando está
  pausada. O que falta é calculado na hora de cada leitura, então fechar a janela ou
  deixar o computador dormir não perde nada. A tela só conta para baixo a partir do que
  o núcleo disse, e no fim pede ao núcleo que feche a fase (tentando de novo algumas
  vezes, com esperas crescentes, se essa leitura falhar); ao voltar para a frente e
  quando o dia local vira, lê o relógio de novo.
- **Fechar a fase.** Toda leitura começa perguntando se a fase já acabou. Uma fase que
  terminou com o app fechado é fechada na próxima vez que qualquer coisa olhar, com o dia
  em que terminou, contado no fuso da janela dessa leitura (se o fuso do computador mudou
  com o app fechado, vale o fuso novo). A janela mostra um aviso e toca um som curto (gerado na hora, sem
  arquivo e sem rede) uma vez por fase, em qualquer aba. Os avisos do sistema, fora do
  app, chegam junto com os lembretes.
- **Pausar e parar.** Pausar e retomar podem ser repetidos sem efeito extra. Parar antes
  do fim guarda os minutos inteiros já focados (com um minuto ou mais) como um foco que
  não foi até o fim: contam no tempo da tarefa e do dia, mas não no número de pomodoros
  completos. Parar uma pausa longa também zera a sequência de focos. Um foco parado
  antes de um minuto não deixa registro.
- **Ligado a uma tarefa.** Um foco pode ser ligado a uma tarefa aberta (não feita e fora
  da lixeira); pausas não levam tarefa. Ligar é opcional: um foco sem tarefa conta só
  para o dia. Se a tarefa for concluída no meio do foco, os minutos ainda vão para ela;
  se for apagada de vez, o foco conta só para o dia.
- **O relógio fica no aparelho.** O relógio em andamento mora nas configurações locais
  do cofre (`pomodoro_clock`) e nunca sincroniza. Assim dois aparelhos nunca registram o
  mesmo foco.
- **O registro vai para a lista de tarefas, e sincroniza.** Cada foco é um registro
  próprio no documento de tarefas: `t:<id>:f:<ciclo>` na tarefa, ou `f:<ciclo>` sem
  tarefa, com o dia local em que terminou, os minutos e se foi completo
  (`{"day":"2026-12-07","min":25,"full":true}`). Um registro por foco, e não uma soma
  num campo, para que dois aparelhos focando na mesma tarefa ao mesmo tempo guardem os
  dois (uma soma ficaria só com a última escrita). Cada ciclo é gravado uma vez só: se já
  há registro dele em qualquer lista, ele fica como está, então uma nova tentativa nunca
  conta duas vezes nem troca um foco parado por um completo; o mesmo ciclo lido de duas
  listas também conta uma vez. Tudo o que pode falhar vem antes de guardar o relógio: uma
  falha no meio deixa o relógio como estava, e a próxima leitura fecha a mesma fase de
  novo sem regravar o registro; se a fase tinha terminado sozinha, essa leitura avisa a
  janela. Se o que ficou gravado foi um foco parado, a próxima leitura para o relógio do
  mesmo jeito, sem aviso nem som (como uma parada), em vez de deixá-lo correr até virar
  um foco completo.
- **O registro segue a tarefa.** Editar, mandar para a lixeira e restaurar mantêm os
  registros; apagar de vez leva junto, como os outros campos da tarefa. Registros sem
  tarefa com mais de 30 dias são apagados de todas as listas quando um novo é gravado:
  eles só contam para o próprio dia.
- **Estimado contra gasto.** O tempo gasto de uma tarefa é o que ela já tinha mais os
  minutos de foco registrados nela; a aba Tarefas mostra esse total ao lado da estimativa
  ("25 de 30 min") e destaca quando passa dela. As listas na tela são lidas de novo
  quando um foco termina ou é parado neste aparelho.
- **O dia.** A aba mostra os pomodoros completos e os minutos de foco do dia, com o dia
  contado no fuso da janela. A lateral mostra o tempo que falta ao lado do item
  Pomodoro, em qualquer aba.
- **Versão antiga não mexe.** Um app anterior ignora os registros (são campos que ele não
  conhece e não apaga) e a chave `p:pomo` dos tempos, que segue a regra das outras chaves
  de configuração da seção 7. O protocolo não muda.

## 11. Ligação com as notas e com o Assistente (entrega 5)

> **Analogia.** Um post-it colado na página do caderno: a tarefa continua na agenda,
> mas sabe de que página veio, e a página mostra os post-its que saíram dela. Riscar o
> quadradinho na página não mexe na agenda, e vice-versa; o que liga os dois é o
> endereço da página escrito no post-it.

- **O campo `link`.** Uma tarefa pode guardar o id de uma nota (`t:<id>:link`). Uma
  tarefa liga a uma nota só: a de onde veio. O campo é opcional e gravado à parte, como
  os outros, então uma versão anterior o ignora ao ler e nunca o apaga. O núcleo só
  aceita um texto com cara de id (letras, números e hífen, até 64 caracteres).
- **Ligar só a uma nota do cofre.** Criar uma tarefa ligada, ou trocar a ligação de uma
  tarefa, pede uma nota que existe neste aparelho, fora da lixeira, e que seja uma nota
  de texto ou um quadro (nunca uma conversa, uma memória ou a própria lista de
  tarefas). Uma ligação que já estava lá fica como está ao editar outros campos, mesmo
  que a nota tenha ido para a lixeira depois, ou ainda não tenha chegado de outro
  aparelho. A tela diz "Nota fora do cofre" e oferece desligar.
- **As caixas de uma nota.** Uma caixa aberta é uma linha de lista com `[ ]` logo
  depois do marcador: `-`, `*`, `+`, ou um número com ponto ou parêntese (até três
  dígitos), com qualquer recuo. `[x]` e `[X]` são caixas feitas e ficam de fora. Linhas
  dentro de um bloco de código (entre três crases ou três tis) também ficam de fora,
  porque ali a caixa é exemplo, não tarefa; como no Markdown, o bloco só fecha numa
  cerca do mesmo caractere, pelo menos do mesmo tamanho e sem nada depois dela. Caixas sem nenhuma letra ou número, e as
  repetidas na mesma página, contam uma vez só ou nenhuma. O mesmo leitor serve ao
  Assistente, que entende uma linha do mesmo jeito.
- **"Criar das caixas".** O botão no topo da nota manda o texto como está na tela (depois
  de gravar o que foi digitado) e cria uma tarefa ligada para cada caixa aberta, no fim
  da lista. Cada caixa é lida como uma linha da entrada rápida, então
  `- [ ] Ler o capítulo até sexta #Tese` ganha o dia e o projeto. Uma caixa cujo título
  a nota já tem como tarefa (aberta ou feita) é pulada, e uma na lixeira não conta:
  apertar duas vezes não cria nada novo. Uma caixa sem título próprio (só uma data, por
  exemplo) ou com título longo demais também é pulada, sem derrubar as outras. O texto
  da nota não muda. No máximo 100 tarefas novas de uma vez (as caixas
  que já são tarefas não contam); a tela diz quantas ficaram, e um novo clique as cria.
- **O painel da nota.** Acima do texto de cada nota de texto fica "Tarefas da nota", com
  quantas das tarefas ligadas estão feitas. Aberto, ele lista as tarefas (fora as da
  lixeira) com a caixa de concluir e reabrir, e tem uma linha para escrever uma tarefa
  nova já ligada à nota. As mesmas tarefas aparecem nas abas Tarefas e Hoje.
- **O Assistente.** Um rascunho da **Lista de tarefas** ganha o botão "Criar tarefas",
  que passa as caixas abertas do rascunho pela mesma regra e as liga à nota de onde o
  rascunho saiu. As linhas `- [x]` do rascunho (o que a nota já dá como feito) não
  viram tarefa.
- **Na aba Tarefas.** Uma tarefa ligada mostra o título da nota; um clique abre a nota
  em "Todas as notas". No editor da tarefa, "Desligar" tira a ligação na hora. Os
  títulos das notas só são lidos quando alguma tarefa está ligada.
- **Versão antiga não mexe.** Um app anterior ignora o campo `link` e o mantém. O
  protocolo não muda.

## 12. Lembretes (entrega 3b)

> **Analogia.** Um despertador de cabeceira que não guarda a hora do compromisso, e sim
> "toque 15 minutos antes". Se o compromisso muda de dia, o despertador vai junto. E ele
> só toca para o que vem pela frente: acertar o relógio às 10h para uma reunião das 8h
> não faz o quarto inteiro acordar com um alarme atrasado.

- **O campo `remind`.** Uma tarefa pode ter um lembrete (`t:<id>:remind`), de um de dois
  jeitos: minutos antes da hora da tarefa (`{"before": 15}`; 0 é na hora, até uma
  semana), ou uma hora fixa alguns dias antes do dia marcado (`{"at": "09:00", "days":
  1}`; 0 é no próprio dia, até 30). "Antes da hora" só toca numa tarefa que tem hora; se
  a hora for tirada, o lembrete fica guardado e o editor avisa que ele não toca. Um
  lembrete com os dois jeitos, nenhum ou um número fora da faixa não é lido, e a tarefa
  continua com o resto. Uma versão anterior ignora o campo e o mantém; o protocolo não
  muda.
- **Quem lembra é o aparelho.** Os avisos saem pelo aviso do próprio sistema operacional
  (o plugin de avisos do Tauri, chamado só pelo lado em Rust: a janela não ganha
  permissão de aviso). Nada passa pela internet, e o servidor não sabe de lembrete
  nenhum. Cada aparelho com o app aberto avisa por conta própria, como o despertador do
  celular e o do relógio.
- **Só o que vem pela frente.** O aparelho guarda nas configurações locais do cofre
  (`reminders_seen`, nunca sincroniza) até que instante já olhou. A cada volta, cerca de
  15 segundos, toca o que caiu entre esse instante e agora e só então avança o marco.
  Por isso um lembrete marcado para um momento que já passou não toca, nem um que chega
  de outro aparelho com o momento vencido. Com o app fechado, ao abrir, toca o que caiu
  nas últimas 24 horas; o que é mais antigo fica de fora. Na primeira vez num cofre o
  marco começa agora. O marco é gravado antes de mostrar o aviso: uma falha no meio
  perde um aviso, nunca mostra o mesmo duas vezes. Com o cofre trancado nada é lido; ao
  destrancar, o que caiu nas últimas 24 horas toca. A leitura e a exibição correm sob a
  trava do cofre, então trancar ou ligar "Esconder o texto da tarefa" espera os avisos
  daquela volta, e nenhum título sai depois disso.
- **Nunca duas vezes, nem tarde demais.** Duas anotações locais completam o marco, também
  sem sincronizar. `reminders_fired` guarda cada lembrete que já tocou pelo dia e minuto
  locais (as últimas 48 horas, sempre os 256 mais novos e, por mais antigo que seja, o
  momento para o qual o lembrete de cada tarefa aponta agora): se o fuso muda e a mesma hora
  volta a cair na janela, ou o relógio que andou dias à frente é acertado para trás, ele
  não toca de novo. `reminders_armed` guarda quando o lembrete, o dia ou a hora de cada
  tarefa foi mudado neste aparelho: um lembrete marcado depois do seu momento não toca,
  mesmo que o momento ainda esteja dentro da janela que o marco vai olhar.
- **Que tarefas.** Só tarefas abertas, com dia marcado e lembrete. Uma tarefa que repete
  lembra da próxima data, porque concluir já a remarca. O relógio do sistema que volta
  para trás não toca nada até alcançar o marco.
- **O fuso.** O dia e a hora da tarefa são do calendário de quem a marcou; o instante sai
  do fuso que a janela informa (ao abrir, a cada minuto e quando a pessoa volta para o
  app). Sem esse fuso ainda, nada toca. Perto de uma troca de horário de verão, um
  lembrete do outro lado da troca pode tocar uma hora antes ou depois.
- **O texto do aviso.** O título da tarefa no alto; embaixo, o dia (hoje, amanhã ou a
  data), a hora quando há, e o projeto. Quatro ou mais de uma vez (ao abrir o app depois
  de um tempo fechado) viram um aviso só, com o número e os três primeiros títulos. Nas
  Configurações, "Esconder o texto da tarefa" troca o título e o projeto por "Lembrete do
  Quark Notes", para quem não quer o texto na tela bloqueada; "Avisos do sistema"
  desligado não mostra nada e avança o marco, para que religar não despeje o que passou.
  "Testar aviso" mostra um aviso de exemplo. As duas escolhas são deste aparelho.
- **O Pomodoro.** Quando uma fase acaba e a janela do app não está em foco, sai também um
  aviso do sistema ("Foco concluído" ou "Pausa concluída"). Com a janela em foco, ficam o
  aviso e o som da própria aba, como antes. Quem fecha a fase sem foco é o laço dos avisos,
  e ele manda à janela o evento `pomodoro` com o estado novo, para a lista de tarefas
  mostrar o foco gravado sem fechar a fase de novo nem tocar o som. Uma fase que terminou
  com o app fechado é fechada ao abrir: se a janela abrir sem foco, o aviso do sistema
  sai nesse momento, atrasado; com a janela em foco, a aba avisa como de costume.
- **No editor e na lista.** O editor da tarefa tem "Lembrete": com hora, na hora, 5, 15 ou
  30 minutos, 1 ou 2 horas ou 1 dia antes; sem hora, no dia, 1 ou 2 dias antes ou uma
  semana antes, numa hora escolhida (9h até a pessoa mudar). Um lembrete que veio de
  outro aparelho e não é um desses aparece como está e fica, se não for trocado. A linha
  da tarefa mostra um sino quando há lembrete.

## O que ainda não está aqui

O QR code e o encurtador são as próximas entregas da fase 13, cada uma no seu PR, e cada
uma ganha sua seção neste texto antes do código.
