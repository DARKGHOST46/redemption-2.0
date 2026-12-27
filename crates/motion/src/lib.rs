#![forbid(unsafe_code)]
//! Analytical damped springs, velocity-preserving interrupts, and synchronized Squircle morphing.

use std::time::{Duration, Instant};
use velvet_core::config::MotionStyle;
use velvet_core::squircle::{Rect, SquircleSpec};

/// Mass-normalized harmonic spring.
///
/// `omega` is undamped angular frequency (rad/s); `zeta` is the damping ratio
/// (`< 1.0` under-damped bounce, `1.0` critically damped, `> 1.0` over-damped).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    pub omega: f32,
    pub zeta: f32,
}

impl Spring {
    pub const fn new(omega: f32, zeta: f32) -> Self {
        Self { omega, zeta }
    }

    /// Period parameter expected by Windows `SpringScalarAnimation` (`1 / omega`).
    pub fn compositor_period(&self) -> Duration {
        Duration::from_secs_f32(1.0 / self.omega.max(0.1))
    }

    /// Exact analytical position and velocity `t` seconds after `(x0, v0)` targeting `target`.
    pub fn sample(&self, x0: f32, v0: f32, target: f32, t: f32) -> (f32, f32) {
        if t <= 0.0 {
            return (x0, v0);
        }
        let w = self.omega.max(0.1);
        let z = self.zeta.max(0.05);
        let d = x0 - target;

        if (z - 1.0).abs() < 1e-3 {
            let c = v0 + w * d;
            let e = (-w * t).exp();
            let x = target + (d + c * t) * e;
            let v = (c - w * (d + c * t)) * e;
            return (x, v);
        }

        if z < 1.0 {
            let wd = w * (1.0 - z * z).sqrt();
            let e = (-z * w * t).exp();
            let b = (v0 + z * w * d) / wd;
            let (sin_t, cos_t) = (wd * t).sin_cos();
            let offset = e * (d * cos_t + b * sin_t);
            let v = -z * w * offset + e * wd * (b * cos_t - d * sin_t);
            return (target + offset, v);
        }

        let q = w * (z * z - 1.0).sqrt();
        let r1 = -z * w + q;
        let r2 = -z * w - q;
        let c2 = (v0 - r1 * d) / (r2 - r1);
        let c1 = d - c2;
        let e1 = (r1 * t).exp();
        let e2 = (r2 * t).exp();
        (target + c1 * e1 + c2 * e2, c1 * r1 * e1 + c2 * r2 * e2)
    }

    /// Approximate settling time until the envelope decays below `eps` (e.g., `0.0005`).
    pub fn settle_time(&self, eps: f32) -> f32 {
        let w = self.omega.max(0.1);
        let z = self.zeta.max(0.05);
        let decay = if z <= 1.0 {
            z * w
        } else {
            w * (z - (z * z - 1.0).sqrt())
        };
        -eps.clamp(1e-6, 0.5).ln() / decay
    }

    /// Peak fractional overshoot for a unit step response (`0.0` when `zeta >= 1.0`).
    pub fn overshoot(&self) -> f32 {
        if self.zeta >= 1.0 {
            0.0
        } else {
            (-self.zeta * std::f32::consts::PI / (1.0 - self.zeta * self.zeta).sqrt()).exp()
        }
    }
}

/// Single scalar track supporting mid-flight velocity-preserving retargeting.
#[derive(Clone, Copy, Debug)]
pub struct SpringTrack {
    spring: Spring,
    from: f32,
    velocity: f32,
    target: f32,
    started_at: Instant,
    settled: bool,
}

impl SpringTrack {
    pub fn new(value: f32, now: Instant) -> Self {
        Self {
            spring: Spring::new(16.0, 1.0),
            from: value,
            velocity: 0.0,
            target: value,
            started_at: now,
            settled: true,
        }
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    pub fn sample_at(&self, now: Instant) -> (f32, f32) {
        if self.settled {
            return (self.target, 0.0);
        }
        let t = now.saturating_duration_since(self.started_at).as_secs_f32();
        if t >= self.spring.settle_time(0.0005) {
            return (self.target, 0.0);
        }
        self.spring.sample(self.from, self.velocity, self.target, t)
    }

    pub fn is_settled(&self, now: Instant) -> bool {
        self.settled
            || now.saturating_duration_since(self.started_at).as_secs_f32() >= self.spring.settle_time(0.0005)
    }

    pub fn snap(&mut self, value: f32, now: Instant) {
        self.from = value;
        self.velocity = 0.0;
        self.target = value;
        self.started_at = now;
        self.settled = true;
    }

    /// Retargets without snapping position or losing momentum. Returns initial velocity.
    pub fn retarget(&mut self, now: Instant, target: f32, spring: Option<Spring>) -> f32 {
        let Some(spring) = spring else {
            self.snap(target, now);
            return 0.0;
        };
        let (x, v) = self.sample_at(now);
        let already_there = (x - target).abs() < 1e-4 && v.abs() < 1e-3;
        self.spring = spring;
        self.from = x;
        self.velocity = v;
        self.target = target;
        self.started_at = now;
        self.settled = already_there;
        v
    }
}

/// Resolved animated state of a squircle box for a given timestamp.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SquircleFrame {
    pub spec: SquircleSpec,
    pub scale: f32,
    pub elevation: f32,
}

