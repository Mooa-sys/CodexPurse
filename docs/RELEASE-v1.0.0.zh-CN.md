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
