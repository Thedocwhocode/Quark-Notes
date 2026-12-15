# Próximos pasos de Quark Notes

Volver al [README](../README.es.md)


El camino completo hasta que la app esté madura para abrirse está en el
[plan de madurez](PLANO-DE-MATURIDADE.md), en veintiuna fases (de la 0 a la 20) que entregan,
cada una, algo que funciona por sí solo. Una de ellas, la fase 9, trae la pestaña **Científico**: una
biblioteca de artículos en la que la IA local completa los metadatos y un resumen
estructurado (PICOT u otro marco adecuado), con carpetas personalizadas con iconos y
colores y portadas hechas en Quarkdown.

![Fases del plan de madurez](diagrams/plano-maturidade.png)

La próxima frontera es una **capa de IA que respeta el conocimiento cero**: lo
predeterminado es ejecutar todo en el dispositivo, y la nube solo entra si tú la activas.

![Capa de IA planeada](diagrams/camada-ia.png)

La idea central es tratar al agente como **un colaborador más del CRDT**. Así
como Bia y Caio editan la misma nota sin pisarse, el agente escribe
a través de Loro: cada cambio entra en el historial, puede deshacerse con Ctrl+Z y
se sincroniza cifrado como cualquier otra edición.

### 1. Agentes con Rig

- **[`rig`](https://github.com/0xPlaygrounds/rig) 0.47** como orquestador: agentes con herramientas tipadas, streaming y más de 20 proveedores, entre ellos **Ollama** y **llama.cpp** para modelos locales. La nube opcional (Anthropic, con la clave de la propia persona) habla directo con la API, con el mismo cliente HTTP de las descargas.
- Las herramientas del agente son funciones Rust del propio núcleo (leer nota, insertar fragmento, crear elemento en la pizarra, buscar), y no acceso libre al disco.
- Un servidor **MCP** (`rig-rmcp`, sobre `rmcp`) para que agentes externos usen la bóveda, siempre con el permiso de quien tiene la bóveda abierta.
- En el plan (fase 11): en Configuración, activar la CLI local o el MCP por la nube para agentes, y elegir la IA preferida con la propia clave (BYOK): Anthropic, OpenAI, Gemini o cualquier endpoint compatible con OpenAI. Todo empieza apagado, y la clave se guarda cifrada solo en el dispositivo y se envía solo al proveedor elegido.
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
- Citas con **[`hayagriva`](https://github.com/typst/hayagriva)**: lista ABNT hecha en la v0.9.82; falta la pantalla para elegir otros estilos CSL. Importación desde Zotero por la API local hecha en la v0.9.83; la Web API (la biblioteca en la nube de Zotero) queda para después.

### Otras funcionalidades que sugiere la investigación

| Funcionalidad | Por qué importa | Encaje en la arquitectura |
|---|---|---|
| Backlinks y grafo | Base de quien organiza conocimiento | Índice local derivado del CRDT (fase 18) |
| Línea de tiempo de versiones | Recuperar lo que se borró | Loro ya guarda el historial |
| Comentarios en hilo | Revisión entre editor y lector | Comentarios como otro documento CRDT de la nota |
| Adjuntos cifrados y anotación de PDF | Lectura científica | Clave por archivo, como las notas |
| Flashcards con repetición espaciada | Estudio (por ejemplo, medicina) | Tarjetas generadas a partir de las notas |
| Publicación en la web | Mostrar una nota a quien no usa la app | Exporta HTML del motor y publica por enlace (fase 19, primero una evaluación) |
| Reuniones e IA que ve y oye | Grabar, transcribir y resumir reuniones y buscar figuras y audio | Gemma 4 y EmbeddingGemma 2 locales, Whisper con separación por hablante y controles para HIPAA, ISO 27001, SOC 2 y GDPR (fase 20, inspirada en Meetily) |
| App móvil y web clipper | Capturar en el celular y en el navegador | Tauri 2 ya soporta móvil |
| Espejo en Markdown y PDF paginado | No atar a nadie a un formato cerrado | Exportación mediante el motor |
