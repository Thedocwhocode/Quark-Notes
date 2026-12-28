# Cómo ejecutar Quark Notes

Volver al [README](../README.es.md)

Esta guía ejecuta la app desde el código, para quien va a trabajar en ella. Para solo usarla,
descarga el instalador de tu computadora en [Descarga e instala](../README.es.md#descarga-e-instala).

**Requisitos previos:** Rust estable (con el target `wasm32-unknown-unknown` y el
`wasm-bindgen-cli` de la misma versión del crate), Node 22+ con pnpm, y las bibliotecas
de WebKitGTK para Tauri en Linux.

```bash
pnpm install
./scripts/stage-engine.sh debug      # compila el motor y lo coloca como sidecar
./scripts/build-canvas.sh release    # compila la pizarra para WebAssembly
pnpm --filter @quark/desktop tauri dev
```

**Pregunta a tus notas** necesita llama-server junto a la app. Se compila desde el código fuente de llama.cpp en un commit fijado (necesita CMake y Ninja); el instalador completo lo incluye con la configuración adicional:

```bash
./scripts/stage-llama.sh             # solo procesador (Metal en macOS)
pnpm --filter @quark/desktop tauri build --config src-tauri/tauri.completo.conf.json
```

**Servidor de sincronización** (opcional, en memoria para pruebas locales):

```bash
QN_BIND=127.0.0.1:8787 cargo run -p qn-sync-server
```

**Entorno de prueba en un VPS:** el servidor de sincronización con Postgres, en contenedor, está en [deploy/README.md](../deploy/README.md) (en portugués).

**Bóvedas de demostración** (las mismas de las capturas, contraseña `quark-demo-2026`):

```bash
QN_BIND=127.0.0.1:8787 cargo run -p qn-sync-server &
cargo run -p quark-notes-desktop --example demo_vault -- /tmp/qn-demo 2026-12-22  # el día de las tareas, opcional
QUARK_NOTES_DIR=/tmp/qn-demo/ana pnpm --filter @quark/desktop tauri dev
```

El ejemplo crea cuatro bóvedas: `ana` (la de las capturas), `ana-laptop` (un segundo
dispositivo de Ana), `bia` (con una invitación todavía sin respuesta) y `caio` (que aceptó
la invitación como editor).

**Barrera de no regresión**, obligatoria antes de empezar cualquier funcionalidad nueva:

```bash
./scripts/check.sh
```

Ejecuta formato, clippy con `-D warnings` y las pruebas de los dos workspaces Rust
(cerca de 2.700 en diciembre de 2026), verifica el catálogo del motor contra el frontend,
compila la pizarra en WASM y ejecuta typecheck, lint y las pruebas del frontend (cerca de
1.350). Por último, comprueba la calidad del código, las licencias de las dependencias y los
scripts de publicación. La CI ejecuta la misma barrera y prueba el servidor contra Postgres y
pgrust.
