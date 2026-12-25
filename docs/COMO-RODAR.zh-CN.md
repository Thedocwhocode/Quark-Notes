# 如何运行 Quark Notes

返回 [README](../README.zh-CN.md)

本指南说明如何从源代码运行应用。Windows、macOS 和 Linux 的安装包已经做好，但尚未发布；见[发布一个版本](PUBLICAR-VERSAO.md)（葡萄牙语）。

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

**VPS 测试环境：** 容器化的同步服务器（带 Postgres）见 [deploy/README.md](../deploy/README.md)（葡萄牙语）。

**演示保险库**（与截图中的相同，密码为 `quark-demo-2026`）：

```bash
QN_BIND=127.0.0.1:8787 cargo run -p qn-sync-server &
cargo run -p quark-notes-desktop --example demo_vault -- /tmp/qn-demo 2026-12-22  # 任务所在的日期，可选
QUARK_NOTES_DIR=/tmp/qn-demo/ana pnpm --filter @quark/desktop tauri dev
```

该示例会创建四个保险库：`ana`（截图用的那个）、`ana-laptop`（Ana 的第二台设备）、`bia`（有一个尚未回复的邀请）和 `caio`（已以编辑者身份接受邀请）。

**防回归关卡**，在开始任何新功能之前都必须运行：

```bash
./scripts/check.sh
```

它会对两个 Rust 工作区运行格式化、带 `-D warnings` 的 clippy 和测试（截至 2026 年 12 月约 2,700 个测试），对照前端检查引擎函数目录，把画板编译为 WASM，并运行前端的类型检查、lint 和测试（约 1,350 个）。最后还会检查代码质量、依赖的许可证和发布脚本。CI 运行同一个关卡，并在 Postgres 和 pgrust 上测试服务器。
