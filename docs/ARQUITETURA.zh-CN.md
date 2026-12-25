# Quark Notes 架构

返回 [README](../README.zh-CN.md)

## 架构

![Quark Notes 架构](diagrams/arquitetura.png)

架构遵循一条简单的规则：**所有敏感决策都在设备上、用 Rust 完成**。React 界面只负责绘制；做决定的是核心。

| 组件 | 职责 |
|---|---|
| `apps/desktop` | Tauri 2 外壳，搭配 React 19、Material Web 和 CodeMirror 6 界面。 |
| `qn-core` | 以 Loro 文档（CRDT）表示的笔记、保险库、联系人、角色，以及不含 I/O 的同步状态机。 |
| `qn-crypto` | 密钥层级：Argon2id、HKDF、XChaCha20-Poly1305、X25519 加 ML-KEM-1024，以及 Ed25519 加 ML-DSA-87。 |
| `qn-store` | 基于 SQLCipher 的本地持久化，带版本化迁移。 |
| `qn-semantic` | 按语义搜索：文本片段、本地模型（candle）生成的向量、相似度排序，以及与字词搜索的融合。 |
| `qn-voice` | 本地语音：重采样到 16 kHz、在停顿处切分、带语音检测的 Whisper、音频文件解码，以及清除凭空生成的句子。 |
| `qn-cite` | 「科研」标签页的参考文献：CSL-JSON 条目、DOI、引用键，以及 BibTeX、RIS 和 CSL-JSON 的读写。 |
| `qn-ask` | 向笔记提问、翻译、助手和画板：本地 `llama-server`、模型、提示和引用。 |
| `qn-planner` | 任务、重复规则、筛选，以及四种语言的快速输入。 |
| `qn-tese` / `qn-ooxml` | 按 ABNT 规则排版的学位论文，输出 PDF（Typst）和 DOCX；以及 `.docx` 和 `.xlsx` 共用的部件。 |
| `qn-leitor` / `qn-processo` | 在有限制的独立进程中读取 PDF 并为论文排版；以及应用如何启动自身的副本来完成单项工作。 |
| `qn-imagem` / `qn-qr` | 清理附加的图片；以及二维码生成器。 |
| `qn-disco` / `qn-antivirus` | 加密的临时磁盘；以及可选的电脑杀毒软件检查。 |
| `qn-canvas` | 用 Rust 编写、编译为 WebAssembly 的无限画板。 |
| `qn-sync-proto` / `qn-sync-client` | 消息格式，以及支持断线重连的 WebSocket 客户端。 |
| `qn-sync-server` | 基于 axum 的中继，对加密数据块排序并转发，底层使用 Postgres 或 pgrust。 |
| `qn-engine-client` + `engine/` | `qd-engine` 引擎是 Quarkdown 的 Rust 重写版，作为**独立进程**运行，通过 stdin/stdout 上的 JSON 通信。 |

为什么引擎要放在单独的进程里？因为它采用 GPLv3。只通过消息协议（`engine/protocol/ipc.schema.json`）通信，既能让引擎保持开源，又能让应用的其余部分沿用本仓库的许可证，就像文本编辑器可以调用 `git` 而不必变成 GPL 一样。

## 同步与共享

![同步](diagrams/sincronizacao.png)

![共享](diagrams/compartilhamento.png)

**协议 2** 处理了三种通常被拖到以后再做的情况：

- **真正地移除某人。** 取消共享时，笔记会获得一把新密钥（一个新的“纪元”，由所有者签名），只有留下的人才会收到这把密钥。离开的人仍保留已经读过的内容，但之后的内容一概读不到。
- **知道你在和谁通信。** 某个联系人第一次出现时，应用会保存其指纹（TOFU）。你可以当面核对，将其标记为已验证，并给这个联系人起个名字。
- **在服务器上生效的角色。** 读者无法写入，即使在客户端作弊也不行：中继只接受拥有编辑者角色的人写入。从 v0.9.24 起，每次编辑还带有签名，其他设备会拒绝非编辑者的编辑。仍有一个缺口，只在服务器不诚实时存在：持有该变更之前的笔记密钥的人，或曾经的编辑者，仍可用旧密钥追加编辑。诚实的服务器会拒绝这两种情况（[威胁模型，葡萄牙语](MODELO-DE-AMEACAS.md)，第 1 项）。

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
