use crossbeam_channel::{Receiver, bounded};
use rand::{SeedableRng, rngs::SmallRng, seq::SliceRandom};
use serde::{Deserialize, Serialize};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum Mode {
    Uniform,
    Masonry,
    #[default]
    Smart,
}

// Normalized edges keep splits, merges and free dividers intact across resizes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Area {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}
impl Default for Area {
    fn default() -> Self {
        Self {
            left: 0.,
            top: 0.,
            right: 1.,
            bottom: 1.,
        }
    }
}
impl Area {
    pub fn width(self) -> f32 {
        self.right - self.left
    }
    pub fn height(self) -> f32 {
        self.bottom - self.top
    }
    pub fn size(self) -> f32 {
        self.width() * self.height()
    }
    pub fn flip(self) -> Self {
        Self {
            left: self.top,
            top: self.left,
            right: self.bottom,
            bottom: self.right,
        }
    }
    pub fn union(self, b: Self) -> Self {
        Self {
            left: self.left.min(b.left),
            right: self.right.max(b.right),
            top: self.top.min(b.top),
            bottom: self.bottom.max(b.bottom),
        }
    }
    pub fn touches(self, b: Self) -> bool {
        let edge = |a: Self, b: Self| {
            (a.right == b.left || a.left == b.right) && a.top < b.bottom && a.bottom > b.top
        };
        edge(self, b) || edge(self.flip(), b.flip())
    }
    pub fn inside(self, parent: Self) -> Self {
        Self {
            left: parent.left + self.left * parent.width(),
            right: parent.left + self.right * parent.width(),
            top: parent.top + self.top * parent.height(),
            bottom: parent.top + self.bottom * parent.height(),
        }
    }
    pub fn relative(self, parent: Self) -> Self {
        Self {
            left: (self.left - parent.left) / parent.width(),
            right: (self.right - parent.left) / parent.width(),
            top: (self.top - parent.top) / parent.height(),
            bottom: (self.bottom - parent.top) / parent.height(),
        }
    }
    pub fn valid(self) -> bool {
        self.left >= 0.
            && self.right <= 1.
            && self.top >= 0.
            && self.bottom <= 1.
            && self.width() > 0.
            && self.height() > 0.
    }
}

pub fn uniform(n: usize, [w, h]: [f32; 2], gap: f32) -> Vec<Area> {
    let score = |cols: usize| {
        let rows = n.div_ceil(cols);
        let aspect =
            ((w + gap) / cols as f32 - gap).max(1.) / ((h + gap) / rows as f32 - gap).max(1.);
        aspect.ln().abs() + (cols * rows - n) as f32 * 0.35
    };
    let cols = (1..=12.min(n))
        .min_by(|a, b| score(*a).total_cmp(&score(*b)))
        .unwrap_or(1);
    let rows = n.div_ceil(cols);
    (0..n)
        .map(|i| Area {
            left: (i % cols) as f32 / cols as f32,
            top: (i / cols) as f32 / rows as f32,
            right: (i % cols + 1) as f32 / cols as f32,
            bottom: (i / cols + 1) as f32 / rows as f32,
        })
        .collect()
}

pub fn visibility(a: Area, [w, h]: [f32; 2], gap: f32, aspect: f32) -> f32 {
    let ratio =
        (a.width() * (w + gap) - gap).max(1.) / (a.height() * (h + gap) - gap).max(1.) / aspect;
    ratio.min(1. / ratio)
}

// Each band has a common height. Solve for that height from its file ratios,
// then scale the bands together to cover the viewport without rounding gaps.
fn bands(
    order: &[usize],
    aspects: &[f32],
    [w, h]: [f32; 2],
    gap: f32,
    count: usize,
    transpose: bool,
) -> Vec<Area> {
    let w = if transpose { h } else { w };
    let ratio = |i: usize| {
        if transpose {
            1. / aspects[i]
        } else {
            aspects[i]
        }
    };
    let mut sum: f32 = order.iter().map(|&i| ratio(i)).sum();
    let mut groups = Vec::with_capacity(count);
    let mut rest = order;
    let mut height = 0.;
    for k in (1..=count).rev() {
        let target = sum / k as f32;
        let mut total = ratio(rest[0]);
        let mut len = 1;
        while len <= rest.len() - k && (k == 1 || total + ratio(rest[len]) * 0.5 < target) {
            total += ratio(rest[len]);
            len += 1;
        }
        let band = (w - (len - 1) as f32 * gap).max(1.) / total + gap;
        groups.push((&rest[..len], band, total));
        height += band;
        rest = &rest[len..];
        sum -= total;
    }
    let mut areas = vec![Area::default(); order.len()];
    let mut y = 0.;
    for (j, (indices, band, total)) in groups.into_iter().enumerate() {
        let bottom = if j + 1 == count {
            1.
        } else {
            y + band / height
        };
        let mut x = 0.;
        for (k, &i) in indices.iter().enumerate() {
            let width = (ratio(i) / total * (w - gap * (indices.len() - 1) as f32).max(1.) + gap)
                / (w + gap);
            let right = if k + 1 == indices.len() {
                1.
            } else {
                x + width
            };
            let area = Area {
                left: x,
                top: y,
                right,
                bottom,
            };
            areas[i] = if transpose { area.flip() } else { area };
            x = right;
        }
        y = bottom;
    }
    areas
}

