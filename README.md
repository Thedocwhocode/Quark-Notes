<div align="center">

<img src="docs/logo.webp" width="260" alt="Logo do Quark Notes: um livro aberto sob um buraco negro, com os símbolos da medicina, da inteligência artificial, da ciência, da física, da matemática e das redes neurais em volta">

# Quark Notes

**Português · [English](README.en.md) · [Español](README.es.md) · [简体中文](README.zh-CN.md)**

### Escreva como num livro, pesquise como num laboratório e compartilhe sem entregar a chave.

Um app de notas para quem escreve a sério: documentos com prévia tipográfica,
quadro infinito, tarefas do dia, a revisão de literatura inteira até a tese em
ABNT e uma IA que roda no seu computador. Tudo cifrado no aparelho. O servidor
só carrega envelopes lacrados.

[![ci](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/ci.yml)
[![segurança](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/seguranca.yml/badge.svg?branch=main)](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/seguranca.yml)
[![versão](https://img.shields.io/badge/vers%C3%A3o-v0.11.7-3949ab?style=flat-square)](CHANGELOG.md)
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

[![Baixar para Windows](https://img.shields.io/badge/%E2%AC%87%20Windows-0067b8?style=for-the-badge)](https://github.com/Thedocwhocode/Quark-Notes/releases/download/v0.11.7/Quark-Notes_0.11.7_x64-setup.exe)
[![Baixar para Mac com chip Apple](https://img.shields.io/badge/%E2%AC%87%20Mac%20%C2%B7%20Apple-333333?style=for-the-badge)](https://github.com/Thedocwhocode/Quark-Notes/releases/download/v0.11.7/Quark-Notes_0.11.7_aarch64.dmg)
[![Baixar para Mac com processador Intel](https://img.shields.io/badge/%E2%AC%87%20Mac%20%C2%B7%20Intel-333333?style=for-the-badge)](https://github.com/Thedocwhocode/Quark-Notes/releases/download/v0.11.7/Quark-Notes_0.11.7_x64.dmg)
[![Baixar para Linux (Ubuntu e Debian)](https://img.shields.io/badge/%E2%AC%87%20Linux-2e7d32?style=for-the-badge)](https://github.com/Thedocwhocode/Quark-Notes/releases/download/v0.11.7/Quark-Notes_0.11.7_amd64.deb)

**[Baixe e instale](#baixe-e-instale) · [Veja o app](#escreva-documentos-não-só-texto) · [Pesquisa](#da-busca-à-tese-sem-sair-do-cofre) · [Requisitos](#requisitos) · [Rodar pelo código](#comece-em-quatro-comandos) · [Segurança](docs/SEGURANCA.md) · [Novidades](CHANGELOG.md) · [Como foi feito](#como-desenvolvemos)**

![Editor com prévia ao vivo](docs/screenshots/02-editor-e-previa.png)

</div>

---

## Baixe e instale

Não precisa de terminal nem de saber programar: clique no arquivo do seu computador, abra
o que baixou e siga a tela.

| Seu computador | Clique para baixar | Tamanho |
|---|---|---|
| **Windows** 10 ou 11 | **[Baixar para Windows](https://github.com/Thedocwhocode/Quark-Notes/releases/download/v0.11.7/Quark-Notes_0.11.7_x64-setup.exe)** (`.exe`) | 38 MB |
| **Mac com chip Apple** (M1 ou mais novo) | **[Baixar para Mac Apple](https://github.com/Thedocwhocode/Quark-Notes/releases/download/v0.11.7/Quark-Notes_0.11.7_aarch64.dmg)** (`.dmg`) | 64 MB |
| **Mac com processador Intel** | **[Baixar para Mac Intel](https://github.com/Thedocwhocode/Quark-Notes/releases/download/v0.11.7/Quark-Notes_0.11.7_x64.dmg)** (`.dmg`) | 69 MB |
| **Linux**: Ubuntu ou Debian | **[Baixar para Ubuntu e Debian](https://github.com/Thedocwhocode/Quark-Notes/releases/download/v0.11.7/Quark-Notes_0.11.7_amd64.deb)** (`.deb`) | 73 MB |
| **Linux**: outras distribuições | **[Baixar para outros Linux](https://github.com/Thedocwhocode/Quark-Notes/releases/download/v0.11.7/Quark-Notes_0.11.7_amd64.AppImage)** (`.AppImage`) | 145 MB |

**Qual é o meu Mac?** Abra o menu da maçã, no canto da tela, e clique em *Sobre Este Mac*.
Se aparecer "Chip Apple", é o primeiro; se aparecer "Intel", é o segundo.

**O sistema vai estranhar na primeira vez, e isso é esperado.** O projeto ainda não tem os
certificados pagos da Microsoft e da Apple, então o computador diz que não conhece o
fabricante. É como o porteiro que pede para confirmar uma visita nova. Continue só se você
baixou por esta página.

<details>
<summary><b>Windows, passo a passo</b></summary>

1. Abra o arquivo `.exe` que você baixou. Se o navegador perguntar, escolha *Manter*.
2. Na tela azul "O Windows protegeu o computador", clique em *Mais informações* e depois em
   *Executar assim mesmo*.
3. Siga o instalador e abra o Quark Notes pelo menu Iniciar.

No Windows, as perguntas às notas, os resumos e a tradução com a IA local ainda não
funcionam. O resto, sim.

</details>

<details>
<summary><b>Mac, passo a passo</b></summary>

1. Abra o arquivo `.dmg` e arraste o Quark Notes para a pasta *Aplicativos*.
2. Tente abrir o app uma vez. O macOS vai recusar.
3. Vá em *Ajustes do Sistema > Privacidade e Segurança* e clique em *Abrir Mesmo Assim*.

</details>

<details>
<summary><b>Linux, passo a passo</b></summary>

- **Ubuntu ou Debian (`.deb`):** dê dois cliques no arquivo, clique em *Instalar* e digite a
  sua senha. Se nada abrir, use o arquivo das outras distribuições.
- **Outras distribuições (`.AppImage`):** clique no arquivo com o botão direito, abra
  *Propriedades*, marque que ele pode ser executado e dê dois cliques.

</details>

**É de graça**, para uso pessoal, estudo ou trabalho. O que pode e o que não pode está na
[Permissão de uso](docs/PERMISSAO-DE-USO.md).

**Na primeira abertura**, você cria uma senha e o app mostra 24 palavras. Anote-as em papel e
guarde bem: se esquecer a senha, só elas abrem o seu cofre.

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
| **Triagem.** Importa as buscas (RIS, BibTeX, CSL-JSON), tira duplicados e decide por título, resumo e texto completo, com o resumo escrito embaixo do título; dois revisores às cegas, com kappa de Cohen. | **PRISMA 2020.** O diagrama se desenha com contas que fecham; exporta em SVG e CSV. |
| ![Leitor de PDF com destaque](docs/screenshots/36-leitor-pdf.png) | ![Matriz de extração](docs/screenshots/37-matriz.png) |
| **Leitor de PDF.** O PDF fica cifrado no cofre; um destaque vira nota ou cartão de revisão, e Ctrl+F (⌘F no Mac) busca no arquivo inteiro. | **Matriz de extração.** Uma linha por artigo, uma coluna por variável, cada resposta com a página e o trecho; a IA local pode sugerir. |
| ![Revisão espaçada](docs/screenshots/40-revisao.png) | ![Manuscrito em capítulos](docs/screenshots/41-manuscrito.png) |
| **Revisão espaçada.** O destaque volta na hora certa, pela agenda do FSRS, e o cartão pergunta antes de mostrar o trecho. | **Manuscrito.** A tese em capítulos, com metas de palavras, versões para comparar e saída em PDF ABNT (Typst) e DOCX. |

![Conferir referências](docs/screenshots/42-conferir-referencias.png)

**Conferir referências** acha citações sem referência, referências nunca citadas e
artigos retratados (pela base da Retraction Watch, baixada só com a sua permissão).
Cite digitando `@doi:` ou `@pmid:`, traga a biblioteca do Zotero e gere a lista na
ABNT. O dia de cada busca entra como você escreve (24/12/2026 ou 2026-12-24), e o app o
repete por extenso para você conferir.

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
> chave. O resumo de reuniões, que nunca vai para a nuvem, pede Linux ou macOS.
> Ditado, transcrição de reuniões e a busca por sentido (com o e5-small) funcionam no
> Windows também.

- **Pergunte às notas.** A resposta vem com citações que abrem a nota de origem. "Lembre que…" guarda uma lembrança no cofre para as próximas conversas.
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

Compartilhar e ligar um segundo aparelho passam por um servidor de sincronização. Ainda
não existe um público: quem quiser essa parte roda o seu, com o
[passo a passo](docs/COMO-RODAR.md). Todo o resto do app funciona sem ele.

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
- **PDFs num processo separado** e imagens redesenhadas sem metadados, para um arquivo malicioso ficar longe do cofre. No Linux o sistema ainda tranca esse processo (seccomp e, nos kernels que o têm, Landlock); no macOS ele tem limites de arquivo e de processador, e no Windows essa tranca ainda falta.
- **Chaves trocadas quando for preciso**: 24 palavras novas se você achar que as antigas vazaram, e "Esquecer versões anteriores" para limpar o histórico de uma nota.
- **Antivírus do computador**: se houver ClamAV ou Microsoft Defender, o app pode consultá-lo antes de salvar a cópia de um anexo. O Defender pode mandar o arquivo à Microsoft, conforme a configuração do Windows, e nesse caso o app pergunta antes.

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

Na primeira vez que a IA é aberta, o app mede a memória e os núcleos do processador e
sugere o modelo que cabe, como um carro que liga o modo econômico sozinho. Sem IA, ele
roda em qualquer computador recente.

| Sistema | Versão |
|---|---|
| **Windows** | 10 ou 11, 64 bits (o WebView2 já vem no sistema) |
| **macOS** | 11 ou mais novo, Intel ou Apple Silicon; o som do sistema nas reuniões pede macOS 14.6+ |
| **Linux** | x64 com WebKitGTK 4.1 (Ubuntu 22.04+, Fedora 38+); som por PulseAudio ou PipeWire |

| Para usar | Memória | Disco extra |
|---|---|---|
| Notas, cofre, tarefas e Sync | 4 GB | ~150 MB |
| Busca por sentido (EmbeddingGemma 2 ou e5-small) | 4 a 8 GB | 0,3 a 0,5 GB, mais 0,55 GB para achar imagens |
| Ditado e reuniões (Whisper) | 4 GB | 61 a 575 MB, mais 28 MB para separar vozes |
| IA leve · Gemma 4 E2B (Linux e macOS) | 8 GB | ~2,8 GB |
| IA padrão · Gemma 4 E4B (Linux e macOS) | 16 GB | ~4,6 GB |

Num computador com processador Intel ou AMD, o modelo de linguagem precisa das instruções
AVX2, presentes nos Intel desde 2013 e nos AMD desde 2015; se faltarem, o app avisa. O
instalador usa a placa de vídeo no macOS (Metal) e só o processador no Linux. Para usar
Vulkan ou CUDA, compile o servidor do modelo como diz o
[guia de contribuição](CONTRIBUTING.md#ia-local-em-modo-de-desenvolvimento). A tabela
completa, com Qwen3 e estimativas de velocidade, está no
[plano de maturidade](docs/PLANO-DE-MATURIDADE.md#requisitos-para-rodar).

## Atualizações e abertura

**Atualizações assinadas.** O app procura uma versão nova no máximo a cada 12 horas e
mostra um cartão no canto da tela. Você clica para baixar e clica de novo para reiniciar.
É como uma caixa de remédio lacrada: o pacote só abre se o lacre for o do Quark Notes e o
lote for o anunciado. O aviso se desliga em **Segurança > Versão do app**.

Como cada versão sai e é assinada está em
**[Publicar uma versão](docs/PUBLICAR-VERSAO.md)**.

**A abertura.** Ao abrir o app, um buraco negro acende e um livro de magia solta seis
símbolos: medicina, inteligência artificial, ciência, física, matemática e redes neurais.
O campo da senha já está pronto por trás, e a primeira tecla ou clique encerra a cena. Ela
não toca se o seu sistema pede menos movimento.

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

O [plano de maturidade](docs/PLANO-DE-MATURIDADE.md) dividiu a construção em fases, cada uma
entregando algo que funciona sozinho. O que já está no app:

| Frente | O que você já pode fazer |
|---|---|
| **Escrever** | Documentos com prévia, quadro, tabela, mapa mental, painel e código; comentários, sugestões e links entre notas. |
| **Pesquisar** | Da triagem PRISMA e da matriz de extração à tese em ABNT, em PDF e Word. |
| **Organizar o dia** | Tarefas, agenda, pomodoro e QR code. |
| **Usar a IA no aparelho** | Perguntas com citações, resumo, tradução, ditado e reuniões (o modelo de linguagem local ainda não roda no Windows). |
| **Proteger e compartilhar** | Cofre cifrado e compartilhamento por nota, com papéis. Compartilhar pede um servidor de sincronização, que hoje cada pessoa roda por conta própria. |
| **Levar para fora** | Uma pasta de notas vira um site, sem servidor. |

**Agora é a vez de quem testa.** O app segue fechado e vai primeiro a um grupo pequeno de
convidados; o que eles contarem decide o que vem depois. As ideias guardadas estão em
**[Próximos passos](docs/PROXIMOS-PASSOS.md)**, e o que muda a cada versão, no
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
| Como sai um instalador e como ele é assinado | [Publicar uma versão](docs/PUBLICAR-VERSAO.md) |
| O que mudou em cada versão, com o motivo | [CHANGELOG](CHANGELOG.md) |
| O caminho do projeto, decisão por decisão | [História](docs/HISTORIA.md) |

## Contribuir

| Arquivo | Para quê |
|---|---|
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | Preparar o ambiente, rodar o portão e abrir um pull request |
| [`SECURITY.md`](SECURITY.md) | Relatar uma falha de segurança em particular, sem issue pública |
| [`SUPPORT.md`](SUPPORT.md) | Onde pedir ajuda e o que nunca enviar (senha, frase de recuperação) |
| [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) | Como a gente se trata nas issues e nos pull requests |

## Licenças

**Usar é de graça**, inclusive no estudo e no trabalho; vender, redistribuir ou reaproveitar o
código, não. O texto completo está na **[Permissão de uso](docs/PERMISSAO-DE-USO.md)**.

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

## Como desenvolvemos

O Quark Notes foi escrito por uma pessoa e uma IA (o Claude Code), em conversa. É como uma
obra com um dono e um mestre de obras: o dono diz o que a casa precisa ter e aprova cada
etapa; o mestre propõe, constrói e mostra a parede no prumo. Entre a v0.1, de 30/11/2026, e
a v0.11.7, de 26/12/2026, o [CHANGELOG](CHANGELOG.md) registra 173 versões.

### O caminho e as decisões

| Quando | O que entrou | O problema | O que se decidiu, e por quê |
|---|---|---|---|
| 30/11 · v0.1 | Cofre cifrado, motor de documentos, quadro, sincronização | O motor é GPL e o app não | O motor roda como processo separado e conversa por mensagens, sem dividir código |
| 30/11 · v0.2 | Papéis, troca de chave, revogação | Quem saía de uma nota seguia lendo o que vinha depois | Remover alguém passa a trocar a chave da nota |
| 30/11 · v0.2.8 | O plano de maturidade | Muita coisa a fazer, sem ordem | Fases que entregam, cada uma, algo que funciona sozinho |
| 30/11 e 01/12 · v0.3 a v0.5 | Busca por sentido, voz, perguntas às notas, memória | O plano pedia extensões em C dentro do banco | Modelo em Rust puro e tabela comum, porque o projeto proíbe código `unsafe`; o app busca primeiro e o modelo responde depois, com citações |
| 01 e 02/12 · v0.6 a v0.8 | Quatro idiomas, assistente, diagramas | Um modelo pequeno erra | O modelo propõe, o núcleo confere e um Ctrl+Z desfaz; a nuvem só com a chave da pessoa |
| 02/12 · v0.9.0 a v0.9.16 | Biblioteca científica | O PDF pode trazer dados de outro artigo | Cada dado diz de onde veio, e a internet só com permissão |
| 03 a 06/12 · v0.9.18 a v0.9.57 | Auditoria da criptografia | Regras garantidas só pelo servidor | Modelo de ameaças antes do código: edições assinadas, chaves pós-quânticas, apagar de verdade |
| 06 e 07/12 · v0.9.58 a v0.9.67 | Defesa contra arquivos | Um PDF pode atacar quem o lê | O servidor nunca interpreta arquivos; o aparelho lê PDFs num processo separado |
| 07 a 11/12 · v0.9.68 a v0.9.79 | Tarefas, tabela, mapa mental, painel, código | A inspiração das tarefas é AGPL | Sala limpa: primeiro a [especificação](docs/PLANEJADOR.md), depois o código, sem copiar nada |
| 11 a 14/12 · v0.9.82 a v0.9.98 | ABNT, leitor de PDF, PRISMA, tese | O estilo ABNT pronto seguia a norma de 2002 | Estilo próprio, e o Typst para paginar a tese |
| 14 e 15/12 · v0.9.99 a v0.10.5 | Links, grafo, site | Um link pode contar o título de uma nota secreta | O link guarda só o código da nota; publicar começa por exportar um site, de graça |
| 15 a 22/12 · v0.10.6 a v0.10.31 | Gemma 4, reuniões, notas sensíveis | Qual modelo usar por padrão? | Medir: 50 perguntas em três modelos, na mesma máquina, e o resultado decide |
| 22 a 26/12 · v0.10.32 a v0.11.7 | Teste de ponta a ponta, marca, instaladores | Hospedar o servidor agora ou não | Por ora, sem VPS: o app roda no computador de cada um, com instalador e atualização assinada |

### Quem fez o quê

| A pessoa | A IA | As máquinas |
|---|---|---|
| Diz o que o app precisa e em que ordem | Pesquisa as opções e escreve o plano | O portão roda formatação, testes e licenças a cada mudança |
| Escolhe quando há mais de um caminho | Escreve o código, os testes e estes textos | Três scanners procuram segredos, código perigoso e dependências com falha |
| Aprova cada dependência nova | Audita o próprio trabalho e registra o que achou | Um revisor automático (CodeRabbit) comenta os pull requests |
| Autoriza a entrada na `main` e publica | Corrige, com um teste que falha sem a correção | Um fuzzer tenta entradas estragadas, toda semana e a cada mudança |

A regra que sustenta tudo é a do teste: uma correção só vale se existe um teste que falha
quando ela é desfeita. Sem isso, "corrigido" seria só a palavra de quem corrigiu.

### Erros que ensinaram

- **Passar no teste não é funcionar no app.** O diagrama Mermaid aparecia nos testes e falhava no app instalado (v0.10.32). Depois, um uso de ponta a ponta achou o que os testes não viam: a lista parava 15,8 segundos com 2.000 artigos, e "1.500" virava 1,5 numa tabela (v0.10.34).
- **Medir também acha defeito.** Ao comparar modelos, os três erraram as mesmas duas perguntas. A culpa era da busca, não deles (v0.10.6).
- **O óbvio pode ser de outro.** O DOI impresso num PDF podia ser o de um artigo citado, e o app recusava o arquivo como repetido. Agora só vale o DOI dos dados do próprio PDF (v0.9.5).
- **Promessa se confere.** "Apagar para sempre" ainda deixava cópias cifradas no servidor. A auditoria achou, e a v0.9.45 passou a apagá-las lá também.

A versão longa, com as opções que ficaram de fora, está em **[A história do Quark
Notes](docs/HISTORIA.md)**.
