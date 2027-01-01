## Navigation

app-title = Yi
switch-language = 简体中文
nav-main = Main navigation
nav-board = Fleet Board
nav-agents = Agents
nav-browser = AI Browser
theme-system = System
theme-light = Light
theme-dark = Dark
count-running = { $count } running
count-queued = { $count } queued
count-review = { $count } review
count-merged = { $count } merged

## Projects and sessions

repo-path = /path/to/git/repo
open-repo = Open Repo
init-demo = Init Demo Repo
all = All
active = Active
review = Review
done = Done
no-matching-sessions = No sessions match the current filter.
after-task = after { $id }
repo-required = Enter a local Git repository path first.
repo-invalid = Not a Git repository: { $path }
repo-opened = Opened repository `{ $name }` on `{ $branch }`
demo-created = Initialized demo repo at { $path }
demo-failed = Failed to create demo repo: { $error }
open-project-first = Open a repository or initialize the demo repo first.
title-required = Enter a task title.

## Task board

board-empty = Multi-Agent Orchestration Workspace
board-help = Coordinate parallel worker & reviewer agents in isolated Git worktrees with concurrency limits, dependency pipelines, and explicit human approvals. Try 'Run Demo MVP' or 'Launch Demo Fleet' above.
run-demo = Run Demo MVP
lane-active = Active & Queued
lane-review = Approval Queue
lane-history = Completed & History
lane-empty = No tasks in this lane.
fleet = FLEET
max-parallel = Max Parallel
workers-one = 1 worker
workers-two = 2 workers
workers-three = 3 workers
workers-four = 4 workers
pause-all = Pause All
resume-all = Resume All
launch-fleet = Launch Demo Fleet
paused-count = Paused { $count } running task(s)
resumed-count = Resumed { $count } paused task(s)
dependency-none = No dependency
dependency-label = After { $id } ({ $title })
check-command = Check command
worker = Worker
reviewer = Reviewer
depends = Depends
worker-short = W: { $adapter }
reviewer-short = R: { $adapter }
card-attempt = Attempt { $attempt }/{ $max }
card-merge = merge { $commit }
inspect-task = Inspect { $id }
approve-task = Approve { $id }
resume-task = Resume { $id }
demo-title = Add discount cap and safe split_total validation
demo-prompt = Enforce max_discount_cents cap in apply_discount and raise ValueError when parts <= 0 in split_total, with unit tests.
demo-receipt-title = Add receipt formatter module and tests
demo-receipt-prompt = Create receipt.py formatting totals and split shares with unittest coverage.
demo-summary-title = Split the discounted total four ways
demo-summary-prompt = Use the pricing module to take 20% off 1,000 cents, split the total evenly four ways, and test it.
demo-report-title = Add cap & guard report integration tests
demo-report-prompt = After { $id } merges, verify discount cap and split_total guard via report.py.
fleet-launched = Launched demo fleet: { $first }, { $second }, { $third } (waiting on { $first })
adapter-mvp = Scripted MVP (Fail -> Repair)
adapter-fast = Scripted Fast (Direct Pass)
adapter-advisor = Yi Native Agent (Lead Advisor)
adapter-deputy = Yi Native Agent (Deputy)

## Task status

status-queued = Queued
status-waiting = Waiting
status-creating = Creating Worktree
status-worker = Worker Running
status-checks = Running Checks
status-reviewer = Reviewer Running
status-paused = Paused
status-awaiting = Awaiting Approval
status-merging = Merging
status-merged = Merged
status-rejected = Rejected
status-cancelled = Cancelled
status-failed = Failed
status-interrupted = Interrupted

## Session and approval

checks = Checks
session-dependency = after: { $id }
pause = Pause
cancel-task = Cancel Task
resume = Resume
resume-recovered = Resume Recovered
reject-discard = Reject & Discard
approval = Approval
passed-badge = Checks PASSED (attempt { $attempt }, { $ms } ms)
failed-badge = Checks FAILED (attempt { $attempt })
request-repair = Send follow-up
approve-merge = Approve & Merge
tools = Tools
timeline-empty = No matching timeline events
timeline-attempt = Attempt { $attempt }
event-system = System
event-tool = Tool
event-verdict = Verdict
event-error = Error
pass = PASS
fail = FAIL
diff-empty = No diff recorded yet
diff-help = Once the worker edits files inside the isolated worktree, the unified diff appears here.
all-files = All Files
checks-empty = No check runs recorded yet
checks-help = Verification commands run inside the task worktree after each worker attempt.
check-attempt = Attempt #{ $attempt }
exit-code = exit { $code }
elapsed = { $ms } ms
stdout = stdout
stderr = stderr
task-id = Task ID
repo-location = Repository Path
base-branch = Base Branch
isolated-branch = Isolated Branch
worktree-path = Worktree Path
base-commit = Base Commit
merge-commit = Merge Commit
worker-adapter = Worker Adapter
reviewer-adapter = Reviewer Adapter
depends-on = Depends On
workspace-check = Check Command
prompt = Prompt

