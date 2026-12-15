<div align="center">

# Quark Notes

**[Português](README.md) · [English](README.en.md) · Español · [简体中文](README.zh-CN.md)**

_Traducido del README en portugués en la versión v0.9.17. Si difieren, la versión en portugués es la referencia._

### Escribe como en un libro, dibuja como en una pizarra y comparte sin entregar la llave.

Una app de notas para quien escribe en serio: documentos con vista previa
tipográfica, pizarra infinita, biblioteca de artículos y una IA que corre en tu
computadora. Todo se cifra en el dispositivo. El servidor solo lleva sobres sellados.

[![ci](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/ci.yml)
[![seguridad](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/seguranca.yml/badge.svg?branch=main)](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/seguranca.yml)
[![versión](https://img.shields.io/badge/versi%C3%B3n-v0.9.17-3949ab?style=flat-square)](CHANGELOG.es.md)
[![licencia](https://img.shields.io/badge/licencia-propietaria-555555?style=flat-square)](#licencias)
[![motor](https://img.shields.io/badge/motor-GPL--3.0-2e7d32?style=flat-square)](engine/LICENSE)
[![conocimiento cero](https://img.shields.io/badge/conocimiento-cero-c62828?style=flat-square&logo=letsencrypt&logoColor=white)](docs/SEGURANCA.es.md)

[![Rust](https://img.shields.io/badge/Rust-000000?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Tauri 2](https://img.shields.io/badge/Tauri-2-24c8db?style=flat-square&logo=tauri&logoColor=white)](https://tauri.app)
[![React 19](https://img.shields.io/badge/React-19-087ea4?style=flat-square&logo=react&logoColor=white)](https://react.dev)
[![Material Web](https://img.shields.io/badge/Material_Web-6750a4?style=flat-square&logo=materialdesign&logoColor=white)](https://material-web.dev)
[![Loro CRDT](https://img.shields.io/badge/Loro-CRDT-ff7a00?style=flat-square)](https://loro.dev)
[![SQLCipher](https://img.shields.io/badge/SQLCipher-003b57?style=flat-square&logo=sqlite&logoColor=white)](https://www.zetetic.net/sqlcipher/)
[![WebAssembly](https://img.shields.io/badge/WebAssembly-654ff0?style=flat-square&logo=webassembly&logoColor=white)](https://webassembly.org)

**[Mira la app](#escribe-documentos-no-solo-texto) · [Empieza ya](#empieza-con-cuatro-comandos) · [Seguridad](docs/SEGURANCA.es.md) · [Novedades](CHANGELOG.es.md) · [Contribuir](#contribuir)**

![Editor con vista previa en vivo](docs/screenshots/02-editor-e-previa.png)

</div>

---

## Tres deseos que suelen pelearse

Las apps de notas suelen obligarte a elegir dos de tres: **escritura bonita**
(Notion, Bear), **privacidad de verdad** (Standard Notes, Notesnook) y
**funcionar sin internet** (Obsidian, Logseq). Quark Notes se queda con los tres.

Piensa en un cuaderno con candado que llevas a todas partes. Funciona sin señal.
Cuando alguien necesita leer una página, le das la llave de esa página, y el
cartero que lleva el cuaderno de un dispositivo a otro nunca ve lo que está escrito.

| 📴 Primero sin conexión | 🔐 Conocimiento cero | 📐 Documento, no solo texto | 🧠 IA en tu dispositivo |
|:---:|:---:|:---:|:---:|
| La bóveda vive en tu computadora. La nube es opcional. | El servidor guarda y reenvía blobs cifrados, sin tener nunca una llave. | Variables, cajas, columnas, tablas y fórmulas en Quarkdown, con vista previa en vivo. | Preguntas, traducción, resumen y dictado corren aquí, sin enviar texto a nadie. |

## Escribe documentos, no solo texto

El editor habla [Quarkdown](https://github.com/iamgio/quarkdown): el Markdown que
ya conoces, más funciones para armar un documento de verdad. No hace falta
memorizar nada; los botones de la barra escriben la sintaxis por ti, y la vista
previa muestra la página terminada mientras escribes.

| | |
|:---:|:---:|
| ![Vista previa tipográfica](docs/screenshots/03-previa.png) | ![Galería de portadas de la nota](docs/screenshots/24-galeria-de-capas.png) |
| **Vista previa.** Cajas, columnas, una tabla, una fórmula y un bucle, dibujados por el motor Quarkdown. | **Portadas.** Cada plantilla ya aparece con los datos de la propia nota; la elegida se vuelve la miniatura de la lista. |

<details>
<summary><b>Crea tu propia plantilla de portada</b></summary>

![Editor de plantilla de portada con vista previa](docs/screenshots/25-editor-de-modelo.png)

Escribe la portada en Quarkdown y mira la vista previa en vivo, con los datos de
esta nota. Un título largo se reduce hasta caber y, si aun así no cabe, se corta
en las líneas que caben, sin ocultar autores ni fecha.

</details>

## Piensa en una pizarra infinita

Junto a las notas hay una pizarra hecha en Rust y compilada a WebAssembly. Se
sincroniza con el mismo mecanismo que las notas, así que dos personas dibujan
juntas sin pisarse.

| | |
|:---:|:---:|
| ![Pizarra infinita](docs/screenshots/04-quadro-branco.png) | ![Organizar la pizarra con palabras](docs/screenshots/20-organizar-quadro.png) |
| **Pizarra.** Formas, flechas y texto, con deshacer y rehacer que respetan lo que llega de otros dispositivos. | **Organizar.** Di con tus palabras qué conectar, alinear o agregar; todo entra de una vez, y Ctrl+Z lo deshace. |
| ![Pegar un diagrama de flujo en Mermaid](docs/screenshots/18-colar-mermaid.png) | ![El diagrama en la pizarra](docs/screenshots/19-diagrama-no-quadro.png) |
| **Diagrama.** Pega un diagrama de flujo en Mermaid, o pide uno a partir de una nota. | **Resultado.** Se convierte en formas que editas como las demás, debajo de lo que ya estaba dibujado. |

## Una IA que no sale de tu computadora

Toda la IA es opcional y corre en esta computadora (llama.cpp con Gemma 4 o Qwen3, Whisper
y un modelo de búsqueda por sentido). Los modelos se descargan una vez y se
verifican por SHA-256. La nube solo entra si la activas, con tu propia clave.

- **Pregunta a tus notas.** La respuesta viene con citas que abren la nota de origen.
- **Búsqueda por sentido.** "Hipertensión" encuentra la nota que habla de "presión alta".
- **Asistente.** Resume la nota, lista las tareas o escribe un fragmento, que solo entra donde elijas.
- **Traducción.** Una nota nueva en el idioma elegido, con el formato conservado.
- **Voz.** Dicta una nota o transcribe un archivo de audio.

| | |
|:---:|:---:|
| ![Asistente de texto en la nota](docs/screenshots/21-assistente.png) | ![Ventana de traducir nota](docs/screenshots/17-traduzir-nota.png) |
| **Asistente.** Resumir, lista de tareas o escribir un fragmento. | **Traducir.** La original queda como está; la traducción entra en la misma carpeta. |

## Tu biblioteca científica

Para quien vive de artículos: la pestaña Científico convierte una carpeta en una biblioteca.

| | |
|:---:|:---:|
| ![Biblioteca de artículos de una carpeta](docs/screenshots/22-biblioteca.png) | ![Ficha del artículo abierta junto al texto](docs/screenshots/23-ficha-do-artigo.png) |
| **Biblioteca.** Los artículos en una tabla, con filtro por texto, tipo de estudio y año. | **Ficha.** Título, autores, revista, DOI y tipo de estudio, leídos del PDF o de internet, con tu permiso. |

- **PDF en la bóveda**, cifrado como las notas y sincronizado con los otros dispositivos.
- **Búsqueda dentro de los PDF**, por palabra y por sentido.
- **Resumen estructurado** (PICOT o el guion que corresponde al tipo de estudio), hecho por la IA local.
- **Referencias** en BibTeX, RIS y CSL-JSON, de ida y vuelta con Zotero, Mendeley o EndNote.
- **Carpetas con icono y color**, para encontrar cada tema de un vistazo.
- **Matriz de extracción**: una fila por artículo y una columna por variable, cada respuesta puede llevar la página y el fragmento que la respaldan; exporta a CSV y hoja de cálculo.
- **Cribado de revisión sistemática**: importa las búsquedas de las bases (RIS, BibTeX, CSL-JSON), quita los duplicados, decide por título y resumen y después por texto completo, con motivo, y dibuja el diagrama PRISMA 2020 con cuentas que cuadran; dos revisores criban a ciegas, con las discrepancias lado a lado, la resolución del equipo y el kappa de Cohen; exporta a SVG y CSV.
- **Repaso espaciado de los resaltados**: un resaltado del PDF se vuelve tarjeta con un clic, y la pestaña Repaso la trae de vuelta en el momento justo, con la agenda del algoritmo FSRS y tu respuesta (Lo olvidé, Difícil, Bien, Fácil) decidiendo cuándo vuelve.
- **Manuscrito en capítulos**: la tesis o el artículo como un índice de notas, una por capítulo, sección o subsección, cada una con sus palabras contadas y una meta, y la meta del todo en una barra; exporta todo en orden en un solo archivo Markdown.

## Comparte sin entregar la llave de la bóveda

Cada nota tiene su propia llave. Compartir es entregar una copia de ella, sellada
para la otra persona. Quitar a alguien cambia la llave, y quien salió ya no lee
nada de lo que venga después.

| | |
|:---:|:---:|
| ![Compartir una nota](docs/screenshots/05-compartilhar.png) | ![Nota en modo de solo lectura](docs/screenshots/10-somente-leitura.png) |
| **Roles.** Cada persona entra como lectora o editora, con un nombre que solo tú ves. | **Solo lectura.** El candado no es solo visual: el núcleo rechaza la edición y el servidor rechaza la escritura. |

<details>
<summary><b>Contactos, invitaciones, sincronización y dispositivos</b></summary>

| | |
|:---:|:---:|
| ![Contactos verificados](docs/screenshots/07-contatos.png) | ![Invitación recibida](docs/screenshots/09-convite.png) |
| **Contactos.** Huellas digitales verificadas en persona (confianza en el primer uso, TOFU). | **Invitación.** Quien la recibe ve de quién vino y si esa persona ya es conocida. |
| ![Sincronización](docs/screenshots/06-sincronizacao.png) | ![Dispositivos vinculados](docs/screenshots/08-aparelhos.png) |
| **Sincronización.** Se activa y desactiva cuando quieras. | **Dispositivos.** La lista de la cuenta, con revocación de un dispositivo perdido. |

</details>

## Una bóveda que se defiende

La contraseña abre la bóveda con Argon2id y nunca sale del dispositivo. Una
contraseña débil se rechaza, los errores seguidos piden espera, y 24 palabras lo
recuperan todo si olvidas la contraseña. Tres escáneres y 32 pruebas de ataque
vigilan cada cambio.

| | |
|:---:|:---:|
| ![Desbloqueo de la bóveda](docs/screenshots/01-desbloqueio.png) | ![Contraseña débil rechazada](docs/screenshots/11-senha-fraca.png) |
| **Desbloqueo.** Nada queda en claro en el disco. | **Contraseña débil.** El medidor explica por qué, y el botón no se habilita. |

Cómo encajan las llaves, qué ve el servidor y cómo se frena cada ataque:
**[Seguridad de Quark Notes](docs/SEGURANCA.es.md)**.

## En cuatro idiomas

| | |
|:---:|:---:|
| ![Elegir el idioma al entrar](docs/screenshots/15-escolher-idioma.png) | ![La app en chino simplificado](docs/screenshots/16-app-em-chines.png) |
| **Portugués, inglés, español y chino simplificado**, cambiados sin reiniciar. | **Tus notas no cambian.** Solo la interfaz cambia de idioma. |

## Todo lo que ya funciona

<details>
<summary><b>Mapa completo de funcionalidades</b></summary>

![Mapa de funcionalidades](docs/diagrams/funcionalidades.png)

| Área | Lo que ya funciona |
|---|---|
| **Escritura** | Quarkdown con vista previa en vivo, editor por botones, catálogo de 88 funciones del motor, carpetas con icono y color, notas fijadas, búsqueda por palabra y por sentido, papelera y portadas en Quarkdown. |
| **Pizarra infinita** | Formas, flechas y texto en Rust/WASM; deshacer que respeta otros dispositivos; diagramas a partir de una nota o de Mermaid; pedidos en palabras que la pizarra verifica antes de aplicar. |
| **IA local** | Preguntas a las notas con citas, traducción, Asistente del editor, dictado y transcripción con Whisper, resumen estructurado de artículos. Nube opcional, con tu clave. |
| **Científico** | Biblioteca por carpeta, PDF cifrado en la bóveda, búsqueda dentro de los PDF, ficha en CSL-JSON, DOI por Crossref u OpenAlex con permiso, GROBID opcional, BibTeX y RIS. |
| **Tareas** | Entrada rápida de una línea en cuatro idiomas, Entrada, Próximas, proyectos en lista o tablero Kanban, subtareas, repeticiones y papelera de 30 días, todo cifrado y sincronizado. |
| **Hoy** | La agenda del día: arrastra una tarea a la cuadrícula de 15 minutos para reservar su hora, tira del borde del bloque para cambiar la duración y mira en una barra si el día aún cabe en las horas planeadas; también por semana. |
| **Pomodoro** | Enfoque de 25 minutos y pausas de 5 y 15, con tiempos ajustables; vincula un enfoque a una tarea y el tiempo va para ella, frente a la estimación. El reloj corre en la bóveda, así que cerrar la ventana no pierde la cuenta. |
| **Códigos QR** | Un enlace o un texto se convierte en código QR mientras escribe, hecho en este equipo; cópielo como imagen o guárdelo en PNG o SVG, con cuatro niveles de corrección de errores. |
| **Recordatorios** | Elige cuándo avisa cada tarea (a la hora, minutos antes o días antes a una hora fija) y el aviso llega por el propio sistema, incluso con la ventana minimizada; también el fin de un enfoque. Funciona sin internet y puede ocultar el texto de la tarea. |
| **Tareas en las notas** | Cada nota de texto muestra las tareas vinculadas a ella; las casillas `- [ ]` se vuelven tareas en un clic, sin repetir, y también la Lista de tareas del Asistente. En la pestaña Tareas, un clic en el nombre de la nota, junto a la tarea, abre la nota de donde vino. |
| **Tablas** | Una nota de tabla con columnas de texto, número, fecha, selección y casilla; ordena y filtra sin tocar lo guardado, y dos personas editan celdas distintas a la vez sin perder nada. |
| **Mapas mentales** | La idea central a la izquierda y las ramas a la derecha; Tab crea una hija, Enter una hermana, arrastra para reorganizar, pliega ramas y convierte el mapa en esquema con un clic. |
| **Paneles** | Una página armada con bloques en una cuadrícula de 12 columnas: una nota, las notas recientes, las tareas de la semana y contadores, todo actualizado solo y ordenable con el teclado. |
| **Notas de código** | Fragmentos de código con colores para 142 lenguajes (Python, R, Julia, SQL, LaTeX y otros primero), números de línea y "Copiar código"; la app guarda y colorea, nunca ejecuta. En Mermaid, el diagrama aparece dibujado al lado del texto. |
| **Seguridad** | Bóveda SQLCipher, jerarquía de llaves con Argon2id y HKDF, frase de recuperación BIP39, contraseñas borradas de la memoria. |
| **Sincronización** | Opcional, por WebSocket, con dispositivos vinculados por frase, revocación y poda del historial. |
| **Compartir** | Por nota, con roles, contactos verificados y cambio de llave al quitar a alguien. |

</details>

## ¿Por qué no otra app?

| App | Sin conexión | Cifrado de extremo a extremo | Comparte cifrado | Pizarra | Documento programable |
|---|:---:|:---:|:---:|:---:|:---:|
| **Quark Notes** | **S** | **S, por defecto** | **S, por nota y con roles** | **S** | **S (Quarkdown)** |
| Obsidian | S | Opcional (Sync de pago) | ? | S (Canvas) | P (plugins) |
| Notion | P | N | N | N | P (bases de datos) |
| Logseq (DB) | S | Opcional | S (beta) | S | P (consultas) |
| Anytype | S | S, por defecto | S, el espacio entero | ? | P (tipos y bloques) |
| Standard Notes | S | S, por defecto | ? | N | N |

S = sí · P = parcial · N = no · ? = no confirmado. La tabla con 15 apps, las
fuentes y dónde los otros van por delante: **[comparación completa](docs/COMPARACAO.es.md)**.

## Hacia dónde va

![Fases del plan de madurez](docs/diagrams/plano-maturidade.png)

El [plan de madurez](docs/PLANO-DE-MATURIDADE.md) (en portugués) tiene veintiuna
fases, cada una entregando algo que funciona por sí solo. Las próximas traen la
auditoría de la criptografía, modelos y agentes de IA (con un panel para activar
el acceso de agentes externos por MCP y por la CLI), un planificador del día,
herramientas para maestría, doctorado y artículos (referencias en ABNT, revisión
de literatura y armado de tesis) backlinks con un grafo de notas, la publicación de notas en la web y, por último,
antes del despliegue, IA local que también ve y oye, grabación y resumen de reuniones
en el dispositivo y controles de seguridad pensados para HIPAA, ISO 27001, SOC 2 y
GDPR. Lo que cambia en cada versión está
en el **[CHANGELOG](CHANGELOG.es.md)**.

## Empieza con cuatro comandos

Con Rust estable (más el destino `wasm32-unknown-unknown` y `wasm-bindgen-cli`),
Node 22+ con pnpm y, en Linux, las bibliotecas de WebKitGTK:

```bash
pnpm install
./scripts/stage-engine.sh debug      # el motor Quarkdown, como sidecar
./scripts/build-canvas.sh release    # la pizarra, en WebAssembly
pnpm --filter @quark/desktop tauri dev
```

¿Quieres ver la app llena, como en las capturas? Las bóvedas de demostración, el
servidor de sincronización y la IA local están en **[Cómo ejecutar](docs/COMO-RODAR.es.md)**.

## Por dentro

| Para saber | Lee |
|---|---|
| Cómo encajan las piezas, de React al relay | [Arquitectura](docs/ARQUITETURA.es.md) |
| Llaves, amenazas, escáneres y prueba de penetración | [Seguridad](docs/SEGURANCA.es.md) |
| Compilar, ejecutar, probar y la compuerta de no regresión | [Cómo ejecutar](docs/COMO-RODAR.es.md) |
| La comparación con 15 apps, con fuentes | [Comparación](docs/COMPARACAO.es.md) |
| Las ideas de IA, voz y pizarra en estudio | [Próximos pasos](docs/PROXIMOS-PASSOS.es.md) |
| Lo que cambió en cada versión, con el motivo | [CHANGELOG](CHANGELOG.es.md) |

## Contribuir

| Archivo | Para qué |
|---|---|
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | Preparar el entorno, pasar la compuerta y abrir un pull request |
| [`SECURITY.md`](SECURITY.md) | Reportar una falla de seguridad en privado, sin issue pública |
| [`SUPPORT.md`](SUPPORT.md) | Dónde pedir ayuda y qué no enviar nunca (contraseña, frase de recuperación) |
| [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) | Cómo nos tratamos en las issues y en los pull requests |

## Licencias

Todo el repositorio es propietario, **excepto** la carpeta `engine/`, que es un
programa separado bajo la GPL-3.0-only (ver [`engine/LICENSE`](engine/LICENSE)).
La app usa el motor solo como proceso separado, sin compartir código con él. El
Quarkdown original es de [iamgio/quarkdown](https://github.com/iamgio/quarkdown);
el `qd-engine` es una reescritura independiente en Rust. La licencia de cada
dependencia y de cada modelo descargado está en [`docs/LICENCAS.md`](docs/LICENCAS.md).

La grabación de reuniones y el atajo global de dictado que están por llegar se
inspiran en [Meetily](https://github.com/Zackriya-Solutions/meetily), de Zackriya
Solutions, y en [OpenWhispr](https://github.com/OpenWhispr/openwhispr), ambos bajo
la licencia MIT. Usamos las ideas, no el código, y el crédito está también en
[`docs/LICENCAS.md`](docs/LICENCAS.md).
