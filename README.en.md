# <img src=".github/intelliq-mark.svg" width="32" height="32" alt=""> IntelliQ 智量

**See your remaining Codex quota and the latest task status on the Windows 11 taskbar.**

Hand a refactor to Codex and switch back to writing tests. Hold the taskbar widget to check when your quota resets, then release it to get back to work. When Codex has a question, double-click the widget to return to the app.

[Download v1.0.0 for Windows x64](https://github.com/Mooa-sys/CodexPurse/releases/download/v1.0.0/IntelliQ-v1.0.0-windows-x64.zip) · [Release notes](https://github.com/Mooa-sys/CodexPurse/releases/tag/v1.0.0) · [简体中文](README.md)

![The dark panel shows 72% of the five-hour quota remaining while Codex works. The light panel shows 40% of the weekly quota remaining and a question waiting for an answer.](.github/intelliq.png)

*Sample data. The orange ring shows the five-hour allowance and the purple ring shows the weekly allowance. Both show the percentage remaining. The app interface is in Simplified Chinese.*

## First run

IntelliQ is a native Rust and Win32 app for the primary taskbar on **Windows 11 x64**. The v1.0.0 binaries are unsigned, so Windows may show an unknown publisher warning.

1. Download the [portable ZIP](https://github.com/Mooa-sys/CodexPurse/releases/download/v1.0.0/IntelliQ-v1.0.0-windows-x64.zip) or [standalone IntelliQ.exe](https://github.com/Mooa-sys/CodexPurse/releases/download/v1.0.0/IntelliQ.exe) and the [SHA256SUMS.txt](https://github.com/Mooa-sys/CodexPurse/releases/download/v1.0.0/SHA256SUMS.txt) file.
2. Open PowerShell in the download folder and run `Get-FileHash -Algorithm SHA256 .\IntelliQ-v1.0.0-windows-x64.zip`. For the standalone download, use `.\IntelliQ.exe` as the file name. Check that the hash matches the line for that file before proceeding.
3. Extract the ZIP if applicable. Sign in to the Codex desktop app with your ChatGPT account, then double-click `IntelliQ.exe`. If there is too little space on the taskbar, open IntelliQ from the system tray.

To try the interface offline, run `.\IntelliQ.exe --demo --open-panel` from the app folder. Demo mode uses sample data and has no watermark. Run `.\IntelliQ.exe --demo --exit` to close it before starting IntelliQ normally.

## Using the widget

| Action | What happens |
| --- | --- |
| Press and hold the collapsed widget | Peek at the panel. Release to close it and keep completion or failure reminders unread. |
| Drag up while holding | Release when the **i** inside the **Q** stands upright to keep the panel open. |
| Click the widget | Open or close the panel. Opening it marks a completion or failure reminder as read. |
| Scroll up or down | Scroll up for five-hour quota or down for weekly quota when both have current values. You can also click the other quota below the ring. |
| Double-click or select **返回 Codex** | Bring an existing Codex window to the front when available. Choose the conversation there. |
| Drag horizontally | Reposition the widget within the free space on the primary taskbar. |
| Right-click the widget | Open preferences to follow the system theme, choose dark or light mode, or reduce motion. |
| Right-click the tray icon | Open preferences, refresh quota, or quit. |

## Reading the panel

**Quota** resets are shown in local time. An exhausted allowance takes priority in the collapsed widget. Missing limits are labeled unavailable. Stale values appear only in the panel as previous readings. Signing out hides the previous account’s quota.

> When the latest valid usage response explicitly reports `plan_type=pro`, IntelliQ favors weekly quota and displays “尊贵的Pro没有限制” in the five-hour slot. This temporary message in v1.0.0 does not establish an unlimited entitlement. Check Codex for your actual limits.

**Task status is experimental.** IntelliQ follows the latest turn it observes after startup. It can show 工作中 (working), 待确认 (a question needs your answer), 本轮完成 (turn complete), or 执行失败 (turn failed). Some permission requests, cancellations, and interruptions may go undetected. 暂无任务信号 means there is no reliable signal. Quota tracking works independently.

## Data and privacy

- Live mode reads the credentials in your local Codex `auth.json` to query ChatGPT for usage. IntelliQ leaves the file untouched. The usage endpoint is private and may change.
- Task status comes from local Codex session records, opened read-only. IntelliQ never uploads conversations, runs tasks, or approves requests. Check for private conversation titles before sharing screenshots.
- Preferences live in `%LOCALAPPDATA%\IntelliQ\` by default. Live mode uses `settings-v1.json` and demo mode uses `demo-v1.json`.

## Updates and troubleshooting

Download and verify new versions from [GitHub Releases](https://github.com/Mooa-sys/CodexPurse/releases), quit the old copy, and extract the new one into a separate folder. Updates are manual. The upstream installer and WinGet package belong to a different app.

Use `.\IntelliQ.exe --exit` to quit live mode. To start in the system tray only, run `.\IntelliQ.exe --tray-only`. To collect a local log, quit the app and restart with `.\IntelliQ.exe --diagnose`. Review `%LOCALAPPDATA%\IntelliQ\diagnostic.log` for private information before sharing any excerpts.

## Build from source

Use the **`v1.0.0` tag** for the release or the **`dev` branch** for current development. The `demo` branch contains an earlier prototype. The repository name remains `CodexPurse`.

On Windows x64, install Git, stable Rust with the MSVC toolchain, Visual Studio C++ Build Tools, and the Windows SDK. Run these commands in PowerShell. The last command starts the offline preview.

```powershell
git clone --branch v1.0.0 --depth 1 https://github.com/Mooa-sys/CodexPurse.git IntelliQ
Set-Location .\IntelliQ
cargo test --release --locked
cargo build --release --locked
.\target\release\IntelliQ.exe --demo --open-panel
```

## Credits and license

IntelliQ builds on [Codex Usage](https://github.com/upstream-ray/codex-usage-monitor). Thanks to Ray and the upstream contributors for the Windows taskbar widget and Codex quota integration, and to Craig Constable and the contributors to [Claude Code Usage Monitor](https://github.com/CodeZeno/Claude-Code-Usage-Monitor) for the original project.

IntelliQ retains the [MIT License](LICENSE) and the original copyright notice © 2025 Craig Constable. It is independently maintained and has no affiliation with OpenAI or the upstream maintainers.
