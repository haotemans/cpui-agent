## Navigation

app-title = 易
switch-language = English
nav-main = 主导航
nav-board = 任务看板
nav-agents = 智能体
nav-browser = AI 浏览器
theme-system = 跟随系统
theme-light = 浅色
theme-dark = 深色
count-running = 运行中 { $count }
count-queued = 排队中 { $count }
count-review = 待审批 { $count }
count-merged = 已合并 { $count }

## Projects and sessions

repo-path = 输入本地 Git 仓库路径
open-repo = 打开仓库
init-demo = 创建演示仓库
all = 全部
active = 进行中
review = 待审批
done = 已结束
no-matching-sessions = 没有符合条件的会话。
after-task = 依赖 { $id }
repo-required = 请先输入本地 Git 仓库路径。
repo-invalid = 找不到有效的 Git 仓库，请检查路径 { $path }
repo-opened = 已打开仓库 { $name }，当前分支为 { $branch }
demo-created = 已在 { $path } 创建演示仓库
demo-failed = 创建演示仓库失败。{ $error }
open-project-first = 请先打开仓库或创建演示仓库。
title-required = 请输入任务标题。

## Task board

board-empty = 多智能体工作区
board-help = 每个任务都有独立的 Git 工作树。智能体分工编写和审查代码，检查通过后由你决定是否合并。可以先运行单个演示，或在上方启动并行演示。
run-demo = 运行演示
lane-active = 进行中与排队中
lane-review = 等待审批
lane-history = 已结束
lane-empty = 暂无任务
fleet = 任务概览
max-parallel = 并发上限
workers-one = 1 个任务
workers-two = 2 个任务
workers-three = 3 个任务
workers-four = 4 个任务
pause-all = 全部暂停
resume-all = 全部继续
launch-fleet = 启动并行演示
paused-count = 已暂停 { $count } 个任务
resumed-count = 已继续执行 { $count } 个任务
dependency-none = 无依赖
dependency-label = 在 { $id } 合并后（{ $title }）
check-command = 检查命令
worker = 执行者
reviewer = 审查者
depends = 依赖
worker-short = 执行 · { $adapter }
reviewer-short = 审查 · { $adapter }
card-attempt = 第 { $attempt }/{ $max } 次尝试
card-merge = 已合并 { $commit }
inspect-task = 查看 { $id }
approve-task = 批准 { $id }
resume-task = 继续 { $id }
demo-title = 添加折扣上限并校验分摊份数
demo-prompt = 为 apply_discount 设置 max_discount_cents 折扣上限，让 split_total 在 parts <= 0 时抛出 ValueError，并补充单元测试。
demo-receipt-title = 添加小票格式化模块 receipt.py 和测试
demo-receipt-prompt = 创建 receipt.py，格式化总金额和各份分摊金额，并编写单元测试。
demo-report-title = 为 report.py 添加折扣上限与分摊校验集成测试
demo-report-prompt = 在 { $id } 合并后，通过 report.py 验证折扣上限和 split_total 的参数校验。
fleet-launched = 已启动并行演示。{ $first } 和 { $second } 并行执行，{ $third } 等待 { $first } 合并。
adapter-mvp = 脚本演示（失败后修复）
adapter-fast = 快速演示（直接通过）
adapter-advisor = 内置智能体（首席顾问）
adapter-deputy = 内置智能体（助手）

## Task status

status-queued = 排队中
status-waiting = 等待依赖
status-creating = 正在创建工作树
status-worker = 正在执行
status-checks = 正在检查
status-reviewer = 正在审查
status-paused = 已暂停
status-awaiting = 待审批
status-merging = 正在合并
status-merged = 已合并
status-rejected = 已拒绝
status-cancelled = 已取消
status-failed = 失败
status-interrupted = 已中断

## Session and approval

