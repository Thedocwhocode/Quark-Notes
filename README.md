<div align="center">

# Quark Notes

**Português · [English](README.en.md) · [Español](README.es.md) · [简体中文](README.zh-CN.md)**

**Notas tipográficas, quadro infinito e colaboração, com conhecimento zero.**

Escreva em Quarkdown com prévia ao vivo, desenhe num quadro infinito e compartilhe
com quem quiser, sem que o servidor consiga ler uma única linha.

[![ci](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/ci.yml)
[![segurança](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/seguranca.yml/badge.svg?branch=main)](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/seguranca.yml)
[![versão](https://img.shields.io/badge/vers%C3%A3o-v0.3.0-3949ab?style=flat-square)](#bugs-e-ajustes-das-versões)
[![licença](https://img.shields.io/badge/licen%C3%A7a-propriet%C3%A1ria-555555?style=flat-square)](#licenças)
[![motor](https://img.shields.io/badge/motor-GPL--3.0-2e7d32?style=flat-square)](engine/LICENSE)
[![conhecimento zero](https://img.shields.io/badge/conhecimento-zero-c62828?style=flat-square&logo=letsencrypt&logoColor=white)](#modelo-de-segurança)

[![Rust](https://img.shields.io/badge/Rust-000000?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Tauri 2](https://img.shields.io/badge/Tauri-2-24c8db?style=flat-square&logo=tauri&logoColor=white)](https://tauri.app)
[![React 19](https://img.shields.io/badge/React-19-087ea4?style=flat-square&logo=react&logoColor=white)](https://react.dev)
[![Material Web](https://img.shields.io/badge/Material_Web-6750a4?style=flat-square&logo=materialdesign&logoColor=white)](https://material-web.dev)
[![CodeMirror 6](https://img.shields.io/badge/CodeMirror-6-d30707?style=flat-square)](https://codemirror.net)
[![Loro CRDT](https://img.shields.io/badge/Loro-CRDT-ff7a00?style=flat-square)](https://loro.dev)
[![SQLCipher](https://img.shields.io/badge/SQLCipher-003b57?style=flat-square&logo=sqlite&logoColor=white)](https://www.zetetic.net/sqlcipher/)
[![WebAssembly](https://img.shields.io/badge/WebAssembly-654ff0?style=flat-square&logo=webassembly&logoColor=white)](https://webassembly.org)

**[Funcionalidades](#funcionalidades) · [Como rodar](#como-rodar) · [Segurança](#modelo-de-segurança) · [Changelog](CHANGELOG.md) · [Contribuir](CONTRIBUTING.md)**

![Editor com prévia ao vivo](docs/screenshots/02-editor-e-previa.png)

</div>

---

## Sumário

- [Por que o Quark Notes existe](#por-que-o-quark-notes-existe)
- [O app funcionando](#o-app-funcionando)
- [Funcionalidades](#funcionalidades)
- [Arquitetura](#arquitetura)
- [Modelo de segurança](#modelo-de-segurança)
- [Sincronização e compartilhamento](#sincronização-e-compartilhamento)
- [O que mudou na v0.2](#o-que-mudou-na-v02)
- [Bugs e ajustes das versões](#bugs-e-ajustes-das-versões)
- [Quark Notes vs. outros apps](#quark-notes-vs-outros-apps)
- [Próximos passos](#próximos-passos)
- [Como rodar](#como-rodar)
- [Verificação de segurança](#verificação-de-segurança)
- [Estrutura do repositório](#estrutura-do-repositório)
- [Contribuir, segurança e suporte](#contribuir-segurança-e-suporte)
- [Licenças](#licenças)

---

## Por que o Quark Notes existe

Os apps de notas costumam obrigar a escolher dois de três: **escrita bonita**
(Notion, Bear), **privacidade de verdade** (Standard Notes, Notesnook) e
**funcionar sem internet** (Obsidian, Logseq). O Quark Notes tenta ficar com os três.

Pense num caderno com cadeado que você leva para todo lado. O caderno é seu e
funciona sem sinal. Quando você quer que outra pessoa leia uma página, entrega
a ela uma cópia da chave daquela página, e o carteiro que leva o caderno de um
lado para o outro nunca vê o que está escrito. É isso que o app faz:

- **Offline primeiro.** Tudo mora num cofre cifrado no seu aparelho. A nuvem é opcional.
- **Conhecimento zero.** O servidor só guarda e repassa blobs cifrados; ele nunca tem uma chave.
- **Documento, não só texto.** Quarkdown dá variáveis, caixas, colunas, laços, tabelas e fórmulas, com prévia tipográfica ao vivo.
- **Quadro infinito.** Um quadro branco em Rust compilado para WebAssembly, sincronizado pelo mesmo CRDT das notas.

## O app funcionando

Todas as imagens abaixo são capturas do app real, rodando com cofres de
demonstração gerados por [`demo_vault.rs`](apps/desktop/src-tauri/examples/demo_vault.rs)
e sincronizados por um servidor local.

| | |
|:---:|:---:|
| ![Desbloqueio do cofre](docs/screenshots/01-desbloqueio.png) | ![Prévia tipográfica](docs/screenshots/03-previa.png) |
| **Desbloqueio.** A senha deriva a chave do cofre com Argon2id; nada fica em claro no disco. O olho mostra a senha digitada. | **Prévia.** O motor Quarkdown renderiza caixas, colunas, tabela, fórmula e laço. |
| ![Quadro infinito](docs/screenshots/04-quadro-branco.png) | ![Compartilhar uma nota](docs/screenshots/05-compartilhar.png) |
| **Quadro infinito.** Formas, setas e texto, com desfazer e refazer. | **Compartilhar.** Cada pessoa recebe um papel (leitor ou editor) e um nome que só você vê. |
| ![Sincronização](docs/screenshots/06-sincronizacao.png) | ![Contatos verificados](docs/screenshots/07-contatos.png) |
| **Sincronização.** Liga e desliga quando quiser; o código de compartilhamento identifica a sua conta. | **Contatos.** Impressões digitais conferidas pessoalmente (confiança no primeiro uso, TOFU). |
| ![Aparelhos vinculados](docs/screenshots/08-aparelhos.png) | ![Convite recebido](docs/screenshots/09-convite.png) |
| **Aparelhos.** Lista dos aparelhos da conta, com revogação de um aparelho perdido. | **Convite.** Quem recebe vê de quem veio e se essa pessoa já é um contato conhecido. |

![Nota em modo somente leitura](docs/screenshots/10-somente-leitura.png)

**Somente leitura.** Para quem recebeu o papel de leitor, a barra de formatação
fica travada e o botão de compartilhar some. O bloqueio não é só visual: o núcleo
recusa a edição e o servidor recusa a escrita.

| | |
|:---:|:---:|
| ![Escolha do idioma na entrada](docs/screenshots/15-escolher-idioma.png) | ![O app em chinês simplificado](docs/screenshots/16-app-em-chines.png) |
| **Quatro idiomas.** O botão de idioma, na entrada e na barra lateral, troca a interface entre português, inglês, espanhol e chinês simplificado, sem reiniciar. | **O app em chinês.** A interface muda de idioma; as notas continuam como você as escreveu. |

![Janela de traduzir nota](docs/screenshots/17-traduzir-nota.png)

**Traduzir nota.** O modelo do próprio computador escreve uma nota nova no idioma
escolhido, na mesma pasta, e a original fica como está. Antes do primeiro uso, o
aviso lembra de escolher e baixar o modelo em Pergunte às notas.

| | |
|:---:|:---:|
| ![Colar um fluxograma em Mermaid](docs/screenshots/18-colar-mermaid.png) | ![O diagrama no quadro, abaixo do que já havia](docs/screenshots/19-diagrama-no-quadro.png) |
| **Diagrama no quadro.** Cole um fluxograma em Mermaid, ou peça um a partir de uma nota, e ele vira formas que você edita como as outras. | **O resultado.** O diagrama entra abaixo do que já estava desenhado, com a volta de "ajustar" contornando as caixas e cada rótulo ao lado da sua seta. |
| ![Organizar o quadro com palavras](docs/screenshots/20-organizar-quadro.png) | ![Assistente de texto na nota](docs/screenshots/21-assistente.png) |
| **Organizar.** Diga com suas palavras o que ligar, alinhar ou acrescentar; tudo entra de uma vez, e Ctrl+Z desfaz. | **Assistente.** Resumir, lista de tarefas ou escrever um trecho: o rascunho só entra onde você escolher. |
| ![Biblioteca de artigos de uma pasta](docs/screenshots/22-biblioteca.png) | ![Ficha do artigo aberta ao lado do texto](docs/screenshots/23-ficha-do-artigo.png) |
| **Biblioteca.** Os artigos da pasta numa tabela, com filtro por texto, tipo de estudo e ano, e o PDF marcado em cada linha. | **Ficha do artigo.** Título, autores, revista, ano, DOI e tipo de estudo, preenchidos pelo PDF ou pela internet, com a sua permissão. |
| ![Galeria de capas da nota](docs/screenshots/24-galeria-de-capas.png) | ![Editor de modelo de capa com prévia](docs/screenshots/25-editor-de-modelo.png) |
| **Capas.** Cada modelo já aparece desenhado com os dados da própria nota; a capa escolhida vai para a miniatura da lista. | **Seu modelo.** Escreva a capa em Quarkdown e veja a prévia ao vivo, com os dados desta nota. |

## Funcionalidades

![Mapa de funcionalidades](docs/diagrams/funcionalidades.png)

| Área | O que já funciona |
|---|---|
| **Escrita** | Quarkdown com prévia ao vivo, editor por botões (sem decorar sintaxe), catálogo de 88 funções do motor, pastas, notas fixadas, busca por palavra e por sentido (modelo local, opcional), lixeira e resumo limpo de cada nota na lista. |
| **Quadro infinito** | Formas, setas e texto em Rust/WASM; desfazer e refazer que respeitam mudanças vindas de outros aparelhos; diagramas que viram formas editáveis, esboçados de uma nota pelo modelo local ou colados em Mermaid; e um pedido em palavras que o modelo local transforma em ações (ligar, alinhar, espaçar, acrescentar formas) conferidas pelo quadro antes de entrar. |
| **IA local** | Opcional e toda neste computador: perguntas às notas respondidas com citações que abrem a nota de origem, tradução de notas que preserva a formatação e o Assistente do editor, que resume a nota, lista as tarefas e escreve trechos a pedido (llama.cpp com Qwen3), e ditado e transcrição de áudio com o Whisper. Os modelos são baixados uma vez e conferidos por SHA-256. |
| **Segurança** | Cofre SQLCipher, hierarquia de chaves com Argon2id e HKDF, frase de recuperação BIP39, senhas apagadas da memória (`zeroize`). |
| **Sincronização** | Opcional, por WebSocket, com aparelhos vinculados por frase, lista e revogação de aparelhos e poda do histórico. |
| **Compartilhamento** | Por nota, com papéis (leitor e editor), contatos com nome e verificação de impressão digital, troca de chave ao remover alguém. |

## Arquitetura

![Arquitetura do Quark Notes](docs/diagrams/arquitetura.png)

A arquitetura segue uma regra simples: **toda decisão sensível acontece no
aparelho, em Rust**. A interface React só desenha; o núcleo decide.

| Peça | Papel |
|---|---|
| `apps/desktop` | Shell Tauri 2 com a interface React 19, Material Web e CodeMirror 6. |
| `qn-core` | Notas como documentos Loro (CRDT), cofre, contatos, papéis e a máquina de sincronização sem I/O. |
| `qn-crypto` | Hierarquia de chaves: Argon2id, HKDF, XChaCha20-Poly1305, X25519 e Ed25519. |
| `qn-store` | Persistência local em SQLCipher, com migrações versionadas. |
| `qn-semantic` | Busca por sentido: trechos, vetores do modelo local (candle), comparação e fusão com a busca por palavra. |
| `qn-voice` | Voz local: reamostragem para 16 kHz, cortes nas pausas, Whisper com detecção de voz, leitura de arquivos de áudio e limpeza de frases inventadas. |
| `qn-cite` | Referências da aba Científico: ficha em CSL-JSON, DOI, chaves de citação e leitura e escrita de BibTeX, RIS e CSL-JSON. |
| `qn-canvas` | Quadro infinito em Rust, compilado para WebAssembly. |
| `qn-sync-proto` / `qn-sync-client` | Formato das mensagens e cliente WebSocket com reconexão. |
| `qn-sync-server` | Relay axum que ordena e repassa blobs cifrados, sobre Postgres ou pgrust. |
| `qn-engine-client` + `engine/` | O motor `qd-engine`, reescrita do Quarkdown em Rust, roda como **processo separado** e conversa por JSON em stdin/stdout. |

Por que o motor fica num processo à parte? Porque ele é GPLv3. Conversar só por
um protocolo de mensagens (`engine/protocol/ipc.schema.json`) mantém o motor
aberto e o resto do app sob a licença do repositório, do mesmo jeito que um
editor de texto pode chamar o `git` sem virar GPL.

## Modelo de segurança

![Hierarquia de chaves](docs/diagrams/chaves.png)

A analogia é a de um prédio com chaveiro mestre:

1. **A senha** abre o chaveiro, via Argon2id. Ela nunca sai do aparelho e é apagada da memória logo depois do uso.
2. **A chave mestra** fica no chaveiro e deriva, com HKDF, as chaves de cada função (cofre local, identidade, sincronização).
3. **Cada nota** tem a sua própria chave. Compartilhar uma nota é entregar uma cópia dessa chave, selada para a chave pública X25519 da outra pessoa.
4. **Cada aparelho** tem uma identidade Ed25519 que assina a autenticação de cada conexão; o servidor confere a assinatura sem conseguir ler o conteúdo.

O que o servidor vê: identificadores aleatórios, tamanhos e horários. O que ele
nunca vê: títulos, textos, desenhos, nomes de contatos ou chaves.

**As portas do cofre** seguem o mesmo padrão de entrada do MedGap e do Vaga Zero
(OWASP ASVS), adaptado a um app sem contas por e-mail:

- **Senha nova** precisa de 12 caracteres e de não ser adivinhável (zxcvbn, offline,
  nota 3 de 4). O medidor da tela e a regra que recusa a senha são o mesmo código Rust.
- **Erros seguidos** na senha ou nas 24 palavras: 5 tentativas livres, depois uma espera
  que dobra (30 s até 15 min) e sobrevive a reiniciar o app.
- **Trocar a senha** pede a atual antes.
- **No servidor**, que não recebe senha nenhuma, há tetos por endereço para conexões,
  logins com assinatura falsa, contas novas e buscas de vínculo. Atrás de um proxy,
  `QN_CLIENT_IP_HEADER` diz de qual cabeçalho ler o endereço real.

| | |
|:---:|:---:|
| ![Senha fraca recusada](docs/screenshots/11-senha-fraca.png) | ![Senha boa aceita](docs/screenshots/12-senha-boa.png) |
| **Senha fraca.** O medidor fica vermelho e a tela explica por quê; o botão não libera. | **Senha boa.** Uma frase de palavras ao acaso passa, e o botão libera. |
| ![Trocar a senha](docs/screenshots/13-trocar-senha.png) | ![Espera depois de erros](docs/screenshots/14-espera-apos-erros.png) |
| **Trocar a senha.** Pede a senha atual; as 24 palavras continuam as mesmas. | **Erros seguidos.** Depois de cinco, o cofre pede uma espera antes da próxima tentativa. |

## Sincronização e compartilhamento

![Sincronização](docs/diagrams/sincronizacao.png)

![Compartilhamento](docs/diagrams/compartilhamento.png)

O **protocolo 2** cuida de três situações que costumam ficar para depois:

- **Remover alguém de verdade.** Ao descompartilhar, a nota ganha uma chave nova (uma nova "época", assinada pelo dono) e só quem fica recebe essa chave. Quem saiu continua com o que já tinha lido, mas não lê nada do que vier depois.
- **Saber com quem você fala.** Na primeira vez que um contato aparece, o app guarda a impressão digital dele (TOFU). Você pode conferir pessoalmente, marcar como verificado e dar um nome ao contato.
- **Papéis que valem no servidor.** O leitor não consegue escrever, nem trapaceando no cliente: o relay só aceita escrita de quem tem o papel de editor.

## O que mudou na v0.2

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

## Bugs e ajustes das versões

Um registro curto do que foi corrigido ou ajustado depois de cada versão, para
quem precisa saber o que mudou sem ler os pull requests. Cada correção tem um
teste que falha sem ela.

### v0.9.16: capturas da fase 9

**Ajustes**

- Quatro capturas novas em "O app funcionando", feitas no app real com o cofre de demonstração: a biblioteca de uma pasta, a ficha do artigo, a galeria de capas e o editor de modelo. Elas fecham a fase 9 do plano. O cofre de demonstração ganhou uma pasta Cardiologia com seis artigos inventados, um de cada tipo de estudo, dois com PDF, além de ícones e cores nas pastas e uma capa colorida na nota de aula.
- Na biblioteca, a coluna do título agora fica com o espaço que sobra, e as outras colunas com uma fração da largura. Antes, numa janela estreita, o título ficava espremido em poucas letras por linha. A tabela tem uma largura mínima e rola para o lado quando a janela é menor que ela.
- O filtro "Tipo de estudo" da biblioteca ficou da mesma altura dos campos ao lado, com o nome em cima, como os outros.
- Na galeria de capas, o modelo escolhido é marcado com a cor de seleção do app, a mesma da nota aberta na lista. Antes era um azul que não combinava com o tema.

**Corrigido (revisão local antes do PR)**

- Os modelos "Científica com faixa" e "Nota colorida" cortavam um título comprido: na primeira, a faixa colorida tinha altura fixa e o título saía por baixo dela; na segunda, o espaço acima do título empurrava o fim dele para fora da página. Agora a faixa cresce com o título, e o espaço acima dele é menor.
- Ao trocar de um artigo para outro, a ficha do artigo se repetia: a cada troca aparecia mais uma linha "Ficha do artigo" acima do texto. O erro vinha da v0.9.7 e só aparecia depois de abrir várias notas seguidas.

### v0.9.15: capas de nota em Quarkdown (fase 9, item 6, primeira parte)

**Ajustes**

- Cada nota pode ter uma capa, desenhada pelo motor do Quarkdown com os dados dela. Um artigo importado já ganha a capa científica (título, autores, revista, ano, tipo de estudo e a cor da pasta); uma nota comum fica sem capa até você escolher uma.
- A lista de notas mostra a miniatura da capa ao lado de cada nota. Só a nota que mudou tem a capa desenhada de novo.
- O botão "Capa", na barra da nota, abre a galeria: Padrão, Sem capa e cada modelo já desenhado com os dados da própria nota. Quatro modelos vêm com o app (científica, científica com faixa, nota e nota colorida).
- Você pode escrever o seu modelo em Quarkdown, com prévia ao vivo e os problemas mostrados por linha e coluna. Os campos da nota entram com `.read {titulo}`, `.read {autores}` e os outros listados no editor. Os modelos e a escolha de cada nota ficam no cofre cifrado e vão para os seus outros aparelhos.
- Os dados da nota entram como texto puro: um título com comandos ou HTML aparece escrito e nunca é executado. A miniatura também não carrega nada de fora do app, nem uma imagem de um endereço que um modelo traga.
- Ainda não: a capa como primeira página do PDF exportado (vem com a exportação da fase 11), a imagem na capa de nota comum e o ícone da pasta na capa científica.
- Correções da revisão, antes de abrir o PR: o modelo científico não desenhava (a faixa colorida do topo não tinha conteúdo, e o motor recusava); a miniatura passou a tirar os endereços de fora em vez de depender só do bloqueio da janela; e, no editor, a linha e a coluna de um problema ficavam erradas enquanto você digitava antes da prévia seguinte.

### v0.9.14: plano das fases 15, 16 e 17, para mestrado, doutorado e artigos

**Ajustes**

- O [plano de maturidade](docs/PLANO-DE-MATURIDADE.md) ganhou três fases acadêmicas, depois da fase 14. A fase 15 traz referências e ABNT: citações em ABNT e em qualquer estilo CSL formatadas no aparelho, um verificador que aponta citação sem referência e campo que a norma exige, a leitura da biblioteca do Zotero já instalado, citar digitando o DOI ou o PMID e o aviso de artigo retratado.
- A fase 16 cuida da leitura e da revisão de literatura: o destaque no PDF vira nota com a citação e o link para a página, uma matriz compara os estudos com o trecho que sustenta cada célula, a triagem de revisão sistemática gera o diagrama PRISMA 2020, e os destaques podem virar cartões de revisão espaçada.
- A fase 17 é a escrita: modo tese ABNT com capa, folha de rosto, sumário e listas, saída em PDF e DOCX, manuscrito em capítulos com metas de palavras e versões, e comentários e controle de alterações do orientador, cifrados ponta a ponta.
- O estilo ABNT disponível no CSL descreve a norma de 2002, então o plano prevê conferir cada tipo de referência contra a NBR 6023:2018 e a NBR 10520:2023. Bibliotecas novas (a `hayagriva`, para as citações, o PDF.js, para o leitor de PDF dentro do app, e a `fsrs`, para a revisão espaçada) só entram com aprovação.
- A seção "Próximos passos" agora conta as dezoito fases, de 0 a 17, em vez de catorze.
- Correção da revisão do CodeRabbit no PR #46: a tabela do começo do plano passa a dizer que a fase 16 depende da fase 14 para abrir no leitor PDFs de outras pessoas.
- Só documentação: nenhum código do app mudou nesta versão.

### v0.9.13: busca dentro dos PDFs (fase 9, item 4, segunda parte)

**Ajustes**

- Com a busca por sentido ligada, o app lê o texto de cada PDF anexado uma vez, em segundo plano, depois das notas, e guarda no cofre cifrado os trechos com a página de cada um. A janela da busca por sentido mostra quantos PDFs já foram lidos.
- A barra de busca acha uma nota pelo que está no PDF dela, por palavra ou por sentido, e diz em que página ("no PDF, p. 2"); quando a nota foi achada pela palavra, ela aparece destacada no trecho.
- Na tabela da biblioteca, o filtro de palavras procura também no texto dos PDFs. Um artigo achado assim mostra o trecho e a página abaixo do título; um achado só pelo sentido diz "por sentido". Os filtros de tipo de estudo e de anos continuam valendo.
- Um PDF na lixeira, ou apagado, sai da busca na hora; volta com a nota restaurada. Um PDF feito só de imagens de texto (digitalizado) não tem o que ler, e um arquivo danificado é pulado.
- Limites: até 500 páginas e 300 trechos por PDF. A busca por palavra dentro dos PDFs também depende do modelo, porque é na leitura que o texto entra no índice.
- Correções da revisão, antes de abrir o PR: o limite da busca conta artigos, não trechos, então PDFs que repetem uma palavra comum não escondem os outros; o filtro da biblioteca continua exato, e o que só tem o mesmo sentido aparece quando nenhum artigo tem as palavras; "COVID-19", "IL-6" e outras palavras com pontuação agora são achadas, também nas notas; e os colchetes de citações e links não aparecem mais como destaque.
- Correções da revisão do CodeRabbit no PR #45: uma palavra hifenizada ("follow-up") acha o PDF em que ela foi quebrada entre duas linhas; uma palavra digitada com o acento como sinal separado acha a palavra acentuada, também nas notas.

### v0.9.12: vista de biblioteca (fase 9, item 4, primeira parte)

**Ajustes**

- Na lista de notas, "Ver como biblioteca" mostra os artigos da pasta escolhida, e das pastas dentro dela, numa tabela no lugar do editor: título, autores, ano, periódico, tipo de estudo e PDFs. Funciona também para as notas sem pasta e para todas as notas. A coluna da pasta aparece só quando os artigos vêm de mais de uma pasta; as notas sem pasta contam como um grupo.
- Clique no nome de qualquer coluna, inclusive a pasta e os PDFs, para ordenar por ela, e de novo para inverter. Os filtros procuram palavras no título, nos autores, no periódico e no DOI (sem diferença de acentos), por tipo de estudo e por intervalo de anos. Clicar no título abre o artigo.
- A busca por sentido dentro dos PDFs vem na próxima versão.
- Correções da revisão, antes de abrir o PR: um artigo de uma subpasta agora abre pela tabela; editar uma nota que não está na lista não a coloca mais nela; e o erro de uma pasta não fica na tela enquanto outra carrega.
- Correções da revisão do Kody e do CodeRabbit no PR #44: uma leitura que termina depois de a tabela fechar é ignorada; um DOI inválido não entra mais no filtro; a contagem de PDFs se atualiza quando um PDF chega por sincronização ou é adicionado; abrir pelo assistente a nota já selecionada fecha a tabela.

### v0.9.11: resumo estruturado do artigo (fase 9, item 3)

**Ajustes**

- Abaixo da ficha do artigo, "Resumir pelo PDF" faz o modelo do assistente ler o começo do PDF (até quatro páginas, cerca de 8 mil caracteres) e montar um resumo no roteiro que o tipo de estudo pede: PICOT para ensaios, PECO para estudos observacionais, PIRD para diagnóstico, SPIDER para qualitativos, PCC para revisões de escopo, e objetivo, método, resultados e conclusão para o resto. Se a ficha ainda não tem o tipo de estudo, o modelo classifica antes e anota na ficha; você também pode escolher o roteiro.
- Cada campo mostra a página e o trecho de onde veio. O app confere o trecho nas páginas e, ao redor dele, os números (pelo valor: 31,5 não vira 3,15), pelo menos metade das palavras e se a frase diz "não" onde o artigo diz "não"; o que não confere fica como "não encontrado", nunca inventado.
- Qualquer campo pode ser corrigido, com quebras de linha. Uma nova leitura no mesmo roteiro mantém o que você corrigiu, inclusive uma correção feita em outro aparelho antes de sincronizar; trocar de roteiro recomeça, e o app pergunta antes de descartar as suas correções.
- Correções da revisão, antes de abrir o PR: um número com a vírgula no lugar errado (3,15 em vez de 31,5) ou uma frase que diz o contrário do artigo não passam mais; resumir de novo sem escolher o roteiro não troca de roteiro nem apaga correções; uma correção feita em outro aparelho não se perde; e uma sincronização no meio da leitura não descarta o resumo que chegou.

### v0.9.10: plano da fase 14, defesa dos arquivos enviados à nuvem

**Ajustes**

- O [plano de maturidade](docs/PLANO-DE-MATURIDADE.md) ganhou a fase 14, para uma versão em nuvem: um arquivo enviado não pode tomar o controle do servidor, alcançar o banco, os segredos ou a rede interna, modificar a plataforma nem servir para tirar dados de lá.
- A base é que o servidor nunca abre os arquivos: eles chegam cifrados. O risco fica no aparelho de quem abre, onde um arquivo com armadilha que tome o aparelho age com as chaves e as permissões daquela conta, inclusive em notas compartilhadas em que ela é editora; a cifra não impede isso. Por isso a fase junta cotas por conta, um contêiner sem privilégios e sem saída para a internet, testes que tentam ler arquivos de outra conta e, no aparelho de quem recebe, a leitura do PDF num processo separado e isolado, a cópia limpa e um antivírus local opcional.
- Só documentação: nenhum código do app mudou nesta versão.

### v0.9.9: ler o artigo com o seu próprio GROBID (fase 9, parte H)

**Ajustes**

- Se você roda um servidor GROBID, informe o endereço em "Servidor GROBID (opcional)", ao abrir a ficha do artigo. Aí "Ler com o GROBID" lê as duas primeiras páginas do PDF e preenche só os campos vazios da ficha.
- Só vai uma cópia dessas duas páginas, sem as suas anotações nem os metadados do arquivo, e o GROBID é instruído a não consultar o Crossref por conta própria. Um servidor neste computador não precisa de pergunta; um em outra máquina só recebe as páginas depois que você confirma, a cada leitura, e só por https.
- O que o GROBID devolve passa pelo mesmo filtro do modelo: só fica o que as páginas trazem impresso, e o DOI só entra depois que você confere. O endereço do servidor fica só neste aparelho.
- Correções da revisão: a cópia não leva mais nada desenhado só nas páginas que ficaram de fora (nem por recursos compartilhados, nem por glifos de fontes Type 3), tira arquivos associados, XMP e dados privados de qualquer objeto, e mantém os perfis de cor de que as páginas enviadas precisam. Quando não dá para saber o que a cópia levaria, ela não é feita e nada é enviado.

### v0.9.8: buscar o DOI no Crossref ou no OpenAlex, com a sua permissão (fase 9, parte G)

**Ajustes**

- Com um DOI na ficha do artigo, "Buscar na internet" procura o artigo no Crossref ou no OpenAlex e preenche só os campos vazios, agora incluindo volume, número, páginas e editora.
- Antes de cada busca, a ficha pergunta: mostra o DOI que vai sair, avisa que o serviço fica sabendo qual artigo você está lendo e deixa você escolher o serviço. Só o DOI é enviado, sem e-mail nem outro dado da nota, e a pergunta volta toda vez.
- Se o DOI da ficha mudar entre a pergunta e o clique, nada é enviado. Uma resposta sobre outro DOI é descartada, e cada falha (sem internet, DOI desconhecido, serviço pedindo pausa) é explicada sem mexer na ficha.
- Correções da revisão: o DOI é conferido de novo na hora de gravar, fechar o painel durante a busca não deixa a nota desatualizada na lista, os redirecionamentos dividem um só limite de tempo, e títulos com "&#x03B2;" ou "x<y" aparecem certos.

### v0.9.7: ficha do artigo preenchida pelo PDF (fase 9, parte F)

**Ajustes**

- Uma nota de artigo com PDF mostra, acima do texto, a "Ficha do artigo": título, autores, periódico, ano, DOI e tipo de estudo. "Preencher pelo PDF" faz o modelo do assistente ler as duas primeiras páginas e preencher os campos vazios.
- O modelo não inventa: só fica o que as páginas trazem impresso, e a janela diz o que ficou de fora por isso. O DOI que o modelo encontra só entra na ficha depois que você confere, porque pode ser o de um artigo citado. O que a ficha já tem nunca é trocado, e o texto da nota só é reescrito se você ainda não mexeu nele.
- Com a nuvem ligada, essas duas páginas vão para o modelo da nuvem, e o botão avisa antes.
- O DOI impresso no PDF, que aparece ao adicionar o arquivo, agora vai para a ficha com "Acrescentar à ficha", depois que você confere que é do artigo.
- Um DOI que não parece um DOI (como "pendente") conta como vazio e pode ser preenchido; e mandar a nota para a lixeira enquanto o modelo lê não grava nada nela.

### v0.9.6: PDFs nos outros aparelhos (fase 9, parte E)

**Ajustes**

- Um PDF anexado numa nota agora aparece nos outros aparelhos da sua conta, inteiro e conferido, e removê-lo num aparelho remove nos outros. Os PDFs guardados antes desta versão também vão.
- O servidor nunca vê o conteúdo do arquivo nem a sua impressão digital: cada PDF vai em pedaços cifrados, sob um nome aleatório, e a impressão digital usa uma chave que só os seus aparelhos têm, então ninguém compara o seu arquivo com uma cópia conhecida por ela. O servidor ainda vê quantos pedaços são, o tamanho de cada um e quando sobem; um PDF de tamanho muito particular pode ser reconhecido por isso.
- Um arquivo que chega diferente do que saiu é descartado e você vê o aviso; o mesmo PDF guardado nos dois aparelhos não é baixado de novo.
- Os PDFs de uma nota compartilhada ainda não chegam a quem recebeu o compartilhamento.

**Bugs**

- O servidor podia derrubar a conexão sempre no mesmo ponto quando um aparelho precisava receber muitas atualizações grandes de uma vez: tudo ia numa mensagem só, maior do que o limite. Agora vai em várias mensagens que cabem no limite.

### v0.9.5: DOI do texto e limite de memória do leitor de PDF (fase 9, parte D)

**Bugs**

- Um PDF cujas primeiras páginas traziam só o DOI de um artigo citado podia ser recusado como repetido, se o cofre já tinha o PDF do citado, ou ficar com o DOI errado e passar a barrar os PDFs do citado. Agora o DOI impresso no texto nunca é tomado como o do artigo: só o DOI dos dados do PDF reconhece o artigo e fica guardado. O impresso aparece na mensagem, para você conferir e acrescentar à ficha se for do artigo, mas só quando os dados do PDF não trazem DOI e as primeiras páginas imprimem um único DOI; quando o PDF já estava no cofre, ele não aparece.
- Um PDF montado de propósito podia fazer o leitor gastar memória além do teto, guardando o tamanho de muitos fluxos dentro de fluxos comprimidos. Esse caminho agora é medido antes da leitura e só ganha um teto próprio, dividido entre esses fluxos, quando juntos passariam de 64 MiB; um PDF comum, mesmo com muitos tamanhos guardados à parte, lê como antes, e a medição nunca demora mais que algumas passadas pelo arquivo.
- Um texto com dezenas de milhares de DOIs diferentes é lido numa passada só, e a busca nas primeiras páginas termina a página em que acha o segundo DOI e não lê outra.

### v0.9.4: menos ícones, escolhidos a dedo (fase 9, parte C)

**Ajustes**

- A escolha de ícone das pastas agora mostra uma lista curta, escolhida a dedo e agrupada por tema (pastas e arquivos, marcações, pessoas, saúde, estudo, trabalho, tecnologia, arte, casa e viagem, natureza), em vez dos quatro conjuntos inteiros. São 664 ícones no lugar de cerca de 10 mil, e os desenhos dos ícones que o app carrega caem de cerca de 5,5 MB para 0,6 MB.
- Uma pasta que usava um ícone que saiu da lista não fica sem nada: mostra o ícone de pasta de sempre, com a cor que você escolheu.
- Um teste confere que cada nome da lista existe de fato no conjunto, para um erro de digitação não virar um ícone em branco.

### v0.9.3: PDF dos artigos no cofre (fase 9, parte D)

**Ajustes**

- O menu de cada pasta ganhou "Adicionar PDF…", e a barra da nota ganhou "Anexar PDF". O app lê o DOI e os dados do artigo dentro do próprio PDF (metadados ou, se faltarem, o texto das duas primeiras páginas) e põe o arquivo na nota de referência que o cofre já tem para aquele artigo, ou faz uma nota nova com esses dados. O mesmo arquivo, ou o mesmo artigo, nunca é guardado duas vezes: o app diz onde ele já está.
- Cada PDF fica cifrado no cofre com uma chave só dele, guardada embrulhada pela chave mestra, em pedaços de 1 MB que não podem ser trocados de lugar nem cortados sem o app perceber. Ao abrir, o arquivo é conferido; um anexo danificado é recusado, nunca entregue.
- A nota mostra seus PDFs numa linha acima do texto, com o tamanho, "Salvar cópia em Downloads" e "Remover" (com confirmação). O limite é de 100 MB por arquivo, conferido antes de o arquivo ser lido.
- Um PDF malfeito ou hostil não derruba o app: a leitura tem limites de tamanho e qualquer falha vira "sem dados".
- Por enquanto os PDFs ficam só neste aparelho; levá-los aos outros aparelhos do cofre é a próxima parte, sem que o servidor saiba qual arquivo é.
- Correções da revisão, antes de abrir o PR: a cópia salva sempre termina em ".pdf", mesmo que o nome original fosse outro, e um nome sem letras nem números vira "artigo.pdf"; uma nota compartilhada só para leitura não ganha nem perde PDFs; um nome de arquivo mal codificado é recusado em vez de lido pela metade; o nome perde as marcas invisíveis que podem fazer um arquivo parecer outro; e, quando o PDF já está numa nota que foi para a lixeira, o app diz isso e "Abrir nota" leva à lixeira.
- Correções da revisão do PR: um PDF feito de muitos pedaços que se expandem muito tem um teto de memória para o arquivo inteiro, cifrado ou não; um DOI achado no texto só é usado quando as primeiras páginas trazem um só, porque um segundo costuma ser de um artigo citado; títulos com "<" escrito como texto e metadados com aspas simples são lidos certo; "Sobrenome, Nome and Sobrenome, Nome" vira dois autores; a lista de PDFs trava todas as linhas enquanto um é salvo ou removido e não avisa nada depois de fechada; se o PDF não pôde ser guardado e a nota criada para ele não foi para a lixeira, o app diz qual nota sobrou e oferece abri-la; e um PDF danificado pede que seja removido antes de ser anexado de novo.

### v0.9.2: ícones e cores nas pastas (fase 9, parte C)

**Ajustes**

- O menu de cada pasta ganhou "Ícone e cor…". Há cerca de 10 mil ícones de quatro conjuntos abertos (Tabler, Phosphor, Lucide e Healthicons, este feito para a saúde), que funcionam sem internet. A busca é pelo nome do ícone, em inglês ("heart", "book"), ou por um dos 12 temas (saúde, estudo, ciência, trabalho e outros), e dá para filtrar por conjunto.
- A cor vem de uma paleta de 11, com um tom para o tema claro e outro para o escuro, todos conferidos em contraste com a barra lateral; ou de uma cor livre, e o app avisa quando ela quase some na barra. "Voltar ao padrão" tira os dois.
- O ícone e a cor ficam guardados com a pasta e chegam aos outros aparelhos do cofre. Um aparelho com uma versão antiga do app não apaga o ícone nem a cor quando mexe na pasta.
- Os ícones são conferidos na hora de montar o app: só entram formas simples de desenho, nunca scripts, links ou imagens. Os créditos e as licenças dos conjuntos estão em [`docs/AVISOS-DE-TERCEIROS.md`](docs/AVISOS-DE-TERCEIROS.md), e o texto de cada licença vai junto com os ícones dentro do app.
- Correções da revisão, antes de abrir o PR: se um dos conjuntos de ícones não abrir, a janela continua avisando que os outros ainda estão carregando; e um nome de cor que não é da paleta nunca é tomado por uma cor dela.
- Correção da revisão do PR: quando o registro que leva as pastas aos outros aparelhos não consegue gravar uma mudança (pasta nova, nome, lugar, ícone ou cor), ela é desfeita também neste aparelho. Antes, este aparelho ficava com a mudança e os outros nunca a recebiam.
- Mais duas correções da revisão do PR: enquanto o ícone e a cor estão sendo salvos, a escolha fica travada, para o que é salvo ser o que aparece na janela; e uma pasta cujo conjunto de ícones não abriu de primeira mostra o ícone assim que o conjunto abre, sem precisar fechar e abrir a barra lateral.

### v0.9.1: importar e exportar referências (fase 9, parte B)

**Ajustes**

- O menu de cada pasta ganhou "Importar referências…" e "Exportar referências…". Escolha um arquivo exportado do Zotero, do Mendeley ou do EndNote (BibTeX, RIS ou CSL-JSON) e cada artigo vira uma nota na pasta, com a ficha guardada à parte do texto; o que já está no cofre fica de fora e o app diz quantos foram pulados. Para exportar, escolha o formato e use "Copiar" ou "Salvar em Downloads"; um arquivo com o mesmo nome nunca é sobrescrito.
- Uma importação aceita até 2000 referências e 20 MB por vez. Um arquivo maior é recusado antes de ser lido, e um arquivo salvo em outra codificação que não UTF-8 é recusado com o pedido de exportar de novo em UTF-8, para os acentos não entrarem trocados.
- Correções da revisão, antes de abrir o PR: uma quebra de linha no título ou no resumo não cria mais um título falso nem uma lista na nota, e um ponto no meio do título (".csv") não é lido como comando; se a importação falhar no meio, as notas que ela já tinha criado vão para a lixeira; a chave de citação nova não repete a de uma referência na lixeira; um CSL-JSON salvo pelo Bloco de Notas do Windows é lido; um nome de arquivo comprido demais ou reservado no Windows (como "CON") é ajustado, e uma gravação que falha não deixa arquivo pela metade.
- Correção da revisão do PR: um "Copiar" que ainda esperava a área de transferência quando a janela foi fechada não mostra mais "Copiado" nem erro na próxima vez que ela abre.
- Mais correções da revisão do PR: a chave de citação de um CSL-JSON é a que a exportação usa, e continua única no cofre; se alguma nota não puder ir para a lixeira quando a importação falha, o erro diz quantas ficaram; um RIS com cabeçalho longo antes do primeiro TY é reconhecido; um ponto escapado (`\.csv`) aparece no trecho da nota; enquanto "Copiar" espera, nem o formato nem "Salvar" mudam; e "COM0", "COM¹", "LPT³" e "CONOUT$" também ganham prefixo no nome do arquivo.
- Terceira rodada da revisão do PR: um RIS com uma linha de cabeçalho parecida com etiqueta ("UK - based database") antes do primeiro TY é reconhecido; um id que o BibTeX não lê ("a 1") ganha uma chave nova, sem repetir a de outra pasta; e, se alguma nota não puder ir para a lixeira, o diálogo lista todas elas, cada uma com um botão para abrir; depois de abrir uma, as outras continuam listadas no diálogo, até irem para a lixeira.

### v0.9.0: biblioteca de referências (fase 9, parte A)

**Ajustes**

- Começo da fase 9, a aba Científico: um módulo novo lê e escreve as referências nos três formatos que o Zotero, o Mendeley e o EndNote exportam (BibTeX, RIS e CSL-JSON). Acentos escritos à moda do LaTeX (`{\'e}`) viram letras normais, e meses, editores, páginas e palavras-chave passam de um formato para o outro sem se perder. Ainda não há botão de importar na interface; isso vem nas próximas partes.
- O mesmo artigo não entra duas vezes: o app reconhece a duplicata pelo DOI ou, sem DOI, pelo título, pelo ano e pelo primeiro autor; uma referência sem título nem DOI nunca é tomada por outra. O DOI é achado no meio de um texto e escrito sempre do mesmo jeito, seja `https://doi.org/...`, `doi:` ou só o número.
- Cada referência ganha uma chave de citação no padrão que os gerenciadores usam (sobrenome, ano e primeira palavra do título, como `silva2024memoria`), com `a`, `b`, `c` no fim quando duas coincidem. Uma chave que já existe na lista nunca é tomada por uma chave nova.
- Ida e volta: o CSL-JSON guarda tudo, e o BibTeX e o RIS guardam o que têm campo para guardar; um tipo que eles não conhecem sai como o mais próximo (uma matéria de revista vira artigo). No CSL-JSON ficam o tipo exato (matéria de jornal, verbete, post de blog), as partículas e o sufixo dos nomes ("de Gaulle", "King Jr.") e a data como foi escrita; no BibTeX ficam nota, edição, série, capítulo, data de acesso, PMID, dissertação de mestrado, siglas em maiúsculas (`{DNA}`) e os parágrafos do resumo; o RIS aceita os arquivos tortos que os sites exportam (cabeçalho solto, `ER -`, vários ISSN, linha quebrada). Um mês inválido nunca derruba a exportação, e um arquivo com acentos aninhados demais não trava o app.
- Uma data que não é data ("no prelo") e o dia de uma data completa voltam como estavam, nos três formatos. O RIS reconhece patente, software, mapa, vídeo e outros tipos, junta várias notas numa só e não confunde uma linha de resumo que começa como "CT - guiada" com um campo. Iniciais sem ponto ("Silva, J R") não viram mais sufixo, e um `\{` solto num resumo não estraga o resto do arquivo.
- Terceira revisão, antes de mesclar: uma cadeia de `@string` que dobra de tamanho a cada passo para com erro em vez de encher a memória; um `\{` num nome não junta dois autores; o `day` completa uma data que já tem mês, também no RIS; a dissertação de mestrado com tipo próprio ("Dissertação") continua de mestrado; a chave de citação do CSL vira a chave do BibTeX; uma referência só com a chave não some na exportação; data de acesso escrita como texto volta; palavras-chave com `;` e `,` ao mesmo tempo sobrevivem, e uma chave sem par ("alpha{; beta") não parte a palavra em duas no CSL-JSON, sem mexer nas barras invertidas que outro programa escreveu (`\\servidor\pasta`); um DOI como "N/A" não junta artigos diferentes e `%2F` num link não esconde o DOI; o RIS lê `TY-JOUR` sem espaço, avisa quando o arquivo não tem nenhum registro, guarda a página quando só há a final, escreve a edição numa linha só, devolve "no prelo" no ano e marca a instituição com vírgula no nome ("Johnson & Johnson, Inc.,") como o EndNote faz; as opções de cada nome no CSL (ordem fixa, vírgula antes do sufixo) ficam com o nome certo.
- Tudo isso foi escrito em Rust, sem nenhuma dependência nova; a biblioteca JavaScript que o plano previa ficou dispensada.

### v0.8.0: portão de abertura

**Ajustes**

- Fase 8 do plano: [`docs/PORTAO-DE-ABERTURA.md`](docs/PORTAO-DE-ABERTURA.md) diz, para cada critério antes de abrir o projeto, se já é verdade, qual é a prova e o que falta. Hoje são 4 de 7: segurança, idiomas, guia da IA local e licenças. Faltam os 30 dias de sync na VPS, a medição em três computadores e a decisão sobre a licença do app, que é do mantenedor.
- Nova lista de licenças em [`docs/LICENCAS.md`](docs/LICENCAS.md): os modelos que o app baixa (Qwen3 em Apache-2.0; multilingual-e5-small, Whisper e Silero em MIT), os programas compilados no instalador e todas as dependências. O portão agora falha se entrar uma dependência com licença copyleft forte, desconhecida ou sem licença, se um modelo novo entrar sem a licença revisada, ou se a lista ficar desatualizada.
- O `CONTRIBUTING.md` ganhou o passo a passo da IA local em modo de desenvolvimento: compilar o llama-server, onde ficam os modelos de um cofre de teste e como rodar os testes com os modelos de verdade, inclusive a avaliação das 50 perguntas sem rede.

### v0.7.5: capturas da fase 7

**Ajustes**

- Quatro capturas novas em "O app funcionando", feitas no app real: colar um fluxograma em Mermaid, o diagrama no quadro, o **Organizar** e o assistente de texto. Elas fecham a fase 7 do plano.
- O nome de um quadro na lista de notas agora vem do texto mais alto do quadro (o título), e não do texto acrescentado por último. Antes, colar um diagrama trocava o nome do quadro pelo rótulo de uma seta. Os quadros salvos antes desta versão ganham o nome certo (e a busca certa) uma vez, ao abrir o cofre, sem mudar de lugar na lista.
- Um diagrama novo não cai mais em cima do que já está desenhado: se o centro da tela estiver ocupado, ele entra logo abaixo, alinhado à esquerda, e a tela vai até ele.
- No diagrama em Mermaid, uma seta que volta a uma etapa anterior (como "ajustar" de Revisar para Rascunho) contorna as caixas por fora, e cada rótulo fica ao lado da sua seta, sem nenhuma linha passando por cima dele. Vale também para a seta com rótulo que o **Organizar** cria. Com várias setas voltando pelas mesmas etapas, cada nova faixa passa por fora do rótulo da anterior, e um rótulo comprido demais para caber entre as linhas é quebrado em duas ou três linhas.
- O contorno azul que marca o botão em foco, nas opções lado a lado (como Resumir / Lista de tarefas / Escrever trecho), aparecia cortado numa lasca; agora fica inteiro, por dentro da borda arredondada.

### v0.7.4: nuvem com a sua chave, só se você ligar

**Ajustes**

- Fase 7 do plano, última parte: em **Pergunte às notas → Modelos** há uma seção nova, **Nuvem, com a sua chave**. Você cola uma chave da API da Anthropic e, se quiser, liga **Responder pela nuvem**. Aí as perguntas, a tradução, o diagrama, o assistente de texto e o **Organizar** do quadro passam a ser respondidos pelo modelo `claude-opus-5-5`, na nuvem, pago pela sua conta da Anthropic. Sem chave, ou com a chave guardada e a nuvem desligada, tudo continua no seu computador, como antes.
- Sai do computador só o que cada função já mandava ao modelo local: a pergunta e os trechos das notas escolhidos para ela, o texto a traduzir ou reescrever, a lista de formas do quadro. Vai por conexão cifrada (HTTPS), direto para a Anthropic, sem nome de conta, sem outras notas. A busca por sentido continua no aparelho.
- A chave fica cifrada no cofre deste aparelho, como a chave de sincronização: some com a senha do cofre e não vai para os seus outros aparelhos. A janela nunca a lê de volta, e **Esquecer a chave** apaga a chave e desliga a nuvem de uma vez. Uma chave colada com espaços ou quebra de linha é aceita; algo que não começa com `sk-ant-` é recusado na hora, e a chave antiga fica.
- Quando a Anthropic diz não, a janela diz por quê em palavras: chave recusada, conta sem crédito, chave sem permissão, pedidos demais, serviço ocupado, sem conexão ou o modelo preferiu não responder. Uma resposta cortada no meio do caminho é tratada como falha, não como resposta.
- Os pedidos vão com o recurso de reserva da Anthropic ligado: se o modelo principal recusar um pedido pelas regras de segurança dela, outro modelo da Anthropic pode responder no lugar, na mesma conta.
- Nenhuma dependência nova: a nuvem usa o mesmo cliente HTTP que já baixava os modelos. Os testes falam com um servidor falso no próprio computador; nada chega à Anthropic durante os testes.
- O plano da fase 13 agora diz com todas as letras que o link curto cifrado só esconde o destino do servidor se ele entregar sem alteração a página que abre o link; a escolha da defesa (página com hash conferido, abrir pelo próprio app ou outra) fica para o PR do encurtador. A seção do plano no README também passa a contar as catorze fases, de 0 a 13, em vez de onze.
- O painel da nuvem não volta mais a um estado antigo quando uma leitura atrasada chega depois de uma mudança mais nova (por exemplo, mostrar a chave guardada logo depois de você mandar esquecer), e não mexe em nada se a janela fechar no meio de uma mudança.

### v0.7.3: plano da fase 13, o dia a dia

**Ajustes**

- O [plano de maturidade](docs/PLANO-DE-MATURIDADE.md) ganhou a fase 13: abas de planejamento do dia (planejador com a grade do dia, tarefas com repetição e projetos, e um pomodoro ligado às tarefas) e duas ferramentas pequenas, um gerador de QR code que roda no aparelho e um encurtador de link, que pode ser cifrado para o servidor não saber para onde o link leva.
- A ideia vem do OpenTodo, um gerenciador de tarefas de código aberto sob a licença AGPL. Como o Quark Notes é proprietário, a regra é de sala limpa: aproveitamos só quais funções existem e como se usa cada uma, escritas com palavras nossas e feitas do zero em Rust e no Material 3 do app, sem copiar nenhuma linha de código, texto, ícone ou tela.
- Só documentação: nenhum código do app mudou nesta versão.

### v0.7.2: organizar o quadro com um pedido

**Ajustes**

- Fase 7 do plano, terceira parte: o botão **Organizar** (o ícone de mosaico na barra do quadro infinito) recebe um pedido em palavras, como "ligue a coleta à análise e alinhe tudo à esquerda", e o mesmo modelo Qwen3 de **Pergunte às notas**, no próprio computador, o transforma em ações: ligar duas formas com uma seta (com ou sem rótulo), alinhar formas por uma borda ou pelo centro, espaçá-las por igual e acrescentar caixas, elipses ou losangos.
- O pedido vale para as formas selecionadas ou, sem seleção, para todas; a janela diz qual dos dois. Setas, linhas, traços livres e formas travadas ficam de fora, e uma caixa com o seu rótulo conta como uma forma só.
- O modelo não mexe no quadro. Ele vê só uma lista numerada das formas (o tipo e as palavras de cada uma) e escreve algumas linhas de ação; o próprio quadro confere cada linha contra essa lista antes de qualquer coisa mudar. Se uma linha não serve, o app pede de novo uma vez, dizendo o motivo; se a segunda também não serve, a janela diz que o modelo não conseguiu transformar o pedido em ações, e nada muda.
- Tudo entra num passo só: um Ctrl+Z desfaz todas as ações, e a mudança fica no histórico e sincroniza cifrada como qualquer edição. As setas são ligadas por último, nas formas já no lugar novo. Se uma forma da lista some ou é travada enquanto o modelo pensa (por exemplo, numa edição de outra pessoa), nada é aplicado e a janela pede para tentar de novo.
- O modelo continua fazendo uma coisa por vez, e **Parar** interrompe o pedido; o que chegar depois do Parar é descartado.
- A revisão local antes do envio corrigiu dois pontos: três frases da janela tinham nomes que a biblioteca de traduções leria como plural; e uma seleção feita só de setas mostrava "vale para as 0 formas selecionadas", em vez de dizer que nada ali pode ser organizado.
- A revisão do PR corrigiu mais alguns pontos antes de mesclar. Uma resposta do modelo cortada pelo tamanho não é mais usada pela metade: o app pede de novo. Uma linha de ação digitada errado no fim da resposta não some mais em silêncio, e a resposta inteira é recusada. O texto escrito com duplo clique numa caixa agora fica preso a ela (andam juntos e contam como uma forma). Se uma forma da lista ganhar ou perder um elemento enquanto o modelo pensa, nada é aplicado. Distribuir formas largas demais as põe lado a lado em vez de sobrepor, setas entre formas muito próximas não saem mais ao contrário, e formas que não se moveram não são gravadas de novo no histórico.
- A segunda leva da revisão do PR corrigiu mais dois pontos. Uma linha de ação digitada errado com um ponto ou uma exclamação no fim (como `MOVE 2.`), ou curta com uma palavra depois do número (como `move 2 right`), também faz a resposta ser recusada, em vez de sumir. E uma resposta do modelo que chega logo depois de você trancar o cofre é descartada, em vez de entrar no quadro.

### v0.7.1: assistente de texto no editor

**Ajustes**

- Fase 7 do plano, segunda parte: o botão **Assistente** (a varinha na barra do editor de texto) chama três ferramentas do mesmo modelo Qwen3 de **Pergunte às notas**, no próprio computador: **Resumir** a nota em poucos pontos, montar uma **Lista de tarefas** com as ações que ela pede, e **Escrever trecho**, a partir de um pedido seu em até 400 caracteres.
- O modelo entrega um rascunho, e nada muda até você escolher onde ele vai. **Inserir na nota** põe o texto depois da linha do cursor, separado por linhas em branco e nunca dentro de um bloco de código ou de fórmula; é uma edição como outra qualquer, então um Ctrl+Z tira tudo e a mudança sincroniza cifrada. **Nota nova** cria uma nota na mesma pasta, com um título que diz de onde veio e uma última linha avisando que o modelo local a escreveu; a original fica como está.
- O rascunho passa por uma conferência antes de aparecer: a lista de tarefas guarda só as linhas de lista, todas no formato `- [ ] tarefa`, sem repetidas e com no máximo 20; um resumo ou trecho sem palavras é pedido de novo uma vez, com o motivo; um bloco de código ou fórmula que o modelo deixou aberto é fechado, para não engolir o resto da nota. Se a nota não pede nenhuma ação, a janela diz isso em vez de inventar tarefas.
- Numa nota só de leitura (compartilhada com você como leitor), o rascunho pode virar nota nova, mas não entra na nota.
- O modelo continua fazendo uma coisa por vez, e **Parar** interrompe o rascunho; o que chegar depois do Parar é descartado.
- A revisão local antes do envio corrigiu quatro pontos: um rascunho que o modelo não terminou por falta de espaço perde a última linha, que podia estar pela metade; o texto da nota não consegue mais se passar pelo seu pedido; o rascunho não entra no meio de uma tabela, citação, item de lista ou bloco aberto dentro deles; e uma nota na lixeira não recebe rascunho.
- A revisão automática do PR achou mais um ponto, corrigido antes de mesclar: um clique em **Assistente** ou **Traduzir nota** feito enquanto a última edição ainda ia para o cofre agia sobre outra nota, se você trocasse de nota nesse instante. Agora esse clique é descartado.

### v0.7.0: diagrama no quadro a partir de uma nota

**Ajustes**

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

### v0.6.3: correções da revisão da tradução

**Bugs**

- Um bloco de código aberto logo depois da marca de um item de lista (`- ~~~rust`) não era reconhecido: o código ia para o modelo, o fechamento era lido como abertura e o texto depois do bloco ficava sem tradução. Agora o bloco pertence ao item e termina com ele.
- Uma marca escrita de outro jeito pelo modelo (`⟦01⟧` no lugar de `⟦1⟧`) passava na conferência e podia virar um link do avesso. Agora só vale a marca exata.
- Uma resposta só com as partes protegidas, sem nenhuma palavra, era aceita e o texto da linha sumia. Agora ela é recusada, pedida de novo e, se preciso, a linha fica no original e entra na conta do aviso.
- Numa tabela, o modelo podia levar o código de uma célula para outra mantendo as barras no lugar. Agora cada célula precisa voltar com as suas partes protegidas; espaços e palavras dentro dela podem mudar.
- Uma linha com dezenas de milhares de `[` sem `]` deixava a tradução muito lenta (16 segundos para preparar uma linha). Agora ela é lida poucas vezes.
- O teste da junção dos pedaços em chinês não testava nada: o modelo de teste devolvia o texto igual e a tradução caía no original. Agora cada pedaço volta diferente e o teste confere a junção exata, sem espaço.
- Se você trocasse de pasta enquanto a lista recarregava depois de uma tradução, a lista antiga podia cobrir a pasta nova. Agora a lista só aparece se o lugar ainda é o mesmo. Vindo de uma busca, o aviso só diz que abriu a nota nova depois que a lista de todas as notas carregou.
- O **Parar** da janela de tradução podia, num instante logo depois do fim da tradução, cancelar uma pergunta nova feita em **Pergunte às notas**. Agora ele para só a tradução que começou.

### v0.6.2: capturas da fase 6

**Ajustes**

- Três capturas novas em "O app funcionando", feitas no app real: a escolha de idioma na entrada, o app inteiro em chinês simplificado e a janela de traduzir nota. Elas fecham a fase 6 do plano.

### v0.6.1: tradução de notas no aparelho

**Ajustes**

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

### v0.6.0: o app em quatro idiomas

**Ajustes**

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

### v0.5.0: o assistente lembra

**Ajustes**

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

### v0.4.3: capturas novas do README

**Ajustes**

- As capturas de tela deste README foram refeitas com a interface nova em Material Web.

**Bugs**

Estes apareceram enquanto as capturas eram feitas.

- A nota escolhida na lista ficava num azul forte, e a hora e o começo do texto mal se liam sobre ele. Agora a linha escolhida ganha um tom suave da cor da marca, com o texto na cor de sempre. O mesmo vale para as opções escolhidas em grupos de botões e nas abas.
- O título "Quark Notes" na barra lateral quebrava em duas linhas, espremido pelos botões de ferramentas. As ferramentas agora ficam numa linha própria, logo abaixo do título.
- Com uma nota longa aberta, o rodapé da barra lateral, com "Sincronizado" e a Lixeira, saía pela parte de baixo da janela. As três colunas agora ficam sempre dentro da janela, e só a nota rola.
- Em Contatos e aparelhos, depois de escolher Aparelhos, o marcador da aba continuava em Contatos. Agora ele acompanha a aba aberta.
- O aviso de nota somente leitura usava o vermelho dos erros. Agora usa o índigo dos avisos informativos.

### v0.4.2: Material Web, parte 2

**Ajustes**

- Fase 12 do plano, concluída: o MUI e o Emotion saíram do projeto. Avisos curtos, dicas de passar o mouse, alertas e o contador de convites agora são componentes próprios, desenhados com as cores e formas do Material 3, e o layout das telas usa CSS simples sobre esses mesmos tokens.
- O app ficou um pouco mais leve para baixar: somando JavaScript e CSS comprimidos, o pacote caiu de 517,9 kB para 510,4 kB.
- As dicas de passar o mouse também aparecem quando o foco chega pelo teclado e somem com Esc; o aviso curto espera enquanto o mouse ou o foco está sobre ele.

**Bugs**

- Dois testes simulavam a renderização da nota sem o campo de estilos que o app espera. No CI, quando a resposta simulada chegava antes do fim do teste, a pré-visualização quebrava. Os testes agora mandam a resposta completa.
- O nome de um contato não some mais se for digitado no instante em que a lista de contatos acaba de abrir.
- O aviso no rodapé da janela não some mais enquanto o foco do teclado está nele, nem fica preso aberto depois de reaberto.
- As dicas dos botões agora também são lidas por leitores de tela, como a explicação de "Compactar histórico".

### v0.4.1: Material Web, parte 1

**Ajustes**

- Fase 12 do plano, primeira parte: os botões, campos, janelas, menus, listas, chaves e abas do app agora são os componentes oficiais do Material 3 (Material Web), no lugar dos do MUI. As cores claras e escuras saem das regras do Material 3 e os ícones vão embutidos no app, sem baixar nada.
- Avisos curtos, dicas de passar o mouse e o layout ainda usam o MUI; eles mudam na segunda parte, que também tira o MUI do projeto.

**Bugs**

- O leitor de tela agora anuncia as abas como abas, conta os itens das listas, chama o editor de "Texto da nota" e o quadro de desenho de "Quadro". Antes, alguns desses elementos não tinham nome ou papel.
- O microfone e as ferramentas do quadro não ficam mais com cara de ligados quando a ação não aconteceu (por exemplo, quando ainda não há modelo de voz).
- Enter num campo de uma linha volta a enviar o formulário, como antes da troca: desbloquear o cofre, criar o cofre, renomear e trocar a senha. Com o botão de enviar desligado, Enter não faz nada, e Enter no botão de mostrar a senha só mostra a senha.
- Uma chave, um seletor, uma aba ou um filtro que o app recusa volta ao estado certo na hora, em vez de ficar mostrando a opção recusada.
- O painel **Funções** põe o cursor na busca já na primeira vez que abre, e escolher uma função deixa o cursor no texto, não no botão.
- As pastas com subpastas abrem e fecham pelo teclado: seta para a direita abre, seta para a esquerda fecha, e o leitor de tela diz se a pasta está aberta.

### v0.4.0: pergunte às notas

**Ajustes**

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

### v0.3.1: voz local

**Ajustes**

- Fase 3 do plano: ditado e transcrição com o Whisper rodando neste computador. O botão de microfone na barra da nota grava enquanto você fala, e o texto de cada frase entra no cursor assim que você faz uma pausa. O botão ao lado transcreve um arquivo de áudio (WAV, MP3, M4A, AAC, OGG ou FLAC, até uma hora) e coloca o texto na nota com a hora de cada trecho, como `[01:24] combinamos a entrega`.
- A janela **Voz**, na barra lateral, oferece três modelos (Leve, Equilibrado e Preciso, de cerca de 60 MB a 570 MB) e o idioma da fala. Cada modelo é baixado uma vez e conferido pelo SHA-256 fixado no código, e um detector de voz (Silero) evita que o Whisper invente frases no silêncio. Frases que o Whisper costuma inventar, como "Obrigado por assistir", são descartadas quando são tudo o que ele ouviu, assim como as notas de som, como "[Som de fundo]" ou "(risos)".
- O som nunca vai para o disco: o microfone e o arquivo são lidos na memória, convertidos para 16 kHz e apagados (`zeroize`) assim que viram texto. Guardar o próprio áudio dentro da nota fica para quando o app tiver anexos cifrados.
- No macOS, o sistema pede a permissão do microfone com um aviso que explica esse uso.
- A fase 11 entrou no [plano de maturidade](docs/PLANO-DE-MATURIDADE.md#fase-11--modelos-tipos-de-nota-e-agentes-de-ia): modelos de página (planner, storyboard, Cornell, kanban e outros), novos tipos de nota (código, tabela, Mermaid, mapa mental, painel), IA na escrita e um servidor MCP com CLI para agentes como Cursor, Claude Code e Codex.
- A fase 10 (auditoria da criptografia) ganhou a preparação pós-quântica, pelos princípios da [declaração 1 do CIRG](https://cirg.org/statements/1/): envelopes de compartilhamento híbridos X25519 + ML-KEM-1024, assinaturas Ed25519 + ML-DSA-87, um identificador de algoritmo em cada formato para trocar de esquema por rotação de época, e uma reserva de outra família (SLH-DSA).
- Guia de design para quem trabalha no app: a skill [Material 3 Expressive](.claude/skills/material-expressive-skill/SKILL.md) (licença MIT) fica em `.claude/skills/`. O Claude Code a carrega sozinho quando o trabalho mexe na interface, e ela orienta cores, tipografia, forma, movimento, estados e acessibilidade. Como o app usa Material Web, ela entra pelos tokens `--md-sys-*` ([origem e uso](.claude/skills/material-expressive-skill/ORIGEM.md)).
- Correções da revisão: o texto ditado entra num parágrafo próprio quando o cursor está no fim de um bloco, e não entra numa nota aberta só para leitura (o app avisa em vez de perdê-lo); fechar a nota durante o ditado para a gravação; uma falha no último trecho não apaga o que já tinha sido transcrito; trocar de modelo duas vezes rápido não deixa um carregamento velho vencer; um download interrompido não deixa arquivo pela metade no disco; e "música" ou "risos" ditados de propósito ficam no texto, só a nota de som entre colchetes some; e um arquivo que só tem zumbido ou silêncio é recusado em vez de virar uma frase inventada.
- O motor de voz (whisper.cpp) passa a ser compilado para uma base portátil de processador (AVX2) em vez de só para a máquina que compila; antes, o app gerado numa máquina mais nova podia fechar com "instrução ilegal" num computador mais antigo, como aconteceu na CI.

### v0.3.0: busca por sentido

**Ajustes**

- Fase 2 do plano: a busca acha notas pelo sentido, não só pelas palavras. "Hipertensão" encontra a nota que fala em "pressão alta". O botão **Busca por sentido**, no topo da barra lateral, baixa o modelo uma vez (multilingual-e5-small, licença MIT, cerca de 490 MB), confere cada arquivo pelo SHA-256 fixado no código e liga a busca. Os resultados achados só pelo sentido aparecem com o selo "por sentido".
- O modelo roda neste computador, em Rust puro (candle). Os trechos e os vetores ficam dentro do cofre SQLCipher, cifrados como as notas; um teste confere que nem o texto nem os números aparecem legíveis no arquivo.
- As notas são indexadas em segundo plano, em lotes, só as que mudaram. O cofre fica preso no máximo dezenas de milissegundos por vez (53 ms no teste com 10 mil notas), então a interface não trava. Uma nota editada enquanto era indexada não recebe vetores velhos: ela volta para a fila.
- A barra de busca junta as duas listas, por palavra e por sentido, com *reciprocal rank fusion*: uma nota no topo das duas vem primeiro, e uma achada só pelo sentido ainda aparece.
- Mudança em relação ao plano: em vez do fastembed com ONNX e do sqlite-vec, o modelo roda no candle e os vetores ficam numa tabela comum, comparados um a um em Rust. O motivo é que o projeto proíbe código `unsafe` e extensões em C carregadas no SQLite; a comparação um a um é exata e leva poucos milissegundos no tamanho de um cofre pessoal. O adaptador do Rig fica para a fase 4.
- CI nova: um job baixa o modelo na revisão fixada, confere os hashes e testa a busca por sinônimo com o modelo de verdade.
- Plano: entra a fase 10, uma auditoria da criptografia ponta a ponta depois da aba Científico, com um teste que procura texto em claro em tudo o que sai do aparelho e uma tela que mostra o que o servidor recebe.
- Correções da revisão: a lista por sentido deixa de fora as notas na lixeira antes de ordenar, então uma nota longa apagada não empurra mais uma nota viva para fora; apagar uma nota de vez também tira os vetores dela da memória; um modelo que termina de carregar depois de ser apagado é descartado; se a preferência não puder ser gravada, o app avisa em vez de dizer que deu certo; e um erro de download some da janela quando a nova tentativa funciona.

### v0.2.9: ambiente de teste e README em quatro idiomas

**Ajustes**

- Fase 0 do plano: Dockerfile do servidor de sincronização e um compose com Postgres em `deploy/`, com o passo a passo para subir no Dokploy da VPS ([deploy/README.md](deploy/README.md)). O servidor e o banco sobem saudáveis e as notas ficam guardadas no Postgres.
- Fase 1 do plano: README em [inglês](README.en.md), [espanhol](README.es.md) e [chinês](README.zh-CN.md), com uma barra de idiomas no topo. O português continua sendo a referência.
- Fase 9 no plano: a aba Científico, para depois das fases de IA, com ficha e resumo estruturado de artigos pela IA local, ícones abertos (MIT, ISC e CC0) e cores nas pastas e capas em Quarkdown.
- CI nova: monta a imagem do servidor e sobe o compose a cada mudança no servidor, e avisa (sem falhar) quando o README em português muda e as traduções ficam para trás.

### v0.2.8: plano de maturidade

**Ajustes**

- Novo [plano de maturidade](docs/PLANO-DE-MATURIDADE.md): o caminho em nove fases até o app ficar pronto para ser aberto, com ambiente de teste numa VPS, README em inglês, espanhol e chinês, busca semântica, voz local com Whisper, perguntas às notas, memória do agente, app em quatro idiomas e um portão de abertura.
- Dois diagramas novos: a arquitetura da IA local (`docs/diagrams/ia-local.png`) e o mapa das fases (`docs/diagrams/plano-maturidade.png`).
- Só documentação: nenhum código do app mudou nesta versão.

### v0.2.7: vitrine do repositório

**Ajustes**

- Badges no topo do README: estado da CI e da verificação de segurança, versão, licenças, conhecimento zero e as tecnologias principais, mais uma linha de atalhos.
- Documentos padrão do GitHub: `CONTRIBUTING.md`, `SECURITY.md`, `SUPPORT.md`, `CODE_OF_CONDUCT.md` e `CHANGELOG.md`, apresentados na seção [Contribuir, segurança e suporte](#contribuir-segurança-e-suporte).
- Formulários de issue para bug e melhoria (sem issue em branco, com o caminho do relato privado de segurança), modelo de pull request com lista de conferência e `CODEOWNERS`.

### v0.2.6: a senha continua valendo depois de uma frase nova

**Bugs**

- Gerar uma frase de recuperação nova fazia a senha parar de abrir o cofre: a senha fica presa à versão do cabeçalho, e a frase nova subia a versão sem prender a senha de novo. Agora gerar a frase pede a senha atual e a prende à versão nova. Uma senha errada é recusada antes de gravar qualquer coisa e conta para a mesma espera da porta de entrada. Nenhum botão do app usava essa função ainda, então nenhum cofre foi afetado.

### v0.2.5: achados antigos do Semgrep e da revisão automática

A primeira varredura completa no GitHub achou dois pontos que já estavam na `main` antes do plugin de segurança, e a revisão automática deste PR achou mais quatro no código da v0.2.3 e da v0.2.4.

**Bugs**

- O app procurava o motor do Quarkdown em três lugares, inclusive numa variável de ambiente e numa pasta de desenvolvimento, mesmo no build de produção. Agora o build de produção só usa o motor que o instalador põe ao lado do app; os outros dois caminhos ficam só no build de desenvolvimento.
- O exemplo que gera o cofre das capturas lê a pasta de saída da linha de comando. É uso legítimo, sem decisão de segurança; ficou marcado com o motivo, para o Semgrep não acusar de novo.
- Atrás de um proxy, o servidor lia o primeiro campo do cabeçalho de endereço, que o próprio cliente pode escrever. Assim dava para trocar de endereço a cada pedido e escapar dos limites de login e de conexão. Agora vale só o último campo, o que o proxy acrescenta.
- Com o cofre aberto em duas janelas, a janela aberta antes ainda aceitava a senha antiga para trocar de senha, e gravava por cima a troca feita na outra. Agora a troca confere a senha no cabeçalho que está no disco e se constrói em cima dele.
- O portão local passava como "sem parâmetros de teste" quando o `cargo tree` falhava. Agora a falha do `cargo tree` derruba o portão.
- O teste de que frases de recuperação erradas contam para a espera usava uma frase inválida, que nem chega a contar. Agora usa uma frase válida de outro cofre e confere que a espera começa.

### v0.2.4: teste de penetração e segurança no GitHub

**Ajustes**

- Teste de penetração da criptografia e do servidor de sincronização: 32 testes de ataque (adulteração, repetição, volta de cabeçalho antigo, rebaixamento do Argon2, envelopes e épocas forjados, logins repetidos, quadros hostis), todos barrados. Detalhes em [Teste de penetração](#teste-de-penetração).
- Os três scanners agora também rodam no GitHub, em todo pull request, na `main` e toda segunda.
- O portão confere que o parâmetro de teste do Argon2 não entra no build do app nem no do servidor.

**Bugs**

- A varredura do histórico com o TruffleHog falhava quando o repositório era uma worktree do git. Agora monta o banco comum do git.

**Ficou para depois**

- Rodar Semgrep e Trivy daqui: o Docker Hub recusou baixar as imagens (limite de downloads). A primeira varredura completa sai pelo workflow do GitHub.

### v0.2.3: plugin de segurança e capturas da entrada

**Ajustes**

- Três verificações de segurança como ganchos do git, cada uma num contêiner com versão fixa: TruffleHog procura segredos no commit, Semgrep procura código perigoso e Trivy procura dependências com falha conhecida no push. Detalhes em [Verificação de segurança](#verificação-de-segurança).
- README com capturas reais das telas novas de entrada: senha fraca, senha boa, troca de senha e espera depois de erros.

**Bugs**

- O medidor de força da senha subia por cima da dica quando ela ocupava três linhas. Agora fica logo abaixo da dica.
- O login da v0.2.2 tinha sido mesclado na branch das correções, e não na `main`. Este PR o leva para a `main`.
- Uma senha fraca escrita com letras de largura total (como ｐａｓｓｗｏｒｄ) passava na nota de força, mas virava a senha comum na hora de abrir o cofre. Agora a nota é dada à senha já normalizada (NFKC), igual à que deriva a chave.
- Se o relógio do computador voltasse no tempo durante a espera, a espera recomeçava do zero e podia durar mais que o devido. Agora conta a partir da nova hora sem passar do tempo restante.
- Duas tentativas erradas ao mesmo tempo podiam contar como uma só. Agora entram na fila e todas contam.
- No servidor, uma enxurrada de endereços novos fazia o limitador varrer a tabela inteira a cada conexão. Agora varre no máximo uma vez a cada 10 segundos.
- Se o app não conseguisse avaliar a senha, a tela a dava como boa. Agora mostra que não conseguiu, mantém o botão travado e tenta de novo sozinha.
- A tela guardava uma cópia da senha depois de o campo ser apagado. Agora descarta.

### v0.2.2: entrada robusta no cofre

**Ajustes**

- Senha nova com pelo menos 12 caracteres e força mínima 3 de 4 (zxcvbn), com medidor na tela que usa a mesma regra do Rust.
- Botão de mostrar e esconder a senha, e preenchimento automático correto (senha nova ou atual) para gerenciadores de senha.
- Depois de 5 erros na senha ou nas 24 palavras, uma espera que dobra de 30 s até 15 min e sobrevive a reiniciar o app.
- Trocar a senha pelo menu lateral, pedindo a atual; as 24 palavras continuam as mesmas.
- No servidor, tetos por endereço para conexões, logins com assinatura falsa, contas novas e buscas de vínculo.

**Bugs**

- Um aviso do clippy em um teste do núcleo quebrava o portão local.

### v0.2.1: correções da revisão do PR #2

**No aparelho**

- Uma revogação chegava e se perdia se a nota estivesse fora dos alvos ativos. Agora fica marcada mesmo assim.
- Edições que não podiam sair (nota só de leitura, presa atrás de uma chave nova, não seguida) ocupavam o lote e travavam as de outras notas. Agora a fila é lida em páginas e só conta o que de fato sai.
- Remover um membro, gerar a chave nova e enfileirar a época viraram uma operação só: ou acontece tudo, ou nada.
- Aceitar um convite grava a nota, a chave e o dono juntos, numa transação. Antes, uma falha no meio deixava uma nota compartilhada sem dono, que passava por nota sua.
- Uma nova tentativa de aceitar um convite agora refaz também a entrada da nota no índice, caso ela tenha sido a parte que falhou.
- O convite e a resposta são marcados juntos, no fim do aceite.
- Uma nota só de leitura não aceita mais importação.
- Compartilhar ou compactar que falham devolvem as edições que tinham reservado; compactar recusa nota inexistente.
- Convites antigos (protocolo 1) voltaram a abrir; o contexto dos novos continua coberto pela assinatura.

**No servidor**

- O aviso de revogação passa a ser ouvido antes do aparelho se registrar; se o canal atrasa ou fecha, a sessão cai (falha fechado).
- A checagem de escrita e a gravação acontecem na mesma vez do documento que `Grant` e `Revoke`, sem brecha para uma troca de papel no meio.
- A recusa de uma escrita é enviada depois de liberar essa vez. Antes, um cliente que não lia as respostas podia segurar o documento para todos.
- Ao se inscrever num documento, o canal ao vivo e a leitura de acesso acontecem na mesma vez do documento. Antes, revogar e devolver o acesso nesse intervalo podia cortar as atualizações ao vivo.
- Os canais de convites e de conta são inscritos com o mapa travado, sem corrida com a limpeza periódica.

**Ficou para depois, de propósito**

- A varredura das edições pendentes recomeça do início a cada ciclo. Só atrapalha com mais de 16 mil edições presas na frente de uma que pode sair; um cursor que dá a volta resolveria, ao custo de mandar edições de uma nota fora de ordem.

## Quark Notes vs. outros apps

Comparamos 15 apps em novembro de 2026, lendo as páginas oficiais, a documentação
e os repositórios de cada um. "S" é sim, "P" é parcial, "N" é não e "?" é algo
que não conseguimos confirmar.

| App | Offline | E2EE | Compartilha com E2EE | Quadro | Documento programável | Sync próprio | Código aberto | IA | Voz |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| **Quark Notes** | **S** | **S (padrão)** | **S, por nota e com papéis** | **S** | **S (Quarkdown)** | **S** | P (motor GPLv3) | planejado | planejado |
| Obsidian | S | Opcional (Sync pago) | ? | S (Canvas) | P (plugins) | N | N | só plugins | ? |
| Notion | P | N | N | N | P (bancos de dados) | N | N | S | S (plano Business) |
| Bear | S | Opcional, por nota | N | N | N | N | N | via MCP (Mac) | ? |
| Logseq (DB) | S | Opcional | S (beta) | S | P (consultas) | S | S (AGPL-3.0) | ? | ? |
| Anytype | S | S (padrão) | S, por espaço inteiro | ? | P (tipos e blocos) | S | P (fonte disponível) | ? | ? |
| AFFiNE | S | N | N | S | P | S | P (editor MIT) | S (pago) | ? |
| AppFlowy | S | N | N | N | P | S | P (clientes AGPL) | S (inclusive Ollama) | ? |
| Standard Notes | S | S (padrão) | ? | N | N | S | S (AGPL-3.0) | N | ? |
| Joplin | S | Opcional | S, sem tempo real | N | P (Markdown e matemática) | S | S | S (beta, com Ollama) | ? |
| Notesnook | S | S (padrão) | N | N | N | S | S (GPLv3) | ? | ? |
| SiYuan | S | S (nuvem oficial) | N | ? | P (SQL embutido) | P | S (AGPL-3.0) | S (chave própria) | ? |
| Heptabase | P | N | N | S | N | N | N | S | S (via OpenAI) |
| Craft | P | ? | ? | S | N | N | N | S | ? |
| Typst (web) | N | N | N | N | S | P (on-premises pago) | P (compilador) | ? | ? |

**O que a tabela mostra.** Só Anytype e Logseq juntam offline, E2EE que cobre o
compartilhamento e sync próprio. Nenhum dos quinze junta isso a um documento
programável e a um quadro nativo, e é aí que o Quark Notes se posiciona. Outro
diferencial é a granularidade: o Anytype compartilha o espaço inteiro, enquanto
aqui cada nota tem a sua chave, os seus membros e os seus papéis.

**Onde os outros estão na frente,** e o que isso ensina para o roadmap:

- **Backlinks e grafo** (Logseq, Heptabase, SiYuan) são a base de quem organiza conhecimento.
- **Histórico de versões visível** (Obsidian Sync, AFFiNE, Heptabase). O Loro já guarda esse histórico; falta a tela.
- **Apps mobile e web clipper** (quase todos) são a principal porta de entrada de conteúdo.
- **Publicação na web** (Joplin, Logseq, Notesnook) para mostrar uma nota a quem não usa o app.
- **IA e MCP** viraram padrão em 2026 (Notion, Joplin, Bear, Heptabase, Craft), quase sempre na nuvem e sem E2EE.

<details>
<summary>Fontes da comparação</summary>

Obsidian: [sync](https://obsidian.md/sync), [licença](https://obsidian.md/license), [canvas](https://help.obsidian.md/plugins/canvas) ·
Notion: [offline](https://www.notion.com/help/guides/working-offline-in-notion-everything-you-need-to-know), [preços](https://www.notion.com/pricing), [segurança](https://www.notion.com/security) ·
Bear: [site](https://bear.app/), [fórum](https://community.bear.app/t/bear-web-is-almost-here-and-bear-pro-is-getting-a-new-price/20115) ·
Logseq: [versão DB](https://raw.githubusercontent.com/logseq/docs/master/db-version.md), [changelog](https://discuss.logseq.com/t/logseq-db-changelog/30013/33), [repositório](https://github.com/logseq/logseq) ·
Anytype: [colaboração](https://doc.anytype.io/anytype/collaborate/collaboration), [FAQ](https://anytype.io/faq/), [repositório](https://github.com/anyproto/anytype-ts/) ·
AFFiNE: [preços](https://affine.pro/pricing), [repositório](https://github.com/toeverything/AFFiNE) ·
AppFlowy: [repositório](https://github.com/AppFlowy-IO/AppFlowy), [IA local](https://appflowy.com/guide/appflowy-local-ai-ollama) ·
Standard Notes: [planos](https://standardnotes.com/plans), [repositório](https://github.com/standardnotes/app) ·
Joplin: [novidades da 3.7](https://discourse.joplinapp.org/t/whats-new-in-joplin-3-7/50794), [planos](https://joplinapp.org/plans/) ·
Notesnook: [como o sync funciona](https://notesnook.com/help/sync/how-sync-works), [preços](https://notesnook.com/pricing) ·
SiYuan: [repositório](https://github.com/siyuan-note/siyuan/) ·
Heptabase: [planos](https://support.heptabase.com/en/articles/12990121-plans-and-pricing), [privacidade](https://heptabase.com/privacy_policy) ·
Craft: [offline](https://support.craft.do/en/introduction/offline), [assistente](https://www.craft.do/assistant) ·
Typst: [código aberto](https://typst.app/open-source/), [preços](https://typst.app/pricing/), [web app](https://typst.app/docs/web-app/) ·
Quarto (referência de documento programável, sem sync): [repositório](https://github.com/quarto-dev/quarto-cli).

</details>

## Próximos passos

O caminho completo até o app ficar maduro para ser aberto está no
[plano de maturidade](docs/PLANO-DE-MATURIDADE.md), em dezoito fases (de 0 a 17) que entregam,
cada uma, algo que funciona sozinho. Uma delas, a fase 9, traz a aba **Científico**: uma
biblioteca de artigos em que a IA local preenche metadados e um resumo estruturado
(PICOT ou outro roteiro adequado), com pastas personalizadas por ícones e cores e
capas feitas no Quarkdown.

![Fases do plano de maturidade](docs/diagrams/plano-maturidade.png)

A próxima fronteira é uma **camada de IA que respeita o conhecimento zero**: o
padrão é rodar tudo no aparelho, e a nuvem só entra se você ligar.

![Camada de IA planejada](docs/diagrams/camada-ia.png)

A ideia central é tratar o agente como **mais um colaborador do CRDT**. Assim
como a Bia e o Caio editam a mesma nota sem pisar um no outro, o agente escreve
por meio do Loro: cada mudança entra no histórico, pode ser desfeita com Ctrl+Z e
sincroniza cifrada como qualquer outra edição.

### 1. Agentes com Rig

- **[`rig`](https://github.com/0xPlaygrounds/rig) 0.47** como orquestrador: agentes com ferramentas tipadas, streaming e mais de 20 provedores, entre eles **Ollama** e **llama.cpp** para modelos locais. A nuvem opcional (Anthropic, com a chave da própria pessoa) fala direto com a API, pelo mesmo cliente HTTP dos downloads.
- As ferramentas do agente são funções Rust do próprio núcleo (ler nota, inserir trecho, criar elemento no quadro, buscar), e não acesso livre ao disco.
- Um servidor **MCP** (`rig-rmcp`, sobre o `rmcp`) para que agentes externos usem o cofre, sempre com a permissão de quem está com o cofre aberto.
- Cuidado registrado: o Rig ainda é pré-1.0 e quebra API entre versões, então ele fica atrás de uma trait nossa.
- Feito na v0.4.0: o provedor llama.cpp do Rig responde às perguntas às notas, atrás da trait `Llm` do crate `qn-ask`. Falta o agente com ferramentas.

### 2. Escrita inteligente por voz

O ditado e a transcrição de áudio locais já estão no app desde a v0.3.1. Falta ligar a voz às perguntas da fase 4 e ao passo de lapidar.

- Transcrição local com **[`whisper-rs`](https://github.com/tazz4843/whisper-rs)** (whisper.cpp). O modelo `small` ocupa cerca de 466 MiB e cobre bem o português do Brasil.
- Alternativa mais leve com **Parakeet TDT 0.6B v3** via `parakeet-rs` ou `transcribe-rs`. Ressalva: ele foi treinado em português europeu, então o sotaque brasileiro precisa ser medido antes de virar padrão.
- O fluxo é "ditar, transcrever, lapidar": o texto cru entra na nota e o agente propõe a versão revisada como uma sugestão que você aceita ou recusa.

### 3. Agente criador de gráficos no quadro

- O modelo não desenha pixels nem HTML. Ele emite **ações tipadas** (criar forma, conectar, alinhar, agrupar) que o `qn-canvas` valida antes de aplicar, no mesmo espírito do agent starter kit do tldraw.
- Para diagramas, o modelo pode emitir Mermaid, que é convertido em elementos editáveis, como no "texto para diagrama" do Excalidraw, com um laço de reparo quando a sintaxe falha.
- Um retrato da área visível entra só como contexto, e a fonte da verdade é o JSON das formas.

### 4. Busca semântica e citações

- Embeddings locais: feito na v0.3.0, com multilingual-e5-small rodando em Rust puro (candle) e o índice guardado dentro do cofre cifrado. Falta oferecer modelos maiores (bge-m3) como opção.
- Citações com **[`hayagriva`](https://github.com/typst/hayagriva)** (BibTeX, YAML e mais de 2.600 estilos CSL) e importação do Zotero pela API local ou pela Web API.

### Outras funcionalidades que a pesquisa sugere

| Funcionalidade | Por que importa | Encaixe na arquitetura |
|---|---|---|
| Backlinks e grafo | Base de quem organiza conhecimento | Índice local derivado do CRDT |
| Linha do tempo de versões | Recuperar o que se apagou | O Loro já guarda o histórico |
| Comentários em fio | Revisão entre editor e leitor | Comentários como outro documento CRDT da nota |
| Anexos cifrados e anotação de PDF | Leitura científica | Chave por arquivo, como as notas |
| Flashcards com repetição espaçada | Estudo (por exemplo, medicina) | Cartões gerados a partir das notas |
| Publicação na web | Mostrar uma nota a quem não usa o app | Exporta HTML do motor e publica por link |
| App mobile e web clipper | Capturar no celular e no navegador | Tauri 2 já suporta mobile |
| Espelho em Markdown e PDF paginado | Não prender ninguém num formato fechado | Exportação pelo motor |

## Como rodar

**Pré-requisitos:** Rust estável (com o alvo `wasm32-unknown-unknown` e o
`wasm-bindgen-cli` da mesma versão do crate), Node 22+ com pnpm, e as bibliotecas
do WebKitGTK para o Tauri no Linux.

```bash
pnpm install
./scripts/stage-engine.sh debug      # compila o motor e o coloca como sidecar
./scripts/build-canvas.sh release    # compila o quadro para WebAssembly
pnpm --filter @quark/desktop tauri dev
```

**Pergunte às notas** precisa do llama-server ao lado do app. Ele é compilado do código-fonte do llama.cpp num commit fixado (precisa de CMake e Ninja); o pacote de instalação completo o inclui com a configuração extra:

```bash
./scripts/stage-llama.sh             # só processador (Metal no macOS)
pnpm --filter @quark/desktop tauri build --config src-tauri/tauri.completo.conf.json
```

**Servidor de sincronização** (opcional, em memória para testes locais):

```bash
QN_BIND=127.0.0.1:8787 cargo run -p qn-sync-server
```

**Ambiente de teste na VPS:** o servidor de sincronização com Postgres, em contêiner, está em [deploy/README.md](deploy/README.md).

**Cofres de demonstração** (os mesmos das capturas, senha `quark-demo-2026`):

```bash
QN_BIND=127.0.0.1:8787 cargo run -p qn-sync-server &
cargo run -p quark-notes-desktop --example demo_vault -- /tmp/qn-demo
QUARK_NOTES_DIR=/tmp/qn-demo/ana pnpm --filter @quark/desktop tauri dev
```

O exemplo cria quatro cofres: `ana` (o das capturas), `ana-laptop` (um segundo
aparelho da Ana), `bia` (com um convite ainda sem resposta) e `caio` (que aceitou
o convite como editor).

**Portão de não regressão**, obrigatório antes de começar qualquer feature nova:

```bash
./scripts/check.sh
```

Ele roda formatação, clippy com `-D warnings` e testes dos dois workspaces Rust
(cerca de 180 testes), confere o catálogo do motor contra o frontend, compila o
quadro em WASM e roda typecheck, lint e os 144 testes do frontend. A CI roda o
mesmo portão e testa o servidor contra Postgres e pgrust.

## Verificação de segurança

Três scanners rodam como ganchos do git, cada um num contêiner com versão fixada
por digest (`scripts/seguranca/versoes.env`), nunca `latest`. Pense neles como três
porteiros: um revista o que entra no histórico, os outros dois revistam o que sobe.

| Quando | Ferramenta | O que procura |
|---|---|---|
| `git commit` | TruffleHog | chaves, tokens e senhas no que está no stage (sem rede, sem testar a credencial achada) |
| `git push` | Semgrep | padrões perigosos no código novo em relação à `main`: regras do registro para Rust, TypeScript e React, mais as do projeto em `scripts/seguranca/semgrep-local.yml` |
| `git push` | Trivy | dependências com falha conhecida (alta ou crítica, com correção disponível) em `Cargo.lock` e `pnpm-lock.yaml`, e configuração insegura |

Os três são estáticos: leem só os arquivos deste repositório e nunca acessam um
endereço publicado. Não aponte nenhum deles para produção.

Precisa do Docker (ou `QN_CONTAINER=podman`). Para ligar neste clone:

```bash
./scripts/seguranca/ativar.sh
```

Sem o Docker rodando, o gancho falha em vez de passar calado. Para um push de
emergência, `QN_SEGURANCA=pular git push` (o aviso aparece na tela). Varreduras
completas, à mão:

```bash
./scripts/seguranca/rapido.sh --tudo          # Semgrep e Trivy no repositório inteiro
./scripts/seguranca/segredos.sh --historico   # TruffleHog em todo o histórico
```

Os relatórios (SARIF do Semgrep, JSON do Trivy) ficam em `relatorios/seguranca/`,
fora do git. Exceções do Trivy vão em `.trivyignore.yaml`, sempre com motivo e data
de validade; um falso positivo do Semgrep se cala com `// nosemgrep: <id>` e o motivo.

### Os mesmos porteiros no GitHub

O workflow `seguranca` roda os três scanners, nas mesmas versões, em todo pull
request, em todo push na `main` e toda segunda de manhã (dependência antiga também
ganha falha nova). Quem não ligou os ganchos, ou pulou um, passa por aqui do mesmo
jeito. No pull request o Semgrep olha só o que o ramo trouxe; na `main` e na rodada
semanal, o repositório inteiro. Os relatórios ficam como artefato da execução.

### Teste de penetração

Os scanners procuram padrões conhecidos. O teste de penetração faz outra coisa: põe
um atacante de verdade diante da criptografia e do servidor e confere que cada
tentativa falha fechada, com erro e sem pânico. A imagem é a do serralheiro que, em
vez de ler a especificação da fechadura, tenta abri-la com grampo, chave falsa e
pé de cabra.

O atacante imaginado tem o servidor, o banco ou a rede. Ele tenta:

| Ataque | Onde | Resultado |
|---|---|---|
| Trocar um único bit de qualquer texto cifrado (nonce, corpo, etiqueta), cortar ou emendar bytes | `qn-crypto` | recusado: a etiqueta Poly1305 não fecha |
| Mover o conteúdo de uma nota para outra, de um tipo para outro, ou de uma versão de chave para outra | `qn-crypto` | recusado: o dado associado amarra nota, tipo e versão |
| Repetir uma atualização em outra nota, ou mudar o cabeçalho dela | `qn-crypto` | recusado; repetir na mesma nota não muda nada |
| Alterar qualquer campo do cabeçalho do cofre, remover o MAC ou a ligação de aparelho | `qn-crypto` | recusado pela senha e pelas 24 palavras |
| Servir um cabeçalho antigo, que uma senha vazada ainda abre, ou emendar partes dele no novo | `qn-crypto` | recusado: o aparelho lembra a geração mais alta |
| Rebaixar o Argon2 no cabeçalho, ou inflá-lo para esgotar memória e tempo | `qn-crypto` | recusado, sem gastar a memória |
| Forjar, redirecionar ou reetiquetar um envelope de compartilhamento; usar uma chave X25519 de ordem baixa | `qn-crypto` | recusado: assinatura Ed25519 e checagem do segredo |
| Forjar, emendar ou reetiquetar uma época de chave; repetir uma época antiga | `qn-crypto` | recusado; a antiga é barrada pela versão |
| Achar segredos no texto de depuração (`{:?}`) | `qn-crypto` | só aparece `<redacted>` |
| Despejar milhares de bytes aleatórios e JSON hostil em todos os leitores | `qn-crypto` | nenhum pânico |
| Repetir um login capturado, assinar para outro servidor, emendar o aparelho de um no perfil de outro | servidor | recusado: o desafio é novo a cada conexão |
| Mandar comandos antes do login, logar duas vezes na mesma conexão | servidor | recusado; cinco erros fecham a conexão |
| Quadros malformados, CBOR com tamanho absurdo, 200 mil níveis de aninhamento, quadro acima do teto, uma rajada de lixo em 50 conexões | servidor | a conexão cai, o servidor continua atendendo |

Os testes estão em `crates/qn-crypto/tests/ataques.rs` e
`crates/qn-sync-server/tests/ataques.rs`, rodam no portão e, sozinhos, com:

```bash
./scripts/seguranca/penetracao.sh
```

Tudo roda em memória e em `127.0.0.1`. Nunca aponte estes testes, nem nada
parecido, para o servidor publicado. O portão também confere que o parâmetro de
teste que desliga o piso do Argon2 (`insecure-test-params`) não entra no build do
app nem no do servidor.

## Estrutura do repositório

| Pasta | O que é | Licença |
|---|---|---|
| `apps/desktop` | App Tauri 2 + React 19 + Material Web + CodeMirror 6 | proprietária |
| `crates/` | Núcleo em Rust: criptografia, cofre SQLCipher, CRDT (Loro), protocolo e servidor de sync, cliente do motor, quadro WASM | proprietária |
| `engine/` | Motor `qd-engine`, reescrita do Quarkdown em Rust | **GPL-3.0-only** |
| `docs/diagrams` | Diagramas em HTML, SVG e PNG | proprietária |
| `docs/screenshots` | Capturas do app real | proprietária |
| `deploy/` | Imagem Docker do servidor, compose com Postgres e guia do Dokploy | proprietária |
| `scripts/` | Portão de não regressão e scripts de build | proprietária |

## Contribuir, segurança e suporte

O repositório segue as convenções do GitHub: cada assunto tem o seu arquivo, e o
GitHub mostra os links na aba de issues e na de segurança.

| Arquivo | Para quê |
|---|---|
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | Como preparar o ambiente, rodar o portão e abrir um pull request |
| [`SECURITY.md`](SECURITY.md) | Como relatar uma falha de segurança em particular, sem issue pública |
| [`SUPPORT.md`](SUPPORT.md) | Onde pedir ajuda e o que nunca enviar (senha, frase de recuperação) |
| [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) | Como a gente se trata nas issues e nos pull requests |
| [`.claude/skills/`](.claude/skills/) | Skills para agentes de IA, como o guia de design Material 3 Expressive |
| [`CHANGELOG.md`](CHANGELOG.md) | Índice das versões; o detalhe fica em [Bugs e ajustes das versões](#bugs-e-ajustes-das-versões) |

Issues abrem por formulário (bug ou melhoria), e todo pull request traz uma
lista de conferência com o portão, os testes e a entrada no README.

## Licenças

Todo o repositório é proprietário, **exceto** a pasta `engine/`, que é um
programa separado sob a GPL-3.0-only (veja [`engine/LICENSE`](engine/LICENSE)).
O app usa o motor apenas como processo separado, e nenhum código é compartilhado
entre `engine/` e o resto do repositório.

O Quarkdown original é de [iamgio/quarkdown](https://github.com/iamgio/quarkdown);
o `qd-engine` é uma reescrita independente em Rust, inspirada nele.

A licença de cada dependência e de cada modelo que o app baixa está em
[`docs/LICENCAS.md`](docs/LICENCAS.md), gerado por `scripts/licencas.py` e conferido pelo portão.
