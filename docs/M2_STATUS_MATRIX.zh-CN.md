# M2：Windows 桌面任务状态验证

验证日期：2026-09-24；本轮仅添加验证工具、样例与记录，未改 Rust、界面、现有 Codex 配置或审批策略。

## 结论与接入建议

推荐下一步采用**可关闭的只读 session 增量适配器进行实验验证**，按 thread/turn 关联明确开始与完成记录。当前证据证明桌面确实写入这些事件，并可读取实时追加；尚未完成“观察器先启动，再实时捕获同一轮开始至完成”的端到端验收。不能据此发布完整任务监控。正式内测暂按仅额度范围准备，任务功能维持未知/不可用；是否裁剪范围仍待用户确认（D7）。

待授权、待回答、整轮失败、已中断均**暂不支持**。不使用进程存在、静默时长、工具退出码、Stop Hook 推断这些状态。M2 验证交付完成不等于八种桌面状态均已接通，M3 正式状态适配器仍未实现。

若以后存在可明确连接现有桌面实例的受支持 App Server 入口，应重新验证后优先采用结构化协议。不要启动另一个 Server 来冒充旁听桌面。Hooks 保留为候选，未通过桌面触发及等待解除验证前不安装到日常环境。

## 环境与证据边界

- Windows 安装包：`OpenAI.Codex 26.917.8451.0`；桌面随附 CLI 当前版本 `0.155.0-alpha.16.3`，`hooks stable true`。
- 当前 JSONL 的创建元数据版本是 `0.155.0-alpha.9`，不能将其当成当前运行版本。`originator=Codex Desktop`，当前文件会话 ID 与运行环境的 thread ID 相符；原始 ID 不进入交付物。
- 只读抽取四个桌面历史会话，共 354 条允许记录：26 个开始、25 个完成、303 个 item 完成。历史扫描不触发通知；四个历史文件不等于已验证同时运行四个任务。
- 两次独立观察器均从 EOF 开始，各捕获一条当前桌面真实追加记录，无历史重放。捕获的是 item 完成，不是新一轮开始/终态。
- 实际记录见 [脱敏证据](../tests/evidence/m2-desktop-20260924.json)；固定构造输入另存 [合成样例](../tests/fixtures/status-probe-synthetic.json)，不得互换证据等级。
- 原始 JSONL/Hook/RPC 只在进程内解析，输出采用字段白名单：来源、类型、UTC 时间、HMAC 后的 thread/turn/item/request、枚举状态、命令是否失败。没有保存凭据、提示词、命令、输出或回复正文。随机别名密钥仅在本地隔离目录，不提交；跨批次只有同一密钥才可关联。

## 三种来源比较

| 来源 | 官方契约与本机检查 | 本轮实际结果 | 限制与决定 |
| --- | --- | --- | --- |
| Hooks | 当前 CLI 有开关；需用户审核信任；PermissionRequest 可能立即被其他机制解决，Stop 可继续执行，异步事件可能乱序 | 创建隔离 hooks 配置和只上报采集器；没有安装到日常配置，没有实际桌面 Hook 调用证据 | 采集器单元测试不证明桌面接入；无可靠等待解除链，暂不使用 |
| 受支持 App Server 连接 | 随附 CLI help 提供 stdio、listen、proxy、daemon；协议需初始化和相应会话订阅 | 现有默认 daemon 控制入口只读 `daemon version` 返回连接错误 10050；未启动/重启日常 daemon。独立无认证 Server 握手成功，loaded=0，account=null，未启动任务 | 仅证明隔离协议可用和本机默认入口不可达，不证明所有连接方式不可行；没有既有桌面事件订阅证据 |
| 本地 session JSONL | 桌面原生写入，读取不接管任务 | 当前 thread 来源匹配、真实历史开始/完成链、两次实时追加；四会话解析无错误 | 非稳定接口，无心跳，可能延迟/缺失；仅推荐实验性增量验证，不能宣称完整正式支持 |

