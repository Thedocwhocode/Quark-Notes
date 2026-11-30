# Quark Notes

Editor de notas rico, offline-first e de conhecimento zero (zero knowledge),
com documentos tipográficos no estilo Quarkdown, canvas infinito e colaboração
em tempo real.

## Estrutura

| Pasta | O que é | Licença |
|---|---|---|
| `apps/desktop` | App Tauri 2 + React 19 + Material UI + CodeMirror 6 | proprietária |
| `crates/` | Núcleo em Rust: criptografia, cofre SQLCipher, CRDT (Loro), protocolo de sync, cliente do motor, canvas WASM | proprietária |
| `server/` | Relay de sync (axum + pgrust/Postgres), só vê blobs cifrados | proprietária |
| `engine/` | Motor `.qd` (reescrita em Rust inspirada no Quarkdown) | **GPL-3.0-only** |

O app conversa com o motor apenas como **processo separado**, por JSON em
stdin/stdout (`engine/protocol/ipc.schema.json`). Nenhum código é compartilhado
entre `engine/` e o resto do repositório.

## Portão de não regressão

Antes de começar qualquer feature nova:

```bash
./scripts/check.sh
```

Ele roda os testes dos dois workspaces Rust, o lint de tipos e os testes do front.
