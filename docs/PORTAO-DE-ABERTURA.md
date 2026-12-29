# Portão de abertura

A fase 8 do [plano de maturidade](PLANO-DE-MATURIDADE.md#fase-8--portão-de-abertura)
é uma lista do que precisa ser verdade antes de abrir o Quark Notes para outras
pessoas. Este documento diz, para cada item, se já é verdade, qual é a prova e o
que falta. Ele é atualizado no mesmo PR que muda o estado de um item.

**Estado em 2 de dezembro de 2026: 4 de 7 itens cumpridos.** Dois dos que faltam
dependem de máquinas e da VPS de verdade; o terceiro é uma decisão do mantenedor.

| # | Critério | Estado |
|---|---|---|
| 1 | Sync na VPS há 30 dias sem perda de dados | Falta: começa com a fase 0 |
| 2 | Teste de penetração local e verificações de segurança da CI verdes | Cumprido |
| 3 | README e interface nos quatro idiomas | Cumprido |
| 4 | `CONTRIBUTING.md` com a IA local em modo de desenvolvimento | Cumprido |
| 5 | Requisitos de máquina medidos em três computadores | Falta: precisa das máquinas |
| 6 | Licenças de modelos e dependências revisadas e listadas | Cumprido |
| 7 | Decisão sobre a licença do app | Permissão de uso escrita; abrir ou não o código segue a decidir |

## 1. Sync na VPS há 30 dias sem perda de dados

**Falta.** A fase 0 (servidor de sincronização na VPS, com TLS e backup) ficou
combinada para o fim do plano. O guia de instalação já está em
[`deploy/README.md`](../deploy/README.md).

O relógio dos 30 dias começa no primeiro deploy. Para contar como "sem perda de
dados", estes três registros precisam existir no fim do período:

- a data do primeiro deploy e de cada atualização do servidor;
- pelo menos uma restauração do backup feita de ponta a ponta, num banco vazio,
  com os aparelhos sincronizando de novo depois dela;
- dois aparelhos com o mesmo cofre mostrando as mesmas notas no último dia.

## 2. Teste de penetração local e verificações de segurança da CI

**Cumprido**, e continua valendo enquanto o portão estiver verde.

- O teste de penetração local ([`scripts/seguranca/penetracao.sh`](../scripts/seguranca/penetracao.sh))
  tenta ler, forjar, repetir e enfraquecer a criptografia e ataca o servidor com
  logins forjados e mensagens hostis. Os mesmos testes (`ataques`, em `qn-crypto` e
  `qn-sync-server`) rodam dentro do `scripts/check.sh` em todo PR.
- A CI de segurança (TruffleHog no histórico inteiro; Semgrep e Trivy no código e
  nas dependências) roda em todo PR e toda segunda-feira. Na `main` de 2 de
  dezembro de 2026 (commit `5020035`), todos os jobs passaram: portão, segredos,
  código e dependências, Postgres, pgrust, modelo, voz e perguntas.

## 3. README e interface nos quatro idiomas

**Cumprido.** O README existe em português, inglês, espanhol e chinês
simplificado (fase 1), e o workflow `traduções` confere que as quatro versões
acompanham cada mudança. A interface também está nos quatro idiomas (fase 6); o
lint do frontend confere que toda frase existe nos quatro arquivos.

## 4. `CONTRIBUTING.md` com a IA local

**Cumprido.** A seção [IA local em modo de desenvolvimento](../CONTRIBUTING.md#ia-local-em-modo-de-desenvolvimento)
explica como compilar o llama-server, onde ficam os modelos baixados num cofre de
teste e como rodar os testes com os modelos de verdade, inclusive a avaliação das
50 perguntas sem rede.

## 5. Requisitos de máquina medidos em três computadores

**Falta.** Precisa de três máquinas físicas: um notebook só com processador, um
PC com placa de vídeo de 8 GB e um Mac com Apple Silicon. Os números da seção
[Requisitos para rodar](PLANO-DE-MATURIDADE.md#requisitos-para-rodar) do plano
ainda são estimativas.

Em cada máquina, com o llama-server compilado para ela e os modelos baixados
(passo a passo no `CONTRIBUTING.md`):

```bash
QN_AVALIACAO=1 QN_LLAMA_SERVER=/caminho/llama-server QN_ASK_MODEL=/caminho/modelo.gguf \
  cargo test --release -p qn-ask --features llm --test avaliacao -- --nocapture --test-threads=1
QN_VOZ_DIR=/caminho/voz \
  cargo test --release -p qn-voice --features whisper,arquivos --test whisper_real -- --ignored --nocapture --test-threads=1
```

A avaliação imprime o tempo para carregar o modelo, o tempo de cada uma das 50
respostas e a taxa de acertos; o teste de voz imprime quanto tempo levou para
transcrever a amostra. Os resultados entram nesta tabela:

| Máquina | Sistema | Processador | Memória | Placa de vídeo | Modelo | Carregar | Resposta (mediana) | Acertos | Transcrição (amostra de 11 s) |
|---|---|---|---|---|---|---|---|---|---|
| Notebook só com processador | | | | nenhuma | | | | | |
| PC com GPU de 8 GB | | | | | | | | | |
| Mac com Apple Silicon | | | | integrada | | | | | |

## 6. Licenças de modelos e dependências

**Cumprido.** [`docs/LICENCAS.md`](LICENCAS.md) lista a licença de cada modelo que
o app baixa, dos programas compilados no instalador e de todas as dependências dos
dois workspaces Rust e do frontend. O arquivo é gerado por
[`scripts/licencas.py`](../scripts/licencas.py), e o portão falha quando:

- uma dependência do app tem licença copyleft forte (GPL, LGPL, AGPL), licença
  desconhecida ou nenhuma;
- um modelo novo entra num `model.rs` sem a licença revisada no script;
- o arquivo fica desatualizado.

Hoje tudo no app é permissivo, com uma exceção marcada: 19 crates em MPL-2.0
(copyleft por arquivo; o principal é o `symphonia`, que lê os arquivos de áudio).
Os modelos são Apache-2.0 (Gemma 4 e Qwen3) e MIT (multilingual-e5-small, Whisper e Silero).

## 7. Decisão sobre a licença do app

**Em aberto para a abertura ao público.** Em 25/12/2026 o mantenedor decidiu que o app segue
fechado enquanto um grupo pequeno de convidados testa. Quem recebe o instalador recebe junto,
por escrito, a [permissão para usá-lo](PERMISSAO-DE-USO.md): de graça, sem vender nem
redistribuir. Hoje o app é proprietário ([`LICENSE`](../LICENSE)) e o motor
(`engine/`) é GPL-3.0-only, num processo separado. A decisão é do mantenedor;
nada neste documento muda a licença.

O que já se sabe para ajudar a decidir:

- As dependências do app não prendem a escolha: com tudo permissivo e o MPL-2.0
  por arquivo, qualquer caminho (continuar proprietário, abrir com uma licença
  permissiva ou abrir com uma copyleft) é compatível com elas.
- O motor fica GPL-3.0-only em qualquer caso. Como roda como programa separado e
  conversa por mensagens, a licença dele não passa para o app.
- Os modelos são baixados pelo usuário e não vêm no instalador; as licenças deles
  (Apache-2.0 e MIT) permitem uso comercial.
