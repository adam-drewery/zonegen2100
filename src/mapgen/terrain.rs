//! Heightfield, water and passability.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use crate::config::{Config, Landmass, Shores, StartCity};
use crate::mapgen::layout::{Starts, base_radius};
use crate::mapgen::scatter::{attached_images, poly_images, scatter, sround};
use crate::mapgen::world::{CLIFF, MAX_H, OCC_CLEAR, OCC_NO_DECOR, OCC_OBJ, SEA, World};
use crate::geom::{Frame, Symmetry, SymKind, V2, v2};
use crate::mapgen::city::{Plan, nearest_orient};
use crate::tileset::palette;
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
    pub cities: Vec<City>,
    pub notes: Vec<String>,
}

pub use crate::mapgen::city::City;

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
    /// Index of the nearest polyline.
    id: Vec<usize>,
}

/// Distance from every vertex to the nearest polyline, and how far along
/// that polyline (0..1) the nearest point is.
fn poly_field(w: usize, h: usize, polys: &[Vec<V2>], reach: f32) -> PolyField {
    let mut d = vec![f32::INFINITY; w * h];
    let mut t = vec![0.0; w * h];
    let mut id = vec![0; w * h];
    for (pi, poly) in polys.iter().enumerate() {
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
                        id[i] = pi;
                    }
                }
            }
        }
    }
    PolyField { d, t, id }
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

    // Cities: free-standing ones are copied over the symmetry like any other
    // feature; start cities wrap around the chosen players' bases.
    let mut cities: Vec<City> = Vec::new();
    let mut city_rng = Rng::stream(seed, 60);
    let start_set: Vec<usize> = match cfg.start_city {
        StartCity::Nobody => Vec::new(),
        StartCity::Everybody => (0..n).collect(),
        StartCity::Favoured => {
            if st.favoured.is_none() {
                notes.push("Starting the favoured player in a city needs asymmetry turned on.".into());
            }
            st.favoured.into_iter().collect()
        }
        StartCity::SomePlayers => {
            let mut v: Vec<usize> = (0..n).filter(|_| city_rng.chance(0.5)).collect();
            if v.is_empty() {
                v.push(city_rng.below(n));
            }
            if v.len() == n && n > 1 {
                let k = city_rng.below(n);
                v.remove(k);
            }
            v
        }
    };
    // Streets meet in T-junctions where the tileset has no crossroads tile.
    let stagger = palette(cfg.tileset).roads.cross.is_none();
    // The quarter turn or mirror that carries one copy of a city onto another.
    let orient_for = |from: V2, to: V2| -> [i32; 4] {
        let (a, b) = (frame.to_norm(from), frame.to_norm(to));
        sym.group
            .iter()
            .filter(|g| g.apply(a).dist(b) < 0.02)
            .map(|g| nearest_orient(*g))
            .next()
            .unwrap_or([1, 0, 0, 1])
    };
    // Start cities share one seed so every player's town is laid out alike.
    let start_seed = city_rng.next_u64();
    let start_block = 5 + city_rng.below(3) as i32;
    let mut cramped = false;
    for &p in &start_set {
        let s = starts[p];
        let orient = start_set.first().map_or([1, 0, 0, 1], |&q| orient_for(starts[q], s));
        if let Some(f) = fortress.filter(|f| f.player == p) {
            // A walled city on the fortress top.
            let plan = Plan {
                radius: f.half,
                plaza: (base_r[p] * 0.55).max(3.5),
                block: start_block.min(6),
                stagger,
                square: Some(f.half),
            };
            cities.push(City::layout(s, Some(p), start_seed, &plan, orient));
            continue;
        }
        let mut radius = base_r[p] + 6.0 + f32::from(cfg.city_size) * 1.5;
        let mut fitted = None;
        for _ in 0..8 {
            let plan = Plan { radius, plaza: base_r[p], block: start_block, stagger, square: None };
            let city = City::layout(s, Some(p), start_seed, &plan, orient);
            let clear = (0..n).filter(|&k| k != p).all(|k| city.sdf(starts[k]) > base_r[k] + 3.0)
                && cities.iter().all(|c| city.gap(c) > 4.0);
            if clear {
                fitted = Some(city);
                break;
            }
            radius *= 0.85;
        }
        match fitted {
            Some(city) => cities.push(city),
            None => cramped = true,
        }
    }
    if cramped {
        notes.push("The bases are too close together for some start cities.".into());
    }
    if cfg.cities > 0 {
        let rad0 = (5.0 + f32::from(cfg.city_size) * 1.5) * size_k.min(1.3);
        let mut placed: Vec<City> = Vec::new();
        let fort_keep = fortress.map(|f| (f.centre, f.half * 1.5 + f.ramp_len + 3.0));
        let mut tries = 0;
        scatter(
            sym,
            &mut city_rng,
            usize::from(cfg.cities),
            merge,
            true,
            |r| {
                // Shrink the cities bit by bit if the full size won't fit.
                tries += 1;
                let shrink = (1.0 - tries as f32 * 0.006).max(0.4);
                let rad = rad0 * shrink * r.range(0.8, 1.15);
                // Look for a spot that is at least roughly clear of the bases
                // before laying a city out there.
                let q = (0..40)
                    .map(|_| v2(r.range(-0.85, 0.85), r.range(-0.85, 0.85)))
                    .find(|q| {
                        let t = frame.to_tile(*q);
                        starts.iter().zip(&base_r).all(|(s, br)| s.dist(t) > br + 5.0 + rad * 0.7)
                    })?;
                Some((q, (rad, r.next_u64(), 5 + r.below(3) as i32)))
            },
            |orbit, &(rad, cseed, block)| {
                let pts: Vec<V2> = orbit.iter().map(|q| frame.to_tile(*q)).collect();
                let plan = Plan { radius: rad, plaza: 0.0, block, stagger, square: None };
                let copies: Vec<City> =
                    pts.iter().map(|t| City::layout(*t, None, cseed, &plan, orient_for(pts[0], *t))).collect();
                for (k, copy) in copies.iter().enumerate() {
                    let (x0, y0, x1, y1) = copy.bounds();
                    let inside = x0 >= 3.0 && y0 >= 3.0 && x1 <= w as f32 - 3.0 && y1 <= h as f32 - 3.0;
                    let clear_bases = starts.iter().zip(&base_r).all(|(s, br)| copy.sdf(*s) > br + 5.0);
                    let clear_cities = cities.iter().chain(&placed).chain(&copies[..k]).all(|c| copy.gap(c) > 5.0);
                    let clear_fort = fort_keep.is_none_or(|(c, keep)| copy.sdf(c) > keep);
                    if !(inside && clear_bases && clear_cities && clear_fort) {
                        return false;
                    }
                    // Dry, so a city never dams a river or fills a lake.
                    let (bx0, by0) = ((x0 - 2.0).max(0.0) as usize, (y0 - 2.0).max(0.0) as usize);
                    for y in (by0..((y1 + 2.0) as usize).min(h)).step_by(2) {
                        for x in (bx0..((x1 + 2.0) as usize).min(w)).step_by(2) {
                            if copy.sdf(v2(x as f32, y as f32)) < 2.0 && land[y * w + x] < 0.3 {
                                return false;
                            }
                        }
                    }
                }
                placed.extend(copies);
                true
            },
        );
        let neutral = placed.len();
        cities.extend(placed);
        if neutral == 0 {
            notes.push("No room for any cities: try fewer or smaller ones, or less water.".into());
        }
    }

    // Lakes, clear of the cities.
    let mut lakes: Vec<(V2, f32)> = Vec::new();
    if cfg.lakes > 0 {
        let target = sround(f32::from(cfg.lakes) * 0.8 * af * pf, &mut rng).max(1);
        let rmax = 4.0 + f32::from(cfg.lakes) * 0.5;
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
                        && cities.iter().all(|c| c.sdf(*t) > rad * 1.5 + 3.0)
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

    // Rivers, with fords so ground units can still cross. Each river runs
    // from a map edge (or out of a lake) to somewhere: another edge, a lake
    // or the sea, or a new lake it ends in.
    if cfg.rivers > 0 {
        let orbits = sround(f32::from(cfg.rivers) * 2.0 / g, &mut rng).max(1);
        let rw = (1.2 + 0.4 * size_k).min(2.6);
        let clear = rw * 2.2 + 4.0;
        let p_meander = Perlin::new(seed ^ 0x51DE);
        let p_width = Perlin::new(seed ^ 0x71DE);
        let blocked: Vec<bool> = (0..w * h)
            .map(|i| {
                let t = vpos(i);
                !images_clear(&frame, sym, t, &starts, &base_r, clear)
                    || fortress.is_some_and(|f| f.cheb(t) < f.half + 4.0)
                    || sym.group.iter().any(|g| {
                        let q = frame.transform(*g, t);
                        cities.iter().any(|c| c.sdf(q) < rw * 1.6 + 1.5)
                    })
            })
            .collect();
        let wet = |i: usize, land: &[f32]| land[i] < -0.3;
        let on_edge = |i: usize| {
            let (x, y) = (i % w, i / w);
            x == 0 || y == 0 || x == w - 1 || y == h - 1
        };
        let min_len = 0.35 * w.min(h) as f32;
        let lake_r = |rng: &mut Rng| rng.range(3.0, 5.5) * size_k;

        #[derive(Clone, Copy, PartialEq)]
        enum End {
            Edge,
            Water,
        }
        // (polyline, river id, how each end finishes)
        let mut rivers: Vec<(Vec<V2>, usize, End, End)> = Vec::new();
        let mut new_lakes: Vec<(V2, f32)> = Vec::new();
        for rid in 0..orbits {
            let mut made = false;
            for _ in 0..30 {
                // Source: a lake now and then, otherwise a map edge.
                let (src, src_end, src_lake) = if !lakes.is_empty() && rng.chance(0.3) {
                    let (c, r) = *rng.pick(&lakes);
                    (c, End::Water, Some((c, r)))
                } else {
                    let (p, _) = border_point(&mut rng, w as f32, h as f32);
                    (v2(p.x.round().clamp(0.0, (w - 1) as f32), p.y.round().clamp(0.0, (h - 1) as f32)), End::Edge, None)
                };
                // Copies of a lake on rotated layouts can sit partly off the map.
                let src = v2(src.x.round().clamp(0.0, (w - 1) as f32), src.y.round().clamp(0.0, (h - 1) as f32));
                let si = src.y as usize * w + src.x as usize;
                if blocked[si] {
                    continue;
                }
                let away = |i: usize| {
                    let t = vpos(i);
                    t.dist(src) >= min_len && src_lake.is_none_or(|(c, r)| t.dist(c) > r * 1.3 + 3.0)
                };
                let has_water = (0..w * h).any(|i| wet(i, &land) && away(i) && !blocked[i]);
                let roll = rng.f32();
                let mut target_lake = None;
                let goal: Box<dyn Fn(usize) -> bool> = if has_water && roll < 0.5 {
                    Box::new(|i| wet(i, &land) && away(i))
                } else if roll < 0.75 {
                    // End in a new lake somewhere inland.
                    let lr = lake_r(&mut rng);
                    let t = frame.to_tile(v2(rng.range(-0.6, 0.6), rng.range(-0.6, 0.6)));
                    let near_city = sym.group.iter().any(|g| {
                        let q = frame.transform(*g, t);
                        cities.iter().any(|c| c.sdf(q) < lr + 4.0)
                    });
                    if near_city || t.dist(src) < min_len || !images_clear(&frame, sym, t, &starts, &base_r, lr + 6.0) {
                        continue;
                    }
                    target_lake = Some((t, lr));
                    Box::new(move |i| vpos(i).dist(t) < 2.0)
                } else {
                    let far = min_len.max(0.6 * w.max(h) as f32);
                    Box::new(move |i| on_edge(i) && vpos(i).dist(src) >= far)
                };
                let cost = |i: usize| {
                    if blocked[i] {
                        return None;
                    }
                    let t = vpos(i);
                    let m = p_meander.fbm(t.x / 9.0, t.y / 9.0, 2, 0.5) * 0.5 + 0.5;
                    Some(1.0 + 1.8 * m + (world.height[i] - SEA).max(0.0) / 140.0)
                };
                let Some(path) = cheapest_path(w, h, si, cost, &*goal) else { continue };
                let last = *path.last().unwrap_or(&si);
                let dst_end = if on_edge(last) && target_lake.is_none() && !wet(last, &land) {
                    End::Edge
                } else {
                    End::Water
                };
                if let Some(l) = target_lake {
                    new_lakes.extend(sym.group.iter().map(|g| (frame.transform(*g, l.0), l.1)));
                }
                // Every other vertex, then smoothed into a gentle curve.
                let mut pts: Vec<V2> = path.iter().step_by(2).map(|&i| vpos(i)).collect();
                if pts.last().is_some_and(|p| *p != vpos(last)) {
                    pts.push(vpos(last));
                }
                let poly = chaikin(&chaikin(&pts));
                for img in poly_images(&frame, sym, &poly) {
                    rivers.push((img, rid, src_end, dst_end));
                }
                made = true;
                break;
            }
            if !made {
                notes.push("A river couldn't find a way between the bases.".into());
            }
        }
        for (c, r) in &new_lakes {
            lakes.push((*c, *r));
        }
        // Mirrored copies don't always land exactly on an edge or in water:
        // carry such an end on until it does, or finish it in a pond.
        let mut ponds: Vec<(V2, f32)> = new_lakes.clone();
        let wet_at = |p: V2, land: &[f32]| {
            let (x, y) = (p.x.round() as i32, p.y.round() as i32);
            x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h && wet(y as usize * w + x as usize, land)
        };
        for (poly, _, a_end, b_end) in rivers.iter_mut() {
            for (at_start, end) in [(true, *a_end), (false, *b_end)] {
                if poly.len() < 2 {
                    continue;
                }
                let (tip, prev) = if at_start { (poly[0], poly[1]) } else { (poly[poly.len() - 1], poly[poly.len() - 2]) };
                let near_edge = tip.x < 2.5 || tip.y < 2.5 || tip.x > w as f32 - 3.5 || tip.y > h as f32 - 3.5;
                let in_water = wet_at(tip, &land) || ponds.iter().any(|(c, r)| c.dist(tip) < *r);
                let mut ext: Vec<V2> = Vec::new();
                if end == End::Edge && near_edge {
                    // Run off the map so the water meets the edge.
                    let out = if tip.x < 2.5 { v2(-1.0, 0.0) } else if tip.x > w as f32 - 3.5 { v2(1.0, 0.0) }
                        else if tip.y < 2.5 { v2(0.0, -1.0) } else { v2(0.0, 1.0) };
                    ext.push(tip + out * 4.0);
                } else if !(end == End::Water && in_water) {
                    let dir = (tip - prev).normalized();
                    let mut p = tip;
                    let mut finished = false;
                    for _ in 0..(w.max(h)) {
                        p = p + dir;
                        if p.x < 0.0 || p.y < 0.0 || p.x > (w - 1) as f32 || p.y > (h - 1) as f32 {
                            ext.push(p + dir * 3.0);
                            finished = true;
                            break;
                        }
                        let i = p.y.round() as usize * w + p.x.round() as usize;
                        if blocked[i] {
                            break;
                        }
                        ext.push(p);
                        if wet(i, &land) {
                            finished = true;
                            break;
                        }
                    }
                    if !finished {
                        let back = ext.len().min(3);
                        ext.truncate(ext.len() - back);
                        let c = ext.last().copied().unwrap_or(tip);
                        ponds.push((c, (rw * 2.0 + 1.5) * 1.1));
                    }
                }
                if at_start {
                    for p in ext {
                        poly.insert(0, p);
                    }
                } else {
                    poly.extend(ext);
                }
            }
        }

        // Carve: width wanders along each river and grows towards its end.
        let polys: Vec<Vec<V2>> = rivers.iter().map(|r| r.0.clone()).collect();
        let lens: Vec<f32> = polys.iter().map(|p| p.windows(2).map(|s| s[0].dist(s[1])).sum::<f32>()).collect();
        let width_at = |pi: usize, t: f32| {
            let rid = rivers[pi].1 as f32;
            let arc = t * lens[pi];
            let n = p_width.get(arc / 14.0 + rid * 31.7, rid * 7.3) * 0.5 + 0.5;
            (rw * (0.55 + 0.9 * n) * mix(0.75, 1.4, t)).max(0.9)
        };
        let f = poly_field(w, h, &polys, rw * 2.4 + 7.0);
        for i in 0..w * h {
            if f.d[i].is_finite() {
                let wd = width_at(f.id[i], f.t[i]);
                land[i] -= 3.0 * (1.0 - smoothstep(wd, wd + 1.2, f.d[i]));
                world.height[i] -= 30.0 * (1.0 - smoothstep(wd, wd + 6.0, f.d[i]));
            }
        }
        for (c, r) in &ponds {
            let reach = r * 1.5 + 2.0;
            for vy in (c.y - reach).max(0.0) as usize..=((c.y + reach).max(0.0) as usize).min(h - 1) {
                for vx in (c.x - reach).max(0.0) as usize..=((c.x + reach).max(0.0) as usize).min(w - 1) {
                    let t = v2(vx as f32, vy as f32);
                    let d = t.dist(*c) * (1.0 + 0.25 * wob(t));
                    land[vy * w + vx] -= 3.0 * (1.0 - smoothstep(r * 0.7, r * 1.05, d));
                }
            }
        }
        if cfg.river_crossings > 0 {
            let spacing = mix(70.0, 12.0, f32::from(cfg.river_crossings) / 10.0);
            let mut fords: Vec<(V2, f32)> = Vec::new();
            for (pi, p) in polys.iter().enumerate() {
                let mut acc = spacing * 0.5;
                let mut run = 0.0;
                for s in p.windows(2) {
                    let seg = s[0].dist(s[1]);
                    acc += seg;
                    run += seg;
                    let t = run / lens[pi].max(1.0);
                    if acc >= spacing && t > 0.05 && t < 0.92 {
                        let c = s[1];
                        let inside = c.x > 3.0 && c.y > 3.0 && c.x < w as f32 - 4.0 && c.y < h as f32 - 4.0;
                        if inside && !ponds.iter().chain(&lakes).any(|(lc, lr)| lc.dist(c) < lr + 2.0) {
                            acc = 0.0;
                            fords.push((c, width_at(pi, t)));
                        }
                    }
                }
            }
            for (c, wd) in fords {
                // Wide enough to span the river here, with dry banks either side.
                let r = wd + 3.0;
                for vy in (c.y - r - 3.0).max(0.0) as usize..=((c.y + r + 3.0) as usize).min(h - 1) {
                    for vx in (c.x - r - 3.0).max(0.0) as usize..=((c.x + r + 3.0) as usize).min(w - 1) {
                        let d = v2(vx as f32, vy as f32).dist(c);
                        let i = vy * w + vx;
                        land[i] = land[i].max(2.0 * (1.0 - smoothstep(r - 1.5, r, d)) - 1.0);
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
        for c in &cities {
            land[i] = land[i].max(3.0 * (1.0 - smoothstep(0.0, 3.0, c.sdf(t))) - 1.0);
        }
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
    // Level the cities: a start city sits at its base's height, others at
    // the average height of their ground.
    for c in &cities {
        if c.on_fortress {
            continue;
        }
        let level = match c.start_of {
            Some(p) => base_h[p],
            None => {
                let (mut sum, mut cnt) = (0.0f32, 0.0f32);
                for i in 0..w * h {
                    if c.sdf(vpos(i)) < 0.0 {
                        sum += world.height[i];
                        cnt += 1.0;
                    }
                }
                (sum / cnt.max(1.0)).clamp(SEA + 45.0, 360.0)
            }
        };
        for i in 0..w * h {
            let t = vpos(i);
            let d = c.sdf(t);
            let d = if d > 0.0 { d * (1.0 + 0.4 * wob(t)) } else { d };
            let k = 1.0 - smoothstep(0.5, 5.0, d);
            if k > 0.0 {
                world.height[i] = mix(world.height[i], level, k);
            }
        }
    }
    let city_start: Vec<bool> = (0..n).map(|p| cities.iter().any(|c| c.start_of == Some(p))).collect();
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
        let (raise, nramps) = if cfg.base_plateau.ramps() > 0 && min_gap >= 18.0 && !city_start[i] {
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
        // Every base, and every free-standing city, must be reachable.
        let mut targets = start_cells.clone();
        for c in cities.iter().filter(|c| c.start_of.is_none()) {
            let (x, y) = world.cell_of(c.c);
            targets.push(world.idx(x, y));
        }
        let nt = targets.len();
        let mut tries = vec![0usize; nt];
        for _ in 0..(3 * nt + 6) {
            let comp = world.components();
            // Measure from a non-favoured start so routes reach the fortress
            // through its ramp instead of starting inside it.
            let rf = (0..n).find(|&k| fortress.is_none_or(|f| f.player != k)).unwrap_or(0);
            let c0 = comp[start_cells[rf]];
            let bad = (0..nt).find(|&j| comp[targets[j]] != c0 || c0 == u32::MAX);
            let Some(j) = bad else { break };
            let from = if j == rf { targets[(rf + 1) % n] } else { targets[rf] };
            let wref = &world;
            let route = world.route(from, targets[j], |c| {
                // Never cut a second way into the fortress: its cliffs are off limits.
                if let Some(f) = fortress {
                    let t = v2((c % w) as f32 + 0.5, (c / w) as f32 + 0.5);
                    // Any cell touching a protected corner (see carve) is out of bounds.
                    if wref.cliff[c] && (f.cheb(t) < f.half + 3.0 || f.on_ramp(t)) {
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
        let comp = world.components();
        let rf = (0..n).find(|&k| fortress.is_none_or(|f| f.player != k)).unwrap_or(0);
        let c0 = comp[start_cells[rf]];
        connected = c0 != u32::MAX && start_cells.iter().all(|&c| comp[c] == c0);
        if targets[n..].iter().any(|&c| comp[c] != c0) {
            notes.push("A city couldn't be connected to the bases by land.".into());
        }
        if !connected {
            notes.push("Some bases could not be connected by land.".into());
        }
    }

    // 11. City streets, roads between places, and paved base pads.
    for c in &cities {
        let ri = c.r.ceil() as i32 + 2;
        for y in (c.cy - ri).max(0)..(c.cy + ri + 1).min(h as i32) {
            for x in (c.cx - ri).max(0)..(c.cx + ri + 1).min(w as i32) {
                let i = y as usize * w + x as usize;
                if !c.contains(x, y) || !world.passable(i) {
                    continue;
                }
                world.city[i] = true;
                world.occ[i] |= OCC_NO_DECOR;
                if c.is_street(x, y) {
                    world.road[i] = true;
                    world.occ[i] |= OCC_CLEAR;
                }
            }
        }
    }
    {
        // Places to link: cities (if wanted) and bases (if roads are on).
        let mut nodes: Vec<usize> = Vec::new();
        let mut node_pos: Vec<V2> = Vec::new();
        if cfg.city_roads && cities.len() + usize::from(cfg.roads) * n > 1 {
            for c in &cities {
                let (x, y) = world.cell_of(c.c);
                nodes.push(world.idx(x, y));
                node_pos.push(c.c);
            }
        }
        if cfg.roads {
            for p in 0..n {
                if !(cfg.city_roads && city_start[p]) {
                    nodes.push(start_cells[p]);
                    node_pos.push(starts[p]);
                }
            }
        }
        let m = nodes.len();
        let mut edges: Vec<(usize, usize)> = Vec::new();
        if m > 1 {
            // Minimum spanning tree, plus a few extra links for loops.
            let mut in_tree = vec![false; m];
            in_tree[0] = true;
            for _ in 1..m {
                let mut best = (f32::INFINITY, 0, 0);
                for a in (0..m).filter(|&a| in_tree[a]) {
                    for b in (0..m).filter(|&b| !in_tree[b]) {
                        let d = node_pos[a].dist(node_pos[b]);
                        if d < best.0 {
                            best = (d, a, b);
                        }
                    }
                }
                in_tree[best.2] = true;
                edges.push((best.1, best.2));
            }
            for a in 0..m {
                let mut others: Vec<usize> = (0..m).filter(|&b| b != a).collect();
                others.sort_by(|&x, &y| node_pos[a].dist(node_pos[x]).total_cmp(&node_pos[a].dist(node_pos[y])));
                if let Some(&b) = others.get(1)
                    && !edges.contains(&(a, b))
                    && !edges.contains(&(b, a))
                    && city_rng.chance(0.4)
                {
                    edges.push((a, b));
                }
            }
        }
        let in_base = |t: V2| starts.iter().zip(&base_r).any(|(s, r)| s.dist(t) < r - 1.0);
        let in_plaza = |t: V2| cities.iter().any(|c| c.in_plaza(t, 0.0));
        let mut failed = 0;
        for (a, b) in edges {
            let path = road_path(&world, nodes[a], nodes[b]);
            let Some(path) = path else {
                failed += 1;
                continue;
            };
            for c in path {
                let t = v2((c % w) as f32 + 0.5, (c / w) as f32 + 0.5);
                if !in_base(t) && !in_plaza(t) {
                    world.road[c] = true;
                    world.occ[c] |= OCC_CLEAR;
                }
            }
        }
        if failed > 0 {
            notes.push(format!("{failed} road link(s) couldn't be built: water or cliffs in the way."));
        }
        let keep_off = |c: usize| {
            let t = v2((c % w) as f32 + 0.5, (c / w) as f32 + 0.5);
            in_base(t) || in_plaza(t) || fortress.is_some_and(|f| f.on_ramp(t))
        };
        finish_roads(&mut world, palette(cfg.tileset).roads.bend.is_some(), keep_off);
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

    TerrainOut { world, starts, base_r, hover_required, connected, ramps_carved, cities, notes }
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

/// Tidy the road network for texturing: drop lone road cells and, where the
/// tileset has no bend tile, turn each bend into a T with a one-tile spur so
/// it can be drawn with the T-junction and road-end tiles.
fn finish_roads(world: &mut World, has_bend: bool, keep_off: impl Fn(usize) -> bool) {
    let (w, h) = (world.w as i32, world.h as i32);
    let at = |world: &World, x: i32, y: i32| x >= 0 && y >= 0 && x < w && y < h && world.road[(y * w + x) as usize];
    const DIRS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            if world.road[i] && !DIRS.iter().any(|&(dx, dy)| at(world, x + dx, y + dy)) {
                world.road[i] = false;
            }
        }
    }
    if has_bend {
        return;
    }
    for y in 0..h {
        for x in 0..w {
            if !at(world, x, y) {
                continue;
            }
            let arms: Vec<usize> = (0..4).filter(|&k| at(world, x + DIRS[k].0, y + DIRS[k].1)).collect();
            if arms.len() != 2 || arms[1] - arms[0] == 2 {
                continue;
            }
            // Carry on straight past the bend, along the longer of the two
            // roads if there's room, else the other.
            let run = |k: usize| (1..8).take_while(|&s| at(world, x + DIRS[k].0 * s, y + DIRS[k].1 * s)).count();
            let mut opts = [(arms[0] + 2) % 4, (arms[1] + 2) % 4];
            if run(arms[0]) < run(arms[1]) {
                opts.swap(0, 1);
            }
            for k in opts {
                let (sx, sy) = (x + DIRS[k].0, y + DIRS[k].1);
                if sx < 1 || sy < 1 || sx >= w - 1 || sy >= h - 1 {
                    continue;
                }
                let j = (sy * w + sx) as usize;
                let alone = DIRS.iter().all(|&(dx, dy)| (sx + dx, sy + dy) == (x, y) || !at(world, sx + dx, sy + dy));
                if alone && world.passable(j) && world.occ[j] & OCC_OBJ == 0 && !keep_off(j) {
                    world.road[j] = true;
                    world.occ[j] |= OCC_CLEAR;
                    break;
                }
            }
        }
    }
}

/// A road between two cells: 4-connected, over walkable ground, preferring
/// straight runs, existing roads and streets, and keeping out of city blocks.
fn road_path(world: &World, from: usize, to: usize) -> Option<Vec<usize>> {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    const DIRS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
    let (w, h) = (world.w, world.h);
    let tx = (to % w) as i32;
    let ty = (to / w) as i32;
    let state = |c: usize, d: usize| c * 5 + d;
    let mut dist = vec![f32::INFINITY; w * h * 5];
    let mut prev = vec![usize::MAX; w * h * 5];
    let mut heap = BinaryHeap::new();
    let s0 = state(from, 4);
    dist[s0] = 0.0;
    heap.push(Reverse((0u32, s0)));
    let enter = |c: usize| -> Option<f32> {
        if c == to {
            return Some(1.0);
        }
        if !world.passable(c) {
            return None;
        }
        let (x, y) = (c % w, c / w);
        let beside = world.neighbours4(c).any(|j| world.road[j]);
        Some(if world.road[c] {
            0.4
        } else if world.city[c] && !world.pad[c] {
            5.0
        } else {
            1.0 + world.slope(x, y) / 25.0 + if beside { 2.0 } else { 0.0 }
        })
    };
    while let Some(Reverse((_, st))) = heap.pop() {
        let (c, d) = (st / 5, st % 5);
        let g = dist[st];
        if c == to {
            let mut cells = vec![c];
            let mut k = st;
            while prev[k] != usize::MAX {
                k = prev[k];
                cells.push(k / 5);
            }
            cells.reverse();
            cells.dedup();
            return Some(cells);
        }
        let (x, y) = ((c % w) as i32, (c / w) as i32);
        for (nd, (dx, dy)) in DIRS.iter().enumerate() {
            let (nx, ny) = (x + dx, y + dy);
            if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                continue;
            }
            let nb = ny as usize * w + nx as usize;
            let Some(step) = enter(nb) else { continue };
            let turn = if d != 4 && d != nd { 4.0 } else { 0.0 };
            let ng = g + step + turn;
            let ns = state(nb, nd);
            if ng < dist[ns] {
                dist[ns] = ng;
                prev[ns] = st;
                let hcost = ((nx - tx).abs() + (ny - ty).abs()) as f32 * 0.4;
                heap.push(Reverse(((ng + hcost).to_bits(), ns)));
            }
        }
    }
    None
}

/// Corner-cutting smoothing that keeps both ends in place.
fn chaikin(p: &[V2]) -> Vec<V2> {
    if p.len() < 3 {
        return p.to_vec();
    }
    let mut out = vec![p[0]];
    for s in p.windows(2) {
        out.push(s[0] * 0.75 + s[1] * 0.25);
        out.push(s[0] * 0.25 + s[1] * 0.75);
    }
    out.push(p[p.len() - 1]);
    out
}

/// Cheapest 8-connected path over vertices from `start` to the first vertex
/// where `goal` holds. `cost` gives the price of entering a vertex, or None
/// if it can't be entered.
fn cheapest_path(
    w: usize,
    h: usize,
    start: usize,
    cost: impl Fn(usize) -> Option<f32>,
    goal: &dyn Fn(usize) -> bool,
) -> Option<Vec<usize>> {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    let mut dist = vec![f32::INFINITY; w * h];
    let mut prev = vec![usize::MAX; w * h];
    let mut heap = BinaryHeap::new();
    dist[start] = 0.0;
    heap.push(Reverse((0u32, start)));
    while let Some(Reverse((dbits, c))) = heap.pop() {
        let d = f32::from_bits(dbits);
        if d > dist[c] {
            continue;
        }
        if c != start && goal(c) {
            let mut path = vec![c];
            let mut k = c;
            while prev[k] != usize::MAX {
                k = prev[k];
                path.push(k);
            }
            path.reverse();
            return Some(path);
        }
        let (x, y) = ((c % w) as i32, (c / w) as i32);
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let (nx, ny) = (x + dx, y + dy);
            if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                continue;
            }
            let nb = ny as usize * w + nx as usize;
            let Some(step) = cost(nb) else { continue };
            let nd = d + step * if dx != 0 && dy != 0 { std::f32::consts::SQRT_2 } else { 1.0 };
            if nd < dist[nb] {
                dist[nb] = nd;
                prev[nb] = c;
                heap.push(Reverse((nd.to_bits(), nb)));
            }
        }
    }
    None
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
