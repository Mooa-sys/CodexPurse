//! Clock-driven motion, independent of HWNDs and message delivery cadence.
use keyframe::functions::Linear;
use keyframe::{ease, functions::EaseInOut};
use std::time::Instant;

const PANEL_SECONDS: f64 = 0.180;
const PULSE_SECONDS: f64 = 2.0;
const STATUS_SECONDS: f64 = 6.0;
const FADE_SECONDS: f64 = 0.2;
const QUOTA_START: f64 = STATUS_SECONDS + FADE_SECONDS;
const QUOTA_END: f64 = QUOTA_START + 5.0;
const CYCLE_SECONDS: f64 = QUOTA_END + FADE_SECONDS;

pub struct ValueMotion {
    from: f64,
    target: f64,
    current: f64,
    started: Instant,
}
impl ValueMotion {
    pub fn new(value: f64, now: Instant) -> Self {
        Self {
            from: value,
            target: value,
            current: value,
            started: now,
        }
    }
    pub fn advance(&mut self, now: Instant) {
        let phase = (now.saturating_duration_since(self.started).as_secs_f64() / 0.65).min(1.0);
        self.current = if phase >= 1.0 {
            self.target
        } else {
            ease(EaseInOut, self.from, self.target, phase)
        };
    }
    pub fn target(&mut self, value: f64, now: Instant, reduced: bool) {
        self.advance(now);
        self.from = self.current;
        self.target = value;
        self.started = now;
        if reduced {
            self.finish();
        }
    }
    pub fn finish(&mut self) {
        self.current = self.target;
        self.from = self.target;
    }
    pub fn value(&self) -> f64 {
        self.current
    }
    pub fn active(&self) -> bool {
        self.current != self.target
    }
}

pub struct PanelMotion {
    phase: f64,
    target: f64,
    sampled_at: Instant,
}

impl PanelMotion {
    pub fn new(now: Instant) -> Self {
        Self {
            phase: 0.0,
            target: 0.0,
            sampled_at: now,
        }
    }
    pub fn advance(&mut self, now: Instant) {
        let delta = now.saturating_duration_since(self.sampled_at).as_secs_f64() / PANEL_SECONDS;
        self.sampled_at = now;
        self.phase = if self.target > self.phase {
            (self.phase + delta).min(self.target)
        } else {
            (self.phase - delta).max(self.target)
        };
    }
    pub fn target(&mut self, open: bool, now: Instant, reduced: bool) {
        // Sample the old direction first, then reverse at exactly that phase.
        self.advance(now);
        self.target = if open { 1.0 } else { 0.0 };
        if reduced {
            self.finish();
        }
    }
    pub fn finish(&mut self) {
        self.phase = self.target;
    }
    pub fn active(&self) -> bool {
        self.phase != self.target
    }
    pub fn value(&self) -> f64 {
        ease(EaseInOut, 0.0, 1.0, self.phase)
    }
}

#[derive(Debug, PartialEq)]
pub enum WorkSchedule {
    Idle,
    Frames,
    WakeAfter(u32),
}

pub fn work_schedule(seconds: f64, enabled: bool) -> WorkSchedule {
    if !enabled {
        return WorkSchedule::Idle;
    }
    let phase = seconds.rem_euclid(CYCLE_SECONDS);
    if !(QUOTA_START..QUOTA_END).contains(&phase) {
        WorkSchedule::Frames
    } else {
        WorkSchedule::WakeAfter(((QUOTA_END - phase) * 1000.0).ceil().max(1.0) as u32)
    }
}

pub fn work_opacity(seconds: f64, reduced: bool) -> f64 {
    if reduced {
        return 1.0;
    }
    let t = seconds.rem_euclid(CYCLE_SECONDS);
    if t < STATUS_SECONDS {
        1.0
    } else if t < QUOTA_START {
        ease(EaseInOut, 1.0, 0.0, (t - STATUS_SECONDS) / FADE_SECONDS)
    } else if t < QUOTA_END {
        0.0
    } else {
        ease(EaseInOut, 0.0, 1.0, (t - QUOTA_END) / FADE_SECONDS)
    }
}

pub fn work_glow(seconds: f64, reduced: bool) -> f64 {
    let phase = seconds.rem_euclid(CYCLE_SECONDS);
    // Keep the original pulse speed independent of the display duration.
    // Fade out at its current brightness; fade back in at the next cycle's dim endpoint.
    if phase >= QUOTA_START {
        0.0
    } else {
        glow(phase.min(STATUS_SECONDS), reduced)
    }
}

pub fn glow(seconds: f64, reduced: bool) -> f64 {
    if reduced {
        return 0.0;
    }
    let t = seconds.rem_euclid(PULSE_SECONDS);
    if t < 1.0 {
        ease(EaseInOut, 0.0, 1.0, t)
    } else {
        ease(EaseInOut, 1.0, 0.0, t - 1.0)
    }
}

pub struct QuotaParticle {
    pub x: f64,
    pub y: f64,
    pub radius: f64,
    pub opacity: f64,
}

