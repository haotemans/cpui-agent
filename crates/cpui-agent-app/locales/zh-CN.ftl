## Navigation

app-title = 易
switch-language = English
nav-main = 主导航
nav-browser = AI 浏览器
theme-system = 跟随系统
theme-light = 浅色
theme-dark = 深色

## Projects and sessions

repo-path = 输入本地 Git 仓库路径
open-repo = 打开仓库
init-demo = 创建演示仓库
all = 全部
active = 进行中
review = 待审批
done = 已结束
no-matching-sessions = 没有符合条件的会话。
repo-required = 请先输入本地 Git 仓库路径。
repo-invalid = 找不到有效的 Git 仓库，请检查路径 { $path }
repo-opened = 已打开仓库 { $name }，当前分支为 { $branch }
demo-created = 已在 { $path } 创建演示仓库
demo-failed = 创建演示仓库失败。{ $error }
open-project-first = 请先打开仓库或创建演示仓库。
title-required = 请输入任务标题。

## Conversation options

run-demo = 体验离线演示
check-command = 检查命令
worker = 执行者
reviewer = 审查者
demo-title = 添加折扣上限并校验分摊份数
demo-prompt = 为 apply_discount 设置 max_discount_cents 折扣上限，让 split_total 在 parts <= 0 时抛出 ValueError，并补充单元测试。
demo-receipt-title = 添加小票格式化模块 receipt.py 和测试
demo-receipt-prompt = 创建 receipt.py，格式化总金额和各份分摊金额，并编写单元测试。
demo-summary-title = 计算折后金额与四人分摊
demo-summary-prompt = 用定价模块计算 1000 分打八折后的总额，再把它平均分成四份，并补充测试。

## Task status

status-queued = 排队中
status-waiting = 等待依赖
status-creating = 正在创建工作树
status-worker = 处理中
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
diff-help = 易在独立工作树中修改文件后，改动会显示在这里。
all-files = 全部文件
checks-empty = 暂无检查记录
checks-help = 在会话设置里填入检查命令。易修改文件后，会在工作树中运行它。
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
depends-on = 依赖任务
workspace-check = 检查命令
prompt = 提示词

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
event-worker-start = 开始第 { $attempt } 轮
event-reviewer-start = 审查者开始第 { $attempt } 次审查
event-worker-message = 回复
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
workspace-save-error = 未能保存工作区，请检查数据目录的可用空间和写入权限。{ $error }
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
open-chat = 打开 { $title }（{ $id }）
history-only = 已停用，仅显示历史会话
chat-changes = { $count } 个文件有变更

new-thread = 新会话
thread-home = 会话
toggle-sidebar = 显示或隐藏项目与会话
toggle-inspector = 显示或隐藏差异和检查
add-project = 添加项目
choose-folder = 选择文件夹
pick-git-repo = 选择 Git 仓库
projects = 项目
no-threads = 暂无会话
filter-chats = 按状态筛选
search-chats = 搜索会话
intro-title = 想做点什么？
intro-no-project = 选择项目开始对话，或先试试演示。
chat-draft = 给易发消息…
chat-settings = 会话设置
chat-title = 会话标题（可选）
chat-title-hint = 默认使用消息的第一行
chat-send = 发送消息
chat-details = 查看完整时间线
chat-messages = 返回对话
chat-repair-placeholder = 继续对话…
chat-draft-followup = 可以先写下想补充的内容…
chat-repair-later = 本轮结束后可发送
chat-idle = 等待回复…
pane-diff = 差异
pane-shell = 终端
pane-info = 详情
pane-empty = 改动会显示在这里
pane-empty-help = 选择会话或发起任务，查看文件改动。
pane-select = 选择一条会话查看详情。
pane-checks-empty = 检查完成后，结果会显示在这里。
pane-files = 改动文件
terminal-hint = 输入命令…
terminal-home = 用户主目录
terminal-unavailable = 当前工作树或项目目录不可用
terminal-presets = 常用命令
terminal-guarded-help = 逐条运行命令，结果可附到聊天。需要连续输入时切到「终端」。
term-commands = 命令
terminal-screen = 交互终端
term-hide = 隐藏终端面板
term-expand = 放大终端面板
term-restore = 还原终端面板
term-switch = 切换终端
term-new = 新建终端
term-new-ai = 新建接力终端
term-in-project = 在项目根目录打开终端
term-bottom = 回到底部
term-copy = 复制选区或当前屏幕
term-kill = 终止当前终端
term-close-confirm = 终止 { $name } 和其中运行的程序？
term-end = 终止
term-exited = 终端已退出，退出码为 { $code }
term-start-failed = 无法启动终端。{ $error }
term-close-tab = 关闭此终端
term-paste-check = 多行粘贴可能立即执行命令，请先确认内容
term-paste = 确认粘贴
term-review = 批准后，易会继续操作。请核对提示符和命令。
term-review-stdin = 当前程序可能正在等输入。批准后会输入这一行并回车。
term-proposal = { $agent } 想在这里输入
term-chat = 在新终端中交给易
term-goal-long = 终端目标过长，请缩短后再发送
term-approve = 仅批准这一步
term-take = 接回
term-give = 交给易
term-give-hint = 将当前终端交给易，你可以随时接回
term-resume = 继续交给易
term-origin = 启动于 { $path }
term-you = 你在操作
term-opening = 正在启动终端…
term-input-full = 终端输入繁忙，请重试
term-thinking = { $agent } 正在判断下一步
term-observing = { $agent } 正在等待终端输出
term-question = 已交还给你 · { $message }
term-done = 已交还给你 · { $message }
term-stale = 终端状态已变化，请核对后继续
term-limit = 已到本轮步数上限，控制权已交还给你
term-private = 请直接输入，易已停止读取终端
term-failed = 易已停止接力。{ $error }
term-interrupt = 中断当前程序 (Ctrl+C)
term-goal = 让易接着做什么？
term-share = 请检查敏感信息。开始后会向所选模型发送目标和每步的屏幕内容。
term-start = 开始接力
terminal-check = 运行检查
terminal-attach = 将 { $id } 附加到草稿
terminal-attach-repair = 将 { $id } 附加到反馈
prompt-empty = 请先填写任务内容。