## Agent settings

agents-title = BYO-Agent Hub
agents-detected = { $count } detected
agents-enabled = { $count } enabled
scan-installed = Scan Installed
native-title = Yi Native Agent & Adaptive Prompt Engine
preview-prompt = Preview Adaptive Prompt
native-help = Reality-driven 4-part briefs (Objective, optional Process, Observed Reality, Handling Issues) — zero rigid roleplay. Calibrate lighter constraints for frontier models like Astra.
stance = Stance
stance-advisor = Lead Advisor
stance-deputy = Deputy (Co-Pilot)
calibration = Calibration
tier-frontier = Frontier (Astra / Low-Constraint)
tier-standard = Standard (Balanced)
tier-guided = Guided (Structured)
model-hint = Model Hint
adaptive-guidance = Adaptive Guidance
guidance-hint = Optional concise domain note (keep light for frontier models)...
preview-title = ADAPTIVE PROMPT PREVIEW
catalog-title = INSTALLED & CATALOG AGENTS
agent-active = Active
agent-installed = Installed
agent-not-found = Not Found
agent-tier = Tier
version-unknown = version unknown
agent-binary = Binary: { $path }  •  { $version }
binary-missing = Binary `{ $program }` not found
agent-program = Program: { $program } (click Test or Scan Installed)
install-placeholder = Optional install command...
agent-install = Install { $id }
agent-test = Test { $id }
agent-disable = Disable { $id }
agent-enable = Enable { $id }
agent-remove = Remove { $id }
custom-heading = Add Custom Agent
custom-help = Register any local coding CLI or custom script. Supported placeholders in args template: { $placeholders }.
custom-id = Agent ID (e.g. my-agent)
custom-name = Display Name
custom-program = Binary / program (e.g. python3)
custom-args = Args template (e.g. -p { $placeholder })
custom-install = Optional install command
protocol = Protocol
protocol-cli = CLI Prompt
protocol-pi = Pi JSONL
custom-model = Model hint
send-stdin = Send prompt via stdin
add-agent = Add Agent
catalog-pi = Minimal extensible coding agent CLI with clean prompt mode.
catalog-claude = Anthropic's terminal coding agent (`claude -p`).
catalog-codex = OpenAI's lightweight coding agent (`codex exec`).
catalog-gemini = Google's open-source terminal coding agent (`gemini -p`).
catalog-opencode = Open-source terminal coding agent supporting many providers.
catalog-aider = Git-aware AI pair programmer CLI (`aider --yes-always`).
catalog-custom = User-registered custom agent CLI.
install-required = Enter an install command for `{ $id }` first.
agent-enabled = Agent `{ $id }` enabled.
agent-disabled = Agent `{ $id }` disabled.
agent-required = Custom agent requires both an ID and a program/binary path.
agent-reserved = ID `{ $id }` is reserved for a built-in runtime.
agent-added = Added and enabled custom agent `{ $id }`.
agent-removed = Removed custom agent `{ $id }`.
install-ok = Install finished (exit 0).
installed-agent = Installed agent `{ $id }`.
install-failed = Install failed (exit { $code }).
install-exit = Install for `{ $id }` exited with { $code }.
install-error = Install error: { $error }
install-agent-failed = Install failed for `{ $id }`: { $error }

## Terminal

scope = Scope
shell-policy = Policy
scope-worktree = Selected Worktree
scope-root = Project Root
policy-safe = Safe Read-Only
policy-workspace = Workspace Scoped
policy-unrestricted = Unrestricted
clear-blocks = Clear Blocks
cwd-worktree = worktree { $id } ({ $branch })
cwd-project = project { $name } ({ $branch })
cwd-data = data dir
stop-command = Stop Command
run-command = Run Command
policy-warning = Policy guard ({ $risk } risk): { $reason } — `{ $command }`
approve-run = Approve & Run
dismiss = Dismiss
redacted = { $count } redacted
truncated = truncated
block-prompt = Prompt { $id }
block-repair = Repair { $id }
block-copy = Copy { $id }
block-label = shell { $id }
block-stderr = STDERR
block-running = running
block-ok = ok
block-failed = failed
block-cancelled = cancelled
block-timeout = timed out
block-summary = { $status } · { $lines } lines of output
context-prompt = Appended { $label } to task prompt.
context-repair = Appended { $label } to repair instructions.

## Web browser

