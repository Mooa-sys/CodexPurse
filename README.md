# CodexPurse

**Track your Codex quota and task status from the Windows 11 taskbar.**

[简体中文](README.zh-CN.md) · **English** · [Get started](#get-started) · [Credits](#credits-and-license)

Send a task to Codex and switch back to your editor. A small taskbar widget alternates between your remaining quota and the latest task status. When you see **本轮完成** (turn complete), double-click the widget to return to Codex and check the result.

![CodexPurse in dark and light mode. The taskbar shows 72% remaining in the five-hour window on the left and a completed turn on the right. Both panels show weekly quota and reset times.](.github/codexpurse-preview.png)

*The interface is in Simplified Chinese. Both previews use simulated quotas, reset times, and tasks.*

## Everyday use

| Action | How it works |
| --- | --- |
| Check both limits | Click once to see your five-hour and weekly balances, local reset times, and latest task. |
| Return to Codex | Double-click the widget or select **返回 Codex** to bring the running desktop app to the foreground. |
| Adjust the layout | Drag the widget along an empty part of the primary taskbar. Right-click to follow the system theme, choose light or dark mode, or reduce motion. |
| Open the panel on a crowded taskbar | Click the system tray icon. Right-click for a manual refresh or to quit. |

Quota normally refreshes once a minute. If your account reports only a weekly limit, the widget shows the weekly balance. The panel distinguishes missing limits (**未提供**) from previous readings (**上次**).

For Pro accounts, the widget prioritizes the weekly balance. The five-hour row currently says “no limit” as a placeholder. Check Codex for your actual limits.

## Get started

CodexPurse is in private beta for **Windows 11 x64** with a horizontal taskbar on the primary display. If you have a portable beta package, verify its SHA-256 checksum, extract it into a new folder, and run `codex-usage.exe`. Beta updates are manual. Avoid the upstream installer, WinGet manifests, and updater.

### Run from source

The [`demo` branch](https://github.com/Mooa-sys/CodexPurse/tree/demo) preserves an earlier UI preview. Use [`dev`](https://github.com/Mooa-sys/CodexPurse/tree/dev) for the current widget with live quota. With Git, stable Rust (MSVC), Visual Studio C++ Build Tools, and the Windows SDK installed, run these commands in PowerShell.

```powershell
git clone --branch dev https://github.com/Mooa-sys/CodexPurse.git
Set-Location CodexPurse
cargo build --release --locked
```

**Preview the widget offline** with sample data. No sign-in is required.

```powershell
.\target\release\codex-usage.exe --demo --open-panel
```

**Check your own quota** after signing in to the Codex desktop app. These commands close the preview and start live monitoring. Start a new task in Codex to try the status display.

```powershell
.\target\release\codex-usage.exe --demo --exit
.\target\release\codex-usage.exe
```

## Data and privacy

- **Quota** comes from ChatGPT using the credentials in your local Codex `auth.json`. CodexPurse leaves that file unchanged. The usage endpoint is private and may change.
- **Task status is experimental.** The widget reads local Codex Desktop session records and shows only the latest turn observed after startup. It relies on explicit start and completion events. Quota remains available when task signals are missing.
- **Task actions stay in Codex.** CodexPurse does not upload conversations, run tasks, or approve requests. Returning to Codex brings the app forward and lets you choose the conversation.

## Credits and license

CodexPurse builds on [upstream-ray/codex-usage-monitor](https://github.com/upstream-ray/codex-usage-monitor) (Codex Usage). Thank you to **Ray** and the upstream contributors for the Windows taskbar widget and Codex quota integration.

Thanks also to **Craig Constable** and the contributors to [CodeZeno/Claude-Code-Usage-Monitor](https://github.com/CodeZeno/Claude-Code-Usage-Monitor) for creating the original project.

CodexPurse retains the [MIT License](LICENSE) and the original copyright notice © 2025 Craig Constable. It is independently maintained and is neither affiliated with nor endorsed by OpenAI or the upstream maintainers.