#[derive(Clone)]
pub struct Plan {
    pub aspects: Vec<f32>,
    pub viewport: [f32; 2],
    pub gap: f32,
    pub previous: Vec<Area>,
}
impl Plan {
    // Keep every T junction connected while tuning the selected layout.
    // A move must improve the crop score without increasing the total loss.
    fn refine(&self, mut areas: Vec<Area>, cancel: &AtomicBool) -> Vec<Area> {
        let mut score = self.score(&areas);
        for step in [0.02, 0.01, 0.005, 0.0025] {
            for i in 0..areas.len() {
                if cancel.load(Ordering::Relaxed) {
                    return vec![];
                }
                for horizontal in [false, true] {
                    let axis = usize::from(horizontal);
                    let edge = if horizontal {
                        areas[i].bottom
                    } else {
                        areas[i].right
                    };
                    if edge >= 1. {
                        continue;
                    }
                    let min = (32. + self.gap) / (self.viewport[axis] + self.gap).max(1.);
                    for delta in [-step, step] {
                        let moved = resize(&areas, i, horizontal, delta, min, 0.);
                        let candidate = self.score(&moved);
                        if candidate < score && candidate.3 <= score.3 {
                            score = candidate;
                            areas = moved;
                            break;
                        }
                    }
                }
            }
        }
        areas
    }

    fn complete(&self) -> bool {
        let areas = &self.previous;
        areas.len() == self.aspects.len()
            && (areas.iter().map(|a| a.size()).sum::<f32>() - 1.).abs() < 0.0001
            && areas.iter().enumerate().all(|(i, a)| {
                a.valid()
                    && areas[..i].iter().all(|b| {
                        a.right <= b.left
                            || b.right <= a.left
                            || a.bottom <= b.top
                            || b.bottom <= a.top
                    })
            })
    }

    // A new band arrangement can move every file. Prefer the current grid
    // or a local adjustment when the visibility gain would be small.
    fn stable(&self, global: Vec<Area>, cancel: &AtomicBool) -> Vec<Area> {
        if global.is_empty() || !self.complete() {
            return global;
        }
        let local = self.refine(self.previous.clone(), cancel);
        if local.is_empty() {
            return local;
        }
        let near = |a: &[Area], b: &[Area]| {
            let old = self.score(a);
            let new = self.score(b);
            let loss = |areas: &[Area]| {
                areas
                    .iter()
                    .zip(&self.aspects)
                    .map(|(&area, &aspect)| 1. - visibility(area, self.viewport, self.gap, aspect))
                    .sum::<f32>()
            };
            old.0 <= new.0
                && old.1 <= new.1
                && old.2 <= new.2 + 0.03
                && loss(a) <= loss(b) + 0.01 * a.len() as f32
        };
        if near(&self.previous, &global) && near(&self.previous, &local) {
            self.previous.clone()
        } else if near(&local, &global) {
            local
        } else {
            global
        }
    }
    fn score(&self, areas: &[Area]) -> (u32, u32, f32, f32) {
        let mut result = (0, 0, 0_f32, 0.);
        for (i, &area) in areas.iter().enumerate() {
            let v = visibility(area, self.viewport, self.gap, self.aspects[i]);
            result.0 += u32::from(v < 0.6);
            result.1 += u32::from(v < 0.7);
            result.2 = result.2.max(1. - v);
            result.3 += 1. - v + 0.04 * (area.size() * areas.len() as f32 - 1.).abs();
            if let Some(old) = self.previous.get(i) {
                result.3 += 0.1 * ((area.left - old.left).abs() + (area.top - old.top).abs());
            }
        }
        result
    }
    pub fn solve(&self, cancel: &AtomicBool) -> Vec<Area> {
        let n = self.aspects.len();
        if n < 2 {
            return vec![Area::default(); n];
        }
        let mut order: Vec<_> = (0..n).collect();
        let mut best = self.previous.clone();
        let mut score = if self.complete() {
            self.score(&best)
        } else {
            (u32::MAX, 0, 0., 0.)
        };
        let mut rng = SmallRng::seed_from_u64(42);
        for iteration in 0..128 {
            if cancel.load(Ordering::Relaxed) {
                return Vec::new();
            }
            if iteration == 1 {
                order.sort_by(|&a, &b| self.aspects[a].total_cmp(&self.aspects[b]))
            }
            if iteration > 1 {
                order.shuffle(&mut rng)
            }
            for flip in [false, true] {
                for count in 1..=n.min(16) {
                    let areas = bands(&order, &self.aspects, self.viewport, self.gap, count, flip);
                    if !areas.iter().all(|r| r.valid()) {
                        continue;
                    }
                    let candidate = self.score(&areas);
                    if candidate < score {
                        score = candidate;
                        best = areas;
                    }
                }
            }
        }
        self.refine(best, cancel)
    }
}