chat-latest = 回到最新消息
chat-activity = 查看执行过程
chat-checks = 执行过程 · { $count } 次检查

## Built-in demo conversation

demo-inspecting = 正在检查 pricing.py 和 test_pricing.py，准备处理「{ $title }」。
demo-implemented = 已在 pricing.py 加入 max_discount_cents 上限，并为折扣和 split_total 补充测试。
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
chat-retry = 正在开始第 { $attempt } 轮
chat-demo-agent = 离线演示
chat-open-repo = 选择项目
chat-keyboard = 发送消息 (Ctrl+Enter) · 输入 /终端 加目标可在终端中接力
diff-source = 查看原始差异
diff-rendered = 返回代码视图
diff-copy = 复制补丁
check-copy = 复制第 { $attempt } 轮检查输出
chat-check-result = { $count } 项测试通过
diff-file-all = 全部

## Patch selection

patch-unavailable = 没有找到这个文件对应的补丁，请选择“全部”查看完整差异。

## Yi model connections and projects

nav-models = 模型设置
model-intro = 聊天和终端接力共用当前模型。切换后，下一轮会向新服务发送相关对话、代码或终端内容。
model-required = 请先配置可用的模型。
model-configure = 配置模型
model-change = 切换模型
model-add = 添加模型
model-remove = 移除
model-confirm-remove = 确认移除
model-test = 测试连接
model-test-tip = 向当前地址发送一条简短的测试消息，可能产生费用。
model-testing = 连接中…
model-connected = 模型已响应
model-save = 保存并使用
model-connections = 已保存的模型
model-protocol = 接口协议
model-endpoint = 服务地址
model-id = 模型名称
model-id-hint = 填写服务提供的模型标识
model-key = 临时密钥
model-key-hint = 可选，仅本次启动有效
model-key-present = 本次启动已设置，留空保留
model-forget-key = 清除临时密钥
model-env = 密钥变量名
model-privacy = 密钥和环境变量名任选一项。只保存变量名，临时密钥在退出后清除。无需认证时两项都留空。
model-notes = 易的自定义指令
model-notes-hint = 对所有模型生效，请勿填写密钥或密码
model-endpoint-error = 请输入 HTTPS 服务地址。本机服务也可使用 HTTP。地址中不能包含凭据、查询参数或片段。
model-id-error = 请填写有效的模型名称。
model-env-error = 请填写有效的环境变量名，并确保变量有值。
model-key-error = 请重新输入本次使用的临时密钥。
model-unreachable = 连接失败，请检查服务地址和网络。
model-unauthorized = 请检查密钥和模型访问权限。
model-not-found = 请核对服务地址、接口协议和模型名称。
model-rate-limit = 服务限制了请求，请稍后重试或检查用量额度。
model-blocked = 回复包含凭据，易已拦截这条内容。
model-interrupted = 模型连接中断，请稍后重试。
model-invalid-action = 模型返回了无法识别的操作，易已暂停。
model-step-limit = 本轮已达到操作次数上限，可以追问继续。
model-check-failed = 检查未通过，请查看检查记录后继续。
model-bad-response = 无法读取服务响应，请检查接口协议和模型名称。
back-to-chat = 返回对话
expand-project = 展开 { $project } 的会话
collapse-project = 收起 { $project } 的会话
new-project-chat = 在 { $project } 新建会话
chat-another = 另开会话
event-followup = 用户追问
chat-no-history = 还没有会话
chat-archived = 历史会话
chat-archived-hint = 这段历史对话仅供查看。可以在同一项目里与易新聊。
status-reply = 可继续对话
