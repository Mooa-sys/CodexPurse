//! Native UI checks use an explicit clock and in-memory GDI+ canvases.
use super::{
    ink::{Canvas, Engine},
    input::{Drag, Input, Request, HOLD, LATCH},
    model::{Style, Target::*, Task},
    surface::{bar, panel, redraw_panel_status, BAR_H, BAR_W, H, W},
};
use crate::demo::fixture;

fn closed() -> Input {
    let mut input = Input::new();
    input.dismiss();
    input.fraction = 0.;
    input
}

#[test]
fn single_click_waits_for_double_click_and_only_acknowledges_on_open() {
    let data = fixture(3, false);
    let mut input = closed();
    input.down(Widget, 120., 20.);
    input.tick(0.05, &data);
    assert_eq!(input.up(Widget, &data), Request::None);
    assert_eq!(input.tick(input.double_delay - 0.01, &data), Request::None);
    assert!(!input.open);
    assert_eq!(input.tick(input.double_delay + 0.01, &data), Request::Read);
    assert!(input.open);
    assert_eq!(input.tick(0.7, &data), Request::None);
}

#[test]
fn double_click_returns_only_on_second_release_and_drag_cancels_it() {
    let data = fixture(4, false);
    for drag in [false, true] {
        let mut input = closed();
        input.down(Widget, 120., 20.);
        assert_eq!(input.up(Widget, &data), Request::None);
        input.tick(0.12, &data);
        assert_eq!(input.down(Widget, 120., 20.), Request::None);
        if drag {
            input.motion(180., 20., 100.);
            assert_eq!(input.offset, 60.);
            assert_eq!(input.up(Widget, &data), Request::None);
        } else {
            assert_eq!(input.up(Widget, &data), Request::OpenCodex);
        }
        assert_eq!(input.tick(1., &data), Request::None);
        assert!(!input.open);
    }
}

#[test]
fn long_press_previews_without_acknowledging_and_can_change_to_drag() {
    let data = fixture(3, false);
    let mut input = closed();
    input.down(Widget, 120., 20.);
    assert_eq!(input.tick(HOLD, &data), Request::None);
    assert!(input.display() && !input.open);
    assert_eq!(input.up(Widget, &data), Request::None);
    assert!(!input.display());
    input.down(Widget, 120., 20.);
    input.tick(0.6, &data);
    input.motion(360., 20., 100.);
    assert_eq!(input.drag, Drag::Move);
    assert_eq!(input.offset, 100.);
    input.motion(-70., 20., 100.);
    assert_eq!(input.offset, -100.);
    assert_eq!(input.up(Nothing, &data), Request::None);
    assert!(!input.display());
    input.activate(Home, &data);
    assert_eq!(input.offset, 0.);
}

#[test]
fn upward_pull_latches_with_tolerance_and_releases_the_logo_smoothly() {
    let data = fixture(3, false);
    let mut input = closed();
    input.down(Widget, 120., 20.);
    input.motion(120., 20. - LATCH, 100.);
    input.motion(120., 20. - 65., 100.);
    assert_eq!(input.lift, 1.);
    assert_eq!(input.up(Nothing, &data), Request::Read);
    assert!(input.open);
    input.tick(0.08, &data);
    assert_eq!(input.lift, 1.);
    input.tick(0.17, &data);
    assert!((input.lift - 0.5).abs() < 0.01);
    input.tick(0.25, &data);
    assert_eq!(input.lift, 0.);
    assert!(input.open);
}

#[test]
fn retreat_or_escape_during_pull_does_not_acknowledge_a_result() {
    let data = fixture(4, false);
    for escape in [false, true] {
        let mut input = closed();
        input.down(Widget, 120., 20.);
        input.motion(120., -80., 100.);
        if escape {
            assert_eq!(input.escape(&data), Request::None);
        } else {
            input.motion(120., -30., 100.);
        }
        assert_eq!(input.up(Widget, &data), Request::None);
        assert_eq!(input.tick(1., &data), Request::None);
        assert!(!input.display());
    }
}

#[test]
fn settings_only_acknowledge_on_returning_to_details() {
    let data = fixture(3, false);
    let mut input = closed();
    assert_eq!(input.activate(Settings, &data), Request::None);
    assert!(input.style.settings && input.open);
    assert_eq!(input.escape(&data), Request::Read);
    assert!(!input.style.settings && input.open);
    assert_eq!(input.escape(&data), Request::None);
    assert!(!input.open);
}

#[test]
fn high_resolution_wheel_and_flip_only_switch_between_two_fresh_windows() {
    let data = fixture(0, false);
    let mut input = Input::new();
    input.wheel(-59, &data);
    assert!(!input.weekly);
    input.wheel(-61, &data);
    assert!(input.weekly);
    input.wheel(-120, &data);
    assert!(input.weekly);
    input.wheel(120, &data);
    assert!(!input.weekly);
    assert_eq!(input.product_hit(194., 301., &data), Flip);
    for scene in [6, 9, 10, 11, 12, 13] {
        let limited = fixture(scene, false);
        assert_eq!(input.product_hit(194., 301., &limited), Nothing);
        input.activate(Flip, &limited);
        input.wheel(-120, &limited);
        assert!(!input.weekly, "unexpected switch in scene {scene}");
    }
}

