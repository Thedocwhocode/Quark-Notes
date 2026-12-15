<div align="center">

# Quark Notes

**Português · [English](README.en.md) · [Español](README.es.md) · [简体中文](README.zh-CN.md)**

### Escreva como num livro, desenhe como num quadro e compartilhe sem entregar a chave.

Um app de notas para quem escreve a sério: documentos com prévia tipográfica,
quadro infinito, biblioteca de artigos e uma IA que roda no seu computador.
Tudo cifrado no aparelho. O servidor só carrega envelopes lacrados.

[![ci](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/ci.yml)
[![segurança](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/seguranca.yml/badge.svg?branch=main)](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/seguranca.yml)
[![versão](https://img.shields.io/badge/vers%C3%A3o-v0.9.30-3949ab?style=flat-square)](CHANGELOG.md)
[![licença](https://img.shields.io/badge/licen%C3%A7a-propriet%C3%A1ria-555555?style=flat-square)](#licenças)
[![motor](https://img.shields.io/badge/motor-GPL--3.0-2e7d32?style=flat-square)](engine/LICENSE)
[![conhecimento zero](https://img.shields.io/badge/conhecimento-zero-c62828?style=flat-square&logo=letsencrypt&logoColor=white)](docs/SEGURANCA.md)

[![Rust](https://img.shields.io/badge/Rust-000000?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Tauri 2](https://img.shields.io/badge/Tauri-2-24c8db?style=flat-square&logo=tauri&logoColor=white)](https://tauri.app)
[![React 19](https://img.shields.io/badge/React-19-087ea4?style=flat-square&logo=react&logoColor=white)](https://react.dev)
[![Material Web](https://img.shields.io/badge/Material_Web-6750a4?style=flat-square&logo=materialdesign&logoColor=white)](https://material-web.dev)
[![Loro CRDT](https://img.shields.io/badge/Loro-CRDT-ff7a00?style=flat-square)](https://loro.dev)
[![SQLCipher](https://img.shields.io/badge/SQLCipher-003b57?style=flat-square&logo=sqlite&logoColor=white)](https://www.zetetic.net/sqlcipher/)
[![WebAssembly](https://img.shields.io/badge/WebAssembly-654ff0?style=flat-square&logo=webassembly&logoColor=white)](https://webassembly.org)

**[Veja o app](#escreva-documentos-não-só-texto) · [Comece agora](#comece-em-quatro-comandos) · [Segurança](docs/SEGURANCA.md) · [Novidades](CHANGELOG.md) · [Contribuir](#contribuir)**

![Editor com prévia ao vivo](docs/screenshots/02-editor-e-previa.png)

</div>

---

## Três desejos que costumam brigar

Os apps de notas costumam obrigar a escolher dois de três: **escrita bonita**
(Notion, Bear), **privacidade de verdade** (Standard Notes, Notesnook) e
**funcionar sem internet** (Obsidian, Logseq). O Quark Notes fica com os três.

Pense num caderno com cadeado que você leva para todo lado. Ele funciona sem
sinal. Quando alguém precisa ler uma página, você entrega a essa pessoa a chave
daquela página, e o carteiro que leva o caderno de um aparelho a outro nunca vê
o que está escrito.

| 📴 Offline primeiro | 🔐 Conhecimento zero | 📐 Documento, não só texto | 🧠 IA no seu aparelho |
|:---:|:---:|:---:|:---:|
| O cofre mora no seu computador. A nuvem é opcional. | O servidor guarda e repassa blobs cifrados, sem nunca ter uma chave. | Variáveis, caixas, colunas, tabelas e fórmulas em Quarkdown, com prévia ao vivo. | Perguntas, tradução, resumo e ditado rodam aqui, sem mandar texto a ninguém. |

## Escreva documentos, não só texto

O editor fala [Quarkdown](https://github.com/iamgio/quarkdown): o Markdown que você
já conhece, mais funções para montar um documento de verdade. Não precisa decorar
nada; os botões da barra escrevem a sintaxe por você, e a prévia mostra a página
pronta enquanto você digita.

| | |
|:---:|:---:|
| ![Prévia tipográfica](docs/screenshots/03-previa.png) | ![Galeria de capas da nota](docs/screenshots/24-galeria-de-capas.png) |
| **Prévia.** Caixas, colunas, tabela, fórmula e laço, desenhados pelo motor Quarkdown. | **Capas.** Cada modelo já aparece com os dados da própria nota; a escolhida vira a miniatura da lista. |

<details>
<summary><b>Crie o seu próprio modelo de capa</b></summary>

![Editor de modelo de capa com prévia](docs/screenshots/25-editor-de-modelo.png)

Escreva a capa em Quarkdown e veja a prévia ao vivo, com os dados desta nota.
Um título comprido diminui até caber e, se ainda assim não couber, é cortado nas
linhas que cabem, sem esconder autores nem data.

</details>

## Pense num quadro infinito

Ao lado das notas, um quadro branco feito em Rust e compilado para WebAssembly.
Ele sincroniza pelo mesmo mecanismo das notas, então duas pessoas desenham juntas
sem pisar uma na outra.

| | |
|:---:|:---:|
| ![Quadro infinito](docs/screenshots/04-quadro-branco.png) | ![Organizar o quadro com palavras](docs/screenshots/20-organizar-quadro.png) |
| **Quadro.** Formas, setas e texto, com desfazer e refazer que respeitam o que vem de outros aparelhos. | **Organizar.** Diga com suas palavras o que ligar, alinhar ou acrescentar; tudo entra de uma vez, e Ctrl+Z desfaz. |
| ![Colar um fluxograma em Mermaid](docs/screenshots/18-colar-mermaid.png) | ![O diagrama no quadro](docs/screenshots/19-diagrama-no-quadro.png) |
| **Diagrama.** Cole um fluxograma em Mermaid, ou peça um a partir de uma nota. | **Resultado.** Ele vira formas que você edita como as outras, abaixo do que já estava desenhado. |

## Uma IA que não sai do seu computador

Toda a IA é opcional e roda neste computador (llama.cpp com Gemma 4 ou Qwen3, Whisper e um
modelo de busca por sentido). Os modelos são baixados uma vez e conferidos por
SHA-256. A nuvem só entra se você ligar, com a sua própria chave.

- **Pergunte às notas.** A resposta vem com citações que abrem a nota de origem.
- **Busca por sentido.** "Hipertensão" encontra a nota que fala em "pressão alta".
- **Assistente.** Resume a nota, lista as tarefas ou escreve um trecho, que só entra onde você escolher.
- **Tradução.** Uma nota nova no idioma escolhido, com a formatação preservada.
- **Voz.** Dite uma nota ou transcreva um arquivo de áudio.

| | |
|:---:|:---:|
| ![Assistente de texto na nota](docs/screenshots/21-assistente.png) | ![Janela de traduzir nota](docs/screenshots/17-traduzir-nota.png) |
| **Assistente.** Resumir, lista de tarefas ou escrever um trecho. | **Traduzir.** A original fica como está; a tradução entra na mesma pasta. |

## Sua biblioteca científica

Para quem vive de artigos: a aba Científico transforma uma pasta numa biblioteca.

| | |
|:---:|:---:|
| ![Biblioteca de artigos de uma pasta](docs/screenshots/22-biblioteca.png) | ![Ficha do artigo aberta ao lado do texto](docs/screenshots/23-ficha-do-artigo.png) |
| **Biblioteca.** Os artigos numa tabela, com filtro por texto, tipo de estudo e ano. | **Ficha.** Título, autores, revista, DOI e tipo de estudo, lidos do PDF ou da internet, com a sua permissão. |

- **PDF no cofre**, cifrado como as notas e sincronizado com os outros aparelhos.
- **Busca dentro dos PDFs**, por palavra e por sentido.
- **Resumo estruturado** (PICOT ou o roteiro que combina com o tipo de estudo), feito pela IA local.
- **Referências** em BibTeX, RIS e CSL-JSON, para levar e trazer do Zotero, do Mendeley ou do EndNote.
- **Pastas com ícone e cor**, para achar cada assunto de relance.
- **Matriz de extração**: uma linha por artigo e uma coluna por variável, cada resposta pode levar a página e o trecho que a sustentam; exporta para CSV e planilha.
- **Triagem de revisão sistemática**: importa as buscas das bases (RIS, BibTeX, CSL-JSON), tira os duplicados, decide por título e resumo e depois pelo texto completo, com motivo, e desenha o diagrama PRISMA 2020 com contas que fecham; dois revisores triam às cegas, com as divergências lado a lado, a resolução da equipe e o kappa de Cohen; exporta em SVG e CSV.
- **Revisão espaçada dos destaques**: um destaque do PDF vira cartão num clique, e a aba Revisão o traz de volta na hora certa, com a agenda do algoritmo FSRS e a sua resposta (Esqueci, Difícil, Bom, Fácil) decidindo quando ele volta.
- **Manuscrito em capítulos**: a tese ou o artigo como um sumário de notas, uma por capítulo, seção ou subseção, cada uma com as suas palavras contadas e uma meta, e a meta do todo numa barra; exporta tudo em ordem num só arquivo Markdown.

## Compartilhe sem entregar a chave do cofre

Cada nota tem a sua própria chave. Compartilhar é entregar uma cópia dela, selada
para a outra pessoa. Remover alguém troca a chave, e quem saiu não lê mais nada
do que vier depois.

| | |
|:---:|:---:|
| ![Compartilhar uma nota](docs/screenshots/05-compartilhar.png) | ![Nota em modo somente leitura](docs/screenshots/10-somente-leitura.png) |
| **Papéis.** Cada pessoa entra como leitora ou editora, com um nome que só você vê. | **Somente leitura.** A trava não é só visual: o núcleo recusa a edição e o servidor recusa a escrita. |

<details>
<summary><b>Contatos, convites, sincronização e aparelhos</b></summary>

| | |
|:---:|:---:|
| ![Contatos verificados](docs/screenshots/07-contatos.png) | ![Convite recebido](docs/screenshots/09-convite.png) |
| **Contatos.** Impressões digitais conferidas pessoalmente (confiança no primeiro uso, TOFU). | **Convite.** Quem recebe vê de quem veio e se essa pessoa já é conhecida. |
| ![Sincronização](docs/screenshots/06-sincronizacao.png) | ![Aparelhos vinculados](docs/screenshots/08-aparelhos.png) |
| **Sincronização.** Liga e desliga quando quiser. | **Aparelhos.** A lista da conta, com revogação de um aparelho perdido. |

</details>

## Um cofre que se defende

A senha abre o cofre com Argon2id e nunca sai do aparelho. Uma senha fraca é
recusada, erros seguidos pedem espera, e 24 palavras recuperam tudo se a senha
for esquecida. Três scanners e 32 testes de ataque vigiam cada mudança.

| | |
|:---:|:---:|
| ![Desbloqueio do cofre](docs/screenshots/01-desbloqueio.png) | ![Senha fraca recusada](docs/screenshots/11-senha-fraca.png) |
| **Desbloqueio.** Nada fica em claro no disco. | **Senha fraca.** O medidor explica por quê, e o botão não libera. |

Como as chaves se encaixam, o que o servidor vê e como cada ataque é barrado:
**[Segurança do Quark Notes](docs/SEGURANCA.md)**.

## Em quatro idiomas

| | |
|:---:|:---:|
| ![Escolha do idioma na entrada](docs/screenshots/15-escolher-idioma.png) | ![O app em chinês simplificado](docs/screenshots/16-app-em-chines.png) |
| **Português, inglês, espanhol e chinês simplificado**, trocados sem reiniciar. | **As notas não mudam.** Só a interface troca de idioma. |

## Tudo o que já funciona

<details>
<summary><b>Mapa completo das funcionalidades</b></summary>

![Mapa de funcionalidades](docs/diagrams/funcionalidades.png)

| Área | O que já funciona |
|---|---|
| **Escrita** | Quarkdown com prévia ao vivo, editor por botões, catálogo de 88 funções do motor, pastas com ícone e cor, notas fixadas, busca por palavra e por sentido, lixeira e capas em Quarkdown. |
| **Quadro infinito** | Formas, setas e texto em Rust/WASM; desfazer que respeita outros aparelhos; diagramas a partir de uma nota ou de Mermaid; pedidos em palavras que o quadro confere antes de aplicar. |
| **IA local** | Perguntas às notas com citações, tradução, Assistente do editor, ditado e transcrição com o Whisper, resumo estruturado de artigos. Nuvem opcional, com a sua chave. |
| **Científico** | Biblioteca por pasta, PDF cifrado no cofre, busca dentro dos PDFs, ficha em CSL-JSON, DOI pelo Crossref ou OpenAlex com permissão, GROBID opcional, BibTeX e RIS, revisão espaçada dos destaques com FSRS, que aprende o seu ritmo. |
| **Tarefas** | Entrada rápida de uma linha nos quatro idiomas, Entrada, Próximos, projetos em lista ou quadro Kanban, subtarefas, repetições e lixeira de 30 dias, tudo cifrado e sincronizado. |
| **Hoje** | A agenda do dia: arraste uma tarefa para a grade de 15 minutos para reservar a hora, puxe a borda do bloco para mudar a duração e veja numa barra se o dia ainda cabe nas horas planejadas; também em semana. |
| **Pomodoro** | Foco de 25 minutos e pausas de 5 e 15, com tempos ajustáveis; ligue um foco a uma tarefa e o tempo vai para ela, contra a estimativa. O relógio roda no cofre, então fechar a janela não perde a conta. |
| **QR code** | Um link ou um texto vira QR code enquanto você digita, feito neste computador; copie como imagem ou salve em PNG ou SVG, com quatro níveis de correção de erros. |
| **Lembretes** | Escolha quando cada tarefa avisa (na hora, minutos antes ou dias antes num horário) e o aviso chega pelo próprio sistema, mesmo com a janela minimizada; o fim de um foco também. Funciona sem internet e pode esconder o texto da tarefa. |
| **Tarefas nas notas** | Cada nota de texto mostra as tarefas ligadas a ela; as caixas `- [ ]` viram tarefas num clique, sem repetir, e a Lista de tarefas do Assistente também. Na aba Tarefas, um clique no nome da nota, ao lado da tarefa, abre a nota de onde ela veio. |
| **Tabelas** | Uma nota de tabela com colunas de texto, número, data, seleção e caixa de marcar; ordene e filtre sem mexer no que foi guardado, e duas pessoas editam células diferentes ao mesmo tempo sem perder nada. |
| **Mapas mentais** | A ideia central à esquerda e os ramos à direita; Tab cria filha, Enter cria irmã, arraste para reorganizar, recolha ramos e transforme o mapa em tópicos com um clique. |
| **Painéis** | Uma página montada com blocos numa grade de 12 colunas: uma nota, as notas recentes, as tarefas da semana e contadores, tudo atualizado sozinho e organizável pelo teclado. |
| **Notas de código** | Trechos de código com cores para 142 linguagens (Python, R, Julia, SQL, LaTeX e outras no topo), números de linha e "Copiar código"; o app guarda e colore, nunca executa. Em Mermaid, o diagrama aparece desenhado ao lado do texto. |
| **Segurança** | Cofre SQLCipher, hierarquia de chaves com Argon2id e HKDF, frase de recuperação BIP39, senhas apagadas da memória. |
| **Sincronização** | Opcional, por WebSocket, com aparelhos vinculados por frase, revogação e poda do histórico. |
| **Compartilhamento** | Por nota, com papéis, contatos verificados e troca de chave ao remover alguém. |

</details>

## Por que não outro app?

| App | Offline | Cifrado de ponta a ponta | Compartilha cifrado | Quadro | Documento programável |
|---|:---:|:---:|:---:|:---:|:---:|
| **Quark Notes** | **S** | **S, por padrão** | **S, por nota e com papéis** | **S** | **S (Quarkdown)** |
| Obsidian | S | Opcional (Sync pago) | ? | S (Canvas) | P (plugins) |
| Notion | P | N | N | N | P (bancos de dados) |
| Logseq (DB) | S | Opcional | S (beta) | S | P (consultas) |
| Anytype | S | S, por padrão | S, o espaço inteiro | ? | P (tipos e blocos) |
| Standard Notes | S | S, por padrão | ? | N | N |

S = sim · P = parcial · N = não · ? = não confirmado. A tabela com 15 apps, as
fontes e onde os outros estão na frente: **[comparação completa](docs/COMPARACAO.md)**.

## Para onde vai

![Fases do plano de maturidade](docs/diagrams/plano-maturidade.png)

O [plano de maturidade](docs/PLANO-DE-MATURIDADE.md) tem vinte e uma fases, cada uma
entregando algo que funciona sozinho. As próximas trazem a auditoria da
criptografia, modelos e agentes de IA (com um painel para ligar o acesso de agentes
externos por MCP e pela CLI), um planejador do dia, ferramentas para mestrado,
doutorado e artigos (referências na ABNT, revisão de literatura e montagem de tese)
backlinks com grafo de notas, a publicação de notas na web e, por fim, antes do
deploy, IA local que também vê e ouve, gravação e resumo de reuniões no aparelho e
controles de segurança pensados para HIPAA, ISO 27001, SOC 2 e GDPR. O que muda a cada versão fica no
**[CHANGELOG](CHANGELOG.md)**.

## Comece em quatro comandos

Com Rust estável (mais o alvo `wasm32-unknown-unknown` e o `wasm-bindgen-cli`),
Node 22+ com pnpm e, no Linux, as bibliotecas do WebKitGTK:

```bash
pnpm install
./scripts/stage-engine.sh debug      # o motor Quarkdown, como sidecar
./scripts/build-canvas.sh release    # o quadro, em WebAssembly
pnpm --filter @quark/desktop tauri dev
```

Quer ver o app cheio, como nas capturas? Os cofres de demonstração, o servidor de
sincronização e a IA local estão em **[Como rodar](docs/COMO-RODAR.md)**.

## Por dentro

| Para saber | Leia |
|---|---|
| Como as peças se encaixam, do React ao relay | [Arquitetura](docs/ARQUITETURA.md) |
| Chaves, ameaças, scanners e teste de penetração | [Segurança](docs/SEGURANCA.md) |
| Compilar, rodar, testar e o portão de não regressão | [Como rodar](docs/COMO-RODAR.md) |
| A comparação com 15 apps, com fontes | [Comparação](docs/COMPARACAO.md) |
| As ideias de IA, voz e quadro em estudo | [Próximos passos](docs/PROXIMOS-PASSOS.md) |
| O que mudou em cada versão, com o motivo | [CHANGELOG](CHANGELOG.md) |

## Contribuir

| Arquivo | Para quê |
|---|---|
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | Preparar o ambiente, rodar o portão e abrir um pull request |
| [`SECURITY.md`](SECURITY.md) | Relatar uma falha de segurança em particular, sem issue pública |
| [`SUPPORT.md`](SUPPORT.md) | Onde pedir ajuda e o que nunca enviar (senha, frase de recuperação) |
| [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) | Como a gente se trata nas issues e nos pull requests |

## Licenças

Todo o repositório é proprietário, **exceto** a pasta `engine/`, que é um programa
separado sob a GPL-3.0-only (veja [`engine/LICENSE`](engine/LICENSE)). O app usa o
motor apenas como processo separado, sem compartilhar código com ele. O Quarkdown
original é de [iamgio/quarkdown](https://github.com/iamgio/quarkdown); o
`qd-engine` é uma reescrita independente em Rust. A licença de cada dependência e
de cada modelo baixado está em [`docs/LICENCAS.md`](docs/LICENCAS.md).

A gravação de reuniões e o atalho global de ditado que estão chegando se inspiram
no [Meetily](https://github.com/Zackriya-Solutions/meetily), da Zackriya Solutions,
e no [OpenWhispr](https://github.com/OpenWhispr/openwhispr), ambos sob a licença MIT.
Usamos as ideias, não o código, e o crédito fica também em
[`docs/LICENCAS.md`](docs/LICENCAS.md).
