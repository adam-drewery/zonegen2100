# zonegen2100

A random map generator for [Warzone 2100](https://wz2100.net), with a terminal UI built on
[ratatui](https://ratatui.rs). Change a setting and the preview redraws immediately. Press
`s` and you get a `.wz` map that the game picks up as a skirmish map.

![zonegen2100's terminal UI: settings on the left, a map preview and report on the right](docs/screenshot.svg)

## Download

Linux and Windows builds are on the [Releases page](https://github.com/adam-drewery/zonegen2100/releases).
Unpack the archive and run `zonegen2100` (`zonegen2100.exe` on Windows) in a terminal. On
Windows, Windows Terminal works best. The Linux build is a static binary, so it runs on any
x86-64 distribution.

To build it yourself, install [Rust](https://rustup.rs) and run:

```
cargo run --release
```

Maps are named `<players>c-<name>.wz` and written to Warzone's own maps folder when the
generator can find it:

- Linux: `~/.local/share/warzone2100/maps/`
- Windows: `%APPDATA%\Warzone 2100 Project\Warzone 2100 <version>\maps\` (the newest version)

Otherwise they go to the current folder. You can change the folder under **Output** in the
UI.

## What you can control

| Section     | Settings |
|-------------|----------|
| Map         | name, author, seed, width/height (32-250), 2-10 players, tileset (Arizona / Urban / Rockies), layout/symmetry, base spread |
| Terrain     | presets, relief, hills, hill size, roughness, mountain ranges, plateaus/mesas (with ramps), canyons, terraces, peak/snow cover |
| Water       | landmass (continent, island continent, inland sea, player islands, archipelago), sea level, lakes, rivers, river crossings, land bridges, beaches vs cliffs |
| Cities      | number of towns, size, building density, how ruined; start some/all/just the favoured player in a city; roads linking cities |
| Bases       | size, buildings (none / basic / advanced), raised bases with 1-3 ramps, paved pads, roads between bases, trucks |
| Oil         | base oil (grouped together in each base), expansion oil, contested centre oil, scattered oil, oil drums |
| Scavengers  | number of camps, size, placement (anywhere, centre, between players, edges, guarding oil), oil per camp. Each camp starts with a factory, a power generator and scavenger-owned derricks on its oil (at least one), as on the game's own maps, so scavengers (including Ultimate Scavengers) have an income from the start |
| Decoration  | trees, boulders/wrecks, ruins/buildings |
| Asymmetry   | favoured player (or random); in place or king-of-the-hill in the centre; bonus oil, a fortress (square cliff-walled plateau with a single ramp), bonus trucks; others lose oil and get scavenger camps next door |

### Rivers

Each river runs from a map edge, or out of a lake, to somewhere: another edge, a lake or
the sea, or a new lake that it ends in. Rivers follow valleys and meander. They get
narrower and wider along their length and broaden towards the mouth. Fords are as wide as
the river where they cross it.

### Cities

A city is built from a few overlapping rectangles, so its outline is angular and stepped, with
a street running all the way round it and a grid of streets inside. Block sizes vary a
little. Roads use the tileset's own road pieces: straights, dead ends, T-junctions, and
bends and crossroads where the tileset has them. Arizona and Rockies have no bend or
crossroads tiles. There, city streets are staggered like brickwork so they meet in
T-junctions, and each bend is drawn as a T with a short spur. Tall buildings cluster
downtown. Smaller buildings, huts and gaps take over towards the edge, and the "ruined"
setting swaps standing buildings for wrecks and rubble.

Free-standing cities are mirrored like everything else: each copy is the same layout turned
or flipped to match. Cities are placed before lakes and rivers, which keep out of their way.
A start city wraps a player's base in streets, leaving the base as an open square with a
street round it. Every start city has the same layout. When the favoured player also has a
fortress, their city is built on the fortress top. Roads join the cities (and, with Roads
on, the bases) in a network that prefers straight runs and reuses streets. The generator
makes sure every city can be reached over land.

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

Settings are remembered between runs in `~/.config/zonegen2100/last.json`
(`%APPDATA%\zonegen2100\last.json` on Windows).

## Command line

```
zonegen2100 --generate                       # one map using the last settings
zonegen2100 -g -p canyonlands -s 42 --png    # a preset, a fixed seed, plus a PNG preview
zonegen2100 -g -n 10 -o ./maps               # ten maps (seed, seed+1, ...)
zonegen2100 -c settings.json --dump-config   # print the settings as JSON
zonegen2100 --preset list
zonegen2100 -c docs/screenshot.json --screenshot ui.svg   # a picture of the UI
```

## Builds and releases

GitHub Actions builds and tests every push on Linux and Windows. On `master` it also redraws
`docs/screenshot.svg` from the real UI (using the settings in `docs/screenshot.json`) and
commits it when it has changed, so the picture above stays current.

Every push to `master` that passes the tests is also released automatically, with
Linux and Windows downloads attached. The patch version counts up by itself: v0.1.1, v0.1.2,
and so on. Set the major and minor version in `Cargo.toml` when you want to move on. Changing
it to `0.2.0` makes the next release v0.2.0, then v0.2.1, and so on. The patch number only
lives in the release tags, so nothing gets committed back. `zonegen2100 --version` shows which
build you have.

The packages are `zonegen2100-v<version>-x86_64-unknown-linux-musl.tar.gz` (a static Linux
binary) and `zonegen2100-v<version>-x86_64-pc-windows-msvc.zip`. Running the Release workflow
by hand from the Actions tab builds them without publishing anything, unless you tick
"publish".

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