browser-back = Back
browser-forward = Forward
browser-reload = Reload
browser-url = http://127.0.0.1:3000 or https://docs.rs/...
browser-go = Go
browser-web = Allow Web
browser-local = Localhost Only
post-body = POST Body
reference-count = { $count } refs
token-count = ~{ $count } tokens
send-page-prompt = Send Page to Prompt
send-page-repair = Send Page to Repair
copy-snapshot = Copy AI Snapshot
snapshot-label = AI Browser snapshot
reader = Reader
elements = AI Elements
snapshot = AI Snapshot
headers-raw = Headers & Raw
filter-page = Filter page...
browser-empty = AI-native pure-Rust browser
browser-help = Fetches HTTP/HTTPS pages directly in Rust without Electron or WebView. Strips scripts/styles into a clean Reader view, assigns clickable @e1/@e2 semantic refs to links and forms, pretty-prints JSON, masks cookies, and builds token-budgeted AI snapshots.
reader-empty = (No readable text extracted from this response.)
elements-empty = No interactive elements detected
elements-help = This response has no links, buttons, inputs, or forms.
open-element = Open { $id }
submit-form = Submit { $id }
element-link = link
element-button = button
element-input = input
element-form = form
input-meta = name={ $name } type={ $kind }
snapshot-title = TOKEN-BUDGETED AI SNAPSHOT
character-count = { $count } chars
response-headers = RESPONSE HEADERS (SENSITIVE VALUES REDACTED)
raw-truncated = RAW BODY (TRUNCATED)
raw-body = RAW BODY
url-required = Enter a URL to open.

## Command approval

risk-critical = critical
risk-high = high
risk-medium = medium
guard-delete-root = Recursive deletion targeting root path
guard-delete-home = Recursive deletion targeting home directory
guard-delete-all = Wildcard recursive deletion
guard-force-push = Force-push can overwrite remote history
guard-hard-reset = Hard reset discards uncommitted work
guard-clean = Clean deletes untracked files and folders
guard-raw-write = Raw block write command
guard-filesystem = Filesystem formatting command
guard-shutdown = System shutdown command
guard-reboot = System reboot command
guard-format = Disk format command
guard-delete-files = Recursive Windows file deletion
guard-delete-dir = Recursive Windows directory deletion
guard-pipe = Piping remote/generated content directly into a shell
guard-redirect = Output redirection writes files under Safe Read-Only mode
guard-read-only = Command is outside the Safe Read-Only allowlist

## Session events

event-waiting = Task waiting on dependency
event-queued = Task queued
event-repair = Human requested targeted repair
event-resuming = Resuming interrupted session
event-approved = Approval granted
event-merged = Merged to base branch
event-merge-failed = Merge failed — changes kept in worktree
event-rejected = Changes rejected
event-cancelled = Task cancelled
event-failed = Task failed
event-dependency = Dependency `{ $id }` merged
event-creating = Creating isolated Git worktree
event-worktree = Worktree ready
event-slot = Queued for concurrency slot
event-checking = Running checks (attempt { $attempt })
event-check-failed = Checks FAILED (attempt { $attempt }, exit { $code })
event-review = Ready for human review — approve to merge or reject to discard
event-retry = Reviewer requested targeted repair — retrying (attempt { $attempt })
event-paused = Task paused
event-resumed = Task resumed
event-worker-start = Worker turn started (attempt { $attempt })
event-reviewer-start = Reviewer turn started (attempt { $attempt })
event-worker-message = Worker message
event-reviewer-message = Reviewer message
event-tool-start = { $role } tool start: { $tool }
event-tool-end = { $role } tool end: { $tool }
event-verdict-approved = Review verdict: Approved
event-verdict-repair = Review verdict: Changes Requested
event-worker-end = Worker turn finished
event-reviewer-end = Reviewer turn finished
event-worker-failed = Worker turn failed
event-reviewer-failed = Reviewer turn failed
detail-queued = Worker `{ $worker }`, reviewer `{ $reviewer }` on `{ $repo }` (base `{ $base }`).
detail-waiting = Waiting on `{ $id }` merge.
detail-creating = Branching from `{ $base }`.
detail-worktree = Branch `{ $branch }` at `{ $path }`
detail-adapter = Adapter: { $id }
detail-reusing = Reusing existing isolated worktree from previous session.
detail-fresh = Creating a fresh isolated worktree to resume execution.
detail-cancelled = Execution cancelled by user and worktree discarded.
detail-proceed = Proceeding to queue for an execution slot on the updated base branch.
detail-dirty = main repository has uncommitted changes; commit or stash them before merging
detail-scripted-approved = Approved { $files } changed file(s) with passing checks ({ $result }, { $ms } ms).

