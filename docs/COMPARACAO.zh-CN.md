# Quark Notes 与其他应用对比

返回 [README](../README.zh-CN.md)


我们在 2026 年 11 月对比了 15 款应用，阅读了每款应用的官方页面、文档和代码仓库。“是”表示支持，“部分”表示部分支持，“否”表示不支持，“?” 表示我们未能确认。

| 应用 | 离线 | E2EE | 以 E2EE 共享 | 画板 | 可编程文档 | 自有同步 | 开源 | AI | 语音 |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| **Quark Notes** | **是** | **是（默认）** | **是，按笔记并带角色** | **是** | **是（Quarkdown）** | **是** | 部分（引擎 GPLv3） | 是（本机） | 是（本机） |
| Obsidian | 是 | 可选（付费 Sync） | ? | 是（Canvas） | 部分（插件） | 否 | 否 | 仅插件 | ? |
| Notion | 部分 | 否 | 否 | 否 | 部分（数据库） | 否 | 否 | 是 | 是（Business 套餐） |
| Bear | 是 | 可选，按笔记 | 否 | 否 | 否 | 否 | 否 | 通过 MCP（Mac） | ? |
| Logseq (DB) | 是 | 可选 | 是（beta） | 是 | 部分（查询） | 是 | 是（AGPL-3.0） | ? | ? |
| Anytype | 是 | 是（默认） | 是，以整个空间为单位 | ? | 部分（类型和块） | 是 | 部分（源码可见） | ? | ? |
| AFFiNE | 是 | 否 | 否 | 是 | 部分 | 是 | 部分（编辑器 MIT） | 是（付费） | ? |
| AppFlowy | 是 | 否 | 否 | 否 | 部分 | 是 | 部分（客户端 AGPL） | 是（包括 Ollama） | ? |
| Standard Notes | 是 | 是（默认） | ? | 否 | 否 | 是 | 是（AGPL-3.0） | 否 | ? |
| Joplin | 是 | 可选 | 是，非实时 | 否 | 部分（Markdown 和数学公式） | 是 | 是 | 是（beta，支持 Ollama） | ? |
| Notesnook | 是 | 是（默认） | 否 | 否 | 否 | 是 | 是（GPLv3） | ? | ? |
| SiYuan | 是 | 是（官方云） | 否 | ? | 部分（内嵌 SQL） | 部分 | 是（AGPL-3.0） | 是（自带密钥） | ? |
| Heptabase | 部分 | 否 | 否 | 是 | 否 | 否 | 否 | 是 | 是（通过 OpenAI） |
| Craft | 部分 | ? | ? | 是 | 否 | 否 | 否 | 是 | ? |
| Typst (web) | 否 | 否 | 否 | 否 | 是 | 部分（付费本地部署） | 部分（编译器） | ? | ? |

**这张表说明了什么。** 只有 Anytype、Logseq 和 Joplin 同时具备离线、覆盖共享的 E2EE 和自有同步（Logseq 的共享仍是测试版，Joplin 没有实时协作编辑）。其余十四款应用中没有一款能把这些与可编程文档和原生画板结合在一起，而这正是 Quark Notes 的定位。另一个差异在于粒度：Anytype 以整个空间为单位共享，而这里每篇笔记都有自己的密钥、自己的成员和自己的角色。

**其他应用领先的地方，** 以及这对路线图的启示：

- **可见的版本历史**（Obsidian Sync、AFFiNE、Heptabase）。这里只有手稿会保存可比较的版本；其他笔记还没有这个界面。
- **移动应用和网页剪藏**（几乎所有应用都有）是内容进入的主要入口。
- **通过链接发布**（Joplin、Notesnook），用来把笔记展示给不使用这个应用的人。在这里可以导出网站，并托管到任何地方。
- **AI 和 MCP** 在 2026 年已成为标配（Notion、Joplin、Bear、Heptabase、Craft），但几乎都在云端运行，而且没有 E2EE。这里的 AI 在设备上运行，只有用户自己开启并使用自己的密钥时才会用到云端；MCP 已列入计划（第 11 阶段）。

调研之后，应用加入了笔记之间的链接、反向引用和关系图（v0.9.99 至 v0.10.4），它们以前也在这份清单上。

<details>
<summary>对比的信息来源</summary>

Obsidian：[同步](https://obsidian.md/sync)、[许可证](https://obsidian.md/license)、[canvas](https://help.obsidian.md/plugins/canvas) ·
Notion：[离线](https://www.notion.com/help/guides/working-offline-in-notion-everything-you-need-to-know)、[价格](https://www.notion.com/pricing)、[安全](https://www.notion.com/security) ·
Bear：[官网](https://bear.app/)、[论坛](https://community.bear.app/t/bear-web-is-almost-here-and-bear-pro-is-getting-a-new-price/20115) ·
Logseq：[DB 版本](https://raw.githubusercontent.com/logseq/docs/master/db-version.md)、[更新日志](https://discuss.logseq.com/t/logseq-db-changelog/30013/33)、[仓库](https://github.com/logseq/logseq) ·
Anytype：[协作](https://doc.anytype.io/anytype/collaborate/collaboration)、[FAQ](https://anytype.io/faq/)、[仓库](https://github.com/anyproto/anytype-ts/) ·
AFFiNE：[价格](https://affine.pro/pricing)、[仓库](https://github.com/toeverything/AFFiNE) ·
AppFlowy：[仓库](https://github.com/AppFlowy-IO/AppFlowy)、[本地 AI](https://appflowy.com/guide/appflowy-local-ai-ollama) ·
Standard Notes：[套餐](https://standardnotes.com/plans)、[仓库](https://github.com/standardnotes/app) ·
Joplin：[3.7 新功能](https://discourse.joplinapp.org/t/whats-new-in-joplin-3-7/50794)、[套餐](https://joplinapp.org/plans/) ·
Notesnook：[同步原理](https://notesnook.com/help/sync/how-sync-works)、[价格](https://notesnook.com/pricing) ·
SiYuan：[仓库](https://github.com/siyuan-note/siyuan/) ·
Heptabase：[套餐](https://support.heptabase.com/en/articles/12990121-plans-and-pricing)、[隐私](https://heptabase.com/privacy_policy) ·
Craft：[离线](https://support.craft.do/en/introduction/offline)、[助手](https://www.craft.do/assistant) ·
Typst：[开源](https://typst.app/open-source/)、[价格](https://typst.app/pricing/)、[web app](https://typst.app/docs/web-app/) ·
Quarto（可编程文档的参考，没有同步）：[仓库](https://github.com/quarto-dev/quarto-cli)。

</details>
