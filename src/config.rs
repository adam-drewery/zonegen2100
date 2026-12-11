//! Every knob the generator exposes. Serialised to JSON so settings can be
//! saved, reloaded, and passed on the command line.

use serde::{Deserialize, Serialize};

use crate::rng::Rng;

pub const MAP_SIZES: [u32; 15] = [32, 40, 48, 56, 64, 72, 80, 96, 112, 128, 144, 160, 192, 224, 250];

macro_rules! cycle_enum {
    ($name:ident { $($var:ident => $label:expr),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        pub enum $name { $($var),+ }
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$var),+];
            pub fn label(self) -> &'static str {
                match self { $($name::$var => $label),+ }
            }
            pub fn cycle(self, delta: i32) -> Self {
                let all = Self::ALL;
                let i = all.iter().position(|v| *v == self).unwrap_or(0) as i32;
                let n = all.len() as i32;
                all[((i + delta).rem_euclid(n)) as usize]
            }
            #[allow(dead_code, reason = "not every enum is randomised")]
            pub fn random(rng: &mut Rng) -> Self {
                *rng.pick(Self::ALL)
            }
        }
    };
}

cycle_enum!(Tileset {
    Arizona => "Arizona (desert)",
    Urban => "Urban (city ruins)",
    Rockies => "Rockies (alpine/snow)",
});

impl Tileset {
    pub fn wz_name(self) -> &'static str {
        match self {
            Tileset::Arizona => "arizona",
            Tileset::Urban => "urban",
            Tileset::Rockies => "rockies",
        }
    }
}

cycle_enum!(Layout {
    Auto => "Auto",
    Ring => "Ring (N-fold)",
    MirrorX => "Mirror left | right",
    MirrorY => "Mirror top / bottom",
    Quad => "Four-way mirror",
    Diagonal => "Diagonal mirror",
    Rotational => "Rotational (180°)",
    Random => "Random (no symmetry)",
});

cycle_enum!(Landmass {
    Continent => "Continent (all land)",
    IslandContinent => "Island continent (sea at edges)",
    InlandSea => "Inland sea (water in centre)",
    PlayerIslands => "Player islands",
    Archipelago => "Archipelago",
});

cycle_enum!(Shores {
    Beaches => "Beaches",
    Cliffs => "Cliffs",
    Mixed => "Mixed",
});

cycle_enum!(BaseLevel {
    None => "None (trucks only)",
    Basic => "Basic",
    Advanced => "Advanced",
});

cycle_enum!(BasePlateau {
    Off => "Off",
    OneRamp => "Raised, 1 ramp",
    TwoRamps => "Raised, 2 ramps",
    ThreeRamps => "Raised, 3 ramps",
});

impl BasePlateau {
    pub fn ramps(self) -> usize {
        match self {
            BasePlateau::Off => 0,
            BasePlateau::OneRamp => 1,
            BasePlateau::TwoRamps => 2,
            BasePlateau::ThreeRamps => 3,
        }
    }
}

cycle_enum!(ScavSize {
    Small => "Small camps",
    Medium => "Medium outposts",
    Large => "Large fortresses",
    Mixed => "Mixed",
});

cycle_enum!(ScavPlacement {
    Anywhere => "Anywhere",
    Centre => "Map centre",
    Between => "Between players",
    Edges => "Map edges",
    GuardOil => "Guarding oil fields",
});

cycle_enum!(StartCity {
    Nobody => "Nobody",
    Favoured => "Favoured player",
    SomePlayers => "Some players",
    Everybody => "Everybody",
});

