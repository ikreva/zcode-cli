# ZCode 便携版

ZCode CLI 与 ACP Server 的绿色版：目录放到哪里都能运行，自带 Node.js 运行时，不需要安装 Node、npm 或 ZCode 桌面版。提供 Windows x64 与 Windows ARM64 两个版本，请按系统架构选择对应的压缩包。

## 目录内容

| 文件 | 说明 |
| --- | --- |
| `zcode.exe` | 命令行入口：登录、交互式终端、单次提问等 |
| `zcode-acp.exe` | ACP Server 入口，供编辑器和其他 ACP 客户端调用 |
| `runtime\node.exe` | 内置 Node.js 运行时 |
| `node_modules\` | ZCode 运行所需的全部依赖 |

## 快速开始

首次使用先登录（与 ZCode 桌面版共用 `%USERPROFILE%\.zcode`）：

```bat
zcode.exe login
```

也可以直接运行 `zcode.exe`，进入交互界面后在 `/setup` 中选择登录方式。

常用命令：

- `zcode.exe` — 交互式终端（TUI）
- `zcode.exe -p "..."` — 单次提问
- `zcode.exe --version` — 查看版本

## 接入 ACP 客户端

在支持 Agent Client Protocol 的编辑器或客户端（如 Zed、JetBrains 系列等）中添加自定义代理：

- 命令：`<本目录>\zcode-acp.exe` 的完整路径
- 参数：留空

保存并启用后即可使用。`zcode-acp.exe` 默认以 stdio 模式提供 ACP 服务；如需切换后端，可传 `--backend <kind>`。

## 常用维护命令

- `zcode-acp.exe doctor` — 检查运行环境与模型配置
- `zcode-acp.exe agents` — 查看可用的后端引擎
- `zcode-acp.exe quota` — 查看额度
- `zcode-acp.exe setup --provider zai` — 单独保存 Coding Plan API Key

## 数据与配置

ZCode 的用户数据默认主要放在 `%USERPROFILE%\.zcode`（与 ZCode 桌面版共用），但并不是所有数据都在这里：

| 位置 | 内容 |
| --- | --- |
| `%USERPROFILE%\.zcode` | 登录凭据、模型配置、会话数据库、记忆、插件缓存、日志 |
| `%USERPROFILE%\.config\zcode-acp` | ACP 服务的独立配置（`config.json`、`sandbox.json`） |
| `%LOCALAPPDATA%\zcode\Cache` | 运行时缓存，可删除 |
| `<项目目录>\.zcode` | 每个工作区自己的配置、计划、记忆（按项目保存） |
| `%USERPROFILE%\.agents\skills` | 用户级技能 |

注意 `ZCODE_HOME` 只对 ACP 服务（`zcode-acp.exe`）生效，用来直接替换 `~/.zcode`；`zcode.exe` 并不读取它。两个程序都能识别的数据位置变量是 `ZCODE_DATA_BASE_DIR`：

| 变量 | 作用 | 适用 |
| --- | --- | --- |
| `ZCODE_DATA_BASE_DIR` | 数据根目录的**父目录**（其下是 `.zcode`），登录凭据、模型配置等跟随它 | `zcode.exe`、`zcode-acp.exe` |
| `ZCODE_STORAGE_DIR` | CLI 存储根目录（默认 `~/.zcode`），会话数据库、记忆、插件、rollout 等在其 `cli\` 下 | `zcode.exe` |
| `ZCODE_CLI_SETTINGS_FILE` | CLI 设置文件（默认 `~/.zcode\cli\setting.json`） | `zcode.exe` |
| `ZCODE_LOG_DIR` / `ZCODE_TUI_RUNTIME_LOG` | 日志目录 / TUI 运行日志（默认在 `~/.zcode\cli\`） | `zcode.exe` |
| `XDG_CONFIG_HOME` | `zcode-acp` 配置目录的父目录（默认 `~/.config`） | `zcode-acp.exe` |
| `ZCODE_HOME` | 直接替换 ACP 服务的数据目录（以 `.zcode` 结尾） | `zcode-acp.exe` |

想把数据尽量收进一个便携目录，可以这样设置（`zcode.exe` 和 ACP 客户端里的 `zcode-acp.exe` 都带上）：

```bat
set ZCODE_DATA_BASE_DIR=<数据目录>
set ZCODE_STORAGE_DIR=<数据目录>\.zcode
set ZCODE_CLI_SETTINGS_FILE=<数据目录>\.zcode\cli\setting.json
set ZCODE_LOG_DIR=<数据目录>\.zcode\cli\log
set ZCODE_TUI_RUNTIME_LOG=<数据目录>\.zcode\cli\tui-runtime.log
set XDG_CONFIG_HOME=<数据目录>\config
```

这样大部分数据会落到 `<数据目录>\.zcode` 和 `<数据目录>\config\zcode-acp`。仍不跟随的两处是 `%LOCALAPPDATA%\zcode\Cache` 缓存和每个工作区自带的 `.zcode`；`%USERPROFILE%\.agents\skills` 用户级技能也保持原位。

其他可选环境变量：

- `ZCODE_ACP_MODE=build`：新会话默认权限模式（默认 `yolo`，可选 `plan`、`build`、`edit`、`guarded`）
- `ZCODE_ACP_DEBUG=1`：输出诊断日志
- `ZCODE_NODE=<node.exe 路径>`：改用其他 Node.js 运行时

### 登录状态默认绑定本机

登录凭据保存在 `%USERPROFILE%\.zcode\v2\credentials.json`（或 `ZCODE_DATA_BASE_DIR` 对应的位置），由**当前 Windows 用户和本机**绑定的密钥加密（存放在系统凭据管理器中，且与凭据文件路径相关）。直接把这个文件拷到别的机器、别的用户或别的目录下，是无法解密的。

如果希望登录状态可以跨机器携带，设置环境变量 `ZCODE_CREDENTIAL_SECRET` 为一个自定的随机字符串（建议 32 位以上）：

```bat
set ZCODE_CREDENTIAL_SECRET=<一段固定的随机密钥>
zcode.exe login
```

- 设置后，凭据改用这个密钥加密，不再绑定机器；其他机器上设置相同的 `ZCODE_CREDENTIAL_SECRET` 并带上同一份 `credentials.json`（或整个数据目录），即可直接使用、无需重新登录。
- 之前已经登录过的，设置后需要重新登录一次；首次启用建议先备份并移走旧的 `credentials.json`。
- 也可以用 `ZCODE_CREDENTIAL_SECRET_FILE` 指向一个存放密钥的文本文件（32–4096 字节），与 `ZCODE_CREDENTIAL_SECRET` 二选一，不要同时设置。
- `zcode-acp.exe` 被 ACP 客户端调用时，客户端的环境里也需要带上相同的 `ZCODE_CREDENTIAL_SECRET`。

配合 `ZCODE_DATA_BASE_DIR` 可以把登录状态放进便携目录（`zcode.exe login` 和 `zcode-acp.exe` 都认它）：

```bat
set ZCODE_DATA_BASE_DIR=<便携目录>\data
set ZCODE_CREDENTIAL_SECRET=<同一段随机密钥>
zcode.exe login
```

凭据会写到 `<便携目录>\data\.zcode\v2\credentials.json`；ACP 客户端的环境里也设置这两个变量即可免登录使用。如果希望会话、记忆等也进这个目录，再按上文加上 `ZCODE_STORAGE_DIR` 等变量。

## 迁移与升级

- 迁移：整个目录拷贝到新位置，在客户端里更新 `zcode-acp.exe` 路径即可。默认情况下登录状态不随目录迁移，新机器上重新运行 `zcode.exe login`；按上一节配置了 `ZCODE_CREDENTIAL_SECRET` 并携带了数据目录时，登录状态可以一起带走。
- 升级：重新运行打包脚本生成新版目录，或用新版 `node.exe` 替换 `runtime\node.exe`。

## 许可与声明

- 启动器源码（`ikreva/zcode-cli`）采用 Apache-2.0 许可，详见本目录 [LICENSE](LICENSE) 与 [NOTICE](NOTICE)。
- 本便携包内置的第三方与上游组件（Node.js、ZCode、`zcode-app-cli`、`zcode-acp-server` 及其他依赖）均保留各自原有许可协议与版权声明，详见 [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md)、[runtime/LICENSE](runtime/LICENSE) 以及 `node_modules\` 内各包的 `LICENSE` / `LICENSES` 文件。