checks = 检查
session-dependency = 依赖 { $id }
pause = 暂停
cancel-task = 取消任务
resume = 继续
resume-recovered = 恢复任务
reject-discard = 拒绝并丢弃
approval = 审批
passed-badge = 第 { $attempt } 次检查通过，用时 { $ms } 毫秒
failed-badge = 第 { $attempt } 次检查失败
request-repair = 发送追问
approve-merge = 批准并合并
tools = 工具
timeline-empty = 没有符合条件的事件
timeline-attempt = 第 { $attempt } 次
event-system = 系统
event-tool = 工具
event-verdict = 审查结论
event-error = 错误
pass = 通过
fail = 失败
diff-empty = 暂无代码差异
diff-help = 执行者在独立工作树中修改文件后，改动会汇总显示在这里。
all-files = 全部文件
checks-empty = 暂无检查记录
checks-help = 执行者每次完成修改后，都会在任务工作树中运行检查命令。
check-attempt = 第 { $attempt } 次检查
exit-code = 退出码 { $code }
elapsed = { $ms } 毫秒
stdout = 标准输出
stderr = 标准错误
task-id = 任务编号
repo-location = 仓库路径
base-branch = 基准分支
isolated-branch = 任务分支
worktree-path = 工作树路径
base-commit = 基准提交
merge-commit = 合并提交
worker-adapter = 执行适配器
reviewer-adapter = 审查适配器
depends-on = 依赖任务
workspace-check = 检查命令
prompt = 提示词

## Agent settings

agents-title = 智能体管理
agents-detected = 已检测到 { $count } 个
agents-enabled = 已启用 { $count } 个
scan-installed = 扫描已安装的智能体
native-title = 内置智能体与自适应提示词
preview-prompt = 预览自适应提示词
native-help = 提示词根据目标、可选的执行步骤、已知事实和问题处理方式生成。对 Astra 等能力较强的模型，可以减少约束。
stance = 角色
stance-advisor = 首席顾问
stance-deputy = 协作助手
calibration = 指导强度
tier-frontier = 前沿模型（少约束）
tier-standard = 标准（均衡）
tier-guided = 引导式（分步）
model-hint = 模型标识
adaptive-guidance = 补充说明
guidance-hint = 可选，简要描述业务背景或特殊要求
preview-title = 自适应提示词预览
catalog-title = 已安装和可选的智能体
agent-active = 已启用
agent-installed = 已安装
agent-not-found = 未找到
agent-tier = 能力档位
version-unknown = 版本未知
agent-binary = 程序路径 { $path }  ·  { $version }
binary-missing = 未找到程序 { $program }
agent-program = 程序 { $program }，点击“测试”或“扫描已安装的智能体”来检查
install-placeholder = 安装命令（可选）
agent-install = 安装 { $id }
agent-test = 测试 { $id }
agent-disable = 禁用 { $id }
agent-enable = 启用 { $id }
agent-remove = 移除 { $id }
custom-heading = 添加自定义智能体
custom-help = 可接入本地编程命令行工具或自定义脚本。参数模板支持 { $placeholders }。
custom-id = 智能体 ID，例如 my-agent
custom-name = 显示名称
custom-program = 程序名或路径，例如 python
custom-args = 参数模板，例如 -p { $placeholder }
custom-install = 安装命令（可选）
protocol = 协议
protocol-cli = 命令行提示词
protocol-pi = Pi JSONL
custom-model = 模型标识
send-stdin = 通过标准输入发送提示词
add-agent = 添加智能体
catalog-pi = 轻量、可扩展的编程智能体，支持直接传入提示词。
catalog-claude = Anthropic 的终端编程智能体（claude -p）。
catalog-codex = OpenAI 的轻量编程智能体（codex exec）。
catalog-gemini = Google 的开源终端编程智能体（gemini -p）。
catalog-opencode = 支持多家模型服务商的开源终端编程智能体。
catalog-aider = 集成 Git 的 AI 结对编程工具（aider --yes-always）。
catalog-custom = 自定义命令行智能体。
install-required = 请先填写 { $id } 的安装命令。
agent-enabled = 已启用智能体 { $id }。
agent-disabled = 已禁用智能体 { $id }。
agent-required = 请填写智能体 ID 和程序路径。
agent-reserved = { $id } 是内置智能体的保留 ID，请换一个。
agent-added = 已添加并启用自定义智能体 { $id }。
agent-removed = 已移除自定义智能体 { $id }。
install-ok = 安装完成，退出码为 0。
installed-agent = 已安装智能体 { $id }。
install-failed = 安装失败，退出码为 { $code }。
install-exit = { $id } 安装失败，退出码为 { $code }。
install-error = 安装出错。{ $error }
install-agent-failed = { $id } 安装失败。{ $error }

