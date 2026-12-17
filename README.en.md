# <img src=".github/intelliq-mark.svg" width="32" height="32" alt=""> IntelliQ 智量

**Is Codex still working, or is it waiting for you?**

IntelliQ puts your **remaining Codex quota** and **task status** on the Windows 11 taskbar. Hold the widget to check the next reset time, then let go and keep coding.

**[Download v1.0.0 Build 2 for Windows x64](https://github.com/Mooa-sys/CodexPurse/releases/download/v1.0.0/IntelliQ-v1.0.0-build2-windows-x64.zip)** · [Release notes](https://github.com/Mooa-sys/CodexPurse/releases/tag/v1.0.0) · [简体中文](README.md)

<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset=".github/intelliq/peek-en.png">
  <img src=".github/intelliq/peek-en.gif" width="944" alt="Hold the widget to peek and release to close. Drag upward until the i in the Q stands upright, then release to keep the panel open.">
</picture>

**Want a longer look?** Drag up while holding the widget. When the **i** inside the Q stands upright, let go. The panel stays open. For a quick peek, release without dragging to keep completion and failure reminders unread.

## Quota and task status

**How much is left this week?** Orange tracks your five-hour quota and purple tracks your weekly quota. When both are available, click 周剩余 below the dial or scroll down. The demo switches from 72% remaining in the five-hour window to 40% for the week. The widget follows your selection.

**When do I need to step in?** When IntelliQ detects a question, the widget changes from 工作中 (working) to 待确认 (waiting for your answer). Double-click the widget or click 返回 Codex to bring the open Codex window forward, then choose the conversation to reply.

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset=".github/intelliq/quota.png">
    <img width="400" src=".github/intelliq/quota.gif" alt="The light panel and taskbar widget switch between 72% remaining for five hours and 40% remaining for the week.">
  </picture>
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset=".github/intelliq/status.png">
    <img width="400" src=".github/intelliq/status.gif" alt="The dark weekly panel and taskbar widget show Codex working, waiting for an answer, resuming work and completing the turn.">
  </picture>
</p>

*The demos use sample data. The interface is in Simplified Chinese. The dark panel shows the single-ring Pro view introduced in v1.0.0 Build 2. Task detection is experimental and can miss some events.*

## First run

IntelliQ is a native Rust and Win32 app for the primary taskbar on **Windows 11 x64**. The v1.0.0 binaries are unsigned, so Windows may show an unknown publisher warning.

1. Download the [portable ZIP](https://github.com/Mooa-sys/CodexPurse/releases/download/v1.0.0/IntelliQ-v1.0.0-build2-windows-x64.zip) or [standalone IntelliQ-v1.0.0-build2.exe](https://github.com/Mooa-sys/CodexPurse/releases/download/v1.0.0/IntelliQ-v1.0.0-build2.exe) and the [SHA256SUMS-build2.txt](https://github.com/Mooa-sys/CodexPurse/releases/download/v1.0.0/SHA256SUMS-build2.txt) file.
2. Open PowerShell in the download folder and run `Get-FileHash -Algorithm SHA256 .\IntelliQ-v1.0.0-build2-windows-x64.zip`. For the standalone download, use `.\IntelliQ-v1.0.0-build2.exe` as the file name. Check that the hash matches the line for that file before proceeding.
3. Extract the ZIP into a new folder or rename the verified standalone download to `IntelliQ.exe`. Sign in to the Codex desktop app with your ChatGPT account, then double-click `IntelliQ.exe`. If there is too little space on the taskbar, open IntelliQ from the system tray.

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

> **Quota display in v1.0.0 Build 2**
>
> IntelliQ shows only the weekly quota for all Pro plans and higher tiers. It shows the five-hour quota only when the service explicitly reports Free, Go, Plus, or a recognized Plus variant. IntelliQ never guesses an unknown plan or fills in a missing weekly value. Check Codex for your actual limits.

**Task status is experimental.** IntelliQ follows the latest turn it observes after startup. It can show 工作中 (working), 待确认 (a question needs your answer), 本轮完成 (turn complete), or 执行失败 (turn failed). Some permission requests, cancellations, and interruptions may go undetected. 暂无任务信号 means there is no reliable signal. Quota tracking works independently.

## Data and privacy

- Live mode reads the credentials in your local Codex `auth.json` to query ChatGPT for usage. IntelliQ leaves the file untouched. The usage endpoint is private and may change.
- Task status comes from local Codex session records, opened read-only. IntelliQ never uploads conversations, runs tasks, or approves requests. Check for private conversation titles before sharing screenshots.
- Preferences live in `%LOCALAPPDATA%\IntelliQ\` by default. Live mode uses `settings-v1.json` and demo mode uses `demo-v1.json`.

## Updates and troubleshooting

Download and verify new versions from [GitHub Releases](https://github.com/Mooa-sys/CodexPurse/releases), quit the old copy, and extract the new one into a separate folder. Updates are manual. The upstream installer and WinGet package belong to a different app.

Use `.\IntelliQ.exe --exit` to quit live mode. To start in the system tray only, run `.\IntelliQ.exe --tray-only`. To collect a local log, quit the app and restart with `.\IntelliQ.exe --diagnose`. Review `%LOCALAPPDATA%\IntelliQ\diagnostic.log` for private information before sharing any excerpts.

## Build from source

Use the **`v1.0.0-build2` tag** for this update. The original `v1.0.0` tag preserves the first build. Use the **`dev` branch** for current development. The `demo` branch contains an earlier prototype. The repository name remains `CodexPurse`.

On Windows x64, install Git, stable Rust with the MSVC toolchain, Visual Studio C++ Build Tools, and the Windows SDK. Run these commands in PowerShell. The last command starts the offline preview.

```powershell
git clone --branch v1.0.0-build2 --depth 1 https://github.com/Mooa-sys/CodexPurse.git IntelliQ
Set-Location .\IntelliQ
cargo test --release --locked
cargo build --release --locked
.\scripts\package-release.ps1 -Tag v1.0.0 -BuildNumber 2
.\target\release\IntelliQ.exe --demo --open-panel
```

## Credits and license

IntelliQ builds on [Codex Usage](https://github.com/upstream-ray/codex-usage-monitor). Thanks to Ray and the upstream contributors for the Windows taskbar widget and Codex quota integration, and to Craig Constable and the contributors to [Claude Code Usage Monitor](https://github.com/CodeZeno/Claude-Code-Usage-Monitor) for the original project.

IntelliQ retains the [MIT License](LICENSE) and the original copyright notice © 2025 Craig Constable. It is independently maintained and has no affiliation with OpenAI or the upstream maintainers.
