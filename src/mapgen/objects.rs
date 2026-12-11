//! Structures, droids and features.

use std::f32::consts::TAU;

use crate::config::{BaseLevel, Config, ScavPlacement, ScavSize};
use crate::mapgen::layout::Starts;
use crate::mapgen::scatter::{scatter, scatter_upto};
use crate::mapgen::terrain::TerrainOut;
use crate::mapgen::world::{CLIFF, OCC_CLEAR, OCC_NO_DECOR, OCC_OBJ, World};
use crate::geom::{Mat2, V2, v2};
use crate::noise::{Perlin, mix, smoothstep};
use crate::rng::Rng;
use crate::tileset::palette;

#[derive(Debug, Clone)]
pub struct Oil {
    pub x: usize,
    pub y: usize,
    /// Player whose base this oil belongs to.
    pub base_of: Option<usize>,
    pub derrick: Option<i8>,
}

#[derive(Debug, Clone)]
pub struct Obj {
    pub name: String,
    pub x: usize,
    pub y: usize,
    pub fw: usize,
    pub fh: usize,
    pub player: i8,
    pub modules: u8,
    pub dir: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeatKind {
    Tree,
    Boulder,
    Ruin,
    Drum,
    ScavProp,
    Building,
}

#[derive(Debug, Clone)]
pub struct Feat {
    pub name: String,
    pub x: usize,
    pub y: usize,
    pub fw: usize,
    pub fh: usize,
    pub kind: FeatKind,
    pub dir: u16,
}

#[derive(Debug, Clone)]
pub struct Truck {
    pub x: usize,
    pub y: usize,
    pub player: i8,
}

#[derive(Debug, Default)]
pub struct Objects {
    pub oils: Vec<Oil>,
    pub structs: Vec<Obj>,
    pub feats: Vec<Feat>,
    pub trucks: Vec<Truck>,
    pub scav_outposts: Vec<V2>,
    /// Camps added next to the non-favoured players by asymmetry, on top
    /// of the requested number.
    pub harass_camps: usize,
    pub city_buildings: usize,
    pub notes: Vec<String>,
}

struct Ctx<'a> {
    cfg: &'a Config,
    st: &'a Starts,
    starts: &'a [V2],
    base_r: &'a [f32],
    comp: Vec<u32>,
    base_comp: Vec<u32>,
    hover: bool,
}

impl Ctx<'_> {
    fn allowed(&self, i: usize) -> bool {
        let c = self.comp[i];
        c != u32::MAX && (self.hover || self.base_comp.contains(&c))
    }
    fn min_base_clearance(&self, t: V2) -> f32 {
        self.starts
            .iter()
            .zip(self.base_r)
            .map(|(s, r)| s.dist(t) - r)
            .fold(f32::INFINITY, f32::min)
    }
}

const EDGE: i32 = 4;

fn footprint_ok(
    world: &World,
    ctx: &Ctx,
    x: i32,
    y: i32,
    fw: usize,
    fh: usize,
    max_slope: f32,
    forbid: u8,
    comp: Option<u32>,
) -> bool {
    let (w, h) = (world.w as i32, world.h as i32);
    if x < EDGE || y < EDGE || x + fw as i32 > w - EDGE || y + fh as i32 > h - EDGE {
        return false;
    }
    for cy in y..y + fh as i32 {
        for cx in x..x + fw as i32 {
            let i = world.idx(cx as usize, cy as usize);
            if !world.passable(i)
                || world.occ[i] & forbid != 0
                || world.slope(cx as usize, cy as usize) > max_slope
                || !ctx.allowed(i)
            {
                return false;
            }
            if let Some(c) = comp
                && ctx.comp[i] != c
            {
                return false;
            }
        }
    }
    true
}

fn ring_free(world: &World, x: i32, y: i32, fw: usize, fh: usize, bits: u8) -> bool {
    for cy in y - 1..=y + fh as i32 {
        for cx in x - 1..=x + fw as i32 {
            if world.in_bounds(cx, cy) && world.occ[world.idx(cx as usize, cy as usize)] & bits != 0 {
                return false;
            }
        }
    }
    true
}

fn mark(world: &mut World, x: usize, y: usize, fw: usize, fh: usize, bits: u8, ring_bits: u8) {
    for cy in y as i32 - 1..=(y + fh) as i32 {
        for cx in x as i32 - 1..=(x + fw) as i32 {
            if !world.in_bounds(cx, cy) {
                continue;
            }
            let i = world.idx(cx as usize, cy as usize);
            let inside = cx >= x as i32 && cy >= y as i32 && cx < (x + fw) as i32 && cy < (y + fh) as i32;
            if inside {
                world.occ[i] |= bits;
            } else if world.occ[i] & OCC_OBJ == 0 {
                world.occ[i] |= ring_bits;
            }
        }
    }
}

fn oil_ok(world: &World, ctx: &Ctx, t: V2, comp: Option<u32>) -> Option<(usize, usize)> {
    let (x, y) = world.cell_of(t);
    let (xi, yi) = (x as i32, y as i32);
    if !footprint_ok(world, ctx, xi, yi, 1, 1, 45.0, OCC_OBJ | OCC_CLEAR, comp) {
        return None;
    }
    if !ring_free(world, xi, yi, 1, 1, OCC_OBJ) {
        return None;
    }
    for cy in yi - 1..=yi + 1 {
        for cx in xi - 1..=xi + 1 {
            if world.in_bounds(cx, cy) && world.slope(cx as usize, cy as usize) > 50.0 {
                return None;
            }
        }
    }
    Some((x, y))
}

fn add_oil(world: &mut World, objs: &mut Objects, x: usize, y: usize, base_of: Option<usize>) {
    world.flatten(x, y, 1, 1);
    mark(world, x, y, 1, 1, OCC_OBJ, OCC_CLEAR);
    objs.oils.push(Oil { x, y, base_of, derrick: None });
}

