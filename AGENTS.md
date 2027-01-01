# AGENTS.md

Engineering guidelines and repository invariants for coding agents working on **易 (Yi)**.

## 1. Purpose & Non-Negotiable Principles

- **Desktop identity.** Use `易` in Simplified Chinese and `Yi` in English. Use `crates/cpui-agent-app/assets/yi.svg` as the source for the black and white fish. Reuse one fish rotated by 180 degrees about the shared center, swap the body and leaf colors, and preserve the contrasting rim on light and dark backgrounds. Show the icon once in the draggable CPUI title bar and the app name in its hover tooltip and accessible label. Keep the system window title localized for app switching. Use the integrated macOS title bar and keep window controls functional on Windows and Linux. Show the four main navigation destinations as icons with localized hover tooltips and accessible names. Group chats by worker adapter ID. Keep the reviewer in the worker’s chat. Order each group by latest activity and keep disabled agents’ history readable. Keep drafts separate per project and worker, and follow-ups separate per task. Start with the tools pane closed and keep the chat title’s status badge localized. The 256 px `icon.png` must match the largest entry in `icon.ico`. Preserve existing `cpui-agent` data paths, task branch names and crate identifiers for compatibility.

- **Cloud builds only.** Never compile on the local machine. Build and test in the cloud, then download the matching executable for local debugging (see §5).
- **CPUI-first:** Build all desktop UI (workspace shell, session views, task timeline, diff review, approval UI) with **`cpui` (`0.4.3`)**, the Rust CPU-rendered immediate-mode UI framework. Never substitute Electron, WebView, Tauri, GPUI, iced, or egui.
- **Human-in-the-loop merges:** Never auto-merge agent changes into a base branch. `approve_and_merge` and `reject_task` must remain explicit user-triggered actions, and merges into a dirty base repository must fail cleanly with `WorkspaceError::MainRepoDirty` (returning the task to `AwaitingApproval` so worktree edits are not lost).
- **Isolated Git worktrees:** Give each task its own branch (`cpui-agent/<task_id>`) and external worktree (`<data_dir>/worktrees/<task_id>`) so the base repository working tree stays clean and parallel tasks never overwrite each other.
- **Provider-agnostic runtime:** Keep the desktop UI decoupled from any single coding agent or model provider. Implement new runtimes behind `AgentAdapter` in `cpui-agent-runtime` using the Pi-compatible streaming `AgentEvent` protocol, and run them through `cpui-agent-orchestrator`.

## 2. Workspace Layout & Dependency Boundaries

| Crate | Path | Responsibility |
| --- | --- | --- |
| `cpui-agent-runtime` | `crates/cpui-agent-runtime` | `AgentAdapter` trait, `AgentRole` (`Worker` / `Reviewer`), streaming `AgentEvent` protocol, `prompt` (4-part adaptive brief, `ModelCapabilityTier`, `NativeStance`), `NativeAgentAdapter` (`LeadAdvisor` / `Deputy`), `CliAgentAdapter`, `catalog` (BYO-Agent detect/probe/install), `AdapterRegistry` / `AdapterInfo`, `ExecutionControl`, `ScriptedAdapter`, `ProcessJsonlAdapter`, and `TerminalPlanner` for one proposed action per CLI call. |
| `cpui-agent-workspace` | `crates/cpui-agent-workspace` | `WorkspaceService` trait, `GitWorkspaceManager` (repo inspection, external worktree lifecycle, diff inspection, merge, discard), and `DemoRepoFixture` (`mini-pricing`). |
| `cpui-agent-persistence` | `crates/cpui-agent-persistence` | Atomic local JSON store (`JsonFileStore` -> `workspace.json`), backward-compatible `PersistedWorkspace` schema (`SCHEMA_VERSION`, `#[serde(default)]` for new fields including `agent_profiles` and `native_agent`), settings (`language`, `max_concurrency`), and interruption recovery (`mark_inflight_tasks_interrupted`). |
| `cpui-agent-tools` | `crates/cpui-agent-tools` | GUI-free shared terminal (`portable-pty`, `vt100`, handoff and approval controller), **AI Shell** (`ShellBlock`, policy guardrails, secret redaction, truncation, cancel/timeout) and **AI Browser** (`ureq` + `native-tls`, HTML-to-Reader parser, `@eN` semantic element refs, form submission, JSON pretty-print, token-budgeted AI snapshots). |
| `cpui-agent-orchestrator` | `crates/cpui-agent-orchestrator` | Multi-session background `Orchestrator` with concurrency slot scheduler (`SlotGuard`), live `RwLock<AdapterRegistry>` hot-sync, DAG `depends_on` waiting (`WaitingForDependency`), fleet `pause_all` / `resume_all`, human `request_repair` steering, `resume_interrupted_task`, real check execution, and persistence sync. |
| `cpui-agent-app` | `crates/cpui-agent-app` | CPUI `0.4.3` desktop shell (`CpuiAgentApp`), CLI flags (`--data-dir`, `--demo`, `--demo-chats`, `--terminal`), views (`titlebar`, `sidebar`, `chat`, `workspace`, `patch`, `board`, `agents`, `terminal`, `shell`, `browser`), and headless `cpui-test` UI integration tests. |

