//! Property tests over many random configurations.

use crate::config::{AsymStyle, Config, Landmass, Layout, StartCity, Tileset};
use crate::mapgen::generate;
use crate::rng::Rng;

fn random_config(rng: &mut Rng, k: u64) -> Config {
    let mut c = Config::default();
    c.randomize(rng);
    c.seed = k * 7919 + 13;
    c.players = 2 + rng.below(9) as u8;
    let sizes = [48u32, 64, 80, 96, 128, 160, 200];
    c.width = *rng.pick(&sizes);
    c.height = if rng.chance(0.6) { c.width } else { *rng.pick(&sizes) };
    c.tileset = Tileset::random(rng);
    c.layout = Layout::random(rng);
    c.asymmetric = rng.chance(0.25);
    c.asym_style = AsymStyle::random(rng);
    c.start_city = if rng.chance(0.6) { StartCity::Nobody } else { StartCity::random(rng) };
    c
}

#[test]
fn many_random_maps_are_valid_and_fair() {
    let mut rng = Rng::new(42);
    let runs = std::env::var("ZONEGEN_FUZZ").ok().and_then(|v| v.parse().ok()).unwrap_or(80);
    for k in 0..runs {
        let cfg = random_config(&mut rng, k);
        let g = generate(&cfg);
        let s = &g.stats;
        let ctx = format!("config #{k}: {}", serde_json::to_string(&g.cfg).unwrap());
        assert_eq!(s.problems, 0, "validator problems {:?}\n{ctx}", s.issues);
        assert_eq!(g.map.map_data.width, cfg.width);
        assert_eq!(g.map.map_data.tiles.len(), (cfg.width * cfg.height) as usize);
        let ccs = g.map.structures.iter().filter(|s| s.name == "A0CommandCentre").count();
        if cfg.base_level != crate::config::BaseLevel::None {
            assert_eq!(ccs, usize::from(cfg.players), "missing HQs\n{ctx}");
        }
        let hover = matches!(cfg.landmass, Landmass::PlayerIslands | Landmass::Archipelago) && !cfg.land_bridges;
        assert!(
            s.scav_outposts - s.harass_camps <= usize::from(cfg.scav_outposts),
            "{} scavenger camps for {} asked\n{ctx}",
            s.scav_outposts - s.harass_camps,
            cfg.scav_outposts
        );
        if !hover {
            assert!(s.connected, "bases not connected\n{ctx}");
            assert!(!s.notes.iter().any(|n| n.contains("A city couldn't")), "city cut off\n{ctx}");
        }
        let reported = s.notes.iter().any(|n| n.contains("didn't fit"));
        if !cfg.asymmetric && s.symmetry != "none" && !reported {
            let min = s.base_oil_by_player.iter().min().unwrap();
            let max = s.base_oil_by_player.iter().max().unwrap();
            assert_eq!(min, max, "unequal base oil {:?}\n{ctx}", s.base_oil_by_player);
        }
    }
}

#[test]
fn same_seed_same_map() {
    let cfg = Config::default();
    let a = generate(&cfg);
    let b = generate(&cfg);
    assert_eq!(a.height, b.height);
    assert_eq!(a.map.structures.len(), b.map.structures.len());
    assert_eq!(a.map.features.len(), b.map.features.len());
}

