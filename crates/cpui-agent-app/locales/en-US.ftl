## Navigation

app-title = Yi
switch-language = 简体中文
nav-main = Main navigation
nav-browser = AI Browser
theme-system = System
theme-light = Light
theme-dark = Dark

## Projects and sessions

repo-path = /path/to/git/repo
open-repo = Open Repo
init-demo = Init Demo Repo
all = All
active = Active
review = Review
done = Done
no-matching-sessions = No sessions match the current filter.
repo-required = Enter a local Git repository path first.
repo-invalid = Not a Git repository: { $path }
repo-opened = Opened repository `{ $name }` on `{ $branch }`
demo-created = Initialized demo repo at { $path }
demo-failed = Failed to create demo repo: { $error }
open-project-first = Open a repository or initialize the demo repo first.
title-required = Enter a task title.

## Conversation options

run-demo = Try offline demo
check-command = Check command
worker = Worker
reviewer = Reviewer
demo-title = Add discount cap and safe split_total validation
demo-prompt = Enforce max_discount_cents cap in apply_discount and raise ValueError when parts <= 0 in split_total, with unit tests.
demo-receipt-title = Add receipt formatter module and tests
demo-receipt-prompt = Create receipt.py formatting totals and split shares with unittest coverage.
demo-summary-title = Split the discounted total four ways
demo-summary-prompt = Use the pricing module to take 20% off 1,000 cents, split the total evenly four ways, and test it.

## Task status

status-queued = Queued
status-waiting = Waiting
status-creating = Creating Worktree
status-worker = Working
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
diff-help = Changes made in the isolated worktree appear here.
all-files = All Files
checks-empty = No check runs recorded yet
checks-help = Set a check command in chat settings. Yi runs it in the worktree after editing files.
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
depends-on = Depends On
workspace-check = Check Command
prompt = Prompt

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
event-worker-start = Started turn { $attempt }
event-reviewer-start = Reviewer turn started (attempt { $attempt })
event-worker-message = Reply
event-reviewer-message = Reviewer message
event-tool-start = { $role } tool start: { $tool }
event-tool-end = { $role } tool end: { $tool }
event-verdict-approved = Review verdict: Approved
event-verdict-repair = Review verdict: Changes Requested
event-worker-end = Turn finished
event-reviewer-end = Reviewer turn finished
event-worker-failed = Turn failed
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
workspace-save-error = Could not save the workspace. Check disk space and write access to the data folder. { $error }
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
open-chat = Open { $title } ({ $id })
history-only = Disabled. Chat history is still available.
chat-changes = Changes ({ $count })

new-thread = New chat
thread-home = Chat
toggle-sidebar = Toggle projects and chats
toggle-inspector = Toggle changes and checks
add-project = Add project
choose-folder = Choose folder
pick-git-repo = Select a Git repository
projects = Projects
no-threads = No chats yet
filter-chats = Filter by status
search-chats = Search chats
intro-title = What would you like to build?
intro-no-project = Choose a project to start chatting, or try a demo.
chat-draft = Message Yi…
chat-settings = Chat settings
chat-title = Title (optional)
chat-title-hint = Defaults to the first line of your message
chat-send = Send message
chat-details = Show timeline
chat-messages = Back to chat
chat-repair-placeholder = Continue the conversation…
chat-draft-followup = Draft a follow-up while Yi works…
chat-repair-later = Send when this turn finishes
chat-idle = Waiting for a reply…
pane-diff = Diff
pane-shell = Terminal
pane-info = Details
pane-empty = Changes will appear here
pane-empty-help = Select a chat or start a task to inspect its files.
pane-select = Select a chat to view details.
pane-checks-empty = Check results will appear here.
pane-files = Changed files
terminal-hint = Enter a command…
terminal-home = Home directory
terminal-unavailable = The worktree or project folder is unavailable
terminal-presets = Quick commands
terminal-guarded-help = Run one command at a time and attach results to chat. For a live shell, switch to Terminal.
term-commands = Commands
terminal-screen = Interactive terminal
term-hide = Hide terminal panel
term-expand = Maximize terminal panel
term-restore = Restore terminal panel
term-switch = Switch terminal
term-new = New terminal
term-new-ai = New handoff terminal
term-in-project = Open terminal in project root
term-bottom = Scroll to bottom
term-copy = Copy selection or visible screen
term-kill = Terminate current terminal
term-close-confirm = Terminate { $name } and its running programs?
term-end = Terminate
term-exited = Shell exited with code { $code }
term-start-failed = Could not open the terminal. { $error }
term-close-tab = Close this terminal
term-paste-check = Multiline paste can execute commands. Review the text first.
term-paste = Paste
term-review = Review the prompt and command before letting Yi continue.
term-review-stdin = This may go to a running program. Approval sends the line and Enter.
term-proposal = { $agent } proposes this input
term-chat = Hand off to Yi in a new terminal
term-goal-long = Shorten the terminal goal and try again.
term-approve = Approve this step
term-take = Take over
term-give = Hand off to Yi
term-give-hint = Let Yi work in this terminal. You can take over at any time.
term-resume = Resume with Yi
term-origin = Started in { $path }
term-you = You have control
term-opening = Starting the shell…
term-input-full = Terminal input is busy. Try again.
term-thinking = { $agent } is planning the next step
term-observing = { $agent } is waiting for terminal output
term-question = Your turn · { $message }
term-done = Back to you · { $message }
term-stale = Terminal changed. Review before continuing.
term-limit = Step limit reached. You have control.
term-private = Your input is needed. Yi has stopped reading the terminal.
term-failed = Yi stopped the handoff. { $error }
term-interrupt = Interrupt process (Ctrl+C)
term-goal = What should Yi do next?
term-share = Check for sensitive data. The selected model receives the goal and a screen snapshot at each step.
term-start = Start
terminal-check = Run checks
terminal-attach = Add { $id } to draft
terminal-attach-repair = Use { $id } in feedback
prompt-empty = Write a task description first.

