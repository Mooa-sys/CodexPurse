//! Shared native presentation. --demo selects offline fixtures; default uses real sources.
use crate::demo_motion::{
    glow, quota_particle, work_glow, work_opacity, work_schedule, PanelMotion, ValueMotion,
    WorkSchedule,
};
use crate::{diagnose, native_interop as native, theme, tray_icon};
use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant, SystemTime};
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

const PANEL_H: i32 = 552;
const DETAIL_H: i32 = 434;
const WIDGET_W: i32 = 240;
const DEMO_QUOTAS: [f64; 7] = [72., 40., 20., 5., 1., 0., 100.];
const TIMER_ANIMATION: usize = 50;
const TIMER_LAYOUT: usize = 51;
const TIMER_DISMISS: usize = 52;
const TIMER_WORK_WAKE: usize = 53;
const TIMER_SINGLE_CLICK: usize = 54;
const TIMER_DATA: usize = 55;
const TIMER_LAYOUT_RETRY: usize = 57;
const CODEX_ACTIVATED: u32 = WM_APP + 65;
const LAYOUT_READY: u32 = WM_APP + 66;
static HOST_WINDOW: AtomicIsize = AtomicIsize::new(0);
const OPEN_EXISTING: u32 = WM_APP + 63;
const DOUBLE_CLICK_LIMIT_MS: u32 = 250;
const SCENES: [&str; 11] = [
    "执行中",
    "待授权",
    "待回答",
    "本轮完成",
    "执行失败",
    "无任务",
    "连接中断",
    "已中断",
    "状态未知",
    "未登录",
    "数据过期",
];
const SCENE_ARGS: [&str; 11] = [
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
];

/// None is the separate, static quota view; result reminders end when viewed.
fn capsule_scene(scene: usize, seen: bool) -> Option<usize> {
    if scene == 5 || (seen && matches!(scene, 3 | 4 | 7)) {
        None
    } else {
        Some(scene)
    }
}
fn widget_schedule(scene: usize, seen: bool, seconds: f64, enabled: bool) -> WorkSchedule {
    if !enabled {
        return WorkSchedule::Idle;
    }
    match capsule_scene(scene, seen) {
        None => WorkSchedule::Idle,
        Some(0 | 3 | 8) => work_schedule(seconds, true),
        Some(_) => WorkSchedule::Frames,
    }
}

fn widget_opacity(scene: usize, seen: bool, seconds: f64, reduced: bool) -> f64 {
    match capsule_scene(scene, seen) {
        Some(0 | 3 | 8) => work_opacity(seconds, reduced),
        Some(_) => 1.0,
        None => 0.0,
    }
}
fn quota_effect_visible(
    scene: usize,
    seen: bool,
    seconds: f64,
    remaining: f64,
    enabled: bool,
) -> bool {
    enabled && remaining > 0.0 && widget_opacity(scene, seen, seconds, false) < 1.0
}
fn quota_effect_active(s: &State) -> bool {
    quota_effect_visible(
        s.scene,
        s.seen,
        s.start.elapsed().as_secs_f64(),
        s.quota_value.value(),
        s.available && !s.reduced && !s.system_reduced,
    )
}

