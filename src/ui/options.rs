//! The option list shown in the left panel.

use crate::config::{Config, MAP_SIZES, Preset};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opt {
    Name,
    Author,
    Seed,
    Width,
    Height,
    Players,
    Tileset,
    Layout,
    BaseSpread,
    Preset,
    Relief,
    Hills,
    HillSize,
    Roughness,
    Mountains,
    Plateaus,
    Canyons,
    Terraces,
    PeakCover,
    Landmass,
    SeaLevel,
    Lakes,
    Rivers,
    RiverCrossings,
    LandBridges,
    Shores,
    BaseSize,
    BaseLevel,
    BasePlateau,
    PavedBases,
    Roads,
    Trucks,
    BaseOil,
    ExpansionOil,
    ContestedOil,
    ScatteredOil,
    OilDrums,
    ScavOutposts,
    ScavSize,
    ScavPlacement,
    ScavOil,
    Trees,
    Boulders,
    Ruins,
    Cities,
    CitySize,
    CityDensity,
    CityRuin,
    StartCity,
    CityRoads,
    Asymmetric,
    AsymStyle,
    Favoured,
    FavOilBonus,
    FavFortress,
    FavTrucks,
    OthersOilPenalty,
    ScavPressure,
    OutputDir,
    SavePng,
    ActionSave,
    ActionRandomize,
}

pub enum Row {
    Header(&'static str),
    Item(Opt),
}

pub fn rows() -> Vec<Row> {
    use Opt::*;
    use Row::{Header as H, Item as I};
    vec![
        H("MAP"),
        I(Name), I(Author), I(Seed), I(Width), I(Height), I(Players), I(Tileset), I(Layout), I(BaseSpread),
        H("TERRAIN"),
        I(Preset), I(Relief), I(Hills), I(HillSize), I(Roughness), I(Mountains), I(Plateaus), I(Canyons),
        I(Terraces), I(PeakCover),
        H("WATER"),
        I(Landmass), I(SeaLevel), I(Lakes), I(Rivers), I(RiverCrossings), I(LandBridges), I(Shores),
        H("BASES"),
        I(BaseSize), I(BaseLevel), I(BasePlateau), I(PavedBases), I(Roads), I(Trucks),
        H("OIL"),
        I(BaseOil), I(ExpansionOil), I(ContestedOil), I(ScatteredOil), I(OilDrums),
        H("SCAVENGERS"),
        I(ScavOutposts), I(ScavSize), I(ScavPlacement), I(ScavOil),
        H("DECORATION"),
        I(Trees), I(Boulders), I(Ruins),
        H("CITIES"),
        I(Cities), I(CitySize), I(CityDensity), I(CityRuin), I(StartCity), I(CityRoads),
        H("ASYMMETRY"),
        I(Asymmetric), I(AsymStyle), I(Favoured), I(FavOilBonus), I(FavFortress), I(FavTrucks),
        I(OthersOilPenalty), I(ScavPressure),
        H("OUTPUT"),
        I(OutputDir), I(SavePng), I(ActionSave), I(ActionRandomize),
    ]
}

impl Opt {
    pub fn label(self) -> &'static str {
        use Opt::*;
        match self {
            Name => "Map name",
            Author => "Author",
            Seed => "Seed",
            Width => "Width",
            Height => "Height",
            Players => "Players",
            Tileset => "Tileset",
            Layout => "Layout / symmetry",
            BaseSpread => "Base spread",
            Preset => "Terrain preset",
            Relief => "Relief",
            Hills => "Hills",
            HillSize => "Hill size",
            Roughness => "Roughness",
            Mountains => "Mountain ranges",
            Plateaus => "Plateaus / mesas",
            Canyons => "Canyons",
            Terraces => "Terraces (cliffs)",
            PeakCover => "Peak / snow cover",
            Landmass => "Landmass",
            SeaLevel => "Sea level",
            Lakes => "Lakes",
            Rivers => "Rivers",
            RiverCrossings => "River crossings",
            LandBridges => "Land bridges",
            Shores => "Shores",
            BaseSize => "Base size",
            BaseLevel => "Base buildings",
            BasePlateau => "Raised bases",
            PavedBases => "Paved bases",
            Roads => "Roads",
            Trucks => "Trucks per player",
            BaseOil => "Base oil",
            ExpansionOil => "Expansion oil",
            ContestedOil => "Contested oil",
            ScatteredOil => "Scattered oil",
            OilDrums => "Oil drums",
            ScavOutposts => "Outposts",
            ScavSize => "Outpost size",
            ScavPlacement => "Placement",
            ScavOil => "Oil per outpost",
            Trees => "Trees",
            Boulders => "Boulders / wrecks",
            Ruins => "Ruins / buildings",
            Cities => "Cities",
            CitySize => "City size",
            CityDensity => "Building density",
            CityRuin => "Ruined",
            StartCity => "Start in a city",
            CityRoads => "Roads between cities",
            Asymmetric => "Asymmetric map",
            AsymStyle => "Style",
            Favoured => "Favoured player",
            FavOilBonus => "Bonus oil",
            FavFortress => "Fortress terrain",
            FavTrucks => "Bonus trucks",
            OthersOilPenalty => "Others lose oil",
            ScavPressure => "Scavs harass others",
            OutputDir => "Output folder",
            SavePng => "Save PNG preview",
            ActionSave => "▶ Save map",
            ActionRandomize => "▶ Surprise me",
        }
    }

