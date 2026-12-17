//! Shared native presentation. --demo selects offline fixtures; default uses real sources.
use crate::intelliq::{
    bridge,
    glyph::icon,
    ink::{Canvas, Engine, Zh},
    input::{Drag, Input, Request},
    model::{Data, Health, Quota, Target, Task},
    motion::{PanelCache, PAD},
    surface::{self, Palette, BAR_H, BAR_W, GAP, H, W},
};
use crate::{diagnose, native_interop as native, theme, tray_icon};
use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    CreateMutexW, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{
    ApplicationActivationManager, IApplicationActivationManager, AO_NOERRORUI,
};
use windows::Win32::UI::WindowsAndMessaging::*;

const WM_MOUSELEAVE: u32 = 0x02a3;
const WIDGET_W: i32 = BAR_W as i32;
const DEMO_QUOTAS: [f64; 7] = [72., 40., 20., 5., 1., 0., 100.];
const TIMER_ANIMATION: usize = 50;
const NEXT_FRAME: u32 = WM_APP + 67;
const TIMER_LAYOUT: usize = 51;
const TIMER_DISMISS: usize = 52;
const TIMER_DATA: usize = 55;
const TIMER_LAYOUT_RETRY: usize = 57;
const CODEX_ACTIVATED: u32 = WM_APP + 65;
const LAYOUT_READY: u32 = WM_APP + 66;
static HOST_WINDOW: AtomicIsize = AtomicIsize::new(0);
const OPEN_EXISTING: u32 = WM_APP + 63;
const DOUBLE_CLICK_LIMIT_MS: u32 = 250;
const SCENES: [&str; 15] = [
    "工作中",
    "待确认 · 权限",
    "待确认 · 提问",
    "本轮完成",
    "执行失败",
    "无任务",
    "连接中断",
    "已中断（状态未知）",
    "状态未知",
    "未登录",
    "数据过期",
    "仅周额度",
    "Pro 账户",
    "获取中",
    "长标题",
];
const SCENE_ARGS: [&str; 15] = [
    "running",
    "permission",
    "question",
    "complete",
    "failed",
    "empty",
    "offline",
    "interrupted",
    "unknown",
    "signed-out",
    "stale",
    "weekly",
    "pro",
    "loading",
    "long-title",
];

pub(crate) fn fixture(scene: usize, seen: bool) -> Data<'static> {
    use Quota::*;
    let mut d = Data {
        quotas: [
            Fresh(72., "今天 19:30 重置"),
            Fresh(40., "12 月 21 日 10:00 重置"),
        ],
        health: Health::Ready,
        task: Task::Working,
        title: "重构任务栏组件",
        seen,
    };
    (d.task, d.title) = match scene {
        1 => (Task::Waiting, "确认导出格式"),
        2 => (Task::Waiting, "选择要检查的目录"),
        3 => (Task::Done, "整理发布说明"),
        4 => (Task::Failed, "运行界面回归测试"),
        5 => (Task::None, "仅显示可确认的状态"),
        6 => {
            d.health = Health::Offline;
            d.quotas = [Missing; 2];
            (Task::Waiting, "确认导出格式")
        }
        7 | 8 => (Task::None, "没有可确认的任务状态"),
        9 => {
            d.health = Health::SignedOut;
            d.quotas = [Missing; 2];
            (Task::None, "尚无可确认的任务")
        }
        10 => {
            d.health = Health::Stale;
            d.quotas = [
                Old(72., "上次更新于今天 16:10"),
                Old(40., "上次更新于今天 16:10"),
            ];
            (d.task, d.title)
        }
        11 => {
            d.quotas[0] = Missing;
            (d.task, d.title)
        }
        12 => {
            d.quotas[0] = Hidden;
            (d.task, d.title)
        }
        13 => {
            d.health = Health::Loading;
            d.quotas = [Missing; 2];
            (d.task, d.title)
        }
        14 => (Task::Working, "优化任务栏胶囊和面板切换的键盘焦点"),
        _ => (d.task, d.title),
    };
    d
}

// Wait for the desktop compositor away from the input thread. Only one request
// can be in flight, so a slow paint never leaves a backlog of missed frames.
struct FrameClock {
    tx: std::sync::mpsc::SyncSender<()>,
    waiting: bool,
}
impl FrameClock {
    fn start(host: HWND) -> Self {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let recipient = host.0 as isize;
        let _ = std::thread::Builder::new()
            .name("display clock".into())
            .spawn(move || unsafe {
                let mut immediate = false;
                while rx.recv().is_ok() {
                    let start = Instant::now();
                    let failed = windows::Win32::Graphics::Dwm::DwmFlush().is_err();
                    let fast = start.elapsed() < Duration::from_micros(300);
                    if failed || (immediate && fast) {
                        // Some remote desktops have no active compositor.
                        std::thread::sleep(Duration::from_millis(16));
                    }
                    immediate = fast;
                    if HOST_WINDOW.load(Ordering::Relaxed) != recipient
                        || PostMessageW(HWND(recipient as _), NEXT_FRAME, WPARAM(0), LPARAM(0))
                            .is_err()
                    {
                        break;
                    }
                }
            });
        Self { tx, waiting: false }
    }
    fn request(&mut self) -> bool {
        if !self.waiting {
            self.waiting = self.tx.try_send(()).is_ok();
        }
        self.waiting
    }
}

struct State {
    host: HWND,
    widget: HWND,
    panel: HWND,
    runtime: Option<crate::production::Runtime>,
    live: Option<crate::production::View>,
    dpi: u32,
    ui: Input,
    settings_writable: bool,
    tray_only: bool,
    suspended: bool,
    scene: usize,
    quota_index: usize,
    seen: bool,
    start: Instant,
    preferred_x: Option<i32>,
    widget_rect: RECT,
    taskbar: RECT,
    gaps: Vec<(i32, i32)>,
    panel_bounds: RECT,
    panel_cache: PanelCache,
    buffers: [Option<BackBuffer>; 2],
    frames: FrameClock,
    frame_ms: u32,
    dismiss_timer: bool,
    paint_counts: [u64; 2],
    widget_surface_ok: Option<bool>,
    panel_surface_ok: Option<bool>,
    available: bool,
    menu_open: bool,
    layout_retries: u8,
    activation_pending: bool,
    positioning: bool,
    layout: LayoutProbe,
    taskbar_created: u32,
    tray_ready: Option<bool>,
}
impl State {
    fn data(&self) -> Data<'_> {
        if let Some(view) = &self.live {
            return bridge::live(view);
        }
        let mut data = fixture(self.scene, self.seen);
        if let Quota::Fresh(v, _) = &mut data.quotas[0] {
            *v = DEMO_QUOTAS[self.quota_index];
        }
        data
    }
    fn visible(&self) -> bool {
        self.ui.display() || self.ui.fraction > 0.
    }
    fn factor(&self) -> f32 {
        self.dpi as f32 / 96.
    }
}
type TaskbarSpace = (RECT, Vec<(i32, i32)>, u32);
struct LayoutProbe {
    request: std::sync::mpsc::SyncSender<()>,
    result: std::sync::mpsc::Receiver<Option<TaskbarSpace>>,
    latest: Option<TaskbarSpace>,
    received: Instant,
}
impl LayoutProbe {
    fn start(host: HWND) -> Self {
        let (request, requests) = std::sync::mpsc::sync_channel(1);
        let (results, result) = std::sync::mpsc::sync_channel(1);
        let recipient = host.0 as isize;
        std::thread::spawn(move || unsafe {
            // UI Automation must never run on the window/input thread.
            if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                return;
            }
            while requests.recv().is_ok() {
                let started = Instant::now();
                let snapshot =
                    taskbar_space().filter(|_| started.elapsed() < Duration::from_secs(2));
                if results.send(snapshot).is_err() {
                    break;
                }
                if HOST_WINDOW.load(Ordering::Relaxed) != recipient {
                    break;
                }
                let _ = PostMessageW(
                    HWND(recipient as *mut _),
                    LAYOUT_READY,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
            CoUninitialize();
        });
        Self {
            request,
            result,
            latest: None,
            received: Instant::now(),
        }
    }
    fn refresh(&self) {
        let _ = self.request.try_send(());
    }
}

thread_local! { static STATE: RefCell<Option<State>> = const { RefCell::new(None) }; }
fn read<T>(f: impl FnOnce(&State) -> T) -> T {
    STATE.with(|s| f(s.borrow().as_ref().unwrap()))
}
fn edit<T>(f: impl FnOnce(&mut State) -> T) -> T {
    STATE.with(|s| f(s.borrow_mut().as_mut().unwrap()))
}
fn ready() -> bool {
    STATE.with(|s| s.borrow().is_some())
}
fn scale(v: i32, dpi: u32) -> i32 {
    (v as f64 * dpi as f64 / 96.0).round() as i32
}
fn motion_disabled() -> bool {
    unsafe {
        let mut enabled = BOOL(1);
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut enabled as *mut _ as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
        !enabled.as_bool()
    }
}

/// Subtract occupied taskbar intervals. Never shrink the designed hit target.
fn free_gaps(left: i32, right: i32, mut occupied: Vec<(i32, i32)>, margin: i32) -> Vec<(i32, i32)> {
    occupied.sort_unstable();
    let mut cursor = left + margin;
    let mut gaps = Vec::new();
    for (a, b) in occupied {
        let a = (a - margin).max(left);
        let b = (b + margin).min(right);
        if b <= cursor {
            continue;
        }
        if a > cursor {
            gaps.push((cursor, a));
        }
        cursor = cursor.max(b);
    }
    if cursor < right - margin {
        gaps.push((cursor, right - margin));
    }
    gaps
}
fn choose_x(gaps: &[(i32, i32)], width: i32, preferred: Option<i32>) -> Option<i32> {
    gaps.iter()
        .filter(|(a, b)| b - a >= width)
        .map(|&(a, b)| preferred.unwrap_or(a).clamp(a, b - width))
        .min_by_key(|x| {
            preferred
                .map(|p| (*x as i64 - p as i64).abs())
                .unwrap_or(*x as i64)
        })
}
unsafe fn taskbar_space() -> Option<(RECT, Vec<(i32, i32)>, u32)> {
    let taskbar = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()).ok()?;
    // Auto-hide can conceal the parent without hiding the child HWND.
    let mut appbar = windows::Win32::UI::Shell::APPBARDATA::default();
    appbar.cbSize = std::mem::size_of_val(&appbar) as u32;
    if windows::Win32::UI::Shell::SHAppBarMessage(
        windows::Win32::UI::Shell::ABM_GETSTATE,
        &mut appbar,
    ) & 1
        != 0
    {
        return None;
    }
    let rect = native::get_window_rect_safe(taskbar)?;
    let dpi = GetDpiForWindow(taskbar).max(96);
    // Fail closed when accessibility cannot prove a free gap; tray stays usable.
    let automation: IUIAutomation =
        CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
    let root = automation.ElementFromHandle(taskbar).ok()?;
    let nodes = root
        .FindAll(
            TreeScope_Descendants,
            &automation.CreateTrueCondition().ok()?,
        )
        .ok()?;
    let mut occupied = Vec::new();
    let mut has_start = false;
    let mut has_tray = false;
    for i in 0..nodes.Length().ok()? {
        let e = nodes.GetElement(i).ok()?;
        let class = e.CurrentClassName().ok()?.to_string();
        if class == "ToggleButton"
            || class.contains("TaskListButton")
            || class.starts_with("SystemTray.")
            || class == "TrayNotifyWnd"
        {
            if let Ok(r) = e.CurrentBoundingRectangle() {
                if r.right > r.left && r.bottom > rect.top && r.top < rect.bottom {
                    occupied.push((r.left, r.right));
                    has_start |= class == "ToggleButton";
                    has_tray |= class == "TrayNotifyWnd";
                }
            }
        }
    }
    if !has_start
        || !has_tray
        || rect.bottom - rect.top < scale(40, dpi)
        || rect.right - rect.left < rect.bottom - rect.top
    {
        return None;
    }
    Some((
        rect,
        free_gaps(rect.left, rect.right, occupied, scale(12, dpi)),
        dpi,
    ))
}
unsafe fn create_taskbar_widget(is_demo: bool) -> windows::core::Result<HWND> {
    let previous = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null())
        .ok()
        .map(|bar| SetThreadDpiAwarenessContext(GetWindowDpiAwarenessContext(bar)));
    let created = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
        if is_demo {
            w!("IntelliQDemo")
        } else {
            w!("IntelliQProduction")
        },
        if is_demo {
            w!("智量 IntelliQ · 模拟任务")
        } else {
            w!("智量 IntelliQ · 真实数据")
        },
        WS_POPUP,
        0,
        0,
        WIDGET_W,
        40,
        None,
        None,
        GetModuleHandleW(None).unwrap_or_default(),
        None,
    );
    if let Some(previous) = previous {
        SetThreadDpiAwarenessContext(previous);
    }
    // The capsule submits its complete GDI back buffer with UpdateLayeredWindow.
    // Do not call SetLayeredWindowAttributes here: it disables that submission
    // path until WS_EX_LAYERED is cleared and set again.
    created
}

