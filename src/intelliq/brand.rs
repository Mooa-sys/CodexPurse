//! IntelliQ: a lower-case i doubles as the tail of an open Q.
//! The shape, exported paths and hand-off gesture share a 32-unit grid.
use super::ink::*;

pub const ZH: &str = "智量";
pub const EN: &str = "IntelliQ";
#[cfg(test)]
pub const TANGERINE: Color = 0xffff5a19;

#[derive(Clone, Copy)]
struct Geometry {
    center: Pt,
    angle: f32,
    radius: f32,
    width: f32,
    sweep: f32,
    dot_radius: f32,
    head: Pt,
    from: Pt,
    to: Pt,
}
impl Geometry {
    fn new(size: f32, lift: f32) -> Self {
        let t = lift.clamp(0., 1.);
        let compact = size <= 17.;
        let angle = 45. + 45. * t;
        let center = (15.35 + 0.65 * t, 15.35);
        let a = if compact { 45. } else { 42. };
        let sweep = 360. - 2. * a;
        let radius = 12.;
        let width = if compact { 5.65 } else { 5.8 };
        let dot_radius = if compact { 2.95 } else { 3. };
        let locate = |r| polar(center.0, center.1, r, angle);
        let head = locate(-4.05);
        let from = locate(if compact { 4.86 } else { 4.6 });
        // Keep the tail optically on the same baseline as it straightens.
        let to = locate(12.3 / angle.to_radians().sin());
        Self {
            center,
            angle: angle + a,
            radius,
            width,
            sweep,
            dot_radius,
            head,
            from,
            to,
        }
    }
}
pub fn mark(c: &Canvas, x: f32, y: f32, size: f32, col: Color) {
    monogram(c, x, y, size, col, 0.);
}
pub fn monogram(c: &Canvas, x: f32, y: f32, size: f32, col: Color, lift: f32) {
    let s = c.save();
    c.shift(x - size * 0.5, y - size * 0.5);
    c.scale(size / 32.);
    let q = Geometry::new(size, lift);
    c.arc(
        q.center.0, q.center.1, q.radius, q.angle, q.sweep, q.width, col,
    );
    c.dot(q.head.0, q.head.1, q.dot_radius, col);
    c.line(q.from, q.to, q.width, col);
    c.restore(s);
}
pub fn wordmark(c: &Canvas, x: f32, y: f32, k: f32, fg: Color, en: Color) {
    let st = c.save();
    c.shift(x, y);
    c.scale(k);
    c.left(0., -0.25, 42., 18., Zb, fg, ZH);
    c.left(44., -0.35, 85., 16.5, Sb, en, EN);
    c.restore(st);
}
#[cfg(test)]
pub fn app_icon(c: &Canvas, x: f32, y: f32, size: f32) {
    let s = c.save();
    c.shift(x, y);
    let r = size * 0.246;
    let pad = if size < 32. { 0. } else { size * 0.012 };
    // A continuous rim, with no horizontal join on the sides.
    let rim = if size >= 40. { size * 0.009 } else { 0. };
    if rim > 0. {
        c.grad(
            pad,
            pad,
            size - 2. * pad,
            size - 2. * pad,
            r,
            0xffffcc91,
            0xffde3606,
        );
    }
    let m = pad + rim;
    c.grad(
        m,
        m,
        size - 2. * m,
        size - 2. * m,
        r - rim,
        if size < 24. { 0xffff6822 } else { 0xffff8636 },
        0xfff23e0a,
    );
    let ratio = if size < 24. {
        0.81
    } else if size <= 32. {
        0.76
    } else {
        0.692
    };
    mark(c, size * 0.504, size * 0.504, size * ratio, 0xfffffdf7);
    c.restore(s);
}
#[cfg(test)]
pub fn svg(size: u16) -> String {
    let q = Geometry::new(size as f32, 0.);
    let (x, y) = q.center;
    let (ax, ay) = polar(x, y, q.radius, q.angle);
    let (bx, by) = polar(x, y, q.radius, q.angle + q.sweep);
    let (dx, dy) = q.head;
    let (fx, fy) = q.from;
    let (tx, ty) = q.to;
    let radius = q.radius;
    let width = q.width;
    let dot = q.dot_radius;
    let rgb = TANGERINE & 0xffffff;
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 32 32" role="img" aria-label="{ZH} {EN}">
  <g stroke="#{rgb:06x}" fill="none" stroke-width="{width}" stroke-linecap="round">
    <path d="M {ax:.5} {ay:.5} A {radius} {radius} 0 1 1 {bx:.5} {by:.5}"/>
    <path d="M {fx:.5} {fy:.5} L {tx:.5} {ty:.5}"/>
  </g>
  <circle cx="{dx:.5}" cy="{dy:.5}" r="{dot}" fill="#{rgb:06x}"/>
</svg>
"##
    )
}
#[test]
fn logo_assets_follow_the_native_geometry() {
    let _engine = Engine::start();
    let icon = Canvas::new(16, 16, 1.);
    app_icon(&icon, 0., 0., 16.);
    icon.flush();
    assert!(icon
        .bytes
        .chunks_exact(4)
        .any(|px| px[3] == 255 && px[0] > 230));
    assert!(svg(16).contains("stroke-width=\"5.65\""));
    assert_eq!(
        svg(512).trim(),
        include_str!("../../.github/intelliq-mark.svg")
            .replace("\r\n", "\n")
            .trim()
    );
}
