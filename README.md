<img src="crates/cpui-agent-app/assets/icon.png" alt="易 · Yi" width="84" height="84">

# 易 · Yi

**多智能体协作编程工作台**

在左侧管理项目和会话，在中间描述任务，在右侧查看差异、检查结果和终端。每个任务使用独立的 Git 工作树，改动由你确认后合并。

黑白双鱼图标和「易」只在系统标题栏显示一次。顶部导航只显示图标，悬停或用键盘聚焦时显示「会话」「任务看板」「智能体」或「AI 浏览器」。会话标题旁的状态标签显示当前进度。

Yi lists each agent’s chats on the left. Open a conversation in the center and bring up diffs, checks or the terminal on the right when needed. Each task gets an isolated Git worktree. You decide which changes to merge. **Fleet Board** shows active tasks, reviews and history across projects.

The black and white fish is the only brand mark in the title bar. Hover over it to see the app name. The system task switcher keeps the localized title. Hover over a navigation icon or move keyboard focus to it to see its name. The four icons open Chat, Fleet Board, Agents and AI Browser. The badge beside the chat title shows the current task status.

The desktop opens in Simplified Chinese as **易**. Use the globe in the title bar to switch to English. Existing CPUI Agent workspaces open in place. The repository URL, internal crate names and data directory remain compatible with earlier versions.

## CPUI desktop

The desktop uses CPUI 0.4.3 for the workspace, timeline, diff review, agent hub, shell, browser and approval controls. The runtime, tools and orchestration expose GUI-free interfaces.

## Product direction

- **Yi Native Agent & Adaptive Prompting:** moves away from rigid persona roleplay (`"You are a ..."`) to reality-driven 4-part briefs (**Objective**, optional **Process**, **Observed Reality**, **Handling Issues**) calibrated to model capability (`Frontier (Astra / Low-Constraint)`, `Standard`, `Guided`). Runs natively as **Lead Advisor** or **Deputy (Co-Pilot)** alongside external agents.
- **Bring-Your-Own-Agent (BYO-Agent) Hub:** auto-detect, edit install commands, stream installation logs, probe versions, enable/disable, or register any coding agent CLI (`pi`, `claude`, `codex`, `gemini`, `opencode`, `aider`, or custom scripts/binaries) without provider lock-in.
- **Built-in AI-designed Shell:** structured command blocks scoped to the selected Git worktree or project root, safety policy guardrails (`Safe Read-Only` / `Workspace Scoped` / `Unrestricted`), automatic secret redaction, live streaming/cancel, and 1-click handoff to task prompts or repair steering.
- **Built-in AI-designed Browser:** pure-Rust HTTP/HTTPS client (`ureq` + native TLS) with zero Electron/WebView — strips scripts/styles into a clean Reader view, assigns clickable `@e1`/`@e2` semantic element refs to links/forms, pretty-prints JSON, redacts cookie/auth headers, and exports token-budgeted AI snapshots straight into prompts or repairs.
- **Multi-agent orchestration & human control:** 3-column Fleet Board, configurable `max_concurrency` (`1..=8`), `depends_on` DAG pipelines, fleet `pause_all` / `resume_all`, isolated Git worktrees, per-file filtered diffs, follow-up messages for human steering, interrupted session recovery, and explicit merge/reject approval gates.

## Workspace crates

| Crate | Layer | Responsibility |
| --- | --- | --- |
| `crates/cpui-agent-app` | CPUI desktop shell | CPUI 0.4.3 chat workspace with agent groups, chronological conversations, an on-demand diff and terminal pane, Fleet Board, BYO-Agent Hub, Native Agent adaptive prompt preview, AI Browser and `cpui-test` UI tests |
| `crates/cpui-agent-runtime` | Agent runtime | `AgentAdapter` trait, `AgentEvent` protocol, `prompt` (4-part adaptive brief & `ModelCapabilityTier`), `NativeAgentAdapter` (`LeadAdvisor` / `Deputy`), `CliAgentAdapter`, `ProcessJsonlAdapter`, BYO-Agent `catalog` (detect/probe/install), `AdapterRegistry`, and `ScriptedAdapter` |
| `crates/cpui-agent-tools` | AI workbench tools | GUI-free pure-Rust **AI Shell** (`ShellBlock`, policy guardrails, secret redaction, truncation, cancel/timeout) and **AI Browser** (`ureq` + native TLS, HTML-to-Reader parser, `@eN` interactive refs, form submission, JSON pretty-print, token-budgeted snapshots) |
| `crates/cpui-agent-orchestrator` | Orchestrator | Multi-session concurrency scheduler (`SlotGuard`), live `RwLock<AdapterRegistry>` hot-sync, DAG dependency waiting (`WaitingForDependency`), fleet `pause_all` / `resume_all`, `request_repair` human steering, `resume_interrupted_task`, real check execution, and explicit merge/reject |
| `crates/cpui-agent-workspace` | Workspace | Real Git worktree creation/isolation, diff inspection (`git diff` + intent-to-add), merge/discard lifecycle, and `DemoRepoFixture` (`mini-pricing`) |
| `crates/cpui-agent-persistence` | Persistence | Backward-compatible local JSON store (`workspace.json`) with atomic replacement per save, `settings.language`, the last chat and worker selection, `max_concurrency`, role adapter IDs, `depends_on`, `agent_profiles`, `native_agent`, and in-flight interruption recovery |