**Strict layering rule:** `cpui-agent-runtime`, `cpui-agent-workspace`, `cpui-agent-persistence`, `cpui-agent-tools`, and `cpui-agent-orchestrator` MUST NOT depend on `cpui`, `cpui-test`, or any GUI/display crate. `cpui-agent-app` consumes orchestrator and workbench state via `mpsc` channels (`OrchestratorEvent` / `WorkbenchEvent`) and `Waker::wake()`.

## 3. CPUI 0.4.3 UI & Architecture Conventions

- **Keep dev and release profiles clean:** Preserve `[profile.dev.package."*"] opt-level = 2` in root `Cargo.toml` so software rendering stays responsive in dev builds, and keep `[profile.release]` (`opt-level = 2`, `lto = "thin"`, `codegen-units = 1`, `strip = true`) for compact desktop binaries.
- **Idempotent `App::ui`:** CPUI may run `App::ui` twice per frame when input or layout changes. Draining `mpsc::Receiver::try_recv()` is safe; never unconditionally increment counters or mutate unrelated state outside widget interaction branches (`.clicked()`, `.changed()`, etc.).
- **No blocking work on the UI thread:** Run Git commands, verification checks, and agent turns on background threads and call `Waker::wake()` when emitting updates so idle windows draw nothing and consume no CPU. Never render `ui.spinner()` for idle tasks.
- **Prevent layout collapse:** Place `ui.resizable()` and `ui.scroll()` inside sized containers and chain `.fill()` (or explicit bounds) so panes and scroll views do not collapse to zero height/width.
- **Borrowing & widget keys:**
  - Read `let t = ui.theme();` before starting a widget builder chain that borrows `ui`.
  - Use block bodies (`|ui| { ... }`) for closures that only declare widgets.
  - Wrap dynamic or reorderable list rows (sessions, timeline entries, diff lines, check runs, Kanban cards) in `ui.key(id, |ui| { ... })` so focus, scroll, and identity stay attached to the right item.
- **Theming & styling:** Use theme tokens (`t.surface`, `t.muted`, `t.border`, `t.accent`, `t.success`, `t.warning`, `t.danger`) and `Color::mix(...)` instead of hardcoded light/dark colors so both Slate Light and Dark themes remain readable. Color icons with `.text_color(...)` (not `.color(...)`).
- **Desktop languages:** Default to Simplified Chinese (`zh-CN`) for new and legacy workspaces. Keep English (`en-US`) available through the globe in the title bar and persist `settings.language`. Add matching Fluent messages under `crates/cpui-agent-app/locales/` for both languages. Keep stored user content, command output, diffs, and external agent replies unchanged.
- **Accessible & unambiguous names:** Keep interactive widget labels unique and descriptive on screen so assistive technology and `cpui_test::Harness::get(Role::..., name)` remain unambiguous (include task IDs in per-card Fleet Board actions such as `Inspect task-001`, `Approve task-001`, `Resume task-001`, and avoid duplicate button labels across toolbar, board, and sidebar).