cycle_enum!(AsymStyle {
    InPlace => "Favoured start in place",
    KingOfTheHill => "King of the hill (centre)",
});

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    // General
    pub name: String,
    pub author: String,
    pub seed: u64,
    pub width: u32,
    pub height: u32,
    pub players: u8,
    pub tileset: Tileset,
    pub layout: Layout,
    /// 0 = bases huddled near the centre, 10 = pushed out to the edges.
    pub base_spread: u8,

    // Terrain shape (0-10 sliders unless noted)
    pub relief: u8,
    pub hills: u8,
    pub hill_size: u8,
    pub roughness: u8,
    pub mountains: u8,
    pub plateaus: u8,
    pub canyons: u8,
    pub terraces: u8,

    // Water
    pub landmass: Landmass,
    pub sea_level: u8,
    pub lakes: u8,
    pub rivers: u8,
    pub river_crossings: u8,
    pub land_bridges: bool,
    pub shores: Shores,

    // Bases
    pub base_size: u8,
    pub base_level: BaseLevel,
    pub base_plateau: BasePlateau,
    pub paved_bases: bool,
    pub roads: bool,
    pub trucks: u8,

    // Oil
    pub base_oil: u8,
    pub expansion_oil: u8,
    pub contested_oil: u8,
    pub scattered_oil: u8,
    pub oil_drums: u8,

    // Scavengers
    pub scav_outposts: u8,
    pub scav_size: ScavSize,
    pub scav_placement: ScavPlacement,
    pub scav_oil: u8,

    // Decoration
    pub trees: u8,
    pub boulders: u8,
    pub ruins: u8,
    pub snow: u8,

    // Cities
    pub cities: u8,
    pub city_size: u8,
    pub city_density: u8,
    pub city_ruin: u8,
    pub start_city: StartCity,
    pub city_roads: bool,

    // Asymmetry
    pub asymmetric: bool,
    pub asym_style: AsymStyle,
    /// 0 = random, otherwise 1-based player number.
    pub favoured: u8,
    pub fav_oil_bonus: u8,
    pub fav_fortress: u8,
    pub fav_trucks: u8,
    pub others_oil_penalty: u8,
    pub scav_pressure: u8,

    // Output
    pub output_dir: String,
    pub save_png: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            name: "Zonegen".into(),
            author: "zonegen2100".into(),
            seed: 2100,
            width: 96,
            height: 96,
            players: 4,
            tileset: Tileset::Arizona,
            layout: Layout::Auto,
            base_spread: 7,
            relief: 5,
            hills: 5,
            hill_size: 5,
            roughness: 3,
            mountains: 2,
            plateaus: 3,
            canyons: 1,
            terraces: 2,
            landmass: Landmass::Continent,
            sea_level: 5,
            lakes: 2,
            rivers: 0,
            river_crossings: 5,
            land_bridges: true,
            shores: Shores::Beaches,
            base_size: 5,
            base_level: BaseLevel::Advanced,
            base_plateau: BasePlateau::Off,
            paved_bases: true,
            roads: false,
            trucks: 4,
            base_oil: 4,
            expansion_oil: 2,
            contested_oil: 4,
            scattered_oil: 4,
            oil_drums: 6,
            scav_outposts: 4,
            scav_size: ScavSize::Mixed,
            scav_placement: ScavPlacement::Anywhere,
            scav_oil: 1,
            trees: 3,
            boulders: 3,
            ruins: 2,
            snow: 5,
            cities: 0,
            city_size: 5,
            city_density: 6,
            city_ruin: 3,
            start_city: StartCity::Nobody,
            city_roads: true,
            asymmetric: false,
            asym_style: AsymStyle::InPlace,
            favoured: 0,
            fav_oil_bonus: 3,
            fav_fortress: 5,
            fav_trucks: 2,
            others_oil_penalty: 1,
            scav_pressure: 3,
            output_dir: default_output_dir(),
            save_png: false,
        }
    }
}

pub fn default_output_dir() -> String {
    let data_home = std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("HOME").ok().map(|h| format!("{h}/.local/share")));
    if let Some(dh) = data_home {
        let wz = format!("{dh}/warzone2100");
        if std::path::Path::new(&wz).is_dir() {
            return format!("{wz}/maps");
        }
    }
    // Windows keeps one folder per game version:
    // %APPDATA%\Warzone 2100 Project\Warzone 2100 4.x. Use the newest.
    if let Ok(appdata) = std::env::var("APPDATA") {
        let project = std::path::Path::new(&appdata).join("Warzone 2100 Project");
        let version = |name: &str| -> Option<Vec<u32>> {
            name.strip_prefix("Warzone 2100 ")?.split('.').map(|p| p.parse().ok()).collect()
        };
        let newest = std::fs::read_dir(&project)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().is_dir())
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                version(&name).map(|v| (v, e.path()))
            })
            .max_by(|a, b| a.0.cmp(&b.0));
        if let Some((_, dir)) = newest {
            return dir.join("maps").display().to_string();
        }
    }
    ".".into()
}

impl Config {
    /// Map name as it appears in the file name: letters, digits, `-` and `_`.
    pub fn clean_name(&self) -> String {
        let s: String = self
            .name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .take(wz_maplib::constants::MAP_NAME_MAX_LEN)
            .collect();
        if s.is_empty() { "Zonegen".into() } else { s }
    }

    pub fn file_stem(&self) -> String {
        format!("{}c-{}", self.players, self.clean_name())
    }

