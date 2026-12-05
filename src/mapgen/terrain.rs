//! Heightfield, water and passability.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use crate::config::{Config, Landmass, Shores};
use crate::mapgen::layout::{Starts, base_radius};
use crate::mapgen::scatter::{attached_images, poly_images, scatter, sround};
use crate::mapgen::world::{CLIFF, MAX_H, OCC_CLEAR, SEA, World};
use crate::geom::{Frame, Symmetry, SymKind, V2, v2};
use crate::noise::{Perlin, mix, smoothstep};
use crate::rng::Rng;

pub struct TerrainOut {
    pub world: World,
    /// Tile-space (vertex) start positions.
    pub starts: Vec<V2>,
    pub base_r: Vec<f32>,
    pub hover_required: bool,
    pub connected: bool,
    pub ramps_carved: usize,
    pub notes: Vec<String>,
}

/// Noise sampled through the symmetry so the result is symmetric too.
struct SymNoise<'a> {
    frame: Frame,
    sym: &'a Symmetry,
}

impl SymNoise<'_> {
    fn fbm(&self, p: &Perlin, t: V2, freq: f32, octaves: u32) -> f32 {
        let pn = self.frame.to_norm(t);
        self.sym.eval(pn, |q| {
            let u = self.frame.to_tile_units(q);
            p.fbm(u.x * freq, u.y * freq, octaves, 0.5)
        })
    }
    fn ridged(&self, p: &Perlin, t: V2, freq: f32) -> f32 {
        let pn = self.frame.to_norm(t);
        self.sym.eval(pn, |q| {
            let u = self.frame.to_tile_units(q);
            p.ridged(u.x * freq, u.y * freq, 3)
        })
    }
}

struct PolyField {
    d: Vec<f32>,
    t: Vec<f32>,
}

/// Distance from every vertex to the nearest polyline, and how far along
/// that polyline (0..1) the nearest point is.
fn poly_field(w: usize, h: usize, polys: &[Vec<V2>], reach: f32) -> PolyField {
    let mut d = vec![f32::INFINITY; w * h];
    let mut t = vec![0.0; w * h];
    for poly in polys {
        if poly.len() < 2 {
            continue;
        }
        let mut cum = vec![0.0];
        for s in poly.windows(2) {
            cum.push(cum.last().unwrap() + s[0].dist(s[1]));
        }
        let total = cum.last().copied().unwrap_or(1.0).max(1e-3);
        for (k, s) in poly.windows(2).enumerate() {
            let (a, b) = (s[0], s[1]);
            let ab = b - a;
            let len2 = (ab.x * ab.x + ab.y * ab.y).max(1e-6);
            let x0 = (a.x.min(b.x) - reach).floor().max(0.0) as usize;
            let x1 = ((a.x.max(b.x) + reach).ceil().max(0.0) as usize).min(w - 1);
            let y0 = (a.y.min(b.y) - reach).floor().max(0.0) as usize;
            let y1 = ((a.y.max(b.y) + reach).ceil().max(0.0) as usize).min(h - 1);
            for vy in y0..=y1 {
                for vx in x0..=x1 {
                    let p = v2(vx as f32, vy as f32);
                    let ap = p - a;
                    let u = ((ap.x * ab.x + ap.y * ab.y) / len2).clamp(0.0, 1.0);
                    let q = a + ab * u;
                    let dd = p.dist(q);
                    let i = vy * w + vx;
                    if dd < d[i] {
                        d[i] = dd;
                        t[i] = (cum[k] + u * len2.sqrt()) / total;
                    }
                }
            }
        }
    }
    PolyField { d, t }
}

/// A raised disc with a flat top and steep (cliff) sides, except where a
/// ramp point on its rim stretches the edge out into a gentle slope.
struct Blob {
    c: V2,
    r: f32,
    top: f32,
    ramps: Vec<V2>,
    wobble: f32,
    /// Square footprint (Chebyshev distance) with straight ramp strips.
    square: bool,
}

/// The favoured player's fortress: a square plateau with exactly one ramp.
#[derive(Debug, Clone, Copy)]
struct Fortress {
    player: usize,
    centre: V2,
    /// Half the side length of the square top.
    half: f32,
    /// Unit vector pointing down the ramp (axis-aligned).
    dir: V2,
    ramp_len: f32,
}

impl Fortress {
    fn cheb(&self, t: V2) -> f32 {
        let o = t - self.centre;
        o.x.abs().max(o.y.abs())
    }
    /// True for cells on the ramp strip (from just inside the rim to its foot).
    fn on_ramp(&self, t: V2) -> bool {
        let o = t - self.centre;
        let along = o.x * self.dir.x + o.y * self.dir.y;
        let across = (o.x * self.dir.y - o.y * self.dir.x).abs();
        // Ends exactly where shape_fortress stops grading, so whatever lies
        // beyond the foot can still be carved to meet it.
        across < 2.0 && along > self.half - 2.5 && along < self.half + self.ramp_len.round() + 0.01
    }
}

