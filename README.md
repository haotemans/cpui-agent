<img src="crates/cpui-agent-app/assets/icon.png" alt="易 · Yi" width="84" height="84">

# 易 · Yi

易是一款极简的桌面编程助手。选好项目和模型就能开始对话。易负责保留上下文、读写文件、验证改动和接力终端。你决定何时把改动合入项目。

默认简体中文。点标题栏的地球图标可以切换到 English。桌面端由 Rust 和 CPUI 0.4.3 实现。

## 开始一次对话

1. 在标题栏打开 **模型设置**，选择接口协议，填写服务地址、模型名称和可选的凭据。点击 **保存并使用**。
2. 点击 **添加项目**，选择已有提交的 Git 仓库。在输入框描述目标，用 Ctrl+Enter 发送。会话以项目分组，按最近活动排序。
3. 易会在独立的 Git 工作树中查看目录、搜索、读取和修改文件。你可以就同一份代码继续追问。没有文件变更时可以直接继续对话。
4. 需要验证改动时，在会话设置中填写检查命令。仅填写你信任的命令。它在工作树里以你的系统权限运行，可能执行项目代码。检查失败时易会根据结果尝试修复，达到次数上限后停止。
5. 在右侧查看差异和检查结果。确认后点击 **批准并合并**，或明确选择丢弃。基础分支有未提交的改动时合并会暂停。

无需密钥即可选择 **体验离线演示**。演示使用独立的示例项目、Git 和 Python，按预设步骤演示检查失败、修复和人工批准。普通项目不会在模型不可用时自动切到演示。

## 模型连接

支持下面四类非流式 HTTP 推理接口。服务地址可填写 API 根地址或完整端点。服务商使用自定义路径前缀时，请保留该前缀。远程服务使用 HTTPS，本机回环地址也允许 HTTP。

| 接口 | 地址示例 | 请求路径示例 |
| --- | --- | --- |
| [Chat Completions](https://developers.openai.com/api/reference/resources/chat/subresources/completions/methods/create) 及兼容服务 | `https://api.openai.com/v1` | `/v1/chat/completions` |
| [Responses](https://developers.openai.com/api/docs/guides/text/) | `https://api.openai.com/v1` | `/v1/responses` |
| [Anthropic Messages](https://platform.claude.com/docs/en/api/messages/create) | `https://api.anthropic.com/v1` | `/v1/messages` |
| [Ollama](https://docs.ollama.com/api/chat) | `http://127.0.0.1:11434` | `/api/chat` |

- 模型名称填写对应服务提供的 ID。可添加多个连接，在输入框旁切换。已提交的轮次保持原连接。使用有能力遵循 JSON 指令的模型才能可靠操作工具。
- 认证可选择临时密钥或环境变量名。临时密钥只保留到应用退出，重启后需重新输入。环境变量请在启动易之前设置。无需认证时两项都留空。不要把密钥写进地址、模型名、指令或消息。
- **测试连接** 会向所填服务发送一条简短的测试消息，可能产生费用。保存连接不会自动请求推理。
- 工作时，所选服务会收到请求、必要的会话上下文、自定义指令和工具结果，可能包含代码和检查输出。选择可信服务并确认项目允许发送这些内容。敏感信息过滤只能降低泄露风险。
- 易直接调用模型接口。旧版第三方智能体的历史对话可查看，不再加载其启动、安装或执行命令。旧配置只作为兼容数据保留。

## 和易接力同一个 Shell

在标题栏打开终端，可以直接输入。已有会话默认使用自己的工作树。新会话使用项目根目录，没有项目时使用用户主目录。工作树不可用时可明确选择在项目根目录打开。

1. 点击 **交给易**，写下目标，核对屏幕预览和当前模型，再点击 **开始接力**。在聊天里发送 `/终端 目标` 或 `/terminal goal` 也能打开新终端并预填目标，仍需确认。
2. 易逐步读取经过裁剪和过滤的屏幕内容。只在空闲提示符自动输入有限的低风险命令，例如 `git status --short`。其他输入需要单步批准。遇到可识别的口令、验证码或确认提示时暂停，由你输入。
3. 点击 **接回** 或直接输入即可夺回控制权。目录、变量和前台程序保持不变。切换会话、切换终端或隐藏面板都会取消接力。终止终端或退出应用会结束相应进程。

目标、已提交的提议和屏幕摘要会发给所选模型。后续输出也可能包含敏感内容，处理凭据前请先接回。终端按键、实时屏幕和授权状态不会写入会话存档。**命令** 页保留独立的单次命令执行和结果引用功能。

## Windows 下载与调试

从 [Build Windows EXE](https://github.com/haotemans/cpui-agent/actions/workflows/build-windows.yml) 下载指定提交的 `yi-windows-x64`，或在已登录 GitHub CLI 的仓库根目录运行下面的 PowerShell。脚本检查 SHA-256。编译和测试都在 GitHub Actions 完成，本机只运行下载的程序。

```powershell
$sha = git rev-parse HEAD
if ($LASTEXITCODE -ne 0) { throw "Run this from the repository root" }
$runId = gh run list --workflow build-windows.yml --commit $sha --status success --limit 1 --json databaseId --jq '.[0].databaseId // empty'
if ($LASTEXITCODE -ne 0 -or !$runId) { throw "No successful Windows build found for $sha" }
$out = ".\dist\windows-$runId"
if (Test-Path -LiteralPath $out) { throw "Choose a fresh output folder" }
.\tools\download-windows-exe.ps1 -RunId $runId -OutDir $out
& "$out\yi.exe" --data-dir "$PWD\dist\debug-$runId"
```

| 启动参数 | 用途 |
| --- | --- |
| `--data-dir <path>` | 指定数据和工作树目录。默认使用 Windows 的 `%LOCALAPPDATA%\cpui-agent` 或 Unix 的 `$XDG_DATA_HOME/cpui-agent`、`~/.local/share/cpui-agent` |
| `--demo` | 初始化或重置演示仓库并运行一个离线示例。建议使用临时数据目录 |
| `--demo-chats` | 启动三个离线示例会话。须同时指定尚不存在的 `--data-dir`，不能与 `--demo` 共用 |
| `--terminal` | 启动时打开终端 |

## 仓库结构

| 目录 | 职责 |
| --- | --- |
| `crates/cpui-agent-app` | 桌面会话、模型设置、差异、终端、浏览器和双语界面 |
| `crates/cpui-agent-runtime` | 易的对话循环、模型协议、文件工具、接力提议与离线演示 |
| `crates/cpui-agent-orchestrator` | 后台调度、按轮绑定模型、检查、重试和人工批准 |
| `crates/cpui-agent-workspace` | Git 工作树、差异、合并和丢弃 |
| `crates/cpui-agent-persistence` | `workspace.json` 原子存储、历史兼容和中断恢复 |
| `crates/cpui-agent-tools` | 交互式 PTY、输入审批、单次命令和网页读取 |
| `crates/test-support` | 仅供云端测试使用的回环模型服务 |
| `.github/workflows`、`tools` | 云端测试、桌面截图、Windows 打包及下载工具 |

## 后续方向

- [x] 一个原生智能体，按项目组织持续会话
- [x] 可切换的本机与远程模型连接
- [x] 文件工具、可选检查、人工合并和双向终端接力
- [ ] 改进长会话的上下文选择和压缩
- [ ] 逐步显示模型回复和工具进度

开发约定见 [AGENTS.md](AGENTS.md)，下载工具说明见 [tools/README.md](tools/README.md)。