/// Oils near a representative player, replicated over the symmetry so every
/// player in its orbit gets the same number.
fn oils_near_players(
    world: &mut World,
    ctx: &Ctx,
    objs: &mut Objects,
    rng: &mut Rng,
    count: usize,
    dmin: impl Fn(usize) -> f32,
    dmax: impl Fn(usize) -> f32,
    is_base: bool,
    reps: &[usize],
) -> usize {
    let frame = world.frame;
    let sym = &ctx.st.sym;
    let merge = 1.5 / frame.scale();
    let mut short = 0;
    for &r in reps {
        let rep_n = ctx.st.pos[r];
        let stab = sym.stabilizer(rep_n, 0.02);
        let lone = stab.len() == sym.order() && sym.order() > 1;
        let mut remaining = count;
        let mut tries = 0;
        while remaining > 0 && tries < 500 {
            tries += 1;
            let a = rng.range(0.0, TAU);
            let d = rng.range(dmin(r), dmax(r).max(dmin(r) + 0.5));
            let qt = ctx.starts[r] + V2::from_angle(a) * d;
            let mut q = frame.to_norm(qt);
            let mut s_orbit: Vec<V2> = Vec::new();
            for g in &stab {
                let p = g.apply(q);
                if s_orbit.iter().all(|o| o.dist(p) > merge) {
                    s_orbit.push(p);
                }
            }
            if lone {
                s_orbit = vec![q];
            } else if s_orbit.len() > remaining {
                let mean = s_orbit.iter().fold(v2(0.0, 0.0), |acc, p| acc + *p) * (1.0 / s_orbit.len() as f32);
                q = mean;
                s_orbit = vec![mean];
            }
            // Each image belongs to the image of the representative player.
            let pts: Vec<(V2, usize)> = if lone {
                s_orbit.iter().map(|p| (*p, r)).collect()
            } else {
                let mut v: Vec<(V2, usize)> = Vec::new();
                for g in &sym.group {
                    let p = g.apply(q);
                    if v.iter().all(|(o, _)| o.dist(p) > merge) {
                        let img = g.apply(rep_n);
                        let owner = (0..ctx.st.pos.len())
                            .min_by(|&a, &b| ctx.st.pos[a].dist(img).total_cmp(&ctx.st.pos[b].dist(img)))
                            .unwrap_or(r);
                        v.push((p, owner));
                    }
                }
                v
            };
            let mut cells = Vec::new();
            for &(p, owner) in &pts {
                let t = frame.to_tile(p);
                let comp = is_base.then(|| ctx.base_comp[owner]);
                match oil_ok(world, ctx, t, comp) {
                    Some(c) if !cells.iter().any(|(cc, _)| *cc == c) => cells.push((c, owner)),
                    _ => {
                        cells.clear();
                        break;
                    }
                }
            }
            if cells.is_empty() {
                continue;
            }
            for ((x, y), owner) in cells {
                add_oil(world, objs, x, y, is_base.then_some(owner));
            }
            remaining -= s_orbit.len().min(remaining);
        }
        short += remaining;
    }
    short
}

/// Cell offsets of a compact cluster of `n` oils: rows across `perp`,
/// stacked along `dir`, one free tile between neighbours.
fn cluster_offsets(n: usize, dir: (i32, i32), perp: (i32, i32)) -> Vec<(i32, i32)> {
    let cols = (n as f32).sqrt().ceil().max(1.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut row = 0i32;
    while out.len() < n {
        let len = cols.min(n - out.len());
        for j in 0..len {
            let u = 2 * j as i32 - (len as i32 - 1);
            let v = 2 * row;
            out.push((perp.0 * u + dir.0 * v, perp.1 * u + dir.1 * v));
        }
        row += 1;
    }
    out
}

/// Base oil as one tight group per player. The cluster centre is chosen for a
/// representative player and mapped to every player in its orbit, so each
/// player's group sits on equivalent ground. Returns the representatives
/// whose orbit had no room for a group.
fn base_oil_clusters(world: &mut World, ctx: &Ctx, objs: &mut Objects, rng: &mut Rng, count: usize) -> Vec<usize> {
    let mut failed = Vec::new();
    if count == 0 {
        return failed;
    }
    let frame = world.frame;
    let sym = &ctx.st.sym;
    let centre = v2(world.w as f32 / 2.0, world.h as f32 / 2.0);
    for &r in &ctx.st.reps {
        let rep_n = ctx.st.pos[r];
        // One group element per player in this orbit.
        let mut members: Vec<(usize, crate::geom::Mat2)> = Vec::new();
        for g in &sym.group {
            let img = g.apply(rep_n);
            let owner = (0..ctx.st.pos.len())
                .min_by(|&a, &b| ctx.st.pos[a].dist(img).total_cmp(&ctx.st.pos[b].dist(img)))
                .unwrap_or(r);
            if ctx.st.pos[owner].dist(img) < 0.05 && members.iter().all(|(o, _)| *o != owner) {
                members.push((owner, *g));
            }
        }
        if members.is_empty() {
            members.push((r, crate::geom::Mat2::I));
        }
        let br = ctx.base_r[r];
        // The group may sit at the edge of the base or just past it: on small
        // bases that's the only room, and it's still the player's own oil.
        let lo = (br * 0.45).max(3.0);
        let hi = (br + 1.0).max(lo);
        let s = ctx.starts[r];
        let away = if s.dist(centre) < 1.0 { std::f32::consts::FRAC_PI_2 } else { (s - centre).angle() };
        let mut done = false;
        for tries in 0..600 {
            // Prefer the back of the base, away from the action.
            let a = if tries < 300 { away + rng.range(-1.7, 1.7) } else { rng.range(0.0, TAU) };
            let d = rng.range(lo, hi + 0.01);
            let ct = s + V2::from_angle(a) * d;
            let mut cells: Vec<((usize, usize), usize)> = Vec::new();
            let mut ok = true;
            'players: for &(owner, g) in &members {
                let st = ctx.starts[owner];
                let c = if owner == r { ct } else { frame.transform(g, ct) };
                // Axis-aligned grid, rows facing away from the start.
                let off = c - st;
                let dir = if off.x.abs() >= off.y.abs() {
                    (if off.x >= 0.0 { 1 } else { -1 }, 0)
                } else {
                    (0, if off.y >= 0.0 { 1 } else { -1 })
                };
                let perp = (-dir.1, dir.0);
                let (cx, cy) = world.cell_of(c);
                for (dx, dy) in cluster_offsets(count, dir, perp) {
                    let (x, y) = (cx as i32 + dx, cy as i32 + dy);
                    if !world.in_bounds(x, y) {
                        ok = false;
                        break 'players;
                    }
                    let t = v2(x as f32 + 0.5, y as f32 + 0.5);
                    // Stay on our own side: well clear of every other start.
                    let theirs = ctx
                        .starts
                        .iter()
                        .enumerate()
                        .any(|(k, o)| k != owner && o.dist(t) < (t.dist(st) + 2.0).max(4.0));
                    if theirs || t.dist(st) > ctx.base_r[owner] + 3.5 || t.dist(st) < 2.5 {
                        ok = false;
                        break 'players;
                    }
                    match oil_ok(world, ctx, t, Some(ctx.base_comp[owner])) {
                        Some(cell) if cells.iter().all(|(c2, _)| *c2 != cell) => cells.push((cell, owner)),
                        _ => {
                            ok = false;
                            break 'players;
                        }
                    }
                }
            }
            if ok {
                for ((x, y), owner) in cells {
                    add_oil(world, objs, x, y, Some(owner));
                }
                done = true;
                break;
            }
        }
        if !done {
            failed.push(r);
        }
    }
    failed
}