struct State {
    host: HWND,
    widget: HWND,
    panel: HWND,
    runtime: Option<crate::production::Runtime>,
    live: Option<crate::production::View>,
    dpi: u32,
    dark: bool,
    theme_mode: u8,
    scene: usize,
    quota_index: usize,
    quota_value: ValueMotion,
    quota_width: ValueMotion,
    seen: bool,
    start: Instant,
    event_time: String,
    open: bool,
    settings: bool,
    reduced: bool,
    system_reduced: bool,
    drag: Option<(POINT, i32)>,
    moved: bool,
    click_deadline: Option<Instant>,
    preferred_x: Option<i32>,
    widget_rect: RECT,
    taskbar: RECT,
    gaps: Vec<(i32, i32)>,
    panel_motion: PanelMotion,
    frame_timer: bool,
    wake_timer: bool,
    paint_counts: [u64; 2],
    widget_surface_ok: Option<bool>,
    focus: usize,
    notice: String,
    available: bool,
    menu_open: bool,
    layout_retries: u8,
    activation_pending: bool,
    positioning: bool,
    layout: LayoutProbe,
    taskbar_created: u32,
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
fn rgb(v: u32) -> COLORREF {
    COLORREF(((v & 255) << 16) | (v & 0xff00) | ((v >> 16) & 255))
}
fn blend(a: u32, b: u32, t: f64) -> u32 {
    let t = t.clamp(0.0, 1.0);
    [16, 8, 0].iter().fold(0, |v, &n| {
        v | (((((a >> n) & 255) as f64 * (1.0 - t) + ((b >> n) & 255) as f64 * t).round() as u32)
            << n)
    })
}
fn quota_color(p: f64, dark: bool) -> u32 {
    let points = if dark {
        [
            (0., 0xea786c),
            (5., 0xea786c),
            (20., 0xe6a45f),
            (40., 0xdab66f),
            (60., 0xa2be80),
            (100., 0x7bc89f),
        ]
    } else {
        [
            (0., 0xbe3f36),
            (5., 0xbe3f36),
            (20., 0xa95715),
            (40., 0x8b6c22),
            (60., 0x5d752d),
            (100., 0x26764c),
        ]
    };
    let p = p.clamp(0., 100.);
    for pair in points.windows(2) {
        if p <= pair[1].0 {
            return blend(
                pair[0].1,
                pair[1].1,
                (p - pair[0].0) / (pair[1].0 - pair[0].0),
            );
        }
    }
    points[5].1
}
fn clock_text() -> String {
    native::system_time_to_local(SystemTime::now())
        .map(|t| format!("{:02}:{:02}:{:02}", t.wHour, t.wMinute, t.wSecond))
        .unwrap_or_else(|| "--:--:--".into())
}
fn quota_bar_width(remaining: f64) -> i32 {
    if remaining <= 0. {
        0
    } else {
        (110. * remaining.clamp(0., 100.) / 100.).round() as i32
    }
}
fn quota_bar_color(remaining: f64, dark: bool) -> u32 {
    let points = if dark {
        [
            (0., 0x8b4541),
            (5., 0x8b4541),
            (20., 0x985e31),
            (40., 0x8a713a),
            (72., 0x4f805f),
            (100., 0x417859),
        ]
    } else {
        [
            (0., 0xe7a9a2),
            (5., 0xe7a9a2),
            (20., 0xe8b890),
            (40., 0xdcc48c),
            (72., 0xa5cba4),
            (100., 0x92cda9),
        ]
    };
    let p = remaining.clamp(0., 100.);
    for pair in points.windows(2) {
        if p <= pair[1].0 {
            return blend(
                pair[0].1,
                pair[1].1,
                (p - pair[0].0) / (pair[1].0 - pair[0].0),
            );
        }
    }
    points[5].1
}
unsafe fn cycle_demo_quota(reverse: bool) {
    if read(|s| s.runtime.is_some()) {
        return;
    }
    edit(|s| {
        s.quota_index =
            (s.quota_index + if reverse { DEMO_QUOTAS.len() - 1 } else { 1 }) % DEMO_QUOTAS.len();
        let value = DEMO_QUOTAS[s.quota_index];
        let now = Instant::now();
        let reduced = s.reduced || s.system_reduced;
        s.quota_value.target(value, now, reduced);
        s.quota_width
            .target(quota_bar_width(value) as f64, now, reduced);
    });
    sync_animation_timers();
    invalidate();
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
unsafe fn round_window(hwnd: HWND, w: i32, h: i32, r: i32) {
    let region = CreateRoundRectRgn(0, 0, w + 1, h + 1, r, r);
    if SetWindowRgn(hwnd, region, true) == 0 {
        let _ = DeleteObject(region);
    }
}
unsafe fn create_taskbar_widget(is_demo: bool) -> windows::core::Result<HWND> {
    let previous = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null())
        .ok()
        .map(|bar| SetThreadDpiAwarenessContext(GetWindowDpiAwarenessContext(bar)));
    let created = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
        if is_demo {
            w!("CodexUsageDemo")
        } else {
            w!("CodexUsageProduction")
        },
        if is_demo {
            w!("Codex · 模拟任务")
        } else {
            w!("Codex · 真实数据")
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
unsafe fn position_inner() {
    let space = read(|s| s.layout.latest.clone());
    let (widget, panel, open) = read(|s| (s.widget, s.panel, s.open || s.panel_motion.active()));
    let Some((bar, gaps, dpi)) = space else {
        // Keep the last verified slot through at most three 150 ms transient
        // failures, only while the same taskbar geometry is still present.
        let hold = read(|s| s.available && s.layout_retries < 3)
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
        diagnose::log("taskbar attach failed; using tray fallback");
        return;
    }
    if !attached {
        diagnose::log("taskbar widget attached as layered child; no topmost polling");
        tray_icon::sync(
            read(|s| s.host),
            Some(&tray_icon::TrayIconData {
                tooltip: "Codex · 右键打开设置 / 退出".into(),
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
            round_window(widget, scale(WIDGET_W, dpi), scale(40, dpi), scale(40, dpi));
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
    let height = read(|s| if s.settings { PANEL_H } else { DETAIL_H });
    let (r, bar, dpi, available) = read(|s| (s.widget_rect, s.taskbar, s.dpi, s.available));
    // Details are always a tool popup, including --open-panel and tray fallback.
    // Expanding the widget must never create a second taskbar application icon.
    let style = GetWindowLongPtrW(panel, GWL_EXSTYLE);
    let next = (style | WS_EX_TOOLWINDOW.0 as isize) & !(WS_EX_APPWINDOW.0 as isize);
    if next != style {
        SetWindowLongPtrW(panel, GWL_EXSTYLE, next);
    }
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
    let x = if available {
        r.left
    } else {
        info.rcWork.right - scale(412, dpi)
    };
    let x = x.clamp(
        info.rcWork.left,
        (info.rcWork.right - scale(400, dpi)).max(info.rcWork.left),
    );
    let y = (bar.top - scale(height + 8, dpi)).max(info.rcWork.top)
        + read(|s| ((1.0 - s.panel_motion.value()) * scale(8, dpi) as f64).round() as i32);
    let target = RECT {
        left: x,
        top: y,
        right: x + scale(400, dpi),
        bottom: y + scale(height, dpi),
    };
    let old = native::get_window_rect_safe(panel).unwrap_or_default();
    if old != target {
        let _ = SetWindowPos(
            panel,
            HWND_TOPMOST,
            x,
            y,
            scale(400, dpi),
            scale(height, dpi),
            SWP_NOACTIVATE,
        );
        if old.right - old.left != target.right - target.left
            || old.bottom - old.top != target.bottom - target.top
        {
            round_window(panel, scale(400, dpi), scale(height, dpi), scale(32, dpi));
        }
    }
}

unsafe fn sync_animation_timers() {
    let (hwnd, frames, wake) = read(|s| {
        let plan = widget_schedule(
            s.scene,
            s.seen,
            s.start.elapsed().as_secs_f64(),
            s.available && !s.reduced && !s.system_reduced,
        );
        let quota_changing = (s.quota_value.active() || s.quota_width.active())
            && !s.reduced
            && !s.system_reduced
            && ((s.open && !s.settings)
                || (s.available
                    && widget_opacity(s.scene, s.seen, s.start.elapsed().as_secs_f64(), false)
                        < 1.0));
        let frames = s.panel_motion.active()
            || plan == WorkSchedule::Frames
            || quota_effect_active(s)
            || quota_changing;
        let wake = if !frames {
            if let WorkSchedule::WakeAfter(ms) = plan {
                Some(ms)
            } else {
                None
            }
        } else {
            None
        };
        (s.host, frames, wake)
    });
    if frames != read(|s| s.frame_timer) {
        if frames {
            SetTimer(hwnd, TIMER_ANIMATION, 16, None);
        } else {
            let _ = KillTimer(hwnd, TIMER_ANIMATION);
        }
        edit(|s| s.frame_timer = frames);
        diagnose::log(format!(
            "demo animation timer {}",
            if frames { "started" } else { "stopped" }
        ));
    }
    if let Some(ms) = wake {
        if !read(|s| s.wake_timer) {
            SetTimer(hwnd, TIMER_WORK_WAKE, ms, None);
            edit(|s| s.wake_timer = true);
        }
    } else if read(|s| s.wake_timer) {
        let _ = KillTimer(hwnd, TIMER_WORK_WAKE);
        edit(|s| s.wake_timer = false);
    }
}

unsafe fn apply_panel_motion() {
    let (panel, value, closed) = read(|s| {
        (
            s.panel,
            s.panel_motion.value(),
            !s.open && !s.panel_motion.active(),
        )
    });
    let _ =
        SetLayeredWindowAttributes(panel, COLORREF(0), (value * 255.0).round() as u8, LWA_ALPHA);
    if closed {
        let _ = ShowWindow(panel, SW_HIDE);
    } else {
        position_panel(panel);
    }
}

unsafe fn motion_preference_changed() {
    edit(|s| {
        if s.reduced || s.system_reduced {
            s.panel_motion.finish();
            s.quota_value.finish();
            s.quota_width.finish();
        } else {
            s.panel_motion.advance(Instant::now());
        }
    });
    apply_panel_motion();
    sync_animation_timers();
    invalidate();
}
unsafe fn invalidate() {
    let (w, p) = read(|s| (s.widget, s.panel));
    if IsWindow(w).as_bool() {
        let _ = InvalidateRect(w, None, false);
    }
    let _ = InvalidateRect(p, None, false);
}
unsafe fn close_panel() {
    if !read(|s| s.open) {
        return;
    }
    let widget = edit(|s| {
        s.open = false;
        s.panel_motion
            .target(false, Instant::now(), s.reduced || s.system_reduced);
        s.host
    });
    let _ = KillTimer(widget, TIMER_DISMISS);
    apply_panel_motion();
    sync_animation_timers();
}
unsafe fn cancel_single_click() {
    let _ = KillTimer(read(|s| s.host), TIMER_SINGLE_CLICK);
    edit(|s| s.click_deadline = None);
}
unsafe fn schedule_single_click() {
    if let Some(deadline) = read(|s| s.click_deadline) {
        let remaining = deadline.saturating_duration_since(Instant::now());
        SetTimer(
            read(|s| s.host),
            TIMER_SINGLE_CLICK,
            remaining
                .as_millis()
                .saturating_add(1)
                .min(u32::MAX as u128) as u32,
            None,
        );
    }
}
unsafe fn toggle_panel() {
    toggle_panel_with_read(true);
}
unsafe fn toggle_panel_with_read(mark_read: bool) {
    if read(|s| s.open) {
        close_panel();
        return;
    }
    let p = edit(|s| {
        s.open = true;
        if s.panel_motion.value() == 0.0 {
            s.settings = false;
            s.focus = 0;
        }
        s.panel_motion
            .target(true, Instant::now(), s.reduced || s.system_reduced);
        if mark_read && matches!(s.scene, 3 | 4 | 7) {
            s.seen = true;
        }
        if mark_read {
            if let Some(runtime) = &mut s.runtime {
                runtime.acknowledge();
            }
        }
        s.panel
    });
    apply_panel_motion();
    let _ = ShowWindow(p, SW_SHOW);
    let _ = SetForegroundWindow(p);
    let _ = SetFocus(p);
    invalidate();
    SetTimer(read(|s| s.host), TIMER_DISMISS, 50, None);
    sync_animation_timers();
}
unsafe fn scene(index: usize) {
    if read(|s| s.runtime.is_some()) {
        return;
    }
    edit(|s| {
        s.scene = index;
        s.seen = false;
        s.start = Instant::now();
        s.event_time = clock_text();
        s.notice.clear();
    });
    invalidate();
    // Discard a previous cycle's pending one-shot deadline.
    let _ = KillTimer(read(|s| s.host), TIMER_WORK_WAKE);
    edit(|s| s.wake_timer = false);
    sync_animation_timers();
}
unsafe fn open_settings() {
    if !read(|s| s.open) {
        toggle_panel_with_read(false);
    }
    edit(|s| {
        s.settings = true;
        s.focus = 0;
    });
    position_panel(read(|s| s.panel));
    let _ = SetForegroundWindow(read(|s| s.panel));
    let _ = SetFocus(read(|s| s.panel));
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
        } else {
            "S".into()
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
        100..=110 => scene(command - 100),
        208 => read(|s| {
            if let Some(runtime) = &s.runtime {
                runtime.refresh();
            }
        }),
        201 => cycle_theme(),
        206 => open_settings(),
        205 => cycle_demo_quota(false),
        207 => cycle_demo_quota(true),
        202 => {
            edit(|s| s.reduced = !s.reduced);
            motion_preference_changed();
        }
        203 => {
            edit(|s| s.preferred_x = None);
            position();
        }
        204 => {
            let _ = DestroyWindow(read(|s| s.host));
        }
        _ => {}
    }
}
unsafe fn cycle_theme() {
    edit(|s| {
        s.theme_mode = (s.theme_mode + 1) % 3;
        s.dark = match s.theme_mode {
            1 => true,
            2 => false,
            _ => theme::is_dark_mode(),
        };
    });
    invalidate();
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
                s.notice.clear();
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
            if !read(|s| s.open) {
                toggle_panel_with_read(false);
            }
            edit(|s| s.notice = "无法激活 Codex，请从任务栏打开".into());
            invalidate();
        }
    } else {
        if !read(|s| s.open) {
            toggle_panel_with_read(false);
        }
        edit(|s| s.notice = "未找到 Codex 窗口，请从任务栏打开".into());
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

struct Canvas {
    dc: HDC,
    dpi: u32,
    bg: u32,
    fg: u32,
    muted: u32,
    border: u32,
    dark: bool,
}
impl Canvas {
    fn rect(&self, x: i32, y: i32, w: i32, h: i32) -> RECT {
        RECT {
            left: scale(x, self.dpi),
            top: scale(y, self.dpi),
            right: scale(x + w, self.dpi),
            bottom: scale(y + h, self.dpi),
        }
    }
    unsafe fn fill(&self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        let brush = CreateSolidBrush(rgb(color));
        FillRect(self.dc, &self.rect(x, y, w, h), brush);
        let _ = DeleteObject(brush);
    }
    unsafe fn rounded(&self, x: i32, y: i32, w: i32, h: i32, r: i32, color: u32, border: u32) {
        let brush = CreateSolidBrush(rgb(color));
        let pen = CreatePen(PS_SOLID, scale(1, self.dpi).max(1), rgb(border));
        let oldb = SelectObject(self.dc, brush);
        let oldp = SelectObject(self.dc, pen);
        let rc = self.rect(x, y, w, h);
        let _ = RoundRect(
            self.dc,
            rc.left,
            rc.top,
            rc.right,
            rc.bottom,
            scale(r * 2, self.dpi),
            scale(r * 2, self.dpi),
        );
        SelectObject(self.dc, oldb);
        SelectObject(self.dc, oldp);
        let _ = DeleteObject(brush);
        let _ = DeleteObject(pen);
    }
    unsafe fn text(
        &self,
        text: &str,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        size: i32,
        color: u32,
        weight: i32,
        align: DRAW_TEXT_FORMAT,
    ) {
        // An empty Vec exposes a dangling (non-null) pointer. This USER32
        // implementation dereferences it even with cchText=0. Empty labels
        // need no GDI resources or native draw call.
        if text.is_empty() {
            return;
        }
        let font = CreateFontW(
            -scale(size, self.dpi),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            OUT_TT_PRECIS.0 as u32,
            CLIP_DEFAULT_PRECIS.0 as u32,
            CLEARTYPE_QUALITY.0 as u32,
            0,
            w!("Microsoft YaHei UI"),
        );
        let old = SelectObject(self.dc, font);
        SetTextColor(self.dc, rgb(color));
        let _ = SetBkMode(self.dc, TRANSPARENT);
        let mut text: Vec<u16> = text.encode_utf16().collect();
        let mut rect = self.rect(x, y, w, h);
        DrawTextW(
            self.dc,
            &mut text,
            &mut rect,
            DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | align,
        );
        SelectObject(self.dc, old);
        let _ = DeleteObject(font);
    }
    unsafe fn label(&self, text: &str, x: i32, y: i32, w: i32, h: i32, size: i32, color: u32) {
        self.text(text, x, y, w, h, size, color, 400, DT_LEFT);
    }
    unsafe fn button(&self, text: &str, y: i32, primary: bool, focused: bool) {
        let color = if primary { self.fg } else { self.bg };
        let fg = if primary { self.bg } else { self.fg };
        self.rounded(
            20,
            y,
            360,
            36,
            18,
            color,
            if focused {
                quota_color(72., self.dark)
            } else if primary {
                color
            } else {
                self.border
            },
        );
        self.text(text, 24, y, 352, 36, 14, fg, 500, DT_CENTER);
    }
}
fn state_color(scene: usize, dark: bool) -> u32 {
    let colors = match scene {
        1 => (0xe5c18d, 0x80551c),
        2 => (0xc7b8e8, 0x71519b),
        3 => (0xaed0b6, 0x326746),
        4 => (0xe4aaa5, 0xa7433b),
        6 => (0xe4b58e, 0x925321),
        7 => (0xbac3d2, 0x526175),
        8 => (0xc5c8ce, 0x555e6b),
        9 => (0xafc7dd, 0x406681),
        10 => (0xe3c395, 0x806025),
        _ => (0xf3f4f6, 0x30343b),
    };
    if dark {
        colors.0
    } else {
        colors.1
    }
}

/// Small native line icons matching the design's shield/chat/check/etc. silhouettes.
unsafe fn status_icon(dc: HDC, x: i32, y: i32, size: i32, scene: usize, color: u32) {
    let point = |a: i32, b: i32| POINT {
        x: x + (a * size + 12) / 24,
        y: y + (b * size + 12) / 24,
    };
    let pen = CreatePen(PS_SOLID, (size / 14).max(1), rgb(color));
    let old_pen = SelectObject(dc, pen);
    let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
    let line = |coords: &[(i32, i32)]| {
        let pts: Vec<POINT> = coords.iter().map(|&(a, b)| point(a, b)).collect();
        let _ = Polyline(dc, &pts);
    };
    let circle = |a, b, c, d| {
        let p = point(a, b);
        let q = point(c, d);
        let _ = Ellipse(dc, p.x, p.y, q.x, q.y);
    };
    match scene {
        1 => {
            line(&[
                (12, 2),
                (3, 6),
                (4, 14),
                (7, 18),
                (12, 22),
                (17, 18),
                (20, 14),
                (21, 6),
                (12, 2),
            ]);
            line(&[(12, 7), (12, 13)]);
            line(&[(12, 16), (12, 18)]);
        }
        2 => {
            line(&[
                (5, 4),
                (18, 4),
                (22, 8),
                (22, 15),
                (18, 19),
                (9, 19),
                (3, 22),
                (4, 16),
                (2, 12),
                (2, 8),
                (5, 4),
            ]);
        }
        6 => {
            line(&[(2, 7), (6, 4), (12, 3), (18, 4), (22, 7)]);
            line(&[(7, 12), (12, 10), (17, 12)]);
            line(&[(10, 16), (12, 15), (14, 16)]);
            circle(11, 19, 13, 21);
            line(&[(2, 2), (22, 22)]);
        }
        9 => {
            circle(8, 2, 16, 10);
            line(&[
                (4, 22),
                (4, 18),
                (6, 14),
                (10, 13),
                (14, 13),
                (18, 14),
                (20, 18),
                (20, 22),
            ]);
        }
        _ => {
            circle(2, 2, 22, 22);
            match scene {
                3 => line(&[(7, 12), (10, 15), (17, 8)]),
                4 => {
                    line(&[(8, 8), (16, 16)]);
                    line(&[(16, 8), (8, 16)]);
                }
                7 => {
                    line(&[(9, 7), (9, 17)]);
                    line(&[(15, 7), (15, 17)]);
                }
                8 => {
                    line(&[
                        (8, 8),
                        (9, 6),
                        (14, 6),
                        (16, 8),
                        (15, 11),
                        (12, 13),
                        (12, 15),
                    ]);
                    line(&[(12, 17), (12, 19)]);
                }
                10 => {
                    line(&[(12, 6), (12, 12), (16, 14)]);
                }
                _ => {}
            }
        }
    }
    SelectObject(dc, old_pen);
    SelectObject(dc, old_brush);
    let _ = DeleteObject(pen);
}

unsafe fn paint_status_label(c: &Canvas, scene: usize, opacity: f64) {
    let label = SCENES[scene];
    let color = blend(
        if c.dark { 0x222326 } else { 0xfcfcfd },
        state_color(scene, c.dark),
        opacity,
    );
    let font = CreateFontW(
        -scale(14, c.dpi),
        0,
        0,
        0,
        500,
        0,
        0,
        0,
        DEFAULT_CHARSET.0 as u32,
        OUT_TT_PRECIS.0 as u32,
        CLIP_DEFAULT_PRECIS.0 as u32,
        CLEARTYPE_QUALITY.0 as u32,
        0,
        w!("Microsoft YaHei UI"),
    );
    let old_font = SelectObject(c.dc, font);
    let old_spacing = SetTextCharacterExtra(c.dc, scale(1, c.dpi));
    let mut text: Vec<u16> = label.encode_utf16().collect();
    let mut size = SIZE::default();
    let _ = GetTextExtentPoint32W(c.dc, &text, &mut size);
    let icon_width = scale(14, c.dpi);
    let gap = scale(8, c.dpi);
    let left = (scale(WIDGET_W, c.dpi) - size.cx - icon_width - gap) / 2;
    status_icon(c.dc, left, scale(13, c.dpi), icon_width, scene, color);
    SetTextColor(c.dc, rgb(color));
    let _ = SetBkMode(c.dc, TRANSPARENT);
    let mut rect = RECT {
        left: left + icon_width + gap,
        top: 0,
        right: left + icon_width + gap + size.cx + 2,
        bottom: scale(40, c.dpi),
    };
    DrawTextW(
        c.dc,
        &mut text,
        &mut rect,
        DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
    );
    SetTextCharacterExtra(c.dc, old_spacing);
    SelectObject(c.dc, old_font);
    let _ = DeleteObject(font);
}
unsafe fn paint_widget(c: &Canvas, s: &State) {
    let running = s.scene == 0;
    let reduced = s.reduced || s.system_reduced;
    let opacity = widget_opacity(s.scene, s.seen, s.start.elapsed().as_secs_f64(), reduced);
    let base = if c.dark { 0x222326 } else { 0xfcfcfd };
    // The window region supplies the rounded silhouette; fill without an outline.
    c.fill(
        0,
        0,
        WIDGET_W,
        40,
        blend(if c.dark { 0x242528 } else { 0xfcfcfd }, base, opacity),
    );
    if opacity > 0. {
        // Smooth radial glow, rasterized at current DPI into the back buffer.
        let seconds = s.start.elapsed().as_secs_f64();
        let pulse = if matches!(s.scene, 0 | 3 | 8) {
            work_glow(seconds, reduced)
        } else {
            glow(seconds, reduced)
        };
        let center = if running {
            if c.dark {
                0xaac5eb
            } else {
                0x7f9cbe
            }
        } else {
            state_color(s.scene, c.dark)
        };
        let max_alpha = if !running {
            if c.dark {
                (16.0 + 32.0 * pulse) / 255.0
            } else {
                (12.0 + 24.0 * pulse) / 255.0
            }
        } else if c.dark {
            0.086 + 0.133 * pulse
        } else {
            0.071 + 0.11 * pulse
        };
        let left = scale(8, c.dpi);
        let top = scale(2, c.dpi);
        let width = scale(WIDGET_W - 8, c.dpi) - left;
        let height = scale(38, c.dpi) - top;
        let mut pixels = Vec::<u32>::with_capacity((width * height) as usize);
        for y in top..top + height {
            for x in left..left + width {
                let dx = (x as f64 / scale(WIDGET_W / 2, c.dpi) as f64) - 1.;
                let dy = (y as f64 / scale(20, c.dpi) as f64) - 1.;
                let radial = (1. - (dx * dx / 0.72 + dy * dy / 6.25).sqrt()).max(0.);
                let color = blend(
                    blend(if c.dark { 0x242528 } else { 0xfcfcfd }, base, opacity),
                    center,
                    radial * max_alpha * opacity,
                );
                pixels.push(color);
            }
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        StretchDIBits(
            c.dc,
            left,
            top,
            width,
            height,
            0,
            0,
            width,
            height,
            Some(pixels.as_ptr() as *const _),
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
        if running {
            let old_spacing = SetTextCharacterExtra(c.dc, scale(1, c.dpi));
            c.text(
                if s.runtime.is_some() {
                    "任务已开始"
                } else {
                    "工作中"
                },
                0,
                0,
                WIDGET_W,
                40,
                14,
                blend(base, if c.dark { 0xf3f4f6 } else { 0x30343b }, opacity),
                500,
                DT_CENTER,
            );
            SetTextCharacterExtra(c.dc, old_spacing);
        } else {
            paint_status_label(c, s.scene, opacity);
        }
    }
    if opacity < 1. {
        let remaining = s.quota_value.value();
        let faded = |color| blend(color, base, opacity);
        c.text(
            if let Some(v) = &s.live {
                if v.selected_window == 1 {
                    "周额度剩余"
                } else {
                    "5 小时剩余"
                }
            } else {
                "5 小时剩余"
            },
            16,
            2,
            96,
            19,
            14,
            faded(if c.dark { 0xecefec } else { 0x1e271f }),
            500,
            DT_LEFT,
        );
        c.label(
            &s.live
                .as_ref()
                .map(|v| v.rows[v.selected_window].reset.clone())
                .unwrap_or_else(|| "15:00 重置".into()),
            16,
            22,
            96,
            14,
            10,
            faded(if c.dark { 0xaeb3ae } else { 0x657169 }),
        );
        let track = faded(if c.dark { 0x373d38 } else { 0xe2e9e3 });
        c.rounded(114, 10, 110, 20, 10, track, track);
        let width = s.quota_width.value().round() as i32;
        if width > 0
            && s.live
                .as_ref()
                .is_none_or(|v| v.current_remaining().is_some())
        {
            let fill = faded(quota_bar_color(remaining, c.dark));
            paint_quota_fill(
                c,
                width,
                s.start.elapsed().as_secs_f64(),
                opacity,
                fill,
                !reduced,
            );
        }
        c.text(
            &if s
                .live
                .as_ref()
                .is_some_and(|v| v.current_remaining().is_none())
            {
                "—".into()
            } else {
                format!("{remaining:.0}%")
            },
            114,
            10,
            110,
            20,
            12,
            faded(if c.dark { 0xffffff } else { 0x202b22 }),
            600,
            DT_CENTER,
        );
    }
}
fn quota_fill_geometry(width: i32) -> (i32, i32, i32, i32) {
    let width = width.clamp(0, 110);
    (114, 10, width, 20)
}
unsafe fn paint_quota_fill(
    c: &Canvas,
    width: i32,
    seconds: f64,
    opacity: f64,
    fill: u32,
    animated: bool,
) {
    let (left, top, fill_width, fill_height) = quota_fill_geometry(width);
    if fill_width == 0 || fill_height == 0 {
        return;
    }
    let x = scale(114, c.dpi);
    let y = scale(10, c.dpi);
    let w = scale(110, c.dpi);
    let h = scale(20, c.dpi);
    let saved = SaveDC(c.dc);
    let track = CreateRoundRectRgn(x, y, x + w, y + h, h, h);
    let rc = c.rect(left, top, fill_width, fill_height);
    let shape = CreateRoundRectRgn(
        rc.left,
        rc.top,
        rc.left + (rc.right - rc.left).max(h),
        rc.bottom,
        h,
        h,
    );
    // Only the quota's width changes. The outer track supplies the rounded
    // boundary for both fill and particles, including sub-5% transitions.
    let clip = CreateRectRgn(rc.left, rc.top, rc.right, rc.bottom);
    ExtSelectClipRgn(c.dc, track, RGN_AND);
    ExtSelectClipRgn(c.dc, shape, RGN_AND);
    ExtSelectClipRgn(c.dc, clip, RGN_AND);
    c.fill(114, 10, 110, 20, fill);
    if animated {
        let factor = c.dpi as f64 / 96.0;
        let mut pixels = vec![fill; (w * h) as usize];
        for index in 0..14 {
            let p = quota_particle(seconds, index);
            // Travel across the full track; the current quota clips the flow instead
            // of squeezing all particles into a small remaining fill.
            let cx = p.x * scale(110, c.dpi) as f64;
            let cy = p.y * h as f64;
            let radius = p.radius * factor;
            let halo = radius + 2.5 * factor;
            for y in ((cy - halo).floor() as i32).max(0)..((cy + halo).ceil() as i32).min(h) {
                for x in ((cx - halo).floor() as i32).max(0)..((cx + halo).ceil() as i32).min(w) {
                    let distance =
                        ((x as f64 + 0.5 - cx).powi(2) + (y as f64 + 0.5 - cy).powi(2)).sqrt();
                    let core = (radius + 0.5 - distance).clamp(0.0, 1.0);
                    let glow = (1.0 - distance / halo).max(0.0).powi(2);
                    let alpha = (core * 0.72 + glow * 0.21).min(0.85) * p.opacity * (1.0 - opacity);
                    let at = (y * w + x) as usize;
                    pixels[at] = blend(pixels[at], if c.dark { 0xffffff } else { 0xeffff1 }, alpha);
                }
            }
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        StretchDIBits(
            c.dc,
            x,
            y,
            w,
            h,
            0,
            0,
            w,
            h,
            Some(pixels.as_ptr() as *const _),
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    }
    let _ = RestoreDC(c.dc, saved);
    let _ = DeleteObject(clip);
    let _ = DeleteObject(shape);
    let _ = DeleteObject(track);
}
unsafe fn update_live() {
    let previous_cycle = read(|s| s.start);
    let changed = edit(|s| {
        let Some(runtime) = &mut s.runtime else {
            return false;
        };
        let Some(view) = runtime.snapshot() else {
            return false;
        };
        let old = s.live.as_ref();
        let identity_changed = old.is_none_or(|v| {
            v.generation != view.generation || v.selected_window != view.selected_window
        });
        let remaining = view.current_remaining();
        if identity_changed || old.and_then(|v| v.current_remaining()) != remaining {
            let value = remaining.unwrap_or(0.);
            let now = Instant::now();
            // Never interpolate from a different account or a missing/stale value.
            let snap = identity_changed
                || remaining.is_none()
                || old.and_then(|v| v.current_remaining()).is_none()
                || s.reduced
                || s.system_reduced;
            s.quota_value.target(value, now, snap);
            s.quota_width
                .target(quota_bar_width(value) as f64, now, snap);
        }
        let task_changed = old.is_none_or(|v| {
            v.task.as_ref().map(|t| &t.key) != view.task.as_ref().map(|t| &t.key)
                || v.scene != view.scene
        });
        if task_changed {
            s.start = Instant::now();
        }
        s.scene = view.scene;
        s.seen = view.seen;
        s.event_time = view
            .task
            .as_ref()
            .and_then(|t| native::system_time_to_local(t.at))
            .map(|t| format!("{:02}:{:02}:{:02}", t.wHour, t.wMinute, t.wSecond))
            .unwrap_or_else(|| "—".into());
        let changed = task_changed
            || old.is_none_or(|v| {
                v.quota_status != view.quota_status
                    || v.task.as_ref().and_then(|t| t.title.as_ref())
                        != view.task.as_ref().and_then(|t| t.title.as_ref())
                    || v.rows != view.rows
                    || v.generation != view.generation
                    || v.event_status != view.event_status
                    || v.seen != view.seen
                    || v.current_remaining() != remaining
            });
        s.live = Some(view);
        changed
    });
    if changed {
        if read(|s| s.start) != previous_cycle {
            let _ = KillTimer(read(|s| s.host), TIMER_WORK_WAKE);
            edit(|s| s.wake_timer = false);
        }
        read(|s| {
            if let Some(v) = &s.live {
                diagnose::log(format!("real_view quota={} session={:?} weekly={:?} event={} task={:?} state={} seen={}",v.quota_status,v.rows[0].remaining,v.rows[1].remaining,v.event_status,v.task.as_ref().map(|t|&t.label),v.scene,v.seen));
            }
        });
        invalidate();
        sync_animation_timers();
    }
}

unsafe fn paint_live_panel(c: &Canvas, s: &State, v: &crate::production::View) {
    let good = v.current_remaining().is_some();
    c.label(
        &v.quota_status,
        20,
        61,
        360,
        20,
        11,
        if good {
            state_color(3, c.dark)
        } else {
            c.muted
        },
    );
    c.label(&v.event_status, 20, 80, 360, 16, 10, c.muted);
    for (index, y) in [97, 192].into_iter().enumerate() {
        let row = &v.rows[index];
        c.label(
            ["5 小时额度", "周额度"][index],
            20,
            y + 9,
            140,
            20,
            14,
            c.fg,
        );
        let value = if row.pro_unlimited_copy {
            None
        } else if index == v.selected_window && !row.stale {
            row.remaining.map(|_| s.quota_value.value())
        } else {
            row.remaining
        };
        let text = match value {
            _ if row.pro_unlimited_copy => "尊贵的Pro没有限制".into(),
            Some(p) if row.stale => format!("上次 {p:.0}%"),
            Some(p) => format!("剩余 {p:.0}%"),
            None => "未提供".into(),
        };
        let color = if row.stale || value.is_none() {
            c.muted
        } else {
            quota_color(value.unwrap(), c.dark)
        };
        c.text(
            &text,
            164,
            y,
            216,
            38,
            if row.pro_unlimited_copy { 17 } else { 26 },
            color,
            500,
            DT_RIGHT,
        );
        c.fill(20, y + 48, 360, 4, c.border);
        if let Some(p) = value {
            c.fill(20, y + 48, (360. * p / 100.).round() as i32, 4, color);
        }
        c.label(
            if row.pro_unlimited_copy {
                ""
            } else if value.is_some() {
                &row.reset
            } else {
                "该窗口暂无有效额度"
            },
            20,
            y + 62,
            360,
            17,
            12,
            c.muted,
        );
    }
    c.fill(20, 287, 360, 1, c.border);
    let heading = if !s.notice.is_empty() {
        s.notice.clone()
    } else {
        "当前任务".into()
    };
    c.label(
        &heading,
        20,
        304,
        360,
        22,
        if s.notice.is_empty() { 15 } else { 12 },
        c.fg,
    );
    if let Some(task) = &v.task {
        let color = state_color(v.scene, c.dark);
        status_icon(
            c.dc,
            scale(20, c.dpi),
            scale(344, c.dpi),
            scale(16, c.dpi),
            v.scene,
            color,
        );
        c.text(
            task.title.as_deref().unwrap_or(&task.label),
            44,
            342,
            216,
            20,
            12,
            c.fg,
            400,
            DT_LEFT | DT_END_ELLIPSIS,
        );
        c.text(
            if v.scene == 0 {
                "任务已开始"
            } else {
                SCENES[v.scene]
            },
            266,
            342,
            114,
            20,
            13,
            color,
            400,
            DT_RIGHT,
        );
    } else {
        c.label(
            "暂无可确认的任务 · 不推断为空闲",
            20,
            342,
            360,
            20,
            13,
            c.muted,
        );
    }
    c.button("↗ 返回 Codex", 378, true, s.focus == 0);
}

unsafe fn paint_panel(c: &Canvas, s: &State) {
    c.rounded(
        0,
        0,
        400,
        if s.settings { PANEL_H } else { DETAIL_H },
        16,
        c.bg,
        c.border,
    );
    if s.settings {
        c.text("设置", 20, 16, 160, 32, 22, c.fg, 600, DT_LEFT);
        c.text("返回", 324, 16, 56, 32, 13, c.muted, 400, DT_CENTER);
        c.label("仅本次运行有效", 20, 62, 360, 20, 12, c.muted);
        c.label("显示屏", 20, 104, 120, 34, 14, c.fg);
        c.label("主屏 · 自动避让", 176, 104, 204, 34, 13, c.muted);
        c.label("组件位置", 20, 154, 120, 34, 14, c.fg);
        c.rounded(168, 154, 212, 34, 8, c.bg, c.border);
        c.text("重置位置", 176, 154, 196, 34, 13, c.fg, 400, DT_CENTER);
        c.label("外观", 20, 204, 120, 34, 14, c.fg);
        c.rounded(168, 204, 212, 34, 8, c.bg, c.border);
        c.text(
            ["跟随系统", "深色", "浅色"][s.theme_mode as usize],
            176,
            204,
            196,
            34,
            13,
            c.fg,
            400,
            DT_CENTER,
        );
        c.label("减少动画", 20, 254, 120, 34, 14, c.fg);
        c.rounded(168, 254, 212, 34, 8, c.bg, c.border);
        c.text(
            if s.system_reduced {
                "系统已关闭动画"
            } else if s.reduced {
                "已开启"
            } else {
                "关闭"
            },
            176,
            254,
            196,
            34,
            13,
            c.fg,
            400,
            DT_CENTER,
        );
        c.fill(20, 310, 360, 1, c.border);
        for (y, label, value) in [
            (328, "任务通知 / 声音", "暂不发送"),
            (370, "低额度提醒", "暂不触发"),
            if s.runtime.is_some() {
                (412, "额度来源", "ChatGPT 兼容接口 · 非公开")
            } else {
                (412, "开机启动", "关闭 · 本轮不提供")
            },
        ] {
            c.label(label, 20, y, 160, 30, 14, c.fg);
            c.text(value, 176, y, 204, 30, 12, c.muted, 400, DT_RIGHT);
        }
        c.button("退出", 472, false, s.focus == 4);
        c.label(
            if s.runtime.is_some() {
                "可拖动组件；设置仅本次运行有效"
            } else {
                "可拖动组件；1–9 / 0 / S 切换场景"
            },
            20,
            518,
            360,
            18,
            11,
            c.muted,
        );
        if s.focus < 4 {
            let y = [16, 154, 204, 254][s.focus];
            focus_outline(
                c,
                if s.focus == 0 { 324 } else { 168 },
                y,
                if s.focus == 0 { 56 } else { 212 },
                34,
            );
        }
        return;
    }
    paint_codex_logo(c);
    if let Some(view) = &s.live {
        paint_live_panel(c, s, view);
        return;
    }
    let stale = matches!(s.scene, 6 | 10);
    let signed_out = s.scene == 9;
    let status = match s.scene {
        6 => "连接中断 · 上次额度 14:32:08",
        8 => "任务状态未知 · 额度连接独立",
        9 => "未登录 · 额度不可用",
        10 => "数据过期 · 上次额度 14:32:08",
        _ => "已连接",
    };
    let color = state_color(
        if matches!(s.scene, 6 | 8 | 9 | 10) {
            s.scene
        } else {
            3
        },
        c.dark,
    );
    status_icon(
        c.dc,
        scale(20, c.dpi),
        scale(66, c.dpi),
        scale(14, c.dpi),
        if matches!(s.scene, 6 | 8 | 9 | 10) {
            s.scene
        } else {
            3
        },
        color,
    );
    c.label(status, 42, 62, 338, 21, 12, color);
    for (y, title, remaining, reset) in [
        (97, "5 小时额度", s.quota_value.value(), "今天 15:00 重置"),
        (192, "周额度", 40.0, "9 月 27 日 10:00 重置"),
    ] {
        c.label(title, 20, y + 9, 140, 20, 14, c.fg);
        let amount = if signed_out {
            "不可用".to_string()
        } else if stale {
            format!("上次 {remaining:.0}%")
        } else {
            format!("剩余 {remaining:.0}%")
        };
        let color = if stale || signed_out {
            c.muted
        } else {
            quota_color(remaining, c.dark)
        };
        c.text(&amount, 164, y, 216, 38, 26, color, 500, DT_RIGHT);
        c.fill(20, y + 48, 360, 4, c.border);
        if !signed_out {
            c.fill(
                20,
                y + 48,
                (360.0 * remaining / 100.0).round() as i32,
                4,
                color,
            );
        }
        c.label(
            if signed_out {
                "登录后获取额度"
            } else {
                reset
            },
            20,
            y + 62,
            360,
            17,
            12,
            c.muted,
        );
    }
    c.fill(20, 287, 360, 1, c.border);
    c.label(
        if s.notice.is_empty() {
            "当前任务"
        } else {
            &s.notice
        },
        20,
        304,
        360,
        22,
        if s.notice.is_empty() { 15 } else { 12 },
        c.fg,
    );
    if let Some((name, task_state)) = current_demo_task(s.scene) {
        let color = state_color(task_state, c.dark);
        if task_state == 0 {
            c.text("◌", 20, 340, 16, 24, 16, color, 500, DT_CENTER);
        } else {
            status_icon(
                c.dc,
                scale(20, c.dpi),
                scale(344, c.dpi),
                scale(16, c.dpi),
                task_state,
                color,
            );
        }
        c.label(name, 44, 342, 218, 20, 14, c.fg);
        c.text(
            SCENES[task_state],
            266,
            342,
            114,
            20,
            13,
            color,
            400,
            DT_RIGHT,
        );
    } else {
        c.label(
            if s.scene == 5 {
                "当前没有后台任务"
            } else {
                "暂无可确认的任务"
            },
            20,
            342,
            360,
            20,
            14,
            c.muted,
        );
    }
    c.button("↗ 返回 Codex", 378, true, s.focus == 0);
}

fn current_demo_task(scene: usize) -> Option<(&'static str, usize)> {
    match scene {
        0 => Some(("额度组件 · 会话 A", 0)),
        1 => Some(("额度组件 · 会话 A", 1)),
        2 => Some(("文档整理 · 会话 B", 2)),
        3 => Some(("额度组件 · 会话 A", 3)),
        4 => Some(("测试任务 · 会话 C", 4)),
        7 => Some(("额度组件 · 会话 A", 7)),
        _ => None,
    }
}

unsafe fn paint_codex_logo(c: &Canvas) {
    // Original design PNGs decoded to straight BGRA; embed so the exe is standalone.
    let source = if c.dark {
        include_bytes!("assets/codex-logo-dark.bgra")
    } else {
        include_bytes!("assets/codex-logo-light.bgra")
    };
    let pixels: Vec<u32> = source
        .chunks_exact(4)
        .map(|p| {
            let color = ((p[2] as u32) << 16) | ((p[1] as u32) << 8) | p[0] as u32;
            blend(c.bg, color, p[3] as f64 / 255.0)
        })
        .collect();
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: 96,
            biHeight: -96,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let old = SetStretchBltMode(c.dc, HALFTONE);
    let _ = SetBrushOrgEx(c.dc, 0, 0, None);
    StretchDIBits(
        c.dc,
        scale(20, c.dpi),
        scale(20, c.dpi),
        scale(28, c.dpi),
        scale(28, c.dpi),
        0,
        0,
        96,
        96,
        Some(pixels.as_ptr() as *const _),
        &info,
        DIB_RGB_COLORS,
        SRCCOPY,
    );
    SetStretchBltMode(c.dc, STRETCH_BLT_MODE(old));
}
unsafe fn focus_outline(c: &Canvas, x: i32, y: i32, w: i32, h: i32) {
    let old = SelectObject(c.dc, GetStockObject(NULL_BRUSH));
    let pen = CreatePen(PS_SOLID, 1, rgb(c.muted));
    let p = SelectObject(c.dc, pen);
    let r = c.rect(x, y, w, h);
    let diameter = if w == WIDGET_W - 2 && h == 38 { 38 } else { 8 };
    let _ = RoundRect(
        c.dc,
        r.left,
        r.top,
        r.right,
        r.bottom,
        scale(diameter, c.dpi),
        scale(diameter, c.dpi),
    );
    SelectObject(c.dc, p);
    SelectObject(c.dc, old);
    let _ = DeleteObject(pen);
}
unsafe fn paint(hwnd: HWND) {
    edit(|s| {
        s.paint_counts[usize::from(hwnd != s.widget)] += 1;
        let now = Instant::now();
        s.quota_value.advance(now);
        s.quota_width.advance(now);
    });
    let mut ps = PAINTSTRUCT::default();
    let dc = BeginPaint(hwnd, &mut ps);
    let mut rc = RECT::default();
    let _ = GetClientRect(hwnd, &mut rc);
    let mem = CreateCompatibleDC(dc);
    let bmp = CreateCompatibleBitmap(dc, rc.right.max(1), rc.bottom.max(1));
    let old = SelectObject(mem, bmp);
    read(|s| {
        let c = Canvas {
            dc: mem,
            dpi: s.dpi,
            bg: if s.dark { 0x212121 } else { 0xffffff },
            fg: if s.dark { 0xececec } else { 0x1b1b1b },
            muted: if s.dark { 0xa8a8a8 } else { 0x686868 },
            border: if s.dark { 0x3a3a3a } else { 0xdadada },
            dark: s.dark,
        };
        c.fill(0, 0, 400, PANEL_H, c.bg);
        if hwnd == s.widget {
            paint_widget(&c, s);
        } else {
            paint_panel(&c, s);
        }
    });
    if read(|s| hwnd == s.widget) {
        let result = present_widget_surface(
            hwnd,
            mem,
            SIZE {
                cx: rc.right,
                cy: rc.bottom,
            },
        );
        let ok = result.is_ok();
        if read(|s| s.widget_surface_ok != Some(ok)) {
            diagnose::log(format!(
                "capsule surface submitted={} error={:?}",
                ok,
                result.err().map(|e| e.code())
            ));
            edit(|s| s.widget_surface_ok = Some(ok));
        }
    } else {
        let _ = BitBlt(dc, 0, 0, rc.right, rc.bottom, mem, 0, 0, SRCCOPY);
    }
    SelectObject(mem, old);
    let _ = DeleteObject(bmp);
    let _ = DeleteDC(mem);
    let _ = EndPaint(hwnd, &ps);
}
unsafe fn present_widget_surface(hwnd: HWND, source: HDC, size: SIZE) -> windows::core::Result<()> {
    // Publish actual pixels to the compositor instead of relying on child-HWND
    // WM_PAINT redirection. Window region retains the existing rounded outline.
    UpdateLayeredWindow(
        hwnd,
        None,
        None,
        Some(&size),
        source,
        Some(&POINT::default()),
        COLORREF(0),
        None,
        ULW_OPAQUE,
    )
}
unsafe fn panel_action(action: usize) {
    if read(|s| s.settings) {
        match action {
            0 => {
                edit(|s| {
                    s.settings = false;
                    s.focus = 0;
                    if matches!(s.scene, 3 | 4 | 7) {
                        s.seen = true;
                    }
                    if let Some(runtime) = &mut s.runtime {
                        runtime.acknowledge();
                    }
                });
            }
            1 => {
                edit(|s| s.preferred_x = None);
                position();
            }
            2 => cycle_theme(),
            3 => {
                edit(|s| s.reduced = !s.reduced);
                motion_preference_changed();
            }
            4 => {
                let _ = DestroyWindow(read(|s| s.host));
            }
            _ => {}
        }
    } else if action == 0 {
        return_to_codex();
    }
    position_panel(read(|s| s.panel));
    invalidate();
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
                tooltip: "Codex · 右键打开设置 / 退出".into(),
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
                if !read(|s| s.open) {
                    toggle_panel_with_read(false);
                }
                edit(|s| s.notice = "无法唤起 Codex，请从任务栏打开".into());
                invalidate();
            }
            return LRESULT(0);
        }
        OPEN_EXISTING if host || widget => {
            position_panel(read(|s| s.panel));
            if !read(|s| s.open) {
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
        WM_TIMER if host && wp.0 == TIMER_SINGLE_CLICK => {
            if let Some(deadline) = read(|s| s.click_deadline) {
                if read(|s| s.drag.is_none()) && Instant::now() >= deadline {
                    cancel_single_click();
                    toggle_panel();
                } else {
                    schedule_single_click();
                }
            } else {
                let _ = KillTimer(hwnd, TIMER_SINGLE_CLICK);
            }
            return LRESULT(0);
        }
        // Windows already applies the user's configured double-click timing.
        // A single-click preview may have opened after 250 ms; it must not
        // suppress a subsequent OS-recognized double click.
        WM_LBUTTONDBLCLK if widget && !read(|s| s.moved) => {
            cancel_single_click();
            edit(|s| s.drag = None);
            let _ = ReleaseCapture();
            return_to_codex();
            return LRESULT(0);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            paint(hwnd);
            return LRESULT(0);
        }
        WM_TIMER if host && wp.0 == TIMER_ANIMATION => {
            // KillTimer may leave an already queued message behind.
            if !read(|s| s.frame_timer) {
                return LRESULT(0);
            }
            if read(|s| s.quota_value.active() || s.quota_width.active()) {
                edit(|s| {
                    let now = Instant::now();
                    s.quota_value.advance(now);
                    s.quota_width.advance(now);
                });
                // Draw the endpoint too, before the final animation timer stops.
                invalidate();
            }
            if read(|s| s.panel_motion.active()) {
                edit(|s| s.panel_motion.advance(Instant::now()));
                apply_panel_motion();
            }
            if read(|s| {
                (capsule_scene(s.scene, s.seen).is_some() || quota_effect_active(s))
                    && s.available
                    && !s.reduced
                    && !s.system_reduced
            }) {
                let widget = read(|s| s.widget);
                if IsWindow(widget).as_bool() {
                    let _ = InvalidateRect(widget, None, false);
                }
            }
            sync_animation_timers();
            return LRESULT(0);
        }
        WM_TIMER if host && wp.0 == TIMER_WORK_WAKE => {
            if !read(|s| s.wake_timer) {
                return LRESULT(0);
            }
            let _ = KillTimer(hwnd, TIMER_WORK_WAKE);
            edit(|s| s.wake_timer = false);
            sync_animation_timers();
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
                    "demo idle-check frame_timer={} wake_timer={} paints={:?}",
                    s.frame_timer, s.wake_timer, s.paint_counts
                )
            }));
            return LRESULT(0);
        }
        WM_TIMER if host && wp.0 == TIMER_DISMISS => {
            // Check outside clicks even on non-activating taskbar/system surfaces.
            if read(|s| s.open && !s.menu_open) && GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0 {
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                let p = native::get_window_rect_safe(read(|s| s.panel)).unwrap_or_default();
                if !inside(pt, p) && !inside(pt, read(|s| s.widget_rect)) {
                    close_panel();
                }
            }
            return LRESULT(0);
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if widget => {
            cancel_single_click();
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            edit(|s| {
                s.drag = Some((pt, s.widget_rect.left));
                s.moved = false;
                s.click_deadline = Some(
                    Instant::now()
                        + Duration::from_millis(
                            GetDoubleClickTime().min(DOUBLE_CLICK_LIMIT_MS) as u64
                        ),
                );
            });
            let _ = SetCapture(hwnd);
            return LRESULT(0);
        }
        WM_MOUSEMOVE if widget => {
            if let Some((start, origin)) = read(|s| s.drag) {
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                if (pt.x - start.x).abs() > read(|s| scale(4, s.dpi)) || read(|s| s.moved) {
                    cancel_single_click();
                    let chosen = read(|s| {
                        choose_x(
                            &s.gaps,
                            scale(WIDGET_W, s.dpi),
                            Some(origin + pt.x - start.x),
                        )
                    });
                    if let Some(x) = chosen {
                        let (y, w, h) = edit(|s| {
                            s.moved = true;
                            s.preferred_x = Some(x);
                            s.widget_rect.left = x;
                            s.widget_rect.right = x + scale(WIDGET_W, s.dpi);
                            (s.widget_rect.top, scale(WIDGET_W, s.dpi), scale(40, s.dpi))
                        });
                        move_taskbar_widget(
                            hwnd,
                            RECT {
                                left: x,
                                top: y,
                                right: x + w,
                                bottom: y + h,
                            },
                            false,
                        );
                        if read(|s| s.open) {
                            position_panel(read(|s| s.panel));
                        }
                    }
                }
            }
            return LRESULT(0);
        }
        WM_LBUTTONUP if widget => {
            let click = edit(|s| {
                let click = s.drag.is_some() && !s.moved;
                s.drag = None;
                click
            });
            let _ = ReleaseCapture();
            if click {
                schedule_single_click();
            }
            return LRESULT(0);
        }
        WM_CAPTURECHANGED if widget => {
            edit(|s| s.drag = None);
        }
        WM_LBUTTONUP => {
            if !read(|s| s.open) {
                return LRESULT(0);
            }
            let dpi = read(|s| s.dpi);
            let x = (lp.0 as u16 as i16 as i32) * 96 / dpi as i32;
            let y = ((lp.0 >> 16) as u16 as i16 as i32) * 96 / dpi as i32;
            let action = if read(|s| s.settings) {
                if x >= 324 && (16..50).contains(&y) {
                    Some(0)
                } else if x >= 168 && (154..188).contains(&y) {
                    Some(1)
                } else if x >= 168 && (204..238).contains(&y) {
                    Some(2)
                } else if x >= 168 && (254..288).contains(&y) {
                    Some(3)
                } else if (20..380).contains(&x) && (472..508).contains(&y) {
                    Some(4)
                } else {
                    None
                }
            } else if (20..380).contains(&x) && (378..414).contains(&y) {
                Some(0)
            } else {
                None
            };
            if let Some(a) = action {
                edit(|s| s.focus = a);
                panel_action(a);
            }
            return LRESULT(0);
        }
        WM_RBUTTONUP => {
            cancel_single_click();
            context_menu(hwnd, false);
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            cancel_single_click();
            match wp.0 as u16 {
                0x31..=0x39 => scene(wp.0 - 0x31),
                0x30 => scene(9),
                0x53 => scene(10),
                0x51 => cycle_demo_quota(GetKeyState(VK_SHIFT.0 as i32) < 0),
                0x1b => close_panel(),
                0x09 => {
                    edit(|s| {
                        let count = if s.settings { 5 } else { 1 };
                        s.focus = if GetKeyState(VK_SHIFT.0 as i32) < 0 {
                            (s.focus + count - 1) % count
                        } else {
                            (s.focus + 1) % count
                        };
                    });
                    invalidate();
                }
                0x0d | 0x20 => {
                    if widget {
                        toggle_panel();
                    } else {
                        panel_action(read(|s| s.focus));
                    }
                }
                _ => {}
            }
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
            edit(|s| {
                s.system_reduced = motion_disabled();
                if s.theme_mode == 0 {
                    s.dark = theme::is_dark_mode();
                }
            });
            read(|s| s.layout.refresh());
            motion_preference_changed();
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
                s.drag = None;
                s.click_deadline = None;
            });
            cancel_single_click();
            sync_animation_timers();
            diagnose::log("taskbar widget destroyed; awaiting reattach");
            return LRESULT(0);
        }
        WM_DESTROY if host => {
            HOST_WINDOW.store(0, Ordering::Relaxed);
            let _ = KillTimer(hwnd, TIMER_LAYOUT);
            let _ = KillTimer(hwnd, TIMER_LAYOUT_RETRY);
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
            w!("CodexUsageDemo")
        } else {
            w!("CodexUsageProduction")
        };
        let title = if is_demo {
            w!("Codex · 模拟任务")
        } else {
            w!("Codex · 真实数据")
        };
        let host_title = if is_demo {
            w!("Codex · 演示控制")
        } else {
            w!("Codex · 运行控制")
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
                w!("Local\\CodexUsageDesignDemo")
            } else {
                w!("Local\\CodexUsageProduction")
            },
        ) else {
            return;
        };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(mutex);
            return;
        }
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSW {
            style: CS_DBLCLKS,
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
                w!("Codex · 演示详情")
            } else {
                w!("Codex · 详情")
            },
            WS_POPUP,
            0,
            0,
            400,
            PANEL_H,
            None, // A hidden taskbar widget must not hide the fallback details window.
            None,
            instance,
            None,
        )
        .expect("create demo panel");
        round_window(panel, 400, PANEL_H, 32);
        let _ = SetLayeredWindowAttributes(panel, COLORREF(0), 0, LWA_ALPHA);
        let selected = if is_demo {
            args.windows(2)
                .find(|a| a[0] == "--scene")
                .and_then(|a| SCENE_ARGS.iter().position(|s| *s == a[1]))
                .unwrap_or(0)
        } else {
            8
        };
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
                dpi: 96,
                dark: theme::is_dark_mode(),
                theme_mode: 0,
                scene: selected,
                quota_index: 0,
                quota_value: ValueMotion::new(
                    if is_demo { DEMO_QUOTAS[0] } else { 0. },
                    Instant::now(),
                ),
                quota_width: ValueMotion::new(
                    quota_bar_width(if is_demo { DEMO_QUOTAS[0] } else { 0. }) as f64,
                    Instant::now(),
                ),
                seen: false,
                start: Instant::now(),
                event_time: clock_text(),
                open: false,
                settings: false,
                reduced: args.iter().any(|a| a == "--reduced-motion"),
                system_reduced: motion_disabled(),
                drag: None,
                moved: false,
                click_deadline: None,
                preferred_x: None,
                widget_rect: RECT::default(),
                taskbar: RECT::default(),
                gaps: Vec::new(),
                panel_motion: PanelMotion::new(Instant::now()),
                frame_timer: false,
                wake_timer: false,
                paint_counts: [0, 0],
                widget_surface_ok: None,
                focus: 0,
                notice: String::new(),
                available: false,
                menu_open: false,
                layout_retries: 0,
                activation_pending: false,
                positioning: false,
                layout: LayoutProbe::start(host),
                taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
            })
        });
        HOST_WINDOW.store(host.0 as isize, Ordering::Relaxed);
        tray_icon::sync(
            host,
            Some(&tray_icon::TrayIconData {
                tooltip: "Codex · 右键打开设置 / 退出".into(),
            }),
        );
        if !is_demo {
            update_live();
            SetTimer(host, TIMER_DATA, 250, None);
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
            for _ in 0..4 {
                owned.0.push(
                    CreateWindowExW(
                        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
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
            let bitmap = CreateCompatibleBitmap(screen, 80, 32);
            let previous_bitmap = SelectObject(surface, bitmap);
            let brush = CreateSolidBrush(rgb(0x336699));
            FillRect(
                surface,
                &RECT {
                    left: 0,
                    top: 0,
                    right: 80,
                    bottom: 32,
                },
                brush,
            );
            let _ = DeleteObject(brush);
            let size = SIZE { cx: 80, cy: 32 };
            present_widget_surface(widget, surface, size).unwrap();
            // Mixing the former attributes-based redirection with explicit
            // submission is rejected by Windows; the capsule must use one path.
            SetLayeredWindowAttributes(widget, COLORREF(0), 255, LWA_ALPHA).unwrap();
            assert!(present_widget_surface(widget, surface, size).is_err());
            SetWindowLongPtrW(widget, GWL_EXSTYLE, ex_style);
            SetWindowLongPtrW(widget, GWL_EXSTYLE, ex_style | WS_EX_LAYERED.0 as isize);
            present_widget_surface(widget, surface, size).unwrap();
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
                present_widget_surface(widget, surface, size).unwrap();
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
            let demo = FindWindowW(w!("CodexUsageDemo"), w!("Codex · 演示控制")).is_ok();
            let class = if demo {
                w!("CodexUsageDemo")
            } else {
                w!("CodexUsageProduction")
            };
            let title = if demo {
                w!("Codex · 模拟任务")
            } else {
                w!("Codex · 真实数据")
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
                    w!("Codex · 演示控制")
                } else {
                    w!("Codex · 运行控制")
                },
            )
            .unwrap();
            let rect = native::get_window_rect_safe(widget).unwrap();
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
    fn empty_pro_reset_label_is_safe_to_paint() {
        use super::*;
        unsafe {
            let dc = CreateCompatibleDC(None);
            assert!(!dc.is_invalid());
            let canvas = Canvas {
                dc,
                dpi: 96,
                bg: 0,
                fg: 0xffffff,
                muted: 0x888888,
                border: 0x444444,
                dark: true,
            };
            canvas.label("", 20, 159, 360, 17, 12, canvas.muted);
            canvas.label("尊贵的Pro没有限制", 164, 97, 216, 38, 17, canvas.muted);
            let _ = DeleteDC(dc);
        }
    }
    #[test]
    fn narrow_quota_fill_keeps_full_height_and_fixed_left_edge() {
        for width in 0..=110 {
            let (x, y, w, h) = super::quota_fill_geometry(width);
            assert!(x >= 114 && y >= 10 && x + w <= 224 && y + h <= 30);
            assert_eq!((x, y, h), (114, 10, 20));
            assert_eq!(w, width);
        }
    }
    #[test]
    fn quota_flow_only_runs_for_visible_nonempty_quota_with_motion_enabled() {
        use super::quota_effect_visible;
        assert!(quota_effect_visible(5, false, 1., 72., true));
        assert!(quota_effect_visible(0, false, 8., 72., true));
        assert!(!quota_effect_visible(0, false, 2., 72., true));
        assert!(!quota_effect_visible(1, false, 8., 72., true));
        assert!(!quota_effect_visible(5, false, 8., 0., true));
        assert!(!quota_effect_visible(5, false, 8., 72., false));
    }
    #[test]
    fn compact_quota_preserves_zero_and_proportional_low_quota_widths() {
        use super::*;
        assert_eq!(quota_bar_width(0.), 0);
        assert_eq!(quota_bar_width(1.), 1);
        assert_eq!(quota_bar_width(5.), 6);
        assert_eq!(quota_bar_width(20.), 22);
        assert_eq!(quota_bar_width(72.), 79);
        assert_eq!(quota_bar_width(100.), 110);
        assert_eq!(quota_bar_color(72., true), 0x4f805f);
        assert_eq!(quota_bar_color(72., false), 0xa5cba4);
        assert_eq!(quota_bar_color(0., true), 0x8b4541);
        for p in 0..=100 {
            assert!((0..=110).contains(&quota_bar_width(p as f64)));
        }
    }
    #[test]
    fn current_task_matches_capsule_and_connection_errors_do_not_invent_tasks() {
        for scene in [0, 1, 2, 3, 4, 7] {
            assert_eq!(super::current_demo_task(scene).unwrap().1, scene);
        }
        for scene in [5, 6, 8, 9, 10] {
            assert!(super::current_demo_task(scene).is_none());
        }
        assert_eq!(super::current_demo_task(1).unwrap().0, "额度组件 · 会话 A");
        assert_eq!(super::current_demo_task(2).unwrap().0, "文档整理 · 会话 B");
    }
    use super::*;
    #[test]
    fn all_unread_states_retain_status_identity() {
        for scene in [0, 1, 2, 3, 4, 6, 7, 8, 9, 10] {
            assert_eq!(capsule_scene(scene, false), Some(scene));
        }
        assert_eq!(capsule_scene(5, false), None);
    }
    #[test]
    fn only_result_reminders_clear_when_viewed() {
        for scene in [3, 4, 7] {
            assert_eq!(capsule_scene(scene, true), None);
        }
        for scene in [1, 2, 6, 8, 9, 10] {
            assert_eq!(capsule_scene(scene, true), Some(scene));
        }
    }
    #[test]
    fn unknown_alternates_like_running_without_acknowledging_or_inventing_quota() {
        for seen in [false, true] {
            for seconds in [0., 5.9, 6.1, 6.2, 8., 11.1, 11.3, 11.4, 22.8] {
                assert_eq!(
                    widget_opacity(8, seen, seconds, false),
                    work_opacity(seconds, false)
                );
                assert_eq!(
                    widget_schedule(8, seen, seconds, true),
                    work_schedule(seconds, true)
                );
                assert_eq!(widget_opacity(8, seen, seconds, true), 1.0);
                assert_eq!(widget_schedule(8, seen, seconds, false), WorkSchedule::Idle);
                assert_eq!(capsule_scene(8, seen), Some(8));
            }
        }
        assert_eq!(widget_opacity(8, false, 8., false), 0.);
        assert!(quota_effect_visible(8, false, 8., 87., true));
        assert!(!quota_effect_visible(8, false, 2., 87., true));
        assert!(!quota_effect_visible(8, false, 8., 0., true));
    }
    #[test]
    fn unread_completion_alternates_and_stops_after_viewing_or_reduced_motion() {
        for seconds in [0.0, 1.0, 2.9, 3.0, 4.5, 5.9, 6.0] {
            assert_eq!(
                widget_opacity(3, false, seconds, false),
                widget_opacity(0, false, seconds, false)
            );
            assert_eq!(
                widget_schedule(3, false, seconds, true),
                widget_schedule(0, false, seconds, true)
            );
            assert_eq!(widget_opacity(3, true, seconds, false), 0.0);
            assert_eq!(widget_schedule(3, true, seconds, true), WorkSchedule::Idle);
            assert_eq!(widget_opacity(3, false, seconds, true), 1.0);
            assert_eq!(
                widget_schedule(3, false, seconds, false),
                WorkSchedule::Idle
            );
        }
    }
    #[test]
    fn status_pulses_never_rotate_into_quota() {
        for scene in [1, 2, 4, 6, 7, 9, 10] {
            for time in [0.0, 1.0, 3.5, 5.9, 21.0] {
                assert_eq!(
                    widget_schedule(scene, false, time, true),
                    WorkSchedule::Frames
                );
                assert_eq!(
                    widget_schedule(scene, false, time, false),
                    WorkSchedule::Idle
                );
            }
        }
        assert!(matches!(
            widget_schedule(0, false, 8.0, true),
            WorkSchedule::WakeAfter(_)
        ));
        assert_eq!(widget_schedule(5, false, 1.0, true), WorkSchedule::Idle);
        assert_eq!(widget_schedule(3, true, 1.0, true), WorkSchedule::Idle);
    }
    #[test]
    fn status_palette_matches_september_24_design() {
        assert_eq!(state_color(1, true), 0xe5c18d);
        assert_eq!(state_color(2, false), 0x71519b);
        assert_eq!(state_color(6, true), 0xe4b58e);
        assert_ne!(state_color(6, true), state_color(4, true));
        assert_eq!(glow(1.0, true), 0.0);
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
    #[test]
    fn colors_interpolate_and_clamp() {
        assert_eq!(quota_color(72., true), 0x96c189);
        assert_eq!(quota_color(72., false), 0x4d7536);
        assert_eq!(quota_color(-1., true), 0xea786c);
        assert_eq!(quota_color(120., true), 0x7bc89f);
    }
    #[test]
    fn animation_timing_and_reduced_motion() {
        assert_eq!(work_opacity(0., false), 1.);
        assert!((work_opacity(6.1, false) - 0.5).abs() < 0.0001);
        assert_eq!(work_opacity(6.2, false), 0.);
        assert_eq!(work_opacity(4., true), 1.);
        assert_eq!(work_opacity(11.4, false), 1.);
    }
}