    pub fn help(self) -> &'static str {
        use Opt::*;
        match self {
            Name => "Name shown in the game lobby. File will be <players>c-<name>.wz. Enter to edit.",
            Author => "Written into the map's level.json. Enter to edit.",
            Seed => "Same seed + same settings = same map. r rolls a new seed, Enter to type one.",
            Width | Height => "Map size in tiles (32-250). Enter to type an exact size.",
            Players => "Number of start positions (2-10).",
            Tileset => "Arizona desert, Urban ruins or Rockies alpine. Changes textures and props.",
            Layout => "How the map is mirrored so starts are fair. Auto: 2 players rotate, more use a ring.",
            BaseSpread => "How far bases sit from the centre: low = close quarters, high = corners/edges.",
            Preset => "Load a terrain + water recipe. Tweak anything afterwards.",
            Relief => "Overall height range. Higher means taller hills, deeper canyons, bigger cliffs.",
            Hills => "Strength of the rolling base terrain.",
            HillSize => "Low = small bumpy hills, high = broad sweeping slopes.",
            Roughness => "Small-scale lumpiness on top of the hills.",
            Mountains => "Impassable ridged mountain chains (kept away from bases).",
            Plateaus => "Flat-topped mesas with cliff sides and one or two ramps up.",
            Canyons => "Deep trenches with cliff walls; entries slope down at each end.",
            Terraces => "Steps the terrain into levels; the steps become cliff lines.",
            PeakCover => "How much of the highest ground gets the peak texture (snow on Rockies).",
            Landmass => "Overall land/sea shape. Islands need hover units unless land bridges are on.",
            SeaLevel => "For islands/archipelago/sea modes: higher = more water.",
            Lakes => "Inland lakes (kept away from bases).",
            Rivers => "Rivers flowing in from the map edges.",
            RiverCrossings => "Shallow fords across rivers. 0 = only hover can cross.",
            LandBridges => "For island maps: carve causeways so ground units can reach every base.",
            Shores => "Gentle beaches, sheer cliffs, or a mix along the water.",
            BaseSize => "Size of each flat starting area.",
            BaseLevel => "Buildings placed at each start. The game's 'Bases' setting still applies.",
            BasePlateau => "Put every base on raised ground with cliff sides and 1-3 ramps.",
            PavedBases => "Concrete texture under the start areas.",
            Roads => "Paint roads between neighbouring bases.",
            Trucks => "Construction trucks per player.",
            BaseOil => "Oil in each base, grouped together. Advanced bases get derricks on them.",
            ExpansionOil => "Oil just outside each base, mirrored for fairness.",
            ContestedOil => "Oil around the map centre.",
            ScatteredOil => "Oil spread over the whole map (approximate: symmetry rounds it).",
            OilDrums => "Power pickups lying around (approximate).",
            ScavOutposts => "Scavenger camps. Never more than this; the symmetry may need it a little lower.",
            ScavSize => "Camp size: a few huts and towers up to walled fortresses.",
            ScavPlacement => "Where camps go. 'Guarding oil' sits them on top of open oil.",
            ScavOil => "Oil inside each camp, already with scavenger derricks (their income; at least 1).",
            Trees => "Forest density.",
            Boulders => "Rocks near cliffs (wrecked cars on Urban).",
            Ruins => "Ruined buildings, huts and wrecks.",
            Cities => "Towns with a street grid and buildings (approximate: symmetry rounds the count).",
            CitySize => "How far each city spreads.",
            CityDensity => "How tightly the blocks are built up. Tall buildings cluster downtown.",
            CityRuin => "How many buildings are wrecked or rubble rather than standing.",
            StartCity => "Players who start in the middle of a city. Anything but Everybody/Nobody is unfair by design.",
            CityRoads => "Link the cities (and city starts) with roads where the ground allows.",
            Asymmetric => "Give one player an edge over everyone else.",
            AsymStyle => "Keep the favoured start in place, or put them on a fortified centre hill.",
            Favoured => "Which start position gets the advantage (lobby slot number). Random picks one per seed.",
            FavOilBonus => "Extra oil added to the favoured player's oil group.",
            FavFortress => "Put the favoured base on a square plateau with cliffs all round and a single ramp. Higher = taller and bigger.",
            FavTrucks => "Extra trucks for the favoured player.",
            OthersOilPenalty => "Remove this many base oils from every other player (always leaves one).",
            ScavPressure => "Extra scavenger camps next to every other player, on top of Outposts (0 for none).",
            OutputDir => "Where the .wz is written: Warzone's own maps folder by default, if found.",
            SavePng => "Also write a PNG preview next to the map.",
            ActionSave => "Generate and write the map (also: s).",
            ActionRandomize => "Reroll terrain, water, oil and scav settings (also: R). Keeps size/players/tileset.",
        }
    }

    pub fn is_text(self) -> bool {
        matches!(self, Opt::Name | Opt::Author | Opt::Seed | Opt::OutputDir | Opt::Width | Opt::Height)
    }

    pub fn is_numeric_text(self) -> bool {
        matches!(self, Opt::Seed | Opt::Width | Opt::Height)
    }

    pub fn is_action(self) -> bool {
        matches!(self, Opt::ActionSave | Opt::ActionRandomize)
    }

    /// Options that only matter when another option is set.
    pub fn enabled(self, c: &Config) -> bool {
        use Opt::*;
        let asym = c.asymmetric;
        let islands = matches!(c.landmass, crate::config::Landmass::PlayerIslands | crate::config::Landmass::Archipelago);
        match self {
            AsymStyle | Favoured | FavOilBonus | FavFortress | FavTrucks | OthersOilPenalty | ScavPressure => asym,
            RiverCrossings => c.rivers > 0,
            CitySize | CityDensity | CityRuin => c.cities > 0 || c.start_city != crate::config::StartCity::Nobody,
            LandBridges => islands,
            SeaLevel => c.landmass != crate::config::Landmass::Continent,
            ScavSize | ScavPlacement | ScavOil => c.scav_outposts > 0,
            _ => true,
        }
    }

    /// Whether changing this option makes the terrain preset "Custom".
    pub fn is_terrain(self) -> bool {
        use Opt::*;
        matches!(
            self,
            Relief | Hills | HillSize | Roughness | Mountains | Plateaus | Canyons | Terraces | Landmass
                | SeaLevel | Lakes | Rivers | LandBridges | Shores
        )
    }
}