/// Synchronized spring morpher driving every geometric and depth property of a squircle box.
#[derive(Clone, Copy, Debug)]
pub struct SquircleMorph {
    x: SpringTrack,
    y: SpringTrack,
    w: SpringTrack,
    h: SpringTrack,
    radius: SpringTrack,
    smoothing: SpringTrack,
    scale: SpringTrack,
    elevation: SpringTrack,
}

impl SquircleMorph {
    pub fn new(spec: SquircleSpec, elevation: f32, now: Instant) -> Self {
        Self {
            x: SpringTrack::new(spec.rect.x, now),
            y: SpringTrack::new(spec.rect.y, now),
            w: SpringTrack::new(spec.rect.w.max(0.0), now),
            h: SpringTrack::new(spec.rect.h.max(0.0), now),
            radius: SpringTrack::new(spec.clamped_radius(), now),
            smoothing: SpringTrack::new(spec.clamped_smoothing(), now),
            scale: SpringTrack::new(1.0, now),
            elevation: SpringTrack::new(elevation.max(0.0), now),
        }
    }

    pub fn morph_to(
        &mut self,
        now: Instant,
        target: SquircleSpec,
        scale: f32,
        elevation: f32,
        spring: Option<Spring>,
    ) {
        self.x.retarget(now, target.rect.x, spring);
        self.y.retarget(now, target.rect.y, spring);
        self.w.retarget(now, target.rect.w.max(0.0), spring);
        self.h.retarget(now, target.rect.h.max(0.0), spring);
        self.radius.retarget(now, target.clamped_radius(), spring);
        self.smoothing.retarget(now, target.clamped_smoothing(), spring);
        self.scale.retarget(now, scale.clamp(0.5, 1.5), spring);
        self.elevation.retarget(now, elevation.max(0.0), spring);
    }

    pub fn frame_at(&self, now: Instant) -> SquircleFrame {
        let w = self.w.sample_at(now).0.max(0.0);
        let h = self.h.sample_at(now).0.max(0.0);
        let raw_r = self.radius.sample_at(now).0.max(0.0);
        let smoothing = self.smoothing.sample_at(now).0.clamp(0.0, 1.0);
        let spec = SquircleSpec::new(
            Rect::new(self.x.sample_at(now).0, self.y.sample_at(now).0, w, h),
            raw_r.min(w.min(h) * 0.5),
            smoothing,
        );
        SquircleFrame {
            spec,
            scale: self.scale.sample_at(now).0.clamp(0.5, 1.5),
            elevation: self.elevation.sample_at(now).0.max(0.0),
        }
    }

    pub fn is_settled(&self, now: Instant) -> bool {
        [
            &self.x,
            &self.y,
            &self.w,
            &self.h,
            &self.radius,
            &self.smoothing,
            &self.scale,
            &self.elevation,
        ]
        .into_iter()
        .all(|track| track.is_settled(now))
    }
}

/// Curated motion presets for squircle boxes and glass transitions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MotionProfile {
    pub style: MotionStyle,
    pub reduced_motion: bool,
}

impl MotionProfile {
    pub const fn new(style: MotionStyle, reduced_motion: bool) -> Self {
        Self {
            style,
            reduced_motion,
        }
    }

    fn spring(&self, omega: f32, zeta: f32) -> Option<Spring> {
        if self.reduced_motion {
            return None;
        }
        let (speed, effective_zeta) = match self.style {
            MotionStyle::Fluid => (1.0, zeta),
            MotionStyle::Snappy => (1.35, zeta.max(0.82)),
            MotionStyle::Calm => (0.95, 1.0),
        };
        Some(Spring::new(omega * speed, effective_zeta))
    }