官方依据于本日重核：[Hooks](https://learn.chatgpt.com/docs/hooks) 说明信任、事件与 transcript 非稳定边界；[App Server](https://learn.chatgpt.com/docs/app-server) 定义 `turn/completed` 的 completed/failed/interrupted、审批/问答请求与 `serverRequest/resolved`。后者表示请求被解决或清除，不必然代表用户作答；`item/completed` 不是整轮终态。接口定义不是桌面接入实测证据。

## 逐状态支持矩阵

以下 T 为脱敏 thread `thread-1e0f79954b060882791e`；A=`turn-dd9b713a2311f5ef1d54`（M1），B=`turn-44334e73c84bf1076632`（启动查看），C=`turn-bc85b1a9c2b9d58fcb03`（本轮 M2）。时间统一 UTC。无标识表示未取得真实事件，不以伪造 ID 补齐。

| 状态 | 来源 / 实际触发方式 | thread / turn | 开始与解除依据 | 实测结果 / 限制 | 当前支持与降级 |
| --- | --- | --- | --- | --- | --- |
| 执行中 | session；用户在桌面发起 M1、启动查看及本轮验证 | T/A、T/B、T/C | `task_started` → 同轮明确终态；等待事件缺失时不能细分 | A 05:04:18.585 开始；C 05:52:41.433 开始，观察期间有真实追加；开始是历史读取，未实测实时完整链 | 仅“已观察到开始”的候选证据；不能声称正在持续计算。正式不启用；重启读到旧开始显示未知 |
| 待授权 | Hooks PermissionRequest / RPC 审批请求；本环境 never，不制造审批 | 未取得 | 必须请求 ID 关联解决/清除事件及回到 active/terminal 的依据 | 未实测；Hook 事件本身不能证明等待持续 | 暂不支持，不锁定为待授权；未知 |
| 待回答 | RPC `item/tool/requestUserInput`；未接上既有桌面传输 | 未取得 | request ID → `serverRequest/resolved`，再结合轮状态；清除不能当作已回答 | 未实测；本地日志未建立可靠问答开始/解除对 | 暂不支持；未知 |
| 本轮完成 | session；实际 M1 工作及启动查看正常结束 | T/A、T/B | `task_started` → 同 turn `task_complete` | A 05:23:56.810 完成；B 05:47:56.892 完成，历史证据明确；实时终态通知未验收 | 仅历史完成记录已验证；实验适配必须实时匹配完整链，正式暂不启用 |
| 执行失败 | 应使用整轮终态失败；没有实际制造模型/服务终止失败 | 未取得失败 turn；反例 T/A | RPC `turn/completed.status=failed`（须真实连接）；工具失败不解除轮次 | A 05:09:01.912、05:10:09.160 命令失败后正常完成；当前 daemon 探测失败也不是本轮失败 | 整轮失败暂不支持；工具失败不改变轮结果，缺少终态为未知 |
| 已中断 | 用户停止；本轮未中断正在交付的任务 | 未取得 | 候选 `turn_aborted` / RPC interrupted；必须同轮确认，不能用进程退出替代 | 解析分支及合成回放存在，但没有真实桌面停止证据 | 暂不支持；未知 |
| 状态未知 | 本地 reducer：缺标识、缺开始、乱序、损坏、旧未结束轮次 | 合成别名；实际历史开放轮 C 不算实时运行 | 进入未知后同轮不靠晚到终态恢复；新轮明确开始可重新建状态 | 自动测试通过；当前历史开放轮保守降级。不是桌面发出的“unknown”事件 | 验证工具支持保守降级；未来 UI 表达未实现 |
| 事件源失联 | 本地文件读取失败/替换/截断；不关闭日常桌面制造故障 | 合成临时文件，无真实 thread | I/O 错误/代次变化 → unknown；重新建 EOF 基线，需新开始恢复 | 缺失/替换/截断测试通过；真实桌面退出/崩溃待测。文件仍可读且沉默无法检测源进程失联 | 仅本地可证实的读取故障可报告；静默为健康未知，超时绝不算成功 |

## 关联、重启与异常验证

| 场景 | 方法和实际结果 | 未验证边界 |
| --- | --- | --- |
| 重复 | 自动测试：同事件历史/实时身份一致；重复终态只通知一次 | 桌面天然重复投递未观察到 |
| 乱序/冲突 | 自动测试：逆序或相互冲突终态污染该轮，保持未知，不用随后终态补成成功 | 不声称源提供全局顺序；异步 Hook 未接入 |
| 多会话 | 四个真实历史会话解析；合成同 turn ID、不同 thread 分离 | 同时运行、等待竞争、子任务父子关联未实测 |
| 重启旧事件 | 两次真实观察器从 EOF 读；自动测试新游标不重放，旧开放轮不算当前运行 | 未重启 Codex 桌面；观察器重启和桌面重启是两件事 |
| 半行/损坏/截断/替换 | 临时文件自动测试：等待半行写完；基线已有半行跳过；损坏失效、截断/替换切代次 | 同 inode 截断后迅速增长至原长度可能漏检，原型不承诺无丢失 |
| 命令失败 | 真实 A 轮两个非零命令后 task_complete；自动测试保持运行候选 | 不将任何工具 error 对应到整轮失败 |
| 无事件/超时 | 观察结束只报告 readable_no_heartbeat，不生成成功/失败；没有进程扫描判状态 | 无心跳时不能区分安静、等待、服务断开 |

## 工具与复现

Python 3.13.9，仅标准库。工具 [scripts/status_probe.py](../scripts/status_probe.py) 是验证原型，不常驻、不注册启动项、不连接业务 UI。输出文件独占创建，重跑换名称；随机 key 和隔离运行目录保留在未提交的 artifacts 中。

```powershell
python -B -m unittest discover -s tests -p test_status_probe.py -v
python -B scripts/status_probe.py prepare --directory artifacts/m2-new-run
# 在当前 Codex 任务环境中运行；只读日常 sessions，写入隔离输出
python -B scripts/status_probe.py sample --sessions "$env:USERPROFILE\.codex\sessions" --key-file artifacts/m2-new-run/key.bin --current --output artifacts/m2-new-run/history.json
python -B scripts/status_probe.py watch --sessions "$env:USERPROFILE\.codex\sessions" --key-file artifacts/m2-new-run/key.bin --seconds 30 --output artifacts/m2-new-run/live.json
# --codex 指向经 codex --version 确认的桌面随附 CLI 绝对路径
python -B scripts/status_probe.py app-server --directory artifacts/m2-new-run --codex '<已确认的 codex.exe 路径>' --output artifacts/m2-new-run/rpc.json
```

`sample` 不带 `--current` 可用 `--limit 4` 检查最近四个文件；`watch` 要求运行环境有当前 thread ID 且唯一匹配桌面文件，普通终端不满足时安全失败，不能猜选会话。工具没有全桌面自动发现/实时通知能力。`app-server` 只请求 initialize、thread/loaded/list、account/read(refreshToken=false)，隔离 home 不含认证，未创建 thread/turn；退出时只停止自己创建的子进程。

隔离配置新增 `cli_auth_credentials_store="file"`、关闭 analytics、启用 hooks，以及七个只上报的 async hooks；没有 approval/sandbox 设置，没有复制凭据，没有写入 Hook 信任。采集器返回中性 `{}`，不批准或拒绝请求；异步 1 秒预算可能丢事件，不能当可靠消息队列。测试退出后停用这些命令即可；没有需要恢复的日常配置。若将来需要安装到现有配置，必须另行展示精确合并差异、原文件备份及原样恢复方案，再说明并获得对应授权；本轮未进行该操作。

## 尚待人工验证的步骤

1. 使用独立 Windows 测试用户或测试机、空白工作目录，确认桌面确实使用该隔离配置；不要假设设置 CODEX_HOME 后第二个桌面实例就会采用它。先记录安装包/CLI 版本。只通过产品支持的登录与 Hooks 审核流程建立信任，不复制日常凭据，不写信任哈希绕过审核。
2. 在观察器已运行的同一测试会话中发起普通任务，记录开始、完成的脱敏 thread/turn 与时间，并与桌面忙碌/结束目视对照。当前 watch 需在对应任务运行环境启动；验证“后续新轮”时延长观察时长，前轮结束后手动发起下一轮。需要保证观察器存活，先检查无历史重放，再测端到端开始/结束及写盘延迟。
3. 审批仅在测试者自行选择、原本需要审批的独立环境中自然触发；分别允许、拒绝、取消/停止，捕获 request ID 的创建与解除，观察随后活动/终态。不改变本次任务的 never 策略。若无法取得解除事件，继续标为不支持。
4. 在支持结构化问答的测试模式发起一个需选择的任务，分别回答、取消、开始新轮清除问题。核对请求解除与轮状态，不能把提问正文、回答内容存入样例；普通自然语言问句不自动算待回答。
5. 长任务由测试者点击停止，验证同 turn 的明确中断。整轮失败需在独立测试环境制造可恢复网络/服务异常并观察确实终止；重试中的网络错误、单命令非零都不算失败。未获得终态就记未知。
6. 两任务同时运行，一个等待另一个完成；验证无串线。退出并重启测试桌面，检查旧终态不重新提醒、未结束旧轮不延续运行；停止事件源但保留日志，验证无心跳时仍只报告未知。仅在临时副本注入乱序/重复/损坏，不改真实 sessions。

每次只记录版本、触发动作类别、时间、别名标识、开始/解除事件与目视结果，不收截图中的对话正文。真实验证完成后才更新支持等级。

## 本轮自查

- 18 项 Python 契约/隐私/文件游标测试通过；合成测试与桌面证据分开保存。
- `cargo test --release --locked`：64 通过、0 失败、1 项真实网络测试按默认忽略；测试二进制构建成功。Rust 业务代码未改，本轮没有重建或替换正在运行的 GUI 主程序，也没有重跑 M1 联网诊断。
- 当前 Codex 配置只读，未改权限/Hook 信任；没有新建桌面任务或模拟模型回复。
- 源文件与既有 artifacts 保留；仅本轮工具、脱敏样例和相关文档进入提交。