/// Spiral of cell offsets within `r`, nearest first, ties broken by how
/// close they are to `facing`.
fn spiral(r: f32, facing: V2) -> Vec<(i32, i32)> {
    let ri = r.ceil() as i32;
    let fa = facing.angle();
    let mut v = Vec::new();
    for dy in -ri..=ri {
        for dx in -ri..=ri {
            let p = v2(dx as f32, dy as f32);
            if p.len() <= r {
                let da = ((p.angle() - fa + std::f32::consts::PI).rem_euclid(TAU) - std::f32::consts::PI).abs();
                v.push((dx, dy, (p.len() * 2.0).round(), da));
            }
        }
    }
    v.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.3.total_cmp(&b.3)));
    v.into_iter().map(|(x, y, _, _)| (x, y)).collect()
}

fn place_structure(
    world: &mut World,
    ctx: &Ctx,
    objs: &mut Objects,
    centre: V2,
    offsets: &[(i32, i32)],
    spec: (&str, usize, usize, u8),
    player: i8,
    comp: Option<u32>,
    walkway: bool,
) -> bool {
    let (name, fw, fh, modules) = spec;
    for &(dx, dy) in offsets {
        let x = (centre.x - fw as f32 / 2.0).round() as i32 + dx;
        let y = (centre.y - fh as f32 / 2.0).round() as i32 + dy;
        if !footprint_ok(world, ctx, x, y, fw, fh, 60.0, OCC_OBJ | OCC_CLEAR, comp) {
            continue;
        }
        if walkway && !ring_free(world, x, y, fw, fh, OCC_OBJ) {
            continue;
        }
        let (x, y) = (x as usize, y as usize);
        world.flatten(x, y, fw, fh);
        mark(world, x, y, fw, fh, OCC_OBJ, if walkway { OCC_CLEAR } else { 0 });
        objs.structs.push(Obj { name: name.into(), x, y, fw, fh, player, modules, dir: 0 });
        return true;
    }
    false
}

/// Last resort for a cramped or broken start: flatten the 2x2 under the
/// start point and put the HQ there, so every player always has one.
fn force_hq(world: &mut World, objs: &mut Objects, s: V2, player: i8) -> bool {
    let (x, y) = ((s.x as usize).saturating_sub(1), (s.y as usize).saturating_sub(1));
    if x + 2 >= world.w || y + 2 >= world.h {
        return false;
    }
    for cy in y..y + 2 {
        for cx in x..x + 2 {
            let i = world.idx(cx, cy);
            if world.occ[i] & OCC_OBJ != 0 {
                return false;
            }
            world.water[i] = false;
        }
    }
    world.flatten(x, y, 2, 2);
    world.classify();
    mark(world, x, y, 2, 2, OCC_OBJ, OCC_CLEAR);
    objs.structs.push(Obj { name: "A0CommandCentre".into(), x, y, fw: 2, fh: 2, player, modules: 0, dir: 0 });
    true
}