chat-latest = Jump to latest message
chat-activity = View activity
chat-checks = Activity · { $count } checks

## Built-in demo conversation

demo-inspecting = Inspecting pricing.py and test_pricing.py for “{ $title }”.
demo-implemented = Added the max_discount_cents cap and tests for discounts and split_total.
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
chat-retry = Starting round { $attempt }
chat-demo-agent = Offline demo
chat-open-repo = Choose project
chat-keyboard = Send (Ctrl+Enter) · Type /terminal and a goal to start a terminal handoff
diff-source = Show raw diff
diff-rendered = Show code view
diff-copy = Copy patch
check-copy = Copy check output for round { $attempt }
chat-check-result = { $count } tests passed
diff-file-all = All

## Patch selection

patch-unavailable = No patch could be matched for this file. Choose All to inspect the complete diff.

## Yi model connections and projects

nav-models = Model settings
model-intro = Chat and terminal handoffs share one model. From the next turn, the selected service receives relevant chat history, code or terminal text.
model-required = Configure a working model first.
model-configure = Set up model
model-change = Switch model
model-add = Add model
model-remove = Remove
model-confirm-remove = Confirm removal
model-test = Test connection
model-test-tip = Send a short test message to this endpoint. Usage charges may apply.
model-testing = Connecting…
model-connected = Model responded
model-save = Save and use
model-connections = Saved models
model-protocol = API format
model-endpoint = Endpoint
model-id = Model ID
model-id-hint = Model ID from your service
model-key = Session key
model-key-hint = Optional, kept in memory only
model-key-present = Already set, leave blank to keep
model-forget-key = Clear session key
model-env = Key variable
model-privacy = Enter a session key or the name of an environment variable. Only variable names are saved. Leave both blank for unauthenticated services.
model-notes = Custom instructions for Yi
model-notes-hint = Applies to all models. Keep credentials out of these instructions.
model-endpoint-error = Enter an HTTPS endpoint or a local HTTP address. Omit credentials, query parameters and fragments.
model-id-error = Enter a valid model ID.
model-env-error = Enter a valid environment variable name and check its value.
model-key-error = Re-enter your session key.
model-unreachable = Connection failed. Check the endpoint and network.
model-unauthorized = Check your API key and permission to use this model.
model-not-found = Check the endpoint, API format and model ID.
model-rate-limit = Request limited. Retry later or check the usage allowance.
model-blocked = Yi blocked a response containing credentials.
model-interrupted = Model connection interrupted. Try again later.
model-invalid-action = Yi stopped because the model returned an unsupported action.
model-step-limit = This turn reached its action limit. Send a follow-up to continue.
model-check-failed = Checks failed. Review the results before continuing.
model-bad-response = Invalid response. Check the API format and model ID.
back-to-chat = Back to chat
expand-project = Expand chats in { $project }
collapse-project = Collapse chats in { $project }
new-project-chat = New chat in { $project }
chat-another = Start another chat
event-followup = User follow-up
chat-no-history = No chats yet
chat-archived = Archived chat
chat-archived-hint = This conversation is read-only. Start a new chat with Yi in this project.
status-reply = Ready for a reply
