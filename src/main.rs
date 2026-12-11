mod config;
mod export;
mod mapgen;
mod geom;
mod noise;
mod render;
mod rng;
mod tileset;
mod ui;

use std::path::PathBuf;

use config::Config;

const USAGE: &str = "\
zonegen2100 - random map generator for Warzone 2100

USAGE:
    zonegen2100                    open the interactive generator
    zonegen2100 [OPTIONS]

OPTIONS:
    -c, --config <FILE>    start from settings saved as JSON
    -s, --seed <N>         override the seed
    -p, --preset <NAME>    apply a terrain preset (e.g. canyonlands, archipelago; 'list' shows all)
    -o, --out <DIR>        override the output folder
    -g, --generate         generate and save one map without the UI
    -n, --count <N>        with --generate: make N maps, seed, seed+1, ...
        --png              with --generate: also write a PNG preview next to each map
        --dump-config      print the effective settings as JSON and exit
        --screenshot <FILE>  save a picture of the UI (SVG, 150x46 cells) and exit
    -V, --version          show the version
    -h, --help             show this help
";

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let mut cfg: Option<Config> = None;
    let mut seed = None;
    let mut out = None;
    let mut headless = false;
    let mut count = 1u64;
    let mut dump = false;
    let mut png = false;
    let mut preset = None;
    let mut shot: Option<PathBuf> = None;
    while let Some(a) = args.next() {
        let mut value = |name: &str| args.next().ok_or_else(|| format!("{name} needs a value"));
        match a.as_str() {
            "-V" | "--version" => {
                println!("zonegen2100 {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return Ok(());
            }
            "-c" | "--config" => cfg = Some(export::load_config(&PathBuf::from(value("--config")?))?),
            "-s" | "--seed" => seed = Some(value("--seed")?.parse::<u64>().map_err(|e| e.to_string())?),
            "-o" | "--out" => out = Some(value("--out")?),
            "-g" | "--generate" => headless = true,
            "-n" | "--count" => count = value("--count")?.parse().map_err(|e: std::num::ParseIntError| e.to_string())?,
            "--dump-config" => dump = true,
            "--png" => png = true,
            "--screenshot" => shot = Some(PathBuf::from(value("--screenshot")?)),
            "-p" | "--preset" => preset = Some(value("--preset")?),
            other => return Err(format!("unknown argument {other:?}\n\n{USAGE}")),
        }
    }
    let mut cfg = cfg.or_else(export::load_last).unwrap_or_default();
    if let Some(name) = preset {
        let key = |s: &str| s.to_lowercase().chars().filter(char::is_ascii_alphanumeric).collect::<String>();
        if name == "list" {
            for p in config::Preset::ALL.iter().skip(1) {
                println!("{}", key(p.label()));
            }
            return Ok(());
        }
        let p = config::Preset::ALL
            .iter()
            .find(|p| key(p.label()).starts_with(&key(&name)))
            .ok_or_else(|| format!("unknown preset {name:?} (try --preset list)"))?;
        p.apply(&mut cfg);
    }
    if let Some(s) = seed {
        cfg.seed = s;
    }
    if let Some(o) = out {
        cfg.output_dir = o;
    }
    if dump {
        println!("{}", serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?);
        return Ok(());
    }
    if let Some(path) = shot {
        return ui::screenshot(cfg, &path, 150, 46);
    }
    if headless {
        for k in 0..count {
            let mut c = cfg.clone();
            c.seed = cfg.seed.wrapping_add(k);
            if count > 1 {
                c.name = format!("{}{}", c.clean_name().chars().take(12).collect::<String>(), k + 1);
            }
            let g = mapgen::generate(&c);
            let path = export::map_path(&g.cfg);
            export::save_map(&g, &path)?;
            if png {
                render::write_png(&g, &path.with_extension("png"), 4, render::ViewMode::Terrain)?;
            }
            let s = &g.stats;
            println!(
                "{} seed={} {}x{} oil={} scav={} water={:.0}% cliff={:.0}% problems={} warnings={} ({} ms)",
                path.display(), c.seed, g.w, g.h, s.total_oil, s.scav_outposts,
                s.water_pct, s.cliff_pct, s.problems, s.warnings, s.millis
            );
            for n in &s.notes {
                println!("  note: {n}");
            }
            for i in &s.issues {
                println!("  problem: {i}");
            }
        }
        return Ok(());
    }
    ui::run(cfg)
}
