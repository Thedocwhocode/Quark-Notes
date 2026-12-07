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
  próximo dia 5); "12月25日" e "5号".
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

## O que ainda não está aqui

As abas (Tarefas, Hoje, Pomodoro), os lembretes, a ligação com as notas, o QR code e o
encurtador são as próximas entregas da fase 13, cada uma no seu PR, e cada uma ganha
sua seção neste texto antes do código.
