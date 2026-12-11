//! The map generation pipeline.

pub mod city;
pub mod layout;
pub mod objects;
pub mod scatter;
pub mod terrain;
pub mod texture;
pub mod world;

#[cfg(test)]
mod tests;

use std::time::Instant;

use wz_maplib::constants::TILE_UNITS;
use wz_maplib::map_data::MapTile;
use wz_maplib::terrain_types::{TerrainType, TerrainTypeData};
use wz_maplib::validate::{Severity, ValidationConfig, validate_map};
use wz_maplib::{Droid, Feature, Structure, WorldPos, WzMap};

use crate::config::Config;
use crate::geom::V2;
use crate::rng::Rng;
use crate::tileset::{Biome, terrain_types};
use objects::{FeatKind, Objects};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkerKind {
    Start,
    Oil,
    Derrick,
    BaseStructure,
    ScavStructure,
    Truck,
    Tree,
    Boulder,
    Ruin,
    Drum,
    Building,
}

#[derive(Debug, Clone)]
pub struct Marker {
    /// Tile-space centre.
    pub x: f32,
    pub y: f32,
    pub kind: MarkerKind,
    pub player: Option<usize>,
}

#[derive(Debug, Clone, Default)]
pub struct Stats {
    pub symmetry: String,
    /// Oil nearest to each player (by straight-line distance).
    pub oil_by_player: Vec<usize>,
    pub base_oil_by_player: Vec<usize>,
    pub total_oil: usize,
    pub derricks: usize,
    pub scav_outposts: usize,
    /// Of those, camps added by "scavs harass others".
    pub harass_camps: usize,
    pub scav_structures: usize,
    pub cities: usize,
    pub city_buildings: usize,
    pub features: usize,
    pub trucks: usize,
    pub water_pct: f32,
    pub cliff_pct: f32,
    pub connected: bool,
    pub hover_required: bool,
    pub ramps_carved: usize,
    pub favoured: Option<usize>,
    pub problems: usize,
    pub warnings: usize,
    pub issues: Vec<String>,
    pub notes: Vec<String>,
    pub millis: u128,
}

#[derive(Debug, Clone)]
pub struct Generated {
    pub cfg: Config,
    pub w: usize,
    pub h: usize,
    pub height: Vec<f32>,
    pub biome: Vec<Biome>,
    pub markers: Vec<Marker>,
    pub map: WzMap,
    pub stats: Stats,
}

pub fn generate(cfg: &Config) -> Generated {
    let t0 = Instant::now();
    let mut cfg = cfg.clone();
    cfg.sanitize();
    let frame = crate::geom::Frame::new(cfg.width, cfg.height);
    let mut rng = Rng::stream(cfg.seed, 1);
    let starts = layout::make_starts(&cfg, &frame, &mut rng);
    let mut terr = terrain::build_terrain(&cfg, &starts);
    let objs = objects::place_objects(&cfg, &starts, &mut terr);
    texture::texture(&mut terr.world, &cfg);

    let map = build_map(&cfg, &terr, &objs);
    let markers = markers(&terr, &objs);

    let world = &terr.world;
    let cells = (world.w * world.h) as f32;
    let n = terr.starts.len();
    let mut oil_by_player = vec![0; n];
    let mut base_oil_by_player = vec![0; n];
    for o in &objs.oils {
        let t = V2 { x: o.x as f32 + 0.5, y: o.y as f32 + 0.5 };
        let p = (0..n)
            .min_by(|&a, &b| terr.starts[a].dist(t).total_cmp(&terr.starts[b].dist(t)))
            .unwrap_or(0);
        oil_by_player[p] += 1;
        if let Some(b) = o.base_of {
            base_oil_by_player[b] += 1;
        }
    }

    let validation = validate_map(&map, None, &ValidationConfig::default());
    let mut issues: Vec<String> = validation
        .issues
        .iter()
        .filter(|i| i.severity == Severity::Problem)
        .map(|i| i.message.clone())
        .collect();
    issues.truncate(5);

    let mut notes = starts.notes.clone();
    notes.extend(terr.notes.iter().cloned());
    notes.extend(objs.notes.iter().cloned());

    let stats = Stats {
        symmetry: starts.sym.kind.label(),
        oil_by_player,
        base_oil_by_player,
        total_oil: objs.oils.len(),
        derricks: objs.oils.iter().filter(|o| o.derrick.is_some_and(|p| p >= 0)).count(),
        scav_outposts: objs.scav_outposts.len(),
        harass_camps: objs.harass_camps,
        scav_structures: objs.structs.iter().filter(|s| s.player < 0).count(),
        cities: terr.cities.len(),
        city_buildings: objs.city_buildings,
        features: map.features.len(),
        trucks: objs.trucks.len(),
        water_pct: world.water.iter().filter(|w| **w).count() as f32 / cells * 100.0,
        cliff_pct: world.cliff.iter().filter(|c| **c).count() as f32 / cells * 100.0,
        connected: terr.connected,
        hover_required: terr.hover_required,
        ramps_carved: terr.ramps_carved,
        favoured: starts.favoured,
        problems: validation.problem_count(),
        warnings: validation.warning_count(),
        issues,
        notes,
        millis: t0.elapsed().as_millis(),
    };

    Generated {
        w: world.w,
        h: world.h,
        height: world.height.clone(),
        biome: world.biome.clone(),
        markers,
        map,
        stats,
        cfg,
    }
}

