# Como contribuir com o Quark Notes

Obrigado pelo interesse! Este guia explica como propor uma mudança sem quebrar
as duas promessas do projeto: **o servidor nunca lê suas notas** e **nada entra
na `main` sem passar pelo portão**.

> [!IMPORTANT]
> O código do Quark Notes é **proprietário** (veja [`LICENSE`](LICENSE)); só a
> pasta `engine/` é GPL-3.0-only. Antes de investir tempo num pull request
> grande, abra uma issue e combine a ideia com o mantenedor.

## Sumário

- [Antes de começar](#antes-de-começar)
- [Ambiente de desenvolvimento](#ambiente-de-desenvolvimento)
- [IA local em modo de desenvolvimento](#ia-local-em-modo-de-desenvolvimento)
- [O portão de não regressão](#o-portão-de-não-regressão)
- [Fluxo de um pull request](#fluxo-de-um-pull-request)
- [Convenções](#convenções)
- [Regras de segurança que não se negociam](#regras-de-segurança-que-não-se-negociam)

## Antes de começar

- **Bug?** Abra uma issue com o modelo *Relatar um bug*.
- **Ideia nova?** Use o modelo *Sugerir uma funcionalidade*.
- **Falha de segurança?** Não abra issue pública. Siga o [`SECURITY.md`](SECURITY.md).
- **Dúvida de uso?** Veja o [`SUPPORT.md`](SUPPORT.md).

## Ambiente de desenvolvimento

Os pré-requisitos e os comandos estão em [Como rodar](docs/COMO-RODAR.md). Em
resumo: Rust estável com o alvo `wasm32-unknown-unknown`, Node 22+ com pnpm e as
bibliotecas do WebKitGTK no Linux.

Para ligar os ganchos de segurança locais (segredos no commit; código e
dependências no push):

```bash
./scripts/seguranca/ativar.sh
```

## IA local em modo de desenvolvimento

O app tem três modelos locais, cada um num crate: a busca semântica
(`qn-semantic`, multilingual-e5-small), a voz (`qn-voice`, Whisper) e o
**Pergunte às notas** com tradução, assistente e quadro (`qn-ask`, Gemma 4 ou Qwen3 pelo
llama-server). Nenhum vem no repositório nem no instalador: o app baixa cada um
de um commit fixado e confere o SHA-256 antes de usar. As licenças estão em
[`docs/LICENCAS.md`](docs/LICENCAS.md).

**1. O llama-server.** O **Pergunte às notas** conversa com o llama-server
(llama.cpp, MIT) rodando como processo separado. Compile-o uma vez; precisa de
CMake e Ninja:

```bash
./scripts/stage-llama.sh            # só processador (Metal no macOS)
./scripts/stage-llama.sh vulkan     # placa de vídeo com o SDK do Vulkan
./scripts/stage-llama.sh cuda       # placa NVIDIA com o CUDA Toolkit
```

O binário fica em `apps/desktop/src-tauri/binaries/`, onde o app em modo de
desenvolvimento o encontra sozinho. Para usar outro, aponte
`QN_LLAMA_SERVER=/caminho/llama-server`.

**2. Os modelos.** Rode o app com um cofre de teste e baixe o modelo pela tela
**Pergunte às notas → Modelos** (ou **Busca por sentido** e **Voz**, para os
outros dois). Com `QUARK_NOTES_DIR=/tmp/qn-demo/ana`, os modelos vão para
`/tmp/qn-demo/modelos/` (`llm/`, `whisper/` e uma pasta para o modelo da
busca), fora do cofre, e servem a todos os cofres de teste dessa pasta:

```bash
cargo run -p quark-notes-desktop --example demo_vault -- /tmp/qn-demo
QUARK_NOTES_DIR=/tmp/qn-demo/ana pnpm --filter @quark/desktop tauri dev
```

Para não baixar de novo, dá para copiar o arquivo à mão para essas pastas. Ao
abrir, o app só confere o nome e o tamanho; por isso, confira antes o SHA-256
(`sha256sum arquivo`) contra o valor fixado no `model.rs` do crate.

**3. Os testes.** O `./scripts/check.sh` não baixa modelo nenhum: os testes usam
servidores e modelos de mentira, então rodam em qualquer máquina e sem rede. Os
testes com o modelo de verdade ficam atrás de um recurso e de variáveis de
ambiente, e são os mesmos que a CI roda nos jobs `modelo`, `voz` e `perguntas`:

| O que testa | Variáveis | Comando |
|---|---|---|
| Busca semântica | `QN_MODELO_DIR` (pasta com `config.json`, `tokenizer.json` e `model.safetensors`) | `cargo test --release -p qn-semantic --features modelo --test modelo_real -- --ignored` |
| Transcrição | `QN_VOZ_DIR` (pasta com `ggml-small-q5_1.bin`, `ggml-silero-v5.1.2.bin` e `jfk.wav`) | `cargo test --release -p qn-voice --features whisper,arquivos --test whisper_real -- --ignored --test-threads=1` |
| Servidor e streaming | `QN_LLAMA_SERVER`, `QN_ASK_MODEL` (um `.gguf`) | `cargo test --release -p qn-ask --features llm --test servidor` |
| Tradução | as duas acima e `QN_AVALIACAO=1` | `cargo test --release -p qn-ask --features llm --test traducao` |
| As 50 perguntas | as duas acima e `QN_AVALIACAO=1` | `cargo test --release -p qn-ask --features llm --test avaliacao -- --test-threads=1` |

A avaliação das 50 perguntas sobre 25 notas passa com 80% de acertos; o
resultado sai no terminal com `-- --nocapture`. Para provar que nada precisou da
rede, rode-a como a CI, num namespace só com loopback e `QN_SEM_REDE=1` (veja o
job `perguntas` em [`.github/workflows/ci.yml`](.github/workflows/ci.yml)).

**4. A nuvem.** A opção de nuvem (Anthropic, com a chave da própria pessoa)
nunca é exercitada contra o serviço de verdade nos testes: eles falam com um
servidor falso em `127.0.0.1`. Não coloque chave de API em arquivo, variável de
CI ou teste; no app, a chave só entra pela tela e fica cifrada no cofre.

## O portão de não regressão

Nenhuma feature nova começa com o portão vermelho. Rode antes de abrir o PR:

```bash
./scripts/check.sh
```

Ele roda formatação, clippy com `-D warnings`, os testes dos dois workspaces
Rust, o catálogo do motor contra o frontend, o quadro em WebAssembly, o
typecheck, o lint e os testes do frontend e, por fim, a política de licenças
(`scripts/licencas.py --check`). A CI roda o mesmo portão.

Uma dependência nova muda `docs/LICENCAS.md`: rode `./scripts/licencas.py` e
inclua o arquivo no PR. Um modelo novo precisa da licença revisada na tabela
`MODELS` desse script.

## Fluxo de um pull request

1. Crie um branch a partir da `main` com um nome descritivo, por exemplo
   `fix/girar-frase` ou `feat/busca-semantica`.
2. Faça a mudança com testes. Bug corrigido ganha um teste que falhava antes.
3. **Atualize o CHANGELOG.** Toda mudança de comportamento ganha uma entrada no
   [`CHANGELOG.md`](CHANGELOG.md), com a versão no título: primeiro a seção "Em
   linguagem simples", uma linha por correção, sem jargão; depois as seções
   técnicas (Adicionado, Mudado, Corrigido). O README é a vitrine do projeto:
   mude-o só quando uma funcionalidade nova merecer aparecer lá, e leve a
   mudança às três traduções. A seção "Em linguagem simples" também vai para
   `CHANGELOG.en.md`, `CHANGELOG.es.md` e `CHANGELOG.zh-CN.md`.
4. Rode `./scripts/check.sh` até ficar verde.
5. Abra o PR preenchendo o modelo. A CI (portão, Postgres, pgrust, TruffleHog,
   Semgrep e Trivy) precisa ficar verde.
6. Responda aos comentários da revisão no próprio fio e marque como resolvido o
   que foi corrigido.

## Convenções

| O quê | Convenção |
|---|---|
| Idioma | Documentação, README e mensagens ao usuário em **português**; identificadores e comentários de código em inglês. |
| Commits | [Conventional Commits](https://www.conventionalcommits.org/pt-br/): `feat:`, `fix:`, `docs:`, `test:`, `refactor:`, `chore:`. Assunto curto, no imperativo ou descritivo, em português. |
| Rust | `cargo fmt` e `cargo clippy -- -D warnings` sem avisos. Sem `unwrap()` em caminho de produção que lide com entrada externa. |
| Frontend | TypeScript estrito, componentes Material Web embrulhados em `apps/desktop/src/ui`, testes com Vitest e Testing Library. |
| Versões | A entrada do CHANGELOG usa `vX.Y.Z`; o que muda no formato do cofre ou do protocolo exige versão nova e migração. |

## Regras de segurança que não se negociam

- **Conhecimento zero.** Nada em claro sai do aparelho: nem nota, nem título,
  nem nome de pasta. O servidor só guarda e repassa blobs cifrados.
- **Nada de segredo no repositório.** O TruffleHog barra o commit e varre o
  histórico inteiro na CI.
- **Teste nunca é desligado** para a CI passar. Se um teste quebrou, a causa é
  encontrada e corrigida.
- **Criptografia não é reinventada.** Primitivas vêm de crates auditados
  (`chacha20poly1305`, `argon2`, `x25519-dalek`, `ed25519-dalek`).
- **Testes de penetração só rodam localmente** (`scripts/seguranca/penetracao.sh`),
  nunca contra um servidor em produção.

Ao participar, você concorda em seguir o [Código de Conduta](CODE_OF_CONDUCT.md).
