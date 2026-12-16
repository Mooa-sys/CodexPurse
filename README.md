# <img src=".github/intelliq-mark.svg" width="32" height="32" alt=""> 智量 IntelliQ

**在 Windows 11 任务栏查看 Codex 剩余额度和任务状态。**

把重构交给 Codex，切回编辑器写测试。按住任务栏上的小胶囊，看一眼额度什么时候重置，松手继续写。看到「待确认」时，双击就能回到 Codex 处理。

[下载 v1.0.0 便携版](https://github.com/Mooa-sys/CodexPurse/releases/download/v1.0.0/IntelliQ-v1.0.0-windows-x64.zip) · [发布说明](https://github.com/Mooa-sys/CodexPurse/releases/tag/v1.0.0) · [使用指南](README.zh-CN.md) · [English](README.en.md)

![智量的深浅两种外观。深色面板显示 5 小时剩余 72% 和工作中，浅色面板显示周剩余 40% 和待确认。](.github/intelliq.png)

*图中为模拟数据。橙色圆环表示 5 小时额度，紫色圆环表示周额度。百分比均为剩余比例。*

## 从任务栏开始

智量是用 Rust 和 Win32 编写的原生 Windows 应用，适用于 **Windows 11 x64** 的主屏任务栏。v1.0.0 未做代码签名，Windows 可能会提示发布者未知。

1. 下载 [ZIP 压缩包](https://github.com/Mooa-sys/CodexPurse/releases/download/v1.0.0/IntelliQ-v1.0.0-windows-x64.zip) 和 [SHA256SUMS.txt](https://github.com/Mooa-sys/CodexPurse/releases/download/v1.0.0/SHA256SUMS.txt)。也可以单独下载 [IntelliQ.exe](https://github.com/Mooa-sys/CodexPurse/releases/download/v1.0.0/IntelliQ.exe)。
2. 在下载目录打开 PowerShell，运行 `Get-FileHash -Algorithm SHA256 .\IntelliQ-v1.0.0-windows-x64.zip`。如果下载的是单文件，请替换为 `.\IntelliQ.exe`。将结果与校验文件中**同名文件**的哈希值核对，一致后再继续。
3. 使用 ZIP 时先完整解压。在 Codex 桌面端用 ChatGPT 账户登录，然后双击 `IntelliQ.exe`。主屏任务栏空位不足时，可以从系统托盘打开智量。

想先体验交互？在程序目录运行 `.\IntelliQ.exe --demo --open-panel`。演示模式离线运行，使用模拟数据，界面没有水印。运行 `.\IntelliQ.exe --demo --exit` 退出演示，再正常打开程序即可查看自己的额度。

## 一瞥与展开

| 操作 | 效果 |
| --- | --- |
| 按住收起的胶囊 | 临时预览，松开收起，保留完成或失败提醒 |
| 按住后向上拖 | 看到 Q 里的 i 立正时松手，面板保持展开 |
| 单击胶囊 | 展开或收起面板。展开后，本轮完成或失败提醒标为已读 |
| 滚动鼠标滚轮 | 两项都有当前数值时，向上滚看 5 小时额度，向下滚看周额度。也可点击圆环下方的另一项额度切换 |
| 双击胶囊或点击「返回 Codex」 | 尝试将已打开的 Codex 窗口带到前台，由你选择会话、回答问题 |
| 左右拖动胶囊 | 调整它在主屏任务栏空白区域的位置 |
| 右键点击胶囊 | 打开偏好设置，切换外观或减少动画 |
| 右键点击托盘图标 | 打开偏好设置、手动刷新额度或退出程序 |

外观可以跟随系统，也可以固定为深色或浅色。

## 如何读懂面板

**额度**分为 5 小时额度和周额度，面板按本地时间显示下一次重置时间。某项额度耗尽时，胶囊优先显示这一项。服务没有返回的数值会标为未提供，过期数据只在详情中标为「上次」。退出登录后，智量不再显示之前的账户额度。

> 当最新有效响应明确返回 `plan_type=pro` 时，智量优先显示周额度，并在 5 小时位置显示「尊贵的Pro没有限制」。这是 v1.0.0 的临时文案。实际额度和限制以 Codex 为准。

**任务提醒仍在实验阶段。** 智量只关注启动后观察到的最新一轮任务。识别到明确事件时，会显示「工作中」「待确认」「本轮完成」或「执行失败」。其中「待确认」表示 Codex 提出了需要你回答的问题。部分授权、取消和中断事件无法识别。「暂无任务信号」只表示缺少可靠信息，仍可单独查看额度。

## 数据与隐私

- 正式模式从本机 Codex 的 `auth.json` 读取登录凭据，向 ChatGPT 查询用量。智量不会改写凭据。用量接口未公开，服务端变更可能影响查询。
- 任务状态来自本机 Codex 会话记录。智量只读访问这些记录，不上传对话、不执行任务，也不会自动批准请求。分享面板截图时请留意会话标题。
- 偏好设置默认保存在 `%LOCALAPPDATA%\IntelliQ\`。正式与演示模式分别使用 `settings-v1.json` 和 `demo-v1.json`。

## 更新与排查

从 [GitHub Releases](https://github.com/Mooa-sys/CodexPurse/releases) 手动下载并校验新版，退出旧版后解压到新目录运行。请勿使用上游项目的安装脚本或 WinGet 包。

[安装与故障排查指南](https://github.com/Mooa-sys/CodexPurse/blob/v1.0.0/docs/installation.md) 包含自动校验命令、仅托盘模式、诊断日志位置和移除方法。

## 从源码构建

请检出 **`v1.0.0` 标签**复现发布版，或使用 **`dev` 分支**跟进开发。`demo` 分支保留历史原型。仓库名仍为 `CodexPurse`。

在 Windows x64 上准备 Git、稳定版 Rust（MSVC 工具链）、Visual Studio C++ 生成工具和 Windows SDK，然后在 PowerShell 中运行以下命令。最后一步会打开离线演示。

```powershell
git clone --branch v1.0.0 --depth 1 https://github.com/Mooa-sys/CodexPurse.git IntelliQ
Set-Location .\IntelliQ
cargo test --release --locked
cargo build --release --locked
.\target\release\IntelliQ.exe --demo --open-panel
```

## 致谢与许可

智量基于 [Codex Usage](https://github.com/upstream-ray/codex-usage-monitor) 开发。感谢 Ray 和上游贡献者为 Windows 任务栏组件与 Codex 额度查询打下基础，也感谢 Craig Constable 和 [Claude Code Usage Monitor](https://github.com/CodeZeno/Claude-Code-Usage-Monitor) 的贡献者。

本项目沿用 [MIT 许可证](LICENSE)，保留原始版权声明 © 2025 Craig Constable。智量独立维护，与 OpenAI 及上游项目无隶属关系。
