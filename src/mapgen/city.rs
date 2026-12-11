//! City layouts: an angular outline made of a few overlapping rectangles,
//! with a street along the outline and a grid of streets inside.
//!
//! A city is laid out in its own *canonical* frame (cells relative to the
//! centre cell) and then turned onto the map by `orient`, the quarter turn
//! or mirror nearest to the symmetry element that made this copy. Copies of
//! one city share a seed, so they come out as rotated or mirrored twins.

use crate::geom::{Mat2, V2, v2};
use crate::rng::Rng;

/// Rectangle of cells in the canonical frame, bounds inclusive.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl Rect {
    fn contains(&self, u: i32, v: i32) -> bool {
        u >= self.x0 && u <= self.x1 && v >= self.y0 && v <= self.y1
    }
    /// Signed distance (in tiles) from a canonical point to the rectangle's
    /// cell area: negative inside.
    fn sdf(&self, p: V2) -> f32 {
        let (cx, cy) = ((self.x0 + self.x1) as f32 * 0.5, (self.y0 + self.y1) as f32 * 0.5);
        let (hx, hy) = ((self.x1 - self.x0) as f32 * 0.5 + 0.5, (self.y1 - self.y0) as f32 * 0.5 + 0.5);
        let dx = (p.x - cx).abs() - hx;
        let dy = (p.y - cy).abs() - hy;
        let out = v2(dx.max(0.0), dy.max(0.0)).len();
        out + dx.max(dy).min(0.0)
    }
    fn touches(&self, o: &Rect) -> bool {
        self.x0 <= o.x1 && o.x0 <= self.x1 && self.y0 <= o.y1 && o.y0 <= self.y1
    }
}

/// A town: a street grid with buildings, either standing on its own or
/// wrapped around a player's start.
#[derive(Debug, Clone)]
pub struct City {
    /// Centre cell.
    pub cx: i32,
    pub cy: i32,
    /// Centre point (tile space).
    pub c: V2,
    /// Bounding radius in tiles.
    pub r: f32,
    /// The player who starts here, if any.
    pub start_of: Option<usize>,
    /// Copies of one city share a seed, so they are laid out alike.
    pub seed: u64,
    /// Half-size of the open square in the middle (the base, for a start
    /// city); 0 for none. A street runs round it.
    pub plaza: i32,
    /// On a fortress top.
    pub on_fortress: bool,
    pub rects: Vec<Rect>,
    /// Street lines across the canonical x and y axes.
    pub xs: Vec<i32>,
    pub ys: Vec<i32>,
    /// Cross streets in every other row of blocks are shifted half a block,
    /// so streets meet in T-junctions instead of crossroads.
    pub stagger: bool,
    /// Canonical → map offsets: (a, b, c, d) with map = (a·u + b·v, c·u + d·v).
    pub orient: [i32; 4],
}

/// Settings for laying out one city.
pub struct Plan {
    /// Target radius: the outline stays inside this.
    pub radius: f32,
    /// Smallest half-size of the open square in the middle (0 for none).
    pub plaza: f32,
    /// Typical tiles between streets.
    pub block: i32,
    pub stagger: bool,
    /// A single rectangle no bigger than this half-size (fortress tops).
    pub square: Option<f32>,
}

/// The quarter turn or mirror closest to a symmetry element.
pub fn nearest_orient(g: Mat2) -> [i32; 4] {
    let cands = [
        [1, 0, 0, 1], [0, -1, 1, 0], [-1, 0, 0, -1], [0, 1, -1, 0],
        [-1, 0, 0, 1], [1, 0, 0, -1], [0, 1, 1, 0], [0, -1, -1, 0],
    ];
    *cands
        .iter()
        .max_by(|p, q| {
            let s = |m: &[i32; 4]| g.a * m[0] as f32 + g.b * m[1] as f32 + g.c * m[2] as f32 + g.d * m[3] as f32;
            s(p).total_cmp(&s(q))
        })
        .expect("candidates")
}

