//! The mutable map state shared by the generator stages, plus grid
//! algorithms: passability, connected components, pathfinding and distance
//! transforms.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

use crate::geom::{Frame, V2, v2};
use crate::tileset::Biome;

/// Heights are in game units (0..=510).
pub const MAX_H: f32 = 510.0;
/// Sea level.
pub const SEA: f32 = 40.0;
/// A cell whose corners differ by more than this becomes impassable cliff.
pub const CLIFF: f32 = 72.0;

pub const OCC_OBJ: u8 = 1;
/// Must stay free of any object (walkways, ramps, roads, oil aprons).
pub const OCC_CLEAR: u8 = 2;
/// Structures and oil may go here but not decoration.
pub const OCC_NO_DECOR: u8 = 4;

#[derive(Debug, Clone)]
pub struct World {
    pub w: usize,
    pub h: usize,
    pub frame: Frame,
    /// Vertex heights; vertex (x, y) is the top-left corner of cell (x, y).
    pub height: Vec<f32>,
    pub water: Vec<bool>,
    pub cliff: Vec<bool>,
    pub occ: Vec<u8>,
    pub pad: Vec<bool>,
    pub road: Vec<bool>,
    /// Inside a city (streets, plazas and building lots).
    pub city: Vec<bool>,
    pub biome: Vec<Biome>,
    pub texture: Vec<u16>,
}

impl World {
    pub fn new(w: usize, h: usize) -> Self {
        let n = w * h;
        Self {
            w,
            h,
            frame: Frame::new(w as u32, h as u32),
            height: vec![0.0; n],
            water: vec![false; n],
            cliff: vec![false; n],
            occ: vec![0; n],
            pad: vec![false; n],
            road: vec![false; n],
            city: vec![false; n],
            biome: vec![Biome::Low; n],
            texture: vec![0; n],
        }
    }

    pub fn idx(&self, x: usize, y: usize) -> usize {
        y * self.w + x
    }

    pub fn in_bounds(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h
    }

    /// Height at a vertex, clamped to the map.
    pub fn vh(&self, x: i32, y: i32) -> f32 {
        let x = x.clamp(0, self.w as i32 - 1) as usize;
        let y = y.clamp(0, self.h as i32 - 1) as usize;
        self.height[y * self.w + x]
    }

    pub fn corners(&self, x: usize, y: usize) -> [f32; 4] {
        let (x, y) = (x as i32, y as i32);
        [self.vh(x, y), self.vh(x + 1, y), self.vh(x, y + 1), self.vh(x + 1, y + 1)]
    }

    pub fn slope(&self, x: usize, y: usize) -> f32 {
        let c = self.corners(x, y);
        let mx = c.iter().copied().fold(f32::MIN, f32::max);
        let mn = c.iter().copied().fold(f32::MAX, f32::min);
        mx - mn
    }

    pub fn cell_height(&self, x: usize, y: usize) -> f32 {
        self.corners(x, y).iter().sum::<f32>() / 4.0
    }

    pub fn classify(&mut self) {
        for y in 0..self.h {
            for x in 0..self.w {
                let i = self.idx(x, y);
                self.cliff[i] = !self.water[i] && self.slope(x, y) > CLIFF;
            }
        }
    }

    pub fn passable(&self, i: usize) -> bool {
        !self.water[i] && !self.cliff[i]
    }

    /// Cell containing a tile-space point, clamped to the map.
    pub fn cell_of(&self, p: V2) -> (usize, usize) {
        (
            (p.x.floor().max(0.0) as usize).min(self.w - 1),
            (p.y.floor().max(0.0) as usize).min(self.h - 1),
        )
    }

    /// 4-connected components of passable cells. Impassable cells get `u32::MAX`.
    pub fn components(&self) -> Vec<u32> {
        let mut comp = vec![u32::MAX; self.w * self.h];
        let mut next = 0;
        let mut queue = VecDeque::new();
        for start in 0..comp.len() {
            if comp[start] != u32::MAX || !self.passable(start) {
                continue;
            }
            comp[start] = next;
            queue.push_back(start);
            while let Some(i) = queue.pop_front() {
                for j in self.neighbours4(i) {
                    if comp[j] == u32::MAX && self.passable(j) {
                        comp[j] = next;
                        queue.push_back(j);
                    }
                }
            }
            next += 1;
        }
        comp
    }