## Working in Chat

- **Left** — Expand an agent to see its chats, most recently updated first. The **+** beside the agent starts a new chat with that worker. Search by agent, project, title or message. Use the filter to find chats waiting for your review. Hover over a row for its full title, project and status.
- **Center** — Select a Git project and worker in the composer. **Chat settings** holds the optional title, check command, reviewer and dependency. Send with the arrow or Ctrl+Enter (Cmd+Enter on macOS). The first line becomes the title if you leave it blank. Follow the worker and reviewer in the same conversation. **Show timeline** reveals the full event and tool history.
- **Right** — Click the changed file count to inspect the diff or the terminal icon to run guarded commands. Use the panel icon to show or hide the tools. **Checks** and **Details** show verification output, branches and worktree paths. Check the displayed directory before running a command.

Drag the dividers to resize the panes. On narrow windows, opening one side hides the other.

Each chat uses one orchestrator task. Draft a follow-up while the worker runs, then send it after review to continue in the same worktree. Merging and discarding require an explicit decision. New-chat drafts are held in memory for each worker and project, and follow-ups for each chat. On restart, Yi restores the selected conversation or the agent for a new chat.

## Quick start

The desktop app opens in Simplified Chinese by default. Click the globe to change the language. Its tooltip shows **English** or **简体中文**. The app saves your choice in `workspace.json` for the current data directory. Existing tasks, command output and code diffs stay in their original language.

Build and test only in the cloud. For local debugging on Windows, use PowerShell and an authenticated GitHub CLI (`gh`) to download the **Build Windows EXE** artifact for the checked-out commit. The demo also needs Git and Python on `PATH`.

```powershell
$sha = git rev-parse HEAD
if ($LASTEXITCODE -ne 0) { throw "Run this from the repository root" }
$runId = gh run list --workflow build-windows.yml --commit $sha --status success --limit 1 --json databaseId --jq '.[0].databaseId // empty'
if ($LASTEXITCODE -ne 0 -or !$runId) { throw "No successful Windows build found for $sha" }

$out = ".\dist\windows-$runId"
if (Test-Path $out) { throw "Choose a fresh folder to avoid overwriting $out" }
.\tools\download-windows-exe.ps1 -RunId $runId -OutDir $out
if (!(Select-String -Path "$out\SHA256SUMS.txt" -Pattern '^[0-9a-f]{64}\s+yi\.exe$' -Quiet)) {
    throw "Missing executable checksum"
}
& "$out\yi.exe" --demo --data-dir "$PWD\dist\demo-$runId"
```

Optional CLI flags:

- `--data-dir <path>` — override the default local state and worktrees directory (`$XDG_DATA_HOME/cpui-agent` or `~/.local/share/cpui-agent` on Linux/macOS; `%LOCALAPPDATA%\cpui-agent` on Windows).
- `--demo-chats --data-dir <new directory>` — start three independent sample chats across two scripted agents. Choose a new folder under an existing parent. Reopen the same preview with just `--data-dir` to keep its state.
- `--demo` — bootstrap the `mini-pricing` demo repository and immediately start the scripted Worker/Reviewer MVP task.

## Repository structure