fn slider(v: u8) -> String {
    let filled = usize::from(v.min(10));
    format!("{}{} {v:>2}", "█".repeat(filled), "·".repeat(10 - filled))
}

fn onoff(b: bool) -> String {
    if b { "on".into() } else { "off".into() }
}

pub fn value(o: Opt, c: &Config, preset: Preset) -> String {
    use Opt::*;
    match o {
        Name => c.name.clone(),
        Author => c.author.clone(),
        Seed => c.seed.to_string(),
        Width => c.width.to_string(),
        Height => c.height.to_string(),
        Players => c.players.to_string(),
        Tileset => c.tileset.label().into(),
        Layout => c.layout.label().into(),
        BaseSpread => slider(c.base_spread),
        Preset => preset.label().into(),
        Relief => slider(c.relief),
        Hills => slider(c.hills),
        HillSize => slider(c.hill_size),
        Roughness => slider(c.roughness),
        Mountains => slider(c.mountains),
        Plateaus => slider(c.plateaus),
        Canyons => slider(c.canyons),
        Terraces => slider(c.terraces),
        PeakCover => slider(c.snow),
        Landmass => c.landmass.label().into(),
        SeaLevel => slider(c.sea_level),
        Lakes => slider(c.lakes),
        Rivers => c.rivers.to_string(),
        RiverCrossings => slider(c.river_crossings),
        LandBridges => onoff(c.land_bridges),
        Shores => c.shores.label().into(),
        BaseSize => slider(c.base_size),
        BaseLevel => c.base_level.label().into(),
        BasePlateau => c.base_plateau.label().into(),
        PavedBases => onoff(c.paved_bases),
        Roads => onoff(c.roads),
        Trucks => c.trucks.to_string(),
        BaseOil => c.base_oil.to_string(),
        ExpansionOil => c.expansion_oil.to_string(),
        ContestedOil => c.contested_oil.to_string(),
        ScatteredOil => c.scattered_oil.to_string(),
        OilDrums => c.oil_drums.to_string(),
        ScavOutposts => c.scav_outposts.to_string(),
        ScavSize => c.scav_size.label().into(),
        ScavPlacement => c.scav_placement.label().into(),
        ScavOil => c.scav_oil.to_string(),
        Trees => slider(c.trees),
        Boulders => slider(c.boulders),
        Ruins => slider(c.ruins),
        Cities => c.cities.to_string(),
        CitySize => slider(c.city_size),
        CityDensity => slider(c.city_density),
        CityRuin => slider(c.city_ruin),
        StartCity => c.start_city.label().into(),
        CityRoads => onoff(c.city_roads),
        Asymmetric => onoff(c.asymmetric),
        AsymStyle => c.asym_style.label().into(),
        Favoured => {
            if c.favoured == 0 { "Random".into() } else { format!("Player {}", c.favoured) }
        }
        FavOilBonus => c.fav_oil_bonus.to_string(),
        FavFortress => slider(c.fav_fortress),
        FavTrucks => c.fav_trucks.to_string(),
        OthersOilPenalty => c.others_oil_penalty.to_string(),
        ScavPressure => slider(c.scav_pressure),
        OutputDir => c.output_dir.clone(),
        SavePng => onoff(c.save_png),
        ActionSave => crate::export::map_path(c).file_name().map_or(String::new(), |f| f.to_string_lossy().into_owned()),
        ActionRandomize => String::new(),
    }
}

