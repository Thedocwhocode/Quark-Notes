# Próximos pasos de Quark Notes

Volver al [README](../README.es.md)


El camino completo está en el [plan de madurez](PLANO-DE-MATURIDADE.md) (en portugués), en
veintiuna fases (de la 0 a la 20) que entregan, cada una, algo que funciona por sí solo. Esta
página resume lo que ya se construyó y lo que quedó para después. Cómo llegamos hasta aquí está en la
[historia](HISTORIA.es.md).

![Fases del plan de madurez](diagrams/plano-maturidade.png)

La regla de la IA sigue igual: **todo corre en el dispositivo, y la nube solo entra si tú la
activas**.

![Capa de IA](diagrams/camada-ia.png)

El agente se trata como **un colaborador más**. Así como Bia y Caio editan la misma nota sin
pisarse, lo que él escribe entra por Loro, puede deshacerse con Ctrl+Z y se sincroniza cifrado
como cualquier otra edición.

### Lo que ya está en la app

| Idea | Dónde quedó |
|---|---|
| Preguntas a las notas, con citas, y recuerdos | v0.4.0 y v0.5.0 |
| Resumen, lista de tareas, traducción, diagramas y acciones en la pizarra | v0.6 y v0.7 |
| Búsqueda por significado en texto, en imágenes adjuntas y en figuras de PDF | v0.3.0, v0.10.8 a v0.10.11 |
| Referencias en ABNT e importación desde el Zotero de esta computadora | v0.9.82 y v0.9.83 |
| Lector de PDF con resaltados y repaso espaciado | v0.9.87 a v0.9.92 |
| Matriz de extracción, cribado a ciegas y tesis en PDF y Word | v0.9.86 a v0.9.96 |
| Comentarios y sugerencias anclados a las palabras | v0.9.97 y v0.9.98 |
| Enlaces, referencias de vuelta y grafo | v0.9.99 a v0.10.4 |
| Exportar las notas como sitio | v0.10.5 |
| Dictado desde cualquier lugar y reuniones grabadas, transcritas y resumidas | v0.10.12 en adelante |
| Instaladores y actualizaciones firmadas | v0.11.0 (primera versión pública: v0.11.7) |

### Guardado para después de la prueba

La app va primero a un grupo pequeño de personas invitadas. Nada de esta lista está en
marcha: lo que cuenten decide qué entra y en qué orden.

**Para agentes y modelos de fuera (fase 11)**

- Un servidor **MCP** y una **CLI** (`qn`) para que los agentes usen la bóveda, con un panel que crea tokens por carpeta y con vencimiento. Todo apagado al principio.
- La **IA que elijas con tu propia llave** (BYOK): OpenAI, Gemini o cualquier dirección compatible. Hoy la nube opcional habla solo con Anthropic.
- El MCP por la nube solo entra si hay un diseño en el que el servidor siga sin leer nada.

**Para escribir y organizar (fase 11)**

- Vistas de una carpeta en tarjetas, tabla, kanban y calendario; etiquetas y relaciones entre notas.
- Galería de plantillas, modo de lectura y central de comandos.
- IA para mejorar, acortar o continuar un texto, siempre como sugerencia.

**Para la voz y la búsqueda**

- Preguntar a las notas hablando, y pulir un dictado con el modelo.
- "Pregunta a tus notas" todavía no lee imágenes, solo el texto.
- Una pantalla para elegir otros estilos de cita además de ABNT, y la biblioteca de Zotero en la nube.

**Para distribuir**

- La primera versión publicada y los certificados de pago de Microsoft y Apple.
- El modelo de lenguaje en Windows y el cierre del lector de PDF en Windows y macOS.
- En pausa desde el 24/12/2026: el servidor de sincronización en la VPS, la puerta de apertura y el acortador de enlaces.
- Publicar una nota por enlace, en una versión de pago en la nube (fase 19).

**Ideas sin fase asignada**

| Idea | Por qué importa |
|---|---|
| Línea de tiempo de versiones de cualquier nota | Recuperar lo que se borró; hoy solo el manuscrito tiene una lista de versiones a las que volver |
| App móvil y captura desde el navegador | Guardar una idea lejos de la computadora |