#[test]
fn saved_archive_loads_back() {
    let cfg = Config { name: "RoundTrip".into(), ..Config::default() };
    let g = generate(&cfg);
    let dir = std::env::temp_dir().join(format!("zonegen-test-{}", std::process::id()));
    let path = dir.join("4c-RoundTrip.wz");
    crate::export::save_map(&g, &path).unwrap();
    let back = wz_maplib::io_wz::load_from_wz_archive(&path).unwrap();
    assert_eq!(back.map_data.width, cfg.width);
    assert_eq!(back.players, cfg.players);
    assert_eq!(back.tileset, "arizona");
    assert_eq!(back.structures.len(), g.map.structures.len());
    assert_eq!(back.features.len(), g.map.features.len());
    assert_eq!(back.droids.len(), g.map.droids.len());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn favoured_player_gets_more_oil() {
    let cfg = Config {
        asymmetric: true,
        favoured: 2,
        fav_oil_bonus: 4,
        others_oil_penalty: 1,
        ..Config::default()
    };
    let g = generate(&cfg);
    let base = &g.stats.base_oil_by_player;
    for (p, n) in base.iter().enumerate() {
        if p != 1 {
            assert!(base[1] > *n, "favoured {base:?}");
        }
    }
}

/// The favoured player's fortress is a square plateau with exactly one way up.
#[test]
fn fortress_has_exactly_one_ramp() {
    use crate::geom::{Frame, v2};
    let mut rng = Rng::new(7);
    let runs = std::env::var("ZONEGEN_FUZZ").ok().and_then(|v| v.parse().ok()).unwrap_or(100u64);
    let mut skipped = 0;
    for k in 0..runs {
        let mut cfg = random_config(&mut rng, k);
        cfg.asymmetric = true;
        cfg.fav_fortress = 1 + (k % 10) as u8;
        cfg.landmass = Landmass::Continent;
        cfg.width = cfg.width.max(80);
        cfg.height = cfg.height.max(80);
        cfg.sanitize();
        let frame = Frame::new(cfg.width, cfg.height);
        let mut srng = Rng::stream(cfg.seed, 1);
        let st = crate::mapgen::layout::make_starts(&cfg, &frame, &mut srng);
        let terr = crate::mapgen::terrain::build_terrain(&cfg, &st);
        if terr.notes.iter().any(|n| n.contains("Too crowded for a fortress")) {
            skipped += 1;
            continue;
        }
        let f = st.favoured.expect("favoured player");
        let w = &terr.world;
        let s = terr.starts[f];
        let half = terr.base_r[f] + 0.5;
        let cheb = |i: usize| {
            let t = v2((i % w.w) as f32 + 0.5, (i / w.w) as f32 + 0.5) - s;
            t.x.abs().max(t.y.abs())
        };
        // Walk from the HQ across the top and its rim.
        let (sx, sy) = w.cell_of(s);
        let start = w.idx(sx, sy);
        let mut seen = vec![false; w.w * w.h];
        let mut stack = vec![start];
        seen[start] = true;
        while let Some(c) = stack.pop() {
            for nb in w.neighbours4(c) {
                if !seen[nb] && w.passable(nb) && cheb(nb) < half {
                    seen[nb] = true;
                    stack.push(nb);
                }
            }
        }
        // Ways off the top: walkable cells outside the square that you can
        // step onto from it, grouped by adjacency.
        let exits: Vec<usize> = (0..seen.len())
            .filter(|&i| !seen[i] && cheb(i) >= half && w.passable(i) && w.neighbours4(i).any(|nb| seen[nb]))
            // The outermost row of tiles is the map edge: it leads nowhere.
            .filter(|&i| i % w.w != 0 && i / w.w != 0 && i % w.w != w.w - 1 && i / w.w != w.h - 1)
            .collect();
        let mut group = vec![usize::MAX; exits.len()];
        let mut groups = 0;
        for a in 0..exits.len() {
            if group[a] != usize::MAX {
                continue;
            }
            group[a] = groups;
            let mut todo = vec![a];
            while let Some(x) = todo.pop() {
                for b in 0..exits.len() {
                    let (p, q) = (exits[x], exits[b]);
                    let near = (p % w.w).abs_diff(q % w.w) <= 1 && (p / w.w).abs_diff(q / w.w) <= 1;
                    if group[b] == usize::MAX && near {
                        group[b] = groups;
                        todo.push(b);
                    }
                }
            }
            groups += 1;
        }
        let ctx = serde_json::to_string(&cfg).unwrap();
        assert_eq!(groups, 1, "fortress of player {f} has {groups} ways up\n{ctx}");
    }
    // Skipping the fortress is only for genuinely crowded maps.
    assert!(skipped * 4 <= runs, "{skipped} of {runs} maps had no room for a fortress");
}

/// Each player's base oil forms one tight group.
#[test]
fn base_oil_is_grouped() {
    let mut rng = Rng::new(11);
    let runs = std::env::var("ZONEGEN_FUZZ").ok().and_then(|v| v.parse().ok()).unwrap_or(60u64);
    let mut cramped = 0;
    for k in 0..runs {
        let cfg = random_config(&mut rng, k);
        if cfg.base_level == crate::config::BaseLevel::None || cfg.base_oil < 2 {
            continue;
        }
        let g = generate(&cfg);
        if g.stats.notes.iter().any(|n| n.contains("base oil(s) didn't fit")) {
            continue;
        }
        if g.stats.notes.iter().any(|n| n.contains("too cramped")) {
            cramped += 1;
            continue;
        }
        for p in 0..i8::try_from(cfg.players).unwrap() {
            // Derricks are only built on a player's own base oil.
            let mine: Vec<(u32, u32)> = g
                .map
                .structures
                .iter()
                .filter(|s| s.name == "A0ResourceExtractor" && s.player == p)
                .map(|s| (s.position.x / 128, s.position.y / 128))
                .collect();
            let base: Vec<&(u32, u32)> = mine.iter().collect();
            if base.len() < 2 {
                continue;
            }
            // Every base oil has a neighbour two tiles away (one-tile gap).
            for a in &base {
                let near = base.iter().any(|b| b != a && a.0.abs_diff(b.0) <= 2 && a.1.abs_diff(b.1) <= 2);
                assert!(near, "player {p} derrick {a:?} is on its own: {base:?}\n{}", serde_json::to_string(&g.cfg).unwrap());
            }
        }
    }
    // Falling back to loose oil should be rare: only very crowded maps.
    assert!(cramped * 10 <= runs, "{cramped} of {runs} maps couldn't group base oil");
}