## Notifications and errors

toast-approval = Task { $id } is ready for approval
toast-cancelled = Cancelled { $id }
toast-rejected = Rejected and discarded { $id }
toast-merge-failed = Merge failed for { $id }: { $error }
toast-merged = Merged { $id } into { $branch }
toast-failed = Task { $id } failed: { $error }
task-not-found = task not found: { $id }
task-invalid-state = invalid task state `{ $status }` for action `{ $action }`
task-invalid-input = invalid input: { $error }
task-missing-worktree = missing worktree for task: { $id }
workspace-error = workspace error: { $error }
browser-invalid = invalid URL: { $error }
browser-blocked = URL blocked by browser policy: { $error }
browser-local-required = `{ $url }` is not localhost under Localhost Only mode
browser-unsupported = unsupported scheme `{ $scheme }`; only http and https are allowed
browser-http = HTTP error: { $error }
browser-io = I/O error: { $error }

## Conversation workspace

window-minimize = Minimize
window-maximize = Maximize
window-restore = Restore window
window-close = Close window
choose-appearance = Appearance
toggle-terminal = Toggle terminal
close-search = Close search
close-project = Hide project form
expand-agent = Expand chats for { $agent }
collapse-agent = Collapse chats for { $agent }
new-agent-chat = New chat with { $agent }
open-chat = Open { $title } ({ $id })
history-only = Disabled. Chat history is still available.
chat-native-agent = Native agent
chat-changes = Changes ({ $count })
chat-another-with = Start another chat with { $agent }
agent-disabled-help = Enable agents to continue chatting

new-thread = New chat
thread-home = Chat
toggle-sidebar = Toggle agents and chats
toggle-inspector = Toggle changes and terminal
add-project = Add project
choose-folder = Choose folder
pick-git-repo = Select a Git repository
projects = Projects
no-threads = No chats yet
filter-chats = Filter by status
search-chats = Search chats
intro-title = What would you like to build?
intro-no-project = Choose a project to start chatting, or try a demo.
chat-draft = Message your agent…
chat-settings = Chat settings
chat-title = Title (optional)
chat-title-hint = Defaults to the first line of your message
chat-send = Send message
chat-details = Show timeline
chat-messages = Back to chat
chat-repair-placeholder = Continue the conversation…
chat-draft-followup = Draft a follow-up while the agent works…
chat-repair-later = Send after review
chat-idle = Waiting for the agent…
chat-assignee = Worker agent
pane-diff = Diff
pane-shell = Terminal
pane-info = Details
pane-empty = Changes will appear here
pane-empty-help = Select a chat or start a task to inspect its files.
pane-select = Select a chat to view details.
pane-checks-empty = Check results will appear here.
pane-files = Changed files
terminal-hint = Enter a command…
terminal-ready = No commands yet
terminal-empty-help = Run a command below. Output can be added to the conversation.
terminal-check = Run checks
terminal-attach = Add { $id } to draft
terminal-attach-repair = Use { $id } in feedback
open-settings = Configure agents
prompt-empty = Write a task description first.

chat-latest = Jump to latest message
chat-activity = View activity
chat-checks = Activity · { $count } checks

## Built-in demo conversation

demo-inspecting = Inspecting pricing.py and test_pricing.py for “{ $title }”.
demo-implemented = Added the max_discount_cents cap and tests for discounts and split_total. Ready to check.
demo-repairing = Updating split_total to reject non-positive values of parts.
demo-repaired-complete = Updated split_total to raise ValueError when parts is zero or negative.
demo-repaired = Updated split_total to raise ValueError when parts <= 0. Running checks again.
demo-reviewing = Reviewing the changes in { $files } file(s) and the check results.
demo-check-failed = { $error }. When parts <= 0, split_total should raise ValueError("parts must be positive").
demo-scoped = Inspecting { $file } for “{ $title }”.
demo-scoped-done = Implemented { $file } and added tests in { $tests }.
demo-repair-file = Applying your feedback in { $file }.
demo-repair-test = Added { $method } to { $file } in response to your feedback.
demo-notes = The demo adapter is recording this task in .cpui-agent-task-notes.md. Source files stay unchanged.
chat-retry = Starting round { $attempt } with the reviewer's feedback
chat-demo-agent = Scripted demo
chat-fast-agent = Fast demo
chat-open-repo = Choose project
chat-keyboard = Send message (Ctrl+Enter)
diff-source = Show raw diff
diff-rendered = Show code view
diff-copy = Copy patch
check-copy = Copy check output for round { $attempt }
chat-check-result = { $count } tests passed
diff-file-all = All

## Patch selection

patch-unavailable = No patch could be matched for this file. Choose All to inspect the complete diff.