unsafe fn move_taskbar_widget(widget: HWND, screen: RECT, show: bool) {
    let Ok(parent) = GetParent(widget) else {
        return;
    };
    let mut point = POINT {
        x: screen.left,
        y: screen.top,
    };
    if !ScreenToClient(parent, &mut point).as_bool() {
        return;
    }
    let flags =
        SWP_NOACTIVATE | SWP_NOOWNERZORDER | if show { SWP_SHOWWINDOW } else { SWP_NOZORDER };
    let _ = SetWindowPos(
        widget,
        HWND_TOP,
        point.x,
        point.y,
        screen.right - screen.left,
        screen.bottom - screen.top,
        flags,
    );
}

unsafe fn attach_taskbar_widget(widget: HWND, taskbar: HWND) -> bool {
    if !AreDpiAwarenessContextsEqual(
        GetWindowDpiAwarenessContext(widget),
        GetWindowDpiAwarenessContext(taskbar),
    )
    .as_bool()
    {
        return false;
    }
    native::embed_in_taskbar(widget, taskbar);
    GetParent(widget).ok() == Some(taskbar)
}

unsafe fn position() {
    if read(|s| s.positioning) {
        return;
    }
    edit(|s| s.positioning = true);
    position_inner();
    edit(|s| s.positioning = false);
}
fn ensure_tray() {
    let ok = tray_icon::ensure(read(|s| s.host), "智量 IntelliQ · 右键打开设置 / 退出");
    if read(|s| s.tray_ready) != Some(ok) {
        diagnose::log(format!("tray registration_ready={ok}"));
        edit(|s| s.tray_ready = Some(ok));
    }
}
unsafe fn position_inner() {
    let space = read(|s| {
        if s.tray_only || s.suspended {
            None
        } else {
            s.layout.latest.clone()
        }
    });
    let (widget, panel, open) = read(|s| (s.widget, s.panel, s.visible()));
    let Some((bar, gaps, dpi)) = space else {
        // Keep the last verified slot through at most three 150 ms transient
        // failures, only while the same taskbar geometry is still present.
        let hold = read(|s| !s.tray_only && !s.suspended && s.available && s.layout_retries < 3)
            && FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null())
                .ok()
                .and_then(native::get_window_rect_safe)
                == Some(read(|s| s.taskbar));
        if !hold && read(|s| s.available) {
            diagnose::log("taskbar visibility hidden: layout_unavailable");
        }
        if !hold {
            edit(|s| s.available = false);
            let _ = ShowWindow(widget, SW_HIDE);
            // Safe-gap failure does not mean the taskbar geometry/DPI is unknown.
            // Tray details must still open at the correct scale and work-area edge.
            if let Ok(taskbar) = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) {
                if let Some(rect) = native::get_window_rect_safe(taskbar) {
                    edit(|s| {
                        s.dpi = GetDpiForWindow(taskbar).max(96);
                        s.taskbar = rect;
                    });
                }
            }
            if open {
                position_panel(panel);
            }
        }
        if edit(|s| {
            if s.layout_retries < 3 {
                s.layout_retries += 1;
                true
            } else {
                false
            }
        }) {
            SetTimer(read(|s| s.host), TIMER_LAYOUT_RETRY, 150, None);
        }
        sync_animation_timers();
        return;
    };
    let Ok(taskbar) = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) else {
        return;
    };
    let widget = if IsWindow(widget).as_bool() {
        widget
    } else {
        let Ok(recreated) = create_taskbar_widget(read(|s| s.runtime.is_none())) else {
            return;
        };
        edit(|s| {
            s.widget = recreated;
            s.widget_surface_ok = None;
        });
        recreated
    };
    let attached = GetParent(widget).ok() == Some(taskbar);
    if !attached && !attach_taskbar_widget(widget, taskbar) {
        let _ = ShowWindow(widget, SW_HIDE);
        edit(|s| s.available = false);
        sync_animation_timers();
        diagnose::log("taskbar attach failed; using tray fallback");
        return;
    }
    if !attached {
        diagnose::log("taskbar widget attached as layered child; no topmost polling");
        tray_icon::sync(
            read(|s| s.host),
            Some(&tray_icon::TrayIconData {
                tooltip: "智量 IntelliQ · 右键打开设置 / 退出".into(),
            }),
        );
    }
    let _ = KillTimer(read(|s| s.host), TIMER_LAYOUT_RETRY);
    edit(|s| s.layout_retries = 0);
    let x = choose_x(&gaps, scale(WIDGET_W, dpi), read(|s| s.preferred_x));
    if read(|s| s.available) && x.is_none() {
        diagnose::log("taskbar visibility hidden: no_safe_gap");
    }
    if !read(|s| s.available) && x.is_some() {
        diagnose::log("taskbar visibility shown: verified_gap");
    }
    edit(|s| {
        s.dpi = dpi;
        s.taskbar = bar;
        s.gaps = gaps;
        s.available = x.is_some();
    });
    if let Some(x) = x {
        let y = bar.top + (bar.bottom - bar.top - scale(40, dpi)) / 2;
        let r = RECT {
            left: x,
            top: y,
            right: x + scale(WIDGET_W, dpi),
            bottom: y + scale(40, dpi),
        };
        let changed =
            !attached || read(|s| s.widget_rect != r) || !IsWindowVisible(widget).as_bool();
        edit(|s| s.widget_rect = r);
        if changed {
            move_taskbar_widget(widget, r, true);
            let _ = InvalidateRect(widget, None, false);
        }
    } else {
        let _ = ShowWindow(widget, SW_HIDE);
    }
    if open {
        position_panel(panel);
    }
    sync_animation_timers();
}
unsafe fn position_panel(panel: HWND) {
    let (r, bar, dpi, available) = read(|s| (s.widget_rect, s.taskbar, s.dpi, s.available));
    let monitor = MonitorFromPoint(
        POINT {
            x: bar.left,
            y: bar.top,
        },
        MONITOR_DEFAULTTOPRIMARY,
    );
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let _ = GetMonitorInfoW(monitor, &mut info);
    let width = scale(W as i32, dpi);
    let height = scale(H as i32, dpi);
    let left = if available {
        r.left + (r.right - r.left - width) / 2
    } else {
        info.rcWork.right - width - scale(12, dpi)
    };
    let left = left.clamp(
        info.rcWork.left,
        (info.rcWork.right - width).max(info.rcWork.left),
    );
    let bottom = if available {
        r.top - scale(GAP as i32, dpi)
    } else {
        info.rcWork.bottom - scale(12, dpi)
    };
    let top = (bottom - height).max(info.rcWork.top);
    let bounds = RECT {
        left,
        top,
        right: left + width,
        bottom: top + height,
    };
    let pad = scale(PAD, dpi);
    let target = RECT {
        left: left - pad,
        top: top - pad,
        right: left + width + pad,
        bottom: top + height + pad,
    };
    if native::get_window_rect_safe(panel) != Some(target) || read(|s| s.panel_bounds != bounds) {
        edit(|s| {
            s.panel_bounds = bounds;
            s.panel_cache.invalidate();
        });
        let _ = SetWindowPos(
            panel,
            HWND_TOPMOST,
            target.left,
            target.top,
            width + 2 * pad,
            height + 2 * pad,
            SWP_NOACTIVATE,
        );
        let _ = InvalidateRect(panel, None, false);
    }
}

