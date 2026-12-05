//! Geometry helpers and the map symmetry group.
//!
//! Everything symmetric is done in *normalised* map space: the map centre is
//! (0, 0) and the edges are at ±1 on each axis. A symmetry is a finite group of
//! linear maps in that space. Terrain noise is sampled through the group so the
//! heightfield is invariant under it, and every placed feature is copied to
//! each image under the group, which makes the map fair between the players
//! that the group swaps around.

use std::f32::consts::{FRAC_1_SQRT_2, PI, TAU};
use std::ops::{Add, Mul, Sub};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct V2 {
    pub x: f32,
    pub y: f32,
}

pub const fn v2(x: f32, y: f32) -> V2 {
    V2 { x, y }
}

impl V2 {
    pub fn len(self) -> f32 {
        (self.x * self.x + self.y * self.y).sqrt()
    }
    pub fn dist(self, o: V2) -> f32 {
        (self - o).len()
    }
    pub fn angle(self) -> f32 {
        self.y.atan2(self.x)
    }
    pub fn from_angle(a: f32) -> V2 {
        v2(a.cos(), a.sin())
    }
    pub fn normalized(self) -> V2 {
        let l = self.len();
        if l < 1e-6 { v2(0.0, 0.0) } else { self * (1.0 / l) }
    }
}

impl Add for V2 {
    type Output = V2;
    fn add(self, o: V2) -> V2 {
        v2(self.x + o.x, self.y + o.y)
    }
}
impl Sub for V2 {
    type Output = V2;
    fn sub(self, o: V2) -> V2 {
        v2(self.x - o.x, self.y - o.y)
    }
}
impl Mul<f32> for V2 {
    type Output = V2;
    fn mul(self, s: f32) -> V2 {
        v2(self.x * s, self.y * s)
    }
}

/// Row-major 2x2 matrix.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mat2 {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
}

impl Mat2 {
    pub const I: Mat2 = Mat2 { a: 1.0, b: 0.0, c: 0.0, d: 1.0 };