## Terminal

scope = 执行范围
shell-policy = 执行策略
scope-worktree = 所选工作树
scope-root = 项目根目录
policy-safe = 安全只读
policy-workspace = 限工作区
policy-unrestricted = 不限制
clear-blocks = 清空记录
cwd-worktree = 工作树 { $id }（{ $branch }）
cwd-project = 项目 { $name }（{ $branch }）
cwd-data = 数据目录
stop-command = 停止命令
run-command = 运行命令
policy-warning = { $risk }风险，需确认后才能执行。{ $reason }。命令为 `{ $command }`
approve-run = 批准并运行
dismiss = 取消
redacted = 已隐藏 { $count } 处敏感信息
truncated = 已截断
block-prompt = 附加到提示词 { $id }
block-repair = 附加到修复说明 { $id }
block-copy = 复制 { $id }
block-label = 终端记录 { $id }
block-stderr = 标准错误
block-running = 运行中
block-ok = 已完成
block-failed = 失败
block-cancelled = 已取消
block-timeout = 已超时
block-summary = { $status } · 共输出 { $lines } 行
context-prompt = 已将{ $label }附加到任务提示词。
context-repair = 已将{ $label }附加到修复说明。

## Web browser

browser-back = 后退
browser-forward = 前进
browser-reload = 刷新
browser-url = 输入网址，例如 http://127.0.0.1:3000
browser-go = 访问
browser-web = 允许访问网络
browser-local = 仅限本机
post-body = POST 请求体
reference-count = { $count } 个引用
token-count = 约 { $count } 个词元
send-page-prompt = 将页面附加到提示词
send-page-repair = 将页面附加到修复说明
copy-snapshot = 复制 AI 快照
snapshot-label = 网页快照
reader = 阅读模式
elements = 交互元素
snapshot = AI 快照
headers-raw = 响应头和原文
filter-page = 在页内搜索
browser-empty = AI 浏览器
browser-help = 输入网址即可阅读网页正文或查看格式化的 JSON。通过 @e1、@e2 等引用打开链接或提交表单，也可以生成隐去 Cookie 的页面快照。
reader-empty = 本次响应中没有可读文本。
elements-empty = 未检测到交互元素
elements-help = 本次响应中没有链接、按钮、输入框或表单。
open-element = 打开 { $id }
submit-form = 提交 { $id }
element-link = 链接
element-button = 按钮
element-input = 输入框
element-form = 表单
input-meta = 名称 { $name } · 类型 { $kind }
snapshot-title = AI 快照（已限制长度）
character-count = { $count } 个字符
response-headers = 响应头（已隐藏敏感信息）
raw-truncated = 响应原文（已截断）
raw-body = 响应原文
url-required = 请输入要访问的网址。

## Command approval

risk-critical = 极高
risk-high = 高
risk-medium = 中
guard-delete-root = 此命令会从根目录开始递归删除文件
guard-delete-home = 此命令会递归删除用户主目录
guard-delete-all = 此命令使用通配符递归删除文件
guard-force-push = 强制推送可能覆盖远程提交历史
guard-hard-reset = 硬重置会丢弃未提交的更改
guard-clean = 清理操作会删除未跟踪的文件和文件夹
guard-raw-write = 此命令可能直接写入块设备
guard-filesystem = 此命令会格式化文件系统
guard-shutdown = 此命令会关闭计算机
guard-reboot = 此命令会重启计算机
guard-format = 此命令会格式化磁盘
guard-delete-files = 此命令会在 Windows 上递归删除文件
guard-delete-dir = 此命令会在 Windows 上递归删除目录
guard-pipe = 此命令会通过管道将下载或生成的内容传入终端
guard-redirect = 只读模式下，重定向输出会写入文件
guard-read-only = 此命令不在安全只读模式的允许列表中