    pub fn neighbours4(&self, i: usize) -> impl Iterator<Item = usize> + use<> {
        let (w, h) = (self.w, self.h);
        let (x, y) = (i % w, i / w);
        let mut out = [usize::MAX; 4];
        if x > 0 {
            out[0] = i - 1;
        }
        if x + 1 < w {
            out[1] = i + 1;
        }
        if y > 0 {
            out[2] = i - w;
        }
        if y + 1 < h {
            out[3] = i + w;
        }
        out.into_iter().filter(|&j| j != usize::MAX)
    }

    /// Cheapest 4-connected route between two cells. `cost` returns `None`
    /// for cells that may not be entered.
    pub fn route(
        &self,
        from: usize,
        to: usize,
        cost: impl Fn(usize) -> Option<f32>,
    ) -> Option<Vec<usize>> {
        let n = self.w * self.h;
        let mut dist = vec![f32::INFINITY; n];
        let mut prev = vec![usize::MAX; n];
        let mut heap = BinaryHeap::new();
        dist[from] = 0.0;
        heap.push(Reverse((OrdF32(0.0), from)));
        let goal = v2((to % self.w) as f32, (to / self.w) as f32);
        while let Some(Reverse((OrdF32(_), i))) = heap.pop() {
            if i == to {
                break;
            }
            let d = dist[i];
            for j in self.neighbours4(i) {
                let Some(c) = cost(j) else { continue };
                let nd = d + c;
                if nd < dist[j] {
                    dist[j] = nd;
                    prev[j] = i;
                    // A* with an admissible heuristic (every step costs >= 1).
                    let pj = v2((j % self.w) as f32, (j / self.w) as f32);
                    let hcost = (pj.x - goal.x).abs() + (pj.y - goal.y).abs();
                    heap.push(Reverse((OrdF32(nd + hcost), j)));
                }
            }
        }
        if !dist[to].is_finite() {
            return None;
        }
        let mut path = vec![to];
        let mut cur = to;
        while cur != from {
            cur = prev[cur];
            path.push(cur);
        }
        path.reverse();
        Some(path)
    }

    /// Distance (in tiles, chamfer approximation) from every cell to the
    /// nearest cell where `src` is true.
    pub fn distance_to(&self, src: impl Fn(usize) -> bool) -> Vec<f32> {
        let (w, h) = (self.w, self.h);
        let mut d = vec![f32::INFINITY; w * h];
        for (i, v) in d.iter_mut().enumerate() {
            if src(i) {
                *v = 0.0;
            }
        }
        const D1: f32 = 1.0;
        const D2: f32 = std::f32::consts::SQRT_2;
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let mut v = d[i];
                if x > 0 {
                    v = v.min(d[i - 1] + D1);
                }
                if y > 0 {
                    v = v.min(d[i - w] + D1);
                    if x > 0 {
                        v = v.min(d[i - w - 1] + D2);
                    }
                    if x + 1 < w {
                        v = v.min(d[i - w + 1] + D2);
                    }
                }
                d[i] = v;
            }
        }
        for y in (0..h).rev() {
            for x in (0..w).rev() {
                let i = y * w + x;
                let mut v = d[i];
                if x + 1 < w {
                    v = v.min(d[i + 1] + D1);
                }
                if y + 1 < h {
                    v = v.min(d[i + w] + D1);
                    if x + 1 < w {
                        v = v.min(d[i + w + 1] + D2);
                    }
                    if x > 0 {
                        v = v.min(d[i + w - 1] + D2);
                    }
                }
                d[i] = v;
            }
        }
        d
    }

    /// Distance for a vertex: the minimum over the (up to) four cells that
    /// share it.
    pub fn vertex_value(&self, cells: &[f32], x: usize, y: usize) -> f32 {
        let mut v = f32::INFINITY;
        for (dx, dy) in [(0, 0), (-1, 0), (0, -1), (-1, -1)] {
            let cx = x as i32 + dx;
            let cy = y as i32 + dy;
            if self.in_bounds(cx, cy) {
                v = v.min(cells[cy as usize * self.w + cx as usize]);
            }
        }
        v
    }

    /// Flatten the vertices under a footprint to their mean height.
    pub fn flatten(&mut self, x: usize, y: usize, fw: usize, fh: usize) {
        let mut sum = 0.0;
        let mut n = 0.0;
        for vy in y..=(y + fh).min(self.h - 1) {
            for vx in x..=(x + fw).min(self.w - 1) {
                sum += self.height[vy * self.w + vx];
                n += 1.0;
            }
        }
        let avg = sum / n;
        for vy in y..=(y + fh).min(self.h - 1) {
            for vx in x..=(x + fw).min(self.w - 1) {
                self.height[vy * self.w + vx] = avg;
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct OrdF32(f32);
impl Eq for OrdF32 {}
impl PartialOrd for OrdF32 {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for OrdF32 {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}
