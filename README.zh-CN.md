# CodexPurse

**在 Windows 11 任务栏查看 Codex 剩余额度、重置时间和任务状态。**

**简体中文** · [English](README.md) · [开始使用](#开始使用) · [开源与鸣谢](#开源与鸣谢)

把任务交给 Codex 后，你可以切回编辑器继续写代码。任务栏里的小胶囊会轮流显示剩余额度和最新一轮的任务状态。看到「本轮完成」，双击胶囊就能回到 Codex 查看结果。

![CodexPurse 深浅色演示。左侧胶囊显示 5 小时额度剩余 72%，右侧提示本轮完成。展开面板还能看到周额度和重置时间。](.github/codexpurse-preview.png)

*深色与浅色界面预览。图中的额度、重置时间和任务均为模拟数据。*

## 日常使用

| 想做什么 | 怎么操作 |
| --- | --- |
| 看两个周期的额度 | 单击胶囊，查看 5 小时和每周的剩余比例、重置时间和最新任务。时间按本地时区显示。 |
| 回到 Codex | 双击胶囊，或点击面板里的「返回 Codex」，唤起已运行的桌面应用。 |
| 调整位置和外观 | 在主屏任务栏的空白处横向拖动胶囊。右键可切换深色或浅色主题、跟随系统或减少动画。 |
| 任务栏拥挤时查看额度 | 单击系统托盘图标打开详情。右键可立即刷新额度或退出。 |

额度通常每分钟刷新一次。账号只提供周额度时，胶囊会显示本周剩余比例。详情用「未提供」标记缺失的额度，用「上次」标记过期的读数。

Pro 账号优先显示周额度。面板中的「没有限制」是临时文案，实际额度以 Codex 为准。

## 开始使用

CodexPurse 目前处于内测阶段，面向 **Windows 11 x64**，使用主屏横向任务栏。如果你已有内测便携包，请先核对随包提供的 SHA-256 校验值，再解压到新目录，运行 `codex-usage.exe`。内测包采用手动更新，请勿使用上游的安装脚本、WinGet 清单或更新程序。

### 从源码运行

[`demo` 分支](https://github.com/Mooa-sys/CodexPurse/tree/demo)保留早期界面演示。要体验上图界面并查看真实额度，请使用 [`dev` 分支](https://github.com/Mooa-sys/CodexPurse/tree/dev)。准备好 Git、Rust 稳定版（MSVC 工具链）、Visual Studio C++ 构建工具和 Windows SDK 后，在 PowerShell 中运行以下命令。

```powershell
git clone --branch dev https://github.com/Mooa-sys/CodexPurse.git
Set-Location CodexPurse
cargo build --release --locked
```

**离线预览**无需登录。运行后会直接打开演示面板。

```powershell
.\target\release\codex-usage.exe --demo --open-panel
```

要**查看自己的额度**，先登录 Codex 桌面应用。以下命令会退出演示并启动真实监测。此时在 Codex 发起新任务，就能试用状态提醒。

```powershell
.\target\release\codex-usage.exe --demo --exit
.\target\release\codex-usage.exe
```

## 数据与隐私

- **额度查询**使用本机 Codex 的 `auth.json` 登录信息，向 ChatGPT 查询用量。组件不会修改凭据。该接口未公开，服务变更可能影响查询。
- **任务状态仍属实验功能**。组件以只读方式查看本机 Codex 桌面会话记录，仅展示启动后观察到的最新一轮。收到明确的开始或完成事件才会提示。缺少信号时，仍可独立查看额度。
- **操作留在 Codex 中**。组件不会上传会话内容、代你执行任务或批准请求。「返回 Codex」只唤起窗口，具体会话由你选择。

## 开源与鸣谢

CodexPurse 基于 [upstream-ray/codex-usage-monitor](https://github.com/upstream-ray/codex-usage-monitor)（Codex Usage）开发。感谢 **Ray** 和上游贡献者提供的 Windows 任务栏组件与 Codex 额度查询实现。

也感谢 **Craig Constable** 和 [CodeZeno/Claude-Code-Usage-Monitor](https://github.com/CodeZeno/Claude-Code-Usage-Monitor) 的贡献者创建原始项目。

本项目沿用 [MIT 许可证](LICENSE)，保留原始版权声明 © 2025 Craig Constable。CodexPurse 独立维护，与 OpenAI 及上游项目无隶属或背书关系。