#[test]
fn reduced_motion_skips_transitions_and_respects_the_system_preference() {
    let data = fixture(1, false);
    let mut input = closed();
    input.style.system_reduced = true;
    input.down(Widget, 120., 20.);
    input.motion(120., -80., 100.);
    input.up(Nothing, &data);
    assert_eq!(input.lift, 0.);
    input.activate(Flip, &data);
    input.tick(0.01, &data);
    assert_eq!(input.fraction, 1.);
    assert_eq!(input.style.turn, 1.);
    assert!(!input.pending());
    input.activate(Settings, &data);
    assert_eq!(input.product_hit(330., 210., &data), Nothing);
    input.activate(Reduce, &data);
    assert!(!input.style.reduced);
}

#[test]
fn refresh_only_requests_one_reload_during_its_animation() {
    let data = fixture(0, false);
    let mut input = Input::new();
    assert_eq!(input.product_hit(304., 34., &data), Refresh);
    assert_eq!(input.activate(Refresh, &data), Request::Reload);
    input.tick(0.1, &data);
    assert_eq!(input.activate(Refresh, &data), Request::None);
    input.tick(1., &data);
    assert_eq!(input.activate(Refresh, &data), Request::Reload);
}

#[test]
fn partial_status_redraw_matches_a_full_panel_at_common_dpi_scales() {
    let _graphics = Engine::start();
    let data = fixture(0, false);
    assert_eq!(data.task, Task::Working);
    for light in [false, true] {
        for scale in [1., 1.25, 1.5, 2.] {
            let frame = || Canvas::new((W * scale).ceil() as i32, (H * scale).ceil() as i32, scale);
            let (partial, full) = (frame(), frame());
            let mut style = Style {
                light,
                ..Default::default()
            };
            panel(&partial, &data, &style);
            partial.flush();
            style.time = 0.4;
            panel(&full, &data, &style);
            full.flush();
            assert!(partial.bytes != full.bytes, "working wave did not move");
            redraw_panel_status(&partial, &data, &style);
            partial.flush();
            if partial.bytes != full.bytes {
                let changes: Vec<_> = partial
                    .bytes
                    .chunks_exact(4)
                    .zip(full.bytes.chunks_exact(4))
                    .enumerate()
                    .filter(|(_, (a, b))| a != b)
                    .map(|(index, x)| (index % partial.w as usize, index / partial.w as usize, x))
                    .collect();
                eprintln!(
                    "{} pixels {:?} ... {:?}",
                    changes.len(),
                    &changes[..changes.len().min(5)],
                    changes.last()
                );
            }
            assert!(
                partial.bytes == full.bytes,
                "partial redraw differs at scale {scale}, light={light}"
            );
        }
    }
}

// Compare against a clear pixel on the same gradient row. The contour must
// leave negative space inside the icon and no tinted plate around it.
fn check_icon(c: &Canvas, cx: usize, cy: usize, r: usize, reference: usize) {
    c.flush();
    let mut painted = 0;
    for y in cy - r - 3..cy + r + 3 {
        let row = y * c.w as usize * 4;
        let pixel = |x: usize| &c.bytes[row + x * 4..row + x * 4 + 4];
        for x in cx - r - 3..cx + r + 3 {
            if pixel(x) == pixel(reference) {
                continue;
            }
            assert!(
                (cx - r..cx + r).contains(&x) && (cy - r..cy + r).contains(&y),
                "background behind status icon at {x},{y}"
            );
            painted += 1;
        }
    }
    assert!(
        painted > 0 && painted < 3 * r * r,
        "unexpected icon coverage: {painted}"
    );
}

