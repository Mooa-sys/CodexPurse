use super::ink::*;
use super::model::*;
pub fn icon(c: &Canvas, x: f32, y: f32, size: f32, color: Color, name: &str) {
    let id = c.save();
    c.shift(x, y);
    c.scale(size / 20.);
    let line = |a, b| c.line(a, b, 1.65, color);
    match name {
        "options" => {
            for (y, p) in [(-4., 3.), (4., -3.)] {
                line((-8., y), (p - 2.5, y));
                line((p + 2.5, y), (8., y));
                c.arc(p, y, 2.4, 0., 360., 1.6, color)
            }
        }
        "refresh" => {
            c.arc(0., 0., 6.9, 4., 314., 1.7, color);
            c.lines(&[(0.3, -4.6), (5.2, -4.6), (5.2, -9.5)], 1.7, color);
        }
        "swap" => {
            c.lines(&[(-7., -3.), (6., -3.), (2.8, -6.3)], 1.7, color);
            c.lines(&[(7., 3.), (-6., 3.), (-2.8, 6.3)], 1.7, color);
        }
        "go" => {
            line((-5.6, 5.6), (5.6, -5.6));
            c.lines(&[(-4., -5.6), (5.6, -5.6), (5.6, 4.)], 1.75, color);
        }
        "back" => {
            line((-7., 0.), (7., 0.));
            c.lines(&[(-1., -6.), (-7., 0.), (-1., 6.)], 1.75, color);
        }
        "tick" => c.lines(&[(-6., 0.), (-1.7, 4.3), (6.3, -4.2)], 2.1, color),
        "up" => c.lines(&[(-6., 2.5), (0., -3.), (6., 2.5)], 2., color),
        "close" => {
            line((-5., -5.), (5., 5.));
            line((-5., 5.), (5., -5.));
        }
        _ => {}
    }
    c.restore(id);
}
pub fn status(c: &Canvas, x: f32, y: f32, size: f32, color: Color, task: Task, time: f32) {
    let id = c.save();
    c.shift(x, y);
    c.scale(size / 24.);
    match task {
        Task::Working => {
            for (i, h) in [3., 6.5, 9.5, 5., 2.5].iter().enumerate() {
                let f = (time * 4.8 - i as f32 * 1.18).cos();
                let v = h * (0.77 + 0.23 * f) + 0.75;
                let u = (i as f32 - 2.) * 4.6;
                c.line((u, -v), (u, v), 2.7, color);
            }
        }
        Task::Waiting => {
            c.outline(-9.5, -9., 19., 15.5, 5.5, 1.95, color);
            c.line((-4., 10.), (0.5, 6.5), 1.95, color);
            for dx in [-4.4, 0., 4.4] {
                c.dot(dx, -1., 1.18, color);
            }
        }
        Task::Done | Task::Failed => {
            c.arc(0., 0., 9.4, 0., 360., 1.9, color);
            icon(
                c,
                0.,
                0.,
                15.,
                color,
                if task == Task::Done { "tick" } else { "close" },
            );
        }
        Task::None => c.line((-7., 0.), (7., 0.), 2., color),
    }
    c.restore(id);
}
