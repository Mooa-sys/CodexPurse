//! The settled panel is always rendered at native DPI. Transitions sample that
//! same surface, without laying out text or rebuilding the shadow on each tick.
use super::{
    ink::Canvas,
    input::Input,
    model::{Data, Style, Target, Task},
    surface::{self, BAR_H, BAR_W, GAP, H, W},
};

pub const PAD: i32 = 40;
#[derive(Default)]
pub struct PanelCache {
    shadow: Option<(bool, Canvas)>,
    content: Option<(Style, Canvas)>,
    scratch: Option<Canvas>,
}
impl PanelCache {
    pub fn invalidate(&mut self) {
        self.content = None;
    }
    pub fn hide(&mut self) {
        // Only the non-personalized shadow can survive a close.
        self.content = None;
        self.scratch = None;
    }
    pub fn show(&mut self, data: &Data, ui: &Input, k: f32, anchor: f32) -> &Canvas {
        let px = |n: f32| (n * k).round() as i32;
        let pad = px(PAD as f32);
        let width = px(W) + 2 * pad;
        let height = px(H) + 2 * pad;
        let canvas = || {
            let c = Canvas::new(width, height, k);
            c.shift(pad as f32 / k, pad as f32 / k);
            c
        };
        let style = &ui.style;
        if self
            .shadow
            .as_ref()
            .is_none_or(|(light, c)| *light != style.light || c.w != width || c.h != height)
        {
            self.hide();
            let shadow = canvas();
            surface::shadow(&shadow, W, H, 26., style.light, 36.);
            shadow.flush();
            self.shadow = Some((style.light, shadow));
        }
        let normalize = |id| {
            if id == Target::Widget {
                Target::Nothing
            } else {
                id
            }
        };
        let key = Style {
            time: 0.,
            notice: "",
            hover: normalize(style.hover),
            press: normalize(style.press),
            focus: normalize(style.focus),
            ..*style
        };
        if self.content.as_ref().is_none_or(|(prev, _)| *prev != key) {
            let mut c = self.content.take().map(|(_, c)| c).unwrap_or_else(canvas);
            c.bytes
                .copy_from_slice(&self.shadow.as_ref().unwrap().1.bytes);
            surface::panel(&c, data, style);
            c.flush();
            self.content = Some((key, c));
        } else if data.task == Task::Working
            && !style.settings
            && !style.still()
            && ui.fraction == 1.
        {
            let c = &self.content.as_ref().unwrap().1;
            surface::redraw_panel_status(c, data, style);
            c.flush();
        }
        let source = &self.content.as_ref().unwrap().1;
        if ui.fraction >= 1. && ui.drag != super::input::Drag::Peek && style.notice.is_empty() {
            return source;
        }
        let scratch = self.scratch.get_or_insert_with(canvas);
        if ui.fraction >= 1. {
            scratch.bytes.copy_from_slice(&source.bytes);
        } else {
            let t = ui.fraction;
            // The same position in either direction, with a gentle start and
            // finish. A mid-flight reversal retraces the same path.
            let q = t * t * (3. - 2. * t);
            let zoom = (BAR_W + (W - BAR_W) * q) / W;
            let h = BAR_H + (H - BAR_H) * q;
            let x = px(anchor * (1. - q)) + pad - (pad as f32 * zoom).round() as i32;
            let y = px((H - h) + (GAP - 6.) * (1. - q)) + pad - (pad as f32 * zoom).round() as i32;
            let bottom = pad + px(18.);
            let cut = (pad + px(h / zoom) - px(18.)).min(height - bottom);
            scratch.reveal(source, x, y, zoom, cut, bottom);
            // Feather the moving cut, keeping it out of the rounded outline.
            // Shorten the fade as the last line of type settles into place.
            let edge = (y + (cut as f32 * zoom).round() as i32 - pad) as f32 / k;
            let fade = (12. * zoom)
                .min((H - h).max(0.) * 0.55)
                .min((h - 42.).max(0.) * 0.45);
            if fade > 1. {
                let bg = surface::Palette::new(style.light).bg;
                scratch.grad(
                    anchor * (1. - q) + 2.,
                    edge - fade,
                    W * zoom - 4.,
                    fade + 0.5,
                    0.,
                    bg & 0xffffff,
                    bg,
                );
            }
        }
        scratch
    }
}