fn build_base(world: &mut World, ctx: &Ctx, objs: &mut Objects, rng: &mut Rng, p: usize) {
    let cfg = ctx.cfg;
    let s = ctx.starts[p];
    let r = ctx.base_r[p];
    let centre = v2(world.w as f32 / 2.0, world.h as f32 / 2.0);
    let facing = if s.dist(centre) < 1.0 { v2(0.0, 1.0) } else { (centre - s).normalized() };
    let offsets = spiral(r + 1.5, facing);
    let comp = Some(ctx.base_comp[p]);
    let pl = p as i8;

    let base_oils: Vec<usize> = (0..objs.oils.len()).filter(|&i| objs.oils[i].base_of == Some(p)).collect();
    let adv = cfg.base_level == BaseLevel::Advanced;
    if cfg.base_level != BaseLevel::None {
        let gens = if adv { base_oils.len().div_ceil(4).max(1) } else { 1 };
        let mut list: Vec<(&str, usize, usize, u8)> = vec![
            ("A0CommandCentre", 2, 2, 0),
            ("A0LightFactory", 3, 3, if adv { 2 } else { 0 }),
            ("A0PowerGenerator", 2, 2, u8::from(adv)),
            ("A0ResearchFacility", 2, 2, u8::from(adv)),
        ];
        if adv {
            list.push(("A0CyborgFactory", 1, 2, 0));
            list.push(("A0ResearchFacility", 2, 2, 1));
            for _ in 1..gens {
                list.push(("A0PowerGenerator", 2, 2, 1));
            }
        }
        let mut placed_gens = 0;
        let wide = spiral(r + 9.0, facing);
        for spec in list {
            // Cramped start: fall back to a wider search, then drop the walkway gap.
            let ok = place_structure(world, ctx, objs, s, &offsets, spec, pl, comp, true)
                || place_structure(world, ctx, objs, s, &wide, spec, pl, comp, true)
                || place_structure(world, ctx, objs, s, &wide, spec, pl, comp, false);
            let ok = ok || (spec.0 == "A0CommandCentre" && force_hq(world, objs, s, pl));
            if ok && spec.0 == "A0PowerGenerator" {
                placed_gens += 1;
            }
            if !ok {
                objs.notes.push(format!("Player {} base had no room for {}.", p + 1, spec.0));
            }
        }
        let derricks = if adv { base_oils.len() } else { base_oils.len().min(4) };
        for &oi in base_oils.iter().take(derricks.min(placed_gens * 4)) {
            objs.oils[oi].derrick = Some(pl);
        }
        if adv {
            let defs = ["WallTower01", "GuardTower1", "GuardTower1", "WallTower01"];
            for (k, a) in [-0.45f32, -1.1, 1.1, 0.45].iter().enumerate() {
                let target = s + Mat2::rot(*a).apply(facing) * (r - 0.5);
                let near = spiral(3.0, facing);
                place_structure(world, ctx, objs, target + v2(0.5, 0.5), &near, (defs[k], 1, 1, 0), pl, comp, false);
            }
        }
    }

    let trucks = usize::from(cfg.trucks)
        + if ctx.st.favoured == Some(p) { usize::from(cfg.fav_trucks) } else { 0 };
    let mut used: Vec<(usize, usize)> = Vec::new();
    for &(dx, dy) in &offsets {
        if used.len() >= trucks {
            break;
        }
        let (x, y) = (s.x as i32 + dx, s.y as i32 + dy);
        if !world.in_bounds(x, y) || (dx.abs() < 2 && dy.abs() < 2) {
            continue;
        }
        let (x, y) = (x as usize, y as usize);
        let i = world.idx(x, y);
        if world.passable(i) && world.occ[i] & OCC_OBJ == 0 && ctx.comp[i] == ctx.base_comp[p] && !used.contains(&(x, y)) {
            used.push((x, y));
        }
    }
    let _ = rng;
    objs.trucks.extend(used.into_iter().map(|(x, y)| Truck { x, y, player: pl }));
}

fn scav_ok(world: &World, ctx: &Ctx, t: V2, min_base: f32, others: &[V2]) -> bool {
    let (x, y) = world.cell_of(t);
    let i = world.idx(x, y);
    if !world.passable(i) || !ctx.allowed(i) || world.occ[i] & (OCC_OBJ | OCC_CLEAR) != 0 {
        return false;
    }
    if (x as i32) < 7 || (y as i32) < 7 || x + 7 > world.w || y + 7 > world.h {
        return false;
    }
    if ctx.min_base_clearance(t) < min_base || others.iter().any(|o| o.dist(t) < 10.0) {
        return false;
    }
    let mut good = 0;
    let mut total = 0;
    for dy in -4..=4 {
        for dx in -4..=4 {
            if dx * dx + dy * dy > 16 {
                continue;
            }
            total += 1;
            let (cx, cy) = (x as i32 + dx, y as i32 + dy);
            if world.in_bounds(cx, cy) && world.passable(world.idx(cx as usize, cy as usize)) {
                good += 1;
            }
        }
    }
    good * 10 >= total * 6
}

