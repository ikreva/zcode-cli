<div align="center">

# zcode-cli

**Portable Windows Rust launchers & one-shot packager for ZCode CLI and ACP Server**

[![Platform](https://img.shields.io/badge/platform-Windows%20x64%20%7C%20ARM64-0078D6?logo=windows)](#quick-start)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)
[![Release](https://img.shields.io/github/v/release/ikreva/zcode-cli?display_name=tag&label=release)](https://github.com/ikreva/zcode-cli/releases)

**English** | [简体中文](README.zh-CN.md)

</div>

---

`zcode-cli` builds self-contained, zero-install portable Windows folders (`x64` and `ARM64`) containing native Rust launchers (`zcode.exe`, `zcode-acp.exe`), a bundled Node.js 24 runtime, and the upstream `zcode-app-cli` and `zcode-acp-server` packages.

> **Why Windows only?** Linux and macOS environments typically have Node.js available and can use the upstream npm packages or desktop builds directly.

## Highlights

- **Zero prerequisites** — Bundles Node.js 24 and links MSVC CRT statically (`+crt-static`); no Node.js, npm, or Visual C++ Redistributable required.
- **Truly portable** — Resolves `runtime\node.exe` and JS entries relative to the launcher's canonicalized path; move the folder anywhere or symlink executables onto `PATH`.
- **ACP-ready out of the box** — `zcode-acp.exe` defaults to stdio `server` mode for editors, suppresses flashing console windows under GUI hosts, and passes management subcommands through cleanly.
- **Clean process lifecycle** — Uses a Windows Job Object (`KILL_ON_JOB_CLOSE`) to prevent orphaned Node/tool processes on exit, while automatically disabling tree termination for `hub` and remote-access sessions so background daemons stay alive.
- **Daily upstream sync** — GitHub Actions checks npm daily and publishes fresh `x64` and `ARM64` portable archives automatically.

## Quick Start

### 1. Download a Portable Archive

Download the latest archive for your architecture from [GitHub Releases](https://github.com/ikreva/zcode-cli/releases):

- `zcode-windows-x64.zip` — Windows x64
- `zcode-windows-arm64.zip` — Windows ARM64

Unpack anywhere (for example `D:\Tools\ZCode`).

### 2. Use the CLI (`zcode.exe`)

```bat
zcode.exe login
zcode.exe
zcode.exe -p "Explain this repository"
```

### 3. Connect an ACP Client (`zcode-acp.exe`)

Point any [Agent Client Protocol](https://agentclientprotocol.com/) client (Zed, JetBrains, etc.) to `zcode-acp.exe`:

```json
{
  "name": "ZCode",
  "command": "D:\\Tools\\ZCode\\zcode-acp.exe",
  "args": []
}
```

Pass `--backend <kind>` in `args` to relay another backend, or run management commands directly from a terminal:

```bat
zcode-acp.exe doctor
zcode-acp.exe agents
zcode-acp.exe quota
zcode-acp.exe setup --provider zai
```

## Launcher Behavior

| Executable | Upstream Entry | Behavior |
| --- | --- | --- |
| `zcode.exe` | `zcode-app-cli` | Forwards all arguments verbatim; enforces process-tree cleanup on exit. |
| `zcode-acp.exe` | `zcode-acp-server` | Bare invocation and leading flags (e.g. `--backend ...`) route to `server`; `-h`/`--help`/`--version` and all positional subcommands (`doctor`, `agents`, `quota`, `setup`, `hub`, ...) pass through verbatim. |

Optional environment variables:

- `ZCODE_NODE` — Override the bundled `runtime\node.exe` with another Node.js executable.
- `ZCODE_ACP_REMOTE` / `~/.config/zcode-acp/config.json` (`remote.enabled`) — When enabled (or when running `zcode-acp.exe hub`), disables Job Object tree kill so the detached hub daemon outlives the launcher.

See [portable/README.md](portable/README.md) for portable data directory and credential configuration details.

## Build from Source

**Prerequisites:** Windows 10/11, Rust toolchain (`rustup` + `cargo`), and Visual Studio Build Tools (add the **MSVC ARM64 build tools** component if cross-compiling ARM64 on an x64 host).

```bat
:: Build x64 portable bundle -> dist\ZCode
install.cmd
```

```powershell
# Build ARM64 portable bundle -> dist\ZCode-arm64
pwsh -ExecutionPolicy Bypass -File .\install.ps1 -Arch arm64

# Custom output directory
pwsh -ExecutionPolicy Bypass -File .\install.ps1 -Arch x64 -OutDir D:\Out\ZCode
```

The script downloads and SHA-256 verifies Node.js 24 (cached under `.cache\node\`), installs target-arch npm dependencies with `npm ci --ignore-scripts`, builds the release Rust launchers, prunes unused platform binaries/source maps, bundles all license/notice files, verifies PE headers, and runs smoke tests.

### Test & Verify

```powershell
cargo test
cargo clippy --all-targets -- -D warnings

# Manual ACP handshake smoke test
.\dist\ZCode\runtime\node.exe .\verify-portable.mjs .\dist\ZCode\zcode-acp.exe
```

## Automated Releases

[.github/workflows/release.yml](.github/workflows/release.yml) runs on a daily schedule (and via manual `workflow_dispatch`):

1. Syncs `portable/package.json` and `portable/package-lock.json` to the latest `zcode-app-cli` and `zcode-acp-server` on npm.
2. Runs `cargo test` and `cargo clippy`.
3. Builds and verifies both `x64` and `arm64` portable bundles and publishes them to GitHub Releases.

## License & Upstream Attribution

This repository's original source code (Rust launchers, build/verification scripts, and documentation) is licensed under the **[Apache License 2.0](LICENSE)**.

> **Disclaimer:** This repository (`ikreva/zcode-cli`) is an unofficial community packaging and launcher project and is not affiliated with or endorsed by Z.AI / ZCode, `kingsword09/zcode-cli`, or `william0wang/zcode-acp`.

Portable release archives bundle third-party and upstream components under their own respective licenses, with all original license and notice files preserved unmodified (`LICENSE`, `NOTICE`, `THIRD-PARTY-NOTICES.md`, `runtime\LICENSE`, and `node_modules\...\LICENSE*`):

| Component | License | Upstream |
| --- | --- | --- |
| `ikreva/zcode-cli` launchers & scripts | Apache-2.0 | [LICENSE](LICENSE) · [NOTICE](NOTICE) |
| ZCode runtime (via `zcode-app-cli`) | Apache-2.0 + notices | [zai-org/ZCode](https://github.com/zai-org/ZCode) |
| `zcode-app-cli` | MIT | [kingsword09/zcode-cli](https://github.com/kingsword09/zcode-cli) |
| `zcode-acp-server` | Apache-2.0 | [william0wang/zcode-acp](https://github.com/william0wang/zcode-acp) |
| Node.js 24 runtime | MIT + third-party | [nodejs/node](https://github.com/nodejs/node) |

For the complete dependency and license inventory, see [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) and [NOTICE](NOTICE).
