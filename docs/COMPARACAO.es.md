# Quark Notes vs. otras apps

Volver al [README](../README.es.md)


Comparamos 15 apps en noviembre de 2026, leyendo las páginas oficiales, la documentación
y los repositorios de cada una. "S" es sí, "P" es parcial, "N" es no y "?" es algo
que no pudimos confirmar.

| App | Offline | E2EE | Comparte con E2EE | Pizarra | Documento programable | Sync propio | Código abierto | IA | Voz |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| **Quark Notes** | **S** | **S (por defecto)** | **S, por nota y con roles** | **S** | **S (Quarkdown)** | **S** | P (motor GPLv3) | S (en el dispositivo) | S (en el dispositivo) |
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

**Lo que muestra la tabla.** Solo Anytype, Logseq y Joplin reúnen offline, E2EE que
cubre el uso compartido y sync propio (en Logseq el uso compartido aún está en beta, y
Joplin no tiene edición en tiempo real). Ninguno de los otros catorce suma eso a un
documento programable y a una pizarra nativa, y ahí es donde se posiciona Quark Notes.
Otro
diferencial es la granularidad: Anytype comparte el espacio completo, mientras que
aquí cada nota tiene su clave, sus miembros y sus roles.

**Dónde van adelante los demás,** y lo que eso le enseña al roadmap:

- **Historial de versiones visible** (Obsidian Sync, AFFiNE, Heptabase). Aquí solo el manuscrito guarda versiones para comparar; las demás notas todavía no tienen esa pantalla.
- **Apps móviles y web clipper** (casi todas) son la principal puerta de entrada de contenido.
- **Publicación por enlace** (Joplin, Notesnook) para mostrar una nota a quien no usa la app. Aquí puedes exportar un sitio y alojarlo donde quieras.
- **IA y MCP** se volvieron estándar en 2026 (Notion, Joplin, Bear, Heptabase, Craft), casi siempre en la nube y sin E2EE. La IA de aquí corre en el dispositivo, y la nube solo entra si la persona la activa, con su propia clave; el MCP está planeado (fase 11).

Desde la investigación, la app ganó enlaces entre notas, referencias de vuelta y grafo
(v0.9.99 a v0.10.4), que antes estaban en esta lista.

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
