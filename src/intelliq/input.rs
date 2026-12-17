//! State machine with an explicit clock in seconds. Independent of HWND and sample data.
use super::{model::*, surface::*};
use Target::*;
pub const LATCH: f32 = 76.;
pub const HOLD: f32 = 0.24;
const TRANSIT: f32 = 0.22;
// Track elapsed transition time independently of pointer and keyboard timestamps.
// A reversal starts at the last displayed position and covers only the remaining distance.
#[derive(Clone, Copy, Default)]
struct Travel {
    origin: f32,
    start: f64,
    to: bool,
    running: bool,
}
impl Travel {
    fn sample(&mut self, now: f64, value: &mut f32, to: bool, duration: f32, still: bool) {
        let end = u8::from(to) as f32;
        if still || *value == end {
            *value = end;
            self.running = false;
        } else if !self.running || self.to != to {
            *self = Self {
                origin: *value,
                start: now,
                to,
                running: true,
            };
        } else {
            let delta = (now - self.start).max(0.) as f32 / duration;
            *value = if to {
                (self.origin + delta).min(1.)
            } else {
                (self.origin - delta).max(0.)
            };
            self.running = *value != end;
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Drag {
    #[default]
    Idle,
    Start,
    Move,
    Peek,
}
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Request {
    #[default]
    None,
    OpenCodex,
    Reload,
    Read,
}
#[derive(Clone, Copy, Default)]
pub struct Input {
    pub style: Style,
    pub open: bool,
    pub fraction: f32,
    reveal: Travel,
    flip: Travel,
    pub weekly: bool,
    pub drag: Drag,
    pub lift: f32,
    settle: Option<(f32, f32)>,
    pub offset: f32,
    second: bool,
    latched: bool,
    start: (f32, f32),
    when: f32,
    old_offset: f32,
    notified: f32,
    refresh_start: Option<f32>,
    wheel: i32,
    pending_click: Option<f32>,
    pub double_delay: f32,
}
impl Input {
    pub fn new() -> Self {
        Self {
            open: true,
            fraction: 1.,
            double_delay: 0.25,
            style: Style {
                theme: 1,
                ..Default::default()
            },
            ..Default::default()
        }
    }
    pub fn display(&self) -> bool {
        self.open || self.drag == Drag::Peek
    }
    pub fn animating(&self) -> bool {
        self.settle.is_some()
            || self.fraction != self.display() as u8 as f32
            || self.style.turn != self.weekly as u8 as f32
            || (self.refresh_start.is_some() && !self.style.still())
    }
    pub fn pending(&self) -> bool {
        self.animating()
            || self.drag == Drag::Start
            || self.pending_click.is_some()
            || !self.style.notice.is_empty()
            || self.refresh_start.is_some()
    }
    pub fn sync_motion(&mut self, now: f64) {
        let show = self.display();
        let still = self.style.still();
        self.reveal
            .sample(now, &mut self.fraction, show, TRANSIT, still);
        self.flip
            .sample(now, &mut self.style.turn, self.weekly, 0.28, still);
        if !show && self.fraction == 0. {
            self.style.settings = false;
        }
    }
    /// The first visible frame starts the animation, not the earlier request
    /// to allocate a window, initialize fonts and prepare the native surface.
    pub fn begin_reveal(&mut self, now: f64) {
        if self.display() && !self.style.still() {
            self.fraction = 0.;
            self.reveal = Travel {
                origin: 0.,
                start: now,
                to: true,
                running: true,
            };
        }
    }
    pub fn panel_alpha(&self) -> u8 {
        let t = (self.fraction * 5.).min(1.);
        (255. * t * t * (3. - 2. * t)).round() as u8
    }
    pub fn notice(&mut self, s: &'static str) {
        self.style.notice = s;
        self.notified = self.style.time;
    }
    pub fn tick(&mut self, timestamp: impl Into<f64>, d: &Data) -> Request {
        let timestamp = timestamp.into();
        let now = timestamp as f32;
        self.style.time = now;
        if let Some((start, initial)) = self.settle {
            let t = ((now - start) / 0.14).clamp(0., 1.);
            if t >= 1. || self.style.still() {
                self.lift = 0.;
                self.settle = None;
            } else {
                self.lift = initial * (1. - t * t * (3. - 2. * t));
            }
        }
        if !self.style.notice.is_empty() && now - self.notified > 1.65 {
            self.style.notice = "";
        }
        if let Some(start) = self.refresh_start {
            self.style.refresh = ((now - start) / 0.85).max(0.001);
            if self.style.refresh >= 1. {
                self.style.refresh = 0.;
                self.refresh_start = None;
            }
        }
        if self.drag == Drag::Start && now - self.when >= HOLD && !self.open {
            self.drag = Drag::Peek;
        }
        let mut req = Request::None;
        if self.pending_click.is_some_and(|deadline| now >= deadline) {
            self.pending_click = None;
            req = self.activate(Widget, d);
            self.style.focus = Nothing;
        }
        if !d.switchable() {
            self.weekly = false;
        }
        self.sync_motion(timestamp);
        req
    }
    pub fn activate(&mut self, id: Target, d: &Data) -> Request {
        match id {
            Widget => {
                self.open = !self.open;
                self.style.notice = "";
                self.style.focus = Nothing;
                if self.open {
                    self.style.settings = false;
                    return Request::Read;
                }
            }
            Flip if d.switchable() => self.weekly = !self.weekly,
            Settings => {
                self.open = true;
                self.style.settings = true;
                self.style.notice = "";
                self.style.focus = Back;
            }
            Back => {
                self.style.settings = false;
                self.style.focus = Settings;
                return Request::Read;
            }
            Theme(t) => {
                self.style.theme = t;
                if t > 0 {
                    self.style.light = t == 2;
                }
            }
            Reduce if !self.style.system_reduced => self.style.reduced = !self.style.reduced,
            Home => self.offset = 0.,
            Refresh if self.refresh_start.is_none() => {
                self.refresh_start = Some(self.style.time);
                self.style.refresh = 0.001;
                return Request::Reload;
            }
            Return => return Request::OpenCodex,
            _ => {}
        }
        Request::None
    }
    pub fn cancel(&mut self) {
        self.settle = None;
        self.second = false;
        self.latched = false;
        self.pending_click = None;
        self.style.press = Nothing;
        self.drag = Drag::Idle;
        self.lift = 0.;
    }
    pub fn dismiss(&mut self) {
        self.cancel();
        self.open = false;
        self.style.notice = "";
        self.style.focus = Nothing;
    }
    pub fn escape(&mut self, d: &Data) -> Request {
        if self.drag != Drag::Idle || self.pending_click.is_some() {
            self.cancel();
        } else if self.style.settings {
            return self.activate(Back, d);
        } else {
            self.dismiss();
        }
        Request::None
    }
    pub fn down(&mut self, id: Target, x: f32, y: f32) -> Request {
        let second = self
            .pending_click
            .take()
            .is_some_and(|deadline| self.style.time <= deadline);
        self.style.focus = Nothing;
        self.second = id == Widget
            && second
            && (self.start.0 - x).abs() <= 5.
            && (self.start.1 - y).abs() <= 5.;
        self.latched = false;
        self.lift = 0.;
        self.settle = None;
        self.start = (x, y);
        self.old_offset = self.offset;
        self.when = self.style.time;
        self.style.press = id;
        if id == Widget {
            self.drag = Drag::Start;
        }
        Request::None
    }
    pub fn motion(&mut self, x: f32, y: f32, limit: f32) {
        let dx = x - self.start.0;
        let dy = self.start.1 - y;
        if self.drag == Drag::Start || (self.drag == Drag::Peek && self.lift < 0.1) {
            if dx.abs() >= 6. && dx.abs() >= dy.abs() {
                self.drag = Drag::Move;
                self.second = false;
                self.lift = 0.;
            } else if dy > 6. && !self.open {
                self.drag = Drag::Peek;
            } else if dy.abs() > 6. {
                self.second = false;
                self.style.press = Nothing;
                self.drag = Drag::Idle;
            }
        }
        if self.drag == Drag::Move {
            self.offset = (self.old_offset + dx).clamp(-limit, limit);
        }
        if self.drag == Drag::Peek {
            self.latched = if self.latched { dy >= 60. } else { dy >= LATCH };
            self.lift = if self.latched {
                1.
            } else {
                (dy / LATCH).clamp(0., 1.)
            };
        }
    }
    pub fn up(&mut self, id: Target, d: &Data) -> Request {
        let drag = self.drag;
        let active = self.style.press;
        self.style.press = Nothing;
        self.drag = Drag::Idle;
        match drag {
            Drag::Peek => {
                let latch = self.latched;
                if !self.style.still() && self.lift > 0. {
                    self.settle =
                        Some((self.style.time + if latch { 0.10 } else { 0. }, self.lift));
                } else {
                    self.lift = 0.;
                }
                self.latched = false;
                if latch {
                    self.open = true;
                    self.style.settings = false;
                    return Request::Read;
                }
            }
            Drag::Start if id == Widget && self.style.time - self.when < HOLD => {
                if self.second {
                    self.second = false;
                    return Request::OpenCodex;
                }
                self.pending_click = Some(self.when + self.double_delay);
            }
            Drag::Idle if id == active && active != Nothing => {
                let out = self.activate(id, d);
                self.style.focus = Nothing;
                return out;
            }
            _ => {}
        }
        Request::None
    }
    pub fn wheel(&mut self, dy: i32, d: &Data) {
        if self.style.settings || !d.switchable() {
            return;
        }
        if dy.signum() != self.wheel.signum() {
            self.wheel = 0;
        }
        self.wheel += dy;
        if self.wheel.abs() >= 120 {
            self.weekly = self.wheel < 0;
            self.wheel = 0;
        }
    }
    pub fn product_hit(&self, x: f32, y: f32, d: &Data) -> Target {
        if !self.open || self.fraction < 0.85 || !(0.0..W).contains(&x) || !(0.0..H).contains(&y) {
            return Nothing;
        }
        if self.style.settings {
            match (x, y) {
                (15.0..=55.0, 14.0..=54.0) => Back,
                (24.0..=364.0, 116.0..=160.0) => Theme(((x - 24.) / 113.34) as u8),
                (20.0..=368.0, 182.0..=244.0) if !self.style.system_reduced => Reduce,
                (20.0..=368.0, 252.0..=313.0) => Home,
                _ => Nothing,
            }
        } else {
            match (x, y) {
                (284.0..=324.0, 14.0..=54.0) => Refresh,
                (328.0..=368.0, 14.0..=54.0) => Settings,
                (241.0..=367.0, 378.0..=422.0) => Return,
                (105.0..=283.0, 275.0..=323.0) if d.switchable() => Flip,
                _ => Nothing,
            }
        }
    }
}