## 4. Workspace, Runtime & Persistence Invariants

- **Lock ordering & scheduler safety:** Never hold `Orchestrator`'s `tasks` mutex while waiting on `Condvar`s (`scheduler` / `dep_notify`) or calling `workspace` / `adapter` methods. Always release concurrency slots via RAII (`SlotGuard`) so errors and cancellations never leak slots.
- **Concurrent Git operations.** Serialize worktree registration, pruning, removal and base-branch merges per shared Git directory. Release the lock before agent turns and checks. Independent repositories must be able to prepare tasks concurrently.
- **Git identity & branch names:** Pass `-c user.name=CPUI Agent -c user.email=cpui-agent@local` on internal commit/merge commands so operations work in environments without global Git config. Never hardcode `main` when inspecting or merging user repositories; always read and use `RepoInfo::current_branch` / `WorktreeHandle::base_branch`.
- **Safe diff inspection:** Only run `git add -N .` inside isolated task worktrees (never in the base repository) so newly created files appear in `git diff` without mutating the user's index. Keep worktrees outside the base repo directory.
- **Windows desktop & subprocess hygiene:**
  - Keep `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` at the top of `crates/cpui-agent-app/src/main.rs` so release `.exe` builds launch without a console window.
  - Set `CREATE_NO_WINDOW` (`0x0800_0000`) on Windows background subprocesses (`run_git`, `run_check_command`, `ProcessJsonlAdapter`) so spawning Git, checks, or CLI agents never flashes console windows.
  - Use `cpui_agent_workspace::PYTHON_BIN` / `default_demo_check_command()` (`python` on Windows, `python3` on Unix) instead of hardcoding `python3`.
  - Keep `JsonFileStore::default_data_dir()` using `%LOCALAPPDATA%\cpui-agent` (with `%APPDATA%` / `%USERPROFILE%` fallbacks) on Windows and XDG/`$HOME/.local/share/cpui-agent` on Unix.
- **Interactive terminals.** Keep each live PTY in the bottom panel, scoped to one chat or project and worker draft. Open in the selected worktree, or explicitly choose the project root. Never silently switch a missing worktree to the app data folder or another checkout. Preserve the shell and foreground program across handoff. Store terminal contents, goals, approvals and scrollback in memory only.
- **Terminal handoff.** Require the user to start delegation. A planner receives bounded redacted screen text and can propose one action at a time. Only the active, visible terminal may submit it. Revoke access on human input, takeover, hiding or switching. Validate ownership and output version again at the write boundary. Limit automatic input to the reviewed grammar at an empty shell prompt. Pause on sensitive prompts and require one explicit approval for any other proposed line. Keep the one-shot Commands policy separate from interactive PTY input. Use real PTYs and deterministic planners in cloud tests without calling model services.
- **Responsive lifecycle control:** Adapters must call `ExecutionControl::checkpoint` / `sleep_with_control` (or terminate child processes on cancel in `ProcessJsonlAdapter`) so pause, resume, and cancel work promptly. On cancellation, discard the task worktree and leave the base branch untouched.
- **Atomic persistence & recovery:** Serialize snapshot creation and publication within an orchestrator. Write each save to its own temporary file beside `workspace.json` and atomically replace the destination. Keep new schema fields annotated with `#[serde(default)]` for `SCHEMA_VERSION` compatibility, and keep `mark_inflight_tasks_interrupted` covering `waiting_for_dependency` so active/paused/waiting tasks from a previous run reload safely as `interrupted`.

