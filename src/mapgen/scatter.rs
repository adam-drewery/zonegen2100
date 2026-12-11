//! Symmetric placement helpers.

use crate::geom::{Frame, Symmetry, V2, v2};
use crate::rng::Rng;

/// Stochastic rounding: 2.3 becomes 2 seventy percent of the time and 3
/// thirty percent of the time, so small fractional counts still happen.
pub fn sround(x: f32, rng: &mut Rng) -> usize {
    let x = x.max(0.0);
    let f = x.floor();
    f as usize + usize::from(rng.chance(x - f))
}

/// Place orbits of points (in normalised space) until roughly `target`
/// points exist. For each random sample it also tries the sample projected
/// onto mirror axes (smaller orbit) and the centre (orbit of one), and picks
/// the largest orbit that still fits, so counts that aren't a multiple of the
/// group order are hit as closely as symmetry allows.
///
/// `accept` decides (and usually performs) the placement for one orbit.
pub fn scatter<P: Clone>(
    sym: &Symmetry,
    rng: &mut Rng,
    target: usize,
    merge: f32,
    allow_centre: bool,
    sample: impl FnMut(&mut Rng) -> Option<(V2, P)>,
    accept: impl FnMut(&[V2], &P) -> bool,
) -> usize {
    scatter_impl(sym, rng, target, merge, allow_centre, true, sample, accept)
}

/// Like [`scatter`], but never places more than `target`: when the
/// symmetry can't make the exact number, it places fewer.
pub fn scatter_upto<P: Clone>(
    sym: &Symmetry,
    rng: &mut Rng,
    target: usize,
    merge: f32,
    sample: impl FnMut(&mut Rng) -> Option<(V2, P)>,
    accept: impl FnMut(&[V2], &P) -> bool,
) -> usize {
    scatter_impl(sym, rng, target, merge, true, false, sample, accept)
}

#[allow(clippy::too_many_arguments)]
fn scatter_impl<P: Clone>(
    sym: &Symmetry,
    rng: &mut Rng,
    target: usize,
    merge: f32,
    allow_centre: bool,
    overshoot: bool,
    mut sample: impl FnMut(&mut Rng) -> Option<(V2, P)>,
    mut accept: impl FnMut(&[V2], &P) -> bool,
) -> usize {
    let mut placed = 0;
    let mut centre_used = !allow_centre;
    let attempts = target * 40 + 60;
    for _ in 0..attempts {
        if placed >= target {
            break;
        }
        let remaining = target - placed;
        let Some((q, param)) = sample(rng) else { continue };
        let mut cands = vec![q];
        for g in &sym.group {
            if g.is_identity() {
                continue;
            }
            let m = (q + g.apply(q)) * 0.5;
            if m.len() > 0.04 && cands.iter().all(|c| c.dist(m) > merge) {
                cands.push(m);
            }
        }
        if !centre_used && rng.chance(0.2) {
            cands.push(v2(0.0, 0.0));
        }
        let mut orbits: Vec<(V2, Vec<V2>)> =
            cands.iter().map(|c| (*c, sym.orbit(*c, merge))).collect();
        // Too few left for a full set of copies: the centre is a set of one.
        if !overshoot && !centre_used && orbits.iter().all(|o| o.1.len() > remaining) {
            orbits.push((v2(0.0, 0.0), vec![v2(0.0, 0.0)]));
        }
        orbits.sort_by_key(|o| std::cmp::Reverse(o.1.len()));
        let chosen = match orbits.iter().find(|o| o.1.len() <= remaining) {
            Some(o) => o.clone(),
            None if !overshoot => continue,
            None => {
                let o = orbits.last().cloned().expect("at least one candidate");
                if !rng.chance(remaining as f32 / o.1.len() as f32) {
                    continue;
                }
                o
            }
        };
        if accept(&chosen.1, &param) {
            placed += chosen.1.len();
            if chosen.0.len() < 1e-3 {
                centre_used = true;
            }
        }
    }
    placed
}

/// Images of a tile-space polyline under the group, without duplicates.
pub fn poly_images(frame: &Frame, sym: &Symmetry, pts: &[V2]) -> Vec<Vec<V2>> {
    let mut out: Vec<Vec<V2>> = Vec::new();
    for g in &sym.group {
        let img: Vec<V2> = pts.iter().map(|p| frame.transform(*g, *p)).collect();
        let dup = out.iter().any(|o| {
            o[0].dist(img[0]) < 0.75 && o[o.len() - 1].dist(img[img.len() - 1]) < 0.75
        });
        if !dup {
            out.push(img);
        }
    }
    out
}

/// Images of a tile-space point plus attached points that must move with it
/// (e.g. the rim point where a plateau's ramp starts). Images that land on
/// the same centre are merged and keep the union of their attachments.
pub fn attached_images(
    frame: &Frame,
    sym: &Symmetry,
    centre: V2,
    attached: &[V2],
) -> Vec<(V2, Vec<V2>)> {
    let mut out: Vec<(V2, Vec<V2>)> = Vec::new();
    for g in &sym.group {
        let c = frame.transform(*g, centre);
        let a: Vec<V2> = attached.iter().map(|p| frame.transform(*g, *p)).collect();
        if let Some(existing) = out.iter_mut().find(|(oc, _)| oc.dist(c) < 0.75) {
            for p in a {
                if existing.1.iter().all(|e| e.dist(p) > 0.75) {
                    existing.1.push(p);
                }
            }
        } else {
            out.push((c, a));
        }
    }
    out
}