    pub const fn new(a: f32, b: f32, c: f32, d: f32) -> Self {
        Self { a, b, c, d }
    }
    pub fn rot(t: f32) -> Self {
        let (s, c) = t.sin_cos();
        Self::new(c, -s, s, c)
    }
    /// Reflection across the line through the origin at angle `t`.
    pub fn reflect(t: f32) -> Self {
        let (s, c) = (2.0 * t).sin_cos();
        Self::new(c, s, s, -c)
    }
    pub fn apply(self, p: V2) -> V2 {
        v2(self.a * p.x + self.b * p.y, self.c * p.x + self.d * p.y)
    }
    pub fn mul(self, o: Mat2) -> Mat2 {
        Mat2::new(
            self.a * o.a + self.b * o.c,
            self.a * o.b + self.b * o.d,
            self.c * o.a + self.d * o.c,
            self.c * o.b + self.d * o.d,
        )
    }
    pub fn is_identity(self) -> bool {
        (self.a - 1.0).abs() < 1e-4
            && self.b.abs() < 1e-4
            && self.c.abs() < 1e-4
            && (self.d - 1.0).abs() < 1e-4
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SymKind {
    None,
    /// Left half mirrors the right half.
    MirrorX,
    /// Top half mirrors the bottom half.
    MirrorY,
    /// Mirrored on both axes (four quadrants).
    Quad,
    /// Mirrored across the top-left/bottom-right diagonal.
    Diagonal,
    /// 180 degree rotation about the centre.
    Rot180,
    /// Dihedral symmetry of order n (n rotations plus n mirrors), with the
    /// first player sitting on the mirror axis at angle `phi`.
    Ring { n: u8, phi: f32 },
}

impl SymKind {
    pub fn label(self) -> String {
        match self {
            SymKind::None => "none".into(),
            SymKind::MirrorX => "mirror left|right".into(),
            SymKind::MirrorY => "mirror top|bottom".into(),
            SymKind::Quad => "four-way mirror".into(),
            SymKind::Diagonal => "diagonal mirror".into(),
            SymKind::Rot180 => "180° rotation".into(),
            SymKind::Ring { n, .. } => format!("{n}-fold ring"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Symmetry {
    pub kind: SymKind,
    pub group: Vec<Mat2>,
}

/// Width of the smoothed crease where folded noise meets its mirror image.
const FOLD_EPS: f32 = 0.04;

fn sabs(x: f32) -> f32 {
    (x * x + FOLD_EPS * FOLD_EPS).sqrt() - FOLD_EPS
}

impl Symmetry {
    pub fn new(kind: SymKind) -> Self {
        let group = match kind {
            SymKind::None => vec![Mat2::I],
            SymKind::MirrorX => vec![Mat2::I, Mat2::new(-1.0, 0.0, 0.0, 1.0)],
            SymKind::MirrorY => vec![Mat2::I, Mat2::new(1.0, 0.0, 0.0, -1.0)],
            SymKind::Quad => vec![
                Mat2::I,
                Mat2::new(-1.0, 0.0, 0.0, 1.0),
                Mat2::new(1.0, 0.0, 0.0, -1.0),
                Mat2::new(-1.0, 0.0, 0.0, -1.0),
            ],
            SymKind::Diagonal => vec![Mat2::I, Mat2::new(0.0, 1.0, 1.0, 0.0)],
            SymKind::Rot180 => vec![Mat2::I, Mat2::new(-1.0, 0.0, 0.0, -1.0)],
            SymKind::Ring { n, phi } => {
                let m = Mat2::reflect(phi);
                let mut g = Vec::with_capacity(n as usize * 2);
                for k in 0..n {
                    g.push(Mat2::rot(TAU * f32::from(k) / f32::from(n)));
                }
                for k in 0..n {
                    g.push(Mat2::rot(TAU * f32::from(k) / f32::from(n)).mul(m));
                }
                g
            }
        };
        Self { kind, group }
    }

    pub fn order(&self) -> usize {
        self.group.len()
    }

    /// Evaluate `f` so that the result is invariant under the group.
    ///
    /// Mirror groups fold the point into one fundamental region (with a
    /// smoothed crease so mirror lines don't show up as sharp ridges). The
    /// pure rotation group can't be folded continuously, so it averages.
    pub fn eval(&self, p: V2, f: impl Fn(V2) -> f32) -> f32 {
        match self.kind {
            SymKind::None => f(p),
            SymKind::MirrorX => f(v2(-sabs(p.x), p.y)),
            SymKind::MirrorY => f(v2(p.x, -sabs(p.y))),
            SymKind::Quad => f(v2(-sabs(p.x), -sabs(p.y))),
            SymKind::Diagonal => {
                let s = (p.x + p.y) * FRAC_1_SQRT_2;
                let t = (p.y - p.x) * FRAC_1_SQRT_2;
                f(v2(s, sabs(t)))
            }
            SymKind::Rot180 => (f(p) + f(v2(-p.x, -p.y))) * FRAC_1_SQRT_2,
            SymKind::Ring { n, phi } => {
                let n = f32::from(n);
                let r = p.len();
                let a = p.angle() - phi;
                // Smooth triangle wave: period 2π/n, even, range [0, π/n].
                let folded = (PI / n) * (1.0 - (n * a).cos()) * 0.5;
                f(V2::from_angle(folded) * r)
            }
        }
    }

    /// All distinct images of `p`, merging images closer than `merge`.
    pub fn orbit(&self, p: V2, merge: f32) -> Vec<V2> {
        let mut out: Vec<V2> = Vec::with_capacity(self.group.len());
        for g in &self.group {
            let q = g.apply(p);
            if out.iter().all(|o| o.dist(q) > merge) {
                out.push(q);
            }
        }
        out
    }

    /// Group elements that keep `p` (approximately) in place.
    pub fn stabilizer(&self, p: V2, tol: f32) -> Vec<Mat2> {
        self.group.iter().copied().filter(|g| g.apply(p).dist(p) < tol).collect()
    }
}

/// Conversion between tile space and normalised space.
#[derive(Debug, Clone, Copy)]
pub struct Frame {
    pub w: u32,
    pub h: u32,
    pub cx: f32,
    pub cy: f32,
}

impl Frame {
    pub fn new(w: u32, h: u32) -> Self {
        Self { w, h, cx: w as f32 / 2.0, cy: h as f32 / 2.0 }
    }
    /// Normalised → tile coordinates (vertex space: tile corners are integers).
    pub fn to_tile(self, p: V2) -> V2 {
        v2(self.cx + p.x * self.cx, self.cy + p.y * self.cy)
    }
    pub fn to_norm(self, t: V2) -> V2 {
        v2((t.x - self.cx) / self.cx, (t.y - self.cy) / self.cy)
    }
    /// Normalised point scaled to tile units but still centred on the origin.
    /// Used as the noise sampling domain so noise frequency is in tiles.
    pub fn to_tile_units(self, p: V2) -> V2 {
        v2(p.x * self.cx, p.y * self.cy)
    }
    /// Map a tile-space point through a group element.
    pub fn transform(self, g: Mat2, t: V2) -> V2 {
        self.to_tile(g.apply(self.to_norm(t)))
    }
    pub fn scale(self) -> f32 {
        self.cx.min(self.cy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_group_is_closed_and_eval_invariant() {
        for n in 2..=10u8 {
            let sym = Symmetry::new(SymKind::Ring { n, phi: 0.3 });
            assert_eq!(sym.order(), 2 * n as usize);
            let f = |q: V2| (q.x * 3.1).sin() + (q.y * 1.7).cos() * q.x;
            let p = v2(0.41, -0.23);
            let base = sym.eval(p, f);
            for g in &sym.group {
                let v = sym.eval(g.apply(p), f);
                assert!((v - base).abs() < 1e-3, "n={n}: {v} vs {base}");
            }
        }
    }

    #[test]
    fn mirror_groups_eval_invariant() {
        for kind in [SymKind::MirrorX, SymKind::MirrorY, SymKind::Quad, SymKind::Diagonal, SymKind::Rot180] {
            let sym = Symmetry::new(kind);
            let f = |q: V2| (q.x * 2.3).sin() * (q.y * 4.1 + 0.2).cos() + q.y;
            let p = v2(-0.37, 0.62);
            let base = sym.eval(p, f);
            for g in &sym.group {
                assert!((sym.eval(g.apply(p), f) - base).abs() < 1e-4, "{kind:?}");
            }
        }
    }

    #[test]
    fn orbit_of_axis_point_is_halved() {
        let sym = Symmetry::new(SymKind::Ring { n: 4, phi: 0.0 });
        assert_eq!(sym.orbit(v2(0.5, 0.0), 1e-3).len(), 4);
        assert_eq!(sym.orbit(v2(0.5, 0.2), 1e-3).len(), 8);
        assert_eq!(sym.orbit(v2(0.0, 0.0), 1e-3).len(), 1);
    }
}