fn apply_blob(world: &mut World, b: &Blob, wob: &dyn Fn(V2) -> f32) {
    let rise = (b.top - SEA).max(40.0);
    let ramp_len = rise / 26.0 + 1.5;
    let reach = b.r * (1.0 + b.wobble) * if b.square { 1.42 } else { 1.0 } + ramp_len + 2.0;
    let (w, h) = (world.w, world.h);
    let x0 = (b.c.x - reach).floor().max(0.0) as usize;
    let x1 = ((b.c.x + reach).ceil().max(0.0) as usize).min(w - 1);
    let y0 = (b.c.y - reach).floor().max(0.0) as usize;
    let y1 = ((b.c.y + reach).ceil().max(0.0) as usize).min(h - 1);
    let ramp_angles: Vec<f32> = b.ramps.iter().map(|p| (*p - b.c).angle()).collect();
    for vy in y0..=y1 {
        for vx in x0..=x1 {
            let p = v2(vx as f32, vy as f32);
            let off = p - b.c;
            let reff = b.r * (1.0 + b.wobble * wob(p));
            let mut k: f32 = 0.0;
            let d = if b.square {
                for rp in &b.ramps {
                    let dir = (*rp - b.c).normalized();
                    let along = off.x * dir.x + off.y * dir.y;
                    let across = (off.x * dir.y - off.y * dir.x).abs();
                    if along > 0.0 {
                        k = k.max(1.0 - smoothstep(1.4, 2.6, across));
                    }
                }
                off.x.abs().max(off.y.abs())
            } else {
                let half = (1.7 / reff.max(1.0)).min(0.7);
                let a = off.angle();
                for ra in &ramp_angles {
                    let da = (a - ra + PI).rem_euclid(TAU) - PI;
                    k = k.max(1.0 - smoothstep(half, half * 2.0, da.abs()));
                }
                off.len()
            };
            let inner = reff - 0.7;
            let outer = reff + 0.2 + k * ramp_len;
            let m = 1.0 - smoothstep(inner, outer, d);
            if m > 0.0 {
                let i = vy * w + vx;
                let cur = world.height[i];
                world.height[i] = cur + m * (b.top - cur).max(0.0);
            }
        }
    }
}

/// Random steered walk in tile space.
fn walk(
    rng: &mut Rng,
    frame: &Frame,
    start: V2,
    heading: f32,
    length: f32,
    wiggle: f32,
    target: Option<V2>,
    ok: &dyn Fn(V2) -> bool,
) -> Vec<V2> {
    if !ok(start) {
        return vec![start];
    }
    let mut pts = vec![start];
    let mut p = start;
    let mut a = heading;
    let steps = (length / 2.0).ceil() as usize;
    for _ in 0..steps {
        a += rng.range(-wiggle, wiggle);
        if let Some(t) = target {
            let want = (t - p).angle();
            let da = (want - a + PI).rem_euclid(TAU) - PI;
            a += da * 0.18;
            if p.dist(t) < 3.0 {
                break;
            }
        }
        p = p + V2::from_angle(a) * 2.0;
        if p.x < 1.0 || p.y < 1.0 || p.x > frame.w as f32 - 1.0 || p.y > frame.h as f32 - 1.0 {
            break;
        }
        if !ok(p) {
            break;
        }
        pts.push(p);
    }
    pts
}

/// True if every image of `p` keeps `extra` tiles clear of every base.
fn images_clear(frame: &Frame, sym: &Symmetry, p: V2, starts: &[V2], base_r: &[f32], extra: f32) -> bool {
    sym.group.iter().all(|g| {
        let q = frame.transform(*g, p);
        starts.iter().zip(base_r).all(|(s, r)| q.dist(*s) >= r + extra)
    })
}

