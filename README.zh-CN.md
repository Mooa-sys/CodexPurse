# 智量 IntelliQ v1.0.0 Build 2 · 便携版使用指南

智量把 Codex 的剩余额度和任务状态放进 Windows 11 主屏任务栏。按住胶囊看重置时间，松手收起。想让面板保持展开，就向上拖到标志里的 **i** 立正再松手。看到「待确认」时，双击胶囊回到已打开的 Codex 窗口，选择会话作答。

[产品介绍与交互演示](https://github.com/Mooa-sys/CodexPurse/blob/dev/README.md) · [下载与校验文件](https://github.com/Mooa-sys/CodexPurse/releases/tag/v1.0.0) · [安装与排查](https://github.com/Mooa-sys/CodexPurse/blob/v1.0.0-build2/docs/installation.md)

## 第一次打开

智量适用于 Windows 11 x64。v1.0.0 未做代码签名，Windows 可能会提示发布者未知。

1. 在下载目录打开 PowerShell，用 `Get-FileHash -Algorithm SHA256 .\IntelliQ-v1.0.0-build2-windows-x64.zip` 计算下载包的哈希值，与发布页 `SHA256SUMS-build2.txt` 中同名文件那一行对照。若下载了单文件 `IntelliQ-v1.0.0-build2.exe`，改用该文件名校验。结果不一致时请勿运行。
2. 将压缩包完整解压，或在校验通过后将单独下载的程序重命名为 `IntelliQ.exe`。在 Codex 桌面端用 ChatGPT 账户登录，再双击 `IntelliQ.exe`。无需安装。
3. 在主屏任务栏找智量胶囊。如果没有足够的空白位置，左键点击系统托盘中的智量图标即可打开面板。图标也可能在托盘的隐藏图标菜单中。

想先离线看看效果，可以在解压目录打开 PowerShell，运行 `.\IntelliQ.exe --demo --open-panel`。演示使用模拟数据，界面没有演示水印。运行 `.\IntelliQ.exe --demo --exit` 关闭演示，再双击程序即可查看自己的数据。

## 日常操作

| 想做什么 | 如何操作 |
| --- | --- |
| 查看重置时间 | 单击胶囊展开，再次单击收起 |
| 只看一眼 | 按住收起的胶囊，松开即收起，完成或失败提醒仍保留 |
| 从预览转为展开 | 保持按住，向上拖到 Q 里的 i 立正再松手 |
| 切换额度 | 两项额度都有当前数值时，向上滚看 5 小时额度，向下滚看周额度，也可点击圆环下方的另一项额度 |
| 回到任务 | 双击胶囊或点击「返回 Codex」，再在已打开的 Codex 窗口中选择会话 |
| 移动位置 | 沿主屏任务栏空白区域左右拖动胶囊 |
| 调整外观、手动刷新或退出 | 右键点击托盘图标，在菜单中选择对应操作。也可右键点击胶囊直接进入偏好设置 |

圆环显示**剩余比例**。没有数据的额度不会补成 0% 或 100%。

> **v1.0.0 Build 2 的额度显示规则**
>
> Pro 系列及以上套餐只显示周额度。仅当服务明确返回 Free、Go、Plus 或可识别的 Plus 变体时，智量才显示 5 小时额度。套餐未知时不推断等级，周额度缺失时不补值。实际使用限制以 Codex 为准。

## 数据与隐私

正式模式读取本机的 Codex 登录凭据，向 ChatGPT 查询用量。智量只读观察本机会话记录，可能显示会话标题。它不会上传对话、运行任务或自动批准请求。分享截图或日志前请检查并遮盖私人信息，切勿发送 `auth.json` 或会话原文。

任务提醒仍在实验阶段，只关注启动后观察到的最新一轮。「待确认」表示识别到了提问，请回到 Codex 回答。部分授权请求和取消操作无法识别。没有任务信号时，请在 Codex 中查看实际进度。

## 更新与移除

- 智量采用手动更新。退出旧版，从 [GitHub Releases](https://github.com/Mooa-sys/CodexPurse/releases) 下载并校验新版，解压到新目录后启动。无需运行其他项目的安装或卸载脚本。
- 移除时先退出正式与演示实例，再删除解压目录。个人设置与诊断日志单独保存在 `%LOCALAPPDATA%\IntelliQ\`，可按需保留。请保留 Codex 自己的数据目录。
- 压缩包内的 `LICENSE`、`NOTICES.md` 和 `THIRD-PARTY-LICENSES\` 列出了项目许可和第三方声明。智量是独立维护的开源项目，与 OpenAI 无隶属关系。