#[test]
fn panel_and_widget_status_glyphs_leave_the_underlying_gradient_visible() {
    let _graphics = Engine::start();
    for light in [false, true] {
        let style = Style {
            light,
            ..Default::default()
        };
        for scene in [0, 1, 2, 3, 4, 5] {
            let data = fixture(scene, false);
            let details = Canvas::new(W as i32, H as i32, 1.);
            panel(&details, &data, &style);
            check_icon(&details, 42, 400, 12, 67);
            if data.task != Task::None {
                let widget = Canvas::new(BAR_W as i32, BAR_H as i32, 1.);
                bar(&widget, &data, &style, 0.);
                check_icon(&widget, 170, 20, 8, 156);
            }
        }
    }
}
#[test]
fn cold_start_cost_does_not_skip_the_opening_frames() {
    let data = fixture(1, false);
    let mut ui = closed();
    ui.activate(Widget, &data);
    ui.sync_motion(0.);
    ui.begin_reveal(0.048);
    assert_eq!(ui.panel_alpha(), 0);
    ui.tick(0.059, &data);
    assert!((ui.fraction - 0.05).abs() < 0.0001);
    assert!(ui.panel_alpha() > 0 && ui.panel_alpha() < 255);
    ui.tick(0.27, &data);
    assert_eq!(ui.panel_alpha(), 255);
    assert!(!ui.animating());
}
#[test]
fn reveal_timing_survives_idle_pointer_activity_and_reversals() {
    let data = fixture(1, false);
    let mut ui = Input::new();
    ui.escape(&data);
    let start = 259200.;
    ui.sync_motion(start);
    assert_eq!(ui.fraction, 1.);
    ui.tick(start + 0.016, &data);
    assert!((ui.fraction - (1. - 0.016 / 0.22)).abs() < 0.0001);
    // Pointer events stamp style.time but cannot stall the progress clock.
    ui.style.time = (start + 0.109) as f32;
    ui.tick(start + 0.110, &data);
    assert!((ui.fraction - 0.5).abs() < 0.0001);
    ui.activate(Widget, &data);
    ui.sync_motion(start + 0.111);
    assert!((ui.fraction - 0.5).abs() < 0.0001);
    ui.tick(start + 0.166, &data);
    assert!((ui.fraction - 0.75).abs() < 0.0001);
    ui.tick(start + 0.225, &data);
    assert_eq!(ui.fraction, 1.);
    assert!(!ui.pending());
}
#[test]
fn keep_settings_while_closing_and_skip_motion_as_soon_as_requested() {
    let data = fixture(1, false);
    let mut ui = Input::new();
    ui.activate(Settings, &data);
    ui.activate(Widget, &data);
    ui.sync_motion(2.);
    ui.tick(2.1, &data);
    assert!(ui.style.settings && ui.fraction > 0. && ui.fraction < 1.);
    ui.style.system_reduced = true;
    ui.sync_motion(2.11);
    assert_eq!(ui.fraction, 0.);
    assert!(!ui.style.settings && !ui.animating());
    ui.activate(Widget, &data);
    ui.sync_motion(2.12);
    assert_eq!(ui.fraction, 1.);
}
#[test]
fn deadlines_do_not_request_compositor_frames() {
    let data = fixture(1, false);
    let mut ui = closed();
    ui.down(Widget, 40., 40.);
    assert!(ui.pending() && !ui.animating());
    ui.up(Widget, &data);
    assert!(ui.pending() && !ui.animating());
    ui.tick(0.26, &data);
    assert!(ui.animating());
    ui.tick(0.51, &data);
    ui.notice("已刷新");
    assert!(ui.pending() && !ui.animating());
}
#[test]
fn transition_uses_native_pixels_at_rest_and_resets_between_views() {
    use super::motion::{PanelCache, PAD};
    use super::surface::shadow;
    let _graphics = Engine::start();
    let mut cache = PanelCache::default();
    let mut ui = Input::new();
    let data = fixture(0, false);
    for scale in [1., 1.25, 1.5, 2.] {
        for light in [false, true] {
            ui.style.light = light;
            let pad = (PAD as f32 * scale) as i32;
            for step in [0, 8, 22, 44, 68, 84, 97, 100] {
                ui.fraction = step as f32 / 100.;
                ui.style.time = step as f32 / 100.;
                let actual = cache.show(&data, &ui, scale, 74.);
                actual.flush();
                if step < 100 {
                    let center = actual.w as usize / 2;
                    let bottom = actual.h as usize - pad as usize;
                    let at = |y: usize| actual.bytes[(y * actual.w as usize + center) * 4 + 3];
                    assert_eq!(at(bottom - 5), 255, "empty panel at {step}");
                    assert_eq!(at(0), 0, "dirty top margin");
                }
                if scale == 1. && !light {
                    if let Some(root) = std::env::var_os("INTELLIQ_TEST_FRAMES") {
                        std::fs::create_dir_all(&root).unwrap();
                        actual.png(
                            std::path::Path::new(&root)
                                .join(format!("reveal-{step}.png"))
                                .to_str()
                                .unwrap(),
                        );
                    }
                }
            }
            let rest = cache.show(&data, &ui, scale, 74.);
            let expected = Canvas::new(rest.w, rest.h, scale);
            expected.shift(PAD as f32, PAD as f32);
            shadow(&expected, W, H, 26., light, 36.);
            panel(&expected, &data, &ui.style);
            expected.flush();
            assert!(
                rest.bytes == expected.bytes,
                "mismatch at {scale} light={light}"
            );
            cache.invalidate();
            let signed_out = cache.show(&fixture(9, false), &ui, scale, 74.);
            assert!(signed_out.bytes != expected.bytes);
            cache.hide();
        }
    }
}
