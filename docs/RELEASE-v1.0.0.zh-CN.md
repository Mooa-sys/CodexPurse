# 智量 IntelliQ v1.0.0 · Build 2

在 Windows 11 任务栏查看 Codex 剩余额度、重置时间和任务状态。**本次更新请下载文件名中带 `build2` 的版本。**

**[下载 Windows x64 便携版 ZIP](https://github.com/Mooa-sys/CodexPurse/releases/download/v1.0.0/IntelliQ-v1.0.0-build2-windows-x64.zip)** · [单文件 EXE](https://github.com/Mooa-sys/CodexPurse/releases/download/v1.0.0/IntelliQ-v1.0.0-build2.exe) · [SHA-256 校验值](https://github.com/Mooa-sys/CodexPurse/releases/download/v1.0.0/SHA256SUMS-build2.txt)

## 这次更新

- **展开、收起更顺滑。** 面板跟随桌面合成节奏更新，切换方向时从当前画面继续。按住胶囊看一眼，松开收起。向上拖到 Q 里的 i 立正，松手即可保持展开。
- **按套餐显示额度。** Pro 系列及以上只显示周额度。识别到 Free、Go、Plus 或已知的 Plus 变体时，才显示 5 小时额度。套餐未知时仅显示周额度，缺失的数值不补算。实际使用限制以 Codex 为准。
- **新增[交互演示](https://github.com/Mooa-sys/CodexPurse/blob/v1.0.0-build2/README.md)。** 通过三段动图了解手势、双环切换和任务提醒。

## 下载与更新

1. 下载上方的 ZIP 或 EXE 及 `SHA256SUMS-build2.txt`。在下载目录运行 `Get-FileHash .\IntelliQ-v1.0.0-build2-windows-x64.zip -Algorithm SHA256`。如下载 EXE，请改用对应文件名。确认哈希与校验文件中的同名记录一致。
2. 从托盘退出旧版。将 ZIP 完整解压到新目录，或将校验通过的单文件重命名为 `IntelliQ.exe`。本版未签名，Windows 可能提示发布者未知。
3. 双击 `IntelliQ.exe` 启动。想先体验离线演示，可运行 `.\IntelliQ.exe --demo --open-panel`，体验结束后运行 `.\IntelliQ.exe --demo --exit`。

正式模式使用本机 Codex 登录凭据查询用量，只读观察本机会话记录。任务提醒仍在实验阶段，部分提问、授权和取消事件可能无法识别。智量不会代为回答或批准请求。

[Build 2 源码](https://github.com/Mooa-sys/CodexPurse/tree/v1.0.0-build2) · [安装与排查](https://github.com/Mooa-sys/CodexPurse/blob/v1.0.0-build2/docs/installation.md) · [许可与致谢](https://github.com/Mooa-sys/CodexPurse/blob/v1.0.0-build2/docs/NOTICES.md)

本页保留首版下载。文件名不带 `build2` 的程序和 GitHub 自动生成的 Source code 对应原始 `v1.0.0` 标签。

<details>
<summary>查看 v1.0.0 首版说明（仅适用于初始构建）</summary>

# 智量 IntelliQ v1.0.0

智量的首个独立版本，面向 Windows 11 x64。把 Codex 的剩余额度和任务状态放在主屏任务栏，写代码时不必来回切换窗口。

## 在任务栏试一试

- **按住看，松手收。** 按住胶囊预览额度和任务进度。想让面板保持展开，向上拖到 Q 里的 i 立正再松手。
- **滚轮切换时间范围。** 两项数据可用时，向上滚看 5 小时额度，向下滚看周额度。圆环表示剩余比例，面板里还能看到重置时间。
- **双击返回 Codex。** 看到「待确认」时，双击胶囊回到已打开的 Codex 窗口，选择对应会话继续。

## 下载与启动

推荐下载 `IntelliQ-v1.0.0-windows-x64.zip`，内含便携程序、中文指南和许可声明。也可单独下载 `IntelliQ.exe`。本版未做代码签名，Windows 可能显示未知发布者提示。

在下载目录用 PowerShell 运行 `Get-FileHash .\IntelliQ-v1.0.0-windows-x64.zip -Algorithm SHA256`。若只下载了程序，改用 `.\IntelliQ.exe`。请与 `SHA256SUMS.txt` 中同名文件的值对照，校验一致后再打开。

解压后双击 `IntelliQ.exe`，无需安装。若主屏任务栏空间不足，可从系统托盘打开面板。想先看示例，在解压目录运行 `.\IntelliQ.exe --demo --open-panel`。演示使用模拟数据，运行 `.\IntelliQ.exe --demo --exit` 即可退出。

后续版本采用手动更新。退出旧版，下载并校验新版，解压到新目录后启动。

## 使用前请了解

- 正式模式读取本机 Codex 登录凭据，通过 ChatGPT 的非公开接口查询用量。接口可能发生变化。Pro 的「尊贵的Pro没有限制」为临时显示文案，不代表无限权益。实际可用额度以 Codex 为准。
- 任务提醒仍属实验功能。智量只读观察本机 Codex 会话记录，可能显示会话标题。部分提问、授权或取消事件可能无法识别，智量不会替你回答或批准请求。

智量基于 [Ray 的 Codex Usage](https://github.com/upstream-ray/codex-usage-monitor) 和 [Craig Constable 的 Claude Code Usage Monitor](https://github.com/CodeZeno/Claude-Code-Usage-Monitor) 开发，沿用 [MIT 许可](https://github.com/Mooa-sys/CodexPurse/blob/v1.0.0/LICENSE)。感谢原作者和贡献者。智量独立维护，与 OpenAI 无隶属关系。

[中文指南](https://github.com/Mooa-sys/CodexPurse/blob/v1.0.0/README.zh-CN.md) · [许可与致谢](https://github.com/Mooa-sys/CodexPurse/blob/v1.0.0/docs/NOTICES.md)

</details>
