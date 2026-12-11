//! Colours for the map preview, shared by the terminal view and PNG export.

use std::path::Path;

use crate::mapgen::{Generated, MarkerKind};
use crate::tileset::{Biome, preview_color};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Terrain,
    Height,
    Passability,
}

impl ViewMode {
    pub fn next(self) -> Self {
        match self {
            ViewMode::Terrain => ViewMode::Height,
            ViewMode::Height => ViewMode::Passability,
            ViewMode::Passability => ViewMode::Terrain,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            ViewMode::Terrain => "terrain",
            ViewMode::Height => "height",
            ViewMode::Passability => "passability",
        }
    }
}

pub const PLAYER_COLORS: [(u8, u8, u8); 10] = [
    (60, 200, 60),
    (240, 160, 30),
    (180, 180, 180),
    (40, 40, 40),
    (220, 40, 40),
    (40, 110, 240),
    (230, 60, 230),
    (40, 220, 220),
    (250, 240, 60),
    (150, 60, 230),
];

pub fn player_rgb(p: usize) -> (u8, u8, u8) {
    PLAYER_COLORS[p % PLAYER_COLORS.len()]
}

fn shade(c: (u8, u8, u8), k: f32) -> (u8, u8, u8) {
    let f = |v: u8| (f32::from(v) * k).clamp(0.0, 255.0) as u8;
    (f(c.0), f(c.1), f(c.2))
}

/// Colour of one tile.
pub fn tile_rgb(g: &Generated, x: usize, y: usize, mode: ViewMode) -> (u8, u8, u8) {
    let i = y * g.w + x;
    let hv = |x: usize, y: usize| g.height[y.min(g.h - 1) * g.w + x.min(g.w - 1)];
    let b = g.biome[i];
    match mode {
        ViewMode::Terrain => {
            let base = preview_color(g.cfg.tileset, b);
            if b == Biome::Water {
                let depth = (40.0 - hv(x, y)).max(0.0);
                return shade(base, 1.1 - (depth / 60.0).min(0.45));
            }
            // Light from the top-left.
            let dx = hv(x + 1, y) - hv(x.saturating_sub(1), y);
            let dy = hv(x, y + 1) - hv(x, y.saturating_sub(1));
            let lambert = (1.0 - (dx + dy) / 180.0).clamp(0.55, 1.35);
            let height_k = 0.85 + hv(x, y) / 510.0 * 0.35;
            shade(base, lambert * height_k)
        }
        ViewMode::Height => {
            if b == Biome::Water {
                return (30, 60, 140);
            }
            let v = (hv(x, y) / 510.0).clamp(0.0, 1.0);
            let c = (40.0 + v * 215.0) as u8;
            (c, c, c)
        }
        ViewMode::Passability => match b {
            Biome::Water => (30, 70, 170),
            Biome::Cliff | Biome::HighCliff => (200, 50, 40),
            Biome::Pad | Biome::Road | Biome::City => (120, 120, 140),
            _ => (70, 150, 70),
        },
    }
}

pub fn marker_rgb(kind: MarkerKind, player: Option<usize>) -> (u8, u8, u8) {
    match kind {
        MarkerKind::Start | MarkerKind::BaseStructure | MarkerKind::Truck => {
            player.map_or((255, 255, 255), player_rgb)
        }
        MarkerKind::Oil => (20, 20, 20),
        MarkerKind::Derrick => (255, 220, 0),
        MarkerKind::ScavStructure => (200, 30, 30),
        MarkerKind::Tree => (25, 90, 25),
        MarkerKind::Boulder => (90, 85, 80),
        MarkerKind::Ruin => (110, 90, 70),
        MarkerKind::Building => (235, 230, 215),
        MarkerKind::Drum => (230, 120, 20),
    }
}

/// Write a preview image, `scale` pixels per tile.
pub fn write_png(g: &Generated, path: &Path, scale: usize, mode: ViewMode) -> Result<(), String> {
    let (w, h) = (g.w * scale, g.h * scale);
    let mut px = vec![0u8; w * h * 3];
    let put = |x: usize, y: usize, c: (u8, u8, u8), px: &mut Vec<u8>| {
        if x < w && y < h {
            let o = (y * w + x) * 3;
            px[o] = c.0;
            px[o + 1] = c.1;
            px[o + 2] = c.2;
        }
    };
    for ty in 0..g.h {
        for tx in 0..g.w {
            let c = tile_rgb(g, tx, ty, mode);
            for sy in 0..scale {
                for sx in 0..scale {
                    put(tx * scale + sx, ty * scale + sy, c, &mut px);
                }
            }
        }
    }
    for m in &g.markers {
        let (size, ring) = match m.kind {
            MarkerKind::Start => (scale * 3, true),
            MarkerKind::Oil | MarkerKind::Derrick => (scale.max(3), true),
            MarkerKind::Tree | MarkerKind::Boulder => ((scale / 2).max(1), false),
            _ => (scale.max(2), false),
        };
        let cx = (m.x * scale as f32) as i64;
        let cy = (m.y * scale as f32) as i64;
        let r = size as i64 / 2;
        for dy in -r..=r {
            for dx in -r..=r {
                let edge = dx.abs() == r || dy.abs() == r;
                let c = if ring && edge { (0, 0, 0) } else { marker_rgb(m.kind, m.player) };
                let (x, y) = (cx + dx, cy + dy);
                if x >= 0 && y >= 0 {
                    put(x as usize, y as usize, c, &mut px);
                }
            }
        }
    }
    std::fs::write(path, encode_png(w, h, &px)).map_err(|e| format!("{}: {e}", path.display()))
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

/// Minimal PNG encoder using uncompressed (stored) deflate blocks.
fn encode_png(w: usize, h: usize, rgb: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity((w * 3 + 1) * h);
    for y in 0..h {
        raw.push(0);
        raw.extend_from_slice(&rgb[y * w * 3..(y + 1) * w * 3]);
    }
    let mut z = vec![0x78, 0x01];
    let chunks: Vec<&[u8]> = raw.chunks(65_535).collect();
    for (k, blk) in chunks.iter().enumerate() {
        z.push(u8::from(k + 1 == chunks.len()));
        let len = blk.len() as u16;
        z.extend_from_slice(&len.to_le_bytes());
        z.extend_from_slice(&(!len).to_le_bytes());
        z.extend_from_slice(blk);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &v in &raw {
        a = (a + u32::from(v)) % 65_521;
        b = (b + a) % 65_521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());

    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        out.extend_from_slice(&body);
        out.extend_from_slice(&crc32(&body).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}