    /// Keep values in range after loading a hand-edited JSON file.
    pub fn sanitize(&mut self) {
        self.width = self.width.clamp(32, 250);
        self.height = self.height.clamp(32, 250);
        self.players = self.players.clamp(2, 10);
        if usize::from(self.favoured) > usize::from(self.players) {
            self.favoured = 0;
        }
        for v in [
            &mut self.base_spread,
            &mut self.relief,
            &mut self.hills,
            &mut self.hill_size,
            &mut self.roughness,
            &mut self.mountains,
            &mut self.plateaus,
            &mut self.canyons,
            &mut self.terraces,
            &mut self.sea_level,
            &mut self.lakes,
            &mut self.rivers,
            &mut self.river_crossings,
            &mut self.base_size,
            &mut self.trees,
            &mut self.boulders,
            &mut self.ruins,
            &mut self.snow,
            &mut self.fav_oil_bonus,
            &mut self.fav_fortress,
            &mut self.scav_pressure,
            &mut self.city_size,
            &mut self.city_density,
            &mut self.city_ruin,
        ] {
            *v = (*v).min(10);
        }
        self.rivers = self.rivers.min(6);
        self.cities = self.cities.min(12);
        self.city_size = self.city_size.max(1);
        self.city_density = self.city_density.max(1);
        self.trucks = self.trucks.clamp(1, 15);
        self.base_oil = self.base_oil.min(12);
        self.expansion_oil = self.expansion_oil.min(10);
        self.contested_oil = self.contested_oil.min(30);
        self.scattered_oil = self.scattered_oil.min(40);
        self.oil_drums = self.oil_drums.min(40);
        self.scav_outposts = self.scav_outposts.min(30);
        self.scav_oil = self.scav_oil.min(4);
        self.fav_trucks = self.fav_trucks.min(10);
        self.others_oil_penalty = self.others_oil_penalty.min(6);
    }

    /// "Surprise me": reroll terrain, water, resources and scavengers but
    /// keep the map size, player count, tileset, name and output folder.
    pub fn randomize(&mut self, rng: &mut Rng) {
        fn s2(rng: &mut Rng, lo: u8, hi: u8) -> u8 {
            lo + rng.below(usize::from(hi - lo) + 1) as u8
        }
        let mut s = |lo: u8, hi: u8| lo + rng.below(usize::from(hi - lo) + 1) as u8;
        self.relief = s(1, 10);
        self.hills = s(0, 10);
        self.hill_size = s(0, 10);
        self.roughness = s(0, 8);
        self.mountains = s(0, 7);
        self.plateaus = s(0, 9);
        self.canyons = s(0, 7);
        self.terraces = s(0, 8);
        self.sea_level = s(2, 8);
        self.lakes = s(0, 6);
        self.rivers = s(0, 3);
        self.river_crossings = s(2, 8);
        self.base_spread = s(4, 10);
        self.base_size = s(3, 8);
        self.base_oil = s(2, 6);
        self.expansion_oil = s(0, 4);
        self.contested_oil = s(0, 10);
        self.scattered_oil = s(0, 10);
        self.oil_drums = s(0, 12);
        self.scav_outposts = s(0, 10);
        self.scav_oil = s(0, 2);
        self.trees = s(0, 7);
        self.boulders = s(0, 7);
        self.ruins = s(0, 6);
        self.snow = s(0, 10);
        let roll = rng.f32();
        self.landmass = if roll < 0.55 {
            Landmass::Continent
        } else {
            Landmass::random(rng)
        };
        self.shores = Shores::random(rng);
        self.land_bridges = rng.chance(0.75);
        self.base_plateau = if rng.chance(0.7) { BasePlateau::Off } else { BasePlateau::random(rng) };
        self.scav_size = ScavSize::random(rng);
        self.scav_placement = ScavPlacement::random(rng);
        self.roads = rng.chance(0.3);
        self.cities = if rng.chance(0.5) { 0 } else { s2(rng, 1, 6) };
        self.city_size = s2(rng, 2, 8);
        self.city_density = s2(rng, 3, 9);
        self.city_ruin = s2(rng, 0, 8);
        self.city_roads = rng.chance(0.8);
        self.seed = rng.next_u64() % 1_000_000_000;
    }
}

/// Named starting points for the terrain and water settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    Custom,
    RollingPlains,
    Highlands,
    Canyonlands,
    Mesa,
    LakeDistrict,
    RiverLands,
    IslandContinent,
    InlandSea,
    Archipelago,
    HoverIslands,
    Alpine,
    Flatland,
}

