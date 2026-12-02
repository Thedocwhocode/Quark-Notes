# Arquitetura do Quark Notes

Voltar ao [README](../README.md)

## Arquitetura

![Arquitetura do Quark Notes](diagrams/arquitetura.png)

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

## Sincronização e compartilhamento

![Sincronização](diagrams/sincronizacao.png)

![Compartilhamento](diagrams/compartilhamento.png)

O **protocolo 2** cuida de três situações que costumam ficar para depois:

- **Remover alguém de verdade.** Ao descompartilhar, a nota ganha uma chave nova (uma nova "época", assinada pelo dono) e só quem fica recebe essa chave. Quem saiu continua com o que já tinha lido, mas não lê nada do que vier depois.
- **Saber com quem você fala.** Na primeira vez que um contato aparece, o app guarda a impressão digital dele (TOFU). Você pode conferir pessoalmente, marcar como verificado e dar um nome ao contato.
- **Papéis que valem no servidor.** O leitor não consegue escrever, nem trapaceando no cliente: o relay só aceita escrita de quem tem o papel de editor.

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
