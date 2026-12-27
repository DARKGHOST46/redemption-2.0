//! G2-continuous squircle geometry, signed distance fields, and cubic Bezier path emission.

use serde::{Deserialize, Serialize};

/// A 2D point in logical display units (DIPs) or pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// A 2D size in logical display units (DIPs) or pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Size {
    pub w: f32,
    pub h: f32,
}

impl Size {
    pub const fn new(w: f32, h: f32) -> Self {
        Self { w, h }
    }
}

/// Axis-aligned rectangle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w.max(0.0)
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h.max(0.0)
    }

    pub fn center(&self) -> Point {
        Point::new(self.x + self.w.max(0.0) * 0.5, self.y + self.h.max(0.0) * 0.5)
    }

    pub fn inset(&self, dx: f32, dy: f32) -> Self {
        let w = (self.w - dx * 2.0).max(0.0);
        let h = (self.h - dy * 2.0).max(0.0);
        Self {
            x: self.x + dx,
            y: self.y + dy,
            w,
            h,
        }
    }

    pub fn contains_point(&self, pt: Point) -> bool {
        pt.x >= self.x && pt.x <= self.right() && pt.y >= self.y && pt.y <= self.bottom()
    }

    pub fn contains_rect(&self, inner: &Rect) -> bool {
        inner.x >= self.x
            && inner.y >= self.y
            && inner.right() <= self.right()
            && inner.bottom() <= self.bottom()
    }
}

/// Vector path command ready to convert to Direct2D `ID2D1PathGeometry` or SVG.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathCmd {
    MoveTo(Point),
    LineTo(Point),
    CubicTo { c1: Point, c2: Point, to: Point },
    Close,
}

/// Parameters defining a G2-continuous squircle box.
///
/// - `radius`: nominal corner radius in logical pixels.
/// - `smoothing`: `[0.0, 1.0]` curvature continuity blend.
///   `0.0` yields a standard circular rounded rectangle (`n = 2.0`),
///   `0.65` yields a smooth continuous squircle (`n = 3.625`),
///   `1.0` yields a hyper-squircle (`n = 4.5`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SquircleSpec {
    pub rect: Rect,
    pub radius: f32,
    pub smoothing: f32,
}

impl SquircleSpec {
    pub const DEFAULT_SMOOTHING: f32 = 0.72;

    pub const fn new(rect: Rect, radius: f32, smoothing: f32) -> Self {
        Self {
            rect,
            radius,
            smoothing,
        }
    }

    pub fn clamped_radius(&self) -> f32 {
        let half_min = self.rect.w.max(0.0).min(self.rect.h.max(0.0)) * 0.5;
        if !self.radius.is_finite() {
            return 0.0;
        }
        self.radius.clamp(0.0, half_min)
    }

    pub fn clamped_smoothing(&self) -> f32 {
        if !self.smoothing.is_finite() {
            return 0.0;
        }
        self.smoothing.clamp(0.0, 1.0)
    }

    /// Superellipse Lp exponent corresponding to `smoothing`.
    pub fn exponent(&self) -> f32 {
        2.0 + self.clamped_smoothing() * 2.5
    }

    /// Signed distance field value at `pt`.
    ///
    /// Negative inside, `0.0` on the boundary, positive outside.
    /// Safe for degenerate zero-size rectangles and zero-radius sharp corners.
    pub fn sdf(&self, pt: Point) -> f32 {
        let w = self.rect.w.max(0.0);
        let h = self.rect.h.max(0.0);
        let half_w = w * 0.5;
        let half_h = h * 0.5;
        if half_w == 0.0 || half_h == 0.0 {
            let cx = self.rect.x + half_w;
            let cy = self.rect.y + half_h;
            let dx = (pt.x - cx).abs() - half_w;
            let dy = (pt.y - cy).abs() - half_h;
            return dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0);
        }

        let r = self.clamped_radius();
        let cx = self.rect.x + half_w;
        let cy = self.rect.y + half_h;
        let qx = (pt.x - cx).abs() - (half_w - r);
        let qy = (pt.y - cy).abs() - (half_h - r);