fn build_outpost(world: &mut World, ctx: &Ctx, objs: &mut Objects, rng: &mut Rng, c: V2, size: ScavSize) {
    // Every camp gets a generator: without one (and a derrick) the
    // scavengers have no power and can't build anything.
    let (factories, power, defenses, walls, props) = match size {
        ScavSize::Small => (1, 1, 2, 1, 2),
        ScavSize::Medium | ScavSize::Mixed => (1, 1, 4, 2, 3),
        ScavSize::Large => (2, 1, 7, 4, 4),
    };
    let comp = {
        let (x, y) = world.cell_of(c);
        Some(ctx.comp[world.idx(x, y)])
    };
    let near = spiral(4.5, v2(1.0, 0.0));
    // The camp's oil already carries the scavengers' derricks, as on the
    // game's own maps: that is their income. At least one, or they idle.
    for _ in 0..ctx.cfg.scav_oil.max(1) {
        for _ in 0..30 {
            let t = c + V2::from_angle(rng.range(0.0, TAU)) * rng.range(1.0, 3.5);
            if let Some((x, y)) = oil_ok(world, ctx, t, comp) {
                add_oil(world, objs, x, y, None);
                if let Some(o) = objs.oils.last_mut() {
                    o.derrick = Some(-1);
                }
                break;
            }
        }
    }
    for _ in 0..factories {
        place_structure(world, ctx, objs, c, &near, ("A0BaBaFactory", 2, 1, 0), -1, comp, true);
    }
    for _ in 0..power {
        place_structure(world, ctx, objs, c, &near, ("A0BaBaPowerGenerator", 1, 1, 0), -1, comp, false);
    }
    let def_names: &[&str] = match size {
        ScavSize::Small => &["A0BaBaBunker", "A0BaBaGunTower"],
        _ => &["A0BaBaBunker", "A0BaBaGunTower", "A0BaBaRocketPit", "A0BaBaFlameTower", "A0BaBaMortarPit"],
    };
    let small = spiral(2.0, v2(1.0, 0.0));
    for _ in 0..defenses {
        let t = c + V2::from_angle(rng.range(0.0, TAU)) * rng.range(3.0, 5.0);
        let name = *rng.pick(def_names);
        place_structure(world, ctx, objs, t, &small, (name, 1, 1, 0), -1, comp, false);
    }
    for _ in 0..walls {
        let a = rng.range(0.0, TAU);
        let dir = V2::from_angle(a);
        let mid = c + dir * rng.range(4.5, 5.5);
        let along = if dir.x.abs() > dir.y.abs() { v2(0.0, 1.0) } else { v2(1.0, 0.0) };
        let wall_dir = if along.x == 0.0 { 0x4000 } else { 0 };
        for k in -1..=1 {
            let t = mid + along * k as f32;
            let (x, y) = world.cell_of(t);
            if footprint_ok(world, ctx, x as i32, y as i32, 1, 1, 50.0, OCC_OBJ | OCC_CLEAR, comp) {
                world.flatten(x, y, 1, 1);
                mark(world, x, y, 1, 1, OCC_OBJ, 0);
                objs.structs.push(Obj { name: "A0BaBaHorizontalWall".into(), x, y, fw: 1, fh: 1, player: -1, modules: 0, dir: wall_dir });
            }
        }
    }
    let prop_names: [(&str, usize, usize); 5] = [
        ("BarbHUT", 1, 1),
        ("BarbWarehouse1", 2, 1),
        ("BarbWarehouse2", 2, 1),
        ("BarbWarehouse3", 1, 1),
        ("BarbTechRuin", 2, 1),
    ];
    for _ in 0..props {
        let (name, fw, fh) = *rng.pick(&prop_names);
        for _ in 0..12 {
            let t = c + V2::from_angle(rng.range(0.0, TAU)) * rng.range(1.5, 5.0);
            let (x, y) = world.cell_of(t);
            if footprint_ok(world, ctx, x as i32, y as i32, fw, fh, 50.0, OCC_OBJ | OCC_CLEAR, comp)
                && ring_free(world, x as i32, y as i32, fw, fh, OCC_OBJ)
            {
                mark(world, x, y, fw, fh, OCC_OBJ, 0);
                objs.feats.push(Feat { name: name.into(), x, y, fw, fh, kind: FeatKind::ScavProp, dir: 0 });
                break;
            }
        }
    }
    let (cx, cy) = world.cell_of(c);
    for dy in -7i32..=7 {
        for dx in -7i32..=7 {
            let (x, y) = (cx as i32 + dx, cy as i32 + dy);
            if dx * dx + dy * dy <= 49 && world.in_bounds(x, y) {
                let i = world.idx(x as usize, y as usize);
                world.occ[i] |= OCC_NO_DECOR;
            }
        }
    }
    objs.scav_outposts.push(c);
}

fn pick_size(size: ScavSize, rng: &mut Rng) -> ScavSize {
    if size == ScavSize::Mixed {
        *rng.pick(&[ScavSize::Small, ScavSize::Medium, ScavSize::Large])
    } else {
        size
    }
}

