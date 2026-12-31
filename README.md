# CPUI Agent

**A desktop-native multi-agent coding workspace built with CPUI.**

CPUI Agent aims to bring the composable coding-agent experience of Pi into a desktop environment inspired by Orca and T3 Code. It is designed around multiple agents working in parallel, not just a chat window around one CLI.

> Status: Multi-agent orchestration desktop implemented and verified on **CPUI 0.4.3** — featuring a 3-column Fleet Board, concurrency scheduler, DAG dependency chaining, multi-adapter registry (including a Pi-compatible `ProcessJsonlAdapter` subprocess protocol), human follow-up steering, interrupted session recovery, real Git worktrees, and atomic local JSON persistence.

## CPUI-first implementation

CPUI is the required foundation of the desktop application, not merely its name or visual style. Build the workspace shell, session views, task timeline, diff review, and approval UI with CPUI. Do not substitute another desktop UI framework. Keep the agent runtime and orchestration behind interfaces that the CPUI application consumes.

## Product direction

- **Multi-agent orchestration:** run, monitor, filter, pause/resume all, and schedule parallel tasks with configurable `max_concurrency` (`1..=8`) and `depends_on` DAG pipelines from one Fleet Board.
- **Runtime adapters:** assign independent Worker and Reviewer adapters per task via `AdapterRegistry`; ships `ScriptedAdapter` (`scripted-mvp` fail→repair and `scripted-fast` direct pass) plus `ProcessJsonlAdapter` for real Pi-compatible JSONL CLI runtimes.
- **Isolated workspaces:** give each task its own Git worktree and branch to prevent overlapping edits.
- **Coordinated roles & steering:** let a worker implement changes and a reviewer inspect diffs and test evidence, with automatic retries and explicit human `Request Repair` follow-up steering in the same worktree.
- **Human control & recovery:** surface tool calls, per-file filtered diffs, check logs, interrupted session recovery (`Resume Recovered`), and explicit approval queues.

## Workspace crates

| Crate | Layer | Responsibility |
| --- | --- | --- |
| `crates/cpui-agent-app` | CPUI desktop shell | CPUI 0.4.3 multi-project switcher, sidebar search/status filters, top-bar `Fleet Board` / `Session Detail` switcher, 3-column live Kanban with `Launch Demo Fleet`, role roster strip, human steering card, timeline/diff filters, and `cpui-test` UI tests |
| `crates/cpui-agent-runtime` | Agent runtime | Pi-compatible `AgentAdapter` trait, streaming `AgentEvent` protocol, `AdapterRegistry`, `ExecutionControl`, `ScriptedAdapter` (`FailThenRepair` / `DirectPass`), and subprocess `ProcessJsonlAdapter` |
| `crates/cpui-agent-orchestrator` | Orchestrator | Multi-session concurrency scheduler (`SlotGuard`), DAG dependency waiting (`WaitingForDependency`), fleet `pause_all` / `resume_all`, `request_repair` human steering, `resume_interrupted_task`, real check execution, and explicit merge/reject |
| `crates/cpui-agent-workspace` | Workspace | Real Git worktree creation/isolation, diff inspection (`git diff` + intent-to-add), merge/discard lifecycle, and `DemoRepoFixture` (`mini-pricing`) |
| `crates/cpui-agent-persistence` | Persistence | Backward-compatible atomic local JSON store (`workspace.json`) with `max_concurrency`, role adapter IDs, `depends_on`, and in-flight interruption recovery (including `waiting_for_dependency`) |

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
- [x] Build multi-agent Fleet Board, concurrency scheduler, DAG dependencies, human steering, and interrupted session recovery.
- [x] Implement Pi-compatible subprocess JSONL adapter (`ProcessJsonlAdapter`) and multi-adapter registry.
- [ ] Connect a live external coding-agent CLI/provider adapter in desktop settings UI.

## References

- Pi — composable coding-agent experience
- Orca — desktop parallel coding workflow
- T3 Code — desktop agent sessions and workspace organization
- CPUI — native CPU-rendered immediate-mode Rust UI framework (`DEEIX-AI/cpui`)
