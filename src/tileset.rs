//! Per-tileset texture data.
//!
//! The terrain type tables are copied from Warzone 2100's
//! `data/base/tileset/tileTypes.json`. The palettes list tiles whose four
//! corners all share one ground type (from `<tileset>ground.txt`), so the
//! game's ground blending produces clean transitions between them.

use crate::config::Tileset;

pub const ARIZONA_TYPES: [u16; 96] = [
    1, 0, 2, 2, 0, 2, 2, 2, 2, 1, 1, 1, 0, 7, 7, 7, 7, 7, 8, 6, 4, 4, 6, 3, 3, 3, 2, 4, 1, 4, 7, 7, 7,
    7, 4, 4, 2, 2, 2, 2, 1, 4, 0, 4, 4, 8, 8, 2, 4, 4, 4, 4, 4, 4, 4, 9, 9, 6, 9, 6, 4, 4, 9, 9, 9, 9,
    9, 9, 9, 9, 9, 8, 4, 4, 4, 8, 5, 6, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 0, 0, 0, 0, 0, 0, 0,
];

pub const URBAN_TYPES: [u16; 96] = [
    2, 2, 2, 2, 1, 2, 2, 1, 1, 1, 1, 1, 1, 7, 7, 7, 7, 7, 1, 8, 4, 4, 0, 7, 7, 7, 7, 4, 4, 2, 4, 0, 2,
    0, 0, 2, 4, 4, 0, 4, 6, 2, 6, 6, 6, 6, 6, 6, 4, 6, 3, 4, 4, 2, 2, 9, 9, 9, 2, 4, 2, 4, 9, 9, 9, 9,
    9, 8, 8, 8, 8, 4, 2, 0, 4, 4, 2, 2, 2, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 0, 0, 0, 0, 0, 0, 0,
];

pub const ROCKIES_TYPES: [u16; 96] = [
    0, 0, 2, 2, 2, 2, 2, 2, 1, 8, 11, 2, 11, 6, 7, 7, 7, 7, 8, 6, 1, 2, 6, 11, 11, 0, 11, 1, 1, 8, 8, 7,
    7, 7, 0, 0, 1, 6, 0, 4, 5, 11, 8, 5, 8, 8, 8, 11, 11, 1, 1, 1, 1, 1, 8, 9, 9, 5, 2, 6, 6, 8, 9, 8,
    10, 10, 11, 11, 8, 8, 10, 8, 1, 10, 0, 10, 8, 8, 8, 6, 2, 2, 2, 2, 2, 2, 2, 2, 2, 0, 0, 0, 0, 0, 0,
    0,
];

/// Which palette a ground cell draws from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Biome {
    Water,
    Cliff,
    HighCliff,
    Beach,
    Low,
    Mid,
    High,
    Peak,
    Patch,
    Pad,
    /// Road surface; the actual tile depends on the neighbouring road cells.
    Road,
    /// Paved city ground between buildings.
    City,
}

#[derive(Debug)]
pub struct Palette {
    pub water: u16,
    pub cliff: &'static [u16],
    pub high_cliff: &'static [u16],
    pub beach: &'static [u16],
    pub low: &'static [u16],
    pub mid: &'static [u16],
    pub high: &'static [u16],
    pub peak: &'static [u16],
    pub patch: &'static [u16],
    pub pad: &'static [u16],
    pub trees: &'static [&'static str],
    pub boulders: &'static [&'static str],
    /// (feature name, width, breadth)
    pub ruins: &'static [(&'static str, u32, u32)],
    pub roads: RoadKit,
    pub city: &'static [u16],
    pub city_buildings: CityBuildings,
}

type Feats = &'static [(&'static str, u32, u32)];

/// The road pieces of a tileset, as drawn at rotation 0. A quarter turn
/// (rotation 1) turns a tile clockwise.
#[derive(Debug)]
pub struct RoadKit {
    /// Straight, running left-right.
    pub straight: &'static [u16],
    /// Dead end: the road comes in from the left and stops.
    pub end: &'static [u16],
    /// T-junction: left-right with a branch going down; closed at the top.
    pub tee: u16,
    /// Bend joining the right and the bottom, if the tileset has one.
    /// Without one, bends are drawn as a T with a short spur.
    pub bend: Option<u16>,
    /// Crossroads, if the tileset has one. Without one, city streets are
    /// staggered so they meet in T-junctions.
    pub cross: Option<u16>,
}