## Session events

event-waiting = 正在等待依赖任务
event-queued = 任务已进入队列
event-repair = 用户要求修复指定问题
event-resuming = 正在恢复中断的会话
event-approved = 用户已批准合并
event-merged = 已合并到基准分支
event-merge-failed = 合并失败，更改已保留在工作树中
event-rejected = 已拒绝更改
event-cancelled = 任务已取消
event-failed = 任务失败
event-dependency = 依赖任务 { $id } 已合并
event-creating = 正在创建独立的 Git 工作树
event-worktree = 工作树已就绪
event-slot = 正在排队等待执行
event-checking = 正在运行第 { $attempt } 次检查
event-check-failed = 第 { $attempt } 次检查失败，退出码为 { $code }
event-review = 等待审批。批准后将合并更改，拒绝后将丢弃更改。
event-retry = 审查者要求修复，开始第 { $attempt } 次尝试
event-paused = 任务已暂停
event-resumed = 任务已继续
event-worker-start = 执行者开始第 { $attempt } 次尝试
event-reviewer-start = 审查者开始第 { $attempt } 次审查
event-worker-message = 执行者消息
event-reviewer-message = 审查者消息
event-tool-start = { $role }开始调用 { $tool }
event-tool-end = { $role }结束调用 { $tool }
event-verdict-approved = 审查通过
event-verdict-repair = 审查未通过，需修改
event-worker-end = 本轮执行结束
event-reviewer-end = 本轮审查结束
event-worker-failed = 本轮执行失败
event-reviewer-failed = 本轮审查失败
detail-queued = 执行者为 { $worker }，审查者为 { $reviewer }。仓库为 { $repo }，基准分支为 { $base }。
detail-waiting = 等待任务 { $id } 合并。
detail-creating = 从 { $base } 创建任务分支。
detail-worktree = 分支 { $branch }，路径 { $path }
detail-adapter = 适配器 · { $id }
detail-reusing = 沿用上次会话的工作树。
detail-fresh = 创建新的工作树以恢复执行。
detail-cancelled = 用户已取消执行并丢弃工作树。
detail-proceed = 基准分支已更新，任务已排队等待执行。
detail-dirty = 主仓库有未提交的更改。请先提交或暂存到贮藏区，再合并任务。
detail-scripted-approved = 已通过审查，共改动 { $files } 个文件。检查通过，用时 { $ms } 毫秒（{ $result }）。

## Notifications and errors

toast-approval = 任务 { $id } 正等待你审批
toast-cancelled = 已取消任务 { $id }
toast-rejected = 已拒绝并丢弃任务 { $id } 的更改
toast-merge-failed = 任务 { $id } 合并失败。{ $error }
toast-merged = 任务 { $id } 已合并到 { $branch }
toast-failed = 任务 { $id } 执行失败。{ $error }
task-not-found = 未找到任务 { $id }
task-invalid-state = 当前任务状态（{ $status }）不支持此操作（{ $action }）
task-invalid-input = 输入无效。{ $error }
task-missing-worktree = 找不到任务 { $id } 的工作树
workspace-error = 工作区出错。{ $error }
browser-invalid = 网址无效。{ $error }
browser-blocked = 当前访问策略阻止了这个网址。{ $error }
browser-local-required = 当前仅允许访问本机，无法打开 { $url }
browser-unsupported = 不支持 { $scheme } 协议，仅支持 HTTP 和 HTTPS。
browser-http = HTTP 请求失败。{ $error }
browser-io = 读写失败。{ $error }

## Conversation workspace

