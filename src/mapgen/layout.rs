//! Player start positions and the symmetry the rest of the map follows.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

use crate::config::{AsymStyle, Config, Layout};
use crate::geom::{Frame, SymKind, Symmetry, V2, v2};
use crate::rng::Rng;

#[derive(Debug, Clone)]
pub struct Starts {
    pub sym: Symmetry,
    /// Normalised positions, indexed by player (start position) number.
    pub pos: Vec<V2>,
    /// One player from each orbit of the symmetry group.
    pub reps: Vec<usize>,
    pub favoured: Option<usize>,
    pub notes: Vec<String>,
}

/// Base radius in tiles for the given settings and map size.
pub fn base_radius(cfg: &Config) -> f32 {
    let r = 5.0 + f32::from(cfg.base_size) * 0.7;
    let cap = cfg.width.min(cfg.height) as f32 * 0.11;
    r.min(cap).max(4.0)
}

pub fn make_starts(cfg: &Config, frame: &Frame, rng: &mut Rng) -> Starts {
    let n = usize::from(cfg.players);
    let mut notes = Vec::new();
    let koth = cfg.asymmetric && cfg.asym_style == AsymStyle::KingOfTheHill;
    let ring_n = if koth { n - 1 } else { n };

    let favoured = cfg.asymmetric.then(|| {
        if cfg.favoured == 0 {
            rng.below(n)
        } else {
            usize::from(cfg.favoured - 1).min(n - 1)
        }
    });

    let mut layout = cfg.layout;
    if koth && !matches!(layout, Layout::Auto | Layout::Ring | Layout::Random) {
        notes.push("King of the hill uses a ring around the centre.".into());
        layout = Layout::Ring;
    }
    if layout == Layout::Auto {
        layout = if ring_n == 2 && !koth { Layout::Rotational } else { Layout::Ring };
    }
    let needs_even = matches!(
        layout,
        Layout::MirrorX | Layout::MirrorY | Layout::Quad | Layout::Diagonal | Layout::Rotational
    );
    if needs_even && ring_n % 2 == 1 {
        notes.push(format!("{} needs an even player count; using a ring.", layout.label()));
        layout = Layout::Ring;
    }
    if layout == Layout::Ring && ring_n == 1 {
        layout = Layout::Random;
    }

    let spread = 0.35 + f32::from(cfg.base_spread) * 0.06;
    let wide = frame.w >= frame.h;

    let (kind, mut pos) = match layout {
        Layout::Ring | Layout::Auto => {
            let phi = match ring_n {
                2 if wide => PI,
                2 => -FRAC_PI_2,
                4 => -3.0 * FRAC_PI_4,
                _ => -FRAC_PI_2,
            };
            let kind = SymKind::Ring { n: ring_n as u8, phi };
            let dir = V2::from_angle(phi);
            let p0 = dir * (spread / dir.x.abs().max(dir.y.abs()));
            let pos: Vec<V2> = (0..ring_n)
                .map(|k| crate::geom::Mat2::rot(TAU * k as f32 / ring_n as f32).apply(p0))
                .collect();
            (kind, pos)
        }
        Layout::MirrorX | Layout::MirrorY => {
            let k = ring_n / 2;
            let along = |j: usize| if k == 1 { 0.0 } else { -0.75 + 1.5 * j as f32 / (k - 1) as f32 };
            let mut pos = Vec::new();
            for side in [-1.0, 1.0] {
                for j in 0..k {
                    pos.push(if layout == Layout::MirrorX {
                        v2(side * spread, along(j))
                    } else {
                        v2(along(j), side * spread)
                    });
                }
            }
            let kind = if layout == Layout::MirrorX { SymKind::MirrorX } else { SymKind::MirrorY };
            (kind, pos)
        }
        Layout::Quad => {
            let sym = Symmetry::new(SymKind::Quad);
            let m = ring_n / 4;
            let mut seeds: Vec<V2> = (0..m)
                .map(|j| square_ring(PI + FRAC_PI_2 * (j as f32 + 0.5) / m as f32, spread))
                .collect();
            if ring_n % 4 == 2 {
                seeds.push(v2(0.0, -spread));
            }
            let pos = seeds.iter().flat_map(|s| sym.orbit(*s, 1e-3)).collect();
            (SymKind::Quad, pos)
        }
        Layout::Diagonal | Layout::Rotational => {
            let kind = if layout == Layout::Diagonal { SymKind::Diagonal } else { SymKind::Rot180 };
            let sym = Symmetry::new(kind);
            let m = ring_n / 2;
            let pos = (0..m)
                .flat_map(|j| {
                    let a = FRAC_PI_4 + PI * (j as f32 + 0.5) / m as f32;
                    sym.orbit(square_ring(a, spread), 1e-3)
                })
                .collect();
            (kind, pos)
        }
        Layout::Random => {
            let mut pos: Vec<V2> = Vec::new();
            for _ in 0..ring_n {
                let mut best = v2(0.0, 0.0);
                let mut best_d = -1.0;
                for _ in 0..40 {
                    let c = v2(rng.range(-0.85, 0.85), rng.range(-0.85, 0.85));
                    let mut d = pos.iter().map(|p| p.dist(c)).fold(f32::INFINITY, f32::min);
                    if koth {
                        d = d.min(c.len() * 1.2);
                    }
                    if d > best_d {
                        best_d = d;
                        best = c;
                    }
                }
                pos.push(best);
            }
            (SymKind::None, pos)
        }
    };

    if !matches!(layout, Layout::Ring | Layout::MirrorX | Layout::MirrorY) {
        // Number players clockwise starting from the top-left.
        pos.sort_by(|a, b| clock_key(*a).total_cmp(&clock_key(*b)));
    }

    // Keep every base far enough from the map edge.
    let margin = base_radius(cfg) + 5.0;
    let lim_x = (1.0 - margin / frame.cx).max(0.2);
    let lim_y = (1.0 - margin / frame.cy).max(0.2);
    let max_x = pos.iter().map(|p| p.x.abs()).fold(0.0, f32::max);
    let max_y = pos.iter().map(|p| p.y.abs()).fold(0.0, f32::max);
    let fit = (lim_x / max_x.max(1e-3)).min(lim_y / max_y.max(1e-3)).min(1.0);
    for p in &mut pos {
        *p = *p * fit;
    }

    if koth {
        pos.insert(favoured.unwrap_or(0), v2(0.0, 0.0));
    }

    let sym = Symmetry::new(kind);
    let reps = representatives(&sym, &pos);
    Starts { sym, pos, reps, favoured, notes }
}

fn square_ring(angle: f32, r: f32) -> V2 {
    let d = V2::from_angle(angle);
    d * (r / d.x.abs().max(d.y.abs()))
}

fn clock_key(p: V2) -> f32 {
    (p.angle() + 3.0 * FRAC_PI_4).rem_euclid(TAU)
}

fn representatives(sym: &Symmetry, pos: &[V2]) -> Vec<usize> {
    let mut covered = vec![false; pos.len()];
    let mut reps = Vec::new();
    for i in 0..pos.len() {
        if covered[i] {
            continue;
        }
        reps.push(i);
        for img in sym.orbit(pos[i], 1e-3) {
            for (j, p) in pos.iter().enumerate() {
                if p.dist(img) < 0.02 {
                    covered[j] = true;
                }
            }
        }
    }
    reps
}