## 5. Cloud Builds & Local Debugging

### Local workflow

1. Edit and review locally. Do not run `cargo build`, `cargo run`, `cargo check`, `cargo test`, `cargo clippy`, cross-compilation scripts, or IDE tasks that compile code locally.
2. Push the feature branch and check the cloud jobs for the intended commit. Use **Build Windows EXE** (`.github/workflows/build-windows.yml`) for the `yi-windows-x64` artifact. An authorized Linux cloud runner can also use `tools/build-windows-cross.sh`.
3. Download the matching build into a fresh directory under `dist/`. For Actions, pin the run with `tools/download-windows-exe.ps1 -RunId <id>` or `tools/download-windows-exe.sh --run-id <id>`. Verify the executable against `SHA256SUMS.txt` before running it. See the [PowerShell quick start](README.md#quick-start).
4. Launch the downloaded `yi.exe` directly and attach a debugger if needed. For a smoke test, use `--demo --data-dir <absolute-path>` with a fresh directory so Git resolves the demo worktrees correctly. After source changes, repeat the cloud build and download.

If the cloud build fails or the matching artifact is unavailable, report the blocker. Never substitute an older release or fall back to local compilation.

### Cloud checks

- **Runner prerequisites:** Rust `1.89+` (`edition = "2024"`, formatted via `rustfmt.toml`), `git`, `python3`/`python` (used by `mini-pricing` demo tests), and `xvfb-run` for headless Linux launch checks.
- **Required checks for code changes** (`.github/workflows/ci.yml`, cloud runners only):
  ```bash
  cargo fmt --all --check
  cargo test --workspace
  cargo clippy --workspace --all-targets -- -D warnings
  cargo build -p cpui-agent-app
  ```
  - All tests must pass with zero failures; Clippy must finish with zero warnings and zero errors.
  - Headless UI integration tests in `crates/cpui-agent-app/tests/ui_mvp_flow.rs` must use `cpui_test::Harness`, `step_delay: Duration::ZERO`, and `tempfile::tempdir()` so tests stay fast, deterministic, and isolated from user data.
  - Prefer verifying real end-to-end behavior (real Git worktrees, real check execution, and running checks against merged main repos).
- **Cloud Linux launch smoke test** (required when modifying `main.rs`, window options, theme setup, or top-level layout):
  ```bash
  bash tools/smoke-test-linux.sh
  ```
  Verifies the window stays running cleanly under `xvfb-run` until `timeout` (exit code `124`) with no stderr errors or panics.
- **Visual review.** A manual run of the CI workflow records sample desktop frames in the Windows job. Inspect the `yi-conversation-previews` artifact for the tested commit. Only the isolated `conversation_layout` and `terminal_ui` targets run with `CPUI_UPDATE_SNAPSHOTS=1`.
- **Artifact & snapshot hygiene:** Keep `/target`, `/dist/`, `*.new.png`, and `*.diff.png` untracked (already ignored in `.gitignore`).

## 6. Repository Tooling, Git & Documentation Workflow

- **Keep `tools/` neat and documented:** Place developer/release helper scripts under `tools/` (never loose in the repo root) and keep `tools/README.md` updated whenever adding, renaming, or removing scripts.
- Work on feature branches (`feat/...`, `fix/...`, `docs/...`, `refactor/...`). Do not push directly to `main` unless explicitly requested.
- Use Conventional Commits (`feat:`, `fix:`, `refactor:`, `test:`, `docs:`, `chore:`).
- Keep `README.md` (crate table, repository structure, CLI flags, Windows download instructions, roadmap checkboxes) and `AGENTS.md` in sync whenever crate boundaries, workflows, or invariants change.
- For visible changes to `crates/cpui-agent-app`, `crates/cpui-agent-orchestrator`, or `README.md`, keep commits focused and avoid committing generated demo directories (`.cpui-agent-demo/`), downloaded binaries (`/dist/`), or build artifacts (`/target`).
