# Codex 后台任务状态接入调研

日期：2026-09-23。需求已确认：在现有额度组件中显示任务完成、等待确认、执行失败等状态。本轮仅调研，未安装 Hook、修改 Codex 配置或应用源码，也未触发测试任务。

## 2026-09-24 验证更新

当前结论以 [M2 状态支持矩阵](M2_STATUS_MATRIX.zh-CN.md) 为准：实际桌面 session 开始/完成历史与实时追加已取证；隔离 App Server 不观察现有桌面，Hooks 未完成桌面信任与触发验证。推荐只读 session 实验适配；正式任务功能仍不启用。下文保留 2026-09-23 的研究判断，不作为已接入声明。

## 历史结论

可行性较高，建议先验证官方 Hooks 向本地状态接收器传递事件，再补足真实终态和问答等待状态。不能承诺目前已能完整监控桌面应用的所有任务。

## 核实证据

- 本机 `codex --version` 返回 `0.155.0-alpha.9`；`codex features list` 返回 `hooks stable true`。这证明当前 CLI 具备功能开关，不等于桌面应用每种状态均已接通。
- 只读抽样两个近期本地 session JSONL 尾部，实际发现 `task_started`、`task_complete`、`item_completed` 等事件类型。仅统计类型，没有输出对话正文。未证明所有当前桌面会话都持续写入同一路径。
- 现有项目 `src/tray_icon.rs` 有气泡通知；`src/window.rs` 有窗口绘制、消息分发和额度提醒逻辑，但尚无任务状态接收模块。
- 同类 [TaskbarQuota](https://github.com/zioder/TaskbarQuota) 已做本地 Agent 活动显示。只读查看其 [AgentActivityScanner.cs](https://github.com/zioder/TaskbarQuota/blob/main/src/TaskbarQuota.App/AgentActivity/AgentActivityScanner.cs)，发现扫描 Codex sessions，并识别 task_complete 等记录。可参考事件读取思路，不直接继承其推断规则。

## 接入方式比较

| 方式 | 价值 | 边界 | 建议 |
| --- | --- | --- | --- |
| 官方 Hooks | 在生命周期节点主动上报，减少扫描 | 桌面实际触发、信任流程、事件顺序待测；停止 Hook 不一定代表最终结束 | 优先做兼容性验证 |
| 官方 App Server 事件 | 有明确 turn 完成/失败/中断及运行状态 | 必须有相应连接和订阅；新起独立 server 不证明能旁听现有桌面任务 | 有受支持连接时优先使用 |
| 本地会话记录 | 不必接管任务，可补充开始/完成事件 | 格式会变化；写盘延迟、缺失事件、问答和失败覆盖待测 | 明示数据来源的补充方案 |
| 旧 notify 配置 | 完成事件回调简单 | 官方文档目前只列 agent-turn-complete；TUI 通知不能混作桌面通用接口 | 不作为完整状态方案 |
| Windows 通知监听 | 可以读取已经产生的应用通知 | 需要通知读取授权；没发出的通知无法补出完整任务状态 | 不推荐作为主要数据源 |

## 状态语义

- 执行中：需要该线程、该轮次明确开始事件。看到 Codex 进程不等于任务在执行。
- 待授权：PermissionRequest 是审批入口，可有其他 Hook 或自动审批直接解决；显示后必须跟踪后续事件清除，避免永久挂起。
- 待回答：独立于权限审批，需验证结构化用户提问与回答事件，不能假设 PermissionRequest 覆盖此情况。
- 本轮完成：优先明确终态；不是整个长期目标已完成，也不是所有后台命令都结束。Stop Hook 可能被其他 Hook 要求继续，不能无条件当作最终成功。
- 执行失败：需要终态错误证据；单次测试或命令非零退出，可能随后被修复，不应立即把整轮判失败。
- 已中断：用户主动停止，与失败分开。
- 状态未知：程序重启、事件流断开或丢失终态时显示未知，不用超时推断成功/失败。

## 候选产品呈现（未实施）

常驻区域保留额度，并增加状态摘要，例如 `Codex · 周剩余 98% | 待确认 1`（仅排版示例）。多个线程按“待处理优先”聚合；点击面板显示项目、状态、事件时间及来源。完成提示去重并可清除，等待提示持续到确认解决。首版不直接批准工具执行，只提醒并引导回 Codex；具体会话跳转能力待验证。

实现边界建议：独立的事件接收模块、按 thread/turn 关联的状态机、通知呈现模块。接收仅需事件类型、线程/轮次标识、时间与项目标签，不默认保留提示词、工具参数或回复正文。Hook 只上报，不返回允许/拒绝或继续执行指令；失败不能阻塞 Codex。

## 下一阶段验证建议

1. 小范围验证现有 Windows 桌面任务是否触发 Hooks；检查安装信任与卸载方式。
2. 分别验证正常完成、权限审批、用户问答、中断、终态失败、可恢复命令失败。
3. 验证多个线程和子任务去重，以及重启后不重放旧通知。
4. 明确达标后再接入任务栏 UI；若某状态无法可靠识别，明确降级为未知或暂不支持。

不能在当前“never”审批模式下通过扩大权限人为制造审批事件；此类测试需在用户明确选择的独立测试环境进行。本轮未修改审批配置。

## 官方来源（均于 2026-09-23 查阅）

- [Hooks](https://learn.chatgpt.com/docs/hooks)：生命周期事件、PermissionRequest、Stop/Interrupt 语义、信任要求与会话格式非稳定边界。
- [App Server](https://learn.chatgpt.com/docs/app-server)：thread/status/changed、turn/completed，以及连接与订阅事件流。
- [高级配置](https://learn.chatgpt.com/docs/config-file/config-advanced)：notify 与 TUI 通知不同，旧 notify 仅列完成事件。
- [配置参考](https://learn.chatgpt.com/docs/config-file/config-reference)：Hooks 与 Windows 命令配置。
- [Windows 通知监听](https://learn.microsoft.com/en-us/windows/apps/develop/notifications/app-notifications/notification-listener)：通知读取能力、应用清单和用户授权要求。