impl Preset {
    pub const ALL: &'static [Preset] = &[
        Preset::Custom,
        Preset::RollingPlains,
        Preset::Highlands,
        Preset::Canyonlands,
        Preset::Mesa,
        Preset::LakeDistrict,
        Preset::RiverLands,
        Preset::IslandContinent,
        Preset::InlandSea,
        Preset::Archipelago,
        Preset::HoverIslands,
        Preset::Alpine,
        Preset::Flatland,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Preset::Custom => "Custom",
            Preset::RollingPlains => "Rolling plains",
            Preset::Highlands => "Highlands",
            Preset::Canyonlands => "Canyonlands",
            Preset::Mesa => "Mesa country",
            Preset::LakeDistrict => "Lake district",
            Preset::RiverLands => "River lands",
            Preset::IslandContinent => "Island continent",
            Preset::InlandSea => "Inland sea",
            Preset::Archipelago => "Archipelago (bridged)",
            Preset::HoverIslands => "Hover islands (no bridges)",
            Preset::Alpine => "Alpine peaks",
            Preset::Flatland => "Flatland",
        }
    }

    pub fn cycle(self, delta: i32) -> Self {
        let i = Self::ALL.iter().position(|p| *p == self).unwrap_or(0) as i32;
        Self::ALL[(i + delta).rem_euclid(Self::ALL.len() as i32) as usize]
    }

    pub fn apply(self, c: &mut Config) {
        // (relief, hills, hill_size, rough, mountains, plateaus, canyons, terraces)
        let terrain = |c: &mut Config, v: [u8; 8]| {
            c.relief = v[0];
            c.hills = v[1];
            c.hill_size = v[2];
            c.roughness = v[3];
            c.mountains = v[4];
            c.plateaus = v[5];
            c.canyons = v[6];
            c.terraces = v[7];
        };
        let water = |c: &mut Config, lm: Landmass, sea: u8, lakes: u8, rivers: u8, bridges: bool| {
            c.landmass = lm;
            c.sea_level = sea;
            c.lakes = lakes;
            c.rivers = rivers;
            c.land_bridges = bridges;
        };
        match self {
            Preset::Custom => {}
            Preset::RollingPlains => {
                terrain(c, [3, 5, 7, 2, 0, 1, 0, 0]);
                water(c, Landmass::Continent, 5, 1, 0, true);
                c.shores = Shores::Beaches;
            }
            Preset::Highlands => {
                terrain(c, [8, 7, 5, 4, 4, 5, 1, 4]);
                water(c, Landmass::Continent, 5, 1, 0, true);
            }
            Preset::Canyonlands => {
                terrain(c, [6, 3, 6, 3, 1, 5, 8, 5]);
                water(c, Landmass::Continent, 5, 0, 0, true);
            }
            Preset::Mesa => {
                terrain(c, [7, 3, 6, 2, 0, 9, 2, 8]);
                water(c, Landmass::Continent, 5, 0, 0, true);
            }
            Preset::LakeDistrict => {
                terrain(c, [4, 6, 5, 3, 1, 2, 0, 1]);
                water(c, Landmass::Continent, 5, 8, 1, true);
                c.river_crossings = 6;
                c.shores = Shores::Beaches;
            }
            Preset::RiverLands => {
                terrain(c, [3, 4, 6, 2, 0, 2, 0, 1]);
                water(c, Landmass::Continent, 5, 2, 4, true);
                c.river_crossings = 4;
            }
            Preset::IslandContinent => {
                terrain(c, [5, 5, 5, 3, 2, 3, 1, 2]);
                water(c, Landmass::IslandContinent, 5, 2, 1, true);
                c.shores = Shores::Mixed;
            }
            Preset::InlandSea => {
                terrain(c, [5, 5, 5, 3, 1, 3, 1, 2]);
                water(c, Landmass::InlandSea, 5, 1, 0, true);
            }
            Preset::Archipelago => {
                terrain(c, [4, 6, 4, 3, 0, 2, 0, 1]);
                water(c, Landmass::Archipelago, 6, 0, 0, true);
                c.shores = Shores::Beaches;
            }
            Preset::HoverIslands => {
                terrain(c, [4, 5, 4, 3, 0, 2, 0, 1]);
                water(c, Landmass::PlayerIslands, 6, 0, 0, false);
                c.shores = Shores::Cliffs;
            }
            Preset::Alpine => {
                terrain(c, [10, 8, 4, 5, 8, 3, 2, 3]);
                water(c, Landmass::Continent, 5, 3, 1, true);
                c.snow = 8;
            }
            Preset::Flatland => {
                terrain(c, [1, 2, 8, 1, 0, 0, 0, 0]);
                water(c, Landmass::Continent, 5, 0, 0, true);
            }
        }
    }
}
