//! Choose a biome and a tile texture for every cell.

use crate::config::{Config, Shores, Tileset};
use crate::mapgen::world::World;
use crate::noise::{Perlin, mix};
use crate::rng::Rng;
use crate::tileset::{Biome, Palette, palette};

fn quantile(sorted: &[f32], q: f32) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    let i = ((sorted.len() - 1) as f32 * q.clamp(0.0, 1.0)) as usize;
    sorted[i]
}

/// Pick a road tile from the road cells next to this one: a dead end, a
/// straight, a bend, a T-junction or a crossroads, turned to fit.
fn road_tile(world: &World, pal: &Palette, x: usize, y: usize, rng: &mut Rng) -> u16 {
    let kit = &pal.roads;
    let road = |dx: i32, dy: i32| {
        let (nx, ny) = (x as i32 + dx, y as i32 + dy);
        world.in_bounds(nx, ny) && world.road[world.idx(nx as usize, ny as usize)]
    };
    // Arms clockwise from the top; a quarter turn moves each one along.
    let arms = [road(0, -1), road(1, 0), road(0, 1), road(-1, 0)];
    let count = arms.iter().filter(|&&a| a).count();
    let has = |k: usize| arms[k % 4];
    // The rotation that carries arm `from` (as drawn) onto arm `to`.
    let turn = |from: usize, to: usize| ((to + 4 - from) % 4) as u16;
    let (id, rot) = match count {
        0 => (*rng.pick(kit.straight), rng.below(2) as u16 * 2),
        // Drawn coming in from the left (arm 3).
        1 => (*rng.pick(kit.end), turn(3, (0..4).find(|&k| has(k)).unwrap_or(3))),
        2 if has(1) && has(3) => (*rng.pick(kit.straight), rng.below(2) as u16 * 2),
        2 if has(0) && has(2) => (*rng.pick(kit.straight), 1 + rng.below(2) as u16 * 2),
        2 => {
            // A bend: `k` is the arm followed (clockwise) by the other one.
            let k = (0..4).find(|&k| has(k) && has(k + 1)).unwrap_or(0);
            match kit.bend {
                // Drawn joining the right and the bottom (arms 1 and 2).
                Some(b) => (b, turn(1, k)),
                // A T closed on one of the two open sides.
                None => (kit.tee, turn(0, k + 2 + rng.below(2))),
            }
        }
        // Drawn closed at the top (arm 0).
        3 => (kit.tee, turn(0, (0..4).find(|&k| !has(k)).unwrap_or(0))),
        _ => (kit.cross.unwrap_or(kit.tee), rng.below(4) as u16),
    };
    (id & 0x01ff) | (rot << 12)
}

pub fn texture(world: &mut World, cfg: &Config) {
    let (w, h) = (world.w, world.h);
    let pal = palette(cfg.tileset);
    let mut rng = Rng::stream(cfg.seed, 40);
    let jitter = Perlin::new(cfg.seed ^ 0x9999);
    let patch = Perlin::new(cfg.seed ^ 0xAAAA);
    let pick = Perlin::new(cfg.seed ^ 0xBBBB);

    world.classify();
    let mut land: Vec<f32> = (0..w * h)
        .filter(|&i| !world.water[i] && !world.cliff[i])
        .map(|i| world.cell_height(i % w, i / w))
        .collect();
    land.sort_by(f32::total_cmp);
    let q_low = quantile(&land, 0.35);
    let q_mid = quantile(&land, 0.70);
    let q_peak = quantile(&land, mix(0.995, 0.72, f32::from(cfg.snow) / 10.0));
    let range = (quantile(&land, 0.98) - quantile(&land, 0.02)).max(30.0);
    let dist_water = world.distance_to(|i| world.water[i]);

    for y in 0..h {
        for x in 0..w {
            let i = world.idx(x, y);
            let ch = world.cell_height(x, y);
            let (fx, fy) = (x as f32, y as f32);
            let biome = if world.water[i] {
                Biome::Water
            } else if world.cliff[i] {
                if cfg.tileset == Tileset::Rockies && ch > q_peak - range * 0.05 {
                    Biome::HighCliff
                } else {
                    Biome::Cliff
                }
            } else if world.road[i] {
                Biome::Road
            } else if world.pad[i] {
                Biome::Pad
            } else if world.city[i] {
                Biome::City
            } else if cfg.shores != Shores::Cliffs && dist_water[i] <= 1.5 {
                Biome::Beach
            } else {
                let hj = ch + jitter.fbm(fx / 7.0, fy / 7.0, 2, 0.5) * range * 0.08;
                let b = if hj < q_low {
                    Biome::Low
                } else if hj < q_mid {
                    Biome::Mid
                } else if hj < q_peak {
                    Biome::High
                } else {
                    Biome::Peak
                };
                let pv = patch.fbm(fx / 11.0, fy / 11.0, 2, 0.5);
                if matches!(b, Biome::Low | Biome::Mid) && pv > 0.55 {
                    Biome::Patch
                } else {
                    b
                }
            };
            world.biome[i] = biome;
            if biome == Biome::Road {
                world.texture[i] = road_tile(world, pal, x, y, &mut rng);
                continue;
            }
            let tiles = pal.tiles(biome);
            let v = (pick.get(fx / 3.7, fy / 3.7) * 0.5 + 0.5).clamp(0.0, 0.999);
            let id = tiles[((v * tiles.len() as f32) as usize).min(tiles.len() - 1)];
            let rot = rng.below(4) as u16;
            let xflip = u16::from(rng.chance(0.5));
            let yflip = u16::from(rng.chance(0.5));
            world.texture[i] = (id & 0x01ff) | (rot << 12) | (xflip << 15) | (yflip << 14);
        }
    }
}