pub fn place_objects(cfg: &Config, st: &Starts, terr: &mut TerrainOut) -> Objects {
    let mut objs = Objects::default();
    let world = &mut terr.world;
    let frame = world.frame;
    let sym = &st.sym;
    let merge = 1.5 / frame.scale();
    world.classify();
    let comp = world.components();
    let base_comp: Vec<u32> = terr
        .starts
        .iter()
        .map(|s| {
            let (x, y) = world.cell_of(*s);
            comp[world.idx(x, y)]
        })
        .collect();
    let ctx = Ctx {
        cfg,
        st,
        starts: &terr.starts,
        base_r: &terr.base_r,
        comp,
        base_comp,
        hover: terr.hover_required,
    };
    let n = ctx.starts.len();
    let w = world.w;
    let h = world.h;
    let min_dim = w.min(h) as f32;

    // Keep decoration out of the bases.
    for y in 0..h {
        for x in 0..w {
            let t = v2(x as f32 + 0.5, y as f32 + 0.5);
            if ctx.min_base_clearance(t) < 2.5 {
                let i = world.idx(x, y);
                world.occ[i] |= OCC_NO_DECOR;
            }
        }
    }

    // Hold every start's HQ spot so nothing else (oil, a cramped
    // neighbour's buildings) can take it before that player's base is built.
    let hq_cells: Vec<Vec<usize>> = (0..n)
        .map(|p| {
            let s = ctx.starts[p];
            let (x, y) = ((s.x as usize).saturating_sub(1), (s.y as usize).saturating_sub(1));
            let mut v = Vec::new();
            for cy in y..(y + 2).min(world.h) {
                for cx in x..(x + 2).min(world.w) {
                    let i = world.idx(cx, cy);
                    if world.occ[i] & OCC_OBJ == 0 {
                        world.occ[i] |= OCC_OBJ;
                        v.push(i);
                    }
                }
            }
            v
        })
        .collect();

    // Base oil.
    let mut rng = Rng::stream(cfg.seed, 20);
    let br = ctx.base_r;
    let failed = base_oil_clusters(world, &ctx, &mut objs, &mut rng, usize::from(cfg.base_oil));
    if !failed.is_empty() {
        objs.notes.push("Some bases were too cramped to group their oil; it's spread out instead.".into());
    }
    // Orbits with no room for a tidy group get loose oil instead.
    let short = oils_near_players(
        world, &ctx, &mut objs, &mut rng, usize::from(cfg.base_oil),
        |p| (br[p] * 0.45).max(2.5), |p| br[p] - 1.2, true, &failed,
    );
    if short > 0 {
        objs.notes.push(format!("{short} base oil(s) didn't fit; try a bigger base size."));
    }

    // Bases, derricks, defences and trucks.
    let mut rng = Rng::stream(cfg.seed, 21);
    for p in 0..n {
        for &i in &hq_cells[p] {
            world.occ[i] &= !OCC_OBJ;
        }
        build_base(world, &ctx, &mut objs, &mut rng, p);
    }

    // Expansion oil near each player.
    let mut rng = Rng::stream(cfg.seed, 22);
    let reach = 12.0 + 0.04 * min_dim;
    let short = oils_near_players(
        world, &ctx, &mut objs, &mut rng, usize::from(cfg.expansion_oil),
        |p| br[p] + 3.0, |p| br[p] + reach, false, &ctx.st.reps,
    );
    if short > 0 {
        objs.notes.push(format!("{short} expansion oil(s) didn't fit."));
    }

    // Contested oil in the middle and scattered oil everywhere.
    let mut rng = Rng::stream(cfg.seed, 23);
    for (count, radius, clearance) in [
        (cfg.contested_oil, 0.38f32, 6.0f32),
        (cfg.scattered_oil, 2.0, 5.0),
    ] {
        scatter(
            sym,
            &mut rng,
            usize::from(count),
            merge,
            true,
            |r| {
                let p = if radius > 1.0 {
                    v2(r.range(-0.92, 0.92), r.range(-0.92, 0.92))
                } else {
                    V2::from_angle(r.range(0.0, TAU)) * (radius * r.f32().sqrt())
                };
                Some((p, ()))
            },
            |orbit, ()| {
                let mut cells = Vec::new();
                for q in orbit {
                    let t = frame.to_tile(*q);
                    if ctx.min_base_clearance(t) < clearance {
                        return false;
                    }
                    match oil_ok(world, &ctx, t, None) {
                        Some(c) if !cells.contains(&c) => cells.push(c),
                        _ => return false,
                    }
                }
                for (x, y) in cells {
                    add_oil(world, &mut objs, x, y, None);
                }
                true
            },
        );
    }

    // Scavenger outposts.
    let mut rng = Rng::stream(cfg.seed, 24);
    let island_map = matches!(cfg.landmass, crate::config::Landmass::PlayerIslands | crate::config::Landmass::Archipelago);
    let scav_min = if island_map { 6.0 } else { (0.12 * min_dim).max(8.0) };
    let open_oil: Vec<V2> = objs
        .oils
        .iter()
        .filter(|o| o.base_of.is_none())
        .map(|o| frame.to_norm(v2(o.x as f32 + 0.5, o.y as f32 + 0.5)))
        .collect();
    let starts_n: Vec<V2> = st.pos.clone();
    let mut orbit_seed = 0u64;
    let target = usize::from(cfg.scav_outposts);
    let placed = scatter_upto(
        sym,
        &mut rng,
        target,
        merge,
        |r| {
            let p = match cfg.scav_placement {
                ScavPlacement::Anywhere => v2(r.range(-0.9, 0.9), r.range(-0.9, 0.9)),
                ScavPlacement::Centre => V2::from_angle(r.range(0.0, TAU)) * (0.45 * r.f32().sqrt()),
                ScavPlacement::Edges => {
                    let a = r.range(0.0, TAU);
                    let d = V2::from_angle(a);
                    d * (r.range(0.7, 0.9) / d.x.abs().max(d.y.abs()))
                }
                ScavPlacement::Between => {
                    if starts_n.len() < 2 {
                        v2(0.0, 0.0)
                    } else {
                        let i = r.below(starts_n.len());
                        let j = (0..starts_n.len())
                            .filter(|&j| j != i)
                            .min_by(|&a, &b| starts_n[i].dist(starts_n[a]).total_cmp(&starts_n[i].dist(starts_n[b])))
                            .unwrap_or(0);
                        (starts_n[i] + starts_n[j]) * 0.5 + v2(r.range(-0.08, 0.08), r.range(-0.08, 0.08))
                    }
                }
                ScavPlacement::GuardOil => {
                    if open_oil.is_empty() {
                        v2(r.range(-0.9, 0.9), r.range(-0.9, 0.9))
                    } else {
                        *r.pick(&open_oil) + v2(r.range(-0.03, 0.03), r.range(-0.03, 0.03))
                    }
                }
            };
            Some((p, ()))
        },
        |orbit, ()| {
            let pts: Vec<V2> = orbit.iter().map(|q| frame.to_tile(*q)).collect();
            let mut taken = objs.scav_outposts.clone();
            for t in &pts {
                if !scav_ok(world, &ctx, *t, scav_min, &taken) {
                    return false;
                }
                taken.push(*t);
            }
            orbit_seed += 1;
            let mut size_rng = Rng::stream(cfg.seed ^ 0x5CA5, orbit_seed);
            let size = pick_size(cfg.scav_size, &mut size_rng);
            for t in pts {
                let mut r2 = Rng::stream(cfg.seed ^ 0xB0B, orbit_seed);
                build_outpost(world, &ctx, &mut objs, &mut r2, t, size);
            }
            true
        },
    );
    if placed < target {
        objs.notes.push(format!(
            "{placed} of {target} scavenger camps placed: the symmetry copies camps in matching sets, \
             and there wasn't room or a fair way to fit more."
        ));
    }
    let regular_camps = objs.scav_outposts.len();

    // Asymmetric extras.
    if let Some(f) = st.favoured {
        let mut rng = Rng::stream(cfg.seed, 25);
        let mut added = 0;
        // Bonus oil extends the favoured player's oil group where it can.
        while added < usize::from(cfg.fav_oil_bonus) {
            let group: Vec<(i32, i32)> = objs
                .oils
                .iter()
                .filter(|o| o.base_of == Some(f))
                .map(|o| (o.x as i32, o.y as i32))
                .collect();
            if group.is_empty() {
                break;
            }
            let n_g = group.len() as f32;
            let (mx, my) = group.iter().fold((0.0, 0.0), |a, g| (a.0 + g.0 as f32 / n_g, a.1 + g.1 as f32 / n_g));
            let mut cands: Vec<(i32, i32)> = Vec::new();
            for &(gx, gy) in &group {
                for (dx, dy) in [(2, 0), (-2, 0), (0, 2), (0, -2), (2, 2), (2, -2), (-2, 2), (-2, -2)] {
                    let c = (gx + dx, gy + dy);
                    if !group.contains(&c) && !cands.contains(&c) {
                        cands.push(c);
                    }
                }
            }
            let key = |c: &(i32, i32)| {
                let (dx, dy) = (c.0 as f32 - mx, c.1 as f32 - my);
                dx * dx + dy * dy
            };
            cands.sort_by(|a, b| key(a).total_cmp(&key(b)));
            let spot = cands.into_iter().find(|&(x, y)| {
                world.in_bounds(x, y)
                    && oil_ok(world, &ctx, v2(x as f32 + 0.5, y as f32 + 0.5), Some(ctx.base_comp[f])).is_some()
            });
            let Some((x, y)) = spot else { break };
            add_oil(world, &mut objs, x as usize, y as usize, Some(f));
            added += 1;
        }
        for _ in 0..400 {
            if added >= usize::from(cfg.fav_oil_bonus) {
                break;
            }
            let t = ctx.starts[f] + V2::from_angle(rng.range(0.0, TAU)) * rng.range(br[f] * 0.5, br[f] + 6.0);
            if let Some((x, y)) = oil_ok(world, &ctx, t, Some(ctx.base_comp[f])) {
                add_oil(world, &mut objs, x, y, Some(f));
                added += 1;
            }
        }
        let penalty = usize::from(cfg.others_oil_penalty);
        for p in (0..n).filter(|&p| p != f) {
            let mine: Vec<usize> = (0..objs.oils.len()).filter(|&i| objs.oils[i].base_of == Some(p)).collect();
            let remove = penalty.min(mine.len().saturating_sub(1));
            for &i in mine.iter().rev().take(remove) {
                let o = &objs.oils[i];
                let idx = world.idx(o.x, o.y);
                world.occ[idx] &= !OCC_OBJ;
            }
            let drop: Vec<usize> = mine.iter().rev().take(remove).copied().collect();
            let mut k = 0;
            objs.oils.retain(|_| {
                let keep = !drop.contains(&k);
                k += 1;
                keep
            });
        }
        if cfg.scav_pressure > 0 {
            let per = (f32::from(cfg.scav_pressure) / 3.5).ceil() as usize;
            let size = match cfg.scav_pressure {
                7.. => ScavSize::Large,
                4..=6 => ScavSize::Medium,
                _ => ScavSize::Small,
            };
            for p in (0..n).filter(|&p| p != f) {
                let mut made = 0;
                for _ in 0..200 {
                    if made >= per {
                        break;
                    }
                    let t = ctx.starts[p] + V2::from_angle(rng.range(0.0, TAU)) * rng.range(br[p] + 7.0, br[p] + 15.0);
                    let far_from_fav = ctx.starts[f].dist(t) > br[f] + 12.0;
                    if far_from_fav && scav_ok(world, &ctx, t, 5.0, &objs.scav_outposts) {
                        build_outpost(world, &ctx, &mut objs, &mut rng, t, size);
                        made += 1;
                    }
                }
            }
        }
    }

    objs.harass_camps = objs.scav_outposts.len() - regular_camps;

    // City buildings fill the blocks between the streets.
    objs.city_buildings = place_city_buildings(world, &ctx, &mut objs, &terr.cities);

    // Oil drums.
    let mut rng = Rng::stream(cfg.seed, 26);
    scatter(
        sym,
        &mut rng,
        usize::from(cfg.oil_drums),
        merge,
        true,
        |r| Some((v2(r.range(-0.92, 0.92), r.range(-0.92, 0.92)), ())),
        |orbit, ()| {
            let mut cells = Vec::new();
            for q in orbit {
                let t = frame.to_tile(*q);
                let (x, y) = world.cell_of(t);
                if ctx.min_base_clearance(t) < 1.0
                    || !footprint_ok(world, &ctx, x as i32, y as i32, 1, 1, CLIFF, OCC_OBJ | OCC_CLEAR, None)
                    || cells.contains(&(x, y))
                {
                    return false;
                }
                cells.push((x, y));
            }
            for (x, y) in cells {
                mark(world, x, y, 1, 1, OCC_OBJ, 0);
                objs.feats.push(Feat { name: "OilDrum".into(), x, y, fw: 1, fh: 1, kind: FeatKind::Drum, dir: 0 });
            }
            true
        },
    );

    place_decor(world, cfg, &mut objs);
    objs
}