pub fn build_terrain(cfg: &Config, st: &Starts) -> TerrainOut {
    let w = cfg.width as usize;
    let h = cfg.height as usize;
    let mut world = World::new(w, h);
    let frame = world.frame;
    let sym = &st.sym;
    let seed = cfg.seed;
    let mut rng = Rng::stream(seed, 10);
    let mut notes = Vec::new();
    let sn = SymNoise { frame, sym };

    let starts: Vec<V2> = st.pos.iter().map(|p| {
        let t = frame.to_tile(*p);
        v2(t.x.round(), t.y.round())
    }).collect();
    let n = starts.len();
    // Shrink bases on crowded maps so neighbouring start areas don't overlap.
    let min_gap = (0..n)
        .flat_map(|i| (i + 1..n).map(move |j| (i, j)))
        .map(|(i, j)| starts[i].dist(starts[j]))
        .fold(f32::INFINITY, f32::min);
    let mut base_r = vec![base_radius(cfg).min((min_gap * 0.4).max(4.0)); n];
    if let Some(f) = st.favoured {
        // A bigger base for the favoured player, but not so big it crowds
        // the neighbours (its nearest rival keeps clear ground between them).
        let nearest = (0..n).filter(|&j| j != f).map(|j| starts[f].dist(starts[j])).fold(f32::INFINITY, f32::min);
        let room = (nearest * 0.5 - base_r[f] - 4.0).max(0.0);
        base_r[f] += (f32::from(cfg.fav_fortress) / 3.0).min(room);
    }
    let centre = v2(w as f32 / 2.0, h as f32 / 2.0);
    let mut fortress: Option<Fortress> = st.favoured.filter(|_| cfg.fav_fortress > 0).map(|f| {
        let s = starts[f];
        let facing = if s.dist(centre) < 1.0 { -FRAC_PI_2 } else { (centre - s).angle() };
        // Snap the ramp to the side of the square that faces the centre.
        let snapped = (facing / FRAC_PI_2).round() * FRAC_PI_2;
        let raise = 45.0 + f32::from(cfg.fav_fortress) * 10.0;
        Fortress {
            player: f,
            centre: s,
            // Whole tiles, so the rim lines up with the grid.
            half: (base_r[f] + 0.5).round(),
            dir: V2::from_angle(snapped),
            ramp_len: (raise + 120.0) / 26.0 + 1.5,
        }
    });
    // A fortress needs its walls and ditch clear of the neighbours' bases.
    if let Some(f) = fortress {
        let nearest = (0..n)
            .filter(|&k| k != f.player)
            .map(|k| f.cheb(starts[k]) - base_r[k])
            .fold(f32::INFINITY, f32::min);
        if nearest < f.half + 3.0 {
            notes.push("Too crowded for a fortress: the favoured player keeps its other advantages.".into());
            fortress = None;
        }
    }
    if let Some(f) = fortress {
        // The base footprint is the fortress top, never bigger.
        base_r[f.player] = f.half - 0.5;
    }
    if min_gap < 18.0 {
        notes.push(format!(
            "Very crowded: starts are only {min_gap:.0} tiles apart. A bigger map or fewer players plays better."
        ));
    }

    let af = (w * h) as f32 / (96.0 * 96.0);
    let pf = 0.5 + n as f32 / 4.0;
    let g = sym.order() as f32;
    let relief_k = 0.35 + f32::from(cfg.relief) / 10.0 * 1.3;
    let size_k = af.sqrt().clamp(0.6, 1.7);
    let merge = 1.5 / frame.scale();
    let vpos = |i: usize| v2((i % w) as f32, (i / w) as f32);

    let p_hills = Perlin::new(seed ^ 0x1111);
    let p_detail = Perlin::new(seed ^ 0x2222);
    let p_ridge = Perlin::new(seed ^ 0x3333);
    let p_wobble = Perlin::new(seed ^ 0x4444);
    let p_land = Perlin::new(seed ^ 0x5555);
    let p_shore = Perlin::new(seed ^ 0x6666);

    // 1. Rolling base terrain.
    let freq_h = 1.0 / mix(10.0, 48.0, f32::from(cfg.hill_size) / 10.0);
    let hill_amp = f32::from(cfg.hills) / 10.0 * 115.0 * relief_k;
    let rough_amp = f32::from(cfg.roughness) / 10.0 * 24.0 * (0.5 + relief_k * 0.5);
    for i in 0..w * h {
        let t = vpos(i);
        let mut v = 175.0 + hill_amp * sn.fbm(&p_hills, t, freq_h, 4);
        if rough_amp > 0.0 {
            v += rough_amp * sn.fbm(&p_detail, t, 0.22, 3);
        }
        world.height[i] = v;
    }

    let wob = |t: V2| sn.fbm(&p_wobble, t, 0.12, 2);

    // 2. Mountain ranges: ridged bumps along random walks, steep enough to be cliffs.
    if cfg.mountains > 0 {
        let orbits = sround(f32::from(cfg.mountains) * 0.6 * af * pf / g, &mut rng)
            .max(usize::from(cfg.mountains >= 3) + usize::from(cfg.mountains >= 7));
        let width = 3.0 + f32::from(cfg.relief) * 0.25 + f32::from(cfg.mountains) * 0.15;
        let peak = (120.0 + 16.0 * f32::from(cfg.mountains)) * (0.6 + 0.4 * relief_k);
        let mut polys = Vec::new();
        for _ in 0..orbits {
            for _ in 0..30 {
                let start = v2(rng.range(4.0, w as f32 - 4.0), rng.range(4.0, h as f32 - 4.0));
                let len = rng.range(0.12, 0.3) * w.min(h) as f32 + 6.0;
                let heading = rng_angle(&mut rng);
                let ok = |p: V2| images_clear(&frame, sym, p, &starts, &base_r, width + 5.0);
                let path = walk(&mut rng, &frame, start, heading, len, 0.35, None, &ok);
                let imgs = poly_images(&frame, sym, &path);
                if path.len() > 3 {
                    polys.extend(imgs);
                    break;
                }
            }
        }
        let f = poly_field(w, h, &polys, width + 1.0);
        for i in 0..w * h {
            if f.d[i] < width {
                let bump = 1.0 - smoothstep(0.0, width, f.d[i]);
                let taper = smoothstep(0.0, 0.18, f.t[i]) * smoothstep(1.0, 0.82, f.t[i]);
                let ridge = sn.ridged(&p_ridge, vpos(i), 0.15);
                world.height[i] += peak * bump * (0.45 + 0.7 * ridge) * (0.35 + 0.65 * taper);
            }
        }
    }

    // 3. Plateaus / mesas with a ramp or two.
    if cfg.plateaus > 0 {
        let target = sround(f32::from(cfg.plateaus) * 0.9 * af * pf, &mut rng).max(1);
        let rise_max = 60.0 + f32::from(cfg.relief) * 9.0;
        let mut blobs: Vec<Blob> = Vec::new();
        scatter(
            sym,
            &mut rng,
            target,
            merge,
            true,
            |r| {
                let rad = r.range(3.5, 8.0) * size_k;
                let rise = r.range(55.0, rise_max);
                let ramp_a = rng_angle(r);
                let second = r.chance(0.4).then(|| ramp_a + r.range(1.6, 4.6));
                Some((v2(r.range(-0.85, 0.85), r.range(-0.85, 0.85)), (rad, rise, ramp_a, second)))
            },
            |orbit, &(rad, rise, ramp_a, second)| {
                let c = frame.to_tile(orbit[0]);
                let ok = orbit.iter().all(|q| {
                    let t = frame.to_tile(*q);
                    t.x > rad + 2.0
                        && t.y > rad + 2.0
                        && t.x < w as f32 - rad - 2.0
                        && t.y < h as f32 - rad - 2.0
                        && starts.iter().zip(&base_r).all(|(s, br)| s.dist(t) > br + rad + 3.0)
                });
                if !ok {
                    return false;
                }
                let mut ramps = vec![c + V2::from_angle(ramp_a) * rad];
                if let Some(a2) = second {
                    ramps.push(c + V2::from_angle(a2) * rad);
                }
                let (cx, cy) = world.cell_of(c);
                let top = world.height[world.idx(cx, cy)] + rise;
                for (ic, iramps) in attached_images(&frame, sym, c, &ramps) {
                    blobs.push(Blob { c: ic, r: rad, top, ramps: iramps, wobble: 0.22, square: false });
                }
                true
            },
        );
        for b in &blobs {
            apply_blob(&mut world, b, &wob);
        }
    }

    // 4. Canyons: flat-bottomed trenches with cliff walls and sloped ends.
    if cfg.canyons > 0 {
        let orbits = sround(f32::from(cfg.canyons) * 0.5 * af * pf / g, &mut rng)
            .max(usize::from(cfg.canyons >= 3));
        let depth = 70.0 + f32::from(cfg.relief) * 8.0;
        let bottom = 1.2 + f32::from(cfg.canyons) * 0.08;
        let mut polys = Vec::new();
        for _ in 0..orbits {
            for _ in 0..30 {
                let start = v2(rng.range(3.0, w as f32 - 3.0), rng.range(3.0, h as f32 - 3.0));
                let len = rng.range(0.25, 0.55) * w.min(h) as f32 + 10.0;
                let heading = rng_angle(&mut rng);
                let ok = |p: V2| images_clear(&frame, sym, p, &starts, &base_r, bottom + 5.0);
                let path = walk(&mut rng, &frame, start, heading, len, 0.3, None, &ok);
                let imgs = poly_images(&frame, sym, &path);
                if path.len() > 4 {
                    polys.extend(imgs);
                    break;
                }
            }
        }
        let f = poly_field(w, h, &polys, bottom + 2.0);
        for i in 0..w * h {
            let m = 1.0 - smoothstep(bottom, bottom + 1.3, f.d[i]);
            if m > 0.0 {
                let taper = smoothstep(0.0, 0.12, f.t[i]) * smoothstep(1.0, 0.88, f.t[i]);
                world.height[i] -= depth * m * taper;
            }
        }
    }

    // 5. Terraces: quantise heights into steps so contour lines become cliffs.
    if cfg.terraces > 0 {
        let t = f32::from(cfg.terraces) / 10.0;
        let step = 140.0 - t * 70.0;
        let sharp = mix(0.5, 0.12, t);
        let blend = (t * 3.0).min(1.0);
        for v in &mut world.height {
            let q = *v / step;
            let base = q.floor();
            let terr = (base + smoothstep(1.0 - sharp, 1.0, q - base)) * step;
            *v = mix(*v, terr, blend);
        }
    }

    // 6. Land / water field (positive = land).
    let sea_t = f32::from(cfg.sea_level) / 10.0;
    let circular = matches!(sym.kind, SymKind::Ring { n, .. } if n != 2 && n != 4);
    let mut land = vec![1.0f32; w * h];
    let island_r: Vec<f32> = (0..n)
        .map(|i| {
            let nearest = (0..n)
                .filter(|&j| j != i)
                .map(|j| starts[i].dist(starts[j]))
                .fold(f32::INFINITY, f32::min)
                .min(w.min(h) as f32);
            (0.42 * nearest).clamp(base_r[i] + 4.0, base_r[i] + 16.0) * mix(1.25, 0.85, sea_t)
        })
        .collect();
    for i in 0..w * h {
        let t = vpos(i);
        let pn = frame.to_norm(t);
        let n1 = sn.fbm(&p_land, t, 1.0 / 12.0, 3);
        land[i] = match cfg.landmass {
            Landmass::Continent => 1.0,
            Landmass::IslandContinent => {
                let e = if circular { pn.len() } else { pn.x.abs().max(pn.y.abs()) };
                let c0 = mix(0.92, 0.68, sea_t);
                1.0 - 3.0 * smoothstep(c0, c0 + 0.12, e + 0.07 * n1)
            }
            Landmass::InlandSea => {
                let inner = 0.12 + 0.03 * f32::from(cfg.sea_level);
                1.0 - 3.0 * (1.0 - smoothstep(inner, inner + 0.12, pn.len() + 0.07 * n1))
            }
            Landmass::PlayerIslands => {
                let mut m: f32 = 0.0;
                for (s, r) in starts.iter().zip(&island_r) {
                    let d = s.dist(t) * (1.0 + 0.18 * n1);
                    m = m.max(1.0 - smoothstep(r * 0.7, *r, d));
                }
                let islets = (sn.fbm(&p_land, t + v2(91.0, 37.0), 1.0 / 9.0, 3) - mix(0.45, 0.8, sea_t)) * 3.0;
                (m * 1.6 - 1.0).max(islets)
            }
            Landmass::Archipelago => {
                let a = sn.fbm(&p_land, t, 1.0 / 16.0, 4);
                (a - mix(-0.35, 0.35, sea_t)) * 3.0
            }
        };
    }

    // Lakes.
    if cfg.lakes > 0 {
        let target = sround(f32::from(cfg.lakes) * 0.8 * af * pf, &mut rng).max(1);
        let rmax = 4.0 + f32::from(cfg.lakes) * 0.5;
        let mut lakes: Vec<(V2, f32)> = Vec::new();
        scatter(
            sym,
            &mut rng,
            target,
            merge,
            true,
            |r| Some((v2(r.range(-0.85, 0.85), r.range(-0.85, 0.85)), r.range(3.0, rmax) * size_k)),
            |orbit, &rad| {
                let pts: Vec<V2> = orbit.iter().map(|q| frame.to_tile(*q)).collect();
                let ok = pts.iter().all(|t| {
                    starts.iter().zip(&base_r).all(|(s, br)| s.dist(*t) > br + rad + 4.0)
                });
                if ok {
                    lakes.extend(pts.into_iter().map(|p| (p, rad)));
                }
                ok
            },
        );
        for (c, r) in &lakes {
            let reach = r * 1.5 + 2.0;
            for vy in (c.y - reach).max(0.0) as usize..=((c.y + reach) as usize).min(h - 1) {
                for vx in (c.x - reach).max(0.0) as usize..=((c.x + reach) as usize).min(w - 1) {
                    let t = v2(vx as f32, vy as f32);
                    let d = t.dist(*c) * (1.0 + 0.25 * wob(t));
                    let m = 1.0 - smoothstep(r * 0.7, r * 1.05, d);
                    land[vy * w + vx] -= 3.0 * m;
                }
            }
        }
    }

    // Rivers, with fords so ground units can still cross.
    if cfg.rivers > 0 {
        let orbits = sround(f32::from(cfg.rivers) * 2.0 / g, &mut rng).max(1);
        let rw = (1.2 + 0.4 * size_k).min(2.6);
        let mut polys: Vec<Vec<V2>> = Vec::new();
        for _ in 0..orbits {
            for _ in 0..40 {
                let (start, heading) = border_point(&mut rng, w as f32, h as f32);
                let target = v2(w as f32 / 2.0, h as f32 / 2.0)
                    + v2(rng.range(-0.3, 0.3) * w as f32, rng.range(-0.3, 0.3) * h as f32);
                let len = 1.6 * w.max(h) as f32;
                let ok = |p: V2| images_clear(&frame, sym, p, &starts, &base_r, rw + 4.0);
                let path = walk(&mut rng, &frame, start, heading, len, 0.45, Some(target), &ok);
                let imgs = poly_images(&frame, sym, &path);
                if path.len() > 5 {
                    polys.extend(imgs);
                    break;
                }
            }
        }
        if polys.is_empty() {
            notes.push("Couldn't route rivers around the bases.".into());
        }
        let f = poly_field(w, h, &polys, rw + 7.0);
        for i in 0..w * h {
            if f.d[i].is_finite() {
                land[i] -= 3.0 * (1.0 - smoothstep(rw, rw + 1.2, f.d[i]));
                world.height[i] -= 30.0 * (1.0 - smoothstep(rw, rw + 6.0, f.d[i]));
            }
        }
        if cfg.river_crossings > 0 {
            let spacing = mix(70.0, 12.0, f32::from(cfg.river_crossings) / 10.0);
            let mut fords = Vec::new();
            for p in &polys {
                let mut acc = spacing * 0.5;
                for s in p.windows(2) {
                    acc += s[0].dist(s[1]);
                    if acc >= spacing {
                        acc = 0.0;
                        fords.push(s[1]);
                    }
                }
            }
            for c in fords {
                for vy in (c.y - 4.0).max(0.0) as usize..=((c.y + 4.0) as usize).min(h - 1) {
                    for vx in (c.x - 4.0).max(0.0) as usize..=((c.x + 4.0) as usize).min(w - 1) {
                        let d = v2(vx as f32, vy as f32).dist(c);
                        let i = vy * w + vx;
                        land[i] = land[i].max(2.0 * (1.0 - smoothstep(1.6, 2.6, d)) - 1.0);
                    }
                }
            }
        }
    }

    // Point the fortress ramp down onto solid ground: of the four sides,
    // pick the one whose ramp and run-out are most land and on the map,
    // preferring the side that faces the middle.
    if let Some(f) = fortress.as_mut() {
        let toward = (centre - f.centre).normalized();
        let mut best = (f32::MIN, f.dir);
        for k in 0..4 {
            let dir = V2::from_angle(k as f32 * FRAC_PI_2);
            let mut score = 0.0;
            for step in 0..(f.ramp_len as i32 + 6) {
                for side in -1..=1 {
                    let p = f.centre
                        + dir * (f.half + 0.5 + step as f32)
                        + v2(-dir.y, dir.x) * side as f32;
                    let (x, y) = (p.x.round() as i32, p.y.round() as i32);
                    if x < 1 || y < 1 || x >= w as i32 - 1 || y >= h as i32 - 1 {
                        score -= 3.0;
                    } else if land[y as usize * w + x as usize] > 0.0 {
                        score += 1.0;
                    }
                }
            }
            score += 4.0 * (dir.x * toward.x + dir.y * toward.y);
            if score > best.0 {
                best = (score, dir);
            }
        }
        f.dir = v2(best.1.x.round(), best.1.y.round());
    }

    // Bases always sit on land.
    for i in 0..w * h {
        let t = vpos(i);
        for (k, (s, r)) in starts.iter().zip(&base_r).enumerate() {
            let d = match fortress {
                Some(f) if f.player == k => f.cheb(t).min(if f.on_ramp(t) { 0.0 } else { f32::MAX }),
                _ => s.dist(t),
            };
            land[i] = land[i].max(3.0 * (1.0 - smoothstep(r + 2.0, r + 4.0, d)) - 1.0);
        }
    }

    // 7. Flatten each base, then optionally raise it onto a plateau.
    let base_h: Vec<f32> = starts
        .iter()
        .map(|s| {
            let mut sum = 0.0;
            let mut cnt = 0.0;
            for dy in -2..=2 {
                for dx in -2..=2 {
                    sum += world.vh(s.x as i32 + dx, s.y as i32 + dy);
                    cnt += 1.0;
                }
            }
            (sum / cnt).clamp(SEA + 45.0, 360.0)
        })
        .collect();
    for i in 0..w * h {
        let t = vpos(i);
        for ((s, r), bh) in starts.iter().zip(&base_r).zip(&base_h) {
            let k = 1.0 - smoothstep(r + 0.5, r + 5.0, s.dist(t));
            if k > 0.0 {
                world.height[i] = mix(world.height[i], *bh, k);
            }
        }
    }
    let mut fortress_top = 0.0;
    for (i, s) in starts.iter().enumerate() {
        if let Some(f) = fortress.filter(|f| f.player == i) {
            let blob = Blob {
                c: *s,
                r: f.half,
                top: base_h[i] + 45.0 + f32::from(cfg.fav_fortress) * 10.0,
                ramps: vec![*s + f.dir * f.half],
                wobble: 0.0,
                square: true,
            };
            apply_blob(&mut world, &blob, &wob);
            fortress_top = blob.top;
            continue;
        }
        let (raise, nramps) = if cfg.base_plateau.ramps() > 0 && min_gap >= 18.0 {
            (75.0, cfg.base_plateau.ramps())
        } else {
            continue;
        };
        let facing = if s.dist(centre) < 1.0 { -FRAC_PI_2 } else { (centre - *s).angle() };
        let angles: Vec<f32> = match nramps {
            1 => vec![facing],
            2 => vec![facing - 0.9, facing + 0.9],
            _ => vec![facing, facing - 1.9, facing + 1.9],
        };
        let r = base_r[i] + 0.5;
        let blob = Blob {
            c: *s,
            r,
            top: base_h[i] + raise,
            ramps: angles.iter().map(|a| *s + V2::from_angle(*a) * r).collect(),
            wobble: 0.0,
            square: false,
        };
        apply_blob(&mut world, &blob, &wob);
    }

    if let Some(f) = &fortress {
        let others: Vec<(V2, f32)> =
            (0..n).filter(|&k| k != f.player).map(|k| (starts[k], base_r[k])).collect();
        shape_fortress(&mut world, f, fortress_top, &others);
    }

    // 8. Water cells, with specks of water or land cleaned up.
    for y in 0..h {
        for x in 0..w {
            let l = [
                land[y * w + x],
                land[y * w + (x + 1).min(w - 1)],
                land[(y + 1).min(h - 1) * w + x],
                land[(y + 1).min(h - 1) * w + (x + 1).min(w - 1)],
            ];
            world.water[y * w + x] = l.iter().sum::<f32>() < 0.0;
        }
    }
    let start_cells: Vec<usize> = starts.iter().map(|s| {
        let (x, y) = world.cell_of(*s);
        world.idx(x, y)
    }).collect();
    remove_specks(&mut world, true, 6, &start_cells);
    remove_specks(&mut world, false, 6, &start_cells);

    // 9. Shores.
    let dist_water = world.distance_to(|i| world.water[i]);
    let dist_land = world.distance_to(|i| !world.water[i]);
    for vy in 0..h {
        for vx in 0..w {
            let i = vy * w + vx;
            let dw = world.vertex_value(&dist_water, vx, vy);
            let t = v2(vx as f32, vy as f32);
            if dw == 0.0 {
                let dl = world.vertex_value(&dist_land, vx, vy);
                world.height[i] = if dl == 0.0 { SEA + 2.0 } else { SEA - 10.0 - (dl * 5.0).min(30.0) };
                continue;
            }
            let near_base = starts.iter().zip(&base_r).any(|(s, r)| s.dist(t) < r + 1.0)
                || fortress.is_some_and(|f| f.cheb(t) < f.half + 6.0 || f.on_ramp(t));
            let cliffs = match cfg.shores {
                Shores::Beaches => false,
                Shores::Cliffs => true,
                Shores::Mixed => sn.fbm(&p_shore, t, 0.07, 2) > 0.0,
            };
            let mut v = world.height[i];
            if !near_base {
                if cliffs {
                    if dw <= 3.0 {
                        v = v.max(SEA + 85.0);
                    }
                } else if dw < 6.0 {
                    v = SEA + 4.0 + (v - SEA - 4.0).max(0.0) * smoothstep(0.0, 6.0, dw);
                }
            }
            world.height[i] = v.max(SEA + 4.0);
        }
    }
    if let Some(f) = &fortress {
        let others: Vec<(V2, f32)> =
            (0..n).filter(|&k| k != f.player).map(|k| (starts[k], base_r[k])).collect();
        shape_fortress(&mut world, f, fortress_top, &others);
    }
    for v in &mut world.height {
        *v = v.clamp(0.0, MAX_H);
    }

    // 10. Make sure everybody can reach everybody (unless this is a hover map).
    let hover_required =
        matches!(cfg.landmass, Landmass::PlayerIslands | Landmass::Archipelago) && !cfg.land_bridges;
    let mut connected = false;
    let mut ramps_carved = 0;
    world.classify();
    if !hover_required {
        let mut tries = vec![0usize; n];
        for _ in 0..(3 * n + 6) {
            let comp = world.components();
            // Measure from a non-favoured start so routes reach the fortress
            // through its ramp instead of starting inside it.
            let rf = (0..n).find(|&k| fortress.is_none_or(|f| f.player != k)).unwrap_or(0);
            let c0 = comp[start_cells[rf]];
            let bad = (0..n).find(|&j| comp[start_cells[j]] != c0 || c0 == u32::MAX);
            let Some(j) = bad else {
                connected = true;
                break;
            };
            let from = if j == rf { start_cells[(rf + 1) % n] } else { start_cells[rf] };
            let wref = &world;
            let route = world.route(from, start_cells[j], |c| {
                // Never cut a second way into the fortress: its cliffs are off limits.
                if let Some(f) = fortress {
                    let t = v2((c % w) as f32 + 0.5, (c / w) as f32 + 0.5);
                    if wref.cliff[c] && (f.cheb(t) < f.half + 2.5 || f.on_ramp(t)) {
                        return None;
                    }
                }
                Some(if wref.water[c] {
                    9.0
                } else if wref.cliff[c] {
                    4.0 + wref.slope(c % w, c / w) / 25.0
                } else {
                    1.0 + wref.slope(c % w, c / w) / 60.0
                })
            });
            let Some(path) = route else { break };
            tries[j] += 1;
            // If a base still isn't reached, also cut through its rim.
            carve(&mut world, sym, &path, &starts, &base_r, tries[j] > 2, fortress);
            ramps_carved += 1;
            world.classify();
        }
        if !connected {
            notes.push("Some bases could not be connected by land.".into());
        }
    }

    // 11. Roads between neighbouring bases, and paved base pads.
    if cfg.roads && n > 1 {
        let mut pairs = Vec::new();
        for i in 0..n {
            let j = (0..n)
                .filter(|&j| j != i)
                .min_by(|&a, &b| starts[i].dist(starts[a]).total_cmp(&starts[i].dist(starts[b])))
                .unwrap_or(0);
            let p = (i.min(j), i.max(j));
            if !pairs.contains(&p) {
                pairs.push(p);
            }
        }
        for (a, b) in pairs {
            let wref = &world;
            let route = world.route(start_cells[a], start_cells[b], |c| {
                wref.passable(c).then(|| 1.0 + wref.slope(c % w, c / w) / 20.0)
            });
            if let Some(path) = route {
                for c in path {
                    let t = v2((c % w) as f32 + 0.5, (c / w) as f32 + 0.5);
                    if starts.iter().zip(&base_r).all(|(s, r)| s.dist(t) > r - 1.0) {
                        world.road[c] = true;
                        world.occ[c] |= OCC_CLEAR;
                    }
                }
            }
        }
    }
    if let Some(f) = fortress {
        for y in 0..h {
            for x in 0..w {
                let t = v2(x as f32 + 0.5, y as f32 + 0.5);
                if f.on_ramp(t) {
                    let i = world.idx(x, y);
                    world.occ[i] |= OCC_CLEAR;
                }
            }
        }
    }
    if cfg.paved_bases {
        for y in 0..h {
            for x in 0..w {
                let t = v2(x as f32 + 0.5, y as f32 + 0.5);
                let i = world.idx(x, y);
                let in_pad = starts.iter().zip(&base_r).enumerate().any(|(k, (s, r))| match fortress {
                    Some(f) if f.player == k => f.cheb(t) < r - 0.5,
                    _ => s.dist(t) < r - 0.5,
                });
                if in_pad && world.passable(i) {
                    world.pad[i] = true;
                }
            }
        }
    }

    TerrainOut { world, starts, base_r, hover_required, connected, ramps_carved, notes }
}

