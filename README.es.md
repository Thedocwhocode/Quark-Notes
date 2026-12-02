<div align="center">

# Quark Notes

**[Português](README.md) · [English](README.en.md) · Español · [简体中文](README.zh-CN.md)**

_Traducido del README en portugués en la versión v0.3.0. Si difieren, la versión en portugués es la referencia._

**Notas tipográficas, pizarra infinita y colaboración, con conocimiento cero.**

Escribe en Quarkdown con vista previa en vivo, dibuja en una pizarra infinita y comparte
con quien quieras, sin que el servidor pueda leer una sola línea.

[![ci](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/ci.yml)
[![seguridad](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/seguranca.yml/badge.svg?branch=main)](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/seguranca.yml)
[![versión](https://img.shields.io/badge/versi%C3%B3n-v0.3.0-3949ab?style=flat-square)](#errores-y-ajustes-de-las-versiones)
[![licencia](https://img.shields.io/badge/licencia-propietaria-555555?style=flat-square)](#licencias)
[![motor](https://img.shields.io/badge/motor-GPL--3.0-2e7d32?style=flat-square)](engine/LICENSE)
[![conocimiento cero](https://img.shields.io/badge/conocimiento-cero-c62828?style=flat-square&logo=letsencrypt&logoColor=white)](#modelo-de-seguridad)

[![Rust](https://img.shields.io/badge/Rust-000000?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Tauri 2](https://img.shields.io/badge/Tauri-2-24c8db?style=flat-square&logo=tauri&logoColor=white)](https://tauri.app)
[![React 19](https://img.shields.io/badge/React-19-087ea4?style=flat-square&logo=react&logoColor=white)](https://react.dev)
[![Material Web](https://img.shields.io/badge/Material_Web-6750a4?style=flat-square&logo=materialdesign&logoColor=white)](https://material-web.dev)
[![CodeMirror 6](https://img.shields.io/badge/CodeMirror-6-d30707?style=flat-square)](https://codemirror.net)
[![Loro CRDT](https://img.shields.io/badge/Loro-CRDT-ff7a00?style=flat-square)](https://loro.dev)
[![SQLCipher](https://img.shields.io/badge/SQLCipher-003b57?style=flat-square&logo=sqlite&logoColor=white)](https://www.zetetic.net/sqlcipher/)
[![WebAssembly](https://img.shields.io/badge/WebAssembly-654ff0?style=flat-square&logo=webassembly&logoColor=white)](https://webassembly.org)

**[Funcionalidades](#funcionalidades) · [Cómo ejecutarlo](#cómo-ejecutarlo) · [Seguridad](#modelo-de-seguridad) · [Changelog](CHANGELOG.md) (en portugués) · [Contribuir](CONTRIBUTING.md) (en portugués)**

![Editor con vista previa en vivo](docs/screenshots/02-editor-e-previa.png)

</div>

---

## Índice

- [Por qué existe Quark Notes](#por-qué-existe-quark-notes)
- [La app en funcionamiento](#la-app-en-funcionamiento)
- [Funcionalidades](#funcionalidades)
- [Arquitectura](#arquitectura)
- [Modelo de seguridad](#modelo-de-seguridad)
- [Sincronización y uso compartido](#sincronización-y-uso-compartido)
- [Qué cambió en la v0.2](#qué-cambió-en-la-v02)
- [Errores y ajustes de las versiones](#errores-y-ajustes-de-las-versiones)
- [Quark Notes vs. otras apps](#quark-notes-vs-otras-apps)
- [Próximos pasos](#próximos-pasos)
- [Cómo ejecutarlo](#cómo-ejecutarlo)
- [Verificación de seguridad](#verificación-de-seguridad)
- [Estructura del repositorio](#estructura-del-repositorio)
- [Contribuir, seguridad y soporte](#contribuir-seguridad-y-soporte)
- [Licencias](#licencias)

---

## Por qué existe Quark Notes

Las apps de notas suelen obligarte a elegir dos de tres: **escritura bonita**
(Notion, Bear), **privacidad de verdad** (Standard Notes, Notesnook) y
**funcionar sin internet** (Obsidian, Logseq). Quark Notes intenta quedarse con los tres.

Piensa en un cuaderno con candado que llevas a todas partes. El cuaderno es tuyo y
funciona sin señal. Cuando quieres que otra persona lea una página, le entregas
una copia de la llave de esa página, y el cartero que lleva el cuaderno de un
lado a otro nunca ve lo que está escrito. Eso es lo que hace la app:

- **Offline primero.** Todo vive en una bóveda cifrada en tu dispositivo. La nube es opcional.
- **Conocimiento cero.** El servidor solo guarda y reenvía blobs cifrados; nunca tiene una clave.
- **Documento, no solo texto.** Quarkdown te da variables, cajas, columnas, bucles, tablas y fórmulas, con vista previa tipográfica en vivo.
- **Pizarra infinita.** Una pizarra blanca en Rust compilada a WebAssembly, sincronizada por el mismo CRDT que las notas.

## La app en funcionamiento

Todas las imágenes de abajo son capturas de la app real, ejecutándose con bóvedas de
demostración generadas por [`demo_vault.rs`](apps/desktop/src-tauri/examples/demo_vault.rs)
y sincronizadas por un servidor local.

| | |
|:---:|:---:|
| ![Desbloqueo de la bóveda](docs/screenshots/01-desbloqueio.png) | ![Vista previa tipográfica](docs/screenshots/03-previa.png) |
| **Desbloqueo.** La contraseña deriva la clave de la bóveda con Argon2id; nada queda en claro en el disco. El ojo muestra la contraseña escrita. | **Vista previa.** El motor Quarkdown renderiza cajas, columnas, tabla, fórmula y bucle. |
| ![Pizarra infinita](docs/screenshots/04-quadro-branco.png) | ![Compartir una nota](docs/screenshots/05-compartilhar.png) |
| **Pizarra infinita.** Formas, flechas y texto, con deshacer y rehacer. | **Compartir.** Cada persona recibe un rol (lector o editor) y un nombre que solo tú ves. |
| ![Sincronización](docs/screenshots/06-sincronizacao.png) | ![Contactos verificados](docs/screenshots/07-contatos.png) |
| **Sincronización.** La activas y desactivas cuando quieras; el código para compartir identifica tu cuenta. | **Contactos.** Huellas digitales verificadas en persona (confianza en el primer uso, TOFU). |
| ![Dispositivos vinculados](docs/screenshots/08-aparelhos.png) | ![Invitación recibida](docs/screenshots/09-convite.png) |
| **Dispositivos.** Lista de los dispositivos de la cuenta, con revocación de un dispositivo perdido. | **Invitación.** Quien la recibe ve de quién vino y si esa persona ya es un contacto conocido. |

![Nota en modo de solo lectura](docs/screenshots/10-somente-leitura.png)

**Solo lectura.** Para quien recibió el rol de lector, la barra de formato
queda bloqueada y el botón de compartir desaparece. El bloqueo no es solo visual: el núcleo
rechaza la edición y el servidor rechaza la escritura.

| | |
|:---:|:---:|
| ![Elección del idioma en la entrada](docs/screenshots/15-escolher-idioma.png) | ![La app en chino simplificado](docs/screenshots/16-app-em-chines.png) |
| **Cuatro idiomas.** El botón de idioma, en la entrada y en la barra lateral, cambia la interfaz entre portugués, inglés, español y chino simplificado, sin reiniciar. | **La app en chino.** La interfaz cambia de idioma; las notas siguen como las escribiste. |

![Ventana de traducir nota](docs/screenshots/17-traduzir-nota.png)

**Traducir nota.** El modelo de tu propio ordenador escribe una nota nueva en el
idioma elegido, en la misma carpeta, y la original queda como está. Antes del
primer uso, el aviso recuerda elegir y descargar el modelo en Pregunta a tus notas.

| | |
|:---:|:---:|
| ![Pegar un diagrama de flujo en Mermaid](docs/screenshots/18-colar-mermaid.png) | ![El diagrama en la pizarra, debajo de lo que ya había](docs/screenshots/19-diagrama-no-quadro.png) |
| **Diagrama en la pizarra.** Pega un diagrama de flujo en Mermaid, o pide uno a partir de una nota, y se convierte en formas que editas como las demás. | **El resultado.** El diagrama entra debajo de lo que ya estaba dibujado, con la vuelta de "ajustar" rodeando las cajas y cada etiqueta al lado de su flecha. |
| ![Organizar la pizarra con palabras](docs/screenshots/20-organizar-quadro.png) | ![Asistente de texto en la nota](docs/screenshots/21-assistente.png) |
| **Organizar.** Di con tus palabras qué conectar, alinear o añadir; todo entra de una vez, y Ctrl+Z lo deshace. | **Asistente.** Resumir, lista de tareas o escribir un fragmento: el borrador solo entra donde elijas. |
| ![Biblioteca de artículos de una carpeta](docs/screenshots/22-biblioteca.png) | ![Ficha del artículo abierta junto al texto](docs/screenshots/23-ficha-do-artigo.png) |
| **Biblioteca.** Los artículos de la carpeta en una tabla, con filtro por texto, tipo de estudio y año, y el PDF marcado en cada fila. | **Ficha del artículo.** Título, autores, revista, año, DOI y tipo de estudio, rellenados desde el PDF o desde internet, con tu permiso. |
| ![Galería de portadas de la nota](docs/screenshots/24-galeria-de-capas.png) | ![Editor de plantilla de portada con vista previa](docs/screenshots/25-editor-de-modelo.png) |
| **Portadas.** Cada plantilla ya aparece dibujada con los datos de la propia nota; la portada elegida pasa a la miniatura de la lista. | **Tu plantilla.** Escribe la portada en Quarkdown y mira la vista previa en vivo, con los datos de esta nota. |

## Funcionalidades

![Mapa de funcionalidades](docs/diagrams/funcionalidades.png)

| Área | Lo que ya funciona |
|---|---|
| **Escritura** | Quarkdown con vista previa en vivo, editor con botones (sin memorizar sintaxis), catálogo de 88 funciones del motor, carpetas, notas fijadas, búsqueda, papelera y resumen limpio de cada nota en la lista. |
| **Pizarra infinita** | Formas, flechas y texto en Rust/WASM; deshacer y rehacer que respetan los cambios que llegan de otros dispositivos; diagramas que se vuelven formas editables, esbozados de una nota por el modelo local o pegados en Mermaid; y una petición en palabras que el modelo local convierte en acciones (unir, alinear, espaciar, añadir formas) que la pizarra comprueba antes de aplicarlas. |
| **IA local** | Opcional y toda en esta computadora: preguntas a tus notas respondidas con citas que abren la nota de origen, traducción de notas que conserva el formato y el Asistente del editor, que resume la nota, lista las tareas y escribe fragmentos a pedido (llama.cpp con Qwen3), y dictado y transcripción de audio con Whisper. Los modelos se descargan una vez y se comprueban por SHA-256. |
| **Seguridad** | Bóveda SQLCipher, jerarquía de claves con Argon2id y HKDF, frase de recuperación BIP39, contraseñas borradas de la memoria (`zeroize`). |
| **Sincronización** | Opcional, por WebSocket, con dispositivos vinculados mediante frase, lista y revocación de dispositivos y poda del historial. |
| **Uso compartido** | Por nota, con roles (lector y editor), contactos con nombre y verificación de huella digital, cambio de clave al quitar a alguien. |

## Arquitectura

![Arquitectura de Quark Notes](docs/diagrams/arquitetura.png)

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

## Modelo de seguridad

![Jerarquía de claves](docs/diagrams/chaves.png)

La analogía es la de un edificio con un llavero maestro:

1. **La contraseña** abre el llavero, vía Argon2id. Nunca sale del dispositivo y se borra de la memoria justo después de usarse.
2. **La clave maestra** queda en el llavero y deriva, con HKDF, las claves de cada función (bóveda local, identidad, sincronización).
3. **Cada nota** tiene su propia clave. Compartir una nota es entregar una copia de esa clave, sellada para la clave pública X25519 de la otra persona.
4. **Cada dispositivo** tiene una identidad Ed25519 que firma la autenticación de cada conexión; el servidor verifica la firma sin poder leer el contenido.

Lo que ve el servidor: identificadores aleatorios, tamaños y horarios. Lo que
nunca ve: títulos, textos, dibujos, nombres de contactos ni claves.

**Las puertas de la bóveda** siguen el mismo patrón de acceso de MedGap y de Vaga Zero
(OWASP ASVS), adaptado a una app sin cuentas por correo electrónico:

- **Contraseña nueva** necesita 12 caracteres y no ser adivinable (zxcvbn, offline,
  puntuación 3 de 4). El medidor de la pantalla y la regla que rechaza la contraseña son el mismo código Rust.
- **Errores seguidos** en la contraseña o en las 24 palabras: 5 intentos libres, después una espera
  que se duplica (de 30 s a 15 min) y sobrevive a reiniciar la app.
- **Cambiar la contraseña** pide la actual antes.
- **En el servidor**, que no recibe ninguna contraseña, hay límites por dirección para conexiones,
  inicios de sesión con firma falsa, cuentas nuevas y búsquedas de vínculo. Detrás de un proxy,
  `QN_CLIENT_IP_HEADER` indica de qué encabezado leer la dirección real.

| | |
|:---:|:---:|
| ![Contraseña débil rechazada](docs/screenshots/11-senha-fraca.png) | ![Contraseña buena aceptada](docs/screenshots/12-senha-boa.png) |
| **Contraseña débil.** El medidor se pone rojo y la pantalla explica por qué; el botón no se habilita. | **Contraseña buena.** Una frase de palabras al azar pasa, y el botón se habilita. |
| ![Cambiar la contraseña](docs/screenshots/13-trocar-senha.png) | ![Espera después de errores](docs/screenshots/14-espera-apos-erros.png) |
| **Cambiar la contraseña.** Pide la contraseña actual; las 24 palabras siguen siendo las mismas. | **Errores seguidos.** Después de cinco, la bóveda pide una espera antes del siguiente intento. |

## Sincronización y uso compartido

![Sincronización](docs/diagrams/sincronizacao.png)

![Uso compartido](docs/diagrams/compartilhamento.png)

El **protocolo 2** se encarga de tres situaciones que suelen quedar para después:

- **Quitar a alguien de verdad.** Al dejar de compartir, la nota recibe una clave nueva (una nueva "época", firmada por el dueño) y solo quien se queda recibe esa clave. Quien salió conserva lo que ya había leído, pero no lee nada de lo que venga después.
- **Saber con quién hablas.** La primera vez que aparece un contacto, la app guarda su huella digital (TOFU). Puedes verificarla en persona, marcarla como verificada y ponerle un nombre al contacto.
- **Roles que valen en el servidor.** El lector no puede escribir, ni haciendo trampa en el cliente: el relay solo acepta escritura de quien tiene el rol de editor.

## Qué cambió en la v0.2

La v0.1 dejó una lista honesta de puntos "para después". Esta versión resuelve
casi todos:

| Punto de la v0.1 | Cómo quedó en la v0.2 |
|---|---|
| Quien era quitado de una nota seguía leyendo lo que venía después | Cambio de clave al dejar de compartir, con épocas firmadas por el dueño |
| Los contactos eran solo un código hexadecimal | Huella digital, verificación TOFU y **nombre elegido por ti** |
| Una invitación antigua podía volver a presentarse | Las invitaciones ya vistas quedan registradas (anti-replay) y el encabezado tiene generación anti-rollback |
| Todo uso compartido daba poder de edición | Roles de lector y editor, validados en el núcleo y en el servidor |
| El historial del CRDT solo crecía | Compactación del historial en el servidor, a partir de una base |
| Un dispositivo perdido seguía teniendo acceso | Lista de dispositivos y revocación firmada por la identidad de la cuenta |
| El servidor solo se probaba contra Postgres | La CI también prueba contra pgrust |
| Las contraseñas quedaban en la memoria | `zeroize` en contraseñas y claves derivadas |
| Deshacer en la pizarra fallaba tras un cambio remoto | Pila de deshacer que respeta los cambios de otros dispositivos |
| El botón de compartir desaparecía en ventanas estrechas | Botón fijo a la derecha de la barra y en la esquina de la pizarra; la barra se desplaza por dentro |
| La lista de notas mostraba marcado crudo (`.box`, líneas de tabla) | Resumen en texto limpio, sin código, fórmulas ni llamadas de bloque |
| El editor coloreaba como código los cuerpos de llamadas con sangría | Regla de bloque con sangría eliminada, como en el motor |
| La invitación seguía abierta después de responderla | El cuadro de invitaciones se cierra solo cuando no queda ninguna |

Quedaron para una próxima versión, a propósito:

- **OPAQUE.** No aplica aquí: el inicio de sesión entre dispositivos ya usa identidades Ed25519 y ninguna contraseña llega al servidor.
- **LISTEN/NOTIFY en el relay.** Solo hace falta con varios procesos de servidor; hoy basta un hub en memoria.
- **Rotación de la clave maestra.** Exige volver a cifrar toda la bóveda; entra junto con el cambio de contraseña.
- **Adjuntos cifrados.** Imágenes y PDF dentro de las notas, con clave por archivo.
- **Nombres de dispositivos.** Hoy la lista muestra el identificador; un nombre legible ("laptop del trabajo") es el siguiente paso natural.

## Errores y ajustes de las versiones

Un registro breve de lo que se corrigió o ajustó después de cada versión, para
quien necesita saber qué cambió sin leer los pull requests. Cada corrección tiene una
prueba que falla sin ella.

### v0.9.16: capturas de la fase 9

**Ajustes**

- Cuatro capturas nuevas en "La app en funcionamiento", hechas en la app real con la bóveda de demostración: la biblioteca de una carpeta, la ficha del artículo, la galería de portadas y el editor de plantilla. Cierran la fase 9 del plan. La bóveda de demostración ganó una carpeta Cardiología con seis artículos inventados, uno de cada tipo de estudio, dos con PDF, además de iconos y colores en las carpetas y una portada de color en la nota de clase.
- En la biblioteca, la columna del título ahora ocupa el espacio que sobra, y las demás columnas una fracción del ancho. Antes, en una ventana estrecha, el título quedaba apretado en pocas letras por línea. La tabla tiene un ancho mínimo y se desplaza de lado cuando la ventana es más estrecha.
- El filtro "Tipo de estudio" de la biblioteca quedó de la misma altura que los campos de al lado, con el nombre arriba, como los demás.
- En la galería de portadas, la plantilla elegida se marca con el color de selección de la app, el mismo de la nota abierta en la lista. Antes era un azul que no combinaba con el tema.

**Corregido (revisión local antes del PR)**

- Las plantillas "Científica con franja" y "Nota de color" cortaban un título largo: en la primera, la franja de color tenía altura fija y el título salía por debajo; en la segunda, el espacio sobre el título empujaba su final fuera de la página. Ahora la franja crece con el título, y el espacio sobre él es menor.
- Al pasar de un artículo a otro, la ficha del artículo se repetía: con cada cambio aparecía una fila "Ficha del artículo" más encima del texto. El error venía de la v0.9.7 y solo aparecía después de abrir varias notas seguidas.

### v0.9.15: portadas de nota en Quarkdown (fase 9, punto 6, primera parte)

**Ajustes**

- Cada nota puede tener una portada, dibujada por el motor de Quarkdown con sus propios datos. Un artículo importado ya recibe la portada científica (título, autores, revista, año, tipo de estudio y el color de la carpeta); una nota común no tiene portada hasta que eliges una.
- La lista de notas muestra la miniatura de la portada junto a cada nota. Solo la nota que cambió vuelve a dibujar su portada.
- El botón "Portada", en la barra de la nota, abre la galería: Predeterminada, Sin portada y cada plantilla ya dibujada con los datos de la propia nota. La app trae cuatro plantillas (científica, científica con franja, nota y nota de color).
- Puedes escribir tu propia plantilla en Quarkdown, con vista previa en vivo y los problemas mostrados por línea y columna. Los campos de la nota entran con `.read {titulo}`, `.read {autores}` y los demás que lista el editor. Las plantillas y la elección de cada nota quedan en la bóveda cifrada y llegan a tus otros dispositivos.
- Los datos de la nota entran como texto plano: un título con comandos o HTML se ve tal cual y nunca se ejecuta. La miniatura tampoco carga nada de fuera de la app, ni siquiera una imagen de una dirección que traiga una plantilla.
- Todavía no: la portada como primera página del PDF exportado (llega con la exportación de la fase 11), la imagen en la portada de nota común y el icono de la carpeta en la portada científica.
- Correcciones de la revisión, antes de abrir el PR: la plantilla científica no se dibujaba (la franja de color de arriba no tenía contenido y el motor la rechazaba); la miniatura ahora quita las direcciones externas en lugar de depender solo del bloqueo de la ventana; y, en el editor, la línea y la columna de un problema salían mal mientras seguías escribiendo antes de la siguiente vista previa.

### v0.9.14: plan de las fases 15, 16 y 17, para maestría, doctorado y artículos

**Ajustes**

- El [plan de madurez](docs/PLANO-DE-MATURIDADE.md) ganó tres fases académicas, después de la fase 14. La fase 15 trae referencias y ABNT: citas en ABNT y en cualquier estilo CSL formateadas en el dispositivo, un verificador que señala una cita sin referencia y un campo que la norma exige, la lectura de la biblioteca del Zotero ya instalado, citar escribiendo el DOI o el PMID y el aviso de artículo retractado.
- La fase 16 cubre la lectura y la revisión de literatura: el resaltado en el PDF se vuelve nota con la cita y el enlace a la página, una matriz compara los estudios con el fragmento que sustenta cada celda, el cribado de revisión sistemática genera el diagrama PRISMA 2020, y los resaltados pueden volverse tarjetas de repaso espaciado.
- La fase 17 es la escritura: modo tesis ABNT con portada, portadilla, índice y listas, salida en PDF y DOCX, manuscrito en capítulos con metas de palabras y versiones, y comentarios y control de cambios del director, cifrados de extremo a extremo.
- El estilo ABNT disponible en CSL describe la norma de 2002, así que el plan prevé verificar cada tipo de referencia contra la NBR 6023:2018 y la NBR 10520:2023. Las bibliotecas nuevas (`hayagriva`, para las citas, PDF.js, para un lector de PDF dentro de la app, y `fsrs`, para el repaso espaciado) solo entran con aprobación.
- La sección "Próximos pasos" ahora cuenta dieciocho fases, de la 0 a la 17, en lugar de catorce.
- Corrección de la revisión de CodeRabbit en el PR #46: la tabla del inicio del plan ahora dice que la fase 16 depende de la fase 14 para abrir en el lector PDF de otras personas.
- Solo documentación: ningún código de la app cambió en esta versión.

### v0.9.13: búsqueda dentro de los PDF (fase 9, punto 4, segunda parte)

**Ajustes**

- Con la búsqueda por significado activada, la app lee el texto de cada PDF adjunto una sola vez, en segundo plano y después de las notas, y guarda en la bóveda cifrada los fragmentos con la página de cada uno. La ventana de la búsqueda por significado muestra cuántos PDF ya se leyeron.
- La barra de búsqueda encuentra una nota por lo que dice su PDF, por palabra o por significado, e indica en qué página ("en el PDF, p. 2"); cuando la nota se encontró por la palabra, esta aparece resaltada en el fragmento.
- En la tabla de la biblioteca, el filtro de palabras también busca en el texto de los PDF. Un artículo encontrado así muestra el fragmento y la página debajo del título; uno encontrado solo por significado dice "por significado". Los filtros de tipo de estudio y de años siguen aplicándose.
- Un PDF en la papelera, o borrado, sale de la búsqueda al instante; vuelve cuando se restaura su nota. Un PDF hecho solo de imágenes de texto (escaneado) no tiene nada que leer, y un archivo dañado se omite.
- Límites: hasta 500 páginas y 300 fragmentos por PDF. La búsqueda por palabra dentro de los PDF también depende del modelo, porque el texto entra en el índice al leer el PDF.
- Correcciones de la revisión, antes de abrir el PR: el límite de la búsqueda cuenta artículos, no fragmentos, así que los PDF que repiten una palabra común ya no ocultan a los demás; el filtro de la biblioteca sigue siendo exacto, y lo que solo tiene el mismo significado aparece cuando ningún artículo tiene las palabras; "COVID-19", "IL-6" y otras palabras con puntuación ahora se encuentran, también en las notas; y los corchetes de citas y enlaces ya no aparecen como resaltado.
- Correcciones de la revisión de CodeRabbit en el PR #45: una palabra con guion ("follow-up") encuentra el PDF donde se partió entre dos líneas; una palabra escrita con el acento como signo aparte encuentra la palabra acentuada, también en las notas.

### v0.9.12: vista de biblioteca (fase 9, punto 4, primera parte)

**Ajustes**

- En la lista de notas, "Ver como biblioteca" muestra los artículos de la carpeta elegida, y de las carpetas dentro de ella, en una tabla en lugar del editor: título, autores, año, revista, tipo de estudio y PDF. También funciona para las notas sin carpeta y para todas las notas. La columna de la carpeta aparece solo cuando los artículos vienen de más de una carpeta; las notas sin carpeta cuentan como un grupo.
- Haz clic en el nombre de cualquier columna, incluidas la carpeta y los PDF, para ordenar por ella, y otra vez para invertir. Los filtros buscan palabras en el título, los autores, la revista y el DOI (sin importar los acentos), por tipo de estudio y por intervalo de años. Al hacer clic en el título se abre el artículo.
- La búsqueda por significado dentro de los PDF llega en la próxima versión.
- Correcciones de la revisión, antes de abrir el PR: un artículo de una subcarpeta ahora se abre desde la tabla; editar una nota que no está en la lista ya no la agrega a ella; y el error de una carpeta ya no queda en pantalla mientras otra carga.
- Correcciones de la revisión de Kody y CodeRabbit en el PR #44: una lectura que termina después de cerrar la tabla se ignora; un DOI inválido ya no cuenta en el filtro; el número de PDF se actualiza cuando un PDF llega por sincronización o se agrega; y abrir desde el asistente la nota ya seleccionada cierra la tabla.

### v0.9.11: resumen estructurado del artículo (fase 9, punto 3)

**Ajustes**

- Debajo de la ficha del artículo, "Resumir desde el PDF" hace que el modelo del asistente lea el comienzo del PDF (hasta cuatro páginas, unos 8 mil caracteres) y arme un resumen con el esquema que pide el tipo de estudio: PICOT para ensayos, PECO para estudios observacionales, PIRD para diagnóstico, SPIDER para cualitativos, PCC para revisiones de alcance, y objetivo, método, resultados y conclusión para el resto. Si la ficha aún no tiene el tipo de estudio, el modelo lo clasifica antes y lo anota en la ficha; también puedes elegir el esquema.
- Cada campo muestra la página y el fragmento de donde salió. La app comprueba el fragmento en las páginas y, a su alrededor, los números (por su valor: 31,5 no se vuelve 3,15), al menos la mitad de las palabras y que el campo diga "no" donde el artículo lo dice; lo que no coincide queda como "no se encontró", nunca inventado.
- Cualquier campo se puede corregir, con saltos de línea. Una nueva lectura con el mismo esquema mantiene lo que corregiste, incluso una corrección hecha en otro dispositivo antes de sincronizar; cambiar de esquema empieza de cero, y la app pregunta antes de descartar tus correcciones.
- Correcciones de la revisión, antes de abrir el PR: un número con la coma en el lugar equivocado (3,15 en vez de 31,5) o un campo que dice lo contrario del artículo ya no pasan; resumir de nuevo sin elegir el esquema ya no cambia de esquema ni borra correcciones; una corrección hecha en otro dispositivo no se pierde; y una sincronización durante la lectura ya no descarta el resumen que llegó.

### v0.9.10: plan de la fase 14, defensa de los archivos subidos a la nube

**Ajustes**

- El [plan de madurez](docs/PLANO-DE-MATURIDADE.md) ganó la fase 14, para una versión en la nube: un archivo subido no puede tomar el control del servidor, alcanzar la base de datos, los secretos o la red interna, modificar la plataforma ni servir para sacar datos de ella.
- La base es que el servidor nunca abre los archivos: llegan cifrados. El riesgo queda en el dispositivo de quien lo abre, donde un archivo con trampa que tome el dispositivo actúa con las claves y los permisos de esa cuenta, incluso en notas compartidas en las que es editora; el cifrado no lo impide. Por eso la fase reúne cuotas por cuenta, un contenedor sin privilegios y sin salida a internet, pruebas que intentan leer archivos de otra cuenta y, en el dispositivo de quien recibe, la lectura del PDF en un proceso aparte y aislado, la copia limpia y un antivirus local opcional.
- Solo documentación: ningún código de la app cambió en esta versión.

### v0.9.9: leer el artículo con tu propio GROBID (fase 9, parte H)

**Ajustes**

- Si ejecutas un servidor GROBID, indica la dirección en "Servidor GROBID (opcional)" al abrir la ficha del artículo. Así, "Leer con GROBID" lee las dos primeras páginas del PDF y rellena solo los campos vacíos de la ficha.
- Solo se envía una copia de esas dos páginas, sin tus anotaciones ni los metadatos del archivo, y a GROBID se le indica que no consulte Crossref por su cuenta. Un servidor en este ordenador no necesita pregunta; uno en otra máquina solo recibe las páginas después de que confirmes, en cada lectura, y solo por https.
- Lo que devuelve GROBID pasa por el mismo filtro que el modelo: solo queda lo que las páginas traen impreso, y el DOI entra solo después de que lo revises. La dirección del servidor queda solo en este dispositivo.
- Correcciones de la revisión: la copia ya no lleva nada dibujado solo en las páginas que quedan fuera (ni por recursos compartidos ni por glifos de fuentes Type 3), quita archivos asociados, XMP y datos privados de cualquier objeto, y conserva los perfiles de color que necesitan las páginas enviadas. Cuando no se puede saber qué llevaría la copia, no se hace y no se envía nada.

### v0.9.8: buscar el DOI en Crossref o en OpenAlex, con tu permiso (fase 9, parte G)

**Ajustes**

- Con un DOI en la ficha del artículo, "Buscar en internet" busca el artículo en Crossref o en OpenAlex y rellena solo los campos vacíos, ahora también volumen, número, páginas y editorial.
- Antes de cada búsqueda la ficha pregunta: muestra el DOI que va a salir, avisa de que el servicio sabrá qué artículo estás leyendo y te deja elegir el servicio. Solo se envía el DOI, sin correo ni otro dato de la nota, y la pregunta vuelve cada vez.
- Si el DOI de la ficha cambia entre la pregunta y el clic, no se envía nada. Una respuesta sobre otro DOI se descarta, y cada fallo (sin internet, DOI desconocido, el servicio pidiendo una pausa) se explica sin tocar la ficha.
- Correcciones de la revisión: el DOI se comprueba de nuevo justo antes de guardar, cerrar el panel durante la búsqueda ya no deja la nota desactualizada en la lista, las redirecciones comparten un solo límite de tiempo, y los títulos con "&#x03B2;" o "x<y" se ven bien.

### v0.9.7: la ficha del artículo rellenada desde el PDF (fase 9, parte F)

**Ajustes**

- Una nota de artículo con PDF muestra, encima del texto, la "Ficha del artículo": título, autores, revista, año, DOI y tipo de estudio. "Rellenar desde el PDF" hace que el modelo del asistente lea las dos primeras páginas y rellene los campos vacíos.
- El modelo no inventa: solo se queda lo que las páginas traen impreso, y la ventana dice qué quedó fuera por eso. El DOI que encuentra el modelo solo entra en la ficha después de que lo compruebes, porque puede ser el de un artículo citado. Lo que la ficha ya tiene nunca se cambia, y el texto de la nota solo se reescribe si aún no lo has tocado.
- Con la nube activada, esas dos páginas van al modelo de la nube, y el botón lo avisa antes.
- El DOI impreso en el PDF, que aparece al añadir el archivo, ahora va a la ficha con "Añadir a la ficha", después de que compruebes que es del artículo.
- Un DOI que no parece un DOI (como "pendiente") cuenta como vacío y se puede rellenar; y mandar la nota a la papelera mientras el modelo lee no guarda nada en ella.

### v0.9.6: los PDF en tus otros dispositivos (fase 9, parte E)

**Ajustes**

- Un PDF adjunto a una nota ahora aparece en los otros dispositivos de tu cuenta, entero y comprobado, y quitarlo en un dispositivo lo quita en los demás. Los PDF guardados antes de esta versión también viajan.
- El servidor nunca ve el contenido del archivo ni su huella: cada PDF viaja en trozos cifrados, con un nombre aleatorio, y la huella usa una clave que solo tienen tus dispositivos, así que nadie puede comparar tu archivo con una copia conocida por ella. El servidor sí ve cuántos trozos son, el tamaño de cada uno y cuándo suben; un PDF de tamaño muy particular podría reconocerse por eso.
- Un archivo que llega distinto de como salió se descarta y ves un aviso; el mismo PDF guardado en los dos dispositivos no se descarga otra vez.
- Los PDF de una nota compartida todavía no llegan a quienes la recibieron.

**Bugs**

- El servidor podía cortar la conexión siempre en el mismo punto cuando un dispositivo tenía que recibir muchas actualizaciones grandes de una vez: todo iba en un solo mensaje, mayor que el límite. Ahora va en varios mensajes que caben en el límite.

### v0.9.5: DOI del texto y límite de memoria del lector de PDF (fase 9, parte D)

**Bugs**

- Un PDF cuyas primeras páginas traían solo el DOI de un artículo citado podía rechazarse como repetido, si la bóveda ya tenía el PDF del citado, o quedarse con el DOI equivocado y bloquear después los PDF del citado. Ahora el DOI impreso en el texto nunca se toma como el del artículo: solo el DOI de los datos del PDF reconoce el artículo y se guarda. El impreso aparece en el mensaje, para que lo compruebes y lo agregues a la ficha si es del artículo, pero solo cuando los datos del PDF no traen DOI y las primeras páginas imprimen un único DOI; cuando el PDF ya estaba en la bóveda, no aparece.
- Un PDF armado a propósito podía hacer que el lector gastara memoria más allá del límite, guardando la longitud de muchos flujos dentro de flujos comprimidos. Ese camino ahora se mide antes de leer y solo recibe un límite propio, repartido entre esos flujos, cuando juntos pasarían de 64 MiB; un PDF común, aun con muchas longitudes guardadas aparte, se lee como antes, y la medición nunca tarda más que unas pocas pasadas por el archivo.
- Un texto con decenas de miles de DOI distintos se lee en una sola pasada, y la búsqueda en las primeras páginas termina la página donde encuentra el segundo DOI y no lee otra.

### v0.9.4: menos iconos, elegidos a mano (fase 9, parte C)

**Ajustes**

- La elección de icono de las carpetas ahora muestra una lista corta, elegida a mano y agrupada por tema (carpetas y archivos, marcas, personas, salud, estudio, trabajo, tecnología, arte, casa y viaje, naturaleza), en lugar de los cuatro conjuntos enteros. Son 664 iconos en lugar de unos 10 mil, y los dibujos de los iconos que lleva la app bajan de unos 5,5 MB a 0,6 MB.
- Una carpeta que usaba un icono que salió de la lista no se queda sin nada: muestra el icono de carpeta de siempre, con el color que elegiste.
- Una prueba comprueba que cada nombre de la lista existe de verdad en su conjunto, para que una errata no se convierta en un icono en blanco.

### v0.9.3: PDF de los artículos en la bóveda (fase 9, parte D)

**Ajustes**

- El menú de cada carpeta ganó "Agregar PDF…", y la barra de la nota ganó "Adjuntar PDF". La app lee el DOI y los datos del artículo dentro del propio PDF (los metadatos o, si faltan, el texto de las dos primeras páginas) y pone el archivo en la nota de referencia que la bóveda ya tiene para ese artículo, o crea una nota nueva con esos datos. El mismo archivo, o el mismo artículo, nunca se guarda dos veces: la app dice dónde ya está.
- Cada PDF queda cifrado en la bóveda con una clave propia, guardada envuelta por la clave maestra, en trozos de 1 MB que no pueden cambiarse de lugar ni cortarse sin que la app lo note. Al abrirlo, el archivo se verifica; un adjunto dañado se rechaza, nunca se entrega.
- La nota muestra sus PDF en una fila sobre el texto, con el tamaño, "Guardar copia en Descargas" y "Quitar" (con confirmación). El límite es de 100 MB por archivo, verificado antes de leer el archivo.
- Un PDF mal hecho u hostil no tumba la app: la lectura tiene límites de tamaño y cualquier fallo se vuelve "sin datos".
- Por ahora los PDF quedan solo en este dispositivo; llevarlos a los otros dispositivos de la bóveda es la próxima parte, sin que el servidor sepa qué archivo es.
- Correcciones de la revisión, antes de abrir el PR: la copia guardada siempre termina en ".pdf", aunque el nombre original fuera otro, y un nombre sin letras ni números pasa a "artigo.pdf"; una nota compartida solo para lectura no gana ni pierde PDF; un nombre de archivo mal codificado se rechaza en vez de leerse a medias; el nombre pierde las marcas invisibles que pueden hacer que un archivo parezca otro; y, cuando el PDF ya está en una nota que fue a la papelera, la app lo dice y "Abrir nota" lleva a la papelera.
- Correcciones de la revisión del PR: un PDF hecho de muchos trozos que se expanden mucho tiene un techo de memoria para el archivo entero, cifrado o no; un DOI hallado en el texto solo se usa cuando las primeras páginas traen uno solo, porque un segundo suele ser de un artículo citado; los títulos con "<" escrito como texto y los metadatos con comillas simples se leen bien; "Apellido, Nombre and Apellido, Nombre" pasa a dos autores; la lista de PDF bloquea todas las filas mientras uno se guarda o se quita y no avisa nada después de cerrada; si el PDF no pudo guardarse y la nota creada para él no fue a la papelera, la app dice qué nota quedó y ofrece abrirla; y un PDF dañado pide que se quite antes de adjuntarlo de nuevo.

### v0.9.2: iconos y colores en las carpetas (fase 9, parte C)

**Ajustes**

- El menú de cada carpeta tiene "Icono y color…". Hay unos 10 mil iconos de cuatro conjuntos abiertos (Tabler, Phosphor, Lucide y Healthicons, este hecho para la salud), que funcionan sin internet. Se buscan por el nombre del icono, en inglés ("heart", "book"), o por uno de 12 temas (salud, estudio, ciencia, trabajo y otros), y se pueden filtrar por conjunto.
- El color sale de una paleta de 11, con un tono para el tema claro y otro para el oscuro, todos comprobados en contraste con la barra lateral; o de un color libre, y la app avisa cuando casi no se ve en la barra. "Volver al predeterminado" quita los dos.
- El icono y el color se guardan con la carpeta y llegan a los otros dispositivos de la bóveda. Un dispositivo con una versión antigua de la app no los borra cuando cambia la carpeta.
- Los iconos se comprueban al compilar la app: solo entran formas de dibujo simples, nunca scripts, enlaces ni imágenes. Los créditos y las licencias de los conjuntos están en [`docs/AVISOS-DE-TERCEIROS.md`](docs/AVISOS-DE-TERCEIROS.md), y el texto de cada licencia va con los iconos dentro de la app.
- Correcciones de la revisión, antes de abrir el PR: si uno de los conjuntos de iconos no se abre, la ventana sigue avisando que los demás todavía están cargando; y un nombre de color que no es de la paleta nunca se toma por uno de sus colores.
- Corrección de la revisión del PR: cuando el registro que lleva las carpetas a los otros dispositivos no logra guardar un cambio (carpeta nueva, nombre, lugar, icono o color), el cambio se deshace también en este dispositivo. Antes, este dispositivo se quedaba con el cambio y los otros nunca lo recibían.
- Dos correcciones más de la revisión del PR: mientras el icono y el color se guardan, la elección queda bloqueada, para que lo guardado sea lo que muestra la ventana; y una carpeta cuyo conjunto de iconos no abrió a la primera muestra su icono en cuanto el conjunto abre, sin cerrar y abrir la barra lateral.

### v0.9.1: importar y exportar referencias (fase 9, parte B)

**Ajustes**

- El menú de cada carpeta tiene ahora "Importar referencias…" y "Exportar referencias…". Elija un archivo exportado de Zotero, Mendeley o EndNote (BibTeX, RIS o CSL-JSON) y cada artículo se convierte en una nota de la carpeta, con su ficha guardada aparte del texto; lo que ya está en la bóveda queda fuera y la app dice cuántos se omitieron. Para exportar, elija el formato y use "Copiar" o "Guardar en Descargas"; un archivo con el mismo nombre nunca se sobrescribe.
- Una importación acepta hasta 2000 referencias y 20 MB cada vez. Un archivo mayor se rechaza antes de leerlo, y un archivo guardado en una codificación distinta de UTF-8 se rechaza con el pedido de exportarlo de nuevo en UTF-8, para que los acentos no entren alterados.
- Correcciones de la revisión, antes de abrir el PR: un salto de línea en el título o en el resumen ya no crea un título falso ni una lista en la nota, y un punto en medio del título (".csv") no se lee como comando; si la importación falla a mitad, las notas que ya había creado van a la papelera; la clave de cita nueva no repite la de una referencia en la papelera; se lee un CSL-JSON guardado por el Bloc de notas de Windows; un nombre de archivo demasiado largo o reservado en Windows (como "CON") se ajusta, y una escritura que falla no deja un archivo a medias.
- Corrección de la revisión del PR: un "Copiar" que todavía esperaba al portapapeles cuando se cerró la ventana ya no muestra "Copiado" ni un error la próxima vez que se abre.
- Más correcciones de la revisión del PR: la clave de cita de un CSL-JSON es la que usa la exportación, y sigue siendo única en la bóveda; si alguna nota no puede ir a la papelera cuando la importación falla, el error dice cuántas quedaron; se reconoce un RIS con un encabezado largo antes del primer TY; un punto escapado (`\.csv`) aparece en el extracto de la nota; mientras "Copiar" espera, no cambian ni el formato ni "Guardar"; y "COM0", "COM¹", "LPT³" y "CONOUT$" también reciben un prefijo en el nombre del archivo.
- Tercera ronda de la revisión del PR: se reconoce un RIS con una línea de encabezado que parece una etiqueta ("UK - based database") antes del primer TY; un id que BibTeX no lee ("a 1") recibe una clave nueva que no repite la de otra carpeta; y, si alguna nota no puede ir a la papelera, el diálogo las enumera todas, cada una con un botón para abrirla; después de abrir una, las demás siguen en la lista del diálogo hasta que van a la papelera.

### v0.9.0: biblioteca de referencias (fase 9, parte A)

**Ajustes**

- Comienzo de la fase 9, la pestaña Científico: un módulo nuevo lee y escribe las referencias en los tres formatos que exportan Zotero, Mendeley y EndNote (BibTeX, RIS y CSL-JSON). Los acentos escritos al estilo de LaTeX (`{\'e}`) se convierten en letras normales, y los meses, editores, páginas y palabras clave pasan de un formato a otro sin perderse. Todavía no hay botón de importar en la interfaz; eso llega en las próximas partes.
- El mismo artículo no entra dos veces: la app reconoce el duplicado por el DOI o, sin DOI, por el título, el año y el primer autor; una referencia sin título ni DOI nunca se toma por otra. El DOI se encuentra en medio de un texto y se escribe siempre igual, venga como `https://doi.org/...`, `doi:` o solo el número.
- Cada referencia recibe una clave de cita con el patrón de los gestores (apellido, año y primera palabra del título, como `silva2024memoria`), con `a`, `b`, `c` al final cuando dos coinciden. Una clave que ya está en la lista nunca la toma una clave nueva.
- Ida y vuelta: CSL-JSON lo guarda todo, y BibTeX y RIS guardan lo que tienen campo para guardar; un tipo que no conocen sale como el más cercano (una nota de revista se vuelve artículo). En CSL-JSON quedan el tipo exacto (nota de periódico, entrada de enciclopedia, entrada de blog), las partículas y el sufijo de los nombres ("de Gaulle", "King Jr.") y la fecha tal como se escribió; en BibTeX quedan nota, edición, serie, capítulo, fecha de acceso, PMID, tesis de maestría, siglas en mayúsculas (`{DNA}`) y los párrafos del resumen; RIS acepta los archivos irregulares que exportan los sitios (encabezado suelto, `ER -`, varios ISSN, línea cortada). Un mes inválido nunca rompe la exportación, y un archivo con acentos anidados en exceso no congela la app.
- Una fecha que no es fecha ("en prensa") y el día de una fecha completa vuelven tal como estaban, en los tres formatos. RIS reconoce patente, software, mapa, video y otros tipos, une varias notas en una y ya no confunde una línea de resumen que empieza como "CT - guiada" con un campo. Las iniciales sin punto ("Silva, J R") ya no se leen como sufijo, y un `\{` suelto en un resumen no estropea el resto del archivo.
- Tercera revisión, antes de fusionar: una cadena de `@string` que se duplica en cada paso se detiene con un error en lugar de llenar la memoria; un `\{` en un nombre ya no une a dos autores; `day` completa una fecha que ya tiene mes, también en RIS; una tesis de maestría con tipo propio ("Dissertação") sigue siendo de maestría; la clave de cita del CSL pasa a ser la clave de BibTeX; una referencia con solo la clave ya no desaparece al exportar; la fecha de acceso escrita como texto vuelve; las palabras clave con `;` y `,` a la vez sobreviven, y una llave sin pareja ("alpha{; beta") ya no parte la palabra en dos en CSL-JSON, sin tocar las barras invertidas que escribió otro programa (`\\servidor\carpeta`); un DOI como "N/A" ya no une artículos distintos y `%2F` en un enlace ya no oculta el DOI; RIS lee `TY-JOUR` sin espacio, avisa cuando el archivo no tiene ningún registro, guarda la página cuando solo está la final, escribe la edición en una sola línea, devuelve "en prensa" en el año y marca la institución con coma en el nombre ("Johnson & Johnson, Inc.,") como hace EndNote; las opciones de cada nombre en CSL (orden fijo, coma antes del sufijo) quedan con el nombre correcto.
- Todo está escrito en Rust, sin ninguna dependencia nueva; la biblioteca de JavaScript que preveía el plan ya no hace falta.

### v0.8.0: umbral de apertura

**Ajustes**

- Fase 8 del plan: [`docs/PORTAO-DE-ABERTURA.md`](docs/PORTAO-DE-ABERTURA.md) (en portugués) dice, para cada criterio antes de abrir el proyecto, si ya se cumple, cuál es la prueba y qué falta. Hoy se cumplen 4 de 7: seguridad, idiomas, guía de la IA local y licencias. Faltan los 30 días de sync en la VPS, la medición en tres ordenadores y la decisión sobre la licencia de la app, que es del mantenedor.
- Nueva lista de licencias en [`docs/LICENCAS.md`](docs/LICENCAS.md): los modelos que la app descarga (Qwen3 con Apache-2.0; multilingual-e5-small, Whisper y Silero con MIT), los programas compilados en el instalador y todas las dependencias. La barrera de no regresión ahora falla si entra una dependencia con licencia copyleft fuerte, desconocida o sin licencia, si entra un modelo nuevo sin la licencia revisada, o si la lista queda desactualizada.
- `CONTRIBUTING.md` incluye el paso a paso de la IA local en modo de desarrollo: compilar llama-server, dónde quedan los modelos de una bóveda de prueba y cómo ejecutar las pruebas con los modelos reales, incluida la evaluación de las 50 preguntas sin red.

### v0.7.5: capturas de la fase 7

**Ajustes**

- Cuatro capturas nuevas en "La app en funcionamiento", hechas en la app real: pegar un diagrama de flujo en Mermaid, el diagrama en la pizarra, **Organizar** y el asistente de texto. Cierran la fase 7 del plan.
- El nombre de una pizarra en la lista de notas ahora sale de su texto más alto (el título), y no del último texto añadido. Antes, pegar un diagrama cambiaba el nombre de la pizarra por la etiqueta de una flecha. Las pizarras guardadas antes de esta versión reciben el nombre correcto (y la búsqueda correcta) una vez, al abrir la bóveda, sin cambiar de lugar en la lista.
- Un diagrama nuevo ya no cae encima de lo que ya está dibujado: si el centro de la pantalla está ocupado, entra justo debajo, alineado a la izquierda, y la vista va hasta él.
- En un diagrama Mermaid, una flecha que vuelve a un paso anterior (como "ajustar" de Revisar a Rascunho) rodea las cajas por fuera, y cada etiqueta queda al lado de su flecha, sin ninguna línea encima. Vale también para la flecha con etiqueta que crea **Organizar**. Con varias flechas que vuelven por los mismos pasos, cada carril nuevo pasa por fuera de la etiqueta del anterior, y una etiqueta demasiado larga para caber entre las líneas se divide en dos o tres líneas.
- El contorno azul que marca el botón con el foco, en las opciones lado a lado (como Resumir / Lista de tareas / Escribir un fragmento), aparecía recortado en una astilla; ahora queda entero, por dentro del borde redondeado.

### v0.7.4: la nube con tu propia clave, solo si la enciendes

**Ajustes**

- Fase 7 del plan, última parte: en **Pregunta a tus notas → Modelos** hay una sección nueva, **Nube, con tu propia clave**. Pegas una clave de la API de Anthropic y, si quieres, enciendes **Responder desde la nube**. Entonces las preguntas, la traducción, el diagrama, el asistente de texto y el **Organizar** de la pizarra los responde el modelo `claude-opus-5-5` en la nube, cobrado en tu cuenta de Anthropic. Sin clave, o con la clave guardada y la nube apagada, todo sigue en tu equipo, como antes.
- Solo sale del equipo lo que cada función ya enviaba al modelo local: la pregunta y los fragmentos de las notas elegidos para ella, el texto a traducir o reescribir, la lista de formas de la pizarra. Va por una conexión cifrada (HTTPS), directo a Anthropic, sin nombre de cuenta ni otras notas. La búsqueda por significado sigue en el dispositivo.
- La clave se guarda cifrada en la bóveda de este dispositivo, como la clave de sincronización: desaparece con la contraseña de la bóveda y no pasa a tus otros dispositivos. La ventana nunca la vuelve a leer, y **Olvidar la clave** la borra y apaga la nube de una vez. Una clave pegada con espacios o un salto de línea se acepta; lo que no empieza con `sk-ant-` se rechaza al momento, y la clave anterior se queda.
- Cuando Anthropic dice que no, la ventana explica por qué: clave rechazada, cuenta sin saldo, clave sin permiso, demasiadas solicitudes, servicio ocupado, sin conexión o el modelo prefirió no responder. Una respuesta cortada a mitad de camino cuenta como fallo, no como respuesta.
- Las solicitudes van con el recurso de respaldo de Anthropic encendido: si el modelo principal rechaza una solicitud por las reglas de seguridad de Anthropic, otro modelo suyo puede responder en su lugar, en la misma cuenta.
- Ninguna dependencia nueva: la nube usa el mismo cliente HTTP que ya descargaba los modelos. Las pruebas hablan con un servidor falso en el propio equipo; nada llega a Anthropic mientras corren.
- El plan de la fase 13 ahora dice claramente que un enlace corto cifrado solo oculta el destino al servidor si este entrega sin cambios la página que abre el enlace; la elección de la defensa (página con hash verificado, abrirlo en la propia app u otra) queda para el PR del acortador. La sección del plan en el README también cuenta catorce fases, de la 0 a la 13, en lugar de once.
- El panel de la nube ya no vuelve a un estado antiguo cuando una lectura atrasada llega después de un cambio más nuevo (por ejemplo, mostrar la clave guardada justo después de pedir olvidarla), y no toca nada si la ventana se cierra en medio de un cambio.

### v0.7.3: plan de la fase 13, el día a día

**Ajustes**

- El [plan de madurez](docs/PLANO-DE-MATURIDADE.md) ganó la fase 13: pestañas de planificación del día (un planificador con la cuadrícula del día, tareas con repetición y proyectos, y un pomodoro ligado a las tareas) y dos herramientas pequeñas, un generador de códigos QR que funciona en el dispositivo y un acortador de enlaces que puede ir cifrado para que el servidor no sepa adónde lleva el enlace.
- La idea viene de OpenTodo, un gestor de tareas de código abierto bajo la licencia AGPL. Como Quark Notes es propietario, la regla es de sala limpia: aprovechamos solo qué funciones existen y cómo se usa cada una, escritas con palabras nuestras y hechas desde cero en Rust y en el Material 3 de la app, sin copiar ninguna línea de código, texto, icono ni pantalla.
- Solo documentación: no cambió ningún código de la app en esta versión.

### v0.7.2: organizar la pizarra con una petición

**Ajustes**

- Fase 7 del plan, tercera parte: el botón **Organizar** (el icono de mosaico en la barra de la pizarra infinita) recibe una petición en palabras, como "une la recogida con el análisis y alinea todo a la izquierda", y el mismo modelo Qwen3 de **Pregunta a tus notas**, en tu propio ordenador, la convierte en acciones: unir dos formas con una flecha (con o sin etiqueta), alinear formas por un borde o por el centro, espaciarlas por igual y añadir cajas, elipses o rombos.
- La petición vale para las formas seleccionadas o, sin selección, para todas; la ventana dice cuál de las dos. Flechas, líneas, trazos libres y formas bloqueadas quedan fuera, y una caja con su etiqueta cuenta como una sola forma.
- El modelo no toca la pizarra. Solo ve una lista numerada de las formas (el tipo y las palabras de cada una) y escribe unas pocas líneas de acciones; la propia pizarra comprueba cada línea contra esa lista antes de que nada cambie. Si una línea no sirve, la app vuelve a pedir una vez, con el motivo; si la segunda tampoco sirve, la ventana dice que el modelo no logró convertir la petición en acciones, y nada cambia.
- Todo entra en un solo paso: un Ctrl+Z deshace todas las acciones, y el cambio queda en el historial y se sincroniza cifrado como cualquier edición. Las flechas se trazan al final, sobre las formas ya en su nuevo lugar. Si una forma de la lista desaparece o se bloquea mientras el modelo piensa (por ejemplo, por una edición de otra persona), no se aplica nada y la ventana pide intentarlo de nuevo.
- El modelo sigue haciendo una cosa a la vez, y **Parar** interrumpe la petición; lo que llegue después de Parar se descarta.
- La revisión local antes del envío corrigió dos puntos: tres frases de la ventana tenían nombres que la biblioteca de traducciones leería como plural; y una selección hecha solo de flechas mostraba "vale para las 0 formas seleccionadas", en vez de decir que nada de eso se puede organizar.
- La revisión del PR corrigió algunos puntos más antes de fusionar. Una respuesta del modelo cortada por longitud ya no se usa a medias: la app vuelve a pedir. Una acción mal escrita al final de la respuesta ya no desaparece en silencio; se rechaza la respuesta entera. El texto escrito con doble clic en una caja ahora queda unido a ella (se mueven juntos y cuentan como una forma). Si una forma de la lista gana o pierde un elemento mientras el modelo piensa, no se aplica nada. Distribuir formas demasiado anchas para el espacio las pone una junto a otra en vez de superponerlas, las flechas entre formas muy cercanas ya no salen al revés, y las formas que no se movieron no se vuelven a grabar en el historial.
- La segunda tanda de la revisión del PR corrigió dos puntos más. Una línea de acción mal escrita con un punto o una exclamación al final (como `MOVE 2.`), o corta con una palabra después del número (como `move 2 right`), también hace que se rechace la respuesta, en lugar de desaparecer. Y una respuesta del modelo que llega justo después de cerrar la bóveda se descarta, en lugar de entrar en la pizarra.

### v0.7.1: asistente de texto en el editor

**Ajustes**

- Fase 7 del plan, segunda parte: el botón **Asistente** (la varita en la barra del editor de texto) usa tres herramientas del mismo modelo Qwen3 de **Pregunta a tus notas**, en tu propia computadora: **Resumir** la nota en pocos puntos, armar una **Lista de tareas** con las acciones que pide y **Escribir un fragmento** a partir de un pedido tuyo de hasta 400 caracteres.
- El modelo entrega un borrador, y nada cambia hasta que eliges adónde va. **Insertar en la nota** pone el texto después de la línea del cursor, separado por líneas en blanco y nunca dentro de un bloque de código o de fórmula; es una edición como cualquier otra, así que un Ctrl+Z lo quita todo y el cambio se sincroniza cifrado. **Nota nueva** crea una nota en la misma carpeta, con un título que dice de dónde vino y una última línea que avisa que la escribió el modelo local; la original queda como está.
- El borrador pasa por una revisión antes de aparecer: la lista de tareas guarda solo las líneas de lista, todas con el formato `- [ ] tarea`, sin repetidas y con un máximo de 20; un resumen o fragmento sin palabras se pide de nuevo una vez, con el motivo; un bloque de código o de fórmula que el modelo dejó abierto se cierra, para que no se trague el resto de la nota. Si la nota no pide ninguna acción, la ventana lo dice en lugar de inventar tareas.
- En una nota que solo puedes leer (compartida contigo como lector), el borrador puede volverse nota nueva, pero no entra en la nota.
- El modelo sigue haciendo una cosa a la vez, y **Detener** interrumpe el borrador; lo que llegue después de Detener se descarta.
- La revisión local antes del envío corrigió cuatro puntos: un borrador que el modelo no terminó por falta de espacio pierde la última línea, que podía estar a medias; el texto de la nota ya no puede hacerse pasar por tu petición; el borrador nunca entra en medio de una tabla, una cita, un elemento de lista o un bloque abierto dentro de ellos; y una nota en la papelera no recibe borrador.
- La revisión automática del PR encontró un punto más, corregido antes de fusionar: un clic en **Asistente** o **Traducir nota** hecho mientras la última edición aún iba a la bóveda actuaba sobre otra nota si cambiabas de nota en ese instante. Ahora ese clic se descarta.

### v0.7.0: un diagrama en la pizarra a partir de una nota

**Ajustes**

- Fase 7 del plan, primera parte: el botón **Diagrama** (el icono de árbol en la barra de la pizarra infinita) pone un diagrama de flujo en la pizarra como formas, flechas y textos comunes. Después cada pieza se mueve, cambia de color y se borra como cualquier dibujo hecho a mano.
- El diagrama viene de una nota de texto, esbozado por el mismo modelo Qwen3 de **Pregunta a tus notas**, en tu propio ordenador, o de un texto Mermaid pegado (`flowchart` o `graph`), que funciona sin ningún modelo.
- El modelo no dibuja. Escribe unas pocas líneas de Mermaid, y el lector de la propia pizarra las revisa antes de que entre ninguna forma. Si la respuesta no sirve, la app pide otra vez, una sola, diciendo el motivo. Si la segunda tampoco sirve, la ventana lo dice y no añade nada a la pizarra, en lugar de inventar un dibujo.
- El diagrama entero entra en un solo paso: un Ctrl+Z lo quita todo. Las formas entran por el mismo camino que cualquier edición, así que quedan en el historial y se sincronizan cifradas. La nota de origen no cambia.
- El lector rechaza, con la línea del problema cuando la hay, un texto que no es un diagrama de flujo, una línea que no entiende, una etiqueta demasiado larga y un diagrama demasiado grande para leerse (más de 60 cajas o 120 flechas).
- De una nota larga solo se lee el comienzo (6000 caracteres), y el aviso del final lo dice.
- El modelo sigue haciendo una cosa a la vez: mientras dibuja, una pregunta o una traducción se rechaza con el motivo, y al revés también. **Parar** interrumpe el esbozo, y salir de la pizarra a mitad también lo detiene.
- Antes del envío, una revisión local corrigió ocho puntos: una flecha que vuelve atrás (como el "no" del ejemplo) o que salta filas ahora rodea las cajas por el costado, en lugar de cruzar otra caja o quedar encima de la flecha de ida; `--texto-->` sin espacios se lee como etiqueta; el texto pegado dentro de una cerca ```mermaid o con un bloque `---` de configuración arriba se acepta; una caja con etiqueta vacía muestra su propio nombre; un `end` de más se señala como error; **Detener** pulsado justo después de **Dibujar**, o cuando el modelo ya había terminado, ya no pone el diagrama en el tablero; un tablero ocupado con otra edición lo dice y guarda el texto; y el modelo tiene el doble de espacio para responder, para que un diagrama más grande no salga cortado.
- La revisión automática del pull request encontró más puntos, todos corregidos antes de fusionar: el espacio mayor de respuesta del modelo no llegaba al servidor en la app (solo en las pruebas); un **Parar** guardado para un esbozo se perdía cuando otro trabajo pasaba antes; tres comillas invertidas dentro de una etiqueta cortaban el bloque; una cerca de cuatro comillas invertidas o de virgulillas solo cierra con la misma marca; un subgrafo sin `end` (respuesta cortada a la mitad) se rechaza con la línea donde se abrió; una flecha a un subgrafo se rechaza, en vez de convertirse en una caja suelta con su nombre; el `;` dentro de una etiqueta de bandera (`A>sí; no]`) se queda en la etiqueta; una caja sin etiqueta cuyo nombre pasa de 120 caracteres se rechaza; dos flechas iguales entre cajas vecinas, o dos bucles en la misma caja, ya no quedan una sobre otra; un diagrama demasiado grande incluso para el zoom mínimo se abre por el principio, no por el medio; una forma abandonada con Esc a mitad del trazo se deshace al instante y no entra en el Ctrl+Z del diagrama; y el aviso de nota cortada se mantiene cuando el diagrama entra en el segundo intento.
- Límites conocidos: solo diagramas de flujo, no los otros tipos de Mermaid (secuencia, clases, gráficos); los marcos de subgrafo y los estilos se ignoran, y una flecha a un subgrafo se rechaza; la disposición es por capas, en la dirección que pide el texto.

### v0.6.3: correcciones de la revisión de la traducción

**Errores**

- Un bloque de código abierto justo después de la marca de un elemento de lista (`- ~~~rust`) no se reconocía: el código iba al modelo, el cierre se leía como apertura y el texto después del bloque quedaba sin traducir. Ahora el bloque pertenece al elemento y termina con él.
- Una marca que el modelo escribía de otra forma (`⟦01⟧` en lugar de `⟦1⟧`) pasaba la comprobación y podía dar la vuelta a un enlace. Ahora solo vale la marca exacta.
- Una respuesta solo con las partes protegidas, sin ninguna palabra, se aceptaba y el texto de la línea desaparecía. Ahora se rechaza, se pide de nuevo y, si hace falta, la línea queda en el original y entra en la cuenta del aviso.
- En una tabla, el modelo podía llevar el código de una celda a otra manteniendo las barras en su sitio. Ahora cada celda tiene que volver con sus propias partes protegidas; los espacios y las palabras dentro de ella pueden cambiar.
- Una línea con decenas de miles de `[` sin `]` hacía la traducción muy lenta (16 segundos para preparar una línea). Ahora se lee pocas veces.
- La prueba de la unión de los trozos en chino no probaba nada: el modelo de prueba devolvía el texto igual y la traducción volvía al original. Ahora cada trozo vuelve distinto y la prueba comprueba la unión exacta, sin espacio.
- Si cambiabas de carpeta mientras la lista se recargaba después de una traducción, la lista vieja podía tapar la carpeta nueva. Ahora la lista solo aparece si el lugar sigue siendo el mismo. Viniendo de una búsqueda, el aviso solo dice que abrió la nota nueva después de que cargó la lista de todas las notas.
- El botón **Parar** de la ventana de traducción podía, en un instante justo después del fin de la traducción, cancelar una pregunta nueva hecha en **Pregunta a tus notas**. Ahora solo detiene la traducción que empezó.

### v0.6.2: capturas de la fase 6

**Ajustes**

- Tres capturas nuevas en "La app en funcionamiento", hechas en la app real: la elección del idioma en la entrada, toda la app en chino simplificado y la ventana de traducir nota. Cierran la fase 6 del plan.

### v0.6.1: traducción de notas en el dispositivo

**Ajustes**

- Fase 6 del plan, segunda parte: el botón **Traducir nota** (el icono de traducción en la barra superior de una nota de texto) escribe la nota en portugués, inglés, español o chino simplificado con el mismo modelo Qwen3 de **Pregunta a tus notas**. Ningún motor nuevo, ninguna descarga extra, y nada sale de la computadora.
- La traducción entra como una nota nueva, en la misma carpeta, y su última línea dice de qué nota viene. La original queda como estaba.
- Se conserva el formato de Quarkdown: títulos, listas, tareas, citas y tablas mantienen sus marcas, y las fórmulas, el código, las llamadas a funciones (`.función {…}`) y las direcciones de los enlaces ni llegan al modelo, así que vuelven exactamente como eran.
- La app revisa cada respuesta del modelo antes de usarla. Si una línea vuelve sin alguna parte protegida, o con líneas de más o de menos, lo pide de nuevo y luego línea por línea. Una línea que vuelve igual, sin traducir, se pide otra vez sola, con el aviso de que no se tradujo. La línea que aun así no vuelva bien queda en el idioma original, y el aviso final dice cuántas fueron. Si ninguna línea sale bien, no se crea ninguna nota nueva.
- La ventana muestra el avance (parte 1 de 3, por ejemplo) y tiene el botón **Detener**. El modelo hace una cosa a la vez: un pedido hecho mientras traduce o responde se rechaza, no entra en una cola, y el mensaje dice por qué. Envíalo de nuevo cuando termine el trabajo o después de detenerlo.
- Si la ventana de traducción sale de la pantalla a mitad del trabajo, la traducción se detiene, porque ya nadie podría seguirla ni detenerla. Y si eliges otra nota mientras la lista se recarga con la traducción nueva, tu elección se mantiene.
- Correcciones de la revisión: las fórmulas en bloque `$$$` y las fórmulas con espacio (`$ x $`) también quedan fuera del texto enviado; un bloque de código dentro de una cita queda como está; un bloque en el margen termina el cuerpo de un elemento de lista; el modelo ya no puede perder los corchetes de un enlace, vaciarlo, ni pasar una marca o una barra de tabla de una línea a otra; una llamada entre llaves (`{.text …}`) queda entera; una línea que ya tiene los signos ⟦ ⟧ queda en el original y entra en la cuenta del aviso; una nota solo de código se rechaza antes de cargar el modelo; un bloque de código dejado abierto se cierra antes del pie; un **Detener** que llega después de la última respuesta, pero antes de guardar, no crea la nota; y lo que acabas de escribir se guarda antes de que empiece la traducción.
- La CI traduce una nota con todo tipo de formato usando el modelo real (Qwen3 1.7B), comprueba que nada protegido cambió y que el texto salió de verdad en inglés, en español y en chino.
- Corrección encontrada por la CI con el modelo real: con la instrucción en inglés para escribir en chino, Qwen3 1.7B devolvía casi toda la nota en portugués, sin traducir (7 de 9 líneas). Ahora la instrucción para el chino va escrita en chino, y la nota sale traducida; inglés y español siguen con la instrucción en inglés, que ya funcionaba. El modelo también quitaba el espacio junto a las barras de tabla (`|收缩压 |120 |`); ahora cada celda vuelve con los espacios que tenía. Y el aviso final dice que las líneas "quedaron igual que en el original", porque una palabra igual en las dos lenguas (como "Valor" en español) también vuelve igual.
- Correcciones de la revisión local, hecha antes de enviar a la CI: ```npm i``` al principio de la línea es código dentro del texto, no abre un bloque de código; una dirección con paréntesis (`…/Foo_(bar)`) queda entera; `+ [X]` cuenta como tarea hecha; `a<b e c>d` es texto, no una etiqueta HTML; una línea como `.NET es una plataforma` o `[Obs]: tomar el remedio` se traduce, porque solo una llamada sola en su línea o una referencia de enlace de verdad quedan como están; una nota sin título aparece en el pie como "Sin título" en el idioma nuevo; la ventana muestra "parte 1 de 3" desde el principio, y no "parte 0"; el aviso solo dice que abrió la nota nueva cuando la abrió, si no dice que está en la lista; una etiqueta con atributo sin valor, como `<details open>`, queda protegida; una llamada encadenada (`.sum {1} {2}::multiply {3}`) queda entera; una nota al pie (`[^nota]`) conserva su nombre y solo se traduce su texto; y, si guardar la nota nueva falla, la sincronización se entera igual.
- Límites conocidos: las notas de lienzo infinito no se traducen, solo las de texto. El vínculo con la original es por el nombre, en la última línea, porque la app todavía no tiene enlaces entre notas.

### v0.6.0: la app en cuatro idiomas

**Ajustes**

- Fase 6 del plan, primera parte: toda la interfaz existe en portugués, inglés, español y chino simplificado. El botón **Idioma**, arriba de la barra lateral y en la pantalla de la bóveda, cambia el idioma al instante, sin reiniciar, y la app recuerda la elección. La primera vez sigue el idioma del sistema, y usa inglés si el sistema está en un idioma que todavía no tiene.
- Fechas, números y plurales siguen el idioma elegido ("1 nota", "2 notas").
- Los mensajes que vienen del núcleo en Rust (errores de contraseña, de sincronización, de modelo y de micrófono) ahora salen como códigos, y la ventana los pone en palabras en el idioma de la interfaz. Así Rust no necesita conocer idiomas, y un idioma nuevo es solo un archivo de frases.
- Las frases viven en archivos JSON en el formato de i18next (`apps/desktop/src/i18n/locales`), que plataformas de traducción como Weblate leen sin conversión. El plan pedía la biblioteca `react-i18next`; quedó fuera, porque un módulo pequeño de la propia app hace lo mismo sin una dependencia nueva.
- Una verificación en la CI (`pnpm lint`) falla si una frase aparece en la interfaz sin clave, si un idioma tiene una clave menos que los otros o si Rust usa un código de mensaje sin frase.
- Límites conocidos: el detalle técnico de algunos errores internos (el texto de una biblioteca, por ejemplo) sigue en inglés dentro de la frase traducida. Weblate y las sugerencias de LibreTranslate quedan para la etapa de la VPS, al final del plan. La traducción de notas con el modelo local llegó en la v0.6.1.

**Correcciones antes de fusionar** (revisión del PR)

- La verificación de seguridad bloqueó el idioma guardado en el almacenamiento del navegador, que queda en texto plano en el disco. Ahora la elección la guarda el núcleo en Rust, en un archivo pequeño en la carpeta de la bóveda.
- Tras varias contraseñas incorrectas, el aviso de espera aparecía como un código (`errors:too_many_attempts_minutes`) en vez de la frase. El número de minutos iba como texto, y la ventana no podía elegir entre "1 minuto" y "2 minutos".
- Un error en la pantalla de la bóveda seguía en el idioma anterior al cambiar el idioma ahí mismo; ahora acompaña el cambio.
- "Recuerda que …" mostraba por un instante solo el dato, sin el "Lo recordaré:", hasta que terminaba de llegar la respuesta.
- Una descarga de modelo que fallaba por la conexión o el disco aparecía como "Error interno"; ahora dice que fue la conexión o el disco. Un rol de compartir desconocido muestra qué valor se rechazó.
- La verificación de traducciones también detecta textos en `label={abierto ? "Cerrar" : "Abrir"}`, en `{ label: "Guardar" }` y en más atributos, y revisa una por una las claves de las herramientas del tablero.
- La verificación de traducciones dejaba pasar una frase sin uso cuando solo empezaba igual que una clave armada (como `ask:model_…`); ahora la clave entera debe coincidir, inicio y final.
- La lista de notas creaba dos formateadores de fecha por nota en cada redibujado; ahora crea dos por idioma y los reutiliza.
- Si la lectura del idioma guardado se colgaba al abrir la app, la ventana quedaba en blanco; ahora abre en 0,3 s como máximo, y el idioma guardado se aplica cuando llega (salvo que ya hayas elegido otro).
- Dos cambios rápidos de idioma podían llegar al disco en desorden y dejar guardado el idioma equivocado; ahora cada elección lleva un número de orden que no depende del reloj, y la app solo graba una elección más nueva que la última grabada, de una en una, así que una grabación atrasada nunca queda encima de tu elección más reciente, y una grabación que falla a medias no deja un archivo a medio escribir.
- Trozos de la respuesta de una pregunta anterior que seguían llegando tras cerrar y reabrir la ventana de preguntas los tomaba la conversación nueva; ahora se descartan.

### v0.5.0: el asistente recuerda

**Ajustes**

- Fase 5 del plan: **Pergunte às notas** (Pregunta a tus notas) ahora es una conversación. Cerrar la app y abrirla de nuevo retoma la última conversación donde quedó, y una pregunta como "¿y el examen?" se entiende por lo que vino antes. **Nova conversa** (Nueva conversación) empieza otra, y **Conversas** (Conversaciones) lista las guardadas, con la opción de borrar.
- Escribe "Recuerda que prefiero respuestas cortas" y el asistente lo guarda sin llamar al modelo. En **Lembranças** (Recuerdos) puedes ver, añadir, editar y olvidar cada uno. Sigue los recuerdos como preferencias, pero nunca los cita como fuente: los hechos siguen saliendo solo de tus notas.
- Las conversaciones y los recuerdos viven en la bóveda, cifrados, y se sincronizan como cualquier nota, pero no aparecen en la lista de notas ni en la búsqueda, y no se pueden compartir.
- Olvidar es de verdad: el recuerdo sale de la base de datos (que sobrescribe el espacio borrado) y de tus otros dispositivos. Editar lo cambia por un recuerdo nuevo, para que la frase antigua no quede en el historial del nuevo.
- El plan pedía la biblioteca `rig-memory`; quedó fuera, porque la bóveda ya guarda, cifra y sincroniza, y una dependencia más solo repetiría eso.
- Límites conocidos: el servidor de Sync guarda las copias cifradas antiguas, que no puede leer, hasta que exista un "borrar en el servidor" (fase 10). El historial del manifiesto también guarda la clave del recuerdo antiguo, protegida por la clave de tu cuenta; así que quien tenga la clave de la cuenta y esas copias todavía puede leer la frase antigua. Las versiones antiguas de la app muestran conversaciones y recuerdos como notas de texto, así que actualiza todos los dispositivos.

**Correcciones antes de fusionar** (revisión del PR)

- Editar un recuerdo que fallaba a mitad borraba el original. Ahora el nuevo se graba primero y el antiguo sale solo después.
- Olvidar un recuerdo que fallaba al avisar a los otros dispositivos lo dejaba vivo en ellos y sin forma de reintentar aquí. Ahora el aviso va primero, y un fallo deja el recuerdo en su lugar para intentarlo otra vez.
- Un recuerdo o una conversación que un dispositivo con versión antigua sincronizó como nota vuelve a ser recuerdo o conversación al actualizar, y sale de la lista, de la búsqueda y del índice.
- Una pregunta nunca queda guardada sin su respuesta: las dos se graban juntas, y una respuesta demasiado larga se corta en el límite de la bóveda.
- "Recuerda que …" ya no graba en la bóveda abierta después de un bloqueo que llegó a mitad.
- **Conversas** y **Lembranças** se abren aunque no haya un modelo descargado, para leer y borrar lo que ya está guardado.
- Una conversación que terminaba de cargar después de **Nova conversa** ya no ocupa el lugar de la nueva. Al reabrir, una conversación borrada en otro dispositivo desaparece de la pantalla.
- En **Lembranças**, una lista leída antes de un cambio ya no oculta lo recién guardado, y un fallo al olvidar mantiene la pregunta abierta para intentarlo de nuevo.
- Sin modelo, una conversación guardada también se abre para leerla, y borrar el modelo elegido en la pantalla de modelos ya no oculta **Conversas** y **Lembranças**. Borrar una conversación mientras aún cargaba ya no la trae de vuelta.
- Una conversación que fallaba al guardar ya no muestra mensajes que no quedaron guardados. Un recuerdo que fallaba al olvidarse y se olvidaba en el segundo intento ahora también desaparece al reabrir la bóveda. Esto vale incluso cuando releer el estado guardado también falla la primera vez. Un recuerdo que una versión antigua guardó como nota vuelve a ser recuerdo al abrir la bóveda, sin esperar otro cambio. Una edición de recuerdo que ya había llegado a los otros dispositivos y fallaba al limpiar el antiguo ya no borra el nuevo. Una edición o conversación ya guardada ya no se informa como fallida cuando solo falla el orden interno posterior.
- Editar un recuerdo ahora cambia el antiguo por el nuevo de una vez: un fallo a mitad nunca deja los dos en la lista, y una copia antigua que sobre desaparece al reabrir la bóveda. Una nota nueva que no llegó a los otros dispositivos se deshace, sin quedarse solo en este. Dos dispositivos que conversan a la vez antes de sincronizar guardan los dos intercambios, cada pregunta junto a su respuesta.
- Si la conversación no se puede guardar, la respuesta y el recuerdo guardado siguen valiendo y la pantalla avisa que el intercambio no quedó en la conversación (antes, intentarlo de nuevo duplicaba el recuerdo). Una lista de conversaciones antigua ya no trae de vuelta una conversación borrada, una respuesta atrasada ya no cambia la conversación abierta, y una conversación borrada en otro dispositivo sale de la pantalla cuando la respuesta abre otra. En **Lembranças**, un cambio que falla igual muestra la lista.
- Una conversación nueva solo aparece en la lista (y llega a los otros dispositivos) después de que la pregunta y la respuesta quedan guardadas, así que un fallo nunca deja una conversación vacía, y una conversación ya guardada no se da por perdida solo porque releer la lista falló.
- Una pregunta como "Lembra que dia é a consulta?" va al modelo y ya no se guarda como recuerdo. Una respuesta que no se pudo guardar en la conversación sigue marcada así cuando sube al historial. Si guardar un cambio y releer el estado guardado fallan juntos, la pantalla sigue mostrando el estado anterior, y una edición que falló así ya no hace desaparecer el recuerdo.

### v0.4.3: capturas nuevas del README

**Ajustes**

- Las capturas de pantalla de este README se rehicieron con la nueva interfaz en Material Web.

**Errores**

Estos aparecieron mientras se hacían las capturas.

- La nota elegida en la lista quedaba en un azul fuerte, y la hora y el comienzo del texto apenas se leían sobre él. Ahora la fila elegida recibe un tono suave del color de la marca, con el texto en su color de siempre. Lo mismo vale para las opciones elegidas en grupos de botones y en las pestañas.
- El título "Quark Notes" de la barra lateral se partía en dos líneas, apretado por los botones de herramientas. Las herramientas ahora van en su propia línea, justo debajo del título.
- Con una nota larga abierta, el pie de la barra lateral, con "Sincronizado" y la Papelera, se salía por la parte de abajo de la ventana. Las tres columnas ahora quedan siempre dentro de la ventana, y solo la nota se desplaza.
- En Contactos y dispositivos, después de elegir Dispositivos, el marcador de la pestaña seguía en Contactos. Ahora acompaña a la pestaña abierta.
- El aviso de nota de solo lectura usaba el rojo de los errores. Ahora usa el índigo de los avisos informativos.

### v0.4.2: Material Web, parte 2

**Ajustes**

- Fase 12 del plan, terminada: MUI y Emotion salieron del proyecto. Los avisos cortos, las ayudas al pasar el ratón, las alertas y el contador de invitaciones ahora son componentes propios, dibujados con los colores y formas de Material 3, y el diseño de las pantallas usa CSS simple sobre esos mismos tokens.
- La app pesa un poco menos al descargarla: sumando JavaScript y CSS comprimidos, el paquete bajó de 517,9 kB a 510,4 kB.
- Las ayudas al pasar el ratón también aparecen cuando el foco llega con el teclado y se cierran con Esc; el aviso corto espera mientras el ratón o el foco están sobre él.

**Bugs**

- Dos pruebas simulaban el renderizado de la nota sin el campo de estilos que la app espera. En el CI, cuando la respuesta simulada llegaba antes del final de la prueba, la vista previa fallaba. Las pruebas ahora envían la respuesta completa.
- El nombre de un contacto ya no desaparece si se escribe justo cuando se abre la lista de contactos.
- El aviso en la parte inferior de la ventana ya no desaparece mientras el foco del teclado está en él, ni se queda abierto después de volver a mostrarse.
- Las pistas de los botones ahora también las leen los lectores de pantalla, como la explicación de "Compactar historial".

### v0.4.1: Material Web, parte 1

**Ajustes**

- Fase 12 del plan, primera parte: los botones, campos, ventanas, menús, listas, interruptores y pestañas de la app ahora son los componentes oficiales de Material 3 (Material Web), en lugar de los de MUI. Los colores claros y oscuros salen de las reglas de Material 3 y los iconos van incluidos en la app, sin descargar nada.
- Los avisos cortos, las ayudas al pasar el ratón y el diseño todavía usan MUI; cambian en la segunda parte, que también quita MUI del proyecto.

**Bugs**

- El lector de pantalla ahora anuncia las pestañas como pestañas, cuenta los elementos de las listas, llama al editor "Texto da nota" y al tablero de dibujo "Quadro". Antes, algunos de estos elementos no tenían nombre ni papel.
- El micrófono y las herramientas del tablero ya no parecen encendidos cuando la acción no ocurrió (por ejemplo, cuando aún no hay modelo de voz).
- Enter en un campo de una línea vuelve a enviar el formulario, como antes del cambio: desbloquear la bóveda, crearla, renombrar y cambiar la contraseña. Con el botón de enviar desactivado, Enter no hace nada, y Enter en el botón de mostrar la contraseña solo muestra la contraseña.
- Un interruptor, un selector, una pestaña o un filtro que la app rechaza vuelve al estado correcto al instante, en lugar de seguir mostrando la opción rechazada.
- El panel **Funções** pone el cursor en la búsqueda desde la primera vez que se abre, y elegir una función deja el cursor en el texto, no en el botón.
- Las carpetas con subcarpetas se abren y cierran con el teclado: flecha derecha abre, flecha izquierda cierra, y el lector de pantalla dice si la carpeta está abierta.

### v0.4.0: pregunta a tus notas

**Ajustes**

- Fase 4 del plan: el botón **Pergunte às notas** (Pregunta a tus notas), en la barra lateral, responde preguntas con lo que está en tus notas, y cada parte de la respuesta lleva un número, como [1], que abre la nota de donde salió. Cuando las notas no tienen la respuesta, lo dice en lugar de inventarla.
- Responde un modelo de lenguaje que corre en esta computadora (Qwen3, licencia Apache-2.0), mediante el llama-server de llama.cpp (MIT), que viene con la app. La primera vez, la ventana mide la memoria de la computadora, recomienda uno de tres modelos (Mínimo, Ligero y Completo, de 1,8 GB a 5 GB) y descarga el elegido desde un commit fijado, comprobando su SHA-256 antes de usarlo.
- El modelo nunca recorre la bóveda: la app elige antes hasta seis fragmentos (unos 3.000 tokens), uniendo la búsqueda por palabra y la búsqueda por sentido, y solo esos fragmentos llegan al modelo, junto con tus recuerdos y los últimos intercambios de la conversación abierta. Las notas en la papelera nunca entran, y una nota larga no ocupa más de tres lugares.
- El servidor del modelo no abre ningún puerto de red: atiende en un socket Unix, dentro de una carpeta nueva en cada ejecución que solo tu usuario puede abrir (0700). Antes de la primera pregunta, la app comprueba con el sistema operativo que quien atiende allí es el mismo proceso que ella inició, y toda llamada exige una contraseña nueva en cada ejecución, guardada solo en memoria (`zeroize`). Por ahora, por eso, la función corre en Linux y macOS. Arranca con la primera pregunta y se va tras 10 minutos sin uso, o en cuanto se cierra la bóveda, llevándose los fragmentos que aún tenía en memoria.
- La respuesta aparece mientras se escribe y se puede interrumpir con **Parar**. Debajo quedan los fragmentos leídos, cada uno con el enlace a su nota.
- Por ahora, el llama-server que viene con la app usa solo el procesador. La versión que usa la tarjeta gráfica (Vulkan) queda como descarga opcional para más adelante.
- CI nueva: un job compila llama-server, descarga el modelo Mínimo y hace 50 preguntas sobre 25 notas de ejemplo dentro de un espacio de red sin internet. Pasa si la nota correcta se cita en al menos el 80 % de ellas, lo que también muestra que nada tuvo que salir de la máquina.
- Correcciones de la revisión: la app comprueba que quien atiende en el socket Unix del servidor es su propio llama-server (debe repetir un nombre aleatorio dado al arrancar), y no otro programa en su lugar; cerrar la bóveda en medio de una respuesta la corta al instante; cerrar la ventana detiene la pregunta; una nota editada después de indexada no se cita con su texto viejo; una descarga que deja de enviar datos se rinde a los 60 segundos en vez de colgarse; un enlace como `[1](https://…)` no se vuelve cita; el modelo que no se pudo borrar del disco sigue elegido; y el archivo del modelo se comprueba por su SHA-256 antes de cargarlo.
- Los tres modelos quedaron fijados en un commit y un SHA-256, y la CI comprueba el archivo descargado. En la evaluación del 1 de diciembre de 2026, el modelo Mínimo citó la nota correcta en 47 de las 50 preguntas (94%).
- llama-server se compila con las instrucciones del procesador enumeradas una a una (AVX2, FMA, F16C, BMI2), y la app avisa antes de intentarlo cuando el procesador no las tiene, en vez de cerrarse con "instrucción ilegal".
- Segunda ronda de la revisión: una pregunta hecha en el instante en que la bóveda se bloquea ya no se ejecuta después de desbloquearla; la respuesta final que vuelve a la ventana trae solo los números de las citas (el texto y los fragmentos llegan por eventos, que el bloqueo corta); el archivo del modelo se verifica por SHA-256 antes de cada arranque del servidor; y bloquear la bóveda mata el proceso del modelo al instante, incluso a mitad de una respuesta. Bloquear mientras el modelo aún carga también mata el proceso. Cancelar una descarga ahora siempre gana, aunque llegue junto con un error, con el fin del archivo o en el último paso, y la lectura que quedó atrás termina sola en 60 segundos.
- Tercera ronda de la revisión: una marca de cita con una parte inválida, como `[0-3]` o `[1,3-2]`, queda como texto en la ventana entera, igual que lo que la app usa para la lista de fuentes; quitar un modelo mientras se elige otro ya no borra la nueva elección; el error de un arranque descartado (bóveda bloqueada, modelo cambiado) ya no queda pegado en la ventana; y el script que compila llama-server se niega a borrar una carpeta indicada por `LLAMA_SRC` fuera de la carpeta `target/`, para no llevarse el clon de alguien, ni siquiera a través de un enlace dentro de `target/`; y un número demasiado grande en una marca de cita ya no congela la ventana, y un número grande que la app todavía lee, pero que pasa de la última fuente, cae solo sin borrar el resto de la marca.
- Cuarta ronda de la revisión: quitar el modelo elegido pasó a ser un paso que se deshace (el archivo se aparta, se guarda la elección vacía y solo entonces se borra el archivo; si guardar falla, el archivo vuelve y la elección se queda; y si la app se cierra a mitad, el modelo vuelve a su lugar la próxima vez que se abre; si ni eso funciona, la ventana avisa y lo intenta de nuevo cada vez que se abre la pantalla); el aviso de "listo" sale en el mismo paso que instala el servidor, así que un bloqueo justo después no deja a la ventana creyendo que un servidor detenido está listo; una marca con espacios dentro, como `[ 1 ]`, se vuelve cita en la ventana como ya contaba la app, y una con signo, como `[+1]`, queda como texto en ambos lados; y Detener cierra la conexión con el servidor al instante, en lugar de dejarla abierta hasta la siguiente pregunta.
- Canal privado del servidor del modelo: antes escuchaba en un puerto de 127.0.0.1, y cualquier programa del ordenador, incluso de otro usuario, podía intentar ocupar ese puerto en su lugar o llamar a él. Ahora atiende en un socket Unix dentro de una carpeta 0700 creada en el momento, la app comprueba a través del sistema operativo, en cada conexión que lleva la contraseña o un fragmento, antes de enviar un solo byte, que al otro lado está el proceso que ella misma inició, y el servidor arranca con el entorno vacío, recibiendo solo el nombre; la contraseña llega por una tubería (pipe) que lee una vez al empezar, y no queda guardada donde otros programas leen. Es como cambiar una sala con número en la puerta, que cualquiera en el edificio puede buscar, por un cuarto cuya única llave está en tu bolsillo, y aun así mirar la cara de quien está dentro cada vez que se abre la puerta: si alguien cambia el archivo del socket después de que el servidor arrancó, la siguiente conexión encuentra al impostor y la app cuelga sin entregar la contraseña ni un pasaje. En Linux, la app también pide al sistema que ningún otro programa, ni siquiera de tu propio usuario, mire su memoria, donde vive la clave de la bóveda. Solo el sondeo del arranque, un `GET /health` fijo que no lleva nada secreto, va sin esa comprobación. Lo que queda fuera de la protección de la app es la memoria del propio servidor, que recibe la contraseña y los fragmentos y que la app no puede cerrar: otro programa tuyo puede mirarla donde el sistema deja que un programa inspeccione a otro (Ubuntu no lo deja, por defecto), y lo que un programa malicioso que corra como tú ya puede hacer de todos modos, como cambiar archivos o registrar teclas; eso ninguna app lo impide.
- Plan: entra la fase 12, el cambio de MUI por Material Web (los componentes oficiales de Material 3), después de esta fase.

### v0.3.1: voz local

**Ajustes**

- Fase 3 del plan: dictado y transcripción con Whisper funcionando en esta computadora. El botón de micrófono en la barra de la nota graba mientras hablas, y el texto de cada frase entra en el cursor en cuanto haces una pausa. El botón de al lado transcribe un archivo de audio (WAV, MP3, M4A, AAC, OGG o FLAC, hasta una hora) y pone el texto en la nota con la hora de cada tramo, como `[01:24] acordamos la entrega`.
- La ventana **Voz**, en la barra lateral, ofrece tres modelos (Ligero, Equilibrado y Preciso, de unos 60 MB a 570 MB) y el idioma del habla. Cada modelo se descarga una vez y se comprueba con el SHA-256 fijado en el código, y un detector de voz (Silero) evita que Whisper invente frases en el silencio. Las frases que Whisper suele inventar, como "Gracias por ver el video", se descartan cuando son todo lo que oyó, igual que sus notas de sonido, como "[Ruido de fondo]" o "(risas)".
- El sonido nunca va al disco: el micrófono y el archivo se leen en memoria, se convierten a 16 kHz y se borran (`zeroize`) en cuanto se vuelven texto. Guardar el audio dentro de la nota queda para cuando la app tenga adjuntos cifrados.
- En macOS, el sistema pide el permiso del micrófono con un aviso que explica este uso.
- La fase 11 entró en el [plan de madurez](docs/PLANO-DE-MATURIDADE.md#fase-11--modelos-tipos-de-nota-e-agentes-de-ia) (en portugués): plantillas de página (planner, storyboard, Cornell, kanban y otras), nuevos tipos de nota (código, tabla, Mermaid, mapa mental, panel), IA en la escritura y un servidor MCP con CLI para agentes como Cursor, Claude Code y Codex.
- La fase 10 (auditoría de la criptografía) incluye ahora la preparación poscuántica, según los principios de la [declaración 1 del CIRG](https://cirg.org/statements/1/): sobres de compartir híbridos X25519 + ML-KEM-1024, firmas Ed25519 + ML-DSA-87, un identificador de algoritmo en cada formato para cambiar de esquema por rotación de época, y una reserva de otra familia (SLH-DSA).
- Guía de diseño para quien trabaja en la app: la skill [Material 3 Expressive](.claude/skills/material-expressive-skill/SKILL.md) (licencia MIT) está en `.claude/skills/`. Claude Code la carga solo cuando el trabajo toca la interfaz, y orienta colores, tipografía, forma, movimiento, estados y accesibilidad. Como la app usa Material Web, entra por los tokens `--md-sys-*` ([origen y uso](.claude/skills/material-expressive-skill/ORIGEM.md), en portugués).
- Correcciones de la revisión: el texto dictado entra en un párrafo propio cuando el cursor está al final de un bloque, y no entra en una nota abierta solo para lectura (la app avisa en vez de perderlo); cerrar la nota durante el dictado detiene la grabación; un fallo en el último fragmento ya no borra lo que se había transcrito; cambiar de modelo dos veces seguidas ya no deja ganar a una carga vieja; una descarga interrumpida no deja un archivo a medias en el disco; y "música" o "risas" dictadas a propósito se quedan en el texto, solo la nota de sonido entre corchetes se descarta; y un archivo que solo tiene zumbido o silencio se rechaza en vez de convertirse en una frase inventada.
- El motor de voz (whisper.cpp) se compila ahora para una base de procesador portátil (AVX2) en vez de solo para la máquina que compila; antes, la app generada en una máquina más nueva podía cerrarse con "instrucción ilegal" en un ordenador más antiguo, como pasó en la CI.

### v0.3.0: búsqueda por sentido

**Ajustes**

- Fase 2 del plan: la búsqueda encuentra notas por su sentido, no solo por las palabras. "Hipertensión" encuentra la nota que habla de "presión alta". El botón **Busca por sentido**, arriba en la barra lateral, descarga el modelo una vez (multilingual-e5-small, licencia MIT, unos 490 MB), comprueba cada archivo con el SHA-256 fijado en el código y activa la búsqueda. Los resultados hallados solo por sentido llevan la etiqueta "por sentido".
- El modelo se ejecuta en este ordenador, en Rust puro (candle). Los fragmentos y los vectores quedan dentro del baúl SQLCipher, cifrados como las notas; una prueba comprueba que ni el texto ni los números aparecen legibles en el archivo.
- Las notas se indexan en segundo plano, por lotes, solo las que cambiaron. El baúl queda ocupado como mucho decenas de milisegundos cada vez (53 ms en la prueba con 10 000 notas), así que la interfaz no se congela. Una nota editada mientras se indexaba nunca recibe vectores viejos: vuelve a la cola.
- La barra de búsqueda une la lista por palabras y la lista por sentido con *reciprocal rank fusion*: una nota arriba en ambas sale primero, y una hallada solo por sentido también aparece.
- Cambio respecto al plan: en lugar de fastembed con ONNX y sqlite-vec, el modelo corre en candle y los vectores van en una tabla común, comparados uno a uno en Rust. El proyecto prohíbe código `unsafe` y extensiones en C cargadas en SQLite; comparar uno a uno es exacto y tarda pocos milisegundos al tamaño de un baúl personal. El adaptador de Rig pasa a la fase 4.
- CI nueva: un job descarga el modelo en la revisión fijada, comprueba los hashes y prueba la búsqueda por sinónimo con el modelo real.
- Plan: se suma la fase 10, una auditoría del cifrado de extremo a extremo después de la pestaña Científico, con una prueba que busca texto en claro en todo lo que sale del equipo y una pantalla que muestra lo que recibe el servidor.
- Correcciones de la revisión: la lista por sentido deja fuera las notas de la papelera antes de ordenar, así que una nota larga borrada ya no empuja fuera a una nota viva; borrar una nota para siempre también quita sus vectores de la memoria; un modelo que termina de cargar después de borrarse se descarta; si la preferencia no se puede guardar, la app lo avisa en lugar de decir que salió bien; y un error de descarga desaparece de la ventana cuando el nuevo intento funciona.

### v0.2.9: entorno de prueba y README en cuatro idiomas

**Ajustes**

- Fase 0 del plan: Dockerfile del servidor de sincronización y un compose con Postgres en `deploy/`, con los pasos para levantarlo en Dokploy en un VPS ([deploy/README.md](deploy/README.md), en portugués). El servidor y la base de datos arrancan sanos y las notas se guardan en Postgres.
- Fase 1 del plan: este README en [inglés](README.en.md), español y [chino](README.zh-CN.md), con una barra de idiomas arriba. El portugués sigue siendo la referencia.
- Fase 9 en el plan: la pestaña Científico, después de las fases de IA, con ficha y resumen estructurado de artículos por la IA local, iconos abiertos (MIT, ISC y CC0) y colores en las carpetas, y portadas hechas en Quarkdown.
- CI nueva: construye la imagen del servidor y levanta el compose en cada cambio del servidor, y avisa (sin fallar) cuando el README en portugués cambia y las traducciones se quedan atrás.

### v0.2.8: plan de madurez

**Ajustes**

- Nuevo [plan de madurez](docs/PLANO-DE-MATURIDADE.md) (en portugués): el camino en nueve fases hasta que la app esté lista para abrirse, con entorno de pruebas en una VPS, README en inglés, español y chino, búsqueda semántica, voz local con Whisper, preguntas a las notas, memoria del agente, app en cuatro idiomas y una barrera de apertura.
- Dos diagramas nuevos: la arquitectura de la IA local (`docs/diagrams/ia-local.png`) y el mapa de las fases (`docs/diagrams/plano-maturidade.png`).
- Solo documentación: ningún código de la app cambió en esta versión.

### v0.2.7: vitrina del repositorio

**Ajustes**

- Badges en la parte superior del README: estado de la CI y de la verificación de seguridad, versión, licencias, conocimiento cero y las tecnologías principales, más una línea de atajos.
- Documentos estándar de GitHub: `CONTRIBUTING.md`, `SECURITY.md`, `SUPPORT.md`, `CODE_OF_CONDUCT.md` y `CHANGELOG.md`, presentados en la sección [Contribuir, seguridad y soporte](#contribuir-seguridad-y-soporte).
- Formularios de issue para bug y mejora (sin issue en blanco, con el camino del reporte privado de seguridad), plantilla de pull request con lista de verificación y `CODEOWNERS`.

### v0.2.6: la contraseña sigue funcionando después de una frase nueva

**Errores**

- Generar una frase de recuperación nueva hacía que la contraseña dejara de abrir la bóveda: la contraseña está atada a la versión del encabezado, y la frase nueva subía la versión sin volver a atar la contraseña. Ahora generar la frase pide la contraseña actual y la ata a la versión nueva. Una contraseña incorrecta se rechaza antes de grabar nada y cuenta para la misma espera de la puerta de entrada. Ningún botón de la app usaba todavía esa función, así que ninguna bóveda se vio afectada.

### v0.2.5: hallazgos antiguos de Semgrep y de la revisión automática

El primer escaneo completo en GitHub encontró dos puntos que ya estaban en `main` antes del plugin de seguridad, y la revisión automática de este PR encontró cuatro más en el código de la v0.2.3 y de la v0.2.4.

**Errores**

- La app buscaba el motor de Quarkdown en tres lugares, incluso en una variable de entorno y en una carpeta de desarrollo, aun en el build de producción. Ahora el build de producción solo usa el motor que el instalador pone junto a la app; los otros dos caminos quedan solo en el build de desarrollo.
- El ejemplo que genera la bóveda de las capturas lee la carpeta de salida desde la línea de comandos. Es un uso legítimo, sin decisión de seguridad; quedó marcado con el motivo, para que Semgrep no lo vuelva a señalar.
- Detrás de un proxy, el servidor leía el primer campo del encabezado de dirección, que el propio cliente puede escribir. Así se podía cambiar de dirección en cada solicitud y escapar de los límites de inicio de sesión y de conexión. Ahora vale solo el último campo, el que agrega el proxy.
- Con la bóveda abierta en dos ventanas, la ventana abierta primero todavía aceptaba la contraseña antigua para cambiar de contraseña, y sobrescribía el cambio hecho en la otra. Ahora el cambio verifica la contraseña contra el encabezado que está en el disco y se construye sobre él.
- La barrera local pasaba como "sin parámetros de prueba" cuando `cargo tree` fallaba. Ahora la falla de `cargo tree` hace caer la barrera.
- La prueba de que las frases de recuperación incorrectas cuentan para la espera usaba una frase inválida, que ni siquiera llega a contar. Ahora usa una frase válida de otra bóveda y verifica que la espera empiece.

### v0.2.4: prueba de penetración y seguridad en GitHub

**Ajustes**

- Prueba de penetración de la criptografía y del servidor de sincronización: 32 pruebas de ataque (manipulación, repetición, regreso de un encabezado antiguo, degradación de Argon2, sobres y épocas falsificados, inicios de sesión repetidos, tramas hostiles), todas bloqueadas. Detalles en [Prueba de penetración](#prueba-de-penetración).
- Los tres escáneres ahora también se ejecutan en GitHub, en cada pull request, en `main` y cada lunes.
- La barrera verifica que el parámetro de prueba de Argon2 no entre en el build de la app ni en el del servidor.

**Errores**

- El escaneo del historial con TruffleHog fallaba cuando el repositorio era un worktree de git. Ahora monta la base común de git.

**Quedó para después**

- Ejecutar Semgrep y Trivy desde aquí: Docker Hub se negó a descargar las imágenes (límite de descargas). El primer escaneo completo sale por el workflow de GitHub.

### v0.2.3: plugin de seguridad y capturas del acceso

**Ajustes**

- Tres verificaciones de seguridad como hooks de git, cada una en un contenedor con versión fija: TruffleHog busca secretos en el commit, Semgrep busca código peligroso y Trivy busca dependencias con fallas conocidas en el push. Detalles en [Verificación de seguridad](#verificación-de-seguridad).
- README con capturas reales de las pantallas nuevas de acceso: contraseña débil, contraseña buena, cambio de contraseña y espera después de errores.

**Errores**

- El medidor de fuerza de la contraseña se subía encima de la pista cuando esta ocupaba tres líneas. Ahora queda justo debajo de la pista.
- El inicio de sesión de la v0.2.2 se había fusionado en la rama de las correcciones, y no en `main`. Este PR lo lleva a `main`.
- Una contraseña débil escrita con letras de ancho completo (como ｐａｓｓｗｏｒｄ) pasaba la puntuación de fuerza, pero se convertía en la contraseña común al abrir la bóveda. Ahora la puntuación se le da a la contraseña ya normalizada (NFKC), igual a la que deriva la clave.
- Si el reloj de la computadora retrocedía durante la espera, la espera volvía a empezar desde cero y podía durar más de lo debido. Ahora cuenta a partir de la nueva hora sin pasarse del tiempo restante.
- Dos intentos incorrectos al mismo tiempo podían contar como uno solo. Ahora entran en cola y todos cuentan.
- En el servidor, una avalancha de direcciones nuevas hacía que el limitador recorriera toda la tabla en cada conexión. Ahora la recorre como máximo una vez cada 10 segundos.
- Si la app no lograba evaluar la contraseña, la pantalla la daba por buena. Ahora muestra que no lo logró, mantiene el botón bloqueado y vuelve a intentarlo sola.
- La pantalla guardaba una copia de la contraseña después de borrar el campo. Ahora la descarta.

### v0.2.2: acceso robusto a la bóveda

**Ajustes**

- Contraseña nueva con al menos 12 caracteres y fuerza mínima 3 de 4 (zxcvbn), con un medidor en pantalla que usa la misma regla que Rust.
- Botón para mostrar y ocultar la contraseña, y autocompletado correcto (contraseña nueva o actual) para gestores de contraseñas.
- Después de 5 errores en la contraseña o en las 24 palabras, una espera que se duplica de 30 s a 15 min y sobrevive a reiniciar la app.
- Cambiar la contraseña desde el menú lateral, pidiendo la actual; las 24 palabras siguen siendo las mismas.
- En el servidor, límites por dirección para conexiones, inicios de sesión con firma falsa, cuentas nuevas y búsquedas de vínculo.

**Errores**

- Una advertencia de clippy en una prueba del núcleo rompía la barrera local.

### v0.2.1: correcciones de la revisión del PR #2

**En el dispositivo**

- Una revocación llegaba y se perdía si la nota estaba fuera de los objetivos activos. Ahora queda marcada de todos modos.
- Las ediciones que no podían salir (nota de solo lectura, atrapada detrás de una clave nueva, no seguida) ocupaban el lote y trababan las de otras notas. Ahora la cola se lee por páginas y solo cuenta lo que de verdad sale.
- Quitar a un miembro, generar la clave nueva y encolar la época se volvieron una sola operación: o ocurre todo, o nada.
- Aceptar una invitación graba la nota, la clave y el dueño juntos, en una transacción. Antes, una falla a la mitad dejaba una nota compartida sin dueño, que pasaba por nota tuya.
- Un nuevo intento de aceptar una invitación ahora rehace también la entrada de la nota en el índice, por si esa fue la parte que falló.
- La invitación y la respuesta se marcan juntas, al final de la aceptación.
- Una nota de solo lectura ya no acepta importación.
- Compartir o compactar que fallan devuelven las ediciones que habían reservado; compactar rechaza una nota inexistente.
- Las invitaciones antiguas (protocolo 1) vuelven a abrirse; el contexto de las nuevas sigue cubierto por la firma.

**En el servidor**

- El aviso de revocación pasa a escucharse antes de que el dispositivo se registre; si el canal se retrasa o se cierra, la sesión cae (falla cerrado).
- La comprobación de escritura y la grabación ocurren en el mismo turno del documento que `Grant` y `Revoke`, sin hueco para un cambio de rol en medio.
- El rechazo de una escritura se envía después de liberar ese turno. Antes, un cliente que no leía las respuestas podía retener el documento para todos.
- Al suscribirse a un documento, el canal en vivo y la lectura de acceso ocurren en el mismo turno del documento. Antes, revocar y devolver el acceso en ese intervalo podía cortar las actualizaciones en vivo.
- Los canales de invitaciones y de cuenta se suscriben con el mapa bloqueado, sin carrera con la limpieza periódica.

**Quedó para después, a propósito**

- El recorrido de las ediciones pendientes vuelve a empezar desde el inicio en cada ciclo. Solo estorba con más de 16 mil ediciones atascadas delante de una que puede salir; un cursor que dé la vuelta lo resolvería, a costa de enviar ediciones de una nota fuera de orden.

## Quark Notes vs. otras apps

Comparamos 15 apps en noviembre de 2026, leyendo las páginas oficiales, la documentación
y los repositorios de cada una. "S" es sí, "P" es parcial, "N" es no y "?" es algo
que no pudimos confirmar.

| App | Offline | E2EE | Comparte con E2EE | Pizarra | Documento programable | Sync propio | Código abierto | IA | Voz |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| **Quark Notes** | **S** | **S (por defecto)** | **S, por nota y con roles** | **S** | **S (Quarkdown)** | **S** | P (motor GPLv3) | planeado | planeado |
| Obsidian | S | Opcional (Sync de pago) | ? | S (Canvas) | P (plugins) | N | N | solo plugins | ? |
| Notion | P | N | N | N | P (bases de datos) | N | N | S | S (plan Business) |
| Bear | S | Opcional, por nota | N | N | N | N | N | vía MCP (Mac) | ? |
| Logseq (DB) | S | Opcional | S (beta) | S | P (consultas) | S | S (AGPL-3.0) | ? | ? |
| Anytype | S | S (por defecto) | S, por espacio completo | ? | P (tipos y bloques) | S | P (fuente disponible) | ? | ? |
| AFFiNE | S | N | N | S | P | S | P (editor MIT) | S (de pago) | ? |
| AppFlowy | S | N | N | N | P | S | P (clientes AGPL) | S (incluso Ollama) | ? |
| Standard Notes | S | S (por defecto) | ? | N | N | S | S (AGPL-3.0) | N | ? |
| Joplin | S | Opcional | S, sin tiempo real | N | P (Markdown y matemáticas) | S | S | S (beta, con Ollama) | ? |
| Notesnook | S | S (por defecto) | N | N | N | S | S (GPLv3) | ? | ? |
| SiYuan | S | S (nube oficial) | N | ? | P (SQL integrado) | P | S (AGPL-3.0) | S (clave propia) | ? |
| Heptabase | P | N | N | S | N | N | N | S | S (vía OpenAI) |
| Craft | P | ? | ? | S | N | N | N | S | ? |
| Typst (web) | N | N | N | N | S | P (on-premises de pago) | P (compilador) | ? | ? |

**Lo que muestra la tabla.** Solo Anytype y Logseq reúnen offline, E2EE que cubre el
uso compartido y sync propio. Ninguno de los quince suma eso a un documento
programable y a una pizarra nativa, y ahí es donde se posiciona Quark Notes. Otro
diferencial es la granularidad: Anytype comparte el espacio completo, mientras que
aquí cada nota tiene su clave, sus miembros y sus roles.

**Dónde van adelante los demás,** y lo que eso le enseña al roadmap:

- **Backlinks y grafo** (Logseq, Heptabase, SiYuan) son la base de quien organiza conocimiento.
- **Historial de versiones visible** (Obsidian Sync, AFFiNE, Heptabase). Loro ya guarda ese historial; falta la pantalla.
- **Apps móviles y web clipper** (casi todas) son la principal puerta de entrada de contenido.
- **Publicación en la web** (Joplin, Logseq, Notesnook) para mostrar una nota a quien no usa la app.
- **IA y MCP** se volvieron estándar en 2026 (Notion, Joplin, Bear, Heptabase, Craft), casi siempre en la nube y sin E2EE.

<details>
<summary>Fuentes de la comparación</summary>

Obsidian: [sync](https://obsidian.md/sync), [licencia](https://obsidian.md/license), [canvas](https://help.obsidian.md/plugins/canvas) ·
Notion: [offline](https://www.notion.com/help/guides/working-offline-in-notion-everything-you-need-to-know), [precios](https://www.notion.com/pricing), [seguridad](https://www.notion.com/security) ·
Bear: [sitio](https://bear.app/), [foro](https://community.bear.app/t/bear-web-is-almost-here-and-bear-pro-is-getting-a-new-price/20115) ·
Logseq: [versión DB](https://raw.githubusercontent.com/logseq/docs/master/db-version.md), [changelog](https://discuss.logseq.com/t/logseq-db-changelog/30013/33), [repositorio](https://github.com/logseq/logseq) ·
Anytype: [colaboración](https://doc.anytype.io/anytype/collaborate/collaboration), [FAQ](https://anytype.io/faq/), [repositorio](https://github.com/anyproto/anytype-ts/) ·
AFFiNE: [precios](https://affine.pro/pricing), [repositorio](https://github.com/toeverything/AFFiNE) ·
AppFlowy: [repositorio](https://github.com/AppFlowy-IO/AppFlowy), [IA local](https://appflowy.com/guide/appflowy-local-ai-ollama) ·
Standard Notes: [planes](https://standardnotes.com/plans), [repositorio](https://github.com/standardnotes/app) ·
Joplin: [novedades de la 3.7](https://discourse.joplinapp.org/t/whats-new-in-joplin-3-7/50794), [planes](https://joplinapp.org/plans/) ·
Notesnook: [cómo funciona el sync](https://notesnook.com/help/sync/how-sync-works), [precios](https://notesnook.com/pricing) ·
SiYuan: [repositorio](https://github.com/siyuan-note/siyuan/) ·
Heptabase: [planes](https://support.heptabase.com/en/articles/12990121-plans-and-pricing), [privacidad](https://heptabase.com/privacy_policy) ·
Craft: [offline](https://support.craft.do/en/introduction/offline), [asistente](https://www.craft.do/assistant) ·
Typst: [código abierto](https://typst.app/open-source/), [precios](https://typst.app/pricing/), [web app](https://typst.app/docs/web-app/) ·
Quarto (referencia de documento programable, sin sync): [repositorio](https://github.com/quarto-dev/quarto-cli).

</details>

## Próximos pasos

El camino completo hasta que la app esté madura para abrirse está en el
[plan de madurez](docs/PLANO-DE-MATURIDADE.md), en dieciocho fases (de la 0 a la 17) que entregan,
cada una, algo que funciona por sí solo. Una de ellas, la fase 9, trae la pestaña **Científico**: una
biblioteca de artículos en la que la IA local completa los metadatos y un resumen
estructurado (PICOT u otro marco adecuado), con carpetas personalizadas con iconos y
colores y portadas hechas en Quarkdown.

![Fases del plan de madurez](docs/diagrams/plano-maturidade.png)

La próxima frontera es una **capa de IA que respeta el conocimiento cero**: lo
predeterminado es ejecutar todo en el dispositivo, y la nube solo entra si tú la activas.

![Capa de IA planeada](docs/diagrams/camada-ia.png)

La idea central es tratar al agente como **un colaborador más del CRDT**. Así
como Bia y Caio editan la misma nota sin pisarse, el agente escribe
a través de Loro: cada cambio entra en el historial, puede deshacerse con Ctrl+Z y
se sincroniza cifrado como cualquier otra edición.

### 1. Agentes con Rig

- **[`rig`](https://github.com/0xPlaygrounds/rig) 0.47** como orquestador: agentes con herramientas tipadas, streaming y más de 20 proveedores, entre ellos **Ollama** y **llama.cpp** para modelos locales. La nube opcional (Anthropic, con la clave de la propia persona) habla directo con la API, con el mismo cliente HTTP de las descargas.
- Las herramientas del agente son funciones Rust del propio núcleo (leer nota, insertar fragmento, crear elemento en la pizarra, buscar), y no acceso libre al disco.
- Un servidor **MCP** (`rig-rmcp`, sobre `rmcp`) para que agentes externos usen la bóveda, siempre con el permiso de quien tiene la bóveda abierta.
- Precaución registrada: Rig todavía es pre-1.0 y rompe la API entre versiones, así que queda detrás de un trait nuestro.
- Hecho en la v0.4.0: el proveedor llama.cpp de Rig responde las preguntas a tus notas, detrás del trait `Llm` del crate `qn-ask`. Falta el agente con herramientas.

### 2. Escritura inteligente por voz

El dictado y la transcripción de audio locales ya están en la app desde la v0.3.1. Falta conectar la voz con las preguntas de la fase 4 y con el paso de pulir.

- Transcripción local con **[`whisper-rs`](https://github.com/tazz4843/whisper-rs)** (whisper.cpp). El modelo `small` ocupa cerca de 466 MiB y cubre bien el portugués de Brasil.
- Alternativa más ligera con **Parakeet TDT 0.6B v3** vía `parakeet-rs` o `transcribe-rs`. Salvedad: fue entrenado en portugués europeo, así que el acento brasileño debe medirse antes de convertirse en el predeterminado.
- El flujo es "dictar, transcribir, pulir": el texto crudo entra en la nota y el agente propone la versión revisada como una sugerencia que aceptas o rechazas.

### 3. Agente creador de gráficos en la pizarra

- El modelo no dibuja píxeles ni HTML. Emite **acciones tipadas** (crear forma, conectar, alinear, agrupar) que `qn-canvas` valida antes de aplicar, en el mismo espíritu del agent starter kit de tldraw.
- Para diagramas, el modelo puede emitir Mermaid, que se convierte en elementos editables, como en el "texto a diagrama" de Excalidraw, con un bucle de reparación cuando la sintaxis falla.
- Una imagen del área visible entra solo como contexto, y la fuente de verdad es el JSON de las formas.

### 4. Búsqueda semántica y citas

- Embeddings locales con **[`fastembed`](https://github.com/Anush008/fastembed-rs) 7.8** y modelos multilingües (multilingual-e5, bge-m3), con el índice guardado dentro de la bóveda cifrada.
- Citas con **[`hayagriva`](https://github.com/typst/hayagriva)** (BibTeX, YAML y más de 2600 estilos CSL) e importación desde Zotero por la API local o por la Web API.

### Otras funcionalidades que sugiere la investigación

| Funcionalidad | Por qué importa | Encaje en la arquitectura |
|---|---|---|
| Backlinks y grafo | Base de quien organiza conocimiento | Índice local derivado del CRDT |
| Línea de tiempo de versiones | Recuperar lo que se borró | Loro ya guarda el historial |
| Comentarios en hilo | Revisión entre editor y lector | Comentarios como otro documento CRDT de la nota |
| Adjuntos cifrados y anotación de PDF | Lectura científica | Clave por archivo, como las notas |
| Flashcards con repetición espaciada | Estudio (por ejemplo, medicina) | Tarjetas generadas a partir de las notas |
| Publicación en la web | Mostrar una nota a quien no usa la app | Exporta HTML del motor y publica por enlace |
| App móvil y web clipper | Capturar en el celular y en el navegador | Tauri 2 ya soporta móvil |
| Espejo en Markdown y PDF paginado | No atar a nadie a un formato cerrado | Exportación mediante el motor |

## Cómo ejecutarlo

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

**Entorno de prueba en un VPS:** el servidor de sincronización con Postgres, en contenedor, está en [deploy/README.md](deploy/README.md) (en portugués).

**Bóvedas de demostración** (las mismas de las capturas, contraseña `quark-demo-2026`):

```bash
QN_BIND=127.0.0.1:8787 cargo run -p qn-sync-server &
cargo run -p quark-notes-desktop --example demo_vault -- /tmp/qn-demo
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
(cerca de 180 pruebas), verifica el catálogo del motor contra el frontend, compila la
pizarra en WASM y ejecuta typecheck, lint y las 144 pruebas del frontend. La CI ejecuta la
misma barrera y prueba el servidor contra Postgres y pgrust.

## Verificación de seguridad

Tres escáneres se ejecutan como hooks de git, cada uno en un contenedor con versión fijada
por digest (`scripts/seguranca/versoes.env`), nunca `latest`. Piensa en ellos como tres
porteros: uno revisa lo que entra en el historial, los otros dos revisan lo que se sube.

| Cuándo | Herramienta | Qué busca |
|---|---|---|
| `git commit` | TruffleHog | claves, tokens y contraseñas en lo que está en el stage (sin red, sin probar la credencial encontrada) |
| `git push` | Semgrep | patrones peligrosos en el código nuevo respecto a `main`: reglas del registro para Rust, TypeScript y React, más las del proyecto en `scripts/seguranca/semgrep-local.yml` |
| `git push` | Trivy | dependencias con fallas conocidas (alta o crítica, con corrección disponible) en `Cargo.lock` y `pnpm-lock.yaml`, y configuración insegura |

Los tres son estáticos: leen solo los archivos de este repositorio y nunca acceden a una
dirección publicada. No apuntes ninguno de ellos a producción.

Necesita Docker (o `QN_CONTAINER=podman`). Para activarlo en este clon:

```bash
./scripts/seguranca/ativar.sh
```

Sin Docker en ejecución, el hook falla en lugar de pasar en silencio. Para un push de
emergencia, `QN_SEGURANCA=pular git push` (el aviso aparece en pantalla). Escaneos
completos, a mano:

```bash
./scripts/seguranca/rapido.sh --tudo          # Semgrep y Trivy en todo el repositorio
./scripts/seguranca/segredos.sh --historico   # TruffleHog en todo el historial
```

Los informes (SARIF de Semgrep, JSON de Trivy) quedan en `relatorios/seguranca/`,
fuera de git. Las excepciones de Trivy van en `.trivyignore.yaml`, siempre con motivo y fecha
de vencimiento; un falso positivo de Semgrep se silencia con `// nosemgrep: <id>` y el motivo.

### Los mismos porteros en GitHub

El workflow `seguranca` ejecuta los tres escáneres, en las mismas versiones, en cada pull
request, en cada push a `main` y cada lunes por la mañana (una dependencia antigua también
puede recibir una falla nueva). Quien no activó los hooks, o se saltó uno, pasa por aquí de
todos modos. En el pull request Semgrep mira solo lo que trajo la rama; en `main` y en la ronda
semanal, el repositorio completo. Los informes quedan como artefacto de la ejecución.

### Prueba de penetración

Los escáneres buscan patrones conocidos. La prueba de penetración hace otra cosa: pone
a un atacante de verdad frente a la criptografía y el servidor y verifica que cada
intento falle cerrado, con error y sin pánico. La imagen es la del cerrajero que, en
lugar de leer la especificación de la cerradura, intenta abrirla con una horquilla, una llave falsa y
una palanca.

El atacante imaginado tiene el servidor, la base de datos o la red. Intenta:

| Ataque | Dónde | Resultado |
|---|---|---|
| Cambiar un solo bit de cualquier texto cifrado (nonce, cuerpo, etiqueta), cortar o empalmar bytes | `qn-crypto` | rechazado: la etiqueta Poly1305 no cuadra |
| Mover el contenido de una nota a otra, de un tipo a otro, o de una versión de clave a otra | `qn-crypto` | rechazado: el dato asociado amarra nota, tipo y versión |
| Repetir una actualización en otra nota, o cambiar su encabezado | `qn-crypto` | rechazado; repetir en la misma nota no cambia nada |
| Alterar cualquier campo del encabezado de la bóveda, quitar el MAC o el vínculo del dispositivo | `qn-crypto` | rechazado por la contraseña y por las 24 palabras |
| Servir un encabezado antiguo, que una contraseña filtrada todavía abre, o empalmar partes de él en el nuevo | `qn-crypto` | rechazado: el dispositivo recuerda la generación más alta |
| Degradar Argon2 en el encabezado, o inflarlo para agotar memoria y tiempo | `qn-crypto` | rechazado, sin gastar la memoria |
| Falsificar, redirigir o reetiquetar un sobre de uso compartido; usar una clave X25519 de orden bajo | `qn-crypto` | rechazado: firma Ed25519 y comprobación del secreto |
| Falsificar, empalmar o reetiquetar una época de clave; repetir una época antigua | `qn-crypto` | rechazado; la antigua queda bloqueada por la versión |
| Encontrar secretos en el texto de depuración (`{:?}`) | `qn-crypto` | solo aparece `<redacted>` |
| Volcar miles de bytes aleatorios y JSON hostil en todos los lectores | `qn-crypto` | ningún pánico |
| Repetir un inicio de sesión capturado, firmar para otro servidor, empalmar el dispositivo de uno en el perfil de otro | servidor | rechazado: el desafío es nuevo en cada conexión |
| Enviar comandos antes del inicio de sesión, iniciar sesión dos veces en la misma conexión | servidor | rechazado; cinco errores cierran la conexión |
| Tramas malformadas, CBOR con tamaño absurdo, 200 mil niveles de anidamiento, trama por encima del límite, una ráfaga de basura en 50 conexiones | servidor | la conexión cae, el servidor sigue atendiendo |

Las pruebas están en `crates/qn-crypto/tests/ataques.rs` y
`crates/qn-sync-server/tests/ataques.rs`, se ejecutan en la barrera y, por separado, con:

```bash
./scripts/seguranca/penetracao.sh
```

Todo se ejecuta en memoria y en `127.0.0.1`. Nunca apuntes estas pruebas, ni nada
parecido, al servidor publicado. La barrera también verifica que el parámetro de
prueba que desactiva el piso de Argon2 (`insecure-test-params`) no entre en el build de la
app ni en el del servidor.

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

## Contribuir, seguridad y soporte

El repositorio sigue las convenciones de GitHub: cada tema tiene su archivo, y
GitHub muestra los enlaces en la pestaña de issues y en la de seguridad.

| Archivo | Para qué |
|---|---|
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | Cómo preparar el entorno, ejecutar la barrera y abrir un pull request |
| [`SECURITY.md`](SECURITY.md) (en portugués) | Cómo reportar una falla de seguridad en privado, sin issue pública |
| [`SUPPORT.md`](SUPPORT.md) (en portugués) | Dónde pedir ayuda y qué nunca enviar (contraseña, frase de recuperación) |
| [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) (en portugués) | Cómo nos tratamos en las issues y en los pull requests |
| [`.claude/skills/`](.claude/skills/) | Skills para agentes de IA, como la guía de diseño Material 3 Expressive |
| [`CHANGELOG.md`](CHANGELOG.md) | Índice de las versiones; el detalle está en [Errores y ajustes de las versiones](#errores-y-ajustes-de-las-versiones) |

Las issues se abren por formulario (bug o mejora), y cada pull request trae una
lista de verificación con la barrera, las pruebas y la entrada en el README.

## Licencias

Todo el repositorio es propietario, **excepto** la carpeta `engine/`, que es un
programa separado bajo la GPL-3.0-only (consulta [`engine/LICENSE`](engine/LICENSE)).
La app usa el motor solo como proceso separado, y no se comparte ningún código
entre `engine/` y el resto del repositorio.

El Quarkdown original es de [iamgio/quarkdown](https://github.com/iamgio/quarkdown);
`qd-engine` es una reescritura independiente en Rust, inspirada en él.

La licencia de cada dependencia y de cada modelo que la app descarga está en
[`docs/LICENCAS.md`](docs/LICENCAS.md) (en portugués), generado por `scripts/licencas.py` y comprobado por la barrera de no regresión.
