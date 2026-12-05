# zonegen2100

A random map generator for [Warzone 2100](https://wz2100.net), with a terminal UI built on
[ratatui](https://ratatui.rs). Change a setting and the preview redraws immediately. Press
`s` and you get a `.wz` map that the game picks up as a skirmish map.

```
cargo run --release
```

Maps are written to `~/.local/share/warzone2100/maps/` by default and named
`<players>c-<name>.wz`. You can change the folder under **Output** in the UI.

## What you can control

| Section     | Settings |
|-------------|----------|
| Map         | name, author, seed, width/height (32-250), 2-10 players, tileset (Arizona / Urban / Rockies), layout/symmetry, base spread |
| Terrain     | presets, relief, hills, hill size, roughness, mountain ranges, plateaus/mesas (with ramps), canyons, terraces, peak/snow cover |
| Water       | landmass (continent, island continent, inland sea, player islands, archipelago), sea level, lakes, rivers, river crossings, land bridges, beaches vs cliffs |
| Bases       | size, buildings (none / basic / advanced), raised bases with 1-3 ramps, paved pads, roads, trucks |
| Oil         | base oil (grouped together in each base), expansion oil, contested centre oil, scattered oil, oil drums |
| Scavengers  | number of camps, size, placement (anywhere, centre, between players, edges, guarding oil), oil per camp |
| Decoration  | trees, boulders/wrecks, ruins/buildings |
| Asymmetry   | favoured player (or random); in place or king-of-the-hill in the centre; bonus oil, a fortress (square cliff-walled plateau with a single ramp), bonus trucks; others lose oil and get scavenger camps next door |

### Fairness

Starts are placed by a symmetry group: an N-fold ring, left/right, top/bottom, four-way,
diagonal or 180° rotation, or no symmetry at all. Terrain noise is sampled through that
group, and every hill, canyon, lake, oil and scav camp is copied to all of its mirror
images, so each start gets the same ground. Map-wide counts such as scattered oil or scav
camps are rounded to the nearest number the symmetry allows. After the terrain is built,
the generator checks that every base can reach every other one over land. Where one
can't, it cuts a ramp or causeway, again mirrored to every image. Island maps with land
bridges turned off are meant to be played with hover units.

## Keys

`↑↓` select · `←→` change (`Shift` = ×5) · `Enter` edit/toggle · `PgUp/PgDn` jump section ·
`r` new seed · `R` surprise me · `s` save · `Tab` preview mode (terrain / height / passability) ·
`o` show/hide objects · `?` help · `q` quit

Settings are remembered between runs in `~/.config/zonegen2100/last.json`.

## Command line

```
zonegen2100 --generate                       # one map using the last settings
zonegen2100 -g -p canyonlands -s 42 --png    # a preset, a fixed seed, plus a PNG preview
zonegen2100 -g -n 10 -o ./maps               # ten maps (seed, seed+1, ...)
zonegen2100 -c settings.json --dump-config   # print the settings as JSON
zonegen2100 --preset list
```

## Map format

Maps are written with `wz-maplib` from
[wzmapeditor](https://github.com/Warzone2100/wzmapeditor). The output is the flat `.wz`
layout (`level.json`, `game.map` v40, `struct.json`/`feature.json`/`droid.json`,
`ttypes.ttp`), which Warzone 2100 4.1 and later can load. Terrain types come from the
game's own `tileTypes.json`, and the textures use the "pure" ground tiles of each tileset.
That means water, cliffs and the ground blending look right in game. Generated maps were
checked by loading them in Warzone 2100 4.7 (headless skirmish).

`wz-maplib` is GPL-2.0-or-later, so binaries built from this project are covered by the
GPL too.