/// Pin the fortress top flat and drop the ground just outside it well below,
/// so its edge is cliff all the way round except at the ramp, even where hills,
/// mountains or other raised bases would otherwise meet it level.
fn shape_fortress(world: &mut World, f: &Fortress, top: f32, others: &[(V2, f32)]) {
    let (w, h) = (world.w, world.h);
    let s = f.centre;
    let floor = (top - 110.0).max(0.0);
    let hv = f.half.round() as i32;
    let (sx, sy) = (s.x.round() as i32, s.y.round() as i32);
    for vy in (sy - hv - 6).max(0)..(sy + hv + 7).min(h as i32) {
        for vx in (sx - hv - 6).max(0)..(sx + hv + 7).min(w as i32) {
            let d = (vx - sx).abs().max((vy - sy).abs());
            let i = vy as usize * w + vx as usize;
            if d <= hv {
                world.height[i] = top;
                continue;
            }
            if f.on_ramp(v2(vx as f32, vy as f32)) {
                continue;
            }
            // The first two rings make the cliff and always drop; the slope
            // back up beyond them stays out of neighbouring bases.
            let p = v2(vx as f32, vy as f32);
            if d > hv + 2 && others.iter().any(|(c, r)| c.dist(p) < r + 1.5) {
                continue;
            }
            let k = 1.0 - smoothstep(hv as f32 + 2.5, hv as f32 + 5.5, d as f32);
            if world.height[i] > floor {
                world.height[i] = mix(world.height[i], floor, k);
            }
        }
    }
    // Grade the ramp as an even, walkable slope from the top to the ground
    // at its foot, whatever is there (lowland, a hill, a mountain side).
    let (dx, dy) = (f.dir.x.round() as i32, f.dir.y.round() as i32);
    let len = f.ramp_len.round() as i32;
    let foot_at = |a: i32| (sx + dx * a, sy + dy * a);
    let (fx, fy) = foot_at(hv + len + 1);
    let max_step = CLIFF * 0.55;
    let foot = world
        .vh(fx, fy)
        .clamp(top - max_step * len as f32, top + max_step * len as f32)
        .max(0.0);
    for a in 1..=len {
        let th = mix(top, foot, a as f32 / len as f32);
        for side in -1..=1 {
            let (x, y) = foot_at(hv + a);
            let (x, y) = (x - dy * side, y + dx * side);
            if world.in_bounds(x, y) {
                let i = world.idx(x as usize, y as usize);
                world.height[i] = th;
            }
        }
    }
}

