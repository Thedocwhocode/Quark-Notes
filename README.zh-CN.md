<div align="center">

# Quark Notes

**[Português](README.md) · [English](README.en.md) · [Español](README.es.md) · 简体中文**

_本文译自 v0.9.17 版葡萄牙语 README。如有出入，以葡萄牙语版本为准。_

### 像写书一样写作，像在白板上一样绘图，分享时不交出钥匙。

为认真写作的人打造的笔记应用：带排版预览的文档、无限画板、论文文库，以及在你自己电脑上运行的 AI。
所有内容都在设备上加密，服务器只负责传递封好的信封。

[![ci](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/ci.yml)
[![安全](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/seguranca.yml/badge.svg?branch=main)](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/seguranca.yml)
[![版本](https://img.shields.io/badge/%E7%89%88%E6%9C%AC-v0.9.17-3949ab?style=flat-square)](CHANGELOG.zh-CN.md)
[![许可证](https://img.shields.io/badge/%E8%AE%B8%E5%8F%AF%E8%AF%81-%E4%B8%93%E6%9C%89-555555?style=flat-square)](#许可证)
[![引擎](https://img.shields.io/badge/%E5%BC%95%E6%93%8E-GPL--3.0-2e7d32?style=flat-square)](engine/LICENSE)
[![零知识](https://img.shields.io/badge/%E9%9B%B6%E7%9F%A5%E8%AF%86-c62828?style=flat-square&logo=letsencrypt&logoColor=white)](docs/SEGURANCA.zh-CN.md)

[![Rust](https://img.shields.io/badge/Rust-000000?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Tauri 2](https://img.shields.io/badge/Tauri-2-24c8db?style=flat-square&logo=tauri&logoColor=white)](https://tauri.app)
[![React 19](https://img.shields.io/badge/React-19-087ea4?style=flat-square&logo=react&logoColor=white)](https://react.dev)
[![Material Web](https://img.shields.io/badge/Material_Web-6750a4?style=flat-square&logo=materialdesign&logoColor=white)](https://material-web.dev)
[![Loro CRDT](https://img.shields.io/badge/Loro-CRDT-ff7a00?style=flat-square)](https://loro.dev)
[![SQLCipher](https://img.shields.io/badge/SQLCipher-003b57?style=flat-square&logo=sqlite&logoColor=white)](https://www.zetetic.net/sqlcipher/)
[![WebAssembly](https://img.shields.io/badge/WebAssembly-654ff0?style=flat-square&logo=webassembly&logoColor=white)](https://webassembly.org)

**[看看应用](#写文档而不只是文字) · [马上开始](#四条命令即可开始) · [安全](docs/SEGURANCA.zh-CN.md) · [更新内容](CHANGELOG.zh-CN.md) · [参与贡献](#参与贡献)**

![带实时预览的编辑器](docs/screenshots/02-editor-e-previa.png)

</div>

---

## 三个常常打架的愿望

笔记应用通常逼你三选二：**漂亮的写作**（Notion、Bear）、**真正的隐私**（Standard Notes、Notesnook）和**离线可用**（Obsidian、Logseq）。Quark Notes 三者兼得。

想象一本随身携带、带锁的笔记本。没有信号也能用。有人需要读某一页时，你只把那一页的钥匙交给他；而把笔记本从一台设备送到另一台设备的邮差，永远看不到里面写了什么。

| 📴 离线优先 | 🔐 零知识 | 📐 是文档，不只是文字 | 🧠 AI 在你的设备上 |
|:---:|:---:|:---:|:---:|
| 保险库就在你的电脑上，云端是可选的。 | 服务器只存储和转发加密数据块，从不持有任何钥匙。 | 用 Quarkdown 写变量、框、分栏、表格和公式，并实时预览。 | 提问、翻译、摘要和听写都在本机运行，不向任何人发送文字。 |

## 写文档而不只是文字

编辑器使用 [Quarkdown](https://github.com/iamgio/quarkdown)：就是你熟悉的 Markdown，再加上用来排出真正文档的函数。无需死记任何语法，工具栏按钮会替你写好，预览会在你输入时显示排好的页面。

| | |
|:---:|:---:|
| ![排版预览](docs/screenshots/03-previa.png) | ![笔记封面图库](docs/screenshots/24-galeria-de-capas.png) |
| **预览。** 框、分栏、表格、公式和循环，由 Quarkdown 引擎绘制。 | **封面。** 每个模板都直接显示这篇笔记自己的信息；选中的封面会成为列表中的缩略图。 |

<details>
<summary><b>制作你自己的封面模板</b></summary>

![带预览的封面模板编辑器](docs/screenshots/25-editor-de-modelo.png)

用 Quarkdown 写封面，并用这篇笔记的信息实时预览。过长的标题会缩小到能放下为止；如果还是放不下，就只保留放得下的行，作者和日期不会被挡住。

</details>

## 在无限画板上思考

笔记旁边是一块用 Rust 编写、编译为 WebAssembly 的白板。它和笔记使用同一套同步机制，两个人可以一起绘图而互不干扰。

| | |
|:---:|:---:|
| ![无限画板](docs/screenshots/04-quadro-branco.png) | ![用文字整理画板](docs/screenshots/20-organizar-quadro.png) |
| **画板。** 图形、箭头和文字，撤销与重做会尊重来自其他设备的修改。 | **整理。** 用自己的话说出要连接、对齐或添加什么；一次全部完成，Ctrl+Z 即可撤销。 |
| ![粘贴 Mermaid 流程图](docs/screenshots/18-colar-mermaid.png) | ![画板上的图表](docs/screenshots/19-diagrama-no-quadro.png) |
| **图表。** 粘贴 Mermaid 流程图，或根据一篇笔记生成。 | **结果。** 它会变成可以像其他图形一样编辑的图形，放在原有内容下方。 |

## 不离开你电脑的 AI

所有 AI 功能都是可选的，并在本机运行（llama.cpp 加 Gemma 4 或 Qwen3、Whisper，以及一个语义搜索模型）。模型只下载一次，并用 SHA-256 校验。只有你主动开启，并使用你自己的密钥，才会用到云端。

- **向笔记提问。** 回答附带引用，点击即可打开来源笔记。
- **按语义搜索。** 搜“高血压”能找到写着“血压偏高”的笔记。
- **助手。** 总结笔记、列出任务或撰写段落，内容只放到你选择的位置。
- **翻译。** 用所选语言生成一篇新笔记，并保留格式。
- **语音。** 听写笔记，或转写音频文件。

| | |
|:---:|:---:|
| ![笔记中的写作助手](docs/screenshots/21-assistente.png) | ![翻译笔记对话框](docs/screenshots/17-traduzir-nota.png) |
| **助手。** 总结、列出任务或撰写段落。 | **翻译。** 原笔记保持不变，译文放在同一文件夹中。 |

## 你的科研文库

为天天和论文打交道的人准备：“科研”标签页能把一个文件夹变成文库。

| | |
|:---:|:---:|
| ![文件夹中的论文文库](docs/screenshots/22-biblioteca.png) | ![在正文旁打开的论文信息卡](docs/screenshots/23-ficha-do-artigo.png) |
| **文库。** 论文以表格列出，可按文字、研究类型和年份筛选。 | **信息卡。** 标题、作者、期刊、DOI 和研究类型，从 PDF 或经你许可从网上读取。 |

- **PDF 存入保险库**，和笔记一样加密，并同步到你的其他设备。
- **在 PDF 内搜索**，支持关键词和语义。
- **结构化摘要**（PICOT，或与研究类型相符的提纲），由本地 AI 生成。
- **参考文献**支持 BibTeX、RIS 和 CSL-JSON，可与 Zotero、Mendeley 或 EndNote 互相导入导出。
- **带图标和颜色的文件夹**，一眼就能找到每个主题。
- **数据提取矩阵**：每篇文章一行、每个变量一列，每个答案可附上支撑它的页码和摘录；可导出为 CSV 和电子表格。
- **系统综述筛选**：导入各数据库的检索结果（RIS、BibTeX、CSL-JSON），去除重复项，先按标题和摘要、再按全文作出决定并注明理由，绘制数字能对上的 PRISMA 2020 流程图；两位评审者可盲法筛选，并排显示分歧、由团队裁定并计算 Cohen kappa；可导出为 SVG 和 CSV。
- **高亮的间隔复习**：一键把 PDF 中的高亮变成卡片，“复习”标签页会在合适的时间把它带回来，由 FSRS 算法的日程和你的回答（忘了、困难、良好、容易）决定何时再出现。
- **分章书稿**：把论文或文章写成由笔记组成的大纲，每章、每节或每小节一篇笔记，各自统计字数并可设目标，整体目标以进度条显示；可按顺序导出为一个 Markdown 文件。

## 分享时不交出保险库的钥匙

每篇笔记都有自己的钥匙。分享就是把这把钥匙的副本封好交给对方。移除某人时钥匙会更换，离开的人再也读不到之后的任何内容。

| | |
|:---:|:---:|
| ![分享笔记](docs/screenshots/05-compartilhar.png) | ![只读模式的笔记](docs/screenshots/10-somente-leitura.png) |
| **角色。** 每个人以读者或编辑者身份加入，并带有一个只有你能看到的名字。 | **只读。** 锁定不只是界面效果：核心会拒绝编辑，服务器会拒绝写入。 |

<details>
<summary><b>联系人、邀请、同步与设备</b></summary>

| | |
|:---:|:---:|
| ![已验证的联系人](docs/screenshots/07-contatos.png) | ![收到的邀请](docs/screenshots/09-convite.png) |
| **联系人。** 当面核对的指纹（首次使用即信任，TOFU）。 | **邀请。** 收件人能看到邀请来自谁，以及此人是否已经认识。 |
| ![同步](docs/screenshots/06-sincronizacao.png) | ![已关联的设备](docs/screenshots/08-aparelhos.png) |
| **同步。** 随时开启或关闭。 | **设备。** 账户的设备列表，可吊销丢失的设备。 |

</details>

## 会自我防御的保险库

密码通过 Argon2id 打开保险库，且从不离开设备。弱密码会被拒绝，连续输错需要等待；忘记密码时，24 个单词就能恢复一切。三个扫描器和 32 项攻击测试守护每一次改动。

| | |
|:---:|:---:|
| ![解锁保险库](docs/screenshots/01-desbloqueio.png) | ![弱密码被拒绝](docs/screenshots/11-senha-fraca.png) |
| **解锁。** 磁盘上没有任何明文。 | **弱密码。** 强度条会说明原因，按钮保持禁用。 |

钥匙如何组合、服务器能看到什么、每种攻击如何被挡住：**[Quark Notes 的安全](docs/SEGURANCA.zh-CN.md)**。

## 支持四种语言

| | |
|:---:|:---:|
| ![进入时选择语言](docs/screenshots/15-escolher-idioma.png) | ![简体中文界面](docs/screenshots/16-app-em-chines.png) |
| **葡萄牙语、英语、西班牙语和简体中文**，切换无需重启。 | **笔记内容不变。** 只有界面切换语言。 |

## 已经可用的全部功能

<details>
<summary><b>完整功能图</b></summary>

![功能图](docs/diagrams/funcionalidades.png)

| 领域 | 已经可用 |
|---|---|
| **写作** | Quarkdown 实时预览、按钮式编辑器、引擎 88 个函数的目录、带图标和颜色的文件夹、置顶笔记、关键词与语义搜索、回收站和 Quarkdown 封面。 |
| **无限画板** | Rust/WASM 实现的图形、箭头和文字；尊重其他设备的撤销；从笔记或 Mermaid 生成图表；画板会先核对再执行的文字指令。 |
| **本地 AI** | 带引用的笔记问答、翻译、编辑器助手、用 Whisper 听写和转写、论文结构化摘要。云端可选，使用你自己的密钥。 |
| **科研** | 按文件夹的文库、保险库中的加密 PDF、PDF 内搜索、CSL-JSON 信息卡、经许可从 Crossref 或 OpenAlex 获取 DOI、可选 GROBID、BibTeX 和 RIS。 |
| **任务** | 四种语言的一行快速录入、收件箱、即将到来、列表或看板（Kanban）形式的项目、子任务、重复任务和 30 天回收站，全部加密并同步。 |
| **今天** | 当天的日程：把任务拖到 15 分钟的网格上预留时间，拉动时间块的下边缘改变时长，用进度条看一天是否还装得下计划的工时；也可按周查看。 |
| **番茄钟** | 25 分钟专注，5 分钟和 15 分钟休息，时长可调；把专注关联到任务，时间就记到这个任务上，并与预估对比。计时在保险库里进行，关掉窗口也不会丢。 |
| **二维码** | 链接或文本随输入即时生成二维码，全部在这台电脑上完成；可复制为图片或保存为 PNG、SVG，有四个纠错等级。 |
| **提醒** | 为每个任务选择提醒时间（准时、提前几分钟，或提前几天的固定时间），通知由系统本身发出，即使窗口已最小化；专注结束时也会通知。无需联网，还可以隐藏任务内容。 |
| **笔记里的任务** | 每篇文本笔记都显示关联到它的任务；`- [ ]` 复选框一键变成任务，不会重复，助手的任务清单也可以。在“任务”标签页里，点一下任务旁边的笔记名称就能打开它来自的笔记。 |
| **表格** | 表格笔记，支持文本、数字、日期、选项和复选框列；排序和筛选不改动已保存的内容，两个人同时编辑不同单元格也不会丢失任何修改。 |
| **思维导图** | 中心主题在左，分支在右；Tab 添加子想法，Enter 添加同级，拖动即可重排，可折叠分支，一键把导图变成大纲。 |
| **仪表板** | 用区块在 12 列网格上搭建的页面：一篇笔记、最近的笔记、本周任务和计数器，全部自动更新，也能用键盘排列。 |
| **代码笔记** | 为 142 种语言着色的代码片段（Python、R、Julia、SQL、LaTeX 等排在前面），带行号和“复制代码”；应用只保存和着色，从不运行代码。选择 Mermaid 时，图表会画在文字旁边。 |
| **安全** | SQLCipher 保险库、基于 Argon2id 和 HKDF 的密钥层级、BIP39 恢复短语、密码从内存中清除。 |
| **同步** | 可选，通过 WebSocket，用短语关联设备，支持吊销和历史修剪。 |
| **分享** | 按笔记分享，带角色、已验证联系人，移除成员时更换钥匙。 |

</details>

## 为什么不用别的应用？

| 应用 | 离线 | 端到端加密 | 加密分享 | 画板 | 可编程文档 |
|---|:---:|:---:|:---:|:---:|:---:|
| **Quark Notes** | **是** | **是，默认开启** | **是，按笔记并带角色** | **是** | **是（Quarkdown）** |
| Obsidian | 是 | 可选（付费 Sync） | ? | 是（Canvas） | 部分（插件） |
| Notion | 部分 | 否 | 否 | 否 | 部分（数据库） |
| Logseq (DB) | 是 | 可选 | 是（测试版） | 是 | 部分（查询） |
| Anytype | 是 | 是，默认开启 | 是，整个空间 | ? | 部分（类型和块） |
| Standard Notes | 是 | 是，默认开启 | ? | 否 | 否 |

? = 未能确认。包含 15 款应用、资料来源以及其他应用领先之处的表格：**[完整对比](docs/COMPARACAO.zh-CN.md)**。

## 未来方向

![成熟度计划各阶段](docs/diagrams/plano-maturidade.png)

[成熟度计划](docs/PLANO-DE-MATURIDADE.md)（葡萄牙语）共二十一个阶段，每个阶段都交付可独立使用的功能。接下来是密码学审计、AI 模型与智能体（附带一个面板，用于开启外部智能体通过 MCP 和命令行的访问）、每日规划器、面向硕士、博士和论文写作的工具（ABNT 参考文献、文献综述和学位论文排版），然后是反向链接与笔记图谱、把笔记发布到网页；最后，在部署之前，加入能看能听的本地 AI、在设备上录制和总结会议，以及参照 HIPAA、ISO 27001、SOC 2 和 GDPR 设计的安全控制。每个版本的变化记录在 **[更新日志](CHANGELOG.zh-CN.md)** 中。

## 四条命令即可开始

需要稳定版 Rust（加上 `wasm32-unknown-unknown` 目标和 `wasm-bindgen-cli`）、Node 22+ 与 pnpm，在 Linux 上还需要 WebKitGTK 库：

```bash
pnpm install
./scripts/stage-engine.sh debug      # Quarkdown 引擎，作为 sidecar
./scripts/build-canvas.sh release    # 画板，编译为 WebAssembly
pnpm --filter @quark/desktop tauri dev
```

想看到截图里那样内容丰富的应用？演示保险库、同步服务器和本地 AI 的说明见 **[如何运行](docs/COMO-RODAR.zh-CN.md)**。

## 深入了解

| 想了解 | 请阅读 |
|---|---|
| 从 React 到中继，各部分如何组合 | [架构](docs/ARQUITETURA.zh-CN.md) |
| 密钥、威胁、扫描器和渗透测试 | [安全](docs/SEGURANCA.zh-CN.md) |
| 编译、运行、测试和防回归关卡 | [如何运行](docs/COMO-RODAR.zh-CN.md) |
| 与 15 款应用的对比及来源 | [对比](docs/COMPARACAO.zh-CN.md) |
| 正在研究的 AI、语音和画板设想 | [下一步](docs/PROXIMOS-PASSOS.zh-CN.md) |
| 每个版本改了什么、为什么改 | [更新日志](CHANGELOG.zh-CN.md) |

## 参与贡献

| 文件 | 用途 |
|---|---|
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | 准备环境、运行关卡并提交 pull request |
| [`SECURITY.md`](SECURITY.md) | 私下报告安全漏洞，不要公开发 issue |
| [`SUPPORT.md`](SUPPORT.md) | 在哪里求助，以及绝不能发送什么（密码、恢复短语） |
| [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) | 我们在 issue 和 pull request 中如何相处 |

## 许可证

整个仓库为专有软件，**但** `engine/` 文件夹除外：它是一个独立程序，采用 GPL-3.0-only 许可（见 [`engine/LICENSE`](engine/LICENSE)）。应用只把引擎作为独立进程使用，不与其共享任何代码。原版 Quarkdown 出自 [iamgio/quarkdown](https://github.com/iamgio/quarkdown)；`qd-engine` 是用 Rust 独立重写的版本。每个依赖和每个下载模型的许可证见 [`docs/LICENCAS.md`](docs/LICENCAS.md)。

即将推出的会议录制和全局听写快捷键，灵感来自 Zackriya Solutions 的 [Meetily](https://github.com/Zackriya-Solutions/meetily) 和 [OpenWhispr](https://github.com/OpenWhispr/openwhispr)，两者均采用 MIT 许可证。我们借鉴的是思路，而不是代码，致谢也列在 [`docs/LICENCAS.md`](docs/LICENCAS.md) 中。