// Reuse the reviewed state machine without holding RefCell borrows across Win32 callbacks.
fn input<R>(f: impl FnOnce(&mut Input, &Data<'_>) -> R) -> R {
    edit(|s| {
        let mut ui = s.ui;
        let result = f(&mut ui, &s.data());
        s.ui = ui;
        result
    })
}
fn clock() {
    edit(|s| s.ui.style.time = s.start.elapsed().as_secs_f32());
}
unsafe fn sync_animation_timers() {
    let (host, old, ms, dismiss, open) = edit(|s| {
        let wave = !s.ui.style.still()
            && (s.available || s.ui.open && !s.ui.style.settings)
            && s.data().task == Task::Working;
        let ms = if s.ui.animating() && s.frames.request() {
            0
        } else if s.ui.pending() {
            16
        } else if wave {
            50
        } else {
            0
        };
        (s.host, s.frame_ms, ms, s.dismiss_timer, s.ui.open)
    });
    if old != ms {
        if ms == 0 {
            let _ = KillTimer(host, TIMER_ANIMATION);
        } else {
            SetTimer(host, TIMER_ANIMATION, ms, None);
        }
        edit(|s| s.frame_ms = ms);
    }
    if dismiss != open {
        if open {
            SetTimer(host, TIMER_DISMISS, 60, None);
        } else {
            let _ = KillTimer(host, TIMER_DISMISS);
        }
        edit(|s| s.dismiss_timer = open);
    }
}
unsafe fn redraw(wave_only: bool, paint_widget: bool) {
    let (widget, panel, available, visible, settings) = read(|s| {
        (
            s.widget,
            s.panel,
            s.available,
            s.visible(),
            s.ui.style.settings,
        )
    });
    if paint_widget && available && !widget.is_invalid() {
        let _ = InvalidateRect(widget, None, false);
    }
    if visible {
        if !IsWindowVisible(panel).as_bool() {
            position_panel(panel);
            // Submit the starting pixels before showing the reused layered
            // window. The cold first render must not consume transition time.
            present(panel);
            edit(|s| s.ui.begin_reveal(s.start.elapsed().as_secs_f64()));
            let _ = ShowWindow(panel, SW_SHOWNOACTIVATE);
        } else if !wave_only || !settings {
            let _ = InvalidateRect(panel, None, false);
        }
    } else if IsWindowVisible(panel).as_bool() {
        edit(|s| {
            s.panel_cache.hide();
            s.buffers[1] = None;
        });
        let _ = ShowWindow(panel, SW_HIDE);
    }
    sync_animation_timers();
}
unsafe fn invalidate() {
    edit(|s| s.ui.sync_motion(s.start.elapsed().as_secs_f64()));
    redraw(false, true);
}
unsafe fn animate() {
    let (before, now, wave) = read(|s| {
        (
            s.ui,
            s.start.elapsed().as_secs_f64(),
            s.data().task == Task::Working && !s.ui.style.still(),
        )
    });
    let req = input(|ui, d| ui.tick(now, d));
    if req != Request::None {
        handle(req, Target::Nothing, before.open);
    } else {
        let after = read(|s| s.ui);
        let changing = before.animating()
            || after.animating()
            || before.display() != after.display()
            || before.style.notice != after.style.notice
            || (before.style.refresh > 0.) != (after.style.refresh > 0.);
        if changing || wave {
            let bar = before.lift != after.lift
                || (before.style.turn >= 0.5) != (after.style.turn >= 0.5)
                || wave
                    && (!changing
                        || (before.style.time * 20.) as u64 != (after.style.time * 20.) as u64);
            redraw(!changing, bar);
        } else {
            sync_animation_timers();
        }
    }
}
unsafe fn focus_panel() {
    let panel = read(|s| s.panel);
    let _ = SetForegroundWindow(panel);
    let _ = SetFocus(panel);
}
unsafe fn handle(request: Request, target: Target, was_open: bool) {
    match request {
        Request::OpenCodex => {
            if read(|s| s.runtime.is_some()) {
                return_to_codex();
            } else {
                if !read(|s| s.ui.open) {
                    toggle_panel_with_read(false);
                }
                edit(|s| s.ui.notice("演示模式下不会打开 Codex"));
            }
        }
        Request::Read => {
            edit(|s| {
                if !s.data().task.result() {
                    return;
                }
                if let Some(runtime) = &mut s.runtime {
                    runtime.acknowledge();
                } else {
                    s.seen = true;
                }
            });
            update_live();
        }
        Request::Reload => {
            edit(|s| {
                if let Some(runtime) = &s.runtime {
                    runtime.refresh();
                } else {
                    s.ui.notice("已刷新演示数据");
                }
            });
        }

        Request::None => {}
    }
    match target {
        Target::Theme(_) | Target::Reduce => {
            if read(|s| s.ui.style.theme == 0) {
                let light = !theme::is_dark_mode();
                edit(|s| s.ui.style.light = light);
            }
            persist_settings();
        }
        Target::Home => {
            edit(|s| {
                s.preferred_x = None;
                s.ui.notice("已恢复默认位置");
            });
            persist_settings();
            position();
        }
        _ => {}
    }
    invalidate();
    if !was_open && read(|s| s.ui.open) {
        focus_panel();
    }
}
unsafe fn activate(target: Target) {
    clock();
    let was_open = read(|s| s.ui.open);
    let req = input(|ui, d| ui.activate(target, d));
    handle(req, target, was_open);
}
unsafe fn toggle_panel() {
    toggle_panel_with_read(true);
}
unsafe fn toggle_panel_with_read(mark: bool) {
    edit(|s| s.ui.cancel());
    if mark {
        activate(Target::Widget);
    } else {
        clock();
        edit(|s| {
            s.ui.open = true;
            s.ui.style.settings = false;
            s.ui.style.focus = Target::Nothing;
        });
        invalidate();
        focus_panel();
    }
}
unsafe fn close_panel() {
    if read(|s| s.ui.open) {
        clock();
        edit(|s| s.ui.dismiss());
        invalidate();
    }
}
unsafe fn open_settings() {
    edit(|s| s.ui.cancel());
    activate(Target::Settings);
}
unsafe fn scene(i: usize) {
    if read(|s| s.runtime.is_some()) || i >= SCENES.len() {
        return;
    }
    edit(|s| {
        s.ui.cancel();
        s.scene = i;
        s.panel_cache.invalidate();
        s.seen = false;
        s.quota_index = 0;
        s.ui.weekly = false;
        s.ui.style.turn = 0.;
    });
    invalidate();
}
unsafe fn cycle_demo_quota(reverse: bool) {
    if read(|s| s.runtime.is_some()) {
        return;
    }
    edit(|s| {
        let n = DEMO_QUOTAS.len();
        s.quota_index = (s.quota_index + if reverse { n - 1 } else { 1 }) % n;
        s.panel_cache.invalidate();
    });
    invalidate();
}
unsafe fn context_menu(_hwnd: HWND, from_tray: bool) {
    let hwnd = read(|s| s.host);
    let Ok(menu) = CreatePopupMenu() else {
        return;
    };
    if from_tray {
        let _ = AppendMenuW(menu, MF_STRING, 206, w!("设置"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    }
    for (i, name) in SCENES
        .iter()
        .enumerate()
        .filter(|_| read(|s| s.runtime.is_none()))
    {
        let shortcut = if i < 9 {
            format!("{}", i + 1)
        } else if i == 9 {
            "0".into()
        } else if i == 10 {
            "S".into()
        } else {
            "".into()
        };
        let text = native::wide_str(&format!("{shortcut}  {name}"));
        let flags = if read(|s| s.scene) == i {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING
        };
        let _ = AppendMenuW(menu, flags, 100 + i, PCWSTR(text.as_ptr()));
    }
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    for (id, label) in [
        (201, "外观：跟随系统 / 深色 / 浅色"),
        (202, "减少动画：切换"),
        (203, "重置到主屏安全位置"),
        (205, "Q  切换模拟额度：72 / 40 / 20 / 5 / 1 / 0 / 100%"),
        (207, "Shift+Q  反向切换额度"),
        (208, "立即刷新额度"),
        (204, "退出"),
    ] {
        if read(|s| s.runtime.is_some()) && matches!(id, 205 | 207) {
            continue;
        }
        if read(|s| s.runtime.is_none()) && id == 208 {
            continue;
        }
        let text = native::wide_str(label);
        let _ = AppendMenuW(menu, MF_STRING, id, PCWSTR(text.as_ptr()));
    }
    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let _ = SetForegroundWindow(hwnd);
    // Anchor above the taskbar so its topmost windows cannot cover the last item.
    let menu_y = read(|s| s.taskbar.top - scale(8, s.dpi));
    edit(|s| s.menu_open = true);
    let command = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
        pt.x,
        menu_y,
        0,
        hwnd,
        None,
    )
    .0 as usize;
    edit(|s| s.menu_open = false);
    let _ = DestroyMenu(menu);
    match command {
        100..=114 => scene(command - 100),
        208 => read(|s| {
            if let Some(runtime) = &s.runtime {
                runtime.refresh();
            }
        }),
        201 => activate(Target::Theme((read(|s| s.ui.style.theme) + 1) % 3)),
        206 => open_settings(),
        205 => cycle_demo_quota(false),
        207 => cycle_demo_quota(true),
        202 => activate(Target::Reduce),
        203 => activate(Target::Home),
        204 => {
            let _ = DestroyWindow(read(|s| s.host));
        }
        _ => {}
    }
}
fn persist_settings() {
    let (demo, writable, value) = read(|s| {
        (
            s.runtime.is_none(),
            s.settings_writable,
            crate::settings::Settings {
                schema: 1,
                theme: s.ui.style.theme,
                reduced: s.ui.style.reduced,
                preferred_x: s.preferred_x,
            },
        )
    });
    if !writable || crate::settings::save(&crate::settings::path(demo), &value).is_err() {
        diagnose::log("settings save_failed");
        edit(|s| s.ui.notice("未能保存设置，请检查目录权限与空间"));
    }
}
unsafe fn return_to_codex() {
    if read(|s| s.activation_pending) {
        return;
    }
    unsafe extern "system" fn find(hwnd: HWND, param: LPARAM) -> BOOL {
        // Electron keeps its main window when hidden to the background. Do
        // not discard it solely for lacking WS_VISIBLE. Exclude helper/owned
        // windows before checking the executable identity.
        if GetAncestor(hwnd, GA_ROOTOWNER) != hwnd
            || GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & WS_EX_TOOLWINDOW.0 as isize != 0
            || GetWindowTextLengthW(hwnd) == 0
            || GetWindowLongPtrW(hwnd, GWL_STYLE) & WS_CAPTION.0 as isize == 0
        {
            return BOOL(1);
        }
        let mut class = [0u16; 128];
        let n = GetClassNameW(hwnd, &mut class);
        if String::from_utf16_lossy(&class[..n as usize]).starts_with("Chrome_WidgetWin") {
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let mut path = [0u16; 2048];
                let mut len = path.len() as u32;
                let result = QueryFullProcessImageNameW(
                    process,
                    PROCESS_NAME_WIN32,
                    PWSTR(path.as_mut_ptr()),
                    &mut len,
                );
                let _ = CloseHandle(process);
                if result.is_ok() && is_codex_path(&String::from_utf16_lossy(&path[..len as usize]))
                {
                    let target = &mut *(param.0 as *mut HWND);
                    // Prefer the first visible main window in z-order; retain
                    // a hidden main window only as fallback.
                    if IsWindowVisible(hwnd).as_bool() {
                        *target = hwnd;
                        return BOOL(0);
                    }
                    if target.is_invalid() {
                        *target = hwnd;
                    }
                }
            }
        }
        BOOL(1)
    }
    let mut target = HWND::default();
    let _ = EnumWindows(Some(find), LPARAM(&mut target as *mut _ as isize));
    if target != HWND::default() {
        if let Some(app_id) = codex_app_id(target) {
            // Let the registered Electron application handle its own show /
            // focus lifecycle. Directly showing a hidden HWND can expose an
            // inactive auxiliary window while bypassing application state.
            close_panel();
            edit(|s| {
                s.activation_pending = true;
                s.ui.style.notice = "";
            });
            let recipient = read(|s| s.host.0 as isize);
            std::thread::spawn(move || unsafe {
                let result = activate_codex_app(&app_id);
                diagnose::log(format!("return_to_codex method=application_contract accepted={} error={:?}; input_ready=unverified",
                    result.is_ok(), result.as_ref().err().map(|e| e.code())));
                // The owning window clears this value before destruction.
                if HOST_WINDOW.load(Ordering::Relaxed) == recipient {
                    let _ = PostMessageW(
                        HWND(recipient as _),
                        CODEX_ACTIVATED,
                        WPARAM(usize::from(result.is_ok())),
                        LPARAM(0),
                    );
                }
            });
            return;
        }
        let activated = reveal_codex_window(target);
        diagnose::log(format!(
            "return_to_codex foreground_matched={activated}; window_only=true"
        ));
        if activated {
            close_panel();
        } else {
            if !read(|s| s.ui.open) {
                toggle_panel_with_read(false);
            }
            edit(|s| s.ui.notice("无法激活 Codex，请从任务栏打开"));
            invalidate();
        }
    } else {
        if !read(|s| s.ui.open) {
            toggle_panel_with_read(false);
        }
        edit(|s| s.ui.notice("未找到 Codex 窗口，请从任务栏打开"));
        invalidate();
    }
}

unsafe fn reveal_codex_window(target: HWND) -> bool {
    // Never expose hidden Electron windows without the app's own activation.
    if !IsWindowVisible(target).as_bool() {
        return false;
    }
    if IsIconic(target).as_bool() {
        let _ = ShowWindow(target, SW_RESTORE);
    }
    let _ = SetForegroundWindow(target);
    GetForegroundWindow() == target
}

unsafe fn codex_app_id(target: HWND) -> Option<Vec<u16>> {
    let mut pid = 0;
    GetWindowThreadProcessId(target, Some(&mut pid));
    let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
    let mut buffer = vec![0u16; 512];
    let mut length = buffer.len() as u32;
    let result = GetApplicationUserModelId(process, &mut length, PWSTR(buffer.as_mut_ptr()));
    let _ = CloseHandle(process);
    if result != ERROR_SUCCESS || length < 2 || length as usize > buffer.len() {
        return None;
    }
    buffer.truncate(length as usize);
    let id = String::from_utf16(&buffer[..buffer.len() - 1]).ok()?;
    (id.starts_with("OpenAI.Codex_") && id.ends_with("!App")).then_some(buffer)
}

unsafe fn activate_codex_app(app_id: &[u16]) -> windows::core::Result<u32> {
    CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    let result = (|| {
        let manager: IApplicationActivationManager =
            CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER)?;
        let _ = CoAllowSetForegroundWindow(&manager, None);
        manager.ActivateApplication(PCWSTR(app_id.as_ptr()), PCWSTR::null(), AO_NOERRORUI)
    })();
    CoUninitialize();
    result
}

