# A história do Quark Notes

Voltar ao [README](../README.md)

Como o app foi feito, passo a passo: o problema de cada etapa, os caminhos que existiam, o
que foi escolhido e por quê. As fontes são o [CHANGELOG](../CHANGELOG.md), o
[plano de maturidade](PLANO-DE-MATURIDADE.md) e o [modelo de ameaças](MODELO-DE-AMEACAS.md).
Quando o motivo de uma decisão não foi escrito na época, aqui aparece só a decisão.

## Sumário

- [Como o trabalho foi dividido](#como-o-trabalho-foi-dividido)
- [1. A fundação](#1-a-fundação)
- [2. O plano](#2-o-plano)
- [3. A IA que fica em casa](#3-a-ia-que-fica-em-casa)
- [4. A biblioteca científica](#4-a-biblioteca-científica)
- [5. A auditoria da criptografia](#5-a-auditoria-da-criptografia)
- [6. A defesa contra arquivos](#6-a-defesa-contra-arquivos)
- [7. O dia a dia e os tipos de nota](#7-o-dia-a-dia-e-os-tipos-de-nota)
- [8. Da referência à tese](#8-da-referência-à-tese)
- [9. Links, grafo e site](#9-links-grafo-e-site)
- [10. Modelos novos, reuniões e conformidade](#10-modelos-novos-reuniões-e-conformidade)
- [11. O app na mão de quem usa](#11-o-app-na-mão-de-quem-usa)
- [O que os erros ensinaram](#o-que-os-erros-ensinaram)
- [O que ficou em aberto](#o-que-ficou-em-aberto)

## Como o trabalho foi dividido

Uma pessoa mantém o projeto e trabalha com uma IA, o Claude Code. É a relação entre o dono
de uma obra e o mestre: um sabe para que serve a casa, o outro sabe levantar a parede, e
nenhuma parede é dada por pronta sem o prumo.

| Quem | O que faz | Exemplos registrados |
|---|---|---|
| **A pessoa** | Define o que entra e em que ordem, escolhe entre caminhos, aprova dependências, autoriza a mesclagem e publica | Pediu a defesa contra arquivos e as fases acadêmicas (02/12) e a de reuniões e conformidade (14/12); deixou o MedGemma de fora pela licença; pausou o servidor na VPS (24/12) |
| **A IA** | Pesquisa, escreve planos, código, testes e documentos, e audita o próprio trabalho | O modelo de ameaças listou treze achados no código que já existia |
| **As máquinas** | Repetem as conferências sem cansar | Portão, testes em Postgres e pgrust, modelos de verdade, três scanners, fuzzing |
| **Um revisor automático** | Lê cada mudança com outros olhos | O CodeRabbit comentou os pull requests; o CHANGELOG conta os achados e o que foi feito com eles |

Quatro regras valeram do começo ao fim:

1. **Cada correção tem um teste que falha sem ela.** Em várias revisões, a correção foi desfeita de propósito para ver o teste falhar.
2. **Nada entra sem passar pelo portão** (`scripts/check.sh`), e um teste não se desliga para ele passar.
3. **Dependência nova só com aprovação**, licença conferida e, em regra, mais de duas semanas de publicada, para uma versão adulterada ter tempo de ser descoberta.
4. **Cada versão abre em linguagem simples**: o que mudou para quem usa, antes dos nomes de arquivos.

## 1. A fundação

*30/11/2026 · v0.1 a v0.2.7*

A v0.1 já trazia o cofre cifrado, o motor de documentos, o quadro infinito e a
sincronização em que o servidor não lê nada.

- **O motor num processo separado.** O Quarkdown reescrito em Rust está sob a GPL, e o app é proprietário. O motor virou um programa à parte, que conversa por mensagens, como um editor que chama o `git` sem virar GPL.
- **A v0.1 terminou com uma lista honesta do que faltava**, e a v0.2 resolveu quase toda ela. O ponto principal: quem era removido de uma nota continuava lendo o que vinha depois. Desde então, remover alguém troca a chave da nota.
- **O que foi recusado:** o protocolo OPAQUE, de login com senha. Os aparelhos já entram com uma identidade própria e nenhuma senha chega ao servidor, então ele não teria função.
- **Atacar o próprio app cedo.** A v0.2.4 trouxe 32 testes de ataque, e os scanners passaram a rodar em todo pull request. A primeira varredura completa e a revisão automática acharam seis pontos (v0.2.5). Um deles: atrás de um proxy, o servidor lia um campo de endereço que o próprio cliente podia escrever, e assim dava para escapar dos limites de login.

## 2. O plano

*30/11/2026 · v0.2.8*

Havia muito a fazer e nenhuma ordem. O [plano de maturidade](PLANO-DE-MATURIDADE.md) dividiu
o caminho em fases com uma condição: se o trabalho parasse em qualquer uma, o app já seria
melhor que antes. Começou com nove fases e hoje tem 21, de 0 a 20. As novas entraram no
caminho, cada uma com objetivo, entregas, riscos e um "pronto quando".

## 3. A IA que fica em casa

*30/11 a 02/12/2026 · v0.3.0 a v0.8.0*

| Problema | Caminhos | Escolha e motivo |
|---|---|---|
| Achar uma nota pelo sentido | ONNX com uma extensão em C no banco, ou um modelo em Rust puro com tabela comum | Rust puro (candle). O projeto proíbe código `unsafe` e extensões em C, e comparar os vetores um a um leva poucos milissegundos num cofre pessoal |
| Responder perguntas sem inventar | Um agente que decide o que ler, ou uma ordem fixa | Ordem fixa: buscar primeiro, responder depois, com citações. Fica fácil conferir e serve a modelos pequenos |
| Rodar o modelo sem abrir uma porta | Porta de rede local, ou um canal privado do sistema | `llama-server` num processo à parte, por um socket numa pasta privada |
| Lembrar entre conversas | Uma biblioteca de memória, ou o próprio cofre | O cofre, que já guarda, cifra e sincroniza. Outra biblioteca traria mais arquivos para proteger |
| Deixar o modelo mexer no quadro | Dar acesso direto, ou só propostas | O modelo escreve um pedido, o núcleo confere cada linha e tudo entra junto: um Ctrl+Z desfaz |
| Usar um modelo da nuvem | Biblioteca pronta, com cerca de 25 pacotes novos, ou HTTP direto | HTTP direto, com o cliente que já baixava os modelos. Só com a chave da pessoa, e desligado de início |

No mesmo período, a interface trocou o MUI pelo Material Web (v0.4.1 e v0.4.2), a biblioteca
oficial do Material 3. O risco ficou escrito: ela está em manutenção, à espera de novos
mantenedores. Se parar, o plano é copiar para o projeto os componentes que o app usa.

## 4. A biblioteca científica

*02/12/2026 · v0.9.0 a v0.9.17*

Artigos ganharam ficha, capa, resumo estruturado e uma pasta com tabela. A regra foi mostrar
de onde vem cada dado e só ir à internet com permissão, porque metadado errado engana mais
que metadado ausente. Foi também quando o README virou vitrine e as notas de cada versão
foram para o CHANGELOG (v0.9.17).

## 5. A auditoria da criptografia

*03 a 06/12/2026 · v0.9.18 a v0.9.57*

Cada fase anterior tinha aberto um caminho novo por onde um dado poderia sair do aparelho.
A auditoria começou por um documento, e não por código: o
[modelo de ameaças](MODELO-DE-AMEACAS.md), com quem poderia atacar, o que cada um vê e treze
achados.

- **O leitor que podia escrever.** Leitor e editor recebiam a mesma chave, e só o servidor impedia o leitor de escrever. Agora cada edição é assinada por quem a escreveu (v0.9.24).
- **Apagar que não apagava.** "Apagar para sempre" deixava cópias cifradas no servidor. Passou a apagá-las lá também (v0.9.45).
- **Trocar as chaves da conta.** Se a chave mestra vazasse, trocar a senha não adiantaria. A troca completa, com 24 palavras novas, veio em seis etapas (v0.9.25 a v0.9.30).
- **Preparar para o computador quântico.** Um envelope copiado hoje poderia ser aberto no futuro. Convites e assinaturas passaram a combinar o método atual com um pós-quântico (v0.9.48 a v0.9.55). A pessoa escolheu a opção mais firme, trocar na hora, e pediu para fechar também a fresta que sobrava (v0.9.56).
- **Testes que atacam sozinhos.** Milhares de entradas estragadas (v0.9.42) e um fuzzer que aprende com cada tentativa (v0.9.44). Os primeiros acharam um ponto real numa troca de chave.
- **Vigiar a qualidade.** Em v0.9.31 havia 5.696 linhas repetidas e 1.040 funções sem comentário. Virou regra que esses números só podem cair, e que código novo não aumenta nenhum dos dois.

## 6. A defesa contra arquivos

*06 e 07/12/2026 · v0.9.58 a v0.9.67*

Um servidor que não lê o conteúdo também não consegue procurar vírus nele. A resposta foi
uma regra: **o servidor nunca interpreta um arquivo**, só guarda e repassa. A inspeção
acontece no aparelho, onde os PDFs são lidos por um processo separado, trancado pelo sistema
no Linux. Entraram também cotas, limpeza de arquivos órfãos, consulta opcional ao antivírus
do computador e um [roteiro de incidente](ROTEIRO-DE-INCIDENTE.md).

## 7. O dia a dia e os tipos de nota

*07 a 11/12/2026 · v0.9.68 a v0.9.81*

- **Sala limpa.** A inspiração do planejador, o OpenTodo, é AGPL: copiar um trecho obrigaria a abrir o app inteiro sob a mesma licença. Por isso veio primeiro uma [especificação própria](PLANEJADOR.md), e o código foi escrito a partir dela, sem o original aberto ao lado.
- **Cada nota no seu formato.** Tabela, mapa mental, painel, código e Mermaid. A gravação é feita célula a célula, ideia a ideia ou bloco a bloco, para dois aparelhos mexerem em partes diferentes ao mesmo tempo sem um apagar o trabalho do outro. Se os dois mudam a mesma célula, fica um dos valores.
- **O vidro.** A pessoa pediu para avaliar a biblioteca glisse, de efeito de vidro. Ela traz componentes com estilo próprio, que brigariam com os do Material Web, então o efeito foi feito com o CSS que o app já tinha, só nas superfícies flutuantes (v0.9.81).

## 8. Da referência à tese

*11 a 14/12/2026 · v0.9.80 a v0.9.98*

| Problema | Escolha e motivo |
|---|---|
| O estilo ABNT disponível descreve a norma de 2002 | Estilo próprio sobre a `hayagriva`, conferido com os exemplos das normas vigentes |
| Ler PDFs dentro do app | PDF.js, carregado só quando o primeiro PDF é aberto |
| Quando rever cada destaque | FSRS, que calcula o prazo e, com respostas bastantes, se ajusta à memória da pessoa |
| Paginar a tese no formato da norma | Typst para o PDF, porque o motor Quarkdown não pagina nesse formato; o DOCX é escrito pelo próprio app |
| Dois revisores decidirem sem se influenciar | Triagem às cegas, com a concordância medida pelo kappa de Cohen |

Cada biblioteca nova foi aprovada antes de entrar: `hayagriva` em 11/12, PDF.js em 12/12,
FSRS e Typst em 13/12.

## 9. Links, grafo e site

*14 e 15/12/2026 · v0.9.99 a v0.10.5*

- **O link guarda só o código da nota.** Renomear não quebra nada, e compartilhar uma nota não conta os títulos das outras.
- **Publicar começou por uma avaliação escrita.** Ela comparou três caminhos ([o documento](PUBLICACAO-NA-WEB.md)). Venceu exportar um site, que é de graça e não depende de servidor. Publicar por link ficou para uma versão paga em nuvem, depois de revisão jurídica.

## 10. Modelos novos, reuniões e conformidade

*15 a 22/12/2026 · v0.10.6 a v0.10.31*

- **A medição escolheu o modelo.** 50 perguntas sem rede, na mesma máquina de 4 núcleos e 16 GB:

  | Modelo | Acertos | Tempo médio |
  |---|---|---|
  | Gemma 4 E4B | 50 de 50 | 16,0 s |
  | Qwen3-4B | 49 de 50 | 19,5 s |
  | Gemma 4 E2B | 50 de 50 | 6,0 s |

  O E4B virou o padrão para 16 GB, e o E2B, a sugestão para 8 GB. "Acerto" aqui é citar a nota certa ou dizer que a resposta não está nas notas; o texto da resposta não foi corrigido.
- **Ditado de qualquer lugar.** Em outro app, o texto vai para a área de transferência, em vez de o Quark Notes simular o teclado.
- **Reuniões.** As ideias vêm do Meetily e do OpenWhispr, sem usar o código. O som pode ser apagado no prazo escolhido.
- **Conformidade sem carimbo.** Notas sensíveis, diário de acesso, exportar tudo e apagar a conta estão ligados às normas em [Conformidade](CONFORMIDADE.md). Isso não é certificação: ela depende de um auditor de fora.

## 11. O app na mão de quem usa

*22 a 26/12/2026 · v0.10.32 a v0.11.7*

- **Usar de verdade.** Ao abrir o app instalado, o Mermaid falhou, embora passasse nos testes (v0.10.32). Um teste de ponta a ponta trouxe depois uma lista de correções (v0.10.34).
- **Sem VPS, por ora.** Em 24/12 a pessoa decidiu que o app roda só no computador de cada pessoa. O servidor segue no repositório, para quem quiser rodar o seu.
- **Uma cara própria.** A marca e a abertura, com um buraco negro, um livro de magia e seis símbolos (v0.10.35).
- **Instaladores e atualização assinada (v0.11.0).** Quem controla a chave de assinatura controla o que entra no computador de todos. Por isso o trabalho foi repartido em três: o que compila não vê a chave, o que assina não compila, e o que publica não tem a chave. A publicação é um clique de uma pessoa.
- **O retorno do uso (v0.11.1).** A triagem não mostrava o resumo na etapa "Título e resumo", a data só valia num formato e o cartão de revisão entregava a resposta junto com a pergunta. Os três foram corrigidos.
- **A chave pública entrou no app (v0.11.2).** Em 25/12/2026, nenhuma versão tinha sido publicada para baixar.
- **Tudo na mesma régua (v0.11.3).** A pessoa notou caixas, campos e botões fora de linha. Cada tela tinha as próprias margens. As medidas passaram para um lugar só, e um teste avisa quando uma tela usa um estilo que não existe.
- **Os primeiros minutos (v0.11.4 e v0.11.5).** O app foi instalado do zero e usado como por quem o abre pela primeira vez. Foi assim, e não nos testes automáticos, que apareceu o pior defeito: a busca escrevia dentro da nota aberta. Cada parte funcionava sozinha; o erro morava no caminho entre duas telas. A v0.11.5 fechou a segunda metade da lista: o app passou a dizer que salvou, e a pedir de volta três das 24 palavras no dia em que são anotadas. A v0.11.6 fez essa pergunta sobreviver ao fechamento do app no meio do caminho. A v0.11.7 trouxe a busca para dentro do leitor de PDF.

## O que os erros ensinaram

| O que aconteceu | O que ensinou |
|---|---|
| O Mermaid funcionava nos testes e falhava no app, porque o app congela o molde comum dos objetos do JavaScript (v0.10.32) | Teste não substitui abrir o programa instalado |
| Com 2.000 artigos, abrir a lista travava a janela por 15,8 s; hoje a maior parada ao abrir é de 0,1 s (v0.10.34) | Testar com um cofre grande, e não só com o de exemplo |
| Montar o índice de 10.000 notas levava 27 s, porque gravar uma nota relia tudo; o defeito apareceu ao preparar um teste (v0.10.0) | Medir o custo de gravar, e não só o de buscar |
| "1.500" virava 1,5 numa tabela em português (v0.10.34) | Número e data dependem do idioma. O que já foi guardado errado o app não tem como adivinhar, e a nota da versão pede para conferir |
| Os três modelos erravam as mesmas duas perguntas (v0.10.6) | Quando todos erram igual, o defeito costuma estar antes deles: era a busca |
| O DOI impresso num PDF podia ser de um artigo citado (v0.9.5) | Um dado sem origem certa é sugestão, e não fato |
| Desde a v0.3.1, algumas cópias do som ditado eram só liberadas, e não apagadas da memória. A v0.10.12 passou a apagar as do app e disse que as do motor de transcrição seguem só liberadas | Dizer o limite exato de uma promessa de privacidade |
| "Apagar para sempre" deixava cópias no servidor (achado da v0.9.18, fechado na v0.9.45) | Conferir a promessa em todos os lugares onde o dado mora |

## O que ficou em aberto

- **A licença do app.** Hoje ele é proprietário e só o motor é GPL-3.0. Em 25/12/2026 ficou decidido que ele segue fechado enquanto um grupo pequeno de convidados testa; a escolha volta à mesa depois disso.
- **A primeira publicação**, os certificados pagos da Microsoft e da Apple e o servidor na VPS.
- **O modelo de linguagem no Windows** e a tranca do leitor de PDF no Windows e no macOS.
- **O resto da fase 11**: visões de pasta, etiquetas, galeria de modelos e agentes de fora.

A lista comentada está em [Próximos passos](PROXIMOS-PASSOS.md).