/// Street positions along one axis: outward from the plaza edge (or from
/// the centre), with block widths varying around `block`.
fn lines(rng: &mut Rng, start: i32, block: i32, reach: f32) -> Vec<i32> {
    let mut out = vec![];
    for sign in [-1, 1] {
        let mut p = start;
        if start > 0 || sign < 0 {
            out.push(sign * p);
        }
        while (p as f32) < reach + 1.0 {
            p += block + 1 + rng.below(3) as i32 - 1;
            out.push(sign * p);
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Rectangle bounds snap to street lines so the outline is a street:
/// inwards (`inward`) or to the nearest line.
fn snap_to(ls: &[i32], v: f32, upper: bool, inward: bool) -> Option<i32> {
    if !inward {
        // Onto a street line, or mid-block if that leaves 2 tiles or more
        // either side.
        let near = ls.iter().copied().min_by(|a, b| (*a as f32 - v).abs().total_cmp(&(*b as f32 - v).abs()))?;
        let r = v.round() as i32;
        return Some(if (r - near).abs() < 3 { near } else { r });
    }
    if upper {
        ls.iter().rev().copied().find(|&l| l as f32 <= v)
    } else {
        ls.iter().copied().find(|&l| l as f32 >= v)
    }
}

impl City {
    pub fn layout(c: V2, start_of: Option<usize>, seed: u64, plan: &Plan, orient: [i32; 4]) -> City {
        let mut rng = Rng::stream(seed, 61);
        let cx = c.x.floor() as i32;
        let cy = c.y.floor() as i32;
        let r0 = plan.radius.max(4.0);
        let plaza = if plan.plaza > 0.0 { plan.plaza.ceil() as i32 } else { 0 };
        let reach = plan.square.unwrap_or(r0);
        let xs = lines(&mut rng, plaza, plan.block, reach);
        let ys = lines(&mut rng, plaza, plan.block, reach);
        let mut rects: Vec<Rect> = Vec::new();
        // The innermost ring of blocks, which a start city must keep.
        let min_x = xs.iter().copied().find(|&l| l > plaza).unwrap_or(plaza + plan.block);
        let min_y = ys.iter().copied().find(|&l| l > plaza).unwrap_or(plaza + plan.block);
        let inward = plan.square.is_some();
        // Edges keep clear of the shifted cross streets too.
        let mut xsnap = xs.clone();
        if plan.stagger {
            xsnap.extend(xs.windows(2).map(|p| (p[0] + p[1]).div_euclid(2)));
            xsnap.sort_unstable();
        }
        let snap = |lo_x: f32, hi_x: f32, lo_y: f32, hi_y: f32| -> Option<Rect> {
            let xl = if inward { &xs } else { &xsnap };
            let r = Rect {
                x0: snap_to(xl, lo_x, false, inward)?,
                x1: snap_to(xl, hi_x, true, inward)?,
                y0: snap_to(&ys, lo_y, false, inward)?,
                y1: snap_to(&ys, hi_y, true, inward)?,
            };
            (r.x1 - r.x0 >= 3 && r.y1 - r.y0 >= 3).then_some(r)
        };
        if let Some(half) = plan.square {
            let h = half - 1.0;
            let rect = snap(-h, h, -h, h).unwrap_or(Rect {
                x0: -(h as i32),
                x1: h as i32,
                y0: -(h as i32),
                y1: h as i32,
            });
            rects.push(rect);
        } else {
            // The main block, longer one way than the other.
            let th = rng.range(0.55, 1.0);
            let k = rng.range(0.55, 0.75);
            let (mut a, mut b) = (r0 * k * th.cos(), r0 * k * th.sin());
            if rng.chance(0.5) {
                std::mem::swap(&mut a, &mut b);
            }
            let a = a.max(min_x as f32);
            let b = b.max(min_y as f32);
            let main = snap(-a, a, -b, b).unwrap_or(Rect { x0: -min_x, x1: min_x, y0: -min_y, y1: min_y });
            rects.push(main);
            // Wings stuck onto its sides, reaching a bit beyond the main
            // block even when that had to grow round a big plaza.
            let main_far = v2(main.x0.abs().max(main.x1.abs()) as f32, main.y0.abs().max(main.y1.abs()) as f32).len();
            let r0 = r0.max(main_far * 1.2);
            let wings = 2 + rng.below(3);
            for _ in 0..wings {
                let (ea, eb) = (r0 * rng.range(0.3, 0.6), r0 * rng.range(0.3, 0.6));
                let side = rng.below(4);
                let along = rng.range(-1.0, 1.0);
                let push = rng.range(0.1, 0.8);
                let mut q = match side {
                    0 => v2(a + ea * push, b * along),
                    1 => v2(-a - ea * push, b * along),
                    2 => v2(a * along, b + eb * push),
                    _ => v2(a * along, -b - eb * push),
                };
                let (mut ea, mut eb) = (ea, eb);
                for _ in 0..30 {
                    let far = v2(q.x.abs() + ea, q.y.abs() + eb).len();
                    if far <= r0 * 1.05 {
                        break;
                    }
                    ea *= 0.92;
                    eb *= 0.92;
                    q = q * 0.97;
                }
                if let Some(rect) = snap(q.x - ea, q.x + ea, q.y - eb, q.y + eb)
                    && rects.iter().any(|o| o.touches(&rect))
                    && !rects.iter().any(|o| o.x0 <= rect.x0 && o.x1 >= rect.x1 && o.y0 <= rect.y0 && o.y1 >= rect.y1)
                {
                    rects.push(rect);
                }
            }
        }
        let mut city = City {
            cx,
            cy,
            c: v2(cx as f32 + 0.5, cy as f32 + 0.5),
            r: 0.0,
            start_of,
            seed,
            plaza,
            on_fortress: plan.square.is_some(),
            rects,
            xs,
            ys,
            stagger: plan.stagger,
            orient,
        };
        // A wing's side can line up with a cross street in the next row of
        // blocks; without a crossroads tile, drop such wings.
        while city.stagger && city.rects.len() > 1 && city.has_crossroads() {
            city.rects.pop();
        }
        city.r = city
            .rects
            .iter()
            .flat_map(|q| [(q.x0, q.y0), (q.x1, q.y0), (q.x0, q.y1), (q.x1, q.y1)])
            .map(|(u, v)| v2(u.abs() as f32 + 0.5, v.abs() as f32 + 0.5).len())
            .fold(0.0, f32::max);
        city
    }

    fn has_crossroads(&self) -> bool {
        self.canon_cells().any(|(u, v)| {
            let (x, y) = self.to_map(u, v);
            self.is_street(x, y)
                && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().all(|(dx, dy)| self.is_street(x + dx, y + dy))
        })
    }

    /// Map cell → canonical cell.
    pub fn canon(&self, x: i32, y: i32) -> (i32, i32) {
        let (lx, ly) = (x - self.cx, y - self.cy);
        let [a, b, c, d] = self.orient;
        // The inverse of an orthogonal matrix is its transpose.
        (a * lx + c * ly, b * lx + d * ly)
    }

    /// Canonical cell → map cell.
    pub fn to_map(&self, u: i32, v: i32) -> (i32, i32) {
        let [a, b, c, d] = self.orient;
        (self.cx + a * u + b * v, self.cy + c * u + d * v)
    }

    fn canon_pt(&self, t: V2) -> V2 {
        let (lx, ly) = (t.x - self.cx as f32 - 0.5, t.y - self.cy as f32 - 0.5);
        let [a, b, c, d] = self.orient.map(|k| k as f32);
        v2(a * lx + c * ly, b * lx + d * ly)
    }

    fn inside_canon(&self, u: i32, v: i32) -> bool {
        self.rects.iter().any(|q| q.contains(u, v))
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        let (u, v) = self.canon(x, y);
        self.inside_canon(u, v)
    }

    /// Signed distance in tiles from a point to the city's outline:
    /// negative inside.
    pub fn sdf(&self, t: V2) -> f32 {
        let p = self.canon_pt(t);
        self.rects.iter().map(|q| q.sdf(p)).fold(f32::INFINITY, f32::min)
    }

    /// Inside the open square, grown by `margin` tiles.
    pub fn in_plaza(&self, t: V2, margin: f32) -> bool {
        if self.plaza == 0 {
            return false;
        }
        let p = self.canon_pt(t);
        p.x.abs().max(p.y.abs()) < self.plaza as f32 - 0.5 + margin
    }

    /// Distance from the centre, 1 at the bounding radius: downtown is low.
    pub fn reach(&self, t: V2) -> f32 {
        t.dist(self.c) / self.r.max(1.0)
    }

    /// Is this map cell a street?
    pub fn is_street(&self, x: i32, y: i32) -> bool {
        let (u, v) = self.canon(x, y);
        if !self.inside_canon(u, v) {
            return false;
        }
        let ring = u.abs().max(v.abs());
        if self.plaza > 0 && ring < self.plaza {
            return false;
        }
        // Round the outline.
        for dv in -1..=1 {
            for du in -1..=1 {
                if !self.inside_canon(u + du, v + dv) {
                    return true;
                }
            }
        }
        if self.ys.contains(&v) {
            return true;
        }
        // Which row of blocks is this, counted from the middle one?
        let band = self.ys.iter().filter(|&&l| l < v).count() as i32;
        let mid = self.ys.iter().filter(|&&l| l < 0).count() as i32;
        if self.stagger && (band - mid).rem_euclid(2) == 1 {
            self.xs.windows(2).any(|p| u == (p[0] + p[1]).div_euclid(2))
        } else {
            self.xs.contains(&u)
        }
    }

    /// Each rectangle on the map, as (x0, y0, x1, y1) tile-space edges.
    pub fn map_rects(&self) -> impl Iterator<Item = (f32, f32, f32, f32)> + '_ {
        self.rects.iter().map(|q| {
            let (ax, ay) = self.to_map(q.x0, q.y0);
            let (bx, by) = self.to_map(q.x1, q.y1);
            (ax.min(bx) as f32, ay.min(by) as f32, ax.max(bx) as f32 + 1.0, ay.max(by) as f32 + 1.0)
        })
    }

    /// Bounding box on the map.
    pub fn bounds(&self) -> (f32, f32, f32, f32) {
        self.map_rects().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |b, r| {
            (b.0.min(r.0), b.1.min(r.1), b.2.max(r.2), b.3.max(r.3))
        })
    }

    /// Gap in tiles between two cities' outlines (0 if they overlap).
    pub fn gap(&self, o: &City) -> f32 {
        let mut best = f32::INFINITY;
        for a in self.map_rects() {
            for b in o.map_rects() {
                let dx = (b.0 - a.2).max(a.0 - b.2).max(0.0);
                let dy = (b.1 - a.3).max(a.1 - b.3).max(0.0);
                best = best.min(v2(dx, dy).len());
            }
        }
        best
    }

    /// Canonical cells covering the city, for laying out its contents in
    /// the same order on every copy.
    pub fn canon_cells(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        let x0 = self.rects.iter().map(|q| q.x0).min().unwrap_or(0);
        let x1 = self.rects.iter().map(|q| q.x1).max().unwrap_or(0);
        let y0 = self.rects.iter().map(|q| q.y0).min().unwrap_or(0);
        let y1 = self.rects.iter().map(|q| q.y1).max().unwrap_or(0);
        (y0..=y1).flat_map(move |v| (x0..=x1).map(move |u| (u, v))).filter(|&(u, v)| self.inside_canon(u, v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(stagger: bool, plaza: f32) -> Plan {
        Plan { radius: 16.0, plaza, block: 5, stagger, square: None }
    }

    #[test]
    fn outline_is_angular_and_streets_join_up() {
        for seed in 0..200 {
            for (stagger, plaza) in [(false, 0.0), (true, 0.0), (true, 6.0), (false, 7.0)] {
                let city = City::layout(v2(50.0, 50.0), None, seed, &plan(stagger, plaza), [1, 0, 0, 1]);
                assert!(!city.rects.is_empty());
                assert!(city.r <= 16.0 * 1.2 + 4.0 + plaza * 1.5, "seed {seed}: r {}", city.r);
                // Streets form one connected network.
                let cells: Vec<(i32, i32)> = (0..100)
                    .flat_map(|y| (0..100).map(move |x| (x, y)))
                    .filter(|&(x, y)| city.is_street(x, y))
                    .collect();
                assert!(!cells.is_empty());
                let set: std::collections::HashSet<_> = cells.iter().copied().collect();
                let mut seen = std::collections::HashSet::new();
                let mut stack = vec![cells[0]];
                while let Some((x, y)) = stack.pop() {
                    if !seen.insert((x, y)) {
                        continue;
                    }
                    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        if set.contains(&(x + dx, y + dy)) {
                            stack.push((x + dx, y + dy));
                        }
                    }
                }
                assert_eq!(seen.len(), set.len(), "seed {seed} stagger {stagger} plaza {plaza}: streets split up");
                // No 2x2 blobs of road.
                for &(x, y) in &cells {
                    let blob = [(1, 0), (0, 1), (1, 1)].iter().all(|(dx, dy)| set.contains(&(x + dx, y + dy)));
                    assert!(!blob, "seed {seed} stagger {stagger} plaza {plaza}: 2x2 road at {x},{y}");
                }
                if stagger {
                    // Inside the city, streets only ever meet in Ts.
                    for &(x, y) in &cells {
                        let arms = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().filter(|(dx, dy)| set.contains(&(x + dx, y + dy))).count();
                        assert!(arms < 4, "seed {seed} plaza {plaza}: crossroads at {x},{y}");
                    }
                }
            }
        }
    }

    #[test]
    fn mirrored_copies_match() {
        let p = plan(true, 5.0);
        let a = City::layout(v2(40.0, 40.0), None, 9, &p, [1, 0, 0, 1]);
        let b = City::layout(v2(40.0, 40.0), None, 9, &p, [-1, 0, 0, 1]);
        for y in 0..80 {
            for x in 0..80 {
                assert_eq!(a.is_street(x, y), b.is_street(2 * a.cx - x, y));
            }
        }
    }
}