    pub fn squircle_expand(&self) -> Option<Spring> {
        self.spring(16.0, 0.76)
    }

    pub fn squircle_collapse(&self) -> Option<Spring> {
        self.spring(21.0, 1.0)
    }

    pub fn squircle_press(&self) -> Option<Spring> {
        self.spring(30.0, 0.88)
    }

    pub fn squircle_hover(&self) -> Option<Spring> {
        self.spring(24.0, 0.86)
    }

    pub fn squircle_dock_wave(&self, normalized_proximity: f32) -> Option<Spring> {
        let p = normalized_proximity.clamp(0.0, 1.0);
        self.spring(20.0 + p * 6.0, 0.80 - p * 0.14)
    }

    pub fn list_scroll(&self) -> Option<Spring> {
        self.spring(18.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_converges_and_matches_overshoot() {
        let s = Spring::new(15.0, 0.7);
        let peak = (0..2000)
            .map(|i| s.sample(0.0, 0.0, 1.0, i as f32 / 1000.0).0)
            .fold(0.0, f32::max);
        assert!((peak - (1.0 + s.overshoot())).abs() < 1e-3);
        let (end_x, end_v) = s.sample(0.0, 0.0, 1.0, 4.0);
        assert!((end_x - 1.0).abs() < 1e-4);
        assert!(end_v.abs() < 1e-4);
    }

    #[test]
    fn analytical_velocity_matches_numerical_derivative() {
        for zeta in [0.45, 0.78, 1.0, 1.5] {
            let s = Spring::new(13.0, zeta);
            let h = 1e-3;
            for t in [0.04_f32, 0.18, 0.45] {
                let x_plus = s.sample(2.0, -3.0, 9.0, t + h).0;
                let x_minus = s.sample(2.0, -3.0, 9.0, t - h).0;
                let num_v = (x_plus - x_minus) / (2.0 * h);
                let ana_v = s.sample(2.0, -3.0, 9.0, t).1;
                assert!((num_v - ana_v).abs() < 0.05, "zeta={zeta} t={t}");
            }
        }
    }

    #[test]
    fn mid_flight_interrupt_preserves_position_and_velocity() {
        let t0 = Instant::now();
        let mut track = SpringTrack::new(0.0, t0);
        track.retarget(t0, 100.0, Some(Spring::new(16.0, 0.75)));

        let mid = t0 + Duration::from_millis(75);
        let (x_before, v_before) = track.sample_at(mid);
        track.retarget(mid, 25.0, Some(Spring::new(20.0, 1.0)));
        let (x_after, v_after) = track.sample_at(mid);

        assert!((x_before - x_after).abs() < 1e-3);
        assert!((v_before - v_after).abs() < 1e-2);
        assert!(v_after > 0.0);
    }

    #[test]
    fn squircle_morph_stays_valid_and_respects_reduced_motion() {
        let t0 = Instant::now();
        let pill = SquircleSpec::new(Rect::new(400.0, 980.0, 180.0, 48.0), 24.0, 0.65);
        let panel = SquircleSpec::new(Rect::new(280.0, 620.0, 420.0, 380.0), 28.0, 0.72);
        let mut morph = SquircleMorph::new(pill, 8.0, t0);
        let fluid = MotionProfile::new(MotionStyle::Fluid, false);
        morph.morph_to(t0, panel, 1.02, 22.0, fluid.squircle_expand());

        for ms in [0, 20, 60, 140, 260, 800] {
            let frame = morph.frame_at(t0 + Duration::from_millis(ms));
            assert!(frame.spec.rect.w.is_finite() && frame.spec.rect.w >= 0.0);
            assert!(frame.spec.rect.h.is_finite() && frame.spec.rect.h >= 0.0);
            assert!((0.0..=1.0).contains(&frame.spec.smoothing));
            assert!(frame.elevation >= 0.0);
        }

        let reduced = MotionProfile::new(MotionStyle::Fluid, true);
        morph.morph_to(t0, pill, 1.0, 6.0, reduced.squircle_collapse());
        assert!(morph.is_settled(t0));
        assert_eq!(morph.frame_at(t0).spec.rect, pill.rect);
    }

    #[test]
    fn calm_never_overshoots() {
        let calm = MotionProfile::new(MotionStyle::Calm, false);
        assert_eq!(calm.squircle_expand().unwrap().overshoot(), 0.0);
        assert_eq!(calm.squircle_dock_wave(1.0).unwrap().overshoot(), 0.0);
    }
}
