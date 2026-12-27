# Third-Party Notices

This document lists the third-party software components statically linked into
the `zcode.exe` / `zcode-acp.exe` Rust launchers or redistributed in the
portable Windows release archives produced by `ikreva/zcode-cli`.

Every bundled upstream `LICENSE`, `NOTICE`, and third-party notice file is
preserved unmodified in the portable distribution.

---

## 1. Rust Launcher Dependencies (Statically Linked)

The `zcode.exe` and `zcode-acp.exe` binaries are compiled with Rust and
statically link the following crates (plus the Rust standard library, dual
licensed under `MIT OR Apache-2.0`):

| Crate | License | Upstream |
| --- | --- | --- |
| `serde_json` | `MIT OR Apache-2.0` | https://github.com/serde-rs/json |
| `serde_core` | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde |
| `itoa` | `MIT OR Apache-2.0` | https://github.com/dtolnay/itoa |
| `zmij` | `MIT` | https://github.com/dtolnay/zmij |
| `memchr` | `Unlicense OR MIT` | https://github.com/BurntSushi/memchr |
| `windows-sys` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-targets` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows_x86_64_msvc` / `windows_aarch64_msvc` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |

On Windows, release binaries are built with `+crt-static` (Microsoft Visual C++
Runtime / Universal C Runtime redistribution subject to Microsoft Visual Studio
Build Tools license terms).

---

## 2. Bundled Runtime (Portable Archives Only)

| Component | License | Location in Portable Archive | Upstream |
| --- | --- | --- | --- |
| Node.js 24 (`node.exe`) | MIT + bundled third-party licenses (V8, OpenSSL, libuv, ICU, zlib, etc.) | `runtime\LICENSE` | https://github.com/nodejs/node |

---

## 3. Bundled npm & Upstream Components (Portable Archives Only)

All npm packages and their original license/notice files remain intact under
`node_modules\`:

| Component | License | Preserved License / Notice Files | Upstream |
| --- | --- | --- | --- |
| ZCode runtime (via `zcode-app-cli`) | Apache-2.0 + third-party terms | `node_modules\zcode-app-cli\LICENSES\Apache-2.0.txt`<br>`node_modules\zcode-app-cli\LICENSES\ZCode-NOTICE.md`<br>`node_modules\zcode-app-cli\LICENSES\ZCode-THIRD-PARTY-NOTICES.md` | https://github.com/zai-org/ZCode |
| `zcode-app-cli` | MIT (wrapper code) | `node_modules\zcode-app-cli\LICENSE` | https://github.com/kingsword09/zcode-cli |
| `zcode-acp-server` | Apache-2.0 | `node_modules\zcode-acp-server\LICENSE` | https://github.com/william0wang/zcode-acp |
| `@agentclientprotocol/sdk` | Apache-2.0 | `node_modules\@agentclientprotocol\sdk\LICENSE` | https://github.com/agentclientprotocol/typescript-sdk |
| `playwright-core` | Apache-2.0 | `node_modules\playwright-core\LICENSE`<br>`node_modules\playwright-core\NOTICE`<br>`node_modules\playwright-core\ThirdPartyNotices.txt` | https://github.com/microsoft/playwright |
| `@earendil-works/pi-tui` | MIT | `node_modules\@earendil-works\pi-tui\package.json` | https://www.npmjs.com/package/@earendil-works/pi-tui |
| `@napi-rs/keyring` | MIT | `node_modules\@napi-rs\keyring\LICENSE`<br>`node_modules\@napi-rs\keyring-win32-*\LICENSE.third-party.md` | https://github.com/Brooooooklyn/keyring-node |
| `ws` | MIT | `node_modules\ws\LICENSE` | https://github.com/websockets/ws |
| `zod` | MIT | `node_modules\zod\LICENSE` | https://github.com/colinhacks/zod |
| `marked` | MIT | `node_modules\marked\LICENSE` | https://github.com/markedjs/marked |
| `marked-cjk-friendly` | MIT | `node_modules\marked-cjk-friendly\LICENSE` | https://github.com/tats-u/marked-cjk-friendly |
| `get-east-asian-width` | MIT | `node_modules\get-east-asian-width\license` | https://github.com/sindresorhus/get-east-asian-width |

---

## Notes on Upstream Sync

Because `portable/package-lock.json` is periodically synced with upstream npm
releases, exact transitive package versions and their license texts are always
authoritatively represented by the files inside `node_modules\` of each release
archive.
