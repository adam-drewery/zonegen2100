//! Choose a biome and a tile texture for every cell.

use crate::config::{Config, Shores, Tileset};
use crate::mapgen::world::World;
use crate::noise::{Perlin, mix};
use crate::rng::Rng;
use crate::tileset::{Biome, palette};

fn quantile(sorted: &[f32], q: f32) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    let i = ((sorted.len() - 1) as f32 * q.clamp(0.0, 1.0)) as usize;
    sorted[i]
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
            } else if world.pad[i] || world.road[i] {
                Biome::Pad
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
