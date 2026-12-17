# 智量 IntelliQ v1.0.1

智量把 Codex 的剩余额度、重置时间和任务状态放进 Windows 11 任务栏。本次更新改善了展开和收起时的流畅度，调整了不同套餐的额度显示。

**[下载 Windows x64 便携版 ZIP](https://github.com/Mooa-sys/IntelliQ/releases/download/v1.0.1/IntelliQ-v1.0.1-windows-x64.zip)** · [单文件 EXE](https://github.com/Mooa-sys/IntelliQ/releases/download/v1.0.1/IntelliQ.exe) · [SHA-256 校验值](https://github.com/Mooa-sys/IntelliQ/releases/download/v1.0.1/SHA256SUMS.txt)

## 本次更新

- **展开和收起更顺滑。** 面板跟随 Windows 桌面合成节奏刷新。中途松手或再次展开时，动画从当前位置继续。
- **按套餐显示额度。** Pro 系列及以上仅显示周额度。识别到 Free、Go、Plus 或已知的 Plus 变体时，才显示 5 小时额度。套餐未知时仅显示周额度，缺失的数值不补算。实际使用限制以 Codex 为准。
- **修复过期提示。** 隐藏的 5 小时额度不再影响周额度的有效期，也不会出现在历史用量或额度用尽提醒中。
- **新增[三段交互演示](https://github.com/Mooa-sys/IntelliQ/blob/v1.0.1/README.md)。** 按住胶囊预览，向上拖到 Q 里的 i 立正再松手，面板就会保持展开。

## 安装与更新

1. 下载 ZIP 或 EXE 以及 `SHA256SUMS.txt`。在下载目录运行 `Get-FileHash .\IntelliQ-v1.0.1-windows-x64.zip -Algorithm SHA256`，若下载了单文件，请替换为 `.\IntelliQ.exe`。核对同名文件的哈希值，一致后再继续。
2. 从托盘退出旧版。将 ZIP 完整解压到新目录，双击 `IntelliQ.exe`。独立程序校验后可直接启动。本版未做代码签名，Windows 可能提示发布者未知。
3. 如需离线体验，在程序目录运行 `.\IntelliQ.exe --demo --open-panel`。体验结束后，运行 `.\IntelliQ.exe --demo --exit` 退出演示。

如果此前下载了 v1.0.0 Build 2，请改用本次正式发布的 v1.0.1。个人设置与程序文件分开保存。

正式模式使用本机 Codex 的登录凭据查询用量，只读观察本机会话记录。任务提醒仍在实验阶段，部分提问、授权或取消事件可能无法识别。智量不会代为回答或批准请求。

[使用指南](https://github.com/Mooa-sys/IntelliQ/blob/v1.0.1/README.zh-CN.md) · [安装与排查](https://github.com/Mooa-sys/IntelliQ/blob/v1.0.1/docs/installation.md) · [许可与致谢](https://github.com/Mooa-sys/IntelliQ/blob/v1.0.1/docs/NOTICES.md)
