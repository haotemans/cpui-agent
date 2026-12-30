# CPUI Agent

**A desktop-native multi-agent coding workspace built with CPUI.**

CPUI Agent aims to bring the composable coding-agent experience of Pi into a desktop environment inspired by Orca and T3 Code. It is designed around multiple agents working in parallel, not just a chat window around one CLI.

> Status: MVP implemented and verified with a scripted Pi-compatible adapter, real Git worktrees, real verification checks, local JSON persistence, and a CPUI 0.4.3 desktop application.

## CPUI-first implementation

CPUI is the required foundation of the desktop application, not merely its name or visual style. Build the workspace shell, session views, task timeline, diff review, and approval UI with CPUI. Do not substitute another desktop UI framework. Keep the agent runtime and orchestration behind interfaces that the CPUI application consumes.

## Product direction

- **Multi-agent sessions:** run, monitor, pause, and resume independent tasks from one workspace.
- **Runtime adapters:** keep the desktop UI independent of a single coding agent or model provider; start with a Pi-compatible interface.
- **Isolated workspaces:** give each task its own Git worktree and branch to prevent overlapping edits.
- **Coordinated roles:** let a worker implement changes and a reviewer inspect diffs and test evidence, with targeted retries.
- **Human control:** surface tool calls, diffs, logs, and approval requests; keep merges explicit and user-controlled.

## Workspace crates

| Crate | Layer | Responsibility |
| --- | --- | --- |
| `crates/cpui-agent-app` | CPUI desktop shell | CPUI 0.4.3 project selection, resizable multi-session layout, workflow stepper, Timeline / Diff Review / Checks / Workspace tabs, approval banner, and `cpui-test` UI tests |
| `crates/cpui-agent-runtime` | Agent runtime | Pi-compatible `AgentAdapter` trait, streaming `AgentEvent` protocol, `ExecutionControl` pause/resume/cancel, and `ScriptedAdapter` |
| `crates/cpui-agent-orchestrator` | Orchestrator | Background multi-session coordinator, real check execution, worker/reviewer retry loop, and explicit approve/merge or reject/discard actions |
| `crates/cpui-agent-workspace` | Workspace | Real Git worktree creation/isolation, diff inspection (`git diff` + intent-to-add), merge/discard lifecycle, and `DemoRepoFixture` (`mini-pricing`) |
| `crates/cpui-agent-persistence` | Persistence | Atomic local JSON workspace store with settings, task history, and in-flight task interruption recovery on reload |

## Quick start

```bash
# Run the full test suite (unit, Git worktree, orchestrator, and headless CPUI UI tests)
cargo test --workspace

# Run Clippy checks across all crates and test targets
cargo clippy --workspace --all-targets

# Launch the CPUI desktop application
cargo run -p cpui-agent-app

# Launch and immediately start the scripted Worker/Reviewer demo MVP
cargo run -p cpui-agent-app -- --demo
```

Optional CLI flags:

- `--data-dir <path>` — override the default local state and worktrees directory (`$XDG_DATA_HOME/cpui-agent` or `~/.local/share/cpui-agent` on Linux/macOS; `%LOCALAPPDATA%\cpui-agent` on Windows).
- `--demo` — bootstrap the `mini-pricing` demo repository and immediately start the scripted Worker/Reviewer MVP task.

## Repository structure

```text
cpui-agent/
├── .github/workflows/
│   ├── build-windows.yml   # Cloud build, package, upload & release Windows cpui-agent.exe
│   └── ci.yml              # Format, Clippy, Linux/Windows tests & Xvfb smoke test
├── crates/
│   ├── cpui-agent-app/          # CPUI 0.4.3 desktop shell & headless UI tests
│   ├── cpui-agent-orchestrator/ # Multi-session coordinator & retry loop
│   ├── cpui-agent-persistence/  # Atomic local JSON store & interruption recovery
│   ├── cpui-agent-runtime/      # Pi-compatible AgentAdapter & ScriptedAdapter
│   └── cpui-agent-workspace/    # Isolated Git worktrees, diff, merge & demo fixture
├── tools/                  # Download & verification scripts (see tools/README.md)
├── AGENTS.md               # Engineering guidelines & invariants for coding agents
├── Cargo.toml              # Workspace manifest & dev/release profiles
├── README.md
└── rustfmt.toml            # Canonical Rust 2024 formatting config
```

## Cloud Windows `.exe` build & download

Standalone Windows x64 GUI executables (`cpui-agent.exe`, `windows_subsystem = "windows"`, stripped release profile) can be downloaded from GitHub Releases or GitHub Actions (`windows-latest` via `.github/workflows/build-windows.yml`), or cross-compiled on Linux via `tools/build-windows-cross.sh`.

- **Browser (Releases):** Open **Releases → latest `v*` release** and download `cpui-agent.exe` or `cpui-agent-windows-x64.zip` (plus `SHA256SUMS.txt`).
- **Browser (Actions):** Open **Actions → Build Windows EXE → latest green run → Artifacts → `cpui-agent-windows-x64`**.
- **PowerShell (Windows):**
  ```powershell
  # Downloads latest Actions artifact on main, or auto-falls back to latest Release
  .\tools\download-windows-exe.ps1
  # Or download a specific release tag:
  .\tools\download-windows-exe.ps1 -Release v0.1.0-mvp
  .\dist\windows\cpui-agent.exe --demo
  ```
- **Bash (Linux / macOS / Git Bash):**
  ```bash
  ./tools/download-windows-exe.sh --release latest
  # Or cross-compile on Linux with MinGW-w64:
  ./tools/build-windows-cross.sh
  ```
- **Tagged releases (`v*`):** Automatically publish a GitHub Release with `cpui-agent.exe`, `cpui-agent-windows-x64.zip`, and `SHA256SUMS.txt` when GitHub Actions runners are enabled.

## MVP milestone

Demonstrated end-to-end in the CPUI desktop application with `ScriptedAdapter` and the `mini-pricing` Git repository fixture:

1. Create an isolated Git worktree and branch (`cpui-agent/task-NNN`) for each task.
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
- [ ] Integrate a real coding-agent runtime and add session recovery.

## References

- Pi — composable coding-agent experience
- Orca — desktop parallel coding workflow
- T3 Code — desktop agent sessions and workspace organization
- CPUI — native CPU-rendered immediate-mode Rust UI framework (`DEEIX-AI/cpui`)