```text
cpui-agent/
├── .github/workflows/
│   ├── build-windows.yml   # Cloud build, package, upload & release Windows yi.exe
│   └── ci.yml              # Tests, Clippy, Xvfb smoke test & manual UI previews
├── crates/
│   ├── cpui-agent-app/          # Yi binary, CPUI desktop shell, app icons & UI tests
│   ├── cpui-agent-orchestrator/ # Multi-session coordinator, scheduler & live adapter sync
│   ├── cpui-agent-persistence/  # Atomic local JSON store & interruption recovery
│   ├── cpui-agent-runtime/      # Adaptive prompts, Native Agent, BYO-Agent catalog & CLI/JSONL adapters
│   ├── cpui-agent-tools/        # Pure-Rust AI Shell & AI Browser engines
│   └── cpui-agent-workspace/    # Isolated Git worktrees, diff, merge & demo fixture
├── tools/                  # Download & verification scripts (see tools/README.md)
├── AGENTS.md               # Engineering guidelines & invariants for coding agents
├── Cargo.toml              # Workspace manifest & dev/release profiles
├── README.md
└── rustfmt.toml            # Canonical Rust 2024 formatting config
```

## Cloud Windows `.exe` build & download

GitHub Actions builds the Windows x64 GUI executable on `windows-latest` via `.github/workflows/build-windows.yml`. An authorized Linux cloud runner can also cross-compile it with `tools/build-windows-cross.sh`. For debugging a particular commit, follow the [quick start](#quick-start) to avoid the download scripts' automatic fallback to an older release.

- **Browser (Releases):** Open **Releases → latest `v*` release** and download `yi.exe` or `yi-windows-x64.zip` (plus `SHA256SUMS.txt`).
- **Browser (Actions):** Open **Actions → Build Windows EXE → successful run for your commit → Artifacts → `yi-windows-x64`**.
- **PowerShell (Windows):**
  ```powershell
  # Download the latest successful build on main into a fresh directory
  .\tools\download-windows-exe.ps1 -OutDir .\dist\windows-latest
  # Alternatively, select a specific release
  .\tools\download-windows-exe.ps1 -Release v0.1.0-mvp -OutDir .\dist\windows-mvp
  ```
- **Bash (Linux / macOS / Git Bash):**
  ```bash
  ./tools/download-windows-exe.sh --release latest
  ```
- **Earlier builds** published as `cpui-agent-windows-x64` still download as `cpui-agent.exe`. Both scripts print the verified path and require an empty or new output directory.
- **Tagged releases (`v*`):** Automatically publish a GitHub Release with `yi.exe`, `yi-windows-x64.zip`, and `SHA256SUMS.txt` when GitHub Actions runners are enabled.

## MVP milestone

Demonstrated end-to-end in the CPUI desktop application with `ScriptedAdapter` and the `mini-pricing` Git repository fixture:

1. Create an isolated Git worktree and branch (`cpui-agent/task-NNN`) for each task. Within Yi, tasks sharing a Git directory take turns updating its worktree records. Their agents and checks can still run in parallel.
2. Assign a worker and a reviewer; stream messages and tool calls into the task timeline.
3. Run the actual `python3 -m unittest` checks; show Attempt #1 failure (`ZeroDivisionError`) and let the reviewer request a targeted repair.
4. Re-run the checks after Attempt #2 repair and show passing evidence alongside the final unified diff.
5. Wait for explicit human approval (`Approve & Merge` or `Reject & Discard`) before touching the base branch.

## Roadmap

- [x] Initialize the CPUI desktop application and verify it launches.
- [x] Define the agent adapter and event contracts.
- [x] Implement task lifecycle and worktree isolation.
- [x] Prove the worker/reviewer MVP with a scripted adapter.
- [x] Build the CPUI task workspace, session timeline, and diff review.
- [x] Group conversations by agent, restore the selected chat, and open tools on demand.
- [x] Build multi-agent Fleet Board, concurrency scheduler, DAG dependencies, human steering, and interrupted session recovery.
- [x] Implement Pi-compatible subprocess JSONL adapter (`ProcessJsonlAdapter`) and multi-adapter registry.
- [x] Add BYO-Agent Hub (auto-detect, install, probe, custom registration) with universal `CliAgentAdapter`.
- [x] Add Yi Native Agent (`Lead Advisor` / `Deputy`) and reality-driven 4-part capability-adaptive prompting (`Frontier / Astra`, `Standard`, `Guided`).
- [x] Build integrated pure-Rust AI-designed Shell and AI-designed Browser inside CPUI.

## References

- Pi — composable coding-agent experience
- Orca — desktop parallel coding workflow
- T3 Code — desktop agent sessions and workspace organization
- CPUI — native CPU-rendered immediate-mode Rust UI framework (`DEEIX-AI/cpui`)