fn rng_angle(rng: &mut Rng) -> f32 {
    rng.range(0.0, TAU)
}

fn border_point(rng: &mut Rng, w: f32, h: f32) -> (V2, f32) {
    match rng.below(4) {
        0 => (v2(rng.range(4.0, w - 4.0), 1.5), FRAC_PI_2),
        1 => (v2(rng.range(4.0, w - 4.0), h - 1.5), -FRAC_PI_2),
        2 => (v2(1.5, rng.range(4.0, h - 4.0)), 0.0),
        _ => (v2(w - 1.5, rng.range(4.0, h - 4.0)), PI),
    }
}

/// Flip small 4-connected regions of water (or land) to the other kind.
fn remove_specks(world: &mut World, water: bool, min: usize, keep_land: &[usize]) {
    let n = world.w * world.h;
    let mut seen = vec![false; n];
    for s in 0..n {
        if seen[s] || world.water[s] != water {
            continue;
        }
        let mut region = vec![s];
        seen[s] = true;
        let mut k = 0;
        while k < region.len() {
            let i = region[k];
            k += 1;
            for j in world.neighbours4(i) {
                if !seen[j] && world.water[j] == water {
                    seen[j] = true;
                    region.push(j);
                }
            }
        }
        if region.len() < min && !(!water && region.iter().any(|c| keep_land.contains(c))) {
            for i in region {
                world.water[i] = !water;
            }
        }
    }
}

