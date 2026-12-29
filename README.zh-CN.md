<div align="center">

<img src="docs/logo.webp" width="260" alt="Quark Notes 标志：黑洞下方一本打开的书，周围是医学、人工智能、科学、物理、数学和神经网络的符号">

# Quark Notes

**[Português](README.md) · [English](README.en.md) · [Español](README.es.md) · 简体中文**

_本文译自 v0.11.7 版葡萄牙语 README。如有出入，以葡萄牙语版本为准。_

### 像写书一样写作，像在实验室一样研究，分享时不交出钥匙。

为认真写作的人打造的笔记应用：带排版预览的文档、无限画板、每天的任务、从文献综述一路到 ABNT 格式论文的全套工具，以及在你自己电脑上运行的 AI。
所有内容都在设备上加密，服务器只负责传递封好的信封。

[![ci](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/ci.yml)
[![安全](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/seguranca.yml/badge.svg?branch=main)](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/seguranca.yml)
[![版本](https://img.shields.io/badge/%E7%89%88%E6%9C%AC-v0.11.7-3949ab?style=flat-square)](CHANGELOG.zh-CN.md)
[![许可证](https://img.shields.io/badge/%E8%AE%B8%E5%8F%AF%E8%AF%81-%E4%B8%93%E6%9C%89-555555?style=flat-square)](#许可证)
[![引擎](https://img.shields.io/badge/%E5%BC%95%E6%93%8E-GPL--3.0-2e7d32?style=flat-square)](engine/LICENSE)

[![零知识](https://img.shields.io/badge/%E9%9B%B6%E7%9F%A5%E8%AF%86-%E5%8A%A0%E5%AF%86-c62828?style=flat-square&logo=letsencrypt&logoColor=white)](docs/SEGURANCA.zh-CN.md)
[![后量子](https://img.shields.io/badge/%E5%90%8E%E9%87%8F%E5%AD%90-ML--KEM%20%C2%B7%20ML--DSA-6a1b9a?style=flat-square)](docs/SEGURANCA.zh-CN.md)
[![离线优先](https://img.shields.io/badge/%E7%A6%BB%E7%BA%BF-%E4%BC%98%E5%85%88-00695c?style=flat-square)](#三个常常打架的愿望)
[![本地 AI](https://img.shields.io/badge/AI-%E5%9C%A8%E8%AE%BE%E5%A4%87%E4%B8%8A-ef6c00?style=flat-square)](#不离开你电脑的-ai)
[![平台](https://img.shields.io/badge/Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-%E6%A1%8C%E9%9D%A2-37474f?style=flat-square)](#运行要求)
[![语言](https://img.shields.io/badge/%E8%AF%AD%E8%A8%80-pt%20%C2%B7%20en%20%C2%B7%20es%20%C2%B7%20zh-1565c0?style=flat-square)](#支持四种语言)

[![Rust](https://img.shields.io/badge/Rust-000000?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Tauri 2](https://img.shields.io/badge/Tauri-2-24c8db?style=flat-square&logo=tauri&logoColor=white)](https://tauri.app)
[![React 19](https://img.shields.io/badge/React-19-087ea4?style=flat-square&logo=react&logoColor=white)](https://react.dev)
[![Material Web](https://img.shields.io/badge/Material_Web-6750a4?style=flat-square&logo=materialdesign&logoColor=white)](https://material-web.dev)
[![Loro CRDT](https://img.shields.io/badge/Loro-CRDT-ff7a00?style=flat-square)](https://loro.dev)
[![SQLCipher](https://img.shields.io/badge/SQLCipher-003b57?style=flat-square&logo=sqlite&logoColor=white)](https://www.zetetic.net/sqlcipher/)
[![WebAssembly](https://img.shields.io/badge/WebAssembly-654ff0?style=flat-square&logo=webassembly&logoColor=white)](https://webassembly.org)
[![llama.cpp](https://img.shields.io/badge/llama.cpp-local-333333?style=flat-square)](https://github.com/ggml-org/llama.cpp)
[![Typst](https://img.shields.io/badge/Typst-239dad?style=flat-square&logo=typst&logoColor=white)](https://typst.app)

[![下载 Windows 版](https://img.shields.io/badge/%E2%AC%87%20Windows-0067b8?style=for-the-badge)](https://github.com/Thedocwhocode/Quark-Notes/releases/download/v0.11.7/Quark-Notes_0.11.7_x64-setup.exe)
[![下载 Mac 版（Apple 芯片）](https://img.shields.io/badge/%E2%AC%87%20Mac%20%C2%B7%20Apple-333333?style=for-the-badge)](https://github.com/Thedocwhocode/Quark-Notes/releases/download/v0.11.7/Quark-Notes_0.11.7_aarch64.dmg)
[![下载 Mac 版（Intel 处理器）](https://img.shields.io/badge/%E2%AC%87%20Mac%20%C2%B7%20Intel-333333?style=for-the-badge)](https://github.com/Thedocwhocode/Quark-Notes/releases/download/v0.11.7/Quark-Notes_0.11.7_x64.dmg)
[![下载 Linux 版（Ubuntu 和 Debian）](https://img.shields.io/badge/%E2%AC%87%20Linux-2e7d32?style=for-the-badge)](https://github.com/Thedocwhocode/Quark-Notes/releases/download/v0.11.7/Quark-Notes_0.11.7_amd64.deb)

**[下载并安装](#下载并安装) · [看看应用](#写文档而不只是文字) · [科研](#从检索到论文) · [运行要求](#运行要求) · [从源代码运行](#四条命令即可开始) · [安全](docs/SEGURANCA.zh-CN.md) · [更新内容](CHANGELOG.zh-CN.md) · [开发历程](#我们如何开发它)**

![带实时预览的编辑器](docs/screenshots/02-editor-e-previa.png)

</div>

---

## 下载并安装

不需要终端，也不需要会编程：点击适合你电脑的文件，打开下载好的文件，然后按屏幕提示操作。

| 你的电脑 | 点击下载 | 大小 |
|---|---|---|
| **Windows** 10 或 11 | **[下载 Windows 版](https://github.com/Thedocwhocode/Quark-Notes/releases/download/v0.11.7/Quark-Notes_0.11.7_x64-setup.exe)** (`.exe`) | 38 MB |
| **Apple 芯片的 Mac**（M1 或更新） | **[下载 Apple 芯片 Mac 版](https://github.com/Thedocwhocode/Quark-Notes/releases/download/v0.11.7/Quark-Notes_0.11.7_aarch64.dmg)** (`.dmg`) | 64 MB |
| **Intel 处理器的 Mac** | **[下载 Intel Mac 版](https://github.com/Thedocwhocode/Quark-Notes/releases/download/v0.11.7/Quark-Notes_0.11.7_x64.dmg)** (`.dmg`) | 69 MB |
| **Linux**：Ubuntu 或 Debian | **[下载 Ubuntu 和 Debian 版](https://github.com/Thedocwhocode/Quark-Notes/releases/download/v0.11.7/Quark-Notes_0.11.7_amd64.deb)** (`.deb`) | 73 MB |
| **Linux**：其他发行版 | **[下载其他 Linux 版](https://github.com/Thedocwhocode/Quark-Notes/releases/download/v0.11.7/Quark-Notes_0.11.7_amd64.AppImage)** (`.AppImage`) | 145 MB |

**我的 Mac 是哪一种？** 打开屏幕角落的苹果菜单，点击*关于本机*。如果显示"芯片 Apple"，选第一种；如果显示"Intel"，选第二种。

**第一次打开时系统会起疑，这是正常的。** 项目还没有微软和苹果的付费证书，所以电脑会说它不认识开发者。这就像门卫请你确认一位新访客。只有从本页下载的文件，才继续操作。

<details>
<summary><b>Windows 分步说明</b></summary>

1. 打开下载的 `.exe` 文件。如果浏览器询问，请选择*保留*。
2. 在蓝色的"Windows 已保护你的电脑"窗口中，点击*更多信息*，再点*仍要运行*。
3. 按安装程序的提示操作，然后从"开始"菜单打开 Quark Notes。

在 Windows 上，使用本地 AI 向笔记提问、生成摘要和翻译暂时还不能用，其余功能都可以。

</details>

<details>
<summary><b>Mac 分步说明</b></summary>

1. 打开 `.dmg` 文件，把 Quark Notes 拖到*应用程序*文件夹。
2. 先尝试打开一次应用，macOS 会拒绝。
3. 前往*系统设置 > 隐私与安全性*，点击*仍要打开*。

</details>

<details>
<summary><b>Linux 分步说明</b></summary>

- **Ubuntu 或 Debian（`.deb`）：** 双击文件，点击*安装*，然后输入你的密码。如果没有任何窗口打开，请改用其他发行版的文件。
- **其他发行版（`.AppImage`）：** 右键点击文件，打开*属性*，勾选允许执行，然后双击。

</details>

**完全免费**，可用于个人、学习或工作。可以做什么、不可以做什么，见[许可证](LICENSE)（英语）。

**第一次打开应用时**，你要创建密码，应用会显示 24 个单词。请写在纸上并妥善保管：如果忘记密码，只有它们能打开你的保险库。

## 三个常常打架的愿望

笔记应用通常逼你三选二：**漂亮的写作**（Notion、Bear）、**真正的隐私**（Standard Notes、Notesnook）和**离线可用**（Obsidian、Logseq）。Quark Notes 三者兼得。

想象一本随身携带、带锁的笔记本。没有信号也能用。有人需要读某一页时，你只把那一页的钥匙交给他；而把笔记本从一台设备送到另一台设备的邮差，永远看不到里面写了什么。

| 📴 离线优先 | 🔐 零知识 | 🎓 为科研而生 | 🧠 AI 在你的设备上 |
|:---:|:---:|:---:|:---:|
| 保险库就在你的电脑上，云端是可选的。 | 服务器只存储和转发加密数据块，从不持有任何钥匙。 | 从 PRISMA 筛选到 ABNT 格式的论文，引用都经过核对。 | 提问、摘要、听写和会议都在本机运行，不向任何人发送文字。 |

![功能地图](docs/diagrams/funcionalidades.png)

## 写文档而不只是文字

编辑器使用 [Quarkdown](https://github.com/iamgio/quarkdown)：就是你熟悉的 Markdown，再加上用来搭建真正文档的函数。工具栏按钮会替你写好语法，预览会在你输入时显示排好版的页面。批注固定在文字上，修改建议可以接受或拒绝，两个人可以一起审阅同一段文字。

| | |
|:---:|:---:|
| ![排版预览](docs/screenshots/03-previa.png) | ![笔记封面图库](docs/screenshots/24-galeria-de-capas.png) |
| **预览。** 框、分栏、表格、公式和循环，由 Quarkdown 引擎绘制。 | **封面。** 每个模板都直接显示这篇笔记的数据；选中的那个会成为列表里的缩略图。 |

<details>
<summary><b>制作你自己的封面模板</b></summary>

![带预览的封面模板编辑器](docs/screenshots/25-editor-de-modelo.png)

用 Quarkdown 写封面，并用这篇笔记的数据实时预览。过长的标题会缩小到放得下；如果还是放不下，就在能容纳的行处截断，但不会遮住作者和日期。

</details>

## 每个想法都有合适的形式

不是所有内容都是段落。一篇笔记可以是表格、思维导图、仪表板、一段代码或无限画板，每一种都和其他笔记一样加密并同步。两个人可以同时编辑，互不干扰。

| | |
|:---:|:---:|
| ![表格笔记](docs/screenshots/31-tabela.png) | ![思维导图](docs/screenshots/32-mapa-mental.png) |
| **表格。** 文本、数字、日期、选项和复选框列；排序和筛选不会改动已保存的内容。 | **思维导图。** Tab 新建子节点，Enter 新建同级节点；拖动即可重排，一键变成大纲。 |
| ![带区块的仪表板](docs/screenshots/33-painel.png) | ![代码旁的 Mermaid 图](docs/screenshots/34-mermaid.png) |
| **仪表板。** 12 列网格上的区块：一篇笔记、最近的笔记、本周任务和计数器。 | **代码与 Mermaid。** 为 142 种语言着色；写 Mermaid 时，图会画在文字旁边。 |

<details>
<summary><b>无限画板</b></summary>

| | |
|:---:|:---:|
| ![无限画板](docs/screenshots/04-quadro-branco.png) | ![用文字整理画板](docs/screenshots/20-organizar-quadro.png) |
| **画板。** 形状、箭头、文字，以及作为卡片的笔记，用 Rust 编写并编译为 WebAssembly。 | **整理。** 用你自己的话说出要连接、对齐或添加什么；Ctrl+Z 可以撤销。 |
| ![粘贴 Mermaid 流程图](docs/screenshots/18-colar-mermaid.png) | ![画板上的图](docs/screenshots/19-diagrama-no-quadro.png) |
| **图。** 粘贴一段 Mermaid 流程图，或从一篇笔记生成。 | **结果。** 它会变成可以像其他形状一样编辑的图形。 |

</details>

## 把想法连起来

输入 `[[` 并选一篇笔记：链接就在那里生成，目标笔记会列出所有指向它的笔记。关系图显示整个网络，可按文件夹、类型和日期筛选，并推荐还没有相互链接的相似笔记。想展示成果时，可以把笔记导出为静态网站，在任何浏览器中打开。

![笔记关系图](docs/screenshots/35-grafo.png)

## 你的一天，也在同一个保险库里

完整的计划工具，和笔记一样加密，不依赖网络。

| | |
|:---:|:---:|
| ![看板中的任务](docs/screenshots/26-tarefas-quadro.png) | ![当天日程](docs/screenshots/27-hoje.png) |
| **任务。** 支持四种语言的一行快速输入（"交摘要 周五 #论文 p2"），项目可用列表或看板查看，支持子任务和重复。 | **今天。** 把任务拖到 15 分钟的网格上，看看这一天是否还排得下。 |
| ![番茄钟](docs/screenshots/28-pomodoro.png) | ![笔记中的任务](docs/screenshots/30-tarefas-da-nota.png) |
| **番茄钟。** 专注时间关联到任务，并与预估对比；关掉窗口也不会丢失计时。 | **笔记中的任务。** `- [ ]` 复选框一键变成任务，每个任务都能打开它来自的笔记。 |

<details>
<summary><b>提醒和二维码</b></summary>

![二维码](docs/screenshots/29-qr-code.png)

**提醒**通过系统本身送达，即使窗口最小化或保险库已锁定（此时不会说明是哪项任务）。**二维码**可由链接或文字在本机生成，保存为 PNG 或 SVG。

</details>

## 从检索到论文

为靠论文生活的人准备：文献综述的每一步都有自己的工具，一步的产出直接进入下一步，全程不离开保险库。

![从检索到论文](docs/diagrams/pesquisa.png)

| | |
|:---:|:---:|
| ![系统综述筛选](docs/screenshots/38-triagem.png) | ![PRISMA 2020 流程图](docs/screenshots/39-prisma.png) |
| **筛选。** 导入检索结果（RIS、BibTeX、CSL-JSON），去重，再按标题、摘要和全文判定，摘要就写在标题下方；两位审稿人盲审，并计算 Cohen's kappa。 | **PRISMA 2020。** 流程图自动绘制，数字前后对得上；可导出为 SVG 和 CSV。 |
| ![带高亮的 PDF 阅读器](docs/screenshots/36-leitor-pdf.png) | ![数据提取矩阵](docs/screenshots/37-matriz.png) |
| **PDF 阅读器。** PDF 加密保存在保险库中；一段高亮可以变成笔记或复习卡片，Ctrl+F（Mac 上是 ⌘F）可在整个文件中查找。 | **数据提取矩阵。** 每篇论文一行、每个变量一列，每个答案都附页码和原文片段；本地 AI 可以给出建议。 |
| ![间隔复习](docs/screenshots/40-revisao.png) | ![分章节的手稿](docs/screenshots/41-manuscrito.png) |
| **间隔复习。** 高亮按 FSRS 的安排在合适的时间回来，卡片会先提问，再显示原文片段。 | **手稿。** 论文按章节组织，有字数目标、可比较的版本，并可输出 ABNT 格式的 PDF（Typst）和 DOCX。 |

![核对参考文献](docs/screenshots/42-conferir-referencias.png)

**核对参考文献**会找出没有对应条目的引用、从未被引用的条目，以及已撤稿的论文（依据 Retraction Watch 数据库，只在你同意后下载）。输入 `@doi:` 或 `@pmid:` 即可引用，可导入你的 Zotero 文库，并生成 ABNT 格式的参考文献表。每次检索的日期可以按你的语言习惯书写，也可以写成 2026-12-24，应用会用文字复述一遍供你核对。

<details>
<summary><b>论文文库</b></summary>

| | |
|:---:|:---:|
| ![文件夹中的论文文库](docs/screenshots/22-biblioteca.png) | ![在正文旁打开的论文卡片](docs/screenshots/23-ficha-do-artigo.png) |
| **文库。** 论文以表格列出，可按文字、研究类型和年份筛选。 | **卡片。** 标题、作者、期刊、DOI 和研究类型，从 PDF 读取，或在你允许后从网上获取。 |

</details>

## 不离开你电脑的 AI

所有 AI 功能都是可选的，并在这台电脑上运行：llama.cpp 搭配 Gemma 4 或 Qwen3，Whisper 负责语音，EmbeddingGemma 2 负责语义搜索。模型只下载一次，并用 SHA-256 校验。只有你自己开启并使用自己的密钥时，云端才会参与。

> **在 Windows 上**，语言模型服务器（Gemma 4 或 Qwen3）暂时还不能运行：提问、摘要和翻译需要 Linux 或 macOS，或使用你自己密钥的云端；会议摘要从不交给云端，需要 Linux 或 macOS。听写、会议转写和语义搜索（使用 e5-small）在 Windows 上同样可用。

- **向笔记提问。** 回答附带引用，点击即可打开来源笔记。写"Remember that …"，就会在保险库里留下一条记忆，供以后的对话使用。
- **语义搜索。** 搜"高血压"能找到写着"血压偏高"的笔记，搜"生存曲线"能找到 PDF 里的那张图。
- **助手和翻译。** 摘要、列任务、写一段文字或翻译笔记，结果总是放在你选择的副本里。
- **随处听写。** 一个快捷键开始录音，Whisper 写成文字，文字变成笔记或进入剪贴板。
- **会议。** 麦克风和系统声音分开录制，实时转写，为说话人编号，并生成包含决定和任务的摘要。

![会议不离开你的电脑](docs/diagrams/reuniao.png)

| | |
|:---:|:---:|
| ![语音窗口](docs/screenshots/43-voz.png) | ![会议窗口](docs/screenshots/44-reuniao.png) |
| **语音。** 模型、全局快捷键和说话人分离器（28 MB），都在这里下载和删除。 | **会议。** 录音前先征得同意，屏幕上有固定提示，声音在你选定的期限自动删除。 |

<details>
<summary><b>助手和翻译</b></summary>

| | |
|:---:|:---:|
| ![笔记中的文字助手](docs/screenshots/21-assistente.png) | ![翻译笔记窗口](docs/screenshots/17-traduzir-nota.png) |
| **助手。** 摘要、任务清单或写一段文字。 | **翻译。** 原文保持不变，译文放进同一个文件夹。 |

</details>

## 分享时不交出保险库的钥匙

每篇笔记都有自己的钥匙。分享就是把这把钥匙的副本封好交给对方。移除某人时会更换钥匙，离开的人再也读不到之后的任何内容。

分享和关联第二台设备都要经过同步服务器。目前还没有公共服务器：需要这部分功能的人可以按[步骤说明](docs/COMO-RODAR.zh-CN.md)自己运行一个。应用的其他功能都不需要它。

| | |
|:---:|:---:|
| ![分享笔记](docs/screenshots/05-compartilhar.png) | ![只读模式的笔记](docs/screenshots/10-somente-leitura.png) |
| **角色。** 每个人以读者或编辑者身份加入，名字只有你看得到。 | **只读。** 锁定不只是界面上的：核心会拒绝编辑，服务器会拒绝写入。 |

<details>
<summary><b>联系人、邀请、同步和设备</b></summary>

| | |
|:---:|:---:|
| ![已验证的联系人](docs/screenshots/07-contatos.png) | ![收到的邀请](docs/screenshots/09-convite.png) |
| **联系人。** 当面核对指纹（首次使用即信任，TOFU）。 | **邀请。** 收到的人能看到邀请来自谁，以及这个人是否已经认识。 |
| ![同步](docs/screenshots/06-sincronizacao.png) | ![已关联的设备](docs/screenshots/08-aparelhos.png) |
| **同步。** 随时开启或关闭。 | **设备。** 账户的设备列表，可以吊销丢失的设备。 |

</details>

## 会自我防御的保险库

密码通过 Argon2id 打开保险库，并且从不离开设备；忘记密码时，24 个单词可以恢复一切。邀请使用混合信封（X25519 加 ML-KEM-1024）和双重签名（Ed25519 加 ML-DSA-87），让未来的量子计算机也打不开今天传输的内容。

| | |
|:---:|:---:|
| ![锁定的敏感笔记](docs/screenshots/45-nota-sensivel.png) | ![访问日志](docs/screenshots/46-diario-de-acesso.png) |
| **敏感笔记。** 保险库里一个上锁的抽屉：病例需要再次输入密码，不出现在搜索和预览中，也永远不会交给云端 AI。 | **访问日志。** 敏感笔记的每次打开、导出或分享都会记成一行，日志会显示是否有记录被改动。 |

![服务器能看到这篇笔记的什么](docs/screenshots/47-playground.png)

**服务器能看到什么。** 一个演示窗口并排显示笔记本身和真正传输的密封信封。

- **闲置锁定**：经过你设定的时间后保险库自动关闭，钥匙离开内存。
- **全部导出和删除账户**：所有笔记以开放格式导出到一个文件夹；账户在应用和服务器上一并删除，并附带回执。
- **保留期限**：会议的声音和转写在选定的日子自动删除；如果当天保险库是锁着的，则在下次打开时删除。
- **PDF 在单独的进程中读取**，图片去除元数据后重新绘制，让恶意文件远离保险库。在 Linux 上，系统还会锁住这个进程（seccomp，以及内核支持时的 Landlock）；在 macOS 上它有文件和处理器限制；在 Windows 上还缺少这道锁。
- **需要时更换钥匙**：如果你怀疑旧的 24 个单词已经泄露，可以换成新的；"忘记早期版本"可以清理一篇笔记的历史。
- **电脑自带的杀毒软件**：如果装有 ClamAV 或 Microsoft Defender，应用可以在保存附件副本之前先询问它。根据 Windows 的设置，Defender 可能会把文件发送给微软，遇到这种情况应用会先问你。

为 HIPAA、ISO 27001、SOC 2 和 GDPR/LGPD 设计的控制措施整理在 **[合规](docs/CONFORMIDADE.md)**（葡萄牙语）中；这并不是认证。钥匙如何配合、每种攻击如何被挡住：**[Quark Notes 的安全](docs/SEGURANCA.zh-CN.md)**。

<details>
<summary><b>解锁与弱密码</b></summary>

| | |
|:---:|:---:|
| ![解锁保险库](docs/screenshots/01-desbloqueio.png) | ![弱密码被拒绝](docs/screenshots/11-senha-fraca.png) |
| **解锁。** 磁盘上不留任何明文。 | **弱密码。** 强度计会说明原因，按钮保持不可用。 |

</details>

## 支持四种语言

| | |
|:---:|:---:|
| ![启动时选择语言](docs/screenshots/15-escolher-idioma.png) | ![简体中文界面](docs/screenshots/16-app-em-chines.png) |
| **葡萄牙语、英语、西班牙语和简体中文**，无需重启即可切换。 | **笔记内容不变。** 只有界面语言会切换。 |

## 运行要求

第一次打开 AI 时，应用会测量内存和处理器核心数，并推荐合适的模型，就像一辆会自动切换到节能模式的车。不用 AI 的话，任何较新的电脑都能运行。

| 系统 | 版本 |
|---|---|
| **Windows** | 10 或 11，64 位（系统自带 WebView2） |
| **macOS** | 11 或更新版本，Intel 或 Apple Silicon；会议中录制系统声音需要 macOS 14.6+ |
| **Linux** | x64，需要 WebKitGTK 4.1（Ubuntu 22.04+、Fedora 38+）；声音通过 PulseAudio 或 PipeWire |

| 用途 | 内存 | 额外磁盘 |
|---|---|---|
| 笔记、保险库、任务和同步 | 4 GB | 约 150 MB |
| 语义搜索（EmbeddingGemma 2 或 e5-small） | 4 至 8 GB | 0.3 至 0.5 GB，搜索图片另需 0.55 GB |
| 听写和会议（Whisper） | 4 GB | 61 至 575 MB，区分说话人另需 28 MB |
| 轻量 AI · Gemma 4 E2B（Linux 和 macOS） | 8 GB | 约 2.8 GB |
| 默认 AI · Gemma 4 E4B（Linux 和 macOS） | 16 GB | 约 4.6 GB |

在使用 Intel 或 AMD 处理器的电脑上，语言模型需要 AVX2 指令集：Intel 从 2013 年起、AMD 从 2015 年起的处理器都具备；如果缺少，应用会说明。安装包在 macOS 上使用显卡（Metal），在 Linux 上只使用处理器。要使用 Vulkan 或 CUDA，请按[贡献指南](CONTRIBUTING.md#ia-local-em-modo-de-desenvolvimento)（葡萄牙语）自行编译模型服务器。包含 Qwen3 和速度估算的完整表格见[成熟度计划](docs/PLANO-DE-MATURIDADE.md#requisitos-para-rodar)（葡萄牙语）。

## 更新与开场

**带签名的更新。** 应用最多每 12 小时查找一次新版本，并在屏幕一角显示一张卡片。你点一下开始下载，再点一下重启。这就像一盒封好的药：只有封条是 Quark Notes 的、批号也与公告一致，包裹才会打开。可以在**安全 > 应用版本**中关闭这项提醒。

每个版本如何产生和签名，见**[发布一个版本](docs/PUBLICAR-VERSAO.md)**（葡萄牙语）。

**开场动画。** 打开应用时，黑洞亮起，一本魔法书放出六个符号：医学、人工智能、科学、物理、数学和神经网络。密码栏早已在后面准备好，按下第一个键或第一次点击就会结束动画。如果你的系统要求减少动态效果，它就不会播放。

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

![成熟度计划的各个阶段](docs/diagrams/plano-maturidade.png)

[成熟度计划](docs/PLANO-DE-MATURIDADE.md)（葡萄牙语）把开发分成多个阶段，每个阶段都交付能独立使用的功能。应用里已经有的：

| 方面 | 你已经可以做的 |
|---|---|
| **写作** | 带预览的文档、画板、表格、思维导图、仪表板和代码；批注、修改建议和笔记之间的链接。 |
| **研究** | 从 PRISMA 筛选和提取矩阵，到 ABNT 格式的学位论文，可导出 PDF 和 Word。 |
| **安排一天** | 任务、日程、番茄钟和二维码。 |
| **在设备上使用 AI** | 带引用的提问、摘要、翻译、听写和会议（本地语言模型暂时还不能在 Windows 上运行）。 |
| **保护与分享** | 加密的保险库，以及按笔记分享并设置角色。分享需要同步服务器，目前由每个人自行运行。 |
| **带出应用** | 把一个文件夹的笔记变成网站，不需要服务器。 |

**现在轮到测试者了。** 应用暂不开放，先交给一小群受邀的人；他们的反馈决定接下来做什么。留待以后的想法见 **[下一步计划](docs/PROXIMOS-PASSOS.zh-CN.md)**，每个版本的变化见 **[CHANGELOG](CHANGELOG.zh-CN.md)**。

## 四条命令即可开始

需要稳定版 Rust（加上 `wasm32-unknown-unknown` 目标和 `wasm-bindgen-cli`）、Node 22+ 与 pnpm 10，在 Linux 上还需要 WebKitGTK 库：

```bash
pnpm install
./scripts/stage-engine.sh debug      # Quarkdown 引擎，作为 sidecar
./scripts/build-canvas.sh release    # 画板，编译为 WebAssembly
pnpm --filter @quark/desktop tauri dev
```

想看到截图里那样内容丰富的应用？演示保险库、同步服务器和本地 AI 的说明见 **[如何运行](docs/COMO-RODAR.zh-CN.md)**。

## 深入了解

| 想了解 | 阅读 |
|---|---|
| 从 React 到中继，各部分如何配合 | [架构](docs/ARQUITETURA.zh-CN.md) |
| 钥匙、威胁、扫描器和渗透测试 | [安全](docs/SEGURANCA.zh-CN.md) · [威胁模型](docs/MODELO-DE-AMEACAS.md)（葡萄牙语） |
| HIPAA、ISO 27001、SOC 2 和 GDPR/LGPD 的控制措施 | [合规](docs/CONFORMIDADE.md)（葡萄牙语） |
| 编译、运行、测试和防回归关卡 | [如何运行](docs/COMO-RODAR.zh-CN.md) |
| 任务的日期、重复和快速输入 | [计划工具](docs/PLANEJADOR.md)（葡萄牙语） |
| 与 15 款应用的对比及资料来源 | [对比](docs/COMPARACAO.zh-CN.md) |
| 安装包如何产生、如何签名 | [发布一个版本](docs/PUBLICAR-VERSAO.md)（葡萄牙语） |
| 每个版本改了什么、为什么改 | [CHANGELOG](CHANGELOG.zh-CN.md) |
| 项目走过的路，一个决定接一个决定 | [历史](docs/HISTORIA.zh-CN.md) |

## 参与贡献

| 文件 | 用途 |
|---|---|
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | 准备环境、运行关卡并提交 pull request |
| [`SECURITY.md`](SECURITY.md) | 私下报告安全漏洞，不要公开发 issue |
| [`SUPPORT.md`](SUPPORT.md) | 在哪里求助，以及绝不能发送什么（密码、恢复短语） |
| [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) | 我们在 issue 和 pull request 中如何相处 |

## 许可证

**使用是免费的**，包括学习和工作用途；但不允许出售、再分发或在其他产品中使用其代码。完整文本见**[许可证](LICENSE)**（英语）。

整个仓库为专有软件，**但** `engine/` 文件夹除外：它是一个独立程序，采用 GPL-3.0-only 许可（见 [`engine/LICENSE`](engine/LICENSE)）。应用只把引擎作为独立进程使用，不与其共享任何代码。原版 Quarkdown 出自 [iamgio/quarkdown](https://github.com/iamgio/quarkdown)；`qd-engine` 是用 Rust 独立重写的版本。每个依赖和每个下载模型的许可证见 [`docs/LICENCAS.md`](docs/LICENCAS.md)。

会议录制和全局听写快捷键的灵感来自 Zackriya Solutions 的 [Meetily](https://github.com/Zackriya-Solutions/meetily) 和 [OpenWhispr](https://github.com/OpenWhispr/openwhispr)，两者均采用 MIT 许可证。我们借鉴的是思路，而不是代码。说话人分离器使用 3D-Speaker 的 CAM++ 模型，由 [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) 分发，两者均采用 Apache-2.0 许可证。致谢也列在 [`docs/LICENCAS.md`](docs/LICENCAS.md) 中。

## 我们如何开发它

Quark Notes 由一个人和一个 AI（Claude Code）在对话中写成。这就像一处工地，有房主，也有工头：房主说明房子需要什么，并批准每个阶段；工头提出方案、动手建造，再证明墙是直的。从 2026 年 11 月 30 日的 v0.1 到 2026 年 12 月 26 日的 v0.11.7，[葡萄牙语 CHANGELOG](CHANGELOG.md) 记录了 173 个版本。

### 走过的路与做出的决定

| 时间 | 加入了什么 | 遇到的问题 | 决定了什么，为什么 |
|---|---|---|---|
| 11 月 30 日 · v0.1 | 加密保险库、文档引擎、画板、同步 | 引擎是 GPL，应用不是 | 引擎作为独立进程运行，只通过消息通信，不共享代码 |
| 11 月 30 日 · v0.2 | 角色、更换钥匙、吊销 | 离开一篇笔记的人还能读到后来的内容 | 移除某人时更换笔记的钥匙 |
| 11 月 30 日 · v0.2.8 | 成熟度计划 | 要做的事很多，却没有顺序 | 分成多个阶段，每个阶段都交付能独立使用的东西 |
| 11 月 30 日至 12 月 1 日 · v0.3 至 v0.5 | 语义搜索、语音、向笔记提问、记忆 | 原计划要在数据库里加载 C 扩展 | 用纯 Rust 的模型和普通数据表，因为项目禁止 `unsafe` 代码；应用先搜索，模型再回答，并附上引用 |
| 12 月 1 日至 2 日 · v0.6 至 v0.8 | 四种语言、助手、图表 | 小模型会出错 | 模型提议，核心检查，一次 Ctrl+Z 即可撤销；云端只用本人自己的密钥 |
| 12 月 2 日 · v0.9.0 至 v0.9.16 | 科研文库 | PDF 里可能带着另一篇论文的数据 | 每项数据都注明来源，联网必须先获得允许 |
| 12 月 3 日至 6 日 · v0.9.18 至 v0.9.57 | 加密审计 | 有些规则只靠服务器保证 | 先写威胁模型，再写代码：带签名的编辑、后量子密钥、真正的删除 |
| 12 月 6 日至 7 日 · v0.9.58 至 v0.9.67 | 防范恶意文件 | PDF 可能攻击读取它的程序 | 服务器从不解析文件；设备在单独的进程中读取 PDF |
| 12 月 7 日至 11 日 · v0.9.68 至 v0.9.79 | 任务、表格、思维导图、仪表板、代码 | 任务功能的灵感来自一个 AGPL 项目 | 净室做法：先写[规格说明](docs/PLANEJADOR.md)（葡萄牙语），再写代码，不抄任何内容 |
| 12 月 11 日至 14 日 · v0.9.82 至 v0.9.98 | ABNT、PDF 阅读器、PRISMA、学位论文 | 现成的 ABNT 样式遵循的是 2002 年的标准 | 自己编写样式，并用 Typst 为论文排版 |
| 12 月 14 日至 15 日 · v0.9.99 至 v0.10.5 | 链接、关系图、网站 | 链接可能泄露一篇秘密笔记的标题 | 链接只保存笔记的编号；发布先从免费导出网站开始 |
| 12 月 15 日至 22 日 · v0.10.6 至 v0.10.31 | Gemma 4、会议、敏感笔记 | 默认用哪个模型？ | 实测：在同一台机器上让三个模型回答 50 个问题，由结果决定 |
| 12 月 22 日至 26 日 · v0.10.32 至 v0.11.7 | 端到端测试、品牌、安装包 | 现在要不要托管服务器 | 暂时不用 VPS：应用在每个人的电脑上运行，配有安装包和带签名的更新 |

### 谁做了什么

| 人 | AI | 机器 |
|---|---|---|
| 说明应用需要什么，以及先后顺序 | 调研各种方案并写出计划 | 关卡在每次改动时检查格式、测试和许可证 |
| 有多条路可走时做选择 | 编写代码、测试和这些文档 | 三个扫描器查找密钥、危险代码和有漏洞的依赖 |
| 批准每一个新依赖 | 审计自己的工作，并记录发现的问题 | 自动审阅工具（CodeRabbit）在 pull request 中留言 |
| 批准合并到 `main`，并负责发布 | 修复问题，并附上一个没有修复就会失败的测试 | 模糊测试器每周以及每次改动时尝试损坏的输入 |

支撑这一切的是测试规则：只有存在一个撤销修复后就会失败的测试，这个修复才算数。否则，"已修复"只是修复者的一面之词。

### 教会我们的错误

- **通过测试不等于在应用里能用。** Mermaid 图在测试中能显示，在安装好的应用里却失败了（v0.10.32）。后来，从头到尾实际使用一遍，又发现了测试看不到的问题：有 2,000 篇论文时列表会卡住 15.8 秒；在葡萄牙语里表示一千五百的"1.500"，在表格里变成了 1.5（v0.10.34）。
- **测量也能发现缺陷。** 比较模型时，三个模型都答错了同样的两个问题。错的是搜索，不是模型（v0.10.6）。
- **看似显然的东西可能属于别人。** PDF 上印的 DOI 可能是某篇被引论文的，应用因此把文件当作重复而拒绝。现在只认 PDF 自身数据中的 DOI（v0.9.5）。
- **承诺要经得起检查。** "永久删除"曾经仍在服务器上留下加密副本。审计发现了这一点，从 v0.9.45 起，那里的副本也会被删除。

更长的版本，包括没有采用的方案，见**[Quark Notes 的故事](docs/HISTORIA.zh-CN.md)**。