impl RoadKit {
    #[cfg(test)]
    pub fn all(&self) -> impl Iterator<Item = u16> + '_ {
        self.straight.iter().chain(self.end).copied().chain([self.tee]).chain(self.bend).chain(self.cross)
    }
}

/// City building features by size, intact and ruined.
#[derive(Debug)]
pub struct CityBuildings {
    pub big: Feats,
    pub medium: Feats,
    pub small: Feats,
    pub ruin_big: Feats,
    pub ruin_medium: Feats,
    pub ruin_small: Feats,
}

const RUIN_BIG: Feats = &[("WreckedBuilding16", 3, 3)];
const RUIN_MEDIUM: Feats = &[("WreckedBuilding9", 2, 2), ("WreckedBuilding17", 2, 2), ("BarbTechRuin", 2, 1)];
const RUIN_SMALL: Feats = &[
    ("Ruin1", 1, 1), ("Ruin3", 1, 1), ("Ruin4", 1, 1), ("Ruin5", 1, 1), ("Ruin6", 1, 1), ("Ruin7", 1, 1),
    ("Ruin8", 1, 1), ("Ruin9", 1, 1), ("Ruin10", 1, 1), ("Wreck0", 1, 1), ("Wreck1", 1, 1), ("Wreck2", 1, 1),
];

impl Palette {
    pub fn tiles(&self, b: Biome) -> &[u16] {
        match b {
            Biome::Water => std::slice::from_ref(&self.water),
            Biome::Cliff => self.cliff,
            Biome::HighCliff => self.high_cliff,
            Biome::Beach => self.beach,
            Biome::Low => self.low,
            Biome::Mid => self.mid,
            Biome::High => self.high,
            Biome::Peak => self.peak,
            Biome::Patch => self.patch,
            Biome::Pad => self.pad,
            Biome::Road => self.roads.straight,
            Biome::City => self.city,
        }
    }
}

const ARIZONA: Palette = Palette {
    water: 17,
    cliff: &[18, 46, 71],
    high_cliff: &[18, 46, 71],
    beach: &[12],
    low: &[9, 11],
    mid: &[44, 48, 53, 54],
    high: &[5, 6, 7, 8],
    peak: &[74, 76],
    patch: &[23],
    pad: &[22, 77],
    trees: &[
        "arizonatree1", "arizonatree2", "arizonatree3", "arizonatree4", "arizonatree5",
        "arizonatree6", "arizonabush1", "arizonabush2", "arizonabush3", "arizonabush4",
    ],
    boulders: &["Boulder1", "Boulder2", "Boulder3"],
    ruins: &[
        ("Ruin1", 1, 1), ("Ruin3", 1, 1), ("Ruin4", 1, 1), ("Ruin5", 1, 1), ("Wreck0", 1, 1),
        ("Wreck1", 1, 1), ("Wreck2", 1, 1), ("Wreck3", 1, 1), ("BarbHUT", 1, 1),
        ("LogCabin1", 1, 1), ("LogCabin2", 1, 1), ("WreckedSuzukiJeep", 1, 1),
        ("WreckedVertCampVan", 1, 1), ("WreckedTankerV", 1, 2), ("Chevy", 1, 1),
        ("WaterTower", 1, 1), ("OilTower", 1, 1), ("Pylon", 1, 1),
        ("WreckedBuilding17", 2, 2), ("OldFactory", 2, 2),
    ],
    roads: RoadKit { straight: &[59, 59, 59, 37], end: &[47], tee: 57, bend: None, cross: None },
    city: &[22, 77],
    city_buildings: CityBuildings {
        big: &[("building1", 3, 3), ("building3", 3, 3), ("building8", 3, 3)],
        medium: &[
            ("OldFactory", 2, 2), ("WaterBuilding", 2, 2), ("building10", 2, 1), ("building12", 2, 1),
            ("BarbWarehouse1", 2, 1), ("BarbWarehouse2", 2, 1),
        ],
        small: &[
            ("LogCabin1", 1, 1), ("LogCabin2", 1, 1), ("BarbHUT", 1, 1), ("WaterTower", 1, 1),
            ("OilTower", 1, 1), ("Pylon", 1, 1), ("Chevy", 1, 1), ("WreckedSuzukiJeep", 1, 1),
            ("BarbWarehouse3", 1, 1),
        ],
        ruin_big: RUIN_BIG,
        ruin_medium: RUIN_MEDIUM,
        ruin_small: RUIN_SMALL,
    },
};