pub struct Job {
    cancel: Arc<AtomicBool>,
    pub result: Receiver<Vec<Area>>,
}
impl Job {
    pub fn start(plan: Plan, stable: bool) -> Self {
        let (tx, result) = bounded(1);
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        std::thread::spawn(move || {
            let areas = plan.solve(&flag);
            let areas = if stable {
                plan.stable(areas, &flag)
            } else {
                areas
            };
            if !flag.load(Ordering::Relaxed) {
                let _ = tx.send(areas);
            }
        });
        Self { cancel, result }
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

// Follow overlapping edges through T junctions. Corner contact alone is excluded.
pub fn resize(
    input: &[Area],
    index: usize,
    horizontal: bool,
    offset: f32,
    min: f32,
    tolerance: f32,
) -> Vec<Area> {
    let mut rects = input.to_vec();
    if horizontal {
        rects.iter_mut().for_each(|r| *r = r.flip())
    }
    let a = rects[index];
    let line = a.right;
    let (mut lo, mut hi) = (a.top, a.bottom);
    loop {
        let old = (lo, hi);
        for r in &rects {
            if (r.left == line || r.right == line) && r.top < hi && r.bottom > lo {
                lo = lo.min(r.top);
                hi = hi.max(r.bottom);
            }
        }
        if old == (lo, hi) {
            break;
        }
    }
    let member = |r: &Area| (r.left == line || r.right == line) && r.top < hi && r.bottom > lo;
    let (mut from, mut to) = (0_f32, 1_f32);
    let mut guides = vec![0.25, 1. / 3., 0.5, 2. / 3., 0.75];
    for r in &rects {
        if !member(r) {
            guides.extend([r.left, r.right]);
            continue;
        }
        if r.right == line {
            from = from.max(line.min(r.left + min))
        } else {
            to = to.min(line.max(r.right - min))
        }
    }
    let pos = line + offset;
    let value = guides
        .into_iter()
        .filter(|v| *v >= from && *v <= to && *v > 0. && *v < 1. && (*v - pos).abs() <= tolerance)
        .min_by(|a, b| (a - pos).abs().total_cmp(&(b - pos).abs()))
        .unwrap_or(pos.clamp(from, to));
    for r in &mut rects {
        if member(r) {
            if r.right == line {
                r.right = value
            } else {
                r.left = value
            }
        }
        if horizontal {
            *r = r.flip()
        }
    }
    rects
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn divider_tuning_and_stability_keep_small_changes_local() {
        let cancel = AtomicBool::new(false);
        let mut plan = Plan {
            viewport: [800., 400.],
            gap: 0.,
            aspects: vec![1.005, 0.995],
            previous: uniform(2, [800., 400.], 0.),
        };
        assert_eq!(plan.stable(plan.solve(&cancel), &cancel), plan.previous);
        plan.aspects = vec![1.07, 0.93];
        let local = plan.refine(plan.previous.clone(), &cancel);
        assert_eq!(local[0].right, local[1].left);
        assert!(plan.score(&local).2 < 0.001);
        assert_eq!(plan.stable(plan.solve(&cancel), &cancel), local);
        plan.aspects = vec![1.6, 0.4];
        let moved = plan.stable(plan.solve(&cancel), &cancel);
        assert!(plan.score(&moved).2 < 0.001);
        assert!(plan.solve(&AtomicBool::new(true)).is_empty());
    }

    #[test]
    fn equal_total_area_does_not_hide_overlaps_and_holes() {
        let mut previous = uniform(2, [800., 400.], 0.);
        previous[1] = previous[0];
        let plan = Plan {
            viewport: [800., 400.],
            gap: 0.,
            aspects: vec![1., 1.],
            previous,
        };
        assert!(!plan.complete());
        let solved = plan.solve(&AtomicBool::new(false));
        assert!(solved[0].touches(solved[1]));
    }
}