        if r <= 1e-5 {
            return qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0);
        }

        let ox = qx.max(0.0);
        let oy = qy.max(0.0);
        let inside = qx.max(qy).min(0.0);

        if ox == 0.0 && oy == 0.0 {
            return inside - r;
        }

        let n = self.exponent();
        let corner_dist = if ox == 0.0 {
            oy
        } else if oy == 0.0 {
            ox
        } else {
            // Numerically stable Lp norm: scale by max component to prevent overflow/underflow.
            let m = ox.max(oy);
            let sx = ox / m;
            let sy = oy / m;
            m * (sx.powf(n) + sy.powf(n)).powf(1.0 / n)
        };

        corner_dist + inside - r
    }

    pub fn contains(&self, pt: Point) -> bool {
        self.sdf(pt) <= 0.0
    }

    /// Emits a closed clockwise G2-continuous squircle path using cubic Bezier corner curves.
    pub fn to_path(&self) -> Vec<PathCmd> {
        let w = self.rect.w.max(0.0);
        let h = self.rect.h.max(0.0);
        let l = self.rect.x;
        let t = self.rect.y;
        let r_edge = l + w;
        let b_edge = t + h;

        if w == 0.0 || h == 0.0 {
            return vec![PathCmd::MoveTo(Point::new(l, t)), PathCmd::Close];
        }

        let r = self.clamped_radius();
        if r <= 1e-5 {
            return vec![
                PathCmd::MoveTo(Point::new(l, t)),
                PathCmd::LineTo(Point::new(r_edge, t)),
                PathCmd::LineTo(Point::new(r_edge, b_edge)),
                PathCmd::LineTo(Point::new(l, b_edge)),
                PathCmd::Close,
            ];
        }

        let s = self.clamped_smoothing();
        let half_min = w.min(h) * 0.5;
        // Lead-in tangent length extends slightly past `r` as smoothing grows for smooth curvature ramp.
        let p = (r * (1.0 + s * 0.52)).min(half_min);
        // Circle kappa = 0.55228475; higher smoothing pulls control handles gently along the straight edges.
        let k = 0.552_284_8 + s * 0.14;
        let handle = (r * k).min(p);

        vec![
            PathCmd::MoveTo(Point::new(l + p, t)),
            // Top edge -> top-right corner
            PathCmd::LineTo(Point::new(r_edge - p, t)),
            PathCmd::CubicTo {
                c1: Point::new(r_edge - p + handle, t),
                c2: Point::new(r_edge, t + p - handle),
                to: Point::new(r_edge, t + p),
            },
            // Right edge -> bottom-right corner
            PathCmd::LineTo(Point::new(r_edge, b_edge - p)),
            PathCmd::CubicTo {
                c1: Point::new(r_edge, b_edge - p + handle),
                c2: Point::new(r_edge - p + handle, b_edge),
                to: Point::new(r_edge - p, b_edge),
            },
            // Bottom edge -> bottom-left corner
            PathCmd::LineTo(Point::new(l + p, b_edge)),
            PathCmd::CubicTo {
                c1: Point::new(l + p - handle, b_edge),
                c2: Point::new(l, b_edge - p + handle),
                to: Point::new(l, b_edge - p),
            },
            // Left edge -> top-left corner
            PathCmd::LineTo(Point::new(l, t + p)),
            PathCmd::CubicTo {
                c1: Point::new(l, t + p - handle),
                c2: Point::new(l + p - handle, t),
                to: Point::new(l + p, t),
            },
            PathCmd::Close,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn center_is_inside_and_far_point_is_outside() {
        let s = SquircleSpec::new(Rect::new(0.0, 0.0, 100.0, 60.0), 18.0, 0.65);
        assert!(s.contains(Point::new(50.0, 30.0)));
        assert!(s.sdf(Point::new(50.0, 30.0)) < -20.0);
        assert!(!s.contains(Point::new(-10.0, 30.0)));
        assert!(s.sdf(Point::new(-10.0, 30.0)) > 9.0);
    }

    #[test]
    fn boundary_continuity_at_edges() {
        let s = SquircleSpec::new(Rect::new(0.0, 0.0, 100.0, 100.0), 20.0, 0.6);
        // Midpoints of straight edges should lie exactly on the zero level set.
        assert!(s.sdf(Point::new(50.0, 0.0)).abs() < 1e-4);
        assert!(s.sdf(Point::new(100.0, 50.0)).abs() < 1e-4);
        assert!(s.sdf(Point::new(50.0, 100.0)).abs() < 1e-4);
        assert!(s.sdf(Point::new(0.0, 50.0)).abs() < 1e-4);
        // Transition points between edge and corner should also lie on the boundary.
        assert!(s.sdf(Point::new(20.0, 0.0)).abs() < 1e-4);
        assert!(s.sdf(Point::new(0.0, 20.0)).abs() < 1e-4);
    }

    #[test]
    fn smoothing_matches_circle_at_zero_and_is_fuller_above_zero() {
        let rect = Rect::new(0.0, 0.0, 100.0, 100.0);
        let circle = SquircleSpec::new(rect, 25.0, 0.0);
        let squircle = SquircleSpec::new(rect, 25.0, 0.6);

        // At 45 degrees from corner center (75, 75), distance on circle is 25 / sqrt(2).
        let diag = 25.0 * std::f32::consts::FRAC_1_SQRT_2;
        let on_circle_diag = Point::new(75.0 + diag, 75.0 + diag);
        assert!(circle.sdf(on_circle_diag).abs() < 1e-3);
        // A squircle pushes outward at the 45° diagonal, so the circle's diagonal point lies strictly inside.
        assert!(squircle.sdf(on_circle_diag) < -1.0);
    }

    #[test]
    fn degenerate_and_sharp_rects_never_nan() {
        let zero = SquircleSpec::new(Rect::new(10.0, 10.0, 0.0, 0.0), 12.0, 0.8);
        assert!(zero.sdf(Point::new(10.0, 10.0)).is_finite());
        assert!(zero.sdf(Point::new(14.0, 13.0)).is_finite());
        assert!((zero.sdf(Point::new(14.0, 13.0)) - 5.0).abs() < 1e-4);

        let sharp = SquircleSpec::new(Rect::new(0.0, 0.0, 40.0, 40.0), 0.0, 0.65);
        assert!(sharp.contains(Point::new(0.0, 0.0)));
        assert!(sharp.sdf(Point::new(43.0, 44.0)).is_finite());
    }

    #[test]
    fn path_is_closed_and_well_formed() {
        let s = SquircleSpec::new(Rect::new(10.0, 20.0, 200.0, 48.0), 18.0, 0.65);
        let cmds = s.to_path();
        assert!(matches!(cmds.first(), Some(PathCmd::MoveTo(_))));
        assert!(matches!(cmds.last(), Some(PathCmd::Close)));
        assert_eq!(
            cmds.iter()
                .filter(|c| matches!(c, PathCmd::CubicTo { .. }))
                .count(),
            4
        );
    }
}