const URBAN: Palette = Palette {
    water: 17,
    cliff: &[19, 69, 70],
    high_cliff: &[19, 69, 70],
    beach: &[22],
    low: &[22, 78],
    mid: &[7, 8, 78],
    high: &[18, 74],
    peak: &[51, 74],
    patch: &[50],
    pad: &[0],
    trees: &["Tree1", "Tree2", "Tree3"],
    boulders: &["Wreck0", "Wreck1", "Wreck2", "Wreck3", "Wreck4", "Wreck5"],
    ruins: &[
        ("building1", 3, 3), ("building2", 3, 3), ("building3", 3, 3), ("building7", 3, 3),
        ("building8", 3, 3), ("building11", 3, 3), ("building10", 2, 1), ("building12", 2, 1),
        ("WreckedBuilding9", 2, 2), ("WreckedBuilding16", 3, 3), ("WreckedBuilding17", 2, 2),
        ("Ruin1", 1, 1), ("Ruin3", 1, 1), ("Ruin4", 1, 1), ("Ruin5", 1, 1), ("Ruin6", 1, 1),
        ("Ruin7", 1, 1), ("Ruin8", 1, 1), ("Ruin9", 1, 1), ("Ruin10", 1, 1), ("miruin2", 1, 1),
        ("Chevy", 1, 1), ("BlueCar", 1, 1), ("Pickup", 1, 1), ("WreckedTankerV", 1, 2),
        ("Crane", 1, 1), ("Pylon", 1, 1), ("WaterTower", 1, 1), ("bigcooltowr", 2, 2),
    ],
    // 40 is a lane with a kerb on one side only; at a crossroads it reads
    // as a stop line on one approach.
    roads: RoadKit { straight: &[42], end: &[41, 43, 44, 45], tee: 40, bend: Some(49), cross: Some(40) },
    city: &[51, 74],
    city_buildings: CityBuildings {
        big: &[
            ("building1", 3, 3), ("building2", 3, 3), ("building3", 3, 3), ("building7", 3, 3),
            ("building8", 3, 3), ("building11", 3, 3),
        ],
        medium: &[
            ("WaterBuilding", 2, 2), ("WaterBuilding2", 2, 2), ("WaterBuilding3", 2, 2),
            ("building10", 2, 1), ("building12", 2, 1), ("bigcooltowr", 2, 2), ("BarbWarehouse1", 2, 1),
        ],
        small: &[
            ("Crane", 1, 1), ("WaterTower", 1, 1), ("Pylon", 1, 1), ("BlueCar", 1, 1), ("Chevy", 1, 1),
            ("Pickup", 1, 1), ("miruin2", 1, 1), ("BarbWarehouse3", 1, 1),
        ],
        ruin_big: RUIN_BIG,
        ruin_medium: RUIN_MEDIUM,
        ruin_small: RUIN_SMALL,
    },
};

const ROCKIES: Palette = Palette {
    water: 17,
    cliff: &[30, 46, 71],
    high_cliff: &[44, 76, 78],
    beach: &[53],
    low: &[0],
    mid: &[53, 5, 6, 7],
    high: &[5, 6, 7, 41],
    peak: &[64, 23, 73, 75],
    patch: &[53],
    pad: &[22],
    trees: &["TreeSnow1", "TreeSnow2", "TreeSnow3", "Tree1", "Tree2", "Tree3"],
    boulders: &["Boulder1", "Boulder2", "Boulder3"],
    ruins: &[
        ("LogCabin1", 1, 1), ("LogCabin2", 1, 1), ("LogCabin3", 1, 1), ("LogCabin4", 1, 1),
        ("LogCabin5", 1, 1), ("Ruin1", 1, 1), ("Ruin3", 1, 1), ("Ruin4", 1, 1), ("Ruin5", 1, 1),
        ("Wreck0", 1, 1), ("Wreck1", 1, 1), ("Wreck2", 1, 1), ("Pylon", 1, 1),
        ("WreckedVertCampVan", 1, 1), ("WreckedSuzukiJeep", 1, 1), ("Pickup", 1, 1),
    ],
    roads: RoadKit { straight: &[59, 59, 59, 37], end: &[60], tee: 13, bend: None, cross: None },
    city: &[22],
    city_buildings: CityBuildings {
        big: &[("building7", 3, 3), ("building11", 3, 3)],
        medium: &[
            ("building10", 2, 1), ("building12", 2, 1), ("BarbWarehouse1", 2, 1), ("BarbWarehouse2", 2, 1),
            ("WaterBuilding", 2, 2),
        ],
        small: &[
            ("LogCabin1", 1, 1), ("LogCabin2", 1, 1), ("LogCabin3", 1, 1), ("LogCabin4", 1, 1),
            ("LogCabin5", 1, 1), ("BarbHUT", 1, 1), ("WaterTower", 1, 1), ("Pylon", 1, 1), ("Pickup", 1, 1),
        ],
        ruin_big: RUIN_BIG,
        ruin_medium: RUIN_MEDIUM,
        ruin_small: RUIN_SMALL,
    },
};

