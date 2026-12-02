# Arquitectura de Quark Notes

Volver al [README](../README.es.md)

## Arquitectura

![Arquitectura de Quark Notes](diagrams/arquitetura.png)

La arquitectura sigue una regla simple: **toda decisión sensible ocurre en el
dispositivo, en Rust**. La interfaz React solo dibuja; el núcleo decide.

| Pieza | Función |
|---|---|
| `apps/desktop` | Shell Tauri 2 con la interfaz React 19, Material Web y CodeMirror 6. |
| `qn-core` | Notas como documentos Loro (CRDT), bóveda, contactos, roles y la máquina de sincronización sin I/O. |
| `qn-crypto` | Jerarquía de claves: Argon2id, HKDF, XChaCha20-Poly1305, X25519 y Ed25519. |
| `qn-store` | Persistencia local en SQLCipher, con migraciones versionadas. |
| `qn-semantic` | Búsqueda por sentido: fragmentos, vectores del modelo local (candle), comparación y fusión con la búsqueda por palabras. |
| `qn-voice` | Voz local: remuestreo a 16 kHz, cortes en las pausas, Whisper con detección de voz, lectura de archivos de audio y limpieza de frases inventadas. |
| `qn-cite` | Referencias de la pestaña Científico: ficha en CSL-JSON, DOI, claves de cita y lectura y escritura de BibTeX, RIS y CSL-JSON. |
| `qn-canvas` | Pizarra infinita en Rust, compilada a WebAssembly. |
| `qn-sync-proto` / `qn-sync-client` | Formato de los mensajes y cliente WebSocket con reconexión. |
| `qn-sync-server` | Relay axum que ordena y reenvía blobs cifrados, sobre Postgres o pgrust. |
| `qn-engine-client` + `engine/` | El motor `qd-engine`, reescritura de Quarkdown en Rust, se ejecuta como **proceso separado** y se comunica por JSON en stdin/stdout. |

¿Por qué el motor va en un proceso aparte? Porque es GPLv3. Comunicarse solo mediante
un protocolo de mensajes (`engine/protocol/ipc.schema.json`) mantiene el motor
abierto y el resto de la app bajo la licencia del repositorio, del mismo modo que un
editor de texto puede llamar a `git` sin volverse GPL.

## Sincronización y uso compartido

![Sincronización](diagrams/sincronizacao.png)

![Uso compartido](diagrams/compartilhamento.png)

El **protocolo 2** se encarga de tres situaciones que suelen quedar para después:

- **Quitar a alguien de verdad.** Al dejar de compartir, la nota recibe una clave nueva (una nueva "época", firmada por el dueño) y solo quien se queda recibe esa clave. Quien salió conserva lo que ya había leído, pero no lee nada de lo que venga después.
- **Saber con quién hablas.** La primera vez que aparece un contacto, la app guarda su huella digital (TOFU). Puedes verificarla en persona, marcarla como verificada y ponerle un nombre al contacto.
- **Roles que valen en el servidor.** El lector no puede escribir, ni haciendo trampa en el cliente: el relay solo acepta escritura de quien tiene el rol de editor.

## Estructura del repositorio

| Carpeta | Qué es | Licencia |
|---|---|---|
| `apps/desktop` | App Tauri 2 + React 19 + Material Web + CodeMirror 6 | propietaria |
| `crates/` | Núcleo en Rust: criptografía, bóveda SQLCipher, CRDT (Loro), protocolo y servidor de sync, cliente del motor, pizarra WASM | propietaria |
| `engine/` | Motor `qd-engine`, reescritura de Quarkdown en Rust | **GPL-3.0-only** |
| `docs/diagrams` | Diagramas en HTML, SVG y PNG | propietaria |
| `docs/screenshots` | Capturas de la app real | propietaria |
| `deploy/` | Imagen Docker del servidor, compose con Postgres y guía de Dokploy | propietaria |
| `scripts/` | Barrera de no regresión y scripts de build | propietaria |
