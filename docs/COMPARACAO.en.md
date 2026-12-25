# Quark Notes vs. other apps

Back to the [README](../README.en.md)


We compared 15 apps in November 2026, reading the official pages, the documentation
and the repositories of each one. "Y" is yes, "P" is partial, "N" is no and "?" is something
we could not confirm.

| App | Offline | E2EE | Shares with E2EE | Canvas | Programmable document | Own sync | Open source | AI | Voice |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| **Quark Notes** | **Y** | **Y (default)** | **Y, per note and with roles** | **Y** | **Y (Quarkdown)** | **Y** | P (GPLv3 engine) | Y (on device) | Y (on device) |
| Obsidian | Y | Optional (paid Sync) | ? | Y (Canvas) | P (plugins) | N | N | plugins only | ? |
| Notion | P | N | N | N | P (databases) | N | N | Y | Y (Business plan) |
| Bear | Y | Optional, per note | N | N | N | N | N | via MCP (Mac) | ? |
| Logseq (DB) | Y | Optional | Y (beta) | Y | P (queries) | Y | Y (AGPL-3.0) | ? | ? |
| Anytype | Y | Y (default) | Y, per whole space | ? | P (types and blocks) | Y | P (source available) | ? | ? |
| AFFiNE | Y | N | N | Y | P | Y | P (MIT editor) | Y (paid) | ? |
| AppFlowy | Y | N | N | N | P | Y | P (AGPL clients) | Y (including Ollama) | ? |
| Standard Notes | Y | Y (default) | ? | N | N | Y | Y (AGPL-3.0) | N | ? |
| Joplin | Y | Optional | Y, not real-time | N | P (Markdown and math) | Y | Y | Y (beta, with Ollama) | ? |
| Notesnook | Y | Y (default) | N | N | N | Y | Y (GPLv3) | ? | ? |
| SiYuan | Y | Y (official cloud) | N | ? | P (embedded SQL) | P | Y (AGPL-3.0) | Y (own key) | ? |
| Heptabase | P | N | N | Y | N | N | N | Y | Y (via OpenAI) |
| Craft | P | ? | ? | Y | N | N | N | Y | ? |
| Typst (web) | N | N | N | N | Y | P (paid on-premises) | P (compiler) | ? | ? |

**What the table shows.** Only Anytype, Logseq and Joplin combine offline, E2EE that
covers sharing, and their own sync (Logseq's sharing is still in beta, and Joplin has
no real-time editing). None of the other fourteen combines that with a programmable
document and a native canvas, and that is where Quark Notes positions itself.
Another
difference is granularity: Anytype shares the whole space, while
here each note has its own key, its own members and its own roles.

**Where the others are ahead,** and what that teaches for the roadmap:

- **Visible version history** (Obsidian Sync, AFFiNE, Heptabase). Here only the manuscript keeps versions to compare; the other notes do not have that screen yet.
- **Mobile apps and web clipper** (almost all of them) are the main way content comes in.
- **Publishing by link** (Joplin, Notesnook) to show a note to someone who does not use the app. Here you can export a website and host it wherever you like.
- **AI and MCP** became standard in 2026 (Notion, Joplin, Bear, Heptabase, Craft), almost always in the cloud and without E2EE. The AI here runs on the device, and the cloud comes in only if the person turns it on, with their own key; MCP is planned (phase 11).

Since the survey, the app gained links between notes, backlinks and a graph (v0.9.99 to
v0.10.4), which used to be on this list.

<details>
<summary>Comparison sources</summary>

Obsidian: [sync](https://obsidian.md/sync), [license](https://obsidian.md/license), [canvas](https://help.obsidian.md/plugins/canvas) ·
Notion: [offline](https://www.notion.com/help/guides/working-offline-in-notion-everything-you-need-to-know), [pricing](https://www.notion.com/pricing), [security](https://www.notion.com/security) ·
Bear: [site](https://bear.app/), [forum](https://community.bear.app/t/bear-web-is-almost-here-and-bear-pro-is-getting-a-new-price/20115) ·
Logseq: [DB version](https://raw.githubusercontent.com/logseq/docs/master/db-version.md), [changelog](https://discuss.logseq.com/t/logseq-db-changelog/30013/33), [repository](https://github.com/logseq/logseq) ·
Anytype: [collaboration](https://doc.anytype.io/anytype/collaborate/collaboration), [FAQ](https://anytype.io/faq/), [repository](https://github.com/anyproto/anytype-ts/) ·
AFFiNE: [pricing](https://affine.pro/pricing), [repository](https://github.com/toeverything/AFFiNE) ·
AppFlowy: [repository](https://github.com/AppFlowy-IO/AppFlowy), [local AI](https://appflowy.com/guide/appflowy-local-ai-ollama) ·
Standard Notes: [plans](https://standardnotes.com/plans), [repository](https://github.com/standardnotes/app) ·
Joplin: [what's new in 3.7](https://discourse.joplinapp.org/t/whats-new-in-joplin-3-7/50794), [plans](https://joplinapp.org/plans/) ·
Notesnook: [how sync works](https://notesnook.com/help/sync/how-sync-works), [pricing](https://notesnook.com/pricing) ·
SiYuan: [repository](https://github.com/siyuan-note/siyuan/) ·
Heptabase: [plans](https://support.heptabase.com/en/articles/12990121-plans-and-pricing), [privacy](https://heptabase.com/privacy_policy) ·
Craft: [offline](https://support.craft.do/en/introduction/offline), [assistant](https://www.craft.do/assistant) ·
Typst: [open source](https://typst.app/open-source/), [pricing](https://typst.app/pricing/), [web app](https://typst.app/docs/web-app/) ·
Quarto (reference for programmable documents, no sync): [repository](https://github.com/quarto-dev/quarto-cli).

</details>
