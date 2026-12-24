<div align="center">

# Quark Notes

**[Português](README.md) · [English](README.en.md) · Español · [简体中文](README.zh-CN.md)**

_Traducido del README en portugués en la versión v0.10.33. Si difieren, la versión en portugués es la referencia._

### Escribe como en un libro, investiga como en un laboratorio y comparte sin entregar la llave.

Una app de notas para quien escribe en serio: documentos con vista previa
tipográfica, pizarra infinita, las tareas del día, la revisión de literatura entera
hasta la tesis en ABNT y una IA que corre en tu computadora. Todo se cifra en el
dispositivo. El servidor solo lleva sobres sellados.

[![ci](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/ci.yml)
[![seguridad](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/seguranca.yml/badge.svg?branch=main)](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/seguranca.yml)
[![versión](https://img.shields.io/badge/versi%C3%B3n-v0.10.33-3949ab?style=flat-square)](CHANGELOG.es.md)
[![licencia](https://img.shields.io/badge/licencia-propietaria-555555?style=flat-square)](#licencias)
[![motor](https://img.shields.io/badge/motor-GPL--3.0-2e7d32?style=flat-square)](engine/LICENSE)

[![conocimiento cero](https://img.shields.io/badge/conocimiento-cero-c62828?style=flat-square&logo=letsencrypt&logoColor=white)](docs/SEGURANCA.es.md)
[![poscuántico](https://img.shields.io/badge/poscu%C3%A1ntico-ML--KEM%20%C2%B7%20ML--DSA-6a1b9a?style=flat-square)](docs/SEGURANCA.es.md)
[![primero sin conexión](https://img.shields.io/badge/sin%20conexi%C3%B3n-primero-00695c?style=flat-square)](#tres-deseos-que-suelen-pelearse)
[![IA local](https://img.shields.io/badge/IA-en%20el%20dispositivo-ef6c00?style=flat-square)](#una-ia-que-no-sale-de-tu-computadora)
[![plataformas](https://img.shields.io/badge/Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-escritorio-37474f?style=flat-square)](#requisitos)
[![idiomas](https://img.shields.io/badge/idiomas-pt%20%C2%B7%20en%20%C2%B7%20es%20%C2%B7%20zh-1565c0?style=flat-square)](#en-cuatro-idiomas)

[![Rust](https://img.shields.io/badge/Rust-000000?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Tauri 2](https://img.shields.io/badge/Tauri-2-24c8db?style=flat-square&logo=tauri&logoColor=white)](https://tauri.app)
[![React 19](https://img.shields.io/badge/React-19-087ea4?style=flat-square&logo=react&logoColor=white)](https://react.dev)
[![Material Web](https://img.shields.io/badge/Material_Web-6750a4?style=flat-square&logo=materialdesign&logoColor=white)](https://material-web.dev)
[![Loro CRDT](https://img.shields.io/badge/Loro-CRDT-ff7a00?style=flat-square)](https://loro.dev)
[![SQLCipher](https://img.shields.io/badge/SQLCipher-003b57?style=flat-square&logo=sqlite&logoColor=white)](https://www.zetetic.net/sqlcipher/)
[![WebAssembly](https://img.shields.io/badge/WebAssembly-654ff0?style=flat-square&logo=webassembly&logoColor=white)](https://webassembly.org)
[![llama.cpp](https://img.shields.io/badge/llama.cpp-local-333333?style=flat-square)](https://github.com/ggml-org/llama.cpp)
[![Typst](https://img.shields.io/badge/Typst-239dad?style=flat-square&logo=typst&logoColor=white)](https://typst.app)

**[Mira la app](#escribe-documentos-no-solo-texto) · [Investigación](#de-la-búsqueda-a-la-tesis-sin-salir-de-la-bóveda) · [Requisitos](#requisitos) · [Empieza ya](#empieza-con-cuatro-comandos) · [Seguridad](docs/SEGURANCA.es.md) · [Novedades](CHANGELOG.es.md)**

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

| 📴 Primero sin conexión | 🔐 Conocimiento cero | 🎓 Hecho para investigar | 🧠 IA en tu dispositivo |
|:---:|:---:|:---:|:---:|
| La bóveda vive en tu computadora. La nube es opcional. | El servidor guarda y reenvía blobs cifrados, sin tener nunca una llave. | Del cribado PRISMA a la tesis en ABNT, con las citas verificadas. | Preguntas, resúmenes, dictado y reuniones corren aquí, sin enviar texto a nadie. |

![Mapa de funcionalidades](docs/diagrams/funcionalidades.png)

## Escribe documentos, no solo texto

El editor habla [Quarkdown](https://github.com/iamgio/quarkdown): el Markdown que ya
conoces, más funciones para armar un documento de verdad. Los botones de la barra
escriben la sintaxis por ti, y la vista previa muestra la página lista mientras
escribes. Comentarios anclados a las palabras y sugerencias de cambio, con aceptar y
rechazar, permiten que dos personas revisen el mismo texto.

| | |
|:---:|:---:|
| ![Vista previa tipográfica](docs/screenshots/03-previa.png) | ![Galería de portadas de la nota](docs/screenshots/24-galeria-de-capas.png) |
| **Vista previa.** Cajas, columnas, tabla, fórmula y bucle, dibujados por el motor Quarkdown. | **Portadas.** Cada plantilla ya aparece con los datos de la nota; la elegida se vuelve la miniatura de la lista. |

<details>
<summary><b>Crea tu propia plantilla de portada</b></summary>

![Editor de plantilla de portada con vista previa](docs/screenshots/25-editor-de-modelo.png)

Escribe la portada en Quarkdown y mira la vista previa en vivo, con los datos de esta
nota. Un título largo se achica hasta caber y, si aun así no cabe, se corta en las
líneas que caben, sin esconder autores ni fecha.

</details>

## Cada idea en la forma que pide

No todo es un párrafo. Una nota puede ser una tabla, un mapa mental, un panel, un
fragmento de código o una pizarra infinita, y cada una se cifra y sincroniza como las
demás. Dos personas editan a la vez sin pisarse.

| | |
|:---:|:---:|
| ![Nota de tabla](docs/screenshots/31-tabela.png) | ![Mapa mental](docs/screenshots/32-mapa-mental.png) |
| **Tabla.** Columnas de texto, número, fecha, selección y casilla; ordenar y filtrar no tocan lo guardado. | **Mapa mental.** Tab crea una hija, Enter una hermana; arrastra para reorganizar y conviértelo en esquema con un clic. |
| ![Panel con bloques](docs/screenshots/33-painel.png) | ![Diagrama Mermaid junto al código](docs/screenshots/34-mermaid.png) |
| **Panel.** Bloques en una cuadrícula de 12 columnas: una nota, las recientes, las tareas de la semana y contadores. | **Código y Mermaid.** Colores para 142 lenguajes; en Mermaid, el diagrama aparece dibujado al lado. |

<details>
<summary><b>La pizarra infinita</b></summary>

| | |
|:---:|:---:|
| ![Pizarra infinita](docs/screenshots/04-quadro-branco.png) | ![Organizar la pizarra con palabras](docs/screenshots/20-organizar-quadro.png) |
| **Pizarra.** Formas, flechas, texto y notas como tarjetas, en Rust compilado a WebAssembly. | **Organizar.** Di con tus palabras qué unir, alinear o añadir; Ctrl+Z lo deshace. |
| ![Pegar un diagrama de flujo en Mermaid](docs/screenshots/18-colar-mermaid.png) | ![El diagrama en la pizarra](docs/screenshots/19-diagrama-no-quadro.png) |
| **Diagrama.** Pega un diagrama de flujo en Mermaid, o pide uno a partir de una nota. | **Resultado.** Se vuelve formas que editas como las demás. |

</details>

## Conecta las ideas

Escribe `[[` y elige una nota: el enlace nace ahí, y la nota de destino gana la lista
de quién apunta a ella. El grafo muestra la red entera, con filtros por carpeta, tipo
y fecha, y sugiere notas parecidas que todavía no se conocen. Cuando quieras mostrar
el resultado, exporta las notas como un sitio estático que abre en cualquier
navegador.

![Grafo de las notas](docs/screenshots/35-grafo.png)

## Tu día, en la misma bóveda

Un planificador completo, cifrado como las notas y sin depender de internet.

| | |
|:---:|:---:|
| ![Tareas en tablero Kanban](docs/screenshots/26-tarefas-quadro.png) | ![Agenda del día](docs/screenshots/27-hoje.png) |
| **Tareas.** Entrada rápida de una línea en cuatro idiomas ("Mandar el resumen viernes #Tesis p2"), proyectos en lista o Kanban, subtareas y repeticiones. | **Hoy.** Arrastra una tarea a la cuadrícula de 15 minutos y mira si el día aún cabe en las horas planeadas. |
| ![Pomodoro](docs/screenshots/28-pomodoro.png) | ![Tareas de la nota](docs/screenshots/30-tarefas-da-nota.png) |
| **Pomodoro.** Foco unido a una tarea, contra su estimación; cerrar la ventana no pierde la cuenta. | **Tareas de la nota.** Las casillas `- [ ]` se vuelven tareas con un clic, y cada tarea abre la nota de la que vino. |

<details>
<summary><b>Recordatorios y códigos QR</b></summary>

![Código QR](docs/screenshots/29-qr-code.png)

Los **recordatorios** llegan por el propio sistema, incluso con la ventana minimizada
o la bóveda cerrada (entonces sin decir qué tarea). **Códigos QR** de un enlace o
texto, hechos en esta computadora, en PNG o SVG.

</details>

## De la búsqueda a la tesis, sin salir de la bóveda

Para quien vive de artículos: cada paso de la revisión de literatura tiene su
herramienta, y lo que sale de una entra en la siguiente.

![De la búsqueda a la tesis](docs/diagrams/pesquisa.png)

| | |
|:---:|:---:|
| ![Cribado de revisión sistemática](docs/screenshots/38-triagem.png) | ![Diagrama PRISMA 2020](docs/screenshots/39-prisma.png) |
| **Cribado.** Importa las búsquedas (RIS, BibTeX, CSL-JSON), quita duplicados y decide por título, resumen y texto completo; dos revisores a ciegas, con kappa de Cohen. | **PRISMA 2020.** El diagrama se dibuja con cuentas que cuadran; exporta en SVG y CSV. |
| ![Lector de PDF con resaltado](docs/screenshots/36-leitor-pdf.png) | ![Matriz de extracción](docs/screenshots/37-matriz.png) |
| **Lector de PDF.** El PDF queda cifrado en la bóveda; un resaltado se vuelve nota o tarjeta de repaso. | **Matriz de extracción.** Una fila por artículo, una columna por variable, cada respuesta con su página y su fragmento; la IA local puede sugerir. |
| ![Repaso espaciado](docs/screenshots/40-revisao.png) | ![Manuscrito en capítulos](docs/screenshots/41-manuscrito.png) |
| **Repaso espaciado.** Los resaltados vuelven en el momento justo, con la agenda de FSRS. | **Manuscrito.** La tesis en capítulos, con metas de palabras, versiones para comparar y salida en PDF ABNT (Typst) y DOCX. |

![Verificar referencias](docs/screenshots/42-conferir-referencias.png)

**Verificar referencias** encuentra citas sin referencia, referencias nunca citadas y
artículos retractados (con la base de Retraction Watch, descargada solo con tu
permiso). Cita escribiendo `@doi:` o `@pmid:`, trae tu biblioteca de Zotero y arma la
lista en ABNT.

<details>
<summary><b>La biblioteca de artículos</b></summary>

| | |
|:---:|:---:|
| ![Biblioteca de artículos de una carpeta](docs/screenshots/22-biblioteca.png) | ![Ficha del artículo abierta junto al texto](docs/screenshots/23-ficha-do-artigo.png) |
| **Biblioteca.** Los artículos en una tabla, con filtro por texto, tipo de estudio y año. | **Ficha.** Título, autores, revista, DOI y tipo de estudio, leídos del PDF o de internet, con tu permiso. |

</details>

## Una IA que no sale de tu computadora

Toda la IA es opcional y corre en esta computadora: llama.cpp con Gemma 4 o Qwen3,
Whisper para la voz y EmbeddingGemma 2 para la búsqueda por significado. Los modelos
se descargan una vez y se verifican por SHA-256. La nube solo entra si la activas,
con tu propia llave.

> **En Windows**, el servidor del modelo de lenguaje (Gemma 4 o Qwen3) todavía no
> corre: preguntas, resúmenes y traducción piden Linux o macOS, o la nube con tu
> propia llave, y el resumen de reuniones, que nunca va a la nube, pide Linux o macOS. El dictado, la transcripción de reuniones y
> la búsqueda por significado (con e5-small) funcionan también en Windows.

- **Pregunta a tus notas.** La respuesta trae citas que abren la nota de origen.
- **Búsqueda por significado.** "Hipertensión" encuentra la nota que habla de "presión alta", y "curva de supervivencia" encuentra la figura dentro del PDF.
- **Asistente y traducción.** Resume, lista tareas, escribe un fragmento o traduce la nota, siempre en una copia que tú decides dónde entra.
- **Dictado desde cualquier lugar.** Un atajo graba, Whisper escribe, y el texto se vuelve nota o va al portapapeles.
- **Reuniones.** Micrófono y sonido del sistema en canales separados, transcripción en vivo, voces numeradas y resumen con decisiones y tareas.

![La reunión no sale de tu computadora](docs/diagrams/reuniao.png)

| | |
|:---:|:---:|
| ![Ventana de voz](docs/screenshots/43-voz.png) | ![Ventana de reunión](docs/screenshots/44-reuniao.png) |
| **Voz.** Modelos, el atajo global y el separador de voces (28 MB), todo descargado y borrado aquí. | **Reunión.** Consentimiento antes de grabar, aviso fijo en pantalla y el sonido borrado en el plazo que elijas. |

<details>
<summary><b>Asistente y traducción</b></summary>

| | |
|:---:|:---:|
| ![Asistente de texto en la nota](docs/screenshots/21-assistente.png) | ![Ventana de traducir nota](docs/screenshots/17-traduzir-nota.png) |
| **Asistente.** Resumir, lista de tareas o escribir un fragmento. | **Traducir.** La original queda como está; la traducción entra en la misma carpeta. |

</details>

## Comparte sin entregar la llave de la bóveda

Cada nota tiene su propia llave. Compartir es entregar una copia de ella, sellada
para la otra persona. Quitar a alguien cambia la llave, y quien salió ya no lee nada
de lo que venga después.

| | |
|:---:|:---:|
| ![Compartir una nota](docs/screenshots/05-compartilhar.png) | ![Nota en modo solo lectura](docs/screenshots/10-somente-leitura.png) |
| **Roles.** Cada persona entra como lectora o editora, con un nombre que solo tú ves. | **Solo lectura.** El bloqueo no es solo visual: el núcleo rechaza la edición y el servidor rechaza la escritura. |

<details>
<summary><b>Contactos, invitaciones, sincronización y dispositivos</b></summary>

| | |
|:---:|:---:|
| ![Contactos verificados](docs/screenshots/07-contatos.png) | ![Invitación recibida](docs/screenshots/09-convite.png) |
| **Contactos.** Huellas digitales verificadas en persona (confianza en el primer uso, TOFU). | **Invitación.** Quien la recibe ve de quién vino y si esa persona ya es conocida. |
| ![Sincronización](docs/screenshots/06-sincronizacao.png) | ![Dispositivos vinculados](docs/screenshots/08-aparelhos.png) |
| **Sincronización.** Se enciende y apaga cuando quieras. | **Dispositivos.** La lista de la cuenta, con revocación de un dispositivo perdido. |

</details>

## Una bóveda que se defiende

La contraseña abre la bóveda con Argon2id y nunca sale del dispositivo; 24 palabras
lo recuperan todo si la olvidas. Las invitaciones usan un sobre híbrido (X25519 con
ML-KEM-1024) y doble firma (Ed25519 con ML-DSA-87), para que una computadora cuántica
del futuro no abra lo que viaja hoy.

| | |
|:---:|:---:|
| ![Nota sensible cerrada](docs/screenshots/45-nota-sensivel.png) | ![Diario de acceso](docs/screenshots/46-diario-de-acesso.png) |
| **Notas sensibles.** Un cajón con llave dentro de la bóveda: el caso clínico pide la contraseña otra vez, no aparece en búsquedas ni vistas previas y nunca va a la IA en la nube. | **Diario de acceso.** Cada apertura, exportación o envío de una nota sensible se vuelve una línea, y el diario muestra si alguna fue alterada. |

![Lo que el servidor ve de esta nota](docs/screenshots/47-playground.png)

**Lo que ve el servidor.** Un playground muestra, lado a lado, la nota y el sobre
sellado que de verdad viaja.

- **Cierre por inactividad**: la bóveda se cierra sola después del tiempo que elijas, y las llaves salen de la memoria.
- **Exportar todo y borrar la cuenta**: todas las notas en una carpeta, en formatos abiertos, y la cuenta borrada en la app y en el servidor, con comprobante.
- **Plazos de conservación**: el sonido y la transcripción de una reunión se borran el día elegido; si la bóveda está cerrada ese día, la próxima vez que se abra.
- **PDF en un proceso aislado** e imágenes redibujadas sin metadatos, para que un archivo malicioso no alcance la bóveda.

Los controles pensados para HIPAA, ISO 27001, SOC 2 y GDPR/LGPD están mapeados en
**[Conformidad](docs/CONFORMIDADE.md)** (en portugués); esto no es una
certificación. Cómo encajan las llaves y cómo se frena cada ataque:
**[Seguridad de Quark Notes](docs/SEGURANCA.es.md)**.

<details>
<summary><b>Desbloqueo y contraseña débil</b></summary>

| | |
|:---:|:---:|
| ![Desbloqueo de la bóveda](docs/screenshots/01-desbloqueio.png) | ![Contraseña débil rechazada](docs/screenshots/11-senha-fraca.png) |
| **Desbloqueo.** Nada queda en claro en el disco. | **Contraseña débil.** El medidor explica por qué, y el botón no se habilita. |

</details>

## En cuatro idiomas

| | |
|:---:|:---:|
| ![Elegir el idioma al entrar](docs/screenshots/15-escolher-idioma.png) | ![La app en chino simplificado](docs/screenshots/16-app-em-chines.png) |
| **Portugués, inglés, español y chino simplificado**, cambiados sin reiniciar. | **Las notas no cambian.** Solo la interfaz cambia de idioma. |

## Requisitos

La app mide la memoria y la tarjeta gráfica la primera vez que se abre la IA y
sugiere el modelo que cabe, como un coche que activa el modo económico solo. Sin IA,
corre en cualquier computadora reciente.

| Sistema | Versión |
|---|---|
| **Windows** | 10 u 11, 64 bits (WebView2 ya viene con el sistema) |
| **macOS** | Intel o Apple Silicon; el sonido del sistema en reuniones pide macOS 14.6+ |
| **Linux** | x64 con WebKitGTK 4.1 (Ubuntu 22.04+, Fedora 38+); sonido por PulseAudio o PipeWire |

| Para usar | Memoria | Disco extra |
|---|---|---|
| Notas, bóveda, tareas y Sync | 4 GB | ~150 MB |
| Búsqueda por significado (EmbeddingGemma 2 o e5-small) | 4 a 8 GB | 0,3 a 0,55 GB |
| Dictado y reuniones (Whisper) | 4 GB | 61 a 575 MB, más 28 MB para separar voces |
| IA ligera · Gemma 4 E2B (Linux y macOS) | 8 GB | ~2,8 GB |
| IA por defecto · Gemma 4 E4B (Linux y macOS) | 16 GB | ~4,6 GB |

Con GPU (Vulkan, CUDA o Metal) las respuestas salen mucho más rápido. La tabla
completa, con Qwen3 y estimaciones de velocidad, está en el
[plan de madurez](docs/PLANO-DE-MATURIDADE.md#requisitos-para-rodar) (en portugués).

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

El [plan de madurez](docs/PLANO-DE-MATURIDADE.md) (en portugués) tiene 21 fases,
cada una entregando algo que funciona por sí solo, y casi todas ya están en la app.
Por ahora la app corre solo en tu computadora, sin VPS: la fase 0 (el servidor de
sincronización en la VPS) y la puerta de apertura salieron del plan, y el servidor
sigue opcional para quien quiera correr el suyo. Aún por venir: el panel para conectar
agentes de IA externos (MCP, CLI y la IA que elijas con tu propia llave), vistas de
carpeta y galería de plantillas.
Lo que cambia en cada versión está en el **[CHANGELOG](CHANGELOG.es.md)**.

## Empieza con cuatro comandos

Con Rust estable (más el objetivo `wasm32-unknown-unknown` y `wasm-bindgen-cli`),
Node 22+ con pnpm 10 y, en Linux, las bibliotecas de WebKitGTK:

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
| Llaves, amenazas, escáneres y prueba de penetración | [Seguridad](docs/SEGURANCA.es.md) · [Modelo de amenazas](docs/MODELO-DE-AMEACAS.md) (pt) |
| Los controles de HIPAA, ISO 27001, SOC 2 y GDPR/LGPD | [Conformidad](docs/CONFORMIDADE.md) (pt) |
| Compilar, ejecutar, probar y la compuerta de no regresión | [Cómo ejecutar](docs/COMO-RODAR.es.md) |
| Fechas, repeticiones y la entrada rápida de tareas | [Planificador](docs/PLANEJADOR.md) (pt) |
| La comparación con 15 apps, con fuentes | [Comparación](docs/COMPARACAO.es.md) |
| Qué cambió en cada versión, y por qué | [CHANGELOG](CHANGELOG.es.md) |

## Contribuir

| Archivo | Para qué |
|---|---|
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | Preparar el entorno, pasar la compuerta y abrir un pull request |
| [`SECURITY.md`](SECURITY.md) | Reportar una falla de seguridad en privado, sin issue pública |
| [`SUPPORT.md`](SUPPORT.md) | Dónde pedir ayuda y qué no enviar nunca (contraseña, frase de recuperación) |
| [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) | Cómo nos tratamos en las issues y en los pull requests |

## Licencias

Todo el repositorio es propietario, **excepto** la carpeta `engine/`, que es un
programa aparte bajo la GPL-3.0-only (ver [`engine/LICENSE`](engine/LICENSE)). La app
usa el motor solo como proceso aparte, sin compartir código con él. El Quarkdown
original es de [iamgio/quarkdown](https://github.com/iamgio/quarkdown); el
`qd-engine` es una reescritura independiente en Rust. La licencia de cada dependencia
y de cada modelo descargado está en [`docs/LICENCAS.md`](docs/LICENCAS.md).

La grabación de reuniones y el atajo global de dictado se inspiran en
[Meetily](https://github.com/Zackriya-Solutions/meetily), de Zackriya Solutions, y en
[OpenWhispr](https://github.com/OpenWhispr/openwhispr), ambos bajo la licencia MIT.
Usamos las ideas, no el código. El separador de voces usa el modelo CAM++ de
3D-Speaker, distribuido por [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx),
ambos bajo Apache-2.0. Los créditos también están en [`docs/LICENCAS.md`](docs/LICENCAS.md).