fn world_pos(x: usize, y: usize, fw: usize, fh: usize) -> WorldPos {
    WorldPos {
        x: x as u32 * TILE_UNITS + fw as u32 * TILE_UNITS / 2,
        y: y as u32 * TILE_UNITS + fh as u32 * TILE_UNITS / 2,
    }
}

fn build_map(cfg: &Config, terr: &terrain::TerrainOut, objs: &Objects) -> WzMap {
    let world = &terr.world;
    let mut map = WzMap::new(&cfg.clean_name(), cfg.width, cfg.height);
    map.players = cfg.players;
    map.tileset = cfg.tileset.wz_name().to_string();
    map.author = Some(cfg.author.clone()).filter(|a| !a.trim().is_empty());
    map.created_date = Some(today());
    for (i, tile) in map.map_data.tiles.iter_mut().enumerate() {
        *tile = MapTile {
            height: world.height[i].round().clamp(0.0, 510.0) as u16,
            texture: world.texture[i],
        };
    }
    map.terrain_types = Some(TerrainTypeData {
        terrain_types: terrain_types(cfg.tileset).iter().map(|&t| TerrainType::from(t)).collect(),
    });

    for o in &objs.oils {
        let pos = world_pos(o.x, o.y, 1, 1);
        map.features.push(Feature { name: "OilResource".into(), position: pos, direction: 0, id: None, player: None });
        if let Some(p) = o.derrick {
            map.structures.push(Structure {
                name: "A0ResourceExtractor".into(),
                position: pos,
                direction: 0,
                player: p,
                modules: 0,
                id: None,
            });
        }
    }
    for s in &objs.structs {
        map.structures.push(Structure {
            name: s.name.clone(),
            position: world_pos(s.x, s.y, s.fw, s.fh),
            direction: s.dir,
            player: s.player,
            modules: s.modules,
            id: None,
        });
    }
    for f in &objs.feats {
        map.features.push(Feature {
            name: f.name.clone(),
            position: world_pos(f.x, f.y, f.fw, f.fh),
            direction: f.dir,
            id: None,
            player: None,
        });
    }
    for t in &objs.trucks {
        map.droids.push(Droid {
            name: "ConstructorDroid".into(),
            position: world_pos(t.x, t.y, 1, 1),
            direction: 0,
            player: t.player,
            id: None,
        });
    }
    map
}

fn markers(terr: &terrain::TerrainOut, objs: &Objects) -> Vec<Marker> {
    let mut m = Vec::new();
    let c = |x: usize, y: usize, fw: usize, fh: usize| (x as f32 + fw as f32 / 2.0, y as f32 + fh as f32 / 2.0);
    for f in &objs.feats {
        let kind = match f.kind {
            FeatKind::Tree => MarkerKind::Tree,
            FeatKind::Boulder => MarkerKind::Boulder,
            FeatKind::Ruin | FeatKind::ScavProp => MarkerKind::Ruin,
            FeatKind::Building => MarkerKind::Building,
            FeatKind::Drum => MarkerKind::Drum,
        };
        let (x, y) = c(f.x, f.y, f.fw, f.fh);
        m.push(Marker { x, y, kind, player: None });
    }
    for s in &objs.structs {
        let (x, y) = c(s.x, s.y, s.fw, s.fh);
        let (kind, player) = if s.player < 0 {
            (MarkerKind::ScavStructure, None)
        } else {
            (MarkerKind::BaseStructure, Some(s.player as usize))
        };
        m.push(Marker { x, y, kind, player });
    }
    for t in &objs.trucks {
        m.push(Marker { x: t.x as f32 + 0.5, y: t.y as f32 + 0.5, kind: MarkerKind::Truck, player: Some(t.player as usize) });
    }
    for o in &objs.oils {
        let (kind, player) = match o.derrick {
            Some(p) if p >= 0 => (MarkerKind::Derrick, Some(p as usize)),
            Some(_) => (MarkerKind::ScavStructure, None),
            None => (MarkerKind::Oil, None),
        };
        m.push(Marker { x: o.x as f32 + 0.5, y: o.y as f32 + 0.5, kind, player });
    }
    for (i, s) in terr.starts.iter().enumerate() {
        m.push(Marker { x: s.x, y: s.y, kind: MarkerKind::Start, player: Some(i) });
    }
    m
}

/// Today's date as YYYY-MM-DD (UTC), without pulling in a date crate.
fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let days = (secs / 86_400) as i64;
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

