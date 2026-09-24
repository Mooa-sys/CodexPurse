# 本机二开准备记录

日期：2026-09-23。原版基线：提交 `5cbe8d7`，包版本 1.9.1。

## 当前状态

- Rust 1.98.1 与 Cargo 1.98.1 已安装，并实际执行版本命令验证。
- `cargo metadata --locked --no-deps` 与 `cargo fetch --locked` 已成功完成；依赖已下载到 E 盘，锁文件未修改。
- 工具链放在 `E:\DevTools\Rust`，避免占用空间不足的 C 盘。
- 用户环境变量 CARGO_HOME、RUSTUP_HOME 与用户 PATH 已配置；新开终端生效，旧终端需要下面的临时配置。
- 用户清理 C 盘后可用约 29 GB，安装阻塞已解除。Visual Studio Build Tools 2022 17.14.41 安装成功，vswhere 验证安装路径为 `E:\DevTools\VS2022`；MSVC 工具目录版本为 14.44.35207。
- 安装缓存位于 `E:\DevTools\VSCache`；Windows SDK 10.0.26100.0 位于 `C:\Program Files (x86)\Windows Kits\10`。MSVC 主体不需要安装在 C 盘，但共享组件仍占用 C 盘。
- `cargo build --release --locked` 成功，生成约 0.88 MB 的 `target\release\codex-usage.exe`。
- `cargo test --release --locked` 成功：26 项通过，0 失败。
- 已启动原版，进程响应正常，诊断日志和任务栏截图确认组件显示在左侧副屏任务栏右端。周额度显示剩余 98%，与同时读取的 Codex 桌面额度一致。
- 实测发现：原版仍显示 5h 剩余 100%，而桌面额度接口仅返回周窗口。源码解析中缺失窗口保留默认值，该行不应当被理解为已验证的真实 5 小时额度；后续二开可修正，或在右键菜单中关闭该行。
- 没有修改应用源码或锁文件，没有设置应用开机启动。尚未实测拖动、多屏切换、断网恢复或退出重启等完整交互。

## 已打开终端的环境配置

```powershell
$env:CARGO_HOME = 'E:\DevTools\Rust\cargo'
$env:RUSTUP_HOME = 'E:\DevTools\Rust\rustup'
$env:Path = "$env:CARGO_HOME\bin;$env:Path"
cd E:\win11chajian\codex-usage-monitor
```

## 安装记录（已完成，无需重复）

此前因 C 盘空间不足失败；用户清理后，使用以下命令安装最小构建组件成功：

```powershell
winget install --id Microsoft.VisualStudio.2022.BuildTools --exact --source winget --accept-source-agreements --accept-package-agreements --silent --override '--quiet --wait --norestart --installPath E:\DevTools\VS2022 --path cache=E:\DevTools\VSCache --path shared=E:\DevTools\VSShared --add Microsoft.VisualStudio.Component.VC.Tools.x86.x64 --add Microsoft.VisualStudio.Component.Windows11SDK.26100 --addProductLang en-US'
```

部分共享组件和 SDK 仍占用 C 盘；自定义路径不能保证完全不占 C 盘。失败的默认 Rust 安装可能在用户目录保留 rustup 启动器和下载缓存；未清理它们，当前优先使用 E 盘安装。

## 编译、测试与启动

```powershell
cargo build --release --locked
cargo test --release --locked
.\target\release\codex-usage.exe --diagnose
```

编译成功后，平常修改代码可用 `cargo run --locked` 启动调试版。先从托盘退出旧实例，避免单实例锁阻止启动、或 Windows 锁定 EXE 导致重编译失败。

启动验收：确认进程和任务栏组件存在、能够退出；额度与当前账号一致；断网/认证失败不伪装为正常数据。诊断日志位于 `%TEMP%\codex-usage.log`。不在文档或聊天粘贴登录凭据。

## 代码导航

| 目标 | 文件与入口 |
| --- | --- |
| 应用启动 | `src/main.rs` 的 main，进入 window::run |
| 任务栏窗口与定位 | `src/window.rs` 的 run、position_at_taskbar |
| 绘制、颜色和托盘 | `src/window.rs` 的 paint_content/paint，`src/theme.rs`、`src/tray_icon.rs` |
| Codex 请求与额度解析 | `src/poller.rs` 的 poll_codex、fetch_codex_usage、codex_usage_from_response |
| 设置 | `src/window.rs` 的 load_settings、save_settings |
| 中文文字 | `src/localization/simplified_chinese.rs` |
| 数据结构 | `src/models.rs` |
| Windows 图标与版本资源 | `build.rs` |

源码核实：当前上游通过 ChatGPT 的 `/backend-api/wham/usage` 端点获取 Codex 用量，并非 App Server 接口；二开时需单独评估该实现的兼容性。当前阶段保持原版基线。

## 官方资料

以下资料均于 2026-09-23 查阅：

- https://rust-lang.org/tools/install/ ：rustup 安装与 PATH 配置。
- https://rust-lang.github.io/rustup/installation/windows-msvc.html ：MSVC 链接器、Windows SDK 前提。
- https://learn.microsoft.com/en-us/visualstudio/install/use-command-line-parameters-to-install-visual-studio?view=vs-2022 ：安装组件与安装/缓存/共享目录参数；部分组件仍可使用其他目录。