window-minimize = 最小化
window-maximize = 最大化
window-restore = 还原窗口
window-close = 关闭窗口
choose-appearance = 外观
toggle-terminal = 显示或隐藏终端
close-search = 关闭搜索
close-project = 收起添加项目
expand-agent = 展开 { $agent } 的会话
collapse-agent = 收起 { $agent } 的会话
new-agent-chat = 与{ $agent }新建会话
open-chat = 打开 { $title }（{ $id }）
history-only = 已停用，仅显示历史会话
chat-native-agent = 内置智能体
chat-changes = { $count } 个文件有变更
chat-another-with = 继续与{ $agent }新聊
agent-disabled-help = 启用智能体后可继续对话

new-thread = 新会话
thread-home = 会话
toggle-sidebar = 显示或隐藏智能体与会话
toggle-inspector = 显示或隐藏差异和终端
add-project = 添加项目
choose-folder = 选择文件夹
pick-git-repo = 选择 Git 仓库
projects = 项目
no-threads = 暂无会话
filter-chats = 按状态筛选
search-chats = 搜索会话
intro-title = 想做点什么？
intro-no-project = 选择项目开始对话，或先试试演示。
chat-draft = 给智能体发消息…
chat-settings = 会话设置
chat-title = 会话标题（可选）
chat-title-hint = 默认使用消息的第一行
chat-send = 发送消息
chat-details = 查看完整时间线
chat-messages = 返回对话
chat-repair-placeholder = 继续对话，告诉智能体要改什么…
chat-draft-followup = 可以先写下想补充的内容…
chat-repair-later = 审查结束后可发送
chat-idle = 等待智能体响应…
chat-assignee = 执行智能体
pane-diff = 差异
pane-shell = 终端
pane-info = 详情
pane-empty = 改动会显示在这里
pane-empty-help = 选择会话或发起任务，查看文件改动。
pane-select = 选择一条会话查看详情。
pane-checks-empty = 检查完成后，结果会显示在这里。
pane-files = 改动文件
terminal-hint = 输入命令…
terminal-ready = 尚未运行命令
terminal-empty-help = 在下方运行命令。输出可以附加到任务或修复说明。
terminal-check = 运行检查
terminal-attach = 将 { $id } 附加到草稿
terminal-attach-repair = 将 { $id } 附加到反馈
open-settings = 配置智能体
prompt-empty = 请先填写任务内容。

chat-activity = 查看执行过程
chat-checks = 执行过程 · { $count } 次检查

## Built-in demo conversation

demo-inspecting = 正在检查 pricing.py 和 test_pricing.py，准备处理「{ $title }」。
demo-implemented = 已在 pricing.py 加入 max_discount_cents 上限，并为折扣和 split_total 补充测试，准备运行检查。
demo-repairing = 正在修复 split_total，让它拒绝小于或等于零的份数。
demo-repaired-complete = 已修复 split_total。现在 parts 小于或等于 0 时会抛出 ValueError。
demo-repaired = 已修复 split_total，在 parts <= 0 时抛出 ValueError，正在重新运行检查。
demo-reviewing = 正在审查 { $files } 个文件的改动和检查结果。
demo-check-failed = { $error }。当 parts <= 0 时，split_total 应抛出 ValueError("parts must be positive")。
demo-scoped = 正在检查 { $file }，准备处理「{ $title }」。
demo-scoped-done = 已实现 { $file }，并在 { $tests } 中添加测试。
demo-repair-file = 正在根据你的反馈修改 { $file }。
demo-repair-test = 已根据你的反馈在 { $file } 中添加 { $method }。
demo-notes = 演示执行器将把任务记录到 .cpui-agent-task-notes.md，源文件会保持原样。
chat-retry = 根据审查意见开始第 { $attempt } 轮
chat-demo-agent = 脚本演示
chat-fast-agent = 快速演示
chat-open-repo = 选择项目
chat-keyboard = 发送消息 (Ctrl+Enter)
diff-source = 查看原始差异
diff-rendered = 返回代码视图
diff-copy = 复制补丁
check-copy = 复制第 { $attempt } 轮检查输出
chat-check-result = { $count } 项测试通过
diff-file-all = 全部

## Patch selection

patch-unavailable = 没有找到这个文件对应的补丁，请选择“全部”查看完整差异。