fn is_codex_path(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    (path.contains("\\windowsapps\\openai.codex_") && path.ends_with("\\app\\chatgpt.exe"))
        || path.ends_with("\\codex.exe")
}
unsafe fn update_live() {
    let changed = edit(|s| {
        let Some(runtime) = &mut s.runtime else {
            return false;
        };
        let Some(view) = runtime.snapshot() else {
            return false;
        };
        let old = s.live.as_ref();
        if old.is_none_or(|v| v.generation != view.generation) || !bridge::live(&view).switchable()
        {
            s.ui.weekly = false;
            s.ui.style.turn = 0.;
        }
        let changed = old.is_none_or(|v| {
            v.generation != view.generation
                || v.rows != view.rows
                || v.sample_label != view.sample_label
                || v.quota_state != view.quota_state
                || v.event_status != view.event_status
                || v.seen != view.seen
                || v.scene != view.scene
                || v.task
                    .as_ref()
                    .map(|t| (&t.key, &t.title, t.status, &t.label))
                    != view
                        .task
                        .as_ref()
                        .map(|t| (&t.key, &t.title, t.status, &t.label))
        });
        s.live = Some(view);
        if changed {
            s.panel_cache.invalidate();
        }
        changed
    });
    if changed {
        read(|s| {
            if let Some(v) = &s.live {
                diagnose::log(format!(
                    "real_view quota={} task_present={} state={} seen={}",
                    v.quota_status_label,
                    v.task.is_some(),
                    v.scene,
                    v.seen
                ));
            }
        });
        invalidate();
    }
}