// Reference: Codex fast-mode track, 14 staggered particles moving right to left,
// around 1.9 s per traversal with 20% speed variation and soft end fades.
pub fn quota_particle(seconds: f64, index: usize) -> QuotaParticle {
    let random = |salt: usize| ((index * 73 + salt * 37 + index * salt * 11) % 101) as f64 / 100.0;
    let duration = 1.9 / (0.8 + random(21) * 0.4);
    let phase = (seconds / duration + index as f64 / 14.0).rem_euclid(1.0);
    let fade = (phase / 0.08).min((1.0 - phase) / 0.08).clamp(0.0, 1.0);
    QuotaParticle {
        x: ease(Linear, 1.0, 0.0, phase),
        y: 0.12 + random(23) * 0.76,
        radius: 1.5 * (0.5 + random(12) * 0.45),
        opacity: (0.4 + random(11) * 0.6) * fade,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn value_motion_animates_both_extremes_and_retargets_without_jumping() {
        let now = Instant::now();
        let mut m = ValueMotion::new(0., now);
        m.target(100., now, false);
        m.advance(now + Duration::from_millis(325));
        assert!((m.value() - 50.).abs() < 1e-8);
        m.advance(now + Duration::from_millis(650));
        assert_eq!(m.value(), 100.);
        assert!(!m.active());
        m.target(0., now + Duration::from_millis(650), false);
        m.advance(now + Duration::from_millis(975));
        assert!((m.value() - 50.).abs() < 1e-8);
        m.target(100., now + Duration::from_millis(975), false);
        assert!((m.value() - 50.).abs() < 1e-8);
        m.advance(now + Duration::from_millis(1625));
        assert_eq!(m.value(), 100.);
        m.target(0., now + Duration::from_millis(1625), false);
        m.advance(now + Duration::from_secs(3));
        assert_eq!(m.value(), 0.);
        assert!(!m.active());
    }
    #[test]
    fn value_motion_reduced_motion_snaps_to_requested_value() {
        let now = Instant::now();
        let mut m = ValueMotion::new(100., now);
        m.target(0., now, true);
        assert_eq!(m.value(), 0.);
        assert!(!m.active());
    }
    #[test]
    fn quota_particles_travel_right_to_left_and_stay_bounded() {
        for index in 0..14 {
            for t in [0.0, 0.4, 1.9, 30.0, 3600.0] {
                let p = quota_particle(t, index);
                assert!((0.0..=1.0).contains(&p.x));
                assert!((0.12..=0.88).contains(&p.y));
                assert!((0.0..=1.0).contains(&p.opacity));
            }
        }
        assert!(quota_particle(0.3, 0).x < quota_particle(0.1, 0).x);
        assert_eq!(quota_particle(0.0, 0).opacity, 0.0);
    }
    #[test]
    fn pulse_speed_stays_two_seconds_with_six_second_status_and_five_second_quota() {
        for cycle in [0., CYCLE_SECONDS, CYCLE_SECONDS * 4.] {
            for (t, brightness) in [
                (0., 0.),
                (1., 1.),
                (2., 0.),
                (3., 1.),
                (4., 0.),
                (5., 1.),
                (6., 0.),
            ] {
                assert!((work_glow(cycle + t, false) - brightness).abs() < 1e-8);
                assert!((work_opacity(cycle + t, false) - 1.).abs() < 1e-8);
            }
            assert!((work_opacity(cycle + 6.1, false) - 0.5).abs() < 1e-8);
            assert_eq!(work_opacity(cycle + 8., false), 0.);
            assert_eq!(work_glow(cycle + 11.3, false), 0.);
            assert_eq!(work_glow(cycle + 1., true), 0.);
        }
    }
    #[test]
    fn reverses_without_a_position_jump_or_restarting_duration() {
        let t = Instant::now();
        let mut m = PanelMotion::new(t);
        m.target(true, t, false);
        m.advance(t + Duration::from_millis(72));
        let before = m.value();
        m.target(false, t + Duration::from_millis(72), false);
        assert_eq!(m.value(), before);
        m.advance(t + Duration::from_millis(90));
        assert!(m.value() < before);
        let before = m.value();
        m.target(true, t + Duration::from_millis(90), false);
        assert_eq!(m.value(), before);
        m.advance(t + Duration::from_millis(216));
        assert!(!m.active());
        assert_eq!(m.value(), 1.0);
    }
    #[test]
    fn reversal_samples_between_timer_ticks() {
        let t = Instant::now();
        let mut m = PanelMotion::new(t);
        m.target(true, t, false);
        m.target(false, t + Duration::from_millis(90), false);
        assert!((m.value() - 0.5).abs() < 1e-8);
        m.advance(t + Duration::from_millis(180));
        assert!(!m.active());
        assert_eq!(m.value(), 0.0);
    }
    #[test]
    fn reduced_motion_snaps_and_never_schedules_frames() {
        let t = Instant::now();
        let mut m = PanelMotion::new(t);
        m.target(true, t, false);
        m.advance(t + Duration::from_millis(40));
        m.finish();
        assert_eq!(m.value(), 1.0);
        assert!(!m.active());
        m.target(false, t + Duration::from_millis(50), true);
        assert_eq!(m.value(), 0.0);
        assert!(!m.active());
        assert_eq!(work_schedule(1.0, false), WorkSchedule::Idle);
    }
    #[test]
    fn static_quota_uses_a_deadline_not_a_frame_timer() {
        assert_eq!(work_schedule(6.1, true), WorkSchedule::Frames);
        assert_eq!(
            work_schedule(QUOTA_START, true),
            WorkSchedule::WakeAfter(5000)
        );
        assert_eq!(work_schedule(QUOTA_END, true), WorkSchedule::Frames);
        assert_eq!(work_schedule(0.0, false), WorkSchedule::Idle);
        assert_eq!(work_opacity(8.0, false), 0.0);
    }
    #[test]
    fn delayed_ticks_land_at_the_endpoint_without_overshoot() {
        let t = Instant::now();
        let mut m = PanelMotion::new(t);
        m.target(true, t, false);
        m.advance(t + Duration::from_secs(10));
        assert_eq!(m.value(), 1.0);
        assert!(!m.active());
    }
}