fn decor_ok(world: &World, x: usize, y: usize, fw: usize, fh: usize) -> bool {
    let (xi, yi) = (x as i32, y as i32);
    if xi < 3 || yi < 3 || x + fw + 3 > world.w || y + fh + 3 > world.h {
        return false;
    }
    for cy in yi - 1..=yi + fh as i32 {
        for cx in xi - 1..=xi + fw as i32 {
            let i = world.idx(cx as usize, cy as usize);
            let inside = cx >= xi && cy >= yi && cx < xi + fw as i32 && cy < yi + fh as i32;
            if !world.passable(i) || world.occ[i] & OCC_OBJ != 0 || world.road[i] || world.pad[i] {
                return false;
            }
            if inside && world.occ[i] != 0 {
                return false;
            }
        }
    }
    true
}

/// Fill each city's blocks: big buildings downtown, smaller ones and gaps
/// further out, some of them ruined. Copies of a city draw the same random
/// numbers cell by cell, so they come out alike.
fn place_city_buildings(world: &mut World, ctx: &Ctx, objs: &mut Objects, cities: &[crate::mapgen::terrain::City]) -> usize {
    let cfg = ctx.cfg;
    let cb = &palette(cfg.tileset).city_buildings;
    let density = f32::from(cfg.city_density) / 10.0;
    let ruin = f32::from(cfg.city_ruin) / 10.0;
    let mut count = 0;
    for city in cities {
        let mut rng = Rng::stream(city.seed, 77);
        {
            for (u, v) in city.canon_cells() {
                let (roll, roll_ruin, roll_size, pick, spin) = (rng.f32(), rng.f32(), rng.f32(), rng.next_u64(), rng.below(4));
                let (x, y) = city.to_map(u, v);
                if !world.in_bounds(x, y) {
                    continue;
                }
                let i = world.idx(x as usize, y as usize);
                if !world.city[i] || world.road[i] || world.occ[i] & (OCC_OBJ | OCC_CLEAR) != 0 {
                    continue;
                }
                let t = v2(x as f32 + 0.5, y as f32 + 0.5);
                if city.in_plaza(t, 1.0) || ctx.min_base_clearance(t) < 1.5 {
                    continue;
                }
                let zone = city.reach(t).min(1.0);
                if roll >= density * mix(1.0, 0.45, zone) {
                    continue;
                }
                let ruined = roll_ruin < ruin * mix(0.7, 1.3, zone);
                // Downtown prefers the tall blocks, the edge of town small huts.
                let sizes: &[u8] = if zone < 0.45 && roll_size < 0.6 {
                    &[3, 2, 1]
                } else if zone < 0.8 && roll_size < 0.55 {
                    &[2, 1]
                } else {
                    &[1]
                };
                for &sz in sizes {
                    let list = match (sz, ruined) {
                        (3, false) => cb.big,
                        (3, true) => cb.ruin_big,
                        (2, false) => cb.medium,
                        (2, true) => cb.ruin_medium,
                        (_, false) => cb.small,
                        (_, true) => cb.ruin_small,
                    };
                    if list.is_empty() {
                        continue;
                    }
                    let (name, fw, fh) = list[(pick as usize) % list.len()];
                    let (fw, fh) = (fw as usize, fh as usize);
                    let fits = (0..fh).all(|ky| {
                        (0..fw).all(|kx| {
                            let (px, py) = (x + kx as i32, y + ky as i32);
                            if px < EDGE || py < EDGE || px >= world.w as i32 - EDGE || py >= world.h as i32 - EDGE {
                                return false;
                            }
                            let j = world.idx(px as usize, py as usize);
                            let tj = v2(px as f32 + 0.5, py as f32 + 0.5);
                            world.city[j]
                                && !world.road[j]
                                && world.passable(j)
                                && world.occ[j] & (OCC_OBJ | OCC_CLEAR) == 0
                                && world.slope(px as usize, py as usize) <= 60.0
                                && ctx.min_base_clearance(tj) >= 1.5
                                && !city.in_plaza(tj, 1.0)
                        })
                    });
                    if fits {
                        let (ux, uy) = (x as usize, y as usize);
                        mark(world, ux, uy, fw, fh, OCC_OBJ, 0);
                        let dir = if fw == fh { spin as u16 * 0x4000 } else { (spin as u16 % 2) * 0x8000 };
                        objs.feats.push(Feat { name: name.into(), x: ux, y: uy, fw, fh, kind: FeatKind::Building, dir });
                        count += 1;
                        break;
                    }
                }
            }
        }
    }
    count
}

