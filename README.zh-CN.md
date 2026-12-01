<div align="center">

# Quark Notes

**[Português](README.md) · [English](README.en.md) · [Español](README.es.md) · 简体中文**

_本文译自 v0.3.0 版葡萄牙语 README。如有出入，以葡萄牙语版本为准。_

**排版精美的笔记、无限画板与协作，全程零知识。**

用 Quarkdown 写作并实时预览，在无限画板上绘图，再分享给任何你想分享的人，而服务器连一行内容都读不到。

[![ci](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/ci.yml)
[![安全](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/seguranca.yml/badge.svg?branch=main)](https://github.com/Thedocwhocode/Quark-Notes/actions/workflows/seguranca.yml)
[![版本](https://img.shields.io/badge/%E7%89%88%E6%9C%AC-v0.3.0-3949ab?style=flat-square)](#各版本的缺陷修复与调整)
[![许可证](https://img.shields.io/badge/%E8%AE%B8%E5%8F%AF%E8%AF%81-%E4%B8%93%E6%9C%89-555555?style=flat-square)](#许可证)
[![引擎](https://img.shields.io/badge/%E5%BC%95%E6%93%8E-GPL--3.0-2e7d32?style=flat-square)](engine/LICENSE)
[![零知识](https://img.shields.io/badge/%E9%9B%B6%E7%9F%A5%E8%AF%86-c62828?style=flat-square&logo=letsencrypt&logoColor=white)](#安全模型)

[![Rust](https://img.shields.io/badge/Rust-000000?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Tauri 2](https://img.shields.io/badge/Tauri-2-24c8db?style=flat-square&logo=tauri&logoColor=white)](https://tauri.app)
[![React 19](https://img.shields.io/badge/React-19-087ea4?style=flat-square&logo=react&logoColor=white)](https://react.dev)
[![Material Web](https://img.shields.io/badge/Material_Web-6750a4?style=flat-square&logo=materialdesign&logoColor=white)](https://material-web.dev)
[![CodeMirror 6](https://img.shields.io/badge/CodeMirror-6-d30707?style=flat-square)](https://codemirror.net)
[![Loro CRDT](https://img.shields.io/badge/Loro-CRDT-ff7a00?style=flat-square)](https://loro.dev)
[![SQLCipher](https://img.shields.io/badge/SQLCipher-003b57?style=flat-square&logo=sqlite&logoColor=white)](https://www.zetetic.net/sqlcipher/)
[![WebAssembly](https://img.shields.io/badge/WebAssembly-654ff0?style=flat-square&logo=webassembly&logoColor=white)](https://webassembly.org)

**[功能](#功能) · [如何运行](#如何运行) · [安全](#安全模型) · [更新日志](CHANGELOG.md)（葡萄牙语） · [参与贡献](CONTRIBUTING.md)（葡萄牙语）**

![带实时预览的编辑器](docs/screenshots/02-editor-e-previa.png)

</div>

---

## 目录

- [为什么要做 Quark Notes](#为什么要做-quark-notes)
- [应用实际效果](#应用实际效果)
- [功能](#功能)
- [架构](#架构)
- [安全模型](#安全模型)
- [同步与共享](#同步与共享)
- [v0.2 有哪些变化](#v02-有哪些变化)
- [各版本的缺陷修复与调整](#各版本的缺陷修复与调整)
- [Quark Notes 与其他应用对比](#quark-notes-与其他应用对比)
- [下一步计划](#下一步计划)
- [如何运行](#如何运行)
- [安全检查](#安全检查)
- [仓库结构](#仓库结构)
- [贡献、安全与支持](#贡献安全与支持)
- [许可证](#许可证)

---

## 为什么要做 Quark Notes

笔记应用通常逼你在三者中只选两样：**漂亮的写作体验**（Notion、Bear）、**真正的隐私**（Standard Notes、Notesnook）和**离线可用**（Obsidian、Logseq）。Quark Notes 想三者兼得。

想象一本带锁的笔记本，你走到哪儿带到哪儿。本子是你的，没有信号也能用。当你想让别人读某一页时，就把那一页钥匙的副本交给对方，而负责把本子从一处送到另一处的邮递员，永远看不到里面写了什么。这个应用做的正是这件事：

- **离线优先。** 所有内容都存放在你设备上的加密保险库里。云端是可选的。
- **零知识。** 服务器只存储和转发加密的数据块（blob），从不持有任何密钥。
- **是文档，而不只是文本。** Quarkdown 提供变量、方框、分栏、循环、表格和公式，并带有实时排版预览。
- **无限画板。** 一块用 Rust 编写、编译为 WebAssembly 的白板，与笔记共用同一套 CRDT 进行同步。

## 应用实际效果

下面所有图片都是真实应用的截图，运行的是由 [`demo_vault.rs`](apps/desktop/src-tauri/examples/demo_vault.rs) 生成的演示保险库，并通过本地服务器同步。

| | |
|:---:|:---:|
| ![解锁保险库](docs/screenshots/01-desbloqueio.png) | ![排版预览](docs/screenshots/03-previa.png) |
| **解锁。** 密码通过 Argon2id 派生出保险库密钥；磁盘上不留任何明文。眼睛图标可以显示已输入的密码。 | **预览。** Quarkdown 引擎渲染方框、分栏、表格、公式和循环。 |
| ![无限画板](docs/screenshots/04-quadro-branco.png) | ![共享一篇笔记](docs/screenshots/05-compartilhar.png) |
| **无限画板。** 形状、箭头和文字，支持撤销和重做。 | **共享。** 每个人会获得一个角色（读者或编辑者），以及一个只有你能看到的名字。 |
| ![同步](docs/screenshots/06-sincronizacao.png) | ![已验证的联系人](docs/screenshots/07-contatos.png) |
| **同步。** 随时开启或关闭；共享码用于识别你的账户。 | **联系人。** 指纹经过当面核对（首次使用即信任，TOFU）。 |
| ![已关联的设备](docs/screenshots/08-aparelhos.png) | ![收到的邀请](docs/screenshots/09-convite.png) |
| **设备。** 列出账户下的所有设备，可以吊销丢失的设备。 | **邀请。** 接收方能看到邀请来自谁，以及此人是否已是已知联系人。 |

![只读模式下的笔记](docs/screenshots/10-somente-leitura.png)

**只读。** 对于被授予读者角色的人，格式工具栏会被锁定，共享按钮也会消失。这种锁定不只是界面上的：核心会拒绝编辑，服务器也会拒绝写入。

## 功能

![功能地图](docs/diagrams/funcionalidades.png)

| 领域 | 已经可用的功能 |
|---|---|
| **写作** | Quarkdown 实时预览、按钮式编辑器（无需记语法）、包含 88 个引擎函数的目录、文件夹、置顶笔记、搜索、回收站，以及列表中每篇笔记的干净摘要。 |
| **无限画板** | 用 Rust/WASM 实现的形状、箭头和文字；撤销和重做会正确处理来自其他设备的修改。 |
| **本地 AI** | 可选，全部在本机运行：向笔记提问并得到带引用的回答，点击引用即可打开来源笔记（llama.cpp 与 Qwen3），以及用 Whisper 听写和转录音频。模型只下载一次并校验 SHA-256。 |
| **安全** | SQLCipher 保险库、基于 Argon2id 和 HKDF 的密钥层级、BIP39 恢复短语、密码会从内存中清除（`zeroize`）。 |
| **同步** | 可选，基于 WebSocket，支持通过短语关联设备、设备列表与吊销，以及历史裁剪。 |
| **共享** | 按笔记共享，带角色（读者和编辑者）、可命名并可验证指纹的联系人，移除成员时轮换密钥。 |

## 架构

![Quark Notes 架构](docs/diagrams/arquitetura.png)

架构遵循一条简单的规则：**所有敏感决策都在设备上、用 Rust 完成**。React 界面只负责绘制；做决定的是核心。

| 组件 | 职责 |
|---|---|
| `apps/desktop` | Tauri 2 外壳，搭配 React 19、Material Web 和 CodeMirror 6 界面。 |
| `qn-core` | 以 Loro 文档（CRDT）表示的笔记、保险库、联系人、角色，以及不含 I/O 的同步状态机。 |
| `qn-crypto` | 密钥层级：Argon2id、HKDF、XChaCha20-Poly1305、X25519 和 Ed25519。 |
| `qn-store` | 基于 SQLCipher 的本地持久化，带版本化迁移。 |
| `qn-semantic` | 按语义搜索：文本片段、本地模型（candle）生成的向量、相似度排序，以及与字词搜索的融合。 |
| `qn-voice` | 本地语音：重采样到 16 kHz、在停顿处切分、带语音检测的 Whisper、音频文件解码，以及清除凭空生成的句子。 |
| `qn-canvas` | 用 Rust 编写、编译为 WebAssembly 的无限画板。 |
| `qn-sync-proto` / `qn-sync-client` | 消息格式，以及支持断线重连的 WebSocket 客户端。 |
| `qn-sync-server` | 基于 axum 的中继，对加密数据块排序并转发，底层使用 Postgres 或 pgrust。 |
| `qn-engine-client` + `engine/` | `qd-engine` 引擎是 Quarkdown 的 Rust 重写版，作为**独立进程**运行，通过 stdin/stdout 上的 JSON 通信。 |

为什么引擎要放在单独的进程里？因为它采用 GPLv3。只通过消息协议（`engine/protocol/ipc.schema.json`）通信，既能让引擎保持开源，又能让应用的其余部分沿用本仓库的许可证，就像文本编辑器可以调用 `git` 而不必变成 GPL 一样。

## 安全模型

![密钥层级](docs/diagrams/chaves.png)

可以把它想象成一栋装有总钥匙柜的大楼：

1. **密码** 通过 Argon2id 打开钥匙柜。它永远不会离开设备，用完后立即从内存中清除。
2. **主密钥** 放在钥匙柜里，并用 HKDF 派生出各项功能的密钥（本地保险库、身份、同步）。
3. **每篇笔记** 都有自己的密钥。共享一篇笔记，就是交出这把密钥的副本，并用对方的 X25519 公钥封装。
4. **每台设备** 都有一个 Ed25519 身份，用于为每次连接的认证签名；服务器能核验签名，却读不到内容。

服务器能看到的：随机标识符、大小和时间。它永远看不到的：标题、正文、绘图、联系人名称或密钥。

**保险库的大门** 沿用 MedGap 和 Vaga Zero 的同一套登录规范（OWASP ASVS），并针对没有邮箱账户的应用做了调整：

- **新密码** 至少需要 12 个字符，并且不能容易被猜到（zxcvbn，离线运行，评分达到 3，满分 4）。界面上的强度计和拒绝密码的规则是同一段 Rust 代码。
- **连续输错** 密码或 24 个单词：前 5 次不受限制，之后需要等待，等待时间逐次翻倍（从 30 秒到 15 分钟），重启应用也不会重置。
- **修改密码** 前需要先输入当前密码。
- **在服务器上**，服务器根本不接收任何密码，但会按地址限制连接数、签名伪造的登录、新账户和绑定查询。部署在代理之后时，`QN_CLIENT_IP_HEADER` 指定从哪个请求头读取真实地址。

| | |
|:---:|:---:|
| ![被拒绝的弱密码](docs/screenshots/11-senha-fraca.png) | ![被接受的强密码](docs/screenshots/12-senha-boa.png) |
| **弱密码。** 强度计变红，界面会解释原因；按钮保持不可用。 | **强密码。** 由随机单词组成的短语可以通过，按钮随即可用。 |
| ![修改密码](docs/screenshots/13-trocar-senha.png) | ![输错后的等待](docs/screenshots/14-espera-apos-erros.png) |
| **修改密码。** 需要输入当前密码；24 个单词保持不变。 | **连续输错。** 错满五次后，保险库会要求等待一段时间才能再试。 |

## 同步与共享

![同步](docs/diagrams/sincronizacao.png)

![共享](docs/diagrams/compartilhamento.png)

**协议 2** 处理了三种通常被拖到以后再做的情况：

- **真正地移除某人。** 取消共享时，笔记会获得一把新密钥（一个新的“纪元”，由所有者签名），只有留下的人才会收到这把密钥。离开的人仍保留已经读过的内容，但之后的内容一概读不到。
- **知道你在和谁通信。** 某个联系人第一次出现时，应用会保存其指纹（TOFU）。你可以当面核对，将其标记为已验证，并给这个联系人起个名字。
- **在服务器上生效的角色。** 读者无法写入，即使在客户端作弊也不行：中继只接受拥有编辑者角色的人写入。

## v0.2 有哪些变化

v0.1 留下了一份坦诚的“以后再做”清单。这个版本几乎全部解决了：

| v0.1 的问题 | v0.2 中的处理 |
|---|---|
| 被移出笔记的人仍能读到之后的内容 | 取消共享时轮换密钥，使用由所有者签名的纪元 |
| 联系人只是一串十六进制代码 | 指纹、TOFU 验证，以及**由你自己起的名字** |
| 旧邀请可以被重放 | 已见过的邀请会被记录（防重放），头部带有防回滚的 generation 计数 |
| 所有共享都赋予编辑权限 | 读者和编辑者角色，在核心和服务器两端校验 |
| CRDT 历史只增不减 | 在服务器上以某个基线为起点压缩历史 |
| 丢失的设备仍有访问权限 | 设备列表，以及由账户身份签名的吊销 |
| 服务器只在 Postgres 上测试 | CI 也会在 pgrust 上测试 |
| 密码一直留在内存中 | 对密码和派生密钥使用 `zeroize` |
| 远程修改后，画板上的撤销会出错 | 撤销栈会正确处理来自其他设备的修改 |
| 窗口较窄时共享按钮会消失 | 按钮固定在工具栏右侧和画板角落；工具栏在内部滚动 |
| 笔记列表显示原始标记（`.box`、表格行） | 显示干净的纯文本摘要，不含代码、公式或块调用 |
| 编辑器把缩进的调用体渲染成代码 | 移除了缩进代码块规则，与引擎保持一致 |
| 邀请回复后仍保持打开 | 没有剩余邀请时，邀请框会自动关闭 |

以下几项是有意留到之后的版本的：

- **OPAQUE。** 在这里不适用：设备之间的登录已经使用 Ed25519 身份，没有任何密码会到达服务器。
- **中继中的 LISTEN/NOTIFY。** 只有在运行多个服务器进程时才需要；目前一个内存中的 hub 就够了。
- **主密钥轮换。** 需要重新加密整个保险库；将与修改密码一起实现。
- **加密附件。** 笔记中的图片和 PDF，每个文件一把密钥。
- **设备名称。** 目前列表显示的是标识符；一个易读的名字（“工作笔记本”）是顺理成章的下一步。

## 各版本的缺陷修复与调整

这是一份简短的记录，列出每个版本发布后修复或调整的内容，方便想了解变化又不想翻阅 pull request 的人。每项修复都配有一个测试，没有这项修复时该测试就会失败。

### v0.5.0：助手会记住了

**调整**

- 计划第 5 阶段：**Pergunte às notas**（问问你的笔记）变成了一段对话。关掉应用再打开，会从上次停下的地方接着最近的对话，像“那检查呢？”这样的问题也能根据前文理解。**Nova conversa**（新对话）开始另一段，**Conversas**（对话）列出已保存的对话，并可删除。
- 写下“记住我喜欢简短的回答”（葡萄牙语“Lembre que …”、英语“Remember that …”或西班牙语“Recuerda que …”），助手不调用模型就把它保存下来。在 **Lembranças**（记忆）里可以查看、添加、编辑和忘记每一条。助手把记忆当作偏好来遵循，但从不把它当作来源引用：事实仍然只来自你的笔记。
- 对话和记忆存放在保险库里，加密后像普通笔记一样同步，但不会出现在笔记列表和搜索中，也不能分享。
- 忘记是真的忘记：这条记忆会从数据库中删除（被删除的空间会被覆盖），并从你的其他设备上删除。编辑会用一条新记忆替换旧的，旧句子不会留在新记忆的历史里。
- 计划原本要求使用 `rig-memory` 库；最终没有引入，因为保险库已经负责保存、加密和同步，多一个依赖只会重复这些工作。
- 已知限制：在有“在服务器上删除”之前（第 10 阶段），同步服务器会保留旧的加密副本，但它无法读取。清单历史也保留着旧记忆的密钥（由你的账户密钥保护），所以拥有账户密钥和这些副本的人仍能读出旧句子。旧版应用会把对话和记忆显示为文本笔记，所以请更新所有设备。

**合并前的修复**（PR 审查）

- 编辑记忆时如果中途失败，原来的记忆会被删掉。现在先写入新记忆，旧的之后才删除。
- 忘记记忆时如果通知其他设备失败，记忆会留在那些设备上，这里也无法重试。现在先发通知，失败时记忆留在原处，可以再试一次。
- 旧版应用的设备以笔记形式同步过来的记忆或对话，在升级后会恢复成记忆或对话，并离开笔记列表、搜索和索引。
- 问题永远不会在没有回答的情况下被保存：两者一起写入，过长的回答会在保险库的上限处截断。
- “记住……”不再写进中途锁定后重新打开的保险库。
- 即使没有下载模型，**Conversas** 和 **Lembranças** 也能打开，用来查看和删除已保存的内容。
- 点 **Nova conversa** 之后才加载完的旧对话不再取代新对话。重新打开时，在其他设备上删除的对话会从屏幕上消失。
- 在 **Lembranças** 中，变更前读取的列表不再遮住刚保存的内容；忘记失败时确认问题保持打开，可以再试。
- 没有模型时，保存的对话也能打开阅读；在模型页面删除所选模型后，**Conversas** 和 **Lembranças** 不再被隐藏。在对话仍在加载时删除它，它不会再回来。

### v0.4.3 README 新截图

**调整**

- 本 README 中的截图已用新的 Material Web 界面重新截取。

**问题修复**

以下问题是在截图过程中发现的。

- 列表中选中的笔记显示为深蓝色，上面的时间和正文开头几乎看不清。现在选中的行使用品牌色的浅色调，文字保持原来的颜色。按钮组和标签页中选中的选项也一样。
- 侧边栏中的“Quark Notes”标题被工具按钮挤压，折成两行。工具按钮现在单独占一行，位于标题下方。
- 打开一篇很长的笔记时，侧边栏底部的“已同步”和回收站会跑到窗口下方。现在三栏始终留在窗口内，只有笔记本身滚动。
- 在“联系人和设备”中选择“设备”后，标签指示条仍停在“联系人”上。现在它会跟随打开的标签。
- 只读笔记的提示使用了错误提示的红色。现在使用信息提示的靛蓝色。

### v0.4.2 Material Web 第二部分

**调整**

- 计划第 12 阶段完成：MUI 和 Emotion 已从项目中移除。简短提示、鼠标悬停提示、警告框和邀请计数现在都是应用自己的组件，采用 Material 3 的配色和形状绘制；各界面的布局改用基于同一套设计令牌的普通 CSS。
- 应用下载体积略有减小：压缩后的 JavaScript 与 CSS 合计从 517.9 kB 降至 510.4 kB。
- 键盘焦点移到控件上时也会显示悬停提示，按 Esc 关闭；鼠标或焦点停留在简短提示上时，它会保持显示。

**缺陷**

- 有两个测试在模拟笔记渲染时缺少应用所需的样式字段。在 CI 中，如果模拟的响应在测试结束前到达，预览就会出错。现在这些测试会发送完整的响应。
- 在联系人列表刚打开时输入联系人名称，名称不会再消失。
- 键盘焦点停留在窗口底部的提示上时，提示不会再消失；再次显示后也不会一直停留不关闭。
- 按钮提示现在也能被屏幕阅读器读出，例如“压缩历史”的说明。

### v0.4.1 Material Web 第一部分

**调整**

- 计划第 12 阶段的第一部分：应用中的按钮、输入框、窗口、菜单、列表、开关和标签页现在改用 Material 3 官方组件（Material Web），取代 MUI 的组件。浅色和深色配色来自 Material 3 的规则，图标直接内置在应用中，无需下载。
- 简短提示、鼠标悬停提示和布局仍使用 MUI；它们将在第二部分更换，届时 MUI 也会从项目中移除。

**缺陷**

- 屏幕阅读器现在会把标签页读作标签页，会统计列表项数量，把编辑器称为"Texto da nota"，把绘图板称为"Quadro"。此前其中一些元素没有名称或角色。
- 当操作没有发生时（例如还没有语音模型），麦克风和绘图工具不再显示为已开启状态。
- 单行输入框中按 Enter 又能提交表单了，与更换组件之前一致：解锁保险库、创建保险库、重命名和修改密码。提交按钮不可用时，按 Enter 不会有任何动作；在“显示密码”按钮上按 Enter 只会显示密码。
- 被应用拒绝的开关、选择框、标签页或筛选项会立即恢复到正确状态，而不是继续显示被拒绝的选项。
- **Funções**（函数）面板第一次打开时就会把光标放进搜索框；选好函数后，光标留在正文中，而不是回到按钮上。
- 含有子文件夹的文件夹可以用键盘展开和收起：右方向键展开，左方向键收起，屏幕阅读器会读出文件夹是否已展开。

### v0.4.0 向笔记提问

**调整**

- 计划第 4 阶段：侧边栏的 **Pergunte às notas**（向笔记提问）按钮用你笔记里的内容回答问题，答案的每一部分都带一个编号，例如 [1]，点击即可打开它来自的那条笔记。笔记里没有答案时，它会直接说明，而不是编造。
- 回答来自在本机运行的语言模型（Qwen3，Apache-2.0 许可证），通过随应用一起提供的 llama.cpp 的 llama-server（MIT）。第一次使用时，窗口会测量电脑内存，从三个模型（最小、轻量和完整，1.8 GB 到 5 GB）中推荐一个，并从固定的提交下载所选模型，使用前校验 SHA-256。
- 模型从不在保险库里随意翻看：应用先挑出最多六个片段（约 3000 个 token），合并按词搜索和按语义搜索的结果，只有这些片段会交给模型，同时附上你的记忆和当前对话中最近的几轮问答。回收站里的笔记永远不会进入，一条长笔记最多占三个位置。
- 模型服务器完全不打开网络端口：它在一个 Unix 套接字上应答，套接字位于每次运行新建、只有你的用户能打开的文件夹（0700）中。第一个问题之前，应用会向操作系统确认在那里应答的正是它自己启动的进程；每次调用都需要每次运行新生成的密码，且只保存在内存中（`zeroize`）。因此目前该功能在 Linux 和 macOS 上运行。它在第一个问题时启动，闲置 10 分钟后退出，或在保险库锁定时立即退出，同时带走仍在内存中的片段。
- 答案边写边显示，可以用 **Parar**（停止）打断。下方列出读取过的片段，每个都链接到对应笔记。
- 目前随应用提供的 llama-server 只使用处理器。使用显卡（Vulkan）的版本以后作为可选下载提供。
- 新的 CI：一个任务编译 llama-server，下载最小模型，在没有互联网的网络命名空间中针对 25 条示例笔记提出 50 个问题。只要至少 80% 的问题引用了正确的笔记就算通过，这也说明没有任何内容需要离开本机。
- 审查修正：应用会确认在服务器 Unix 套接字上应答的是自己的 llama-server（它必须复述启动时给出的随机名称），而不是顶替它的其他程序；回答进行中锁定保险库会立即中断回答；关闭窗口会停止提问；索引后被编辑的笔记不会再按旧文本被引用；停止发送数据的下载会在 60 秒后放弃，而不是卡住；像 `[1](https://…)` 这样的链接不会被当作引用；无法从磁盘删除的模型仍保持选中；模型文件在加载前会按 SHA-256 校验。
- 三个模型现已固定到某个提交和 SHA-256，CI 会校验下载的文件。在 2026 年 12 月 1 日的评估中，最小模型在 50 个问题中有 47 个引用了正确的笔记（94%）。
- llama-server 编译时逐项列出处理器指令（AVX2、FMA、F16C、BMI2），处理器不支持时应用会先提示，而不是以“非法指令”崩溃。
- 第二轮审查修复：在保险库锁定瞬间提出的问题不会在解锁后继续运行；最终返回窗口的结果只含引用编号（文本和段落通过事件到达，锁定会切断事件）；每次启动服务器前都按 SHA-256 校验模型文件；锁定保险库会立即终止模型进程，即使正在回答中。模型仍在加载时锁定也会终止进程。取消下载现在总是优先生效，即使与错误、文件结束或最后一步同时发生；遗留的读取线程会在 60 秒内自行结束。
- 第三轮审查修复：含有无效部分的引用标记（如 `[0-3]` 或 `[1,3-2]`）在窗口中整体保留为普通文本，与应用生成来源列表的规则一致；在选择另一个模型的同时删除模型，不会再抹掉新的选择；被丢弃的启动（保险库已锁定、模型已更换）的错误不会再停留在窗口中；构建 llama-server 的脚本拒绝删除 `target/` 文件夹之外由 `LLAMA_SRC` 指定的文件夹，以免连带删除别人的克隆，即使经由 `target/` 内的链接也不行；引用标记中过大的数字也不会再让窗口卡死；应用仍能读取但超出最后一个来源的大数字会被单独丢弃，标记的其余部分保留。
- 第四轮审查修复：删除所选模型现在是一个可以撤销的步骤（先把文件移到一旁，保存空的选择，然后才删除文件；如果保存失败，文件会放回原处，选择保持不变；如果应用在中途关闭，下次打开时模型会回到原位；如果这一步也失败，窗口会提示，并在每次打开该界面时重试）；“就绪”通知在安装服务器的同一步中发出，因此紧随其后的锁定不会让窗口以为一个已停止的服务器已经就绪；括号内带空格的标记（如 `[ 1 ]`）在窗口中也会成为引用，与应用的计数一致，而带符号的标记（如 `[+1]`）在两边都保留为普通文本；“停止”会立即关闭与服务器的连接，而不是一直保持到下一个问题。
- 模型服务器的私有通道：过去它监听 127.0.0.1 上的一个端口，电脑上的任何程序，包括其他用户的程序，都可能抢先占用该端口或去敲门。现在它在当场创建的 0700 文件夹中的 Unix 套接字上应答，应用在每次携带密码或片段的连接中、发送任何字节之前，都通过操作系统确认另一端是它自己启动的进程，服务器以空环境启动，只接收名称；密码通过一根管道（pipe）传入，服务器在启动时读取一次，不会留在其他程序能读取的地方。这就像把一间门上有号码、楼里谁都能找的房间，换成一间唯一钥匙在你口袋里的屋子，而且每次开门都要先看清里面的人：如果有人在服务器启动后替换了套接字文件，下一次连接会遇到冒充者，应用会立即挂断，不交出令牌，也不交出任何片段。在 Linux 上，应用还会请求系统禁止任何其他程序（即使是以你的用户身份运行的程序）查看它的内存，保险库密钥就在其中。只有启动时的探测（一个固定的 `GET /health`，不携带任何机密）不做这项确认。不在应用保护范围内的是服务器自身的内存：它接收密码和片段，而应用无法关闭它；在系统允许一个程序检查另一个程序的情况下（Ubuntu 默认不允许），你的其他程序可以查看它；以及以你身份运行的恶意程序本来就能做的事，比如替换文件或记录按键；任何应用都挡不住这些。
- 计划：新增第 12 阶段，在本阶段之后用 Material Web（Material 3 官方组件）替换 MUI。

### v0.3.1 本地语音

**调整**

- 计划的第 3 阶段：在本机运行的 Whisper 完成口述和转写。笔记工具栏上的麦克风按钮会在你说话时录音，每说完一句、稍一停顿，文字就会出现在光标处。旁边的按钮可以转写一个音频文件（WAV、MP3、M4A、AAC、OGG 或 FLAC，最长一小时），并把文字连同每段的时间写进笔记，例如 `[01:24] 我们商定了交付时间`。
- 侧边栏里的 **Voz**（语音）窗口提供三种模型（轻量、均衡和精准，约 60 MB 到 570 MB）以及说话语言的选择。每个模型只下载一次，并用代码中固定的 SHA-256 校验；语音检测器（Silero）防止 Whisper 在静音中编造句子。像 “Thanks for watching” 这类 Whisper 常凭空生成的句子，如果是它听到的全部内容，就会被丢弃；“[背景噪音]”“(笑声)”这类声音标注也一样。
- 声音从不写入磁盘：麦克风和文件都只在内存中读取，转换为 16 kHz，一变成文字就被清除（`zeroize`）。把音频本身保存在笔记里，要等应用有了加密附件之后再做。
- 在 macOS 上，系统会请求麦克风权限，并附上说明这一用途的提示。
- 第 11 阶段已加入[成熟度计划](docs/PLANO-DE-MATURIDADE.md#fase-11--modelos-tipos-de-nota-e-agentes-de-ia)（葡萄牙语）：页面模板（计划本、故事板、康奈尔笔记、看板等）、新的笔记类型（代码、表格、Mermaid、思维导图、仪表板）、写作中的 AI，以及供 Cursor、Claude Code 和 Codex 等智能体使用的 MCP 服务器和命令行工具。
- 第 10 阶段（加密审计）加入了后量子准备，遵循 [CIRG 第 1 号声明](https://cirg.org/statements/1/) 的原则：共享信封采用 X25519 + ML-KEM-1024 混合方案，签名采用 Ed25519 + ML-DSA-87，每种格式都带算法标识，以便通过密钥纪元轮换更换方案，并保留另一类算法（SLH-DSA）作为备用。
- 给参与开发的人准备的设计指南：[Material 3 Expressive](.claude/skills/material-expressive-skill/SKILL.md) skill（MIT 许可证）放在 `.claude/skills/` 中。当工作涉及界面时，Claude Code 会自动加载它，它为颜色、字体、形状、动效、状态和无障碍提供指导。由于本应用使用 Material Web，它通过 `--md-sys-*` 设计令牌来落实（[来源与用法](.claude/skills/material-expressive-skill/ORIGEM.md)，葡萄牙语）。
- 审查修正：光标位于段落末尾时，口述文字会成为单独一段；只读打开的笔记不会写入口述文字（应用会提示，而不是丢掉它）；口述时关闭笔记会停止录音；最后一段转写失败不会丢掉之前已转写的内容；连续两次切换模型时，旧的加载不会覆盖新的；中断的下载不会在磁盘上留下半个文件；有意说出的“音乐”或“笑声”会保留，只丢弃方括号里的声音标注；只有嗡嗡声或静音的文件会被拒绝，而不是变成编造的句子。
- 语音引擎（whisper.cpp）现在按可移植的处理器基线（AVX2）编译，而不只针对编译它的那台机器；此前在较新机器上生成的应用，可能在较旧的电脑上因“非法指令”而崩溃，CI 中就发生过这种情况。

### v0.3.0 按语义搜索

**调整**

- 计划第 2 阶段：搜索可以按意思找到笔记，而不只是按字词。搜索"高血压"能找到写着"血压偏高"的笔记。侧边栏顶部的 **Busca por sentido**（按语义搜索）按钮会下载一次模型（multilingual-e5-small，MIT 许可，约 490 MB），按代码中固定的 SHA-256 逐个校验文件，然后启用搜索。只靠语义找到的结果会带有"por sentido"标记。
- 模型在本机运行，使用纯 Rust（candle）。文本片段和向量保存在 SQLCipher 保险库中，与笔记一样加密；有测试确认文件中既看不到文字，也看不到数字。
- 笔记在后台分批索引，只处理有改动的笔记。每次占用保险库最多几十毫秒（1 万条笔记的测试中为 53 毫秒），界面不会卡住。索引过程中被编辑的笔记不会得到过时的向量，而是重新排队。
- 搜索栏用 reciprocal rank fusion 合并按字词和按语义的两份结果：两份都排在前面的笔记最先出现，只靠语义找到的笔记也会显示。
- 与计划的不同：没有使用 fastembed 的 ONNX 版本和 sqlite-vec，而是用 candle 运行模型，向量存在普通表中，在 Rust 中逐一比较。原因是本项目禁止 `unsafe` 代码，也不在 SQLite 中加载 C 扩展；逐一比较结果精确，在个人保险库的规模下只需几毫秒。Rig 适配器移到第 4 阶段。
- 新的 CI：一个任务按固定版本下载模型，校验哈希，并用真实模型测试同义词搜索。
- 计划：新增第 10 阶段，在 Científico 标签页之后审计端到端加密，包括一个在离开设备的所有数据中查找明文的测试，以及一个显示服务器实际收到内容的界面。
- 评审修复：按语义的列表在排序前就排除回收站中的笔记，因此一篇已删除的长笔记不会再把正常笔记挤出去；彻底删除笔记时也会从内存中移除它的向量；模型在被删除后才加载完成时会被丢弃；偏好设置无法保存时，应用会提示，而不是报告成功；下载出错后再次尝试成功时，窗口中的错误提示会消失。

### v0.2.9 测试环境与四种语言的 README

**调整**

- 计划第 0 阶段：`deploy/` 中新增同步服务器的 Dockerfile 和带 Postgres 的 compose 文件，并附有在 VPS 的 Dokploy 上部署的步骤（[deploy/README.md](deploy/README.md)（葡萄牙语））。服务器和数据库均可健康启动，笔记保存在 Postgres 中。
- 计划第 1 阶段：本 README 提供[英语](README.en.md)、[西班牙语](README.es.md)和中文版本，顶部有语言栏。葡萄牙语版本仍是参考。
- 计划新增第 9 阶段：在 AI 各阶段之后加入“科学”标签页，由本地 AI 生成文献信息卡和结构化摘要，文件夹可使用开放图标（MIT、ISC 和 CC0）和颜色，并可用 Quarkdown 制作封面。
- 新的 CI：每次服务器有改动时构建服务器镜像并启动 compose；当葡萄牙语 README 有改动而译文没有跟上时发出警告（不会失败）。

### v0.2.8 成熟度计划

**调整**

- 新增[成熟度计划](docs/PLANO-DE-MATURIDADE.md)（葡萄牙语）：分九个阶段，一直走到应用可以对外开放，内容包括 VPS 上的测试环境、英文、西班牙文和中文 README、语义搜索、基于 Whisper 的本地语音、向笔记提问、智能体记忆、支持四种语言的应用，以及一道开放关卡。
- 两张新图：本地 AI 架构（`docs/diagrams/ia-local.png`）和阶段地图（`docs/diagrams/plano-maturidade.png`）。
- 仅涉及文档：本版本没有改动任何应用代码。

### v0.2.7 仓库门面

**调整**

- README 顶部的徽章：CI 与安全检查的状态、版本、许可证、零知识和主要技术，另加一行快捷链接。
- GitHub 标准文档：`CONTRIBUTING.md`、`SECURITY.md`、`SUPPORT.md`、`CODE_OF_CONDUCT.md` 和 `CHANGELOG.md`，在[贡献、安全与支持](#贡献安全与支持)一节中介绍。
- 用于报告缺陷和提出改进的 issue 表单（不允许空白 issue，并提供私下报告安全问题的途径）、带检查清单的 pull request 模板，以及 `CODEOWNERS`。

### v0.2.6 生成新恢复短语后密码依然有效

**缺陷**

- 生成新的恢复短语会导致密码再也打不开保险库：密码绑定在头部的版本上，而新短语提升了版本号，却没有重新绑定密码。现在生成短语时需要输入当前密码，并将其绑定到新版本。错误的密码会在写入任何内容之前被拒绝，并计入登录入口的同一套等待机制。应用中还没有任何按钮用到这个功能，因此没有保险库受到影响。

### v0.2.5 Semgrep 与自动审查发现的旧问题

GitHub 上的首次完整扫描发现了两处在安全插件之前就已存在于 `main` 中的问题，而本 PR 的自动审查又在 v0.2.3 和 v0.2.4 的代码中发现了四处。

**缺陷**

- 应用会在三个位置查找 Quarkdown 引擎，包括一个环境变量和一个开发目录，即使在生产构建中也是如此。现在生产构建只使用安装程序放在应用旁边的引擎；另外两个路径只保留在开发构建中。
- 用于生成截图保险库的示例程序会从命令行读取输出目录。这是正当用法，不涉及安全决策；已标注原因，避免 Semgrep 再次报警。
- 部署在代理之后时，服务器读取的是地址请求头的第一个字段，而这个字段客户端自己就能写。这样就可以每次请求都换一个地址，逃过登录和连接限制。现在只认最后一个字段，也就是代理追加的那个。
- 在两个窗口中同时打开保险库时，先打开的窗口仍会接受旧密码来修改密码，并覆盖另一个窗口中所做的修改。现在修改密码时会对照磁盘上的头部校验密码，并在其基础上构建。
- 当 `cargo tree` 失败时，本地关卡会当作“没有测试参数”而放行。现在 `cargo tree` 失败会让关卡不通过。
- 测试“错误的恢复短语会计入等待”时用的是一个无效短语，而无效短语根本不会被计入。现在改用另一个保险库的有效短语，并确认等待确实开始了。

### v0.2.4 渗透测试与 GitHub 上的安全检查

**调整**

- 对加密和同步服务器进行渗透测试：32 个攻击测试（篡改、重放、回退到旧头部、降级 Argon2、伪造的信封和纪元、重复登录、恶意帧），全部被拦截。详见[渗透测试](#渗透测试)。
- 三个扫描器现在也会在 GitHub 上运行：每个 pull request、`main` 分支，以及每周一。
- 关卡会确认 Argon2 的测试参数不会进入应用和服务器的构建。

**缺陷**

- 当仓库是一个 git worktree 时，用 TruffleHog 扫描历史会失败。现在会挂载 git 的公共目录（common dir）。

**留待以后**

- 在本地运行 Semgrep 和 Trivy：Docker Hub 拒绝拉取镜像（下载次数限制）。首次完整扫描通过 GitHub 的 workflow 进行。

### v0.2.3 安全插件与登录界面截图

**调整**

- 三项安全检查作为 git 钩子，各自运行在固定版本的容器中：TruffleHog 在提交时查找密钥等机密，Semgrep 查找危险代码，Trivy 在推送时查找存在已知漏洞的依赖。详见[安全检查](#安全检查)。
- README 加入了新登录界面的真实截图：弱密码、强密码、修改密码以及输错后的等待。

**缺陷**

- 当提示文字占三行时，密码强度计会叠到提示上面。现在它紧贴在提示下方。
- v0.2.2 的登录改动被合并到了修复分支，而不是 `main`。本 PR 把它带到 `main`。
- 用全角字母写的弱密码（比如 ｐａｓｓｗｏｒｄ）能通过强度评分，但在打开保险库时却会变成那个常见密码。现在评分针对的是已规范化（NFKC）的密码，与派生密钥时使用的完全相同。
- 如果在等待期间电脑时钟往回拨，等待会从零重新开始，可能比应有的时间更长。现在会从新的时间开始计算，且不超过剩余时间。
- 两次同时发生的错误尝试可能只被算作一次。现在它们会排队，每次都计入。
- 在服务器上，大量新地址涌入会让限流器在每次连接时扫描整张表。现在最多每 10 秒扫描一次。
- 如果应用无法评估密码，界面会把它当作强密码。现在会显示评估失败，保持按钮锁定，并自动重试。
- 输入框清空后，界面仍保留着密码的副本。现在会将其丢弃。

### v0.2.2 更稳健的保险库入口

**调整**

- 新密码至少 12 个字符，最低强度 3（满分 4，zxcvbn），界面上的强度计使用与 Rust 相同的规则。
- 显示和隐藏密码的按钮，并为密码管理器提供正确的自动填充（新密码或当前密码）。
- 密码或 24 个单词输错 5 次后需要等待，等待时间从 30 秒翻倍增长到 15 分钟，重启应用也不会重置。
- 可在侧边菜单中修改密码，需要输入当前密码；24 个单词保持不变。
- 在服务器上，按地址限制连接数、签名伪造的登录、新账户和绑定查询。

**缺陷**

- 核心中一个测试的 clippy 警告导致本地关卡失败。

### v0.2.1 PR #2 审查后的修复

**设备端**

- 如果笔记不在当前活跃目标中，收到的吊销会丢失。现在即使如此也会被标记。
- 无法发出的编辑（只读笔记、被新密钥阻塞、未订阅的笔记）会占满批次，卡住其他笔记的编辑。现在队列按页读取，只计算真正能发出的编辑。
- 移除成员、生成新密钥和将纪元加入队列合并成了一个操作：要么全部完成，要么都不发生。
- 接受邀请时，笔记、密钥和所有者会在一个事务中一起写入。以前中途失败会留下一篇没有所有者的共享笔记，看起来就像你自己的笔记。
- 再次尝试接受邀请时，现在也会重建该笔记的索引条目，以防失败的正是这一步。
- 邀请和回复会在接受流程结束时一起标记。
- 只读笔记不再接受导入。
- 共享或压缩失败时，会归还它们预留的编辑；压缩会拒绝不存在的笔记。
- 旧邀请（协议 1）又能打开了；新邀请的上下文仍受签名保护。

**服务器端**

- 吊销通知现在会在设备注册之前就开始监听；如果通道延迟或关闭，会话就会断开（失败即关闭）。
- 写入检查和写入操作与 `Grant`、`Revoke` 在文档的同一轮次中进行，中间不会留下角色变更的空隙。
- 拒绝写入的通知会在释放该轮次之后再发送。以前，一个不读取响应的客户端可能会替所有人占住文档。
- 订阅文档时，实时通道和访问权限读取在文档的同一轮次中进行。以前，如果在这个间隙内吊销又恢复访问权限，可能会切断实时更新。
- 邀请通道和账户通道在映射表加锁的情况下订阅，不会与定期清理产生竞争。

**有意留待以后**

- 对待发送编辑的扫描在每个周期都从头开始。只有当超过 1.6 万条被卡住的编辑排在一条可发送的编辑前面时才会造成问题；一个循环游标可以解决，但代价是同一篇笔记的编辑会乱序发送。

## Quark Notes 与其他应用对比

我们在 2026 年 11 月对比了 15 款应用，阅读了每款应用的官方页面、文档和代码仓库。“是”表示支持，“部分”表示部分支持，“否”表示不支持，“?” 表示我们未能确认。

| 应用 | 离线 | E2EE | 以 E2EE 共享 | 画板 | 可编程文档 | 自有同步 | 开源 | AI | 语音 |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| **Quark Notes** | **是** | **是（默认）** | **是，按笔记并带角色** | **是** | **是（Quarkdown）** | **是** | 部分（引擎 GPLv3） | 计划中 | 计划中 |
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

**这张表说明了什么。** 只有 Anytype 和 Logseq 同时具备离线、覆盖共享的 E2EE 和自有同步。十五款应用中没有一款能把这些与可编程文档和原生画板结合在一起，而这正是 Quark Notes 的定位。另一个差异在于粒度：Anytype 以整个空间为单位共享，而这里每篇笔记都有自己的密钥、自己的成员和自己的角色。

**其他应用领先的地方，** 以及这对路线图的启示：

- **反向链接和图谱**（Logseq、Heptabase、SiYuan）是做知识管理的人的基础。
- **可见的版本历史**（Obsidian Sync、AFFiNE、Heptabase）。Loro 已经保存了这些历史；只差一个界面。
- **移动应用和网页剪藏**（几乎所有应用都有）是内容进入的主要入口。
- **网页发布**（Joplin、Logseq、Notesnook），用来把笔记展示给不使用这个应用的人。
- **AI 和 MCP** 在 2026 年已成为标配（Notion、Joplin、Bear、Heptabase、Craft），但几乎都在云端运行，而且没有 E2EE。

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

## 下一步计划

应用走向成熟、直到可以对外开放的完整路线，写在[成熟度计划](docs/PLANO-DE-MATURIDADE.md)里，共分十一个阶段，每个阶段都会交付一样能独立运行的东西。计划之后是 **科学** 标签页：一个文献库，由本地 AI 填写元数据和结构化摘要（PICOT 或其他合适的框架），文件夹可用图标和颜色个性化，封面用 Quarkdown 制作。

![成熟度计划的各个阶段](docs/diagrams/plano-maturidade.png)

下一个前沿是一个**尊重零知识的 AI 层**：默认在设备上运行一切，只有在你开启时才会用到云端。

![规划中的 AI 层](docs/diagrams/camada-ia.png)

核心思路是把智能体当作**CRDT 的又一位协作者**。就像 Bia 和 Caio 编辑同一篇笔记而互不干扰一样，智能体也通过 Loro 写入：每次修改都会进入历史，可以用 Ctrl+Z 撤销，并像其他任何编辑一样加密同步。

### 1. 基于 Rig 的智能体

- **[`rig`](https://github.com/0xPlaygrounds/rig) 0.47** 作为编排器：带类型化工具、流式输出以及 20 多个提供商的智能体，其中包括用于本地模型的 **Ollama** 和 **llama.cpp**，以及供选择云端的用户使用的 Anthropic。
- 智能体的工具是核心自身的 Rust 函数（读取笔记、插入片段、在画板上创建元素、搜索），而不是对磁盘的任意访问。
- 一个 **MCP** 服务器（`rig-rmcp`，基于 `rmcp`），让外部智能体也能使用保险库，但始终以打开保险库的那个人的权限为准。
- 已记录的注意事项：Rig 仍处于 1.0 之前的阶段，版本之间会破坏 API，因此它被放在我们自己的一个 trait 后面。
- 已在 v0.4.0 完成：Rig 的 llama.cpp 提供方在 `qn-ask` crate 的 `Llm` trait 之后回答向笔记提出的问题。带工具的智能体仍待实现。

### 2. 智能语音写作

本地口述和音频转写从 v0.3.1 起已经在应用中。剩下的是把语音接到第 4 阶段的提问和润色步骤上。

- 使用 **[`whisper-rs`](https://github.com/tazz4843/whisper-rs)**（whisper.cpp）进行本地转写。`small` 模型约占 466 MiB，对巴西葡萄牙语的覆盖效果很好。
- 更轻量的替代方案是通过 `parakeet-rs` 或 `transcribe-rs` 使用 **Parakeet TDT 0.6B v3**。注意：它是用欧洲葡萄牙语训练的，所以在设为默认之前，需要先测一测它对巴西口音的表现。
- 流程是“口述、转写、润色”：原始文本进入笔记，智能体把修订后的版本作为建议提出，由你接受或拒绝。

### 3. 在画板上绘制图表的智能体

- 模型不画像素，也不生成 HTML。它输出**类型化动作**（创建形状、连接、对齐、分组），由 `qn-canvas` 在应用前进行校验，思路与 tldraw 的 agent starter kit 相同。
- 对于图表，模型可以输出 Mermaid，再转换成可编辑的元素，类似 Excalidraw 的“文本转图表”，并在语法出错时通过一个修复循环来纠正。
- 可见区域的截图只作为上下文输入，真正的事实来源是形状的 JSON。

### 4. 语义搜索与引用

- 使用 **[`fastembed`](https://github.com/Anush008/fastembed-rs) 7.8** 和多语言模型（multilingual-e5、bge-m3）在本地生成嵌入，索引存放在加密保险库内部。
- 使用 **[`hayagriva`](https://github.com/typst/hayagriva)**（BibTeX、YAML 以及 2600 多种 CSL 样式）处理引用，并可通过本地 API 或 Web API 从 Zotero 导入。

### 调研建议的其他功能

| 功能 | 为什么重要 | 如何融入架构 |
|---|---|---|
| 反向链接和图谱 | 做知识管理的人的基础 | 从 CRDT 派生的本地索引 |
| 版本时间线 | 找回被删掉的内容 | Loro 已经保存了历史 |
| 线程式评论 | 编辑者与读者之间的审阅 | 评论作为该笔记的另一个 CRDT 文档 |
| 加密附件和 PDF 批注 | 科研阅读 | 每个文件一把密钥，和笔记一样 |
| 间隔重复闪卡 | 学习（例如医学） | 从笔记生成卡片 |
| 网页发布 | 把笔记展示给不使用这个应用的人 | 导出引擎生成的 HTML 并通过链接发布 |
| 移动应用和网页剪藏 | 在手机和浏览器上收集内容 | Tauri 2 已支持移动端 |
| Markdown 镜像和分页 PDF | 不把任何人锁在封闭格式里 | 通过引擎导出 |

## 如何运行

**前置条件：** 稳定版 Rust（带 `wasm32-unknown-unknown` 目标，以及与 crate 版本一致的 `wasm-bindgen-cli`）、Node 22+ 及 pnpm，以及在 Linux 上供 Tauri 使用的 WebKitGTK 库。

```bash
pnpm install
./scripts/stage-engine.sh debug      # 编译引擎并将其放置为 sidecar
./scripts/build-canvas.sh release    # 将画板编译为 WebAssembly
pnpm --filter @quark/desktop tauri dev
```

**向笔记提问** 需要应用旁边有 llama-server。它在固定提交上从 llama.cpp 源码编译（需要 CMake 和 Ninja）；完整安装包通过额外配置把它打包进去：

```bash
./scripts/stage-llama.sh             # 仅使用处理器（macOS 上使用 Metal）
pnpm --filter @quark/desktop tauri build --config src-tauri/tauri.completo.conf.json
```

**同步服务器**（可选，在内存中运行，用于本地测试）：

```bash
QN_BIND=127.0.0.1:8787 cargo run -p qn-sync-server
```

**VPS 测试环境：** 容器化的同步服务器（带 Postgres）见 [deploy/README.md](deploy/README.md)（葡萄牙语）。

**演示保险库**（与截图中的相同，密码为 `quark-demo-2026`）：

```bash
QN_BIND=127.0.0.1:8787 cargo run -p qn-sync-server &
cargo run -p quark-notes-desktop --example demo_vault -- /tmp/qn-demo
QUARK_NOTES_DIR=/tmp/qn-demo/ana pnpm --filter @quark/desktop tauri dev
```

该示例会创建四个保险库：`ana`（截图用的那个）、`ana-laptop`（Ana 的第二台设备）、`bia`（有一个尚未回复的邀请）和 `caio`（已以编辑者身份接受邀请）。

**防回归关卡**，在开始任何新功能之前都必须运行：

```bash
./scripts/check.sh
```

它会对两个 Rust 工作区运行格式化、带 `-D warnings` 的 clippy 和测试（约 180 个测试），对照前端检查引擎函数目录，把画板编译为 WASM，并运行前端的类型检查、lint 和 144 个测试。CI 运行同一个关卡，并在 Postgres 和 pgrust 上测试服务器。

## 安全检查

三个扫描器作为 git 钩子运行，每个都在通过 digest 固定版本的容器中（`scripts/seguranca/versoes.env`），从不使用 `latest`。可以把它们想象成三位门卫：一位检查进入历史的东西，另外两位检查要推送上去的东西。

| 时机 | 工具 | 查找什么 |
|---|---|---|
| `git commit` | TruffleHog | 暂存区内容中的密钥、令牌和密码（不联网，也不测试找到的凭据） |
| `git push` | Semgrep | 相对于 `main` 的新代码中的危险模式：注册表中针对 Rust、TypeScript 和 React 的规则，再加上项目自己在 `scripts/seguranca/semgrep-local.yml` 中的规则 |
| `git push` | Trivy | `Cargo.lock` 和 `pnpm-lock.yaml` 中存在已知漏洞（高危或严重，且已有修复）的依赖，以及不安全的配置 |

三者都是静态的：只读取本仓库的文件，从不访问已发布的地址。不要把其中任何一个指向生产环境。

需要 Docker（或 `QN_CONTAINER=podman`）。在这个克隆中启用：

```bash
./scripts/seguranca/ativar.sh
```

如果 Docker 没有运行，钩子会失败，而不是悄悄放行。紧急推送时可使用 `QN_SEGURANCA=pular git push`（屏幕上会显示警告）。手动进行完整扫描：

```bash
./scripts/seguranca/rapido.sh --tudo          # 对整个仓库运行 Semgrep 和 Trivy
./scripts/seguranca/segredos.sh --historico   # 用 TruffleHog 扫描全部历史
```

报告（Semgrep 的 SARIF、Trivy 的 JSON）保存在 `relatorios/seguranca/` 中，不纳入 git。Trivy 的例外写在 `.trivyignore.yaml` 中，必须注明原因和有效期；Semgrep 的误报可以用 `// nosemgrep: <id>` 加上原因来屏蔽。

### GitHub 上的同一批门卫

`seguranca` workflow 会以相同版本运行这三个扫描器：每个 pull request、每次推送到 `main`，以及每周一早上（旧依赖也可能冒出新漏洞）。没有启用钩子或跳过了某个钩子的人，在这里一样要过关。在 pull request 中，Semgrep 只检查该分支带来的改动；在 `main` 和每周的运行中，则检查整个仓库。报告会作为该次运行的构件（artifact）保存。

### 渗透测试

扫描器查找的是已知模式。渗透测试做的是另一件事：让一个真正的攻击者面对加密和服务器，确认每一次尝试都以失败告终并保持关闭（fail closed），返回错误而不发生 panic。这就像一位锁匠，不去读锁的规格说明，而是直接拿发夹、假钥匙和撬棍去开锁。

设想中的攻击者掌握着服务器、数据库或网络。攻击者会尝试：

| 攻击 | 位置 | 结果 |
|---|---|---|
| 翻转任意密文中的一个比特（nonce、正文、标签），截断或拼接字节 | `qn-crypto` | 拒绝：Poly1305 标签校验不通过 |
| 把一篇笔记的内容移到另一篇、从一种类型移到另一种，或从一个密钥版本移到另一个 | `qn-crypto` | 拒绝：关联数据绑定了笔记、类型和版本 |
| 把一次更新重放到另一篇笔记上，或修改它的头部 | `qn-crypto` | 拒绝；在同一篇笔记上重放不会产生任何变化 |
| 修改保险库头部的任意字段，移除 MAC 或设备绑定 | `qn-crypto` | 被密码和 24 个单词拒绝 |
| 提供一个泄露的密码仍能打开的旧头部，或把旧头部的部分拼接到新头部中 | `qn-crypto` | 拒绝：设备会记住最高的 generation |
| 在头部中降级 Argon2，或把参数调大以耗尽内存和时间 | `qn-crypto` | 拒绝，且不会消耗内存 |
| 伪造、重定向或重新标记一个共享信封；使用低阶的 X25519 密钥 | `qn-crypto` | 拒绝：Ed25519 签名和共享秘密检查 |
| 伪造、拼接或重新标记一个密钥纪元；重放旧纪元 | `qn-crypto` | 拒绝；旧纪元会被版本号挡住 |
| 在调试输出（`{:?}`）中寻找秘密 | `qn-crypto` | 只会显示 `<redacted>` |
| 向所有解析器灌入成千上万的随机字节和恶意 JSON | `qn-crypto` | 不发生任何 panic |
| 重放截获的登录、为另一台服务器签名、把一个人的设备拼接到另一个人的资料中 | 服务器 | 拒绝：每次连接的挑战都是新的 |
| 在登录前发送命令，在同一连接上登录两次 | 服务器 | 拒绝；出错五次就会关闭连接 |
| 格式错误的帧、长度荒谬的 CBOR、20 万层嵌套、超过上限的帧、在 50 个连接上狂发垃圾数据 | 服务器 | 连接断开，服务器继续正常服务 |

测试位于 `crates/qn-crypto/tests/ataques.rs` 和 `crates/qn-sync-server/tests/ataques.rs`，会在关卡中运行，也可以单独用下面的命令运行：

```bash
./scripts/seguranca/penetracao.sh
```

所有测试都在内存中和 `127.0.0.1` 上运行。永远不要把这些测试或任何类似的东西指向已发布的服务器。关卡还会确认关闭 Argon2 下限的测试参数（`insecure-test-params`）不会进入应用和服务器的构建。

## 仓库结构

| 文件夹 | 内容 | 许可证 |
|---|---|---|
| `apps/desktop` | Tauri 2 + React 19 + Material Web + CodeMirror 6 应用 | 专有 |
| `crates/` | Rust 核心：加密、SQLCipher 保险库、CRDT（Loro）、同步协议和服务器、引擎客户端、WASM 画板 | 专有 |
| `engine/` | `qd-engine` 引擎，Quarkdown 的 Rust 重写版 | **GPL-3.0-only** |
| `docs/diagrams` | HTML、SVG 和 PNG 格式的图表 | 专有 |
| `docs/screenshots` | 真实应用的截图 | 专有 |
| `deploy/` | 服务器的 Docker 镜像、带 Postgres 的 compose 和 Dokploy 指南 | 专有 |
| `scripts/` | 防回归关卡和构建脚本 | 专有 |

## 贡献、安全与支持

本仓库遵循 GitHub 的惯例：每个主题都有自己的文件，GitHub 会在 issue 选项卡和安全选项卡中显示这些链接。

| 文件 | 用途 |
|---|---|
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | 如何准备环境、运行关卡并提交 pull request |
| [`SECURITY.md`](SECURITY.md)（葡萄牙语） | 如何私下报告安全漏洞，而不是公开提 issue |
| [`SUPPORT.md`](SUPPORT.md)（葡萄牙语） | 去哪里寻求帮助，以及绝对不要发送什么（密码、恢复短语） |
| [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md)（葡萄牙语） | 我们在 issue 和 pull request 中如何相处 |
| [`.claude/skills/`](.claude/skills/) | 给 AI 智能体用的 skill，例如 Material 3 Expressive 设计指南 |
| [`CHANGELOG.md`](CHANGELOG.md) | 版本索引；详情见[各版本的缺陷修复与调整](#各版本的缺陷修复与调整) |

Issue 通过表单提交（缺陷或改进），每个 pull request 都附带一份检查清单，涵盖关卡、测试和 README 条目。

## 许可证

整个仓库都是专有的，**除了** `engine/` 文件夹：它是一个独立的程序，采用 GPL-3.0-only 许可（见 [`engine/LICENSE`](engine/LICENSE)）。应用只把引擎作为独立进程使用，`engine/` 与仓库其余部分之间不共享任何代码。

原版 Quarkdown 来自 [iamgio/quarkdown](https://github.com/iamgio/quarkdown)；`qd-engine` 是受其启发、用 Rust 独立重写的版本。
