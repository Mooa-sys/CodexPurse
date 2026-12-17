# 智量 IntelliQ v1.0.0 Build 2 安装与故障排查

[产品介绍](../README.md) · [便携版使用指南](../README.zh-CN.md) · [v1.0.0 发布页](https://github.com/Mooa-sys/CodexPurse/releases/tag/v1.0.0)

智量面向 **Windows 11 x64**，通过 ZIP 压缩包或独立可执行文件分发。查看个人额度需要在 Codex 桌面端用 ChatGPT 账户登录。离线体验可直接使用演示模式。v1.0.0 未做代码签名，Windows 可能会提示发布者未知。

## 下载并校验

从发布页下载 `IntelliQ-v1.0.0-build2-windows-x64.zip` 和 `SHA256SUMS-build2.txt`，保留原文件名。在下载目录打开 PowerShell，复制整个代码块运行。若下载的是独立程序，把第一行的文件名换成 `IntelliQ-v1.0.0-build2.exe`。

```powershell
$file = 'IntelliQ-v1.0.0-build2-windows-x64.zip'
$hash = (Get-FileHash -LiteralPath $file -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant()
$checksums = Get-Content -LiteralPath .\SHA256SUMS-build2.txt -ErrorAction Stop
if ($checksums -notcontains "$hash  $file") {
    throw "SHA-256 校验失败，请勿运行 $file"
} else {
    Write-Output "$file 校验通过"
}
```

遇到错误或哈希不一致时，请停止操作，确认两个文件来自同一版本并重新下载。

校验通过后将 ZIP 完整解压到新文件夹，双击 `IntelliQ.exe` 启动。使用独立程序时，请在校验后将文件重命名为 `IntelliQ.exe`，以便使用下文的命令。无需运行安装脚本。

## 启动与退出

在程序所在目录打开 PowerShell。正式实例和演示实例各自独立。更改启动选项前，先退出对应实例。

| 命令 | 用途 |
| --- | --- |
| `.\IntelliQ.exe` | 启动正式模式，查询个人额度并只读观察本机任务事件 |
| `.\IntelliQ.exe --tray-only` | 只使用系统托盘入口 |
| `.\IntelliQ.exe --diagnose` | 以正式模式启动并记录本地诊断日志，会查询真实额度 |
| `.\IntelliQ.exe --exit` | 退出正式实例 |
| `.\IntelliQ.exe --demo --open-panel` | 离线预览界面，使用模拟数据 |
| `.\IntelliQ.exe --demo --scene question --open-panel` | 预览「待确认」状态 |
| `.\IntelliQ.exe --demo --exit` | 退出演示实例 |

演示模式没有水印。体验完毕后，请退出演示再核对自己的额度。需要预览其他场景时，可将 `question` 换为 `weekly`、`pro`、`loading` 或 `long-title`。

## 常见问题

### 在任务栏找不到胶囊

智量仅在主屏任务栏显示胶囊。任务栏自动隐藏、空位不足或无法确认可用区域时，请检查系统托盘及其隐藏图标。左键点击智量图标打开面板，右键点击可进入设置、刷新额度或退出。若使用了 `--tray-only`，退出后不带该参数重新启动。

### 一直显示「未登录」或「额度离线」

1. 在 Codex 桌面端确认已使用 ChatGPT 账户登录，再从智量托盘菜单手动刷新。
2. 智量默认从 `%USERPROFILE%\.codex\` 读取 `auth.json`。如果设置了 `CODEX_HOME`，请确认智量和 Codex 使用相同的目录。请勿上传或粘贴凭据文件。
3. 确认当前网络可以访问 ChatGPT。智量支持代理环境变量和 Windows 当前用户的手动代理设置，暂不解析 PAC 脚本或 WPAD 自动发现。用量接口未公开，服务端变更也可能导致查询失败。

### 额度正常，任务却没有更新

任务提醒只观察本机 `sessions\` 目录中的新事件，并从 `session_index.jsonl` 读取会话标题。启动前的历史结果不会重放。只在识别到明确的整轮失败时显示「执行失败」，单条命令出错并不一定导致整轮失败。部分权限请求、取消或中断无法识别。请回 Codex 查看任务详情和处理提问。

### 怎样提供诊断信息

退出后带 `--diagnose` 启动，复现问题再退出。只想记录演示模式时，使用 `.\IntelliQ.exe --demo --diagnose --open-panel`。在资源管理器地址栏输入 `%LOCALAPPDATA%\IntelliQ\` 即可打开默认数据目录。

| 文件 | 正式模式 | 演示模式 |
| --- | --- | --- |
| 偏好设置 | `settings-v1.json` | `demo-v1.json` |
| 诊断日志 | `diagnostic.log` | `demo-diagnostic.log` |

反馈时附上版本、Windows 版本、屏幕缩放比例、任务栏设置和复现步骤即可。请先检查日志与截图，只分享必要的脱敏片段。请勿提供登录凭据或原始会话文件。

## 更新与移除

- **更新**时从 [GitHub Releases](https://github.com/Mooa-sys/CodexPurse/releases) 手动下载并校验新版。退出旧实例，将新版解压到新目录后运行。设置与程序文件分开保存。
- **移除**时退出正式和演示实例，删除智量的解压目录或独立程序。若也想移除偏好和日志，可另行清理智量数据目录。请保留 Codex 的 `.codex` 或 `CODEX_HOME` 目录。
- 上游项目的安装器、卸载脚本和 WinGet 包均不适用于智量。
