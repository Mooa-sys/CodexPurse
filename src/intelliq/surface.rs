//! Shared, side-effect free product surfaces. Metrics in DIP.
use super::{brand::*, glyph::*, ink::*, model::*};
pub const W: f32 = 388.;
pub const H: f32 = 442.;
pub const BAR_W: f32 = 240.;
pub const BAR_H: f32 = 40.;
pub const GAP: f32 = 26.;
const CX: f32 = W / 2.;
const CY: f32 = 197.;
#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color,
    pub top: Color,
    pub fg: Color,
    pub muted: Color,
    pub soft: Color,
    pub border: Color,
    pub track: Color,
    pub brand: Color,
    pub indigo: Color,
    pub light: bool,
}
impl Palette {
    pub fn new(light: bool) -> Self {
        if light {
            Self {
                bg: 0xfff7f7f4,
                top: 0xfffffefa,
                fg: 0xff202024,
                muted: 0xff66666d,
                soft: 0xffececea,
                border: 0x1809091a,
                track: 0xffdfdfdc,
                brand: 0xffff581e,
                indigo: 0xff6352dc,
                light,
            }
        } else {
            Self {
                bg: 0xff16171a,
                top: 0xff222327,
                fg: 0xfff6f6f4,
                muted: 0xffacadb5,
                soft: 0xff2b2c32,
                border: 0x20ffffff,
                track: 0xff404147,
                brand: 0xffff753e,
                indigo: 0xffb1a2ff,
                light,
            }
        }
    }
    fn signal(self, task: Task) -> Color {
        let col = match task {
            Task::Working => [0xffb5a6ff, 0xff6754d8],
            Task::Waiting => [0xffffb95f, 0xffa75203],
            Task::Done => [0xff6cdbad, 0xff008155],
            Task::Failed => [0xffff8181, 0xffc62434],
            Task::None => [self.muted; 2],
        };
        col[self.light as usize]
    }
    fn accent(self, idx: usize) -> Color {
        if idx == 1 {
            self.indigo
        } else {
            self.brand
        }
    }
}
fn shell(c: &Canvas, p: Palette, w: f32, h: f32, r: f32) {
    c.grad(0., 0., w, h, r, p.top, p.bg);
    c.outline(
        0.5,
        0.5,
        w - 1.,
        h - 1.,
        r - 0.5,
        1.,
        if p.light { 0xccffffff } else { 0x28ffffff },
    );
}
pub fn shadow(c: &Canvas, w: f32, h: f32, r: f32, light: bool, dist: f32) {
    let power = if light { 0.52 } else { 0.96 };
    for i in (1..=22).rev() {
        let u = i as f32 / 22.;
        let d = dist * u;
        c.rect(
            -d,
            -d * 0.58 + dist * 0.12,
            w + d * 2.,
            h + d * 2.,
            r + d,
            alpha(0xff0b0814, power * (1. - u).powi(2) * 0.048),
        );
    }
    c.rect(0., 1., w, h, r, alpha(INK, power * 0.12));
}
fn key(
    c: &Canvas,
    p: Palette,
    s: &Style,
    id: Target,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    base: Color,
) {
    let active = s.hover == id || s.press == id;
    let fill = if active {
        mix(
            if base == 0 { p.soft } else { base },
            p.fg,
            if s.press == id { 0.16 } else { 0.072 },
        )
    } else {
        base
    };
    if fill != 0 {
        c.rect(x, y, w, h, r, fill);
    }
    if s.focus == id {
        c.outline(x - 2., y - 2., w + 4., h + 4., r + 2., 1.8, p.indigo);
    }
}
fn header(c: &Canvas, p: Palette, s: &Style) {
    mark(c, 36., 34., 28., p.brand);
    wordmark(c, 59., 34., 1., p.fg, mix(p.fg, p.muted, 0.5));
    for (x, id, glyph) in [
        (304., Target::Refresh, "refresh"),
        (348., Target::Settings, "options"),
    ] {
        key(c, p, s, id, x - 18., 16., 36., 36., 18., 0);
        if glyph == "refresh" && s.refresh > 0. {
            if s.still() {
                icon(c, x, 34., 19., p.brand, "refresh")
            } else {
                c.arc(x, 34., 7., s.refresh * 580., 263., 1.9, p.brand);
            }
        } else {
            icon(c, x, 34., 19., p.muted, glyph)
        }
    }
}
fn hue(p: Palette, i: usize, k: f32) -> u32 {
    let (a, b) = if i == 0 {
        if p.light {
            (0xffff491b, 0xffff942e)
        } else {
            (0xffff531c, 0xffffb55b)
        }
    } else if p.light {
        (0xff5342c8, 0xff957dff)
    } else {
        (0xff8764ff, 0xffd1c7ff)
    };
    mix(a, b, k)
}
fn band(c: &Canvas, p: Palette, i: usize, value: f32, weight: f32) {
    let r = 98. + 22. * weight;
    let a = 138. + 264. * value;
    let col = mix(p.accent(i), hue(p, i, value), weight);
    if weight < 1. {
        let k = 1. - weight;
        c.arc(CX, CY, r, 138., 264., 3.5, alpha(p.track, k));
        if value > 0. {
            c.arc(CX, CY, r, 138., 264. * value, 3.5, alpha(p.accent(i), k));
        }
    }
    if weight > 0. {
        for j in 0..100 {
            let t = (j as f32 + 0.5) / 100.;
            let point = |v| polar(CX, CY, v, 138. + 264. * t);
            let color = if t < value { hue(p, i, t) } else { p.track };
            c.line(
                point(r - 9. * weight),
                point(r + 9. * weight),
                3.15,
                alpha(color, weight),
            );
        }
    }
    if value > 0. {
        let (x, y) = polar(CX, CY, r, a);
        if weight > 0. {
            for j in (1..10).rev() {
                c.dot(
                    x,
                    y,
                    8. + j as f32 * 1.22,
                    alpha(col, weight * if p.light { 0.018 } else { 0.037 }),
                )
            }
        }
        c.dot(x, y, 6.2 + 2.2 * weight, p.bg);
        c.dot(x, y, 4.35 + 1.75 * weight, col);
        if weight > 0. {
            c.dot(x, y, 2.55 * weight, if p.light { PAPER } else { p.bg });
        }
    }
}
fn dial(c: &Canvas, p: Palette, d: &Data, s: &Style) {
    let center = d.selected(s.turn >= 0.5);
    let other = 1 - center;
    let progress = if d.switchable() {
        s.turn * s.turn * (3. - 2. * s.turn)
    } else {
        center as f32
    };
    // A band changes its radius and weight, never its data angle or identity.
    if d.quotas[center].percent().is_some() {
        for i in [other, center] {
            if let Some(percent) = d.quotas[i].percent() {
                let weight = if i == 1 { progress } else { 1. - progress };
                band(c, p, i, percent as f32 / 100., weight);
            }
        }
    } else {
        // Never imply a zero balance if telemetry is missing.
        for i in 0..40 {
            let (x, y) = polar(CX, CY, 117., 138. + 264. * i as f32 / 39.);
            c.dot(x, y, 1.7, p.track);
        }
    }
    let dy = -4.
        + if d.switchable() {
            (progress - center as f32) * 14.
        } else {
            0.
        };
    if let Quota::Fresh(v, reset) = d.quotas[center] {
        let n = percentage(v);
        let dx = if center == 0 { 40. } else { 32. };
        c.dot(CX - dx, 147. + dy, 3.7, p.accent(center));
        c.mid(
            CX + 7.,
            146. + dy,
            14.,
            Zh,
            p.fg,
            ["5 小时剩余", "周剩余"][center],
        );
        let size = if n.len() >= 3 { 67. } else { 75. };
        let width = c.measure(Sb, size, &n);
        let x = CX - (width + c.measure(Sb, 28., "%") + 3.) * 0.5;
        c.left(x, 192. + dy, width + 12., size, Sb, p.fg, &n);
        c.left(
            x + width + 3.,
            211. + dy - (75. - size) * 0.36,
            42.,
            28.,
            Sb,
            p.fg,
            "%",
        );
        c.mid(CX, 245. + dy, 13., Zh, p.muted, reset);
    } else {
        let label = if d.quotas[other] == Quota::Pro {
            "周剩余额度"
        } else {
            "剩余额度"
        };
        c.mid(CX, 146., 14., Zh, p.muted, label);
        c.mid(CX, 191., 28., Zb, p.fg, d.health.label());
        if let Some((at, history)) = d.history() {
            c.mid(CX, 234., 13., Zh, p.muted, at);
            c.mid(CX, 296., 13., Zh, p.muted, &history);
            return;
        }
        c.mid(
            CX,
            234.,
            13.,
            Zh,
            p.muted,
            match d.health {
                Health::SignedOut => "请在 Codex 中登录",
                Health::Offline => "任务状态来自本机记录",
                Health::Loading => "正在等待额度数据",
                _ => "暂时没有可用的额度数据",
            },
        );
    }
    match d.quotas[other] {
        Quota::Fresh(v, reset) => {
            let id = Target::Flip;
            key(c, p, s, id, CX - 86., 282., 172., 39., 19.5, p.soft);
            c.outline(CX - 85.5, 282.5, 171., 38., 19., 1., p.border);
            let label = ["5 小时剩余", "周剩余"][other];
            let amount = format!("{}%", percentage(v));
            let lw = c.measure(Zh, 13., label);
            let nw = c.measure(Sb, 16., &amount);
            let x = CX - (7. + 8. + lw + 8. + nw + 12. + 16.) * 0.5;
            c.dot(x + 3.5, 301.5, 3.6, p.accent(other));
            c.left(x + 15., 301., lw + 5., 13., Zh, p.fg, label);
            c.left(x + 23. + lw, 300.5, nw + 6., 16., Sb, p.fg, &amount);
            icon(c, x + 43. + lw + nw, 301.5, 16., p.muted, "swap");
            c.mid(CX, 336., 12., Zh, p.muted, reset);
        }
        Quota::Pro => {
            c.mid(CX, 298., 14., Zh, p.fg, "尊贵的Pro没有限制");
            c.mid(CX, 325., 12., Zh, p.muted, "5 小时额度");
        }
        Quota::Old(..) => {}
        Quota::Missing => {
            if d.quotas[center].percent().is_some() {
                c.mid(
                    CX,
                    305.,
                    13.,
                    Zh,
                    p.muted,
                    ["5 小时额度未提供", "周额度未提供"][other],
                );
            }
        }
    }
}
fn panel_status(c: &Canvas, d: &Data, s: &Style) {
    let col = Palette::new(s.light).signal(d.task);
    status(c, 42., 400., 22., col, d.task, s.time());
}

