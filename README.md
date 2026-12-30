# CPUI Agent

**A desktop-native multi-agent coding workspace built with CPUI.**

CPUI Agent aims to bring the composable coding-agent experience of Pi into a desktop environment inspired by Orca and T3 Code. It is designed around multiple agents working in parallel, not just a chat window around one CLI.

> Status: early design and initialization. The capabilities below are planned, not yet implemented.

## CPUI-first implementation

CPUI is the required foundation of the desktop application, not merely its name or visual style. Build the workspace shell, session views, task timeline, diff review, and approval UI with CPUI. Do not substitute another desktop UI framework. Keep the agent runtime and orchestration behind interfaces that the CPUI application consumes.

## Product direction

- **Multi-agent sessions:** run, monitor, pause, and resume independent tasks from one workspace.
- **Runtime adapters:** keep the desktop UI independent of a single coding agent or model provider; start with a Pi-compatible interface.
- **Isolated workspaces:** give each task its own Git worktree and branch to prevent overlapping edits.
- **Coordinated roles:** let a worker implement changes and a reviewer inspect diffs and test evidence, with targeted retries.
- **Human control:** surface tool calls, diffs, logs, and approval requests; keep merges explicit and user-controlled.

## Proposed architecture

| Layer | Responsibility |
| --- | --- |
| CPUI desktop shell | CPUI-based project selection, multi-session layout, task and review views |
| Agent runtime | Adapter protocol, streaming events, execution lifecycle, cancellation |
| Orchestrator | Task routing, worker/reviewer coordination, retry policy |
| Workspace | Local Git worktrees, branch isolation, diff inspection |
| Persistence | Local session history, settings, recoverable tasks |

The desktop framework is fixed: CPUI. Validate the runtime and workspace boundaries independently of the agent provider, then wire them into the CPUI application.

## MVP milestone

Demonstrate one complete workflow in a CPUI desktop application with a scripted runtime adapter and a tiny test repository:

1. Create an isolated Git worktree for a task.
2. Assign a worker and a reviewer; stream progress into the task timeline.
3. Run the actual checks; show failures and let the reviewer request a targeted repair.
4. Re-run the checks and show passing evidence alongside the final diff.
5. Ask the user to approve or reject the changes before merging.

## Roadmap

- [ ] Initialize the CPUI desktop application and verify it launches.
- [ ] Define the agent adapter and event contracts.
- [ ] Implement task lifecycle and worktree isolation.
- [ ] Prove the worker/reviewer MVP with a scripted adapter.
- [ ] Build the CPUI task workspace, session timeline, and diff review.
- [ ] Integrate a real coding-agent runtime and add session recovery.

## References

- Pi — composable coding-agent experience
- Orca — desktop parallel coding workflow
- T3 Code — desktop agent sessions and workspace organization