fn step_u8(v: &mut u8, d: i32, lo: u8, hi: u8) {
    *v = (i32::from(*v) + d).clamp(i32::from(lo), i32::from(hi)) as u8;
}

fn step_size(v: &mut u32, d: i32) {
    let i = MAP_SIZES.iter().position(|s| *s >= *v).unwrap_or(MAP_SIZES.len() - 1) as i32;
    let i = if MAP_SIZES[i as usize] != *v && d < 0 { i } else { i + d.signum() };
    *v = MAP_SIZES[i.clamp(0, MAP_SIZES.len() as i32 - 1) as usize];
}

/// Change an option by `d` steps (negative = left). Returns true if the
/// config changed.
pub fn adjust(o: Opt, c: &mut Config, preset: &mut Preset, d: i32) -> bool {
    use Opt::*;
    let before = serde_json::to_string(c).unwrap_or_default();
    let before_preset = *preset;
    match o {
        Name | Author | OutputDir | ActionSave | ActionRandomize => {}
        Seed => c.seed = (c.seed as i64 + i64::from(d)).max(0) as u64,
        Width => step_size(&mut c.width, d),
        Height => step_size(&mut c.height, d),
        Players => step_u8(&mut c.players, d.signum(), 2, 10),
        Tileset => c.tileset = c.tileset.cycle(d.signum()),
        Layout => c.layout = c.layout.cycle(d.signum()),
        BaseSpread => step_u8(&mut c.base_spread, d, 0, 10),
        Preset => {
            *preset = preset.cycle(d.signum());
            preset.apply(c);
        }
        Relief => step_u8(&mut c.relief, d, 0, 10),
        Hills => step_u8(&mut c.hills, d, 0, 10),
        HillSize => step_u8(&mut c.hill_size, d, 0, 10),
        Roughness => step_u8(&mut c.roughness, d, 0, 10),
        Mountains => step_u8(&mut c.mountains, d, 0, 10),
        Plateaus => step_u8(&mut c.plateaus, d, 0, 10),
        Canyons => step_u8(&mut c.canyons, d, 0, 10),
        Terraces => step_u8(&mut c.terraces, d, 0, 10),
        PeakCover => step_u8(&mut c.snow, d, 0, 10),
        Landmass => c.landmass = c.landmass.cycle(d.signum()),
        SeaLevel => step_u8(&mut c.sea_level, d, 0, 10),
        Lakes => step_u8(&mut c.lakes, d, 0, 10),
        Rivers => step_u8(&mut c.rivers, d.signum(), 0, 6),
        RiverCrossings => step_u8(&mut c.river_crossings, d, 0, 10),
        LandBridges => c.land_bridges = !c.land_bridges,
        Shores => c.shores = c.shores.cycle(d.signum()),
        BaseSize => step_u8(&mut c.base_size, d, 0, 10),
        BaseLevel => c.base_level = c.base_level.cycle(d.signum()),
        BasePlateau => c.base_plateau = c.base_plateau.cycle(d.signum()),
        PavedBases => c.paved_bases = !c.paved_bases,
        Roads => c.roads = !c.roads,
        Trucks => step_u8(&mut c.trucks, d, 1, 15),
        BaseOil => step_u8(&mut c.base_oil, d, 0, 12),
        ExpansionOil => step_u8(&mut c.expansion_oil, d, 0, 10),
        ContestedOil => step_u8(&mut c.contested_oil, d, 0, 30),
        ScatteredOil => step_u8(&mut c.scattered_oil, d, 0, 40),
        OilDrums => step_u8(&mut c.oil_drums, d, 0, 40),
        ScavOutposts => step_u8(&mut c.scav_outposts, d, 0, 30),
        ScavSize => c.scav_size = c.scav_size.cycle(d.signum()),
        ScavPlacement => c.scav_placement = c.scav_placement.cycle(d.signum()),
        ScavOil => step_u8(&mut c.scav_oil, d.signum(), 0, 4),
        Trees => step_u8(&mut c.trees, d, 0, 10),
        Boulders => step_u8(&mut c.boulders, d, 0, 10),
        Ruins => step_u8(&mut c.ruins, d, 0, 10),
        Cities => step_u8(&mut c.cities, d.signum(), 0, 12),
        CitySize => step_u8(&mut c.city_size, d, 1, 10),
        CityDensity => step_u8(&mut c.city_density, d, 1, 10),
        CityRuin => step_u8(&mut c.city_ruin, d, 0, 10),
        StartCity => c.start_city = c.start_city.cycle(d.signum()),
        CityRoads => c.city_roads = !c.city_roads,
        Asymmetric => c.asymmetric = !c.asymmetric,
        AsymStyle => c.asym_style = c.asym_style.cycle(d.signum()),
        Favoured => {
            let n = i32::from(c.players) + 1;
            c.favoured = (i32::from(c.favoured) + d.signum()).rem_euclid(n) as u8;
        }
        FavOilBonus => step_u8(&mut c.fav_oil_bonus, d, 0, 10),
        FavFortress => step_u8(&mut c.fav_fortress, d, 0, 10),
        FavTrucks => step_u8(&mut c.fav_trucks, d, 0, 10),
        OthersOilPenalty => step_u8(&mut c.others_oil_penalty, d, 0, 6),
        ScavPressure => step_u8(&mut c.scav_pressure, d, 0, 10),
        SavePng => c.save_png = !c.save_png,
    }
    if usize::from(c.favoured) > usize::from(c.players) {
        c.favoured = 0;
    }
    let changed = serde_json::to_string(c).unwrap_or_default() != before;
    if changed && o.is_terrain() {
        *preset = crate::config::Preset::Custom;
    }
    changed || *preset != before_preset
}

/// Apply typed text. Returns an error message if it doesn't parse.
pub fn set_text(o: Opt, c: &mut Config, text: &str) -> Result<(), String> {
    let t = text.trim();
    match o {
        Opt::Name => c.name = t.to_string(),
        Opt::Author => c.author = t.to_string(),
        Opt::OutputDir => c.output_dir = t.to_string(),
        Opt::Seed => c.seed = t.parse().map_err(|_| "seed must be a whole number".to_string())?,
        Opt::Width | Opt::Height => {
            let v: u32 = t.parse().map_err(|_| "size must be a number".to_string())?;
            if !(32..=250).contains(&v) {
                return Err("size must be between 32 and 250".into());
            }
            if o == Opt::Width { c.width = v } else { c.height = v }
        }
        _ => {}
    }
    Ok(())
}

