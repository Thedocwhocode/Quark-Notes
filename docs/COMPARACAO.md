# Quark Notes vs. outros apps

Voltar ao [README](../README.md)


Comparamos 15 apps em novembro de 2026, lendo as páginas oficiais, a documentação
e os repositórios de cada um. "S" é sim, "P" é parcial, "N" é não e "?" é algo
que não conseguimos confirmar.

| App | Offline | E2EE | Compartilha com E2EE | Quadro | Documento programável | Sync próprio | Código aberto | IA | Voz |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| **Quark Notes** | **S** | **S (padrão)** | **S, por nota e com papéis** | **S** | **S (Quarkdown)** | **S** | P (motor GPLv3) | S (no aparelho) | S (no aparelho) |
| Obsidian | S | Opcional (Sync pago) | ? | S (Canvas) | P (plugins) | N | N | só plugins | ? |
| Notion | P | N | N | N | P (bancos de dados) | N | N | S | S (plano Business) |
| Bear | S | Opcional, por nota | N | N | N | N | N | via MCP (Mac) | ? |
| Logseq (DB) | S | Opcional | S (beta) | S | P (consultas) | S | S (AGPL-3.0) | ? | ? |
| Anytype | S | S (padrão) | S, por espaço inteiro | ? | P (tipos e blocos) | S | P (fonte disponível) | ? | ? |
| AFFiNE | S | N | N | S | P | S | P (editor MIT) | S (pago) | ? |
| AppFlowy | S | N | N | N | P | S | P (clientes AGPL) | S (inclusive Ollama) | ? |
| Standard Notes | S | S (padrão) | ? | N | N | S | S (AGPL-3.0) | N | ? |
| Joplin | S | Opcional | S, sem tempo real | N | P (Markdown e matemática) | S | S | S (beta, com Ollama) | ? |
| Notesnook | S | S (padrão) | N | N | N | S | S (GPLv3) | ? | ? |
| SiYuan | S | S (nuvem oficial) | N | ? | P (SQL embutido) | P | S (AGPL-3.0) | S (chave própria) | ? |
| Heptabase | P | N | N | S | N | N | N | S | S (via OpenAI) |
| Craft | P | ? | ? | S | N | N | N | S | ? |
| Typst (web) | N | N | N | N | S | P (on-premises pago) | P (compilador) | ? | ? |

**O que a tabela mostra.** Só Anytype, Logseq e Joplin juntam offline, E2EE que
cobre o compartilhamento e sync próprio (no Logseq o compartilhamento ainda é beta,
e no Joplin não há edição em tempo real). Nenhum dos outros catorze junta isso a um
documento programável e a um quadro nativo, e é aí que o Quark Notes se posiciona.
Outro
diferencial é a granularidade: o Anytype compartilha o espaço inteiro, enquanto
aqui cada nota tem a sua chave, os seus membros e os seus papéis.

**Onde os outros estão na frente,** e o que isso ensina para o roadmap:

- **Histórico de versões visível** (Obsidian Sync, AFFiNE, Heptabase). Aqui só o manuscrito guarda versões para comparar; as outras notas ainda não têm essa tela.
- **Apps mobile e web clipper** (quase todos) são a principal porta de entrada de conteúdo.
- **Publicação por link** (Joplin, Notesnook) para mostrar uma nota a quem não usa o app. Aqui dá para exportar um site e hospedar onde quiser.
- **IA e MCP** viraram padrão em 2026 (Notion, Joplin, Bear, Heptabase, Craft), quase sempre na nuvem e sem E2EE. A IA daqui roda no aparelho, e a nuvem só entra se a pessoa ligar, com a própria chave; o MCP está planejado (fase 11).

Desde a pesquisa, o app ganhou links entre notas, referências de volta e grafo (v0.9.99 a
v0.10.4), que antes estavam nesta lista.

<details>
<summary>Fontes da comparação</summary>

Obsidian: [sync](https://obsidian.md/sync), [licença](https://obsidian.md/license), [canvas](https://help.obsidian.md/plugins/canvas) ·
Notion: [offline](https://www.notion.com/help/guides/working-offline-in-notion-everything-you-need-to-know), [preços](https://www.notion.com/pricing), [segurança](https://www.notion.com/security) ·
Bear: [site](https://bear.app/), [fórum](https://community.bear.app/t/bear-web-is-almost-here-and-bear-pro-is-getting-a-new-price/20115) ·
Logseq: [versão DB](https://raw.githubusercontent.com/logseq/docs/master/db-version.md), [changelog](https://discuss.logseq.com/t/logseq-db-changelog/30013/33), [repositório](https://github.com/logseq/logseq) ·
Anytype: [colaboração](https://doc.anytype.io/anytype/collaborate/collaboration), [FAQ](https://anytype.io/faq/), [repositório](https://github.com/anyproto/anytype-ts/) ·
AFFiNE: [preços](https://affine.pro/pricing), [repositório](https://github.com/toeverything/AFFiNE) ·
AppFlowy: [repositório](https://github.com/AppFlowy-IO/AppFlowy), [IA local](https://appflowy.com/guide/appflowy-local-ai-ollama) ·
Standard Notes: [planos](https://standardnotes.com/plans), [repositório](https://github.com/standardnotes/app) ·
Joplin: [novidades da 3.7](https://discourse.joplinapp.org/t/whats-new-in-joplin-3-7/50794), [planos](https://joplinapp.org/plans/) ·
Notesnook: [como o sync funciona](https://notesnook.com/help/sync/how-sync-works), [preços](https://notesnook.com/pricing) ·
SiYuan: [repositório](https://github.com/siyuan-note/siyuan/) ·
Heptabase: [planos](https://support.heptabase.com/en/articles/12990121-plans-and-pricing), [privacidade](https://heptabase.com/privacy_policy) ·
Craft: [offline](https://support.craft.do/en/introduction/offline), [assistente](https://www.craft.do/assistant) ·
Typst: [código aberto](https://typst.app/open-source/), [preços](https://typst.app/pricing/), [web app](https://typst.app/docs/web-app/) ·
Quarto (referência de documento programável, sem sync): [repositório](https://github.com/quarto-dev/quarto-cli).

</details>