fn render(s: &mut State, widget: bool) -> windows::core::Result<BackBuffer> {
    let k = s.factor();
    let style = &s.ui.style;
    let previous = s.buffers[usize::from(!widget)].take();
    if widget {
        let c = Canvas::new(scale(WIDGET_W, s.dpi), scale(BAR_H as i32, s.dpi), k);
        surface::bar(&c, &s.data(), style, s.ui.lift);
        return BackBuffer::prepare(previous, &c);
    }
    let x = if s.available {
        (s.widget_rect.left - s.panel_bounds.left) as f32 / k
    } else {
        (W - BAR_W) * 0.5
    };
    let mut cache = std::mem::take(&mut s.panel_cache);
    let c = cache.show(&s.data(), &s.ui, k, x);
    let p = Palette::new(style.light);
    if s.ui.drag == Drag::Peek && s.ui.fraction > 0.85 {
        let t = s.ui.lift;
        let xx = x + BAR_W / 2.;
        let y = H + GAP;
        c.rect(xx - 92., y - 22., 184., 19., 9.5, p.bg);
        c.mid(
            xx + 6.,
            y - 13.,
            11.,
            Zh,
            p.fg,
            if t >= 1. {
                "松开保持展开"
            } else {
                "松开收起 · 向上提起固定"
            },
        );
        icon(
            c,
            xx - if t >= 1. { 42. } else { 68. },
            y - 12.5,
            13.,
            p.brand,
            if t >= 1. { "tick" } else { "up" },
        );
        if t > 0. {
            c.rect(xx - 58. * t, y - 3., 116. * t, 2., 1., p.brand);
        }
    }
    if !style.notice.is_empty() {
        c.rect(W / 2. - 132., -35., 264., 30., 15., p.bg);
        c.mid(W / 2., -20., 12., Zh, p.fg, style.notice);
    }
    let buffer = BackBuffer::prepare(previous, c);
    s.panel_cache = cache;
    buffer
}
unsafe fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    BeginPaint(hwnd, &mut ps);
    present(hwnd);
    let _ = EndPaint(hwnd, &ps);
}
unsafe fn present(hwnd: HWND) {
    let widget = read(|s| s.widget == hwnd);
    let active = read(|s| {
        if widget {
            s.available
        } else {
            hwnd == s.panel && s.visible()
        }
    });
    if active {
        let buffer = edit(|s| {
            s.paint_counts[usize::from(!widget)] += 1;
            render(s, widget)
        });
        // Submit without borrowing the window state. Win32 can re-enter proc().
        let result = buffer.and_then(|buffer| {
            let alpha = if widget {
                255
            } else {
                read(|s| s.ui.panel_alpha())
            };
            let result = present_surface(hwnd, buffer.dc, buffer.size, alpha);
            edit(|s| s.buffers[usize::from(!widget)] = Some(buffer));
            result
        });
        let ok = result.is_ok();
        let changed = edit(|s| {
            let last = if widget {
                &mut s.widget_surface_ok
            } else {
                &mut s.panel_surface_ok
            };
            last.replace(ok) != Some(ok)
        });
        if changed {
            diagnose::log(format!(
                "{} surface submitted={} error={:?}",
                if widget { "capsule" } else { "panel" },
                ok,
                result.err().map(|e| e.code())
            ));
        }
    }
}
// GDI+ draws premultiplied BGRA into a top-down bitmap. Publish it as-is,
// including antialiased corners and the soft popup shadow.
struct BackBuffer {
    size: SIZE,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    dc: HDC,
    bits: *mut u8,
}
impl BackBuffer {
    fn prepare(previous: Option<Self>, c: &Canvas) -> windows::core::Result<Self> {
        c.flush();
        let size = SIZE { cx: c.w, cy: c.h };
        let buffer = match previous {
            Some(buffer) if buffer.size == size => buffer,
            _ => unsafe { Self::allocate(size)? },
        };
        unsafe { std::ptr::copy_nonoverlapping(c.bytes.as_ptr(), buffer.bits, c.bytes.len()) };
        Ok(buffer)
    }
    unsafe fn allocate(size: SIZE) -> windows::core::Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.cx,
                biHeight: -size.cy,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            let _ = DeleteObject(bitmap);
            return Err(windows::core::Error::from_win32());
        }
        let old = SelectObject(dc, bitmap);
        let buffer = Self {
            size,
            bitmap,
            old,
            dc,
            bits: bits.cast(),
        };
        if old.is_invalid() {
            return Err(windows::core::Error::from_win32());
        }
        Ok(buffer)
    }
}
impl Drop for BackBuffer {
    fn drop(&mut self) {
        unsafe {
            if !self.old.is_invalid() {
                SelectObject(self.dc, self.old);
            }
            let _ = DeleteObject(self.bitmap);
            let _ = DeleteDC(self.dc);
        }
    }
}
unsafe fn present_surface(
    hwnd: HWND,
    source: HDC,
    size: SIZE,
    opacity: u8,
) -> windows::core::Result<()> {
    let alpha = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: opacity,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    UpdateLayeredWindow(
        hwnd,
        None,
        None,
        Some(&size),
        source,
        Some(&POINT::default()),
        COLORREF(0),
        Some(&alpha),
        ULW_ALPHA,
    )
}