pub fn palette(t: Tileset) -> &'static Palette {
    match t {
        Tileset::Arizona => &ARIZONA,
        Tileset::Urban => &URBAN,
        Tileset::Rockies => &ROCKIES,
    }
}

pub fn terrain_types(t: Tileset) -> &'static [u16; 96] {
    match t {
        Tileset::Arizona => &ARIZONA_TYPES,
        Tileset::Urban => &URBAN_TYPES,
        Tileset::Rockies => &ROCKIES_TYPES,
    }
}

/// Approximate RGB of each biome, for the terminal preview.
pub fn preview_color(t: Tileset, b: Biome) -> (u8, u8, u8) {
    match (t, b) {
        (_, Biome::Water) => (40, 90, 160),
        (Tileset::Arizona, Biome::Cliff | Biome::HighCliff) => (110, 70, 50),
        (Tileset::Arizona, Biome::Beach) => (225, 200, 140),
        (Tileset::Arizona, Biome::Low) => (215, 175, 95),
        (Tileset::Arizona, Biome::Mid) => (190, 110, 65),
        (Tileset::Arizona, Biome::High) => (140, 95, 60),
        (Tileset::Arizona, Biome::Peak) => (170, 120, 95),
        (Tileset::Arizona, Biome::Patch) => (120, 140, 60),
        (Tileset::Arizona, Biome::Pad) => (165, 160, 150),
        (Tileset::Urban, Biome::Cliff | Biome::HighCliff) => (70, 70, 75),
        (Tileset::Urban, Biome::Beach) => (130, 110, 85),
        (Tileset::Urban, Biome::Low) => (125, 115, 100),
        (Tileset::Urban, Biome::Mid) => (135, 135, 135),
        (Tileset::Urban, Biome::High) => (95, 95, 100),
        (Tileset::Urban, Biome::Peak) => (115, 110, 105),
        (Tileset::Urban, Biome::Patch) => (95, 120, 70),
        (Tileset::Urban, Biome::Pad) => (80, 90, 110),
        (Tileset::Rockies, Biome::Cliff) => (95, 85, 75),
        (Tileset::Rockies, Biome::HighCliff) => (175, 180, 190),
        (Tileset::Rockies, Biome::Beach) => (140, 115, 80),
        (Tileset::Rockies, Biome::Low) => (85, 130, 60),
        (Tileset::Rockies, Biome::Mid) => (125, 105, 80),
        (Tileset::Rockies, Biome::High) => (130, 125, 115),
        (Tileset::Rockies, Biome::Peak) => (235, 240, 245),
        (Tileset::Rockies, Biome::Patch) => (190, 205, 200),
        (Tileset::Rockies, Biome::Pad) => (150, 150, 145),
        (_, Biome::Road) => (55, 55, 60),
        (Tileset::Urban, Biome::City) => (160, 155, 140),
        (_, Biome::City) => (175, 170, 160),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palettes_use_correct_terrain_types() {
        for t in [Tileset::Arizona, Tileset::Urban, Tileset::Rockies] {
            let p = palette(t);
            let types = terrain_types(t);
            assert_eq!(types[p.water as usize], 7, "{t:?} water");
            for &c in p.cliff.iter().chain(p.high_cliff) {
                assert_eq!(types[c as usize], 8, "{t:?} cliff tile {c}");
            }
            for id in p.roads.all() {
                let ty = types[id as usize];
                assert!(ty != 7 && ty != 8, "{t:?} road tile {id} has type {ty}");
            }
            for b in [
                Biome::Beach, Biome::Low, Biome::Mid, Biome::High, Biome::Peak, Biome::Patch, Biome::Pad,
                Biome::Road, Biome::City,
            ] {
                for &id in p.tiles(b) {
                    let ty = types[id as usize];
                    assert!(ty != 7 && ty != 8, "{t:?} {b:?} tile {id} has type {ty}");
                }
            }
        }
    }
}
