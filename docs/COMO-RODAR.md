# Como rodar o Quark Notes

Voltar ao [README](../README.md)

Este guia roda o app pelo código. Os instaladores de Windows, macOS e Linux existem, mas
ainda não foram publicados; veja [Publicar uma versão](PUBLICAR-VERSAO.md).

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

**Ambiente de teste na VPS:** o servidor de sincronização com Postgres, em contêiner, está em [deploy/README.md](../deploy/README.md).

**Cofres de demonstração** (os mesmos das capturas, senha `quark-demo-2026`):

```bash
QN_BIND=127.0.0.1:8787 cargo run -p qn-sync-server &
cargo run -p quark-notes-desktop --example demo_vault -- /tmp/qn-demo 2026-12-22  # o dia das tarefas, opcional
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
(perto de 2.700 em dezembro de 2026), confere o catálogo do motor contra o frontend,
compila o quadro em WASM e roda typecheck, lint e os testes do frontend (perto de 1.350).
Por fim, confere a qualidade do código, as licenças das dependências e os scripts de
publicação. A CI roda o mesmo portão e testa o servidor contra Postgres e pgrust.