fn point(lp: LPARAM) -> POINT {
    POINT {
        x: lp.0 as i16 as i32,
        y: (lp.0 >> 16) as i16 as i32,
    }
}
unsafe fn pointer(hwnd: HWND, lp: LPARAM) -> (Target, f32, f32) {
    let mut pt = point(lp);
    let _ = ClientToScreen(hwnd, &mut pt);
    read(|s| {
        let k = s.factor();
        let id = if hwnd == s.widget {
            if inside(pt, s.widget_rect) {
                Target::Widget
            } else {
                Target::Nothing
            }
        } else {
            s.ui.product_hit(
                (pt.x - s.panel_bounds.left) as f32 / k,
                (pt.y - s.panel_bounds.top) as f32 / k,
                &s.data(),
            )
        };
        (id, pt.x as f32 / k, pt.y as f32 / k)
    })
}
fn traverse(reverse: bool) {
    edit(|s| {
        use Target::*;
        let mut items = if s.ui.style.settings {
            vec![Back, Theme(0), Theme(1), Theme(2), Reduce, Home]
        } else {
            vec![Refresh, Settings, Flip, Return]
        };
        if s.ui.style.system_reduced {
            items.retain(|t| *t != Reduce);
        }
        if !s.data().switchable() {
            items.retain(|t| *t != Flip);
        }
        if reverse {
            items.reverse();
        }
        let index = items
            .iter()
            .position(|t| *t == s.ui.style.focus)
            .map_or(0, |i| (i + 1) % items.len());
        s.ui.style.focus = items[index];
    });
}
unsafe fn key_down(hwnd: HWND, key: usize) {
    let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
    let demo = read(|s| s.runtime.is_none());
    match key {
        27 => {
            let was = read(|s| s.ui.open);
            let req = input(|ui, d| ui.escape(d));
            if GetCapture() == hwnd {
                let _ = ReleaseCapture();
            }
            handle(req, Target::Nothing, was);
        }
        9 => {
            traverse(shift);
            invalidate();
        }
        13 | 32 => {
            let id = read(|s| s.ui.style.focus);
            if id != Target::Nothing {
                activate(id);
            }
        }
        37 | 39 if !read(|s| s.ui.style.settings) => {
            input(|ui, d| ui.wheel(if key == 37 { 120 } else { -120 }, d));
            invalidate();
        }
        82 => activate(Target::Refresh),
        188 => open_settings(),
        49..=57 if demo => scene(key - 49),
        48 if demo => scene(9),
        83 if demo => scene(10),
        81 if demo => cycle_demo_quota(shift),
        _ => {}
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if !ready() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let widget = read(|s| hwnd == s.widget);
    let host = read(|s| hwnd == s.host);
    if host && msg != 0 && msg == read(|s| s.taskbar_created) {
        tray_icon::sync(
            hwnd,
            Some(&tray_icon::TrayIconData {
                tooltip: "智量 IntelliQ · 右键打开设置 / 退出".into(),
            }),
        );
        read(|s| s.layout.refresh());
        return LRESULT(0);
    }
    match msg {
        LAYOUT_READY if host => {
            if let Ok(snapshot) = edit(|s| s.layout.result.try_recv()) {
                edit(|s| {
                    s.layout.latest = snapshot;
                    s.layout.received = Instant::now();
                });
                if !read(|s| s.menu_open) {
                    position();
                }
            }
            return LRESULT(0);
        }
        CODEX_ACTIVATED if host => {
            edit(|s| s.activation_pending = false);
            if wp.0 == 0 {
                if !read(|s| s.ui.open) {
                    toggle_panel_with_read(false);
                }
                edit(|s| s.ui.notice("无法唤起 Codex，请从任务栏打开"));
                invalidate();
            }
            return LRESULT(0);
        }
        OPEN_EXISTING if host || widget => {
            position_panel(read(|s| s.panel));
            if !read(|s| s.ui.open) {
                toggle_panel();
            } else {
                let _ = SetForegroundWindow(read(|s| s.panel));
            }
            return LRESULT(0);
        }
        WM_TIMER if host && wp.0 == TIMER_DATA => {
            update_live();
            return LRESULT(0);
        }
        NEXT_FRAME if host => {
            edit(|s| s.frames.waiting = false);
            if read(|s| s.ui.animating()) {
                animate();
            }
            return LRESULT(0);
        }
        WM_TIMER if host && wp.0 == TIMER_ANIMATION => {
            if read(|s| s.frame_ms != 0) {
                animate();
            }
            return LRESULT(0);
        }
        WM_TIMER if host && wp.0 == TIMER_LAYOUT_RETRY => {
            let _ = KillTimer(hwnd, TIMER_LAYOUT_RETRY);
            if !read(|s| s.menu_open) {
                read(|s| s.layout.refresh());
            }
            return LRESULT(0);
        }
        WM_TIMER if host && wp.0 == TIMER_LAYOUT => {
            ensure_tray();
            if !read(|s| s.menu_open) {
                edit(|s| s.layout_retries = 0);
                read(|s| s.layout.refresh());
                if read(|s| s.layout.received.elapsed() > Duration::from_secs(5)) {
                    edit(|s| {
                        s.layout.latest = None;
                        s.layout_retries = 3;
                    });
                    position();
                }
            }
            diagnose::log(read(|s| {
                format!(
                    "idle-check frame_ms={} paints={:?}",
                    s.frame_ms, s.paint_counts
                )
            }));
            return LRESULT(0);
        }
        WM_TIMER if host && wp.0 == TIMER_DISMISS => {
            // Check outside clicks even on non-activating taskbar/system surfaces.
            if read(|s| s.ui.open && !s.menu_open && s.ui.drag == Drag::Idle)
                && GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0
            {
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                if !read(|s| inside(pt, s.panel_bounds) || s.available && inside(pt, s.widget_rect))
                {
                    close_panel();
                }
            }
            return LRESULT(0);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            paint(hwnd);
            return LRESULT(0);
        }
        WM_NCHITTEST if !host && !widget && !read(|s| inside(point(lp), s.panel_bounds)) => {
            return LRESULT(HTTRANSPARENT as isize)
        }
        WM_SETCURSOR if !host && read(|s| s.ui.style.hover != Target::Nothing) => {
            SetCursor(LoadCursorW(None, IDC_HAND).unwrap_or_default());
            return LRESULT(1);
        }
        WM_LBUTTONDOWN if !host => {
            let (id, x, y) = pointer(hwnd, lp);
            clock();
            if widget {
                edit(|s| s.ui.offset = s.widget_rect.left as f32 / s.factor());
            }
            edit(|s| s.ui.down(id, x, y));
            let _ = SetCapture(hwnd);
            invalidate();
            return LRESULT(0);
        }
        WM_MOUSEMOVE if !host => {
            let (id, x, y) = pointer(hwnd, lp);
            let mut tr = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                ..Default::default()
            };
            let _ = TrackMouseEvent(&mut tr);
            let (moving, changed) = edit(|s| {
                let previous = (s.ui.drag, s.ui.lift, s.ui.style.hover);
                s.ui.style.hover = id;
                s.ui.motion(x, y, f32::MAX);
                let moving = s.ui.drag == Drag::Move;
                if moving {
                    s.preferred_x = Some((s.ui.offset * s.factor()).round() as i32);
                }
                (moving, previous != (s.ui.drag, s.ui.lift, s.ui.style.hover))
            });
            if moving {
                position();
            }
            if changed {
                invalidate();
            }
            return LRESULT(0);
        }
        WM_MOUSELEAVE if !host => {
            if read(|s| s.ui.style.hover != Target::Nothing) {
                edit(|s| s.ui.style.hover = Target::Nothing);
                invalidate();
            }
            return LRESULT(0);
        }
        WM_LBUTTONUP if !host => {
            let (id, x, y) = pointer(hwnd, lp);
            // A fast lift can release before the final coalesced mouse move arrives.
            if widget && read(|s| matches!(s.ui.drag, Drag::Start | Drag::Peek)) {
                edit(|s| s.ui.motion(x, y, f32::MAX));
            }
            let (was, press, moving) =
                read(|s| (s.ui.open, s.ui.style.press, s.ui.drag == Drag::Move));
            clock();
            let req = input(|ui, d| ui.up(id, d));
            if GetCapture() == hwnd {
                let _ = ReleaseCapture();
            }
            if moving {
                persist_settings();
            }
            let target = if id == press && !moving {
                id
            } else {
                Target::Nothing
            };
            handle(req, target, was);
            return LRESULT(0);
        }
        WM_CAPTURECHANGED | WM_CANCELMODE if !host => {
            if read(|s| s.ui.style.press != Target::Nothing || s.ui.drag != Drag::Idle) {
                edit(|s| s.ui.cancel());
                invalidate();
            }
        }
        WM_MOUSEWHEEL if !host => {
            clock();
            input(|ui, d| ui.wheel((wp.0 >> 16) as i16 as i32, d));
            invalidate();
            return LRESULT(0);
        }
        WM_RBUTTONUP if widget => {
            open_settings();
            return LRESULT(0);
        }
        WM_KEYDOWN if !host => {
            key_down(hwnd, wp.0);
            return LRESULT(0);
        }
        WM_ACTIVATE
            if !widget
                && !host
                && !read(|s| s.menu_open)
                && wp.0 & 0xffff == WA_INACTIVE as usize =>
        {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            if !inside(pt, read(|s| s.widget_rect)) {
                close_panel();
            }
        }
        WM_SETFOCUS | WM_KILLFOCUS => {
            invalidate();
        }
        WM_SETTINGCHANGE => {
            let system = motion_disabled();
            let light = !theme::is_dark_mode();
            edit(|s| {
                s.ui.style.system_reduced = system;
                if s.ui.style.theme == 0 {
                    s.ui.style.light = light;
                }
            });
            read(|s| s.layout.refresh());
            invalidate();
        }
        WM_POWERBROADCAST if host => {
            if wp.0 == 4 {
                close_panel();
                edit(|s| {
                    s.suspended = true;
                    s.available = false;
                    s.layout.latest = None;
                });
                let _ = ShowWindow(read(|s| s.widget), SW_HIDE);
                sync_animation_timers();
                diagnose::log("power suspend");
            } else if matches!(wp.0, 7 | 18) {
                edit(|s| s.suspended = false);
                read(|s| {
                    s.layout.refresh();
                    if let Some(r) = &s.runtime {
                        r.refresh();
                    }
                });
                update_live();
                diagnose::log("power resume refresh_requested");
            }
            return LRESULT(1);
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            read(|s| s.layout.refresh());
            invalidate();
        }
        native::WM_APP_TRAY => {
            match tray_icon::handle_message(lp) {
                tray_icon::TrayAction::ToggleWidget => toggle_panel(),
                tray_icon::TrayAction::ShowContextMenu => context_menu(hwnd, true),
                _ => {}
            }
            return LRESULT(0);
        }
        WM_CLOSE => {
            if widget || host {
                let _ = DestroyWindow(read(|s| s.host));
            } else {
                close_panel();
            }
            return LRESULT(0);
        }
        WM_DESTROY if widget => {
            // Explorer may destroy its embedded widget. The independent host
            // keeps sources, tray and layout recovery alive.
            edit(|s| {
                s.widget = HWND::default();
                s.available = false;
                s.ui.cancel();
            });

            sync_animation_timers();
            diagnose::log("taskbar widget destroyed; awaiting reattach");
            return LRESULT(0);
        }
        WM_DESTROY if host => {
            HOST_WINDOW.store(0, Ordering::Relaxed);
            persist_settings();
            for id in [
                TIMER_LAYOUT,
                TIMER_LAYOUT_RETRY,
                TIMER_ANIMATION,
                TIMER_DATA,
                TIMER_DISMISS,
            ] {
                let _ = KillTimer(hwnd, id);
            }
            diagnose::log("lifecycle normal_exit timers_stopped sources_cancelled");
            edit(|s| {
                s.runtime.take();
            });
            tray_icon::remove_all(hwnd);
            let (widget, panel) = read(|s| (s.widget, s.panel));
            if IsWindow(widget).as_bool() {
                let _ = DestroyWindow(widget);
            }
            let _ = DestroyWindow(panel);
            PostQuitMessage(0);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}
fn inside(p: POINT, r: RECT) -> bool {
    p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
}

pub fn run(args: &[String]) {
    let is_demo = args.iter().any(|a| a == "--demo");
    unsafe {
        let class = if is_demo {
            w!("IntelliQDemo")
        } else {
            w!("IntelliQProduction")
        };
        let title = if is_demo {
            w!("智量 IntelliQ · 模拟任务")
        } else {
            w!("智量 IntelliQ · 真实数据")
        };
        let host_title = if is_demo {
            w!("智量 IntelliQ · 演示控制")
        } else {
            w!("智量 IntelliQ · 运行控制")
        };
        if let Ok(existing) = FindWindowW(class, host_title).or_else(|_| FindWindowW(class, title))
        {
            if args.iter().any(|a| a == "--exit") {
                let _ = PostMessageW(existing, WM_CLOSE, WPARAM(0), LPARAM(0));
            } else if args.iter().any(|a| a == "--open-panel") {
                let _ = PostMessageW(existing, OPEN_EXISTING, WPARAM(0), LPARAM(0));
            }
            return;
        }
        if args.iter().any(|a| a == "--exit") {
            return;
        }
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let Ok(mutex) = CreateMutexW(
            None,
            false,
            if is_demo {
                w!("Local\\IntelliQDemo")
            } else {
                w!("Local\\IntelliQProduction")
            },
        ) else {
            return;
        };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(mutex);
            return;
        }
        let _engine = Engine::start();
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance.into(),
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let host = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class,
            host_title,
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            instance,
            None,
        )
        .expect("create presentation host");
        let widget = create_taskbar_widget(is_demo).expect("create taskbar widget");
        let panel = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED,
            class,
            if is_demo {
                w!("智量 IntelliQ · 演示详情")
            } else {
                w!("智量 IntelliQ · 详情")
            },
            WS_POPUP,
            0,
            0,
            W as i32,
            H as i32,
            None, // A hidden taskbar widget must not hide the fallback details window.
            None,
            instance,
            None,
        )
        .expect("create details panel");
        let selected = if is_demo {
            args.windows(2)
                .find(|a| a[0] == "--scene")
                .and_then(|a| SCENE_ARGS.iter().position(|s| *s == a[1]))
                .unwrap_or(0)
        } else {
            8
        };
        let (saved, settings_writable) = crate::settings::load(&crate::settings::path(is_demo));
        let mut ui = Input::new();
        ui.open = false;
        ui.fraction = 0.;
        ui.style.theme = saved.theme;
        ui.style.light = match saved.theme {
            1 => false,
            2 => true,
            _ => !theme::is_dark_mode(),
        };
        ui.style.reduced = saved.reduced || args.iter().any(|a| a == "--reduced-motion");
        ui.style.system_reduced = motion_disabled();
        ui.double_delay = GetDoubleClickTime().min(DOUBLE_CLICK_LIMIT_MS) as f32 / 1000.;
        STATE.with(|s| {
            *s.borrow_mut() = Some(State {
                host,
                widget,
                panel,
                runtime: if is_demo {
                    None
                } else {
                    Some(crate::production::Runtime::start())
                },
                live: if is_demo {
                    None
                } else {
                    Some(crate::production::initial_view())
                },
                dpi: GetDpiForSystem().max(96),
                ui,
                settings_writable,
                tray_only: args.iter().any(|a| a == "--tray-only"),
                suspended: false,
                scene: selected,
                quota_index: 0,
                seen: false,
                start: Instant::now(),
                preferred_x: saved.preferred_x,
                widget_rect: RECT::default(),
                taskbar: RECT::default(),
                gaps: Vec::new(),
                panel_bounds: RECT::default(),
                panel_cache: PanelCache::default(),
                buffers: [None, None],
                frames: FrameClock::start(host),
                frame_ms: 0,
                dismiss_timer: false,
                paint_counts: [0, 0],
                widget_surface_ok: None,
                panel_surface_ok: None,

                available: false,
                menu_open: false,
                layout_retries: 0,
                activation_pending: false,
                positioning: false,
                layout: LayoutProbe::start(host),
                taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
                tray_ready: None,
            })
        });
        HOST_WINDOW.store(host.0 as isize, Ordering::Relaxed);
        tray_icon::sync(
            host,
            Some(&tray_icon::TrayIconData {
                tooltip: "智量 IntelliQ · 右键打开设置 / 退出".into(),
            }),
        );
        if !is_demo {
            update_live();
            SetTimer(host, TIMER_DATA, 500, None);
        }
        read(|s| s.layout.refresh());
        diagnose::log(read(|s| {
            format!(
                "presentation demo={} dpi={} widget={:?} free_gaps={:?}",
                is_demo, s.dpi, s.widget_rect, s.gaps
            )
        }));
        SetTimer(host, TIMER_LAYOUT, 2000, None);
        if args.iter().any(|a| a == "--open-panel") {
            toggle_panel();
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        STATE.with(|s| s.borrow_mut().take());
        let _ = CloseHandle(mutex);
        CoUninitialize();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn export_review_frames() {
        let Some(root) = std::env::var_os("INTELLIQ_TEST_FRAMES") else {
            return;
        };
        std::fs::create_dir_all(&root).unwrap();
        let _engine = Engine::start();
        for dpi in [100, 125, 150, 200] {
            let k = dpi as f32 / 100.;
            for (j, mode) in ["dark", "light"].iter().enumerate() {
                let style = crate::intelliq::model::Style {
                    light: j == 1,
                    time: 0.58,
                    turn: j as f32,
                    ..Default::default()
                };
                for (scene, prefix) in [
                    (j, format!("{mode}-{dpi}")),
                    (12, format!("pro-{mode}-{dpi}")),
                ] {
                    let data = fixture(scene, false);
                    for (piece, w, h) in [("bar", BAR_W, BAR_H), ("panel", W, H)] {
                        let c = Canvas::new((w * k).round() as i32, (h * k).round() as i32, k);
                        if piece == "bar" {
                            surface::bar(&c, &data, &style, 0.);
                        } else {
                            surface::panel(&c, &data, &style);
                        }
                        c.png(
                            std::path::Path::new(&root)
                                .join(format!("{prefix}-{piece}.png"))
                                .to_str()
                                .unwrap(),
                        );
                    }
                }
            }
        }
    }
    #[test]
    #[ignore = "requires a running formal monitor and Explorer tray registration"]
    fn live_tray_registered_after_shell_restart() {
        use super::*;
        use windows::Win32::UI::Shell::{Shell_NotifyIconGetRect, NOTIFYICONIDENTIFIER};
        unsafe {
            let host =
                FindWindowW(w!("IntelliQProduction"), w!("智量 IntelliQ · 运行控制")).unwrap();
            let identifier = NOTIFYICONIDENTIFIER {
                cbSize: std::mem::size_of::<NOTIFYICONIDENTIFIER>() as u32,
                hWnd: host,
                uID: 1,
                ..Default::default()
            };
            let rect = Shell_NotifyIconGetRect(&identifier)
                .expect("Explorer must know the tray icon after restart");
            assert!(rect.right > rect.left && rect.bottom > rect.top);
            println!("explorer_tray_registration=true nonempty_icon_bounds=true");
        }
    }

    #[test]
    #[ignore = "temporarily toggles the actual Windows taskbar auto-hide setting, then restores it"]
    fn live_autohide_tray_fallback() {
        use super::*;
        use windows::Win32::UI::Shell::{SHAppBarMessage, ABM_GETSTATE, ABM_SETSTATE, APPBARDATA};
        struct Restore(usize);
        impl Drop for Restore {
            fn drop(&mut self) {
                unsafe {
                    let mut data = APPBARDATA {
                        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
                        lParam: LPARAM(self.0 as isize),
                        ..Default::default()
                    };
                    SHAppBarMessage(ABM_SETSTATE, &mut data);
                }
            }
        }
        unsafe {
            let host =
                FindWindowW(w!("IntelliQProduction"), w!("智量 IntelliQ · 运行控制")).unwrap();
            let bar = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()).unwrap();
            let widget = FindWindowExW(
                bar,
                None,
                w!("IntelliQProduction"),
                w!("智量 IntelliQ · 真实数据"),
            )
            .unwrap();
            let mut data = APPBARDATA {
                cbSize: std::mem::size_of::<APPBARDATA>() as u32,
                ..Default::default()
            };
            let original = SHAppBarMessage(ABM_GETSTATE, &mut data);
            assert_eq!(
                original & 1,
                0,
                "this test requires auto-hide initially disabled"
            );
            let restore = Restore(original);
            data.lParam = LPARAM((original | 1) as isize);
            SHAppBarMessage(ABM_SETSTATE, &mut data);
            std::thread::sleep(Duration::from_secs(6));
            assert_ne!(SHAppBarMessage(ABM_GETSTATE, &mut data) & 1, 0);
            assert!(
                !IsWindowVisible(widget).as_bool(),
                "auto-hide must use tray fallback"
            );
            PostMessageW(host, OPEN_EXISTING, WPARAM(0), LPARAM(0)).unwrap();
            std::thread::sleep(Duration::from_secs(1));
            let panel = FindWindowW(w!("IntelliQProduction"), w!("智量 IntelliQ · 详情")).unwrap();
            assert!(IsWindowVisible(panel).as_bool());
            assert_eq!(
                GetWindowLongPtrW(panel, GWL_EXSTYLE) & WS_EX_APPWINDOW.0 as isize,
                0
            );
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            GetMonitorInfoW(
                MonitorFromWindow(panel, MONITOR_DEFAULTTOPRIMARY),
                &mut info,
            )
            .ok()
            .unwrap();
            let rect = native::get_window_rect_safe(panel).unwrap();
            assert!(
                rect.left >= info.rcWork.left
                    && rect.right <= info.rcWork.right
                    && rect.top >= info.rcWork.top
                    && rect.bottom <= info.rcWork.bottom
            );
            PostMessageW(panel, WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap();
            drop(restore);
            std::thread::sleep(Duration::from_secs(5));
            assert_eq!(SHAppBarMessage(ABM_GETSTATE, &mut data), original);
            assert!(IsWindowVisible(widget).as_bool());
            println!("actual_autohide_fallback=true details_in_work_area=true no_taskbar_app_icon=true setting_restored=true");
        }
    }

    #[test]
    #[ignore = "requires a running monitor; synthetic power/display messages, not physical sleep or DPI change"]
    fn live_power_and_display_recovery() {
        use super::*;
        unsafe {
            let host =
                FindWindowW(w!("IntelliQProduction"), w!("智量 IntelliQ · 运行控制")).unwrap();
            let bar = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()).unwrap();
            let widget = FindWindowExW(
                bar,
                None,
                w!("IntelliQProduction"),
                w!("智量 IntelliQ · 真实数据"),
            )
            .unwrap();
            let send = |message, value| {
                assert_ne!(
                    SendMessageTimeoutW(
                        host,
                        message,
                        WPARAM(value),
                        LPARAM(0),
                        SMTO_ABORTIFHUNG,
                        1000,
                        None
                    )
                    .0,
                    0
                );
            };
            send(WM_POWERBROADCAST, 4);
            std::thread::sleep(Duration::from_secs(3));
            let stayed_hidden = !IsWindowVisible(widget).as_bool();
            // Always resume even when the assertion is about to fail.
            send(WM_POWERBROADCAST, 18);
            send(WM_DISPLAYCHANGE, 0);
            let suggested = native::get_window_rect_safe(widget).unwrap();
            let dpi = GetDpiForWindow(widget) as usize;
            assert_ne!(
                SendMessageTimeoutW(
                    host,
                    WM_DPICHANGED,
                    WPARAM(dpi | (dpi << 16)),
                    LPARAM(&suggested as *const RECT as isize),
                    SMTO_ABORTIFHUNG,
                    1000,
                    None
                )
                .0,
                0
            );
            std::thread::sleep(Duration::from_secs(5));
            assert!(
                stayed_hidden,
                "layout polling must not unhide a suspended widget"
            );
            assert!(IsWindowVisible(widget).as_bool());
            send(WM_NULL, 0);
            println!("synthetic_suspend_hidden=true resume_visible=true display_notifications_responsive=true dpi={}", GetDpiForWindow(widget));
        }
    }
    #[test]
    #[ignore = "creates temporary native windows to verify taskbar child layering"]
    fn native_widget_follows_taskbar_without_topmost_fighting() {
        use super::*;
        struct Windows(Vec<HWND>);
        impl Drop for Windows {
            fn drop(&mut self) {
                for hwnd in self.0.iter().rev() {
                    unsafe {
                        let _ = DestroyWindow(*hwnd);
                    }
                }
            }
        }
        unsafe {
            unsafe extern "system" fn test_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
                DefWindowProcW(h, m, w, l)
            }
            let class = w!("CodexEmbeddedRegression");
            let instance: HINSTANCE = GetModuleHandleW(None).unwrap().into();
            assert_ne!(
                RegisterClassW(&WNDCLASSW {
                    lpfnWndProc: Some(test_proc),
                    hInstance: instance,
                    lpszClassName: class,
                    ..Default::default()
                }),
                0
            );
            let mut owned = Windows(vec![]);
            for index in 0..4 {
                // Model an already topmost Explorer taskbar. Its embedded child
                // must remain non-topmost even when the parent is raised.
                let layer = if index == 0 || index == 2 {
                    WS_EX_TOPMOST
                } else {
                    WINDOW_EX_STYLE(0)
                };
                owned.0.push(
                    CreateWindowExW(
                        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | layer,
                        class,
                        w!("Embedding regression"),
                        WS_POPUP,
                        16,
                        16,
                        160,
                        80,
                        None,
                        None,
                        instance,
                        None,
                    )
                    .unwrap(),
                );
            }
            let [bar, widget, other, host] = owned.0[..] else {
                unreachable!()
            };
            assert!(attach_taskbar_widget(widget, bar));
            assert_eq!(GetParent(widget).unwrap(), bar);
            assert_ne!(
                GetWindowLongPtrW(widget, GWL_STYLE) & WS_CHILD.0 as isize,
                0
            );
            assert_eq!(
                GetWindowLongPtrW(widget, GWL_STYLE) & WS_POPUP.0 as isize,
                0
            );
            assert_eq!(
                GetWindowLongPtrW(widget, GWL_EXSTYLE) & WS_EX_TOPMOST.0 as isize,
                0
            );
            let _ = ShowWindow(bar, SW_SHOWNOACTIVATE);
            let rect = RECT {
                left: 32,
                top: 32,
                right: 112,
                bottom: 64,
            };
            move_taskbar_widget(widget, rect, true);
            assert_eq!(native::get_window_rect_safe(widget), Some(rect));
            let ex_style = GetWindowLongPtrW(widget, GWL_EXSTYLE);
            SetWindowLongPtrW(widget, GWL_EXSTYLE, ex_style | WS_EX_LAYERED.0 as isize);
            let screen = GetDC(None);
            let surface = CreateCompatibleDC(screen);
            let mut pixels = std::ptr::null_mut();
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: 80,
                    biHeight: -32,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let bitmap =
                CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut pixels, None, 0).unwrap();
            std::ptr::write_bytes(pixels as *mut u8, 255, 80 * 32 * 4);
            let previous_bitmap = SelectObject(surface, bitmap);
            let size = SIZE { cx: 80, cy: 32 };
            present_surface(widget, surface, size, 255).unwrap();
            // Mixing the former attributes-based redirection with explicit
            // submission is rejected by Windows; the capsule must use one path.
            SetLayeredWindowAttributes(widget, COLORREF(0), 255, LWA_ALPHA).unwrap();
            assert!(present_surface(widget, surface, size, 255).is_err());
            SetWindowLongPtrW(widget, GWL_EXSTYLE, ex_style);
            SetWindowLongPtrW(widget, GWL_EXSTYLE, ex_style | WS_EX_LAYERED.0 as isize);
            present_surface(widget, surface, size, 255).unwrap();
            for _ in 0..10 {
                SetWindowPos(
                    bar,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                )
                .unwrap();
                present_surface(widget, surface, size, 255).unwrap();
                assert_eq!(WindowFromPoint(POINT { x: 48, y: 48 }), widget);
            }
            SelectObject(surface, previous_bitmap);
            let _ = DeleteObject(bitmap);
            let _ = DeleteDC(surface);
            ReleaseDC(None, screen);
            // Other top-level surfaces can naturally cover the entire taskbar
            // group; the widget never raises itself over them.
            SetWindowPos(
                other,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
            .unwrap();
            assert_eq!(WindowFromPoint(POINT { x: 48, y: 48 }), other);
            DestroyWindow(bar).unwrap();
            assert!(!IsWindow(widget).as_bool());
            assert!(IsWindow(host).as_bool()); // controller survives Explorer
            drop(owned);
            let _ = UnregisterClassW(class, instance);
        }
    }

    #[test]
    #[ignore = "requires the running formal monitor attached to the real taskbar"]
    fn live_taskbar_widget_remains_responsive() {
        use super::*;
        unsafe {
            let bar = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()).unwrap();
            // Prefer the production instance; a parallel tray-only demo has no
            // attached child and must not redirect this formal-mode regression.
            let demo =
                FindWindowW(w!("IntelliQProduction"), w!("智量 IntelliQ · 运行控制")).is_err();
            let class = if demo {
                w!("IntelliQDemo")
            } else {
                w!("IntelliQProduction")
            };
            let title = if demo {
                w!("智量 IntelliQ · 模拟任务")
            } else {
                w!("智量 IntelliQ · 真实数据")
            };
            let widget = FindWindowExW(bar, None, class, title).unwrap();
            assert!(IsWindowVisible(widget).as_bool());
            assert_eq!(GetParent(widget).unwrap(), bar);
            assert_ne!(
                GetWindowLongPtrW(widget, GWL_STYLE) & WS_CHILD.0 as isize,
                0
            );
            let host = FindWindowW(
                class,
                if demo {
                    w!("智量 IntelliQ · 演示控制")
                } else {
                    w!("智量 IntelliQ · 运行控制")
                },
            )
            .unwrap();
            let rect = native::get_window_rect_safe(widget).unwrap();
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let (_, verified_gaps, dpi) = taskbar_space().expect("live taskbar safe-space probe");
            assert!(
                verified_gaps
                    .iter()
                    .any(|&(a, b)| rect.left >= a && rect.right <= b),
                "live widget must fit entirely inside a freshly verified safe gap"
            );
            CoUninitialize();
            println!(
                "live_safe_gap=true dpi={dpi} widget_width={}",
                rect.right - rect.left
            );
            assert_eq!(
                WindowFromPoint(POINT {
                    x: (rect.left + rect.right) / 2,
                    y: (rect.top + rect.bottom) / 2,
                }),
                widget,
                "capsule is covered at its center"
            );
            for _ in 0..60 {
                assert_eq!(
                    FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()).unwrap(),
                    bar
                );
                assert!(IsWindowVisible(widget).as_bool());
                assert_eq!(
                    WindowFromPoint(POINT {
                        x: (rect.left + rect.right) / 2,
                        y: (rect.top + rect.bottom) / 2,
                    }),
                    widget,
                    "capsule became covered during the observation"
                );
                assert_ne!(
                    SendMessageTimeoutW(
                        host,
                        WM_NULL,
                        WPARAM(0),
                        LPARAM(0),
                        SMTO_ABORTIFHUNG,
                        500,
                        None,
                    )
                    .0,
                    0,
                    "window thread blocked during background layout scans"
                );
                std::thread::sleep(Duration::from_millis(500));
            }
            println!("layered_child=true; independent_host=true; responsive_30s=true");
        }
    }
    #[test]
    #[ignore = "asks the registered running Codex app to activate; does not verify page input"]
    fn live_codex_registered_activation() {
        use super::*;
        unsafe extern "system" fn find(hwnd: HWND, param: LPARAM) -> BOOL {
            if let Some(id) = codex_app_id(hwnd) {
                *(param.0 as *mut Option<Vec<u16>>) = Some(id);
                return BOOL(0);
            }
            BOOL(1)
        }
        unsafe {
            let mut id: Option<Vec<u16>> = None;
            let _ = EnumWindows(Some(find), LPARAM(&mut id as *mut _ as isize));
            let id = id.expect("running registered Codex app required");
            let pid = activate_codex_app(&id).expect("Windows application activation");
            assert_ne!(pid, 0);
            println!("registered_activation_accepted=true; input_ready=unverified");
        }
    }
    #[test]
    #[ignore = "shows and restores a temporary native window on the interactive desktop"]
    fn native_restore_does_not_force_show_hidden_windows() {
        use super::*;
        struct Window(HWND);
        impl Drop for Window {
            fn drop(&mut self) {
                unsafe {
                    let _ = DestroyWindow(self.0);
                }
            }
        }
        unsafe {
            let window = Window(
                CreateWindowExW(
                    WS_EX_TOOLWINDOW,
                    w!("STATIC"),
                    w!("Activation regression"),
                    WS_OVERLAPPEDWINDOW,
                    16,
                    16,
                    160,
                    80,
                    None,
                    None,
                    None,
                    None,
                )
                .unwrap(),
            );
            let hwnd = window.0;
            assert!(!IsWindowVisible(hwnd).as_bool());
            let activated = reveal_codex_window(hwnd);
            assert!(!activated);
            assert!(!IsWindowVisible(hwnd).as_bool());
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let activated = reveal_codex_window(hwnd);
            assert!(IsWindowVisible(hwnd).as_bool());
            assert!(!IsIconic(hwnd).as_bool());
            assert_eq!(activated, GetForegroundWindow() == hwnd);
            let _ = ShowWindow(hwnd, SW_MINIMIZE);
            assert!(IsIconic(hwnd).as_bool());
            let _ = reveal_codex_window(hwnd);
            assert!(!IsIconic(hwnd).as_bool());
            assert!(IsWindowVisible(hwnd).as_bool());
            // Already displayed windows keep their geometry when raised.
            let before = native::get_window_rect_safe(hwnd);
            let _ = reveal_codex_window(hwnd);
            assert_eq!(native::get_window_rect_safe(hwnd), before);
        }
    }
    #[test]
    fn identifies_codex_package_without_matching_chatgpt() {
        assert!(is_codex_path(
            r"C:\Program Files\WindowsApps\OpenAI.Codex_26.915_x64__abc\app\ChatGPT.exe"
        ));
        assert!(!is_codex_path(
            r"C:\Program Files\WindowsApps\OpenAI.ChatGPT_26.915_x64__abc\app\ChatGPT.exe"
        ));
        assert!(!is_codex_path(r"C:\Apps\ChatGPT.exe"));
    }
    #[test]
    fn taskbar_never_overlaps_system_buttons() {
        let gaps = free_gaps(0, 1920, vec![(6, 158), (738, 1183), (1649, 1920)], 12);
        assert_eq!(choose_x(&gaps, WIDGET_W, None), Some(170));
        assert_eq!(choose_x(&gaps, WIDGET_W, Some(1600)), Some(1397));
        for p in -100..2100 {
            let x = choose_x(&gaps, WIDGET_W, Some(p)).unwrap();
            assert!(gaps.iter().any(|(a, b)| x >= *a && x + WIDGET_W <= *b));
        }
    }
    #[test]
    fn crowded_taskbar_falls_back_to_tray() {
        assert_eq!(
            choose_x(&free_gaps(0, 1000, vec![(0, 900)], 12), WIDGET_W, None),
            None
        );
    }
    #[test]
    fn negative_coordinates_and_scaled_widget() {
        assert_eq!(choose_x(&[(-1800, -900)], 420, Some(-950)), Some(-1320));
    }
}