fn place_decor(world: &mut World, cfg: &Config, objs: &mut Objects) {
    let pal = palette(cfg.tileset);
    let mut rng = Rng::stream(cfg.seed, 30);
    let cluster = Perlin::new(cfg.seed ^ 0x7777);
    let city = Perlin::new(cfg.seed ^ 0x8888);
    let (w, h) = (world.w, world.h);

    let mut land_h: Vec<f32> = (0..w * h).filter(|&i| !world.water[i]).map(|i| world.cell_height(i % w, i / w)).collect();
    land_h.sort_by(f32::total_cmp);
    let high = land_h.get(land_h.len() * 7 / 10).copied().unwrap_or(f32::MAX);

    let tree_d = f32::from(cfg.trees) / 10.0;
    let boulder_d = f32::from(cfg.boulders) / 10.0;
    let ruin_d = f32::from(cfg.ruins) / 10.0;
    let ruin_rate = if cfg.tileset == crate::config::Tileset::Urban { 0.06 } else { 0.025 };

    for y in 3..h - 3 {
        for x in 3..w - 3 {
            let i = world.idx(x, y);
            if !world.passable(i) || world.occ[i] != 0 {
                continue;
            }
            let (fx, fy) = (x as f32, y as f32);
            let dir = (rng.below(4) as u16) * 0x4000;

            if tree_d > 0.0 {
                let c = cluster.fbm(fx / 9.0, fy / 9.0, 3, 0.5);
                let p = tree_d * 0.55 * smoothstep(0.0, 0.5, c + (tree_d - 0.5) * 0.6);
                if rng.chance(p) && decor_ok(world, x, y, 1, 1) {
                    let name = if cfg.tileset == crate::config::Tileset::Rockies {
                        if world.cell_height(x, y) > high { *rng.pick(&pal.trees[..3]) } else { *rng.pick(&pal.trees[3..]) }
                    } else {
                        *rng.pick(pal.trees)
                    };
                    mark(world, x, y, 1, 1, OCC_OBJ, 0);
                    objs.feats.push(Feat { name: name.into(), x, y, fw: 1, fh: 1, kind: FeatKind::Tree, dir });
                    continue;
                }
            }
            if boulder_d > 0.0 {
                let near_cliff = world.neighbours4(i).any(|j| world.cliff[j]);
                let p = boulder_d * if near_cliff { 0.22 } else { 0.008 };
                if rng.chance(p) && decor_ok(world, x, y, 1, 1) {
                    mark(world, x, y, 1, 1, OCC_OBJ, 0);
                    objs.feats.push(Feat { name: (*rng.pick(pal.boulders)).into(), x, y, fw: 1, fh: 1, kind: FeatKind::Boulder, dir });
                    continue;
                }
            }
            if ruin_d > 0.0 {
                let c = city.fbm(fx / 14.0, fy / 14.0, 2, 0.5);
                let p = ruin_d * ruin_rate * (0.3 + 1.4 * smoothstep(0.0, 0.6, c));
                if rng.chance(p) {
                    let (name, fw, fh) = *rng.pick(pal.ruins);
                    let (fw, fh) = (fw as usize, fh as usize);
                    if decor_ok(world, x, y, fw, fh) {
                        mark(world, x, y, fw, fh, OCC_OBJ, 0);
                        let dir = if fw == fh { dir } else { 0 };
                        objs.feats.push(Feat { name: name.into(), x, y, fw, fh, kind: FeatKind::Ruin, dir });
                    }
                }
            }
        }
    }
}
