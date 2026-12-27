<div align="center">

# zcode-cli

**ZCode CLI 与 ACP Server 的 Windows 便携版 Rust 启动器及一键打包工具**

[![Platform](https://img.shields.io/badge/platform-Windows%20x64%20%7C%20ARM64-0078D6?logo=windows)](#快速开始)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)
[![Release](https://img.shields.io/github/v/release/ikreva/zcode-cli?display_name=tag&label=release)](https://github.com/ikreva/zcode-cli/releases)

[English](README.md) | **简体中文**

</div>

---

`zcode-cli` 用于构建开箱即用的 Windows（`x64` / `ARM64`）绿色便携目录，内含原生 Rust 启动器（`zcode.exe`、`zcode-acp.exe`）、内置 Node.js 24 运行时以及上游 `zcode-app-cli` 与 `zcode-acp-server`。

> **为何仅提供 Windows 版本？** Linux 与 macOS 通常自带或易于管理 Node 环境，直接使用上游 npm 包或桌面版即可，无需额外做便携目录。

## 核心特性

- **零外部依赖** — 内置对应架构的 Node.js 24，Rust 启动器静态链接 MSVC CRT（`+crt-static`），无需预装 Node.js、npm 或 VC++ 运行库。
- **真正绿色便携** — 按启动器规范化后的自身路径定位文件，目录可任意移动，也支持通过符号链接挂入 `PATH`。
- **开箱接入 ACP** — `zcode-acp.exe` 默认以 stdio `server` 模式运行；在 GUI 宿主下自动隐藏控制台窗口，不闪烁黑框，在终端下正常支持 `Ctrl+C`。
- **可靠的进程树管理** — 通过 Windows Job Object（`KILL_ON_JOB_CLOSE`）在宿主退出时自动回收子进程，避免残留僵尸进程；运行 `hub` 或启用远程访问时自动放行守护进程常驻。
- **每日自动同步上游** — GitHub Actions 每日检查 npm 新版本，自动构建并发布 `x64` 与 `ARM64` 便携包。

## 快速开始

### 1. 下载便携包

前往 [GitHub Releases](https://github.com/ikreva/zcode-cli/releases) 按系统架构下载压缩包：

- `zcode-windows-x64.zip` — Windows x64
- `zcode-windows-arm64.zip` — Windows ARM64

解压到任意目录（例如 `D:\Tools\ZCode`）即可使用。

### 2. 使用命令行（`zcode.exe`）

```bat
zcode.exe login
zcode.exe
zcode.exe -p "帮我梳理这个项目的结构"
```

### 3. 接入 ACP 客户端（`zcode-acp.exe`）

在支持 [Agent Client Protocol](https://agentclientprotocol.com/) 的编辑器或客户端（Zed、JetBrains 等）中配置自定义代理：

```json
{
  "name": "ZCode",
  "command": "D:\\Tools\\ZCode\\zcode-acp.exe",
  "args": []
}
```

如需切换后端，可在 `args` 中传入 `["--backend", "<kind>"]`；维护命令可直接在终端运行：

```bat
zcode-acp.exe doctor
zcode-acp.exe agents
zcode-acp.exe quota
zcode-acp.exe setup --provider zai
```

## 启动器行为说明

| 可执行文件 | 对应上游 | 行为说明 |
| --- | --- | --- |
| `zcode.exe` | `zcode-app-cli` | 参数原样透传，退出时自动清理子进程树。 |
| `zcode-acp.exe` | `zcode-acp-server` | 无参数或以选项开头（如 `--backend ...`）时自动路由到 `server`；`-h`/`--help`/`--version` 及所有位置子命令（`doctor`、`agents`、`quota`、`setup`、`hub` 等）原样透传。 |

常用环境变量：

- `ZCODE_NODE` — 覆盖内置的 `runtime\node.exe`，改用指定路径的 Node.js。
- `ZCODE_ACP_REMOTE` / `~/.config/zcode-acp/config.json`（`remote.enabled`）— 启用远程访问（或直接执行 `zcode-acp.exe hub`）时关闭进程树回收，允许上游 hub 守护进程继续常驻。

便携数据目录、凭据跨机迁移等进阶配置详见 [portable/README.md](portable/README.md)。

## 从源码打包

**环境要求：** Windows 10/11、Rust 工具链（`rustup` + `cargo`）、Visual Studio Build Tools（在 x64 机器上交叉构建 ARM64 需安装 **MSVC ARM64 生成工具**组件）。

```bat
:: 一键打包 x64 便携目录 -> dist\ZCode
install.cmd
```

```powershell
# 打包 ARM64 便携目录 -> dist\ZCode-arm64
pwsh -ExecutionPolicy Bypass -File .\install.ps1 -Arch arm64

# 指定输出目录
pwsh -ExecutionPolicy Bypass -File .\install.ps1 -Arch x64 -OutDir D:\Out\ZCode
```

打包脚本会自动完成：下载并 SHA-256 校验 Node.js 24（缓存于 `.cache\node\`）、使用 `npm ci --ignore-scripts` 安装目标架构依赖、编译发布版 Rust 启动器、裁剪无关平台文件与 source map、打包全部许可与声明文件、校验 PE 架构并执行冒烟测试。

### 本地测试与自检

```powershell
cargo test
cargo clippy --all-targets -- -D warnings

# 手动测试任意便携目录的 ACP 握手
.\dist\ZCode\runtime\node.exe .\verify-portable.mjs .\dist\ZCode\zcode-acp.exe
```

## 自动发布

[.github/workflows/release.yml](.github/workflows/release.yml) 每天定时运行（也支持在 Actions 页面手动触发）：

1. 自动同步 `portable/package.json` 与 `portable/package-lock.json` 到 npm 最新版 `zcode-app-cli` 与 `zcode-acp-server`。
2. 运行 `cargo test` 与 `cargo clippy`。
3. 构建并校验 `x64` / `arm64` 两个便携包，自动发布到 GitHub Releases。

## 开源许可与上游声明

本仓库的原创源码（Rust 启动器、打包与自检脚本、文档）采用 **[Apache License 2.0](LICENSE)** 开源许可。

> **免责声明：** 本仓库（`ikreva/zcode-cli`）为非官方社区便携封装与启动器项目，与 Z.AI / ZCode、`kingsword09/zcode-cli` 或 `william0wang/zcode-acp` 无官方隶属或背书关系。

打包产出的便携压缩包中包含以下上游及第三方组件，所有组件均继续适用其各自原有许可协议，并在产物中完整保留原始许可与声明文件（`LICENSE`、`NOTICE`、`THIRD-PARTY-NOTICES.md`、`runtime\LICENSE` 及 `node_modules\...\LICENSE*`）：

| 组件 | 许可证 | 上游地址 |
| --- | --- | --- |
| `ikreva/zcode-cli` 启动器与脚本 | Apache-2.0 | [LICENSE](LICENSE) · [NOTICE](NOTICE) |
| ZCode 运行时（经由 `zcode-app-cli`） | Apache-2.0 及附带声明 | [zai-org/ZCode](https://github.com/zai-org/ZCode) |
| `zcode-app-cli` | MIT | [kingsword09/zcode-cli](https://github.com/kingsword09/zcode-cli) |
| `zcode-acp-server` | Apache-2.0 | [william0wang/zcode-acp](https://github.com/william0wang/zcode-acp) |
| Node.js 24 运行时 | MIT 及第三方组件许可 | [nodejs/node](https://github.com/nodejs/node) |

完整依赖与许可清单见 [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) 与 [NOTICE](NOTICE)。