/// Cut a ramp / causeway along `path` (and along each of its images under
/// the symmetry), limiting the slope so the route is passable.
fn carve(
    world: &mut World,
    sym: &Symmetry,
    path: &[usize],
    starts: &[V2],
    base_r: &[f32],
    force: bool,
    fortress: Option<Fortress>,
) {
    let w = world.w;
    let in_base = |cx: f32, cy: f32| {
        let ct = v2(cx + 0.5, cy + 0.5);
        // The fortress (top, walls and ramp) is never regraded: it is the one
        // deliberately unsymmetric thing, and mirrored copies of other paths
        // would otherwise flatten its ramp. Paths are graded up to its foot.
        if fortress.is_some_and(|f| f.cheb(ct) < f.half + 2.5 || f.on_ramp(ct)) {
            return true;
        }
        !force && starts.iter().zip(base_r).any(|(s, r)| s.dist(ct) < r - 1.0)
    };
    // Cells inside bases are left alone, so pin their target height to what's
    // really there; otherwise the ramp meets the base at the wrong height.
    let pinned: Vec<bool> = path.iter().map(|&i| in_base((i % w) as f32, (i / w) as f32)).collect();
    let mut t: Vec<f32> = path
        .iter()
        .map(|&i| {
            let v = world.cell_height(i % w, i / w);
            if world.water[i] { v.max(SEA + 10.0) } else { v.max(SEA + 6.0) }
        })
        .collect();
    for _ in 0..3 {
        let prev = t.clone();
        for k in 0..t.len() {
            if pinned[k] {
                continue;
            }
            let a = k.saturating_sub(2);
            let b = (k + 2).min(t.len() - 1);
            t[k] = prev[a..=b].iter().sum::<f32>() / (b - a + 1) as f32;
        }
    }
    let lim = CLIFF / 4.5;
    for k in 1..t.len() {
        if !pinned[k] {
            t[k] = t[k].clamp(t[k - 1] - lim, t[k - 1] + lim);
        }
    }
    for k in (0..t.len().saturating_sub(1)).rev() {
        if !pinned[k] {
            t[k] = t[k].clamp(t[k + 1] - lim, t[k + 1] + lim);
        }
    }

    let frame = world.frame;
    let mut seen_ends: Vec<((i32, i32), (i32, i32))> = Vec::new();
    for g in &sym.group {
        let mut cells: Vec<(i32, i32, f32)> = Vec::new();
        for (k, &i) in path.iter().enumerate() {
            let c = v2((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
            let p = frame.transform(*g, c);
            let (cx, cy) = (p.x.floor() as i32, p.y.floor() as i32);
            if let Some(&(px, py, pt)) = cells.last() {
                let steps = (cx - px).abs().max((cy - py).abs());
                for s in 1..steps {
                    let f = s as f32 / steps as f32;
                    cells.push((
                        px + ((cx - px) as f32 * f).round() as i32,
                        py + ((cy - py) as f32 * f).round() as i32,
                        mix(pt, t[k], f),
                    ));
                }
            }
            cells.push((cx, cy, t[k]));
        }
        let ends = ((cells[0].0, cells[0].1), (cells[cells.len() - 1].0, cells[cells.len() - 1].1));
        if seen_ends.contains(&ends) {
            continue;
        }
        seen_ends.push(ends);
        for (cx, cy, th) in cells {
            if in_base(cx as f32, cy as f32) {
                continue;
            }
            for vy in cy - 1..=cy + 2 {
                for vx in cx - 1..=cx + 2 {
                    let wall = fortress.is_some_and(|f| {
                        let p = v2(vx as f32, vy as f32);
                        f.cheb(p) <= f.half + 2.0 || f.on_ramp(p)
                    });
                    if world.in_bounds(vx, vy) && !wall {
                        let i = world.idx(vx as usize, vy as usize);
                        world.height[i] = th;
                    }
                }
            }
            for y in cy - 1..=cy + 1 {
                for x in cx - 1..=cx + 1 {
                    if world.in_bounds(x, y) {
                        let i = world.idx(x as usize, y as usize);
                        world.water[i] = false;
                        if x == cx && y == cy {
                            world.occ[i] |= OCC_CLEAR;
                        }
                    }
                }
            }
        }
    }
}