pub fn redraw_panel_status(c: &Canvas, d: &Data, s: &Style) {
    // Restore the same section of the panel gradient before drawing a new wave.
    let frame = c.save();
    c.clip(28., 385., 28., 30.);
    shell(c, Palette::new(s.light), W, H, 26.);
    panel_status(c, d, s);
    c.restore(frame);
}
fn footer(c: &Canvas, p: Palette, d: &Data, s: &Style) {
    c.rect(23., 357., W - 46., 1., 0., p.border);
    panel_status(c, d, s);
    c.left(74., 389., 156., 14., Zb, p.fg, d.task.label());
    c.left(74., 410., 161., 12., Zh, p.muted, d.title);
    let id = Target::Return;
    let button = if s.press == id {
        mix(p.fg, p.bg, 0.25)
    } else if s.hover == id {
        mix(p.fg, p.bg, 0.11)
    } else {
        p.fg
    };
    if s.focus == id {
        c.outline(240., 378., 128., 44., 22., 2., p.indigo);
    }
    c.rect(243., 381., 122., 38., 19., button);
    c.mid(293., 400., 13., Zb, p.bg, "返回 Codex");
    icon(c, 344., 400., 14., p.bg, "go");
}
/// A common anchor for the review stage and the desktop host. The reveal
/// stays above the widget, even when the panel is clamped near a screen edge.
pub fn rise(c: &Canvas, d: &Data, s: &Style, widget_x: f32, q: f32) {
    if q == 1. {
        shadow(c, W, H, 26., s.light, 36.);
        panel(c, d, s);
        return;
    }
    let w = BAR_W + (W - BAR_W) * q;
    let h = BAR_H + (H - BAR_H) * q;
    let r = 20. + 6. * q;
    let id = c.save();
    c.shift(widget_x * (1. - q), (H - h) + (GAP - 6.) * (1. - q));
    shadow(c, w, h, r, s.light, 14. + q * 22.);
    c.grad(
        0.,
        0.,
        w,
        h,
        r,
        Palette::new(s.light).top,
        Palette::new(s.light).bg,
    );
    c.clip_round(w, h, r);
    let scale = w / W;
    c.scale(scale);
    panel(c, d, s);
    c.restore(id);
}
pub fn panel(c: &Canvas, d: &Data, s: &Style) {
    let p = Palette::new(s.light);
    shell(c, p, W, H, 26.);
    if s.settings {
        preferences(c, p, s);
        return;
    }
    header(c, p, s);
    dial(c, p, d, s);
    footer(c, p, d, s);
}
pub fn bar(c: &Canvas, d: &Data, s: &Style, lift: f32) {
    let p = Palette::new(s.light);
    shell(c, p, BAR_W, BAR_H, 20.);
    if s.hover == Target::Widget {
        c.rect(1., 1., 238., 38., 19., alpha(p.fg, 0.05))
    }
    if s.focus == Target::Widget {
        c.outline(1., 1., 238., 38., 19., 1.8, p.indigo);
    }
    monogram(c, 21., 20., 21., p.brand, if s.still() { 0. } else { lift });
    let idx = d.compact_index(s.turn >= 0.5);
    let task = if d.seen && d.task.result() {
        Task::None
    } else {
        d.task
    };
    let has_task = task != Task::None;
    let x = 40.;
    if let Quota::Fresh(v, reset) = d.quotas[idx] {
        if v == 0. {
            c.left(
                x,
                19.5,
                110.,
                13.,
                Zb,
                p.signal(Task::Failed),
                ["5 小时已用尽", "周额度已用尽"][idx],
            );
        } else {
            let label = ["5 小时剩余", "周剩余"][idx];
            let number = format!("{}%", percentage(v));
            let size = if number.len() > 3 { 14. } else { 16. };
            let a = c.measure(Zh, 12., label);
            let start = x + 2.;
            c.left(start, 19.5, 68., 12., Zh, p.fg, label);
            c.left(start + a + 6., 19., 52., size, Bold, p.fg, &number);
        }
        if !has_task {
            let parts: Vec<_> = reset.split_whitespace().collect();
            let t = match parts.as_slice() {
                ["今天", hour, "重置"] => format!("{hour} 重置"),
                [month, "月", day, "日", hour, "重置"] => format!("{month}/{day} {hour}"),
                [date, hour, "重置"] => format!("{} {hour}", date.replace('-', "/")),
                _ => "时间未提供".into(),
            };
            c.text(148., 19.5, 78., 11.5, Zh, p.muted, 2, &t);
        }
    } else {
        c.mid(
            if has_task { 92. } else { 129. },
            19.5,
            13.,
            Zh,
            p.fg,
            d.health.label(),
        );
    }
    if has_task {
        c.rect(152., 12., 1., 16., 0., p.border);
        let color = p.signal(task);
        status(c, 170., 20., 16., color, task, s.time());
        c.mid(205., 19.5, 12., Zh, p.fg, task.label());
    }
}
fn preferences(c: &Canvas, p: Palette, s: &Style) {
    key(c, p, s, Target::Back, 17., 16., 36., 36., 18., 0);
    icon(c, 35., 34., 19., p.fg, "back");
    c.left(62., 33., 170., 16., Zb, p.fg, "偏好设置");
    c.left(24., 92., 180., 13., Zh, p.muted, "外观");
    c.rect(24., 116., 340., 44., 15., p.soft);
    for (i, label) in ["跟随系统", "深色", "浅色"].iter().enumerate() {
        let x = 24. + i as f32 * (340. / 3.);
        let sel = s.theme as usize == i;
        key(
            c,
            p,
            s,
            Target::Theme(i as u8),
            x + 4.,
            120.,
            105.3,
            36.,
            12.,
            if sel { p.bg } else { 0 },
        );
        c.mid(
            x + 56.66,
            138.,
            13.,
            if sel { Zb } else { Zh },
            if sel { p.fg } else { p.muted },
            label,
        );
    }
    key(c, p, s, Target::Reduce, 20., 182., 348., 62., 12., 0);
    c.left(29., 202., 198., 14., Zb, p.fg, "减少动画");
    c.left(
        29.,
        225.,
        248.,
        12.,
        Zh,
        p.muted,
        if s.system_reduced {
            "动画已由系统关闭"
        } else {
            "停止波形和表盘过渡"
        },
    );
    c.rect(
        316.,
        201.,
        42.,
        24.,
        12.,
        if s.system_reduced {
            p.muted
        } else if s.still() {
            p.brand
        } else {
            p.track
        },
    );
    c.dot(328. + 18. * (s.still() as i32 as f32), 213., 9., PAPER);
    c.rect(26., 248., 336., 1., 0., p.border);
    key(c, p, s, Target::Home, 20., 252., 348., 61., 12., 0);
    c.left(29., 282., 218., 14., Zh, p.fg, "恢复胶囊默认位置");
    icon(c, 337., 282., 18., p.muted, "refresh");
    c.rect(26., 317., 336., 1., 0., p.border);
    mark(c, CX, 364., 28., p.brand);
    let width = (44. + c.measure(Sb, 16.5, EN)) * 0.95;
    wordmark(
        c,
        CX - width / 2.,
        397.,
        0.95,
        p.fg,
        mix(p.fg, p.muted, 0.5),
    );
}
