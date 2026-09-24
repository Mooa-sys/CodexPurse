# 开发约定

- 技术栈：Rust 2021、windows 0.58、原生 Win32/GDI、keyframe 1.1.1；HTTP 使用 ureq/native-tls，序列化 serde。沿用现有实现，不擅自换 UI 框架。
- 先检查 `git status --short --branch`。保留用户修改与未跟踪 artifacts；只暂存明确相关路径，不 clean/reset/覆盖现场，不批量提交。开发推送使用 `codexpurse/dev`，`origin` 是上游；不强推。
- 最终设计入口：[正式开发计划](docs/PRODUCTION_PLAN.zh-CN.md)第 2 节 → [Demo 最新修订](docs/DEMO.zh-CN.md)及 `src/demo.rs` / `src/demo_motion.rs`。`design/DESIGN.zh-CN.md`、`.pen` 是历史设计来源，有冲突不恢复旧方案；未决项查计划第 7 节。
- 任务与依赖见 [M0—M5](docs/DEV_TASKS.zh-CN.md)。区分代码已实现、历史文档记录、本轮实测、尚待验证；没有证据不标完成。

## 必要命令

```powershell
# 当前机器若 PATH 未生效，仅设置当前进程环境
$env:CARGO_HOME = 'E:\DevTools\Rust\cargo'
$env:RUSTUP_HOME = 'E:\DevTools\Rust\rustup'
$env:Path = "$env:CARGO_HOME\bin;$env:Path"
cargo fmt --check
cargo test --release --locked
cargo build --release --locked
git diff --check
git diff --cached --check
.\target\release\codex-usage.exe --demo
```

构建前若 exe 被占用，先正常退出对应实例，不广泛终止进程。无 `--demo` 进入最终原生界面的正式模式，会触发真实额度请求和只读 session 观察，不能当无副作用的 UI 冒烟命令。GUI 脚本会移动鼠标/操作窗口；先核对脚本与当前布局及 DPI，旧固定坐标结果不能代替最终回归。

## 数据与边界

- Demo 仍全是模拟数据，即使界面已移除 Demo 字样。真实模式不得回落模拟值，也不能把缺失窗口显示为 100%/0%。当前模型 used_percent: Option<f64> 表示已用；None 表示缺失/不支持，剩余只在呈现边界转换。
- 未登录不展示旧账户额度；过期/失联旧值只在详情明确标注。任务与额度健康独立，无事件不推断执行中、成功或失败；单条命令失败不等于整轮失败。
- 任务已有限接入只读 session（实验性）：明确开始、完成及未知降级；完整实时链路待人工验收，Hooks/App Server 未接通，不宣称桌面全覆盖。不自动批准、不在面板执行任务、不默认保留提示词/命令/回复正文。
- M1 已移除 `poller.rs` 的 `codex exec .` 认证刷新；不得重新引入隐式任务执行。Codex 后台快照保存来源、成功时间及错误，账号代次变化清空缓存并丢弃旧响应。诊断不输出凭据，不为测试修改用户 Codex 配置或审批策略。
- 保留固定 Demo 提交 `d24816a51bccef111e3777e7c11a617e83d1dbb6`，归档办法见计划第 5 节。未经验证不把 artifacts 中带 final 的旧截图当最终基线。

M1 实现与实测边界见 [验证记录](docs/M1_VALIDATION.zh-CN.md)。联网诊断默认忽略；仅需要只读真实验证时执行 `cargo test --release --locked live_codex_read_only -- --ignored --nocapture`。当前 HTTP 来源为非公开兼容适配，不宣称稳定官方接口。

M2 来源/支持边界见 [状态矩阵](docs/M2_STATUS_MATRIX.zh-CN.md)。验证工具为 Python 标准库：`python -B -m unittest discover -s tests -p test_status_probe.py -v`。合成回放不算桌面接入证据；历史事件不触发新通知；不支持的等待/终态保持未知。

M3 实现/验收见 [整合记录](docs/M3_VALIDATION.zh-CN.md)：`production.rs` 真实视图、`task_events.rs` 只读事件、`demo.rs` 共享呈现。任何展开路径都不新增任务栏图标。`--exit` / `--demo --exit` 分别退出。设置入口不清除未查看的结果提醒。启动后可信的明确完成可独立确认终态，不能因漏掉开始而卡在未知；启动前旧结果仍不重放。

用户指定临时呈现规则（2026-09-24）：最新额度响应明确 `plan_type=pro` 时，五小时行显示“尊贵的Pro没有限制”，常驻额度选周窗口。仅改变呈现，不篡改原始额度或作为官方无限制权益依据；缺失会员字段不得猜 Pro，过期/未登录/换账号不沿用旧文案。
