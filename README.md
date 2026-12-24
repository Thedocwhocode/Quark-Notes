<div align="center">

# Quark Notes

**Português · [English](README.en.md) · [Español](README.es.md) · [简体中文](README.zh-CN.md)**

### Escreva como num livro, pesquise como num laboratório e compartilhe sem entregar a chave.

Um app de notas para quem escreve a sério: documentos com prévia tipográfica,
quadro infinito, tarefas do dia, a revisão de literatura inteira até a tese em
ABNT e uma IA que roda no seu computador. Tudo cifrado no aparelho. O servidor
só carrega envelopes lacrados.

[![ci](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/ci.yml)
[![segurança](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/seguranca.yml/badge.svg?branch=main)](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/seguranca.yml)
[![versão](https://img.shields.io/badge/vers%C3%A3o-v0.10.33-3949ab?style=flat-square)](CHANGELOG.md)
[![licença](https://img.shields.io/badge/licen%C3%A7a-propriet%C3%A1ria-555555?style=flat-square)](#licenças)
[![motor](https://img.shields.io/badge/motor-GPL--3.0-2e7d32?style=flat-square)](engine/LICENSE)

[![conhecimento zero](https://img.shields.io/badge/conhecimento-zero-c62828?style=flat-square&logo=letsencrypt&logoColor=white)](docs/SEGURANCA.md)
[![pós-quântico](https://img.shields.io/badge/p%C3%B3s--qu%C3%A2ntico-ML--KEM%20%C2%B7%20ML--DSA-6a1b9a?style=flat-square)](docs/SEGURANCA.md)
[![offline primeiro](https://img.shields.io/badge/offline-primeiro-00695c?style=flat-square)](#três-desejos-que-costumam-brigar)
[![IA local](https://img.shields.io/badge/IA-no%20aparelho-ef6c00?style=flat-square)](#uma-ia-que-não-sai-do-seu-computador)
[![plataformas](https://img.shields.io/badge/Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-desktop-37474f?style=flat-square)](#requisitos)
[![idiomas](https://img.shields.io/badge/idiomas-pt%20%C2%B7%20en%20%C2%B7%20es%20%C2%B7%20zh-1565c0?style=flat-square)](#em-quatro-idiomas)

[![Rust](https://img.shields.io/badge/Rust-000000?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Tauri 2](https://img.shields.io/badge/Tauri-2-24c8db?style=flat-square&logo=tauri&logoColor=white)](https://tauri.app)
[![React 19](https://img.shields.io/badge/React-19-087ea4?style=flat-square&logo=react&logoColor=white)](https://react.dev)
[![Material Web](https://img.shields.io/badge/Material_Web-6750a4?style=flat-square&logo=materialdesign&logoColor=white)](https://material-web.dev)
[![Loro CRDT](https://img.shields.io/badge/Loro-CRDT-ff7a00?style=flat-square)](https://loro.dev)
[![SQLCipher](https://img.shields.io/badge/SQLCipher-003b57?style=flat-square&logo=sqlite&logoColor=white)](https://www.zetetic.net/sqlcipher/)
[![WebAssembly](https://img.shields.io/badge/WebAssembly-654ff0?style=flat-square&logo=webassembly&logoColor=white)](https://webassembly.org)
[![llama.cpp](https://img.shields.io/badge/llama.cpp-local-333333?style=flat-square)](https://github.com/ggml-org/llama.cpp)
[![Typst](https://img.shields.io/badge/Typst-239dad?style=flat-square&logo=typst&logoColor=white)](https://typst.app)

**[Veja o app](#escreva-documentos-não-só-texto) · [Pesquisa](#da-busca-à-tese-sem-sair-do-cofre) · [Requisitos](#requisitos) · [Comece agora](#comece-em-quatro-comandos) · [Segurança](docs/SEGURANCA.md) · [Novidades](CHANGELOG.md)**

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

| 📴 Offline primeiro | 🔐 Conhecimento zero | 🎓 Feito para a pesquisa | 🧠 IA no seu aparelho |
|:---:|:---:|:---:|:---:|
| O cofre mora no seu computador. A nuvem é opcional. | O servidor guarda e repassa blobs cifrados, sem nunca ter uma chave. | Da triagem PRISMA à tese em ABNT, com as citações conferidas. | Perguntas, resumo, ditado e reuniões rodam aqui, sem mandar texto a ninguém. |

![Mapa de funcionalidades](docs/diagrams/funcionalidades.png)

## Escreva documentos, não só texto

O editor fala [Quarkdown](https://github.com/iamgio/quarkdown): o Markdown que você
já conhece, mais funções para montar um documento de verdade. Os botões da barra
escrevem a sintaxe por você, e a prévia mostra a página pronta enquanto você digita.
Comentários presos às palavras e sugestões de mudança, com aceitar e recusar,
deixam duas pessoas revisarem o mesmo texto.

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

## Cada ideia no formato que ela pede

Nem tudo é parágrafo. Uma nota pode ser uma tabela, um mapa mental, um painel, um
trecho de código ou um quadro infinito, e cada uma é cifrada e sincronizada como as
outras. Duas pessoas editam ao mesmo tempo sem pisar uma na outra.

| | |
|:---:|:---:|
| ![Nota de tabela](docs/screenshots/31-tabela.png) | ![Mapa mental](docs/screenshots/32-mapa-mental.png) |
| **Tabela.** Colunas de texto, número, data, seleção e caixa de marcar; ordenar e filtrar não mexem no que foi guardado. | **Mapa mental.** Tab cria filha, Enter cria irmã, arraste para reorganizar e vire tópicos num clique. |
| ![Painel com blocos](docs/screenshots/33-painel.png) | ![Diagrama Mermaid ao lado do código](docs/screenshots/34-mermaid.png) |
| **Painel.** Blocos numa grade de 12 colunas: uma nota, as recentes, as tarefas da semana e contadores. | **Código e Mermaid.** Cores para 142 linguagens; em Mermaid, o diagrama aparece desenhado ao lado. |

<details>
<summary><b>O quadro infinito</b></summary>

| | |
|:---:|:---:|
| ![Quadro infinito](docs/screenshots/04-quadro-branco.png) | ![Organizar o quadro com palavras](docs/screenshots/20-organizar-quadro.png) |
| **Quadro.** Formas, setas, texto e notas como cartões, em Rust compilado para WebAssembly. | **Organizar.** Diga com suas palavras o que ligar, alinhar ou acrescentar; Ctrl+Z desfaz. |
| ![Colar um fluxograma em Mermaid](docs/screenshots/18-colar-mermaid.png) | ![O diagrama no quadro](docs/screenshots/19-diagrama-no-quadro.png) |
| **Diagrama.** Cole um fluxograma em Mermaid, ou peça um a partir de uma nota. | **Resultado.** Ele vira formas que você edita como as outras. |

</details>

## Ligue as ideias

Digite `[[` e escolha uma nota: o link nasce ali, e a nota de destino ganha a lista
de quem aponta para ela. O grafo mostra a rede inteira, com filtros por pasta, tipo
e data, e sugere notas parecidas que ainda não se conhecem. Quando quiser mostrar o
resultado, exporte as notas como um site estático, para abrir em qualquer navegador.

![Grafo das notas](docs/screenshots/35-grafo.png)

## O seu dia, no mesmo cofre

Um planejador completo, cifrado como as notas e sem depender de internet.

| | |
|:---:|:---:|
| ![Tarefas em quadro Kanban](docs/screenshots/26-tarefas-quadro.png) | ![Agenda do dia](docs/screenshots/27-hoje.png) |
| **Tarefas.** Entrada rápida de uma linha nos quatro idiomas ("Mandar o resumo sexta #Tese p2"), projetos em lista ou Kanban, subtarefas e repetições. | **Hoje.** Arraste uma tarefa para a grade de 15 minutos e veja se o dia ainda cabe nas horas planejadas. |
| ![Pomodoro](docs/screenshots/28-pomodoro.png) | ![Tarefas da nota](docs/screenshots/30-tarefas-da-nota.png) |
| **Pomodoro.** Foco ligado a uma tarefa, contra a estimativa; fechar a janela não perde a conta. | **Tarefas da nota.** As caixas `- [ ]` viram tarefas num clique, e cada tarefa abre a nota de onde veio. |

<details>
<summary><b>Lembretes e QR code</b></summary>

![QR code](docs/screenshots/29-qr-code.png)

**Lembretes** chegam pelo próprio sistema, mesmo com a janela minimizada ou o cofre
trancado (aí sem dizer qual tarefa). **QR code** de um link ou texto, feito neste
computador, em PNG ou SVG.

</details>

## Da busca à tese, sem sair do cofre

Para quem vive de artigos: cada etapa da revisão de literatura tem a sua ferramenta,
e o que sai de uma entra na próxima.

![Da busca à tese](docs/diagrams/pesquisa.png)

| | |
|:---:|:---:|
| ![Triagem da revisão sistemática](docs/screenshots/38-triagem.png) | ![Diagrama PRISMA 2020](docs/screenshots/39-prisma.png) |
| **Triagem.** Importa as buscas (RIS, BibTeX, CSL-JSON), tira duplicados e decide por título, resumo e texto completo; dois revisores às cegas, com kappa de Cohen. | **PRISMA 2020.** O diagrama se desenha com contas que fecham; exporta em SVG e CSV. |
| ![Leitor de PDF com destaque](docs/screenshots/36-leitor-pdf.png) | ![Matriz de extração](docs/screenshots/37-matriz.png) |
| **Leitor de PDF.** O PDF fica cifrado no cofre; um destaque vira nota ou cartão de revisão. | **Matriz de extração.** Uma linha por artigo, uma coluna por variável, cada resposta com a página e o trecho; a IA local pode sugerir. |
| ![Revisão espaçada](docs/screenshots/40-revisao.png) | ![Manuscrito em capítulos](docs/screenshots/41-manuscrito.png) |
| **Revisão espaçada.** Os destaques voltam na hora certa, com a agenda do FSRS. | **Manuscrito.** A tese em capítulos, com metas de palavras, versões para comparar e saída em PDF ABNT (Typst) e DOCX. |

![Conferir referências](docs/screenshots/42-conferir-referencias.png)

**Conferir referências** acha citações sem referência, referências nunca citadas e
artigos retratados (pela base da Retraction Watch, baixada só com a sua permissão).
Cite digitando `@doi:` ou `@pmid:`, traga a biblioteca do Zotero e gere a lista na
ABNT.

<details>
<summary><b>A biblioteca de artigos</b></summary>

| | |
|:---:|:---:|
| ![Biblioteca de artigos de uma pasta](docs/screenshots/22-biblioteca.png) | ![Ficha do artigo aberta ao lado do texto](docs/screenshots/23-ficha-do-artigo.png) |
| **Biblioteca.** Os artigos numa tabela, com filtro por texto, tipo de estudo e ano. | **Ficha.** Título, autores, revista, DOI e tipo de estudo, lidos do PDF ou da internet, com a sua permissão. |

</details>

## Uma IA que não sai do seu computador

Toda a IA é opcional e roda neste computador: llama.cpp com Gemma 4 ou Qwen3,
Whisper para a voz e EmbeddingGemma 2 para a busca por sentido. Os modelos são
baixados uma vez e conferidos por SHA-256. A nuvem só entra se você ligar, com a sua
própria chave.

> **No Windows**, o servidor do modelo de linguagem (Gemma 4 ou Qwen3) ainda não
> roda: perguntas, resumos e tradução pedem Linux ou macOS, ou a nuvem com a sua
> chave, e o resumo de reuniões, que nunca vai para a nuvem, pede Linux ou macOS. Ditado, transcrição de reuniões e a busca por sentido
> (com o e5-small) funcionam no Windows também.

- **Pergunte às notas.** A resposta vem com citações que abrem a nota de origem.
- **Busca por sentido.** "Hipertensão" encontra a nota que fala em "pressão alta", e "curva de sobrevida" acha a figura dentro do PDF.
- **Assistente e tradução.** Resume, lista tarefas, escreve um trecho ou traduz a nota, sempre numa cópia que você escolhe onde entra.
- **Ditado de qualquer lugar.** Um atalho grava, o Whisper escreve, e o texto vira nota ou vai para a área de transferência.
- **Reuniões.** Microfone e som do sistema em canais separados, transcrição ao vivo, vozes numeradas e resumo com decisões e tarefas.

![A reunião não sai do seu computador](docs/diagrams/reuniao.png)

| | |
|:---:|:---:|
| ![Janela de voz](docs/screenshots/43-voz.png) | ![Janela de reunião](docs/screenshots/44-reuniao.png) |
| **Voz.** Modelos, atalho global e o separador de vozes (28 MB), tudo baixado e apagado por aqui. | **Reunião.** Consentimento antes de gravar, aviso fixo na tela e som apagado no prazo que você escolher. |

<details>
<summary><b>Assistente e tradução</b></summary>

| | |
|:---:|:---:|
| ![Assistente de texto na nota](docs/screenshots/21-assistente.png) | ![Janela de traduzir nota](docs/screenshots/17-traduzir-nota.png) |
| **Assistente.** Resumir, lista de tarefas ou escrever um trecho. | **Traduzir.** A original fica como está; a tradução entra na mesma pasta. |

</details>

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

A senha abre o cofre com Argon2id e nunca sai do aparelho; 24 palavras recuperam
tudo se ela for esquecida. Os convites usam um envelope híbrido (X25519 com
ML-KEM-1024) e assinatura dupla (Ed25519 com ML-DSA-87), para que um computador
quântico do futuro não abra o que viaja hoje.

| | |
|:---:|:---:|
| ![Nota sensível trancada](docs/screenshots/45-nota-sensivel.png) | ![Diário de acesso](docs/screenshots/46-diario-de-acesso.png) |
| **Notas sensíveis.** Uma gaveta trancada dentro do cofre: o caso clínico pede a senha de novo, some de buscas e prévias e nunca vai para a IA da nuvem. | **Diário de acesso.** Cada abertura, exportação ou compartilhamento de uma nota sensível vira uma linha, e o diário mostra se alguma foi mexida. |

![O que o servidor vê desta nota](docs/screenshots/47-playground.png)

**O que o servidor vê.** Um playground mostra, lado a lado, a nota e o envelope
lacrado que de fato viaja.

- **Trava por inatividade**: o cofre fecha sozinho depois do tempo que você escolher, e as chaves saem da memória.
- **Exportar tudo e apagar a conta**: todas as notas numa pasta, em formatos abertos, e a conta apagada no app e no servidor, com comprovante.
- **Prazos de guarda**: o som e a transcrição de uma reunião se apagam no dia escolhido; se o cofre estiver trancado nesse dia, na próxima vez que ele for aberto.
- **PDFs num processo isolado** e imagens redesenhadas sem metadados, para um arquivo malicioso não alcançar o cofre.

Controles pensados para HIPAA, ISO 27001, SOC 2 e GDPR/LGPD estão mapeados em
**[Conformidade](docs/CONFORMIDADE.md)**; isso não é uma certificação. Como as
chaves se encaixam e como cada ataque é barrado:
**[Segurança do Quark Notes](docs/SEGURANCA.md)**.

<details>
<summary><b>Desbloqueio e senha fraca</b></summary>

| | |
|:---:|:---:|
| ![Desbloqueio do cofre](docs/screenshots/01-desbloqueio.png) | ![Senha fraca recusada](docs/screenshots/11-senha-fraca.png) |
| **Desbloqueio.** Nada fica em claro no disco. | **Senha fraca.** O medidor explica por quê, e o botão não libera. |

</details>

## Em quatro idiomas

| | |
|:---:|:---:|
| ![Escolha do idioma na entrada](docs/screenshots/15-escolher-idioma.png) | ![O app em chinês simplificado](docs/screenshots/16-app-em-chines.png) |
| **Português, inglês, espanhol e chinês simplificado**, trocados sem reiniciar. | **As notas não mudam.** Só a interface troca de idioma. |

## Requisitos

O app mede a memória e a placa de vídeo na primeira vez que a IA é aberta e sugere
o modelo que cabe, como um carro que liga o modo econômico sozinho. Sem IA, ele roda
em qualquer computador recente.

| Sistema | Versão |
|---|---|
| **Windows** | 10 ou 11, 64 bits (o WebView2 já vem no sistema) |
| **macOS** | Intel ou Apple Silicon; o som do sistema nas reuniões pede macOS 14.6+ |
| **Linux** | x64 com WebKitGTK 4.1 (Ubuntu 22.04+, Fedora 38+); som por PulseAudio ou PipeWire |

| Para usar | Memória | Disco extra |
|---|---|---|
| Notas, cofre, tarefas e Sync | 4 GB | ~150 MB |
| Busca por sentido (EmbeddingGemma 2 ou e5-small) | 4 a 8 GB | 0,3 a 0,55 GB |
| Ditado e reuniões (Whisper) | 4 GB | 61 a 575 MB, mais 28 MB para separar vozes |
| IA leve · Gemma 4 E2B (Linux e macOS) | 8 GB | ~2,8 GB |
| IA padrão · Gemma 4 E4B (Linux e macOS) | 16 GB | ~4,6 GB |

Com GPU (Vulkan, CUDA ou Metal) as respostas saem bem mais rápido. A tabela completa,
com Qwen3 e estimativas de velocidade, está no
[plano de maturidade](docs/PLANO-DE-MATURIDADE.md#requisitos-para-rodar).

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

O [plano de maturidade](docs/PLANO-DE-MATURIDADE.md) tem 21 fases, cada uma
entregando algo que funciona sozinho, e quase todas já estão no app. Por ora o app
roda só no seu computador, sem VPS: a fase 0 (o servidor de sincronização na VPS) e
o portão de abertura saíram do plano, e o servidor segue opcional para quem quiser
rodar o seu. Ainda por vir: o painel para ligar agentes de IA externos (MCP, CLI e a
IA da sua escolha com a sua chave), visões de pasta e galeria de modelos. O que muda a cada versão fica no
**[CHANGELOG](CHANGELOG.md)**.

## Comece em quatro comandos

Com Rust estável (mais o alvo `wasm32-unknown-unknown` e o `wasm-bindgen-cli`),
Node 22+ com pnpm 10 e, no Linux, as bibliotecas do WebKitGTK:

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
| Chaves, ameaças, scanners e teste de penetração | [Segurança](docs/SEGURANCA.md) · [Modelo de ameaças](docs/MODELO-DE-AMEACAS.md) |
| Os controles de HIPAA, ISO 27001, SOC 2 e GDPR/LGPD | [Conformidade](docs/CONFORMIDADE.md) |
| Compilar, rodar, testar e o portão de não regressão | [Como rodar](docs/COMO-RODAR.md) |
| Datas, repetições e a entrada rápida das tarefas | [Planejador](docs/PLANEJADOR.md) |
| A comparação com 15 apps, com fontes | [Comparação](docs/COMPARACAO.md) |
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

A gravação de reuniões e o atalho global de ditado se inspiram no
[Meetily](https://github.com/Zackriya-Solutions/meetily), da Zackriya Solutions,
e no [OpenWhispr](https://github.com/OpenWhispr/openwhispr), ambos sob a licença MIT.
Usamos as ideias, não o código. O separador de vozes usa o modelo CAM++ do
3D-Speaker, distribuído pelo [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx),
ambos sob a Apache-2.0. Os créditos ficam também em
[`docs/LICENCAS.md`](docs/LICENCAS.md).
