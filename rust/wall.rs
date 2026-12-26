use crate::layout::{Area, Mode, uniform};
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Default)]
pub enum Kind {
    #[default]
    Mixed,
    Image,
    Video,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Default)]
pub enum Play {
    Static,
    #[default]
    Slideshow,
    Dynamic,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Default)]
pub enum Shape {
    #[default]
    Any,
    Landscape,
    Portrait,
    Square,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Default)]
pub enum Save {
    #[default]
    Layout,
    Exact,
    Template,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    pub layout: Mode,
    pub play: Play,
    pub filter: Kind,
    pub gap: f32,
    pub seconds: f32,
    pub fit: bool,
    pub redraw: bool,
    pub snap: bool,
    pub watch: bool,
    pub recursive: bool,
    pub hover: bool,
    pub audio_focus: bool,
    pub favourites: bool,
    pub random_start: bool,
    pub video_loop: bool,
    pub limit: usize,
    pub target: Option<usize>,
    pub match_shape: bool,
    #[serde(default = "enabled")]
    pub preload: bool,
    #[serde(default = "enabled")]
    pub proxies: bool,
    #[serde(default = "enabled")]
    pub smart_shuffle: bool,
    #[serde(default)]
    pub mix_folders: bool,
    #[serde(default)]
    pub folder_weights: Vec<u8>,
    #[serde(default = "default_fade")]
    pub crossfade_ms: u16,
}
fn default_fade() -> u16 {
    400
}
fn enabled() -> bool {
    true
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            layout: Mode::default(),
            play: Play::Slideshow,
            filter: Kind::Mixed,
            gap: 2.,
            seconds: 10.,
            fit: false,
            redraw: false,
            snap: false,
            watch: true,
            recursive: false,
            hover: true,
            audio_focus: true,
            favourites: false,
            random_start: false,
            video_loop: false,
            limit: 48,
            target: None,
            match_shape: true,
            preload: true,
            proxies: true,
            smart_shuffle: true,
            mix_folders: false,
            folder_weights: vec![],
            crossfade_ms: default_fade(),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Crop {
    pub zoom: f32,
    pub x: f32,
    pub y: f32,
    pub fit: Option<bool>,
}
impl Default for Crop {
    fn default() -> Self {
        Self {
            zoom: 1.,
            x: 0.5,
            y: 0.5,
            fit: None,
        }
    }
}
impl Crop {
    pub fn bounds(&self, w: f32, h: f32, aspect: f32, fit: bool) -> [f32; 4] {
        let height = if self.fit.unwrap_or(fit) {
            h.min(w / aspect)
        } else {
            h.max(w / aspect)
        } * self.zoom;
        let width = height * aspect;
        [(w - width) * self.x, (h - height) * self.y, width, height]
    }
    pub fn zoom_at(&mut self, frame: [f32; 2], bounds: [f32; 4], pointer: [f32; 2], scale: f32) {
        let zoom = (self.zoom * scale).clamp(1., 6.);
        let ratio = zoom / self.zoom;
        for (i, p) in [&mut self.x, &mut self.y].into_iter().enumerate() {
            let span = frame[i] - bounds[i + 2] * ratio;
            if span.abs() > 0.01 {
                *p = ((pointer[i] - (pointer[i] - bounds[i]) * ratio) / span).clamp(0., 1.)
            }
        }
        self.zoom = zoom;
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Playback {
    pub time: f32,
    pub speed: f32,
    pub muted: bool,
    pub paused: bool,
    pub start: f32,
    pub end: f32,
}
impl Default for Playback {
    fn default() -> Self {
        Self {
            time: 0.,
            speed: 1.,
            muted: true,
            paused: false,
            start: 0.,
            end: 0.,
        }
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Rules {
    pub source: Option<PathBuf>,
    pub kind: Kind,
    pub inherit: bool,
    pub shape: Shape,
    pub favourites: bool,
    pub seconds: u32,
    pub remember: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Tile {
    pub area: Area,
    pub file: Option<PathBuf>,
    pub locked: bool,
    pub crop: Crop,
    pub video: Playback,
    pub rules: Rules,
    pub frames: VecDeque<(PathBuf, Crop)>,
    pub children: Vec<Tile>,
    #[serde(skip)]
    pub back: VecDeque<PathBuf>,
    #[serde(skip)]
    pub forward: Vec<PathBuf>,
    #[serde(skip)]
    pub elapsed: f32,
}
impl Default for Tile {
    fn default() -> Self {
        Self {
            area: Area::default(),
            file: None,
            locked: false,
            crop: Crop::default(),
            video: Playback::default(),
            rules: Rules {
                inherit: true,
                ..Default::default()
            },
            frames: VecDeque::new(),
            children: vec![],
            back: VecDeque::new(),
            forward: vec![],
            elapsed: 0.,
        }
    }
}
impl Tile {
    pub fn remember(&mut self) {
        if let Some(path) = self.file.clone().filter(|_| self.rules.remember) {
            self.frames.retain(|(f, _)| *f != path);
            self.frames.push_front((path, self.crop.clone()));
            self.frames.truncate(50);
        }
    }
    pub fn set(&mut self, path: Option<PathBuf>, history: bool) {
        if self.file == path {
            return;
        }
        if history {
            if let Some(old) = self.file.take() {
                self.back.push_front(old);
                self.back.truncate(50)
            }
            self.forward.clear();
        }
        self.file = path;
        self.crop = self
            .frames
            .iter()
            .find(|(p, _)| self.rules.remember && Some(p) == self.file.as_ref())
            .map(|(_, c)| c.clone())
            .unwrap_or_default();
        self.video = Playback::default();
        self.elapsed = 0.;
    }
    pub fn browse(&mut self, previous: bool) -> bool {
        let next = if previous {
            self.back.pop_front()
        } else {
            self.forward.pop()
        };
        if let Some(next) = next {
            if let Some(old) = self.file.take() {
                if previous {
                    self.forward.push(old)
                } else {
                    self.back.push_front(old)
                }
            }
            self.set(Some(next), false);
            return true;
        }
        false
    }
    fn strip(&mut self, kind: Save) {
        if kind == Save::Template {
            *self = Self {
                area: self.area,
                ..Default::default()
            };
            return;
        }
        if kind == Save::Layout {
            if !self.locked {
                self.set(None, false)
            }
            self.video = Playback::default();
        }
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Wall {
    pub folders: Vec<PathBuf>,
    pub loose: Vec<PathBuf>,
    pub ignored: HashSet<PathBuf>,
    pub tiles: Vec<Tile>,
    pub settings: Settings,
    pub paused: bool,
    pub manual: bool,
}
impl Wall {
    pub fn areas(&self) -> Vec<Area> {
        self.tiles.iter().map(|t| t.area).collect()
    }
    pub fn apply(&mut self, areas: &[Area]) {
        for (t, a) in self.tiles.iter_mut().zip(areas) {
            t.area = *a
        }
    }
    pub fn grid(&mut self, n: usize, viewport: [f32; 2]) {
        self.tiles.resize_with(n.clamp(1, 48), Tile::default);
        self.apply(&uniform(self.tiles.len(), viewport, self.settings.gap));
        self.manual = false;
    }
    pub fn snapshot(&self, kind: Save) -> Self {
        let mut w = self.clone();
        if kind != Save::Exact {
            w.paused = false;
        }
        if kind == Save::Template {
            w.folders.clear();
            w.settings.folder_weights.clear();
            w.loose.clear();
            w.ignored.clear()
        }
        for tile in &mut w.tiles {
            tile.strip(kind)
        }
        w
    }
    pub fn split(&mut self, i: usize, horizontal: bool) {
        if self.tiles.len() >= 48 {
            return;
        }
        let a = &mut self.tiles[i].area;
        let mut b = *a;
        if horizontal {
            a.bottom = (a.top + a.bottom) / 2.;
            b.top = a.bottom
        } else {
            a.right = (a.left + a.right) / 2.;
            b.left = a.right
        }
        self.tiles.push(Tile {
            area: b,
            ..Default::default()
        });
        self.manual = true;
    }
    pub fn swap(&mut self, i: usize, j: usize) {
        let (a, b) = (self.tiles[i].area, self.tiles[j].area);
        self.tiles.swap(i, j);
        self.tiles[i].area = a;
        self.tiles[j].area = b;
    }
    pub fn merge_bounds(&self, ids: &[usize]) -> Option<(Area, bool)> {
        let (&last, rest) = ids.split_last()?;
        if last >= self.tiles.len()
            || rest.contains(&last)
            || !rest
                .iter()
                .any(|&i| self.tiles[i].area.touches(self.tiles[last].area))
        {
            return None;
        }
        let rect = ids
            .iter()
            .map(|&i| self.tiles[i].area)
            .reduce(Area::union)?;
        let size: f32 = ids.iter().map(|&i| self.tiles[i].area.size()).sum();
        Some((rect, (size - rect.size()).abs() < 0.000001))
    }
    pub fn merge(&mut self, ids: &[usize]) {
        let Some((area, true)) = self.merge_bounds(ids) else {
            return;
        };
        let mut children = vec![];
        for &i in ids {
            let mut t = self.tiles[i].clone();
            t.area = t.area.relative(area);
            children.push(t);
        }
        let keep = &mut self.tiles[ids[0]];
        keep.area = area;
        keep.children = children;
        let mut i = 0;
        self.tiles.retain(|_| {
            i += 1;
            !ids[1..].contains(&(i - 1))
        });
        self.manual = true;
    }
    pub fn restore(&mut self, i: usize) {
        let t = &self.tiles[i];
        if t.children.is_empty() || self.tiles.len() + t.children.len() > 49 {
            return;
        }
        let mut children = t.children.clone();
        for c in &mut children {
            c.area = c.area.inside(t.area)
        }
        self.tiles.splice(i..=i, children);
        self.manual = true;
    }
    pub fn drop_files(&mut self, first: usize, paths: Vec<PathBuf>) {
        let mut files = paths.into_iter();
        for i in std::iter::once(first).chain((0..self.tiles.len()).filter(|&i| i != first)) {
            let t = &mut self.tiles[i];
            if i != first && t.locked {
                continue;
            }
            let Some(p) = files.next() else { break };
            if !self.loose.contains(&p) && self.loose.len() < 256 {
                self.loose.push(p.clone())
            }
            self.ignored.remove(&p);
            t.set(Some(p), true);
            t.locked = true;
        }
    }
}

#[derive(Default)]
pub struct History {
    pub undo: VecDeque<Wall>,
    pub redo: Vec<Wall>,
}
impl History {
    pub fn save(&mut self, w: &Wall) {
        self.undo.push_front(w.clone());
        self.undo.truncate(40);
        self.redo.clear();
    }
    pub fn travel(&mut self, w: &mut Wall, redo: bool) -> bool {
        if redo {
            if let Some(next) = self.redo.pop() {
                self.undo.push_front(std::mem::replace(w, next));
                return true;
            }
        } else if let Some(prev) = self.undo.pop_front() {
            self.redo.push(std::mem::replace(w, prev));
            return true;
        }
        false
    }
}

pub fn kind(p: &Path) -> Option<Kind> {
    match p.extension()?.to_str()?.to_lowercase().as_str() {
        "jpg" | "jpeg" | "png" | "webp" | "bmp" | "gif" | "avif" => Some(Kind::Image),
        "mp4" | "webm" | "mov" | "avi" | "mkv" | "m4v" | "ogv" => Some(Kind::Video),
        _ => None,
    }
}

// One slot per source folder and one for loose files outside these folders.
const SOURCES: usize = 17;

#[derive(Default)]
pub struct Pool {
    pub files: Vec<PathBuf>,
    pub seen: HashMap<PathBuf, u64>,
    pub favourites: HashSet<PathBuf>,
    pub turn: u64,
    pub credit: [i64; SOURCES],
}
impl Pool {
    pub fn replace(&mut self, mut files: Vec<PathBuf>) {
        files.sort();
        files.dedup();
        self.seen.retain(|p, _| files.binary_search(p).is_ok());
        files.shuffle(&mut rand::rng());
        self.files = files;
    }

    pub fn remember(&mut self, p: &Path) {
        self.turn += 1;
        self.seen.insert(p.to_owned(), self.turn);
    }
    pub fn next(
        &mut self,
        w: &mut Wall,
        i: usize,
        aspect: impl Fn(&Path) -> Option<f32>,
        target: f32,
    ) {
        let (path, credit) = self.choose(w, i, aspect, target);
        self.credit = credit;
        if let Some(p) = &path {
            if !w.settings.smart_shuffle && self.seen.contains_key(p) {
                self.seen.clear()
            }
            self.remember(p);
        }
        let t = &mut w.tiles[i];
        t.set(path, true);
        t.elapsed = 0.;
    }

    // Predict the next rotation without consuming the shuffle or tile history.
    pub fn candidate(
        &self,
        w: &Wall,
        i: usize,
        aspect: impl Fn(&Path) -> Option<f32>,
        target: f32,
    ) -> Option<PathBuf> {
        self.choose(w, i, aspect, target).0
    }

    fn choose(
        &self,
        w: &Wall,
        i: usize,
        aspect: impl Fn(&Path) -> Option<f32>,
        target: f32,
    ) -> (Option<PathBuf>, [i64; SOURCES]) {
        let t = &w.tiles[i];
        let s = &w.settings;
        let filter = if t.rules.inherit {
            s.filter
        } else {
            t.rules.kind
        };
        let visible: HashSet<_> = w.tiles.iter().filter_map(|t| t.file.as_ref()).collect();
        let videos = w
            .tiles
            .iter()
            .enumerate()
            .filter(|(j, t)| *j != i && t.file.as_deref().and_then(kind) == Some(Kind::Video))
            .count();
        let mix = s.mix_folders && w.folders.len() > 1 && t.rules.source.is_none();
        let mut weights = [1i64; SOURCES];
        for (weight, value) in weights.iter_mut().zip(&s.folder_weights) {
            *weight = i64::from((*value).clamp(1, 10));
        }
        let mut eligible = [false; SOURCES];
        let mut tier = None;
        let mut best = None;
        for path in &self.files {
            let Some(k) = kind(path) else { continue };
            if (filter != Kind::Mixed && k != filter)
                || (k == Kind::Video && videos >= s.limit)
                || w.ignored.contains(path)
                || ((s.favourites || t.rules.favourites) && !self.favourites.contains(path))
                || t.rules
                    .source
                    .as_ref()
                    .is_some_and(|root| !path.starts_with(root))
            {
                continue;
            }
            let a = aspect(path);
            if !match t.rules.shape {
                Shape::Any => true,
                Shape::Landscape => a.is_some_and(|r| r > 1.1),
                Shape::Portrait => a.is_some_and(|r| r < 0.9),
                Shape::Square => a.is_some_and(|r| (0.9..=1.1).contains(&r)),
            } {
                continue;
            }
            let priority = (
                visible.contains(path),
                Some(path) == t.file.as_ref(),
                s.target.is_some_and(|n| (videos < n) != (k == Kind::Video)),
            );
            if tier.is_some_and(|old| priority > old) {
                continue;
            }
            if tier != Some(priority) {
                tier = Some(priority);
                eligible.fill(false);
                best = None;
            }
            let group = if mix {
                // The most specific folder owns a file in overlapping scans.
                w.folders
                    .iter()
                    .enumerate()
                    .filter(|(_, dir)| path.starts_with(dir))
                    .max_by_key(|(_, dir)| dir.as_os_str().len())
                    .map_or(SOURCES - 1, |(j, _)| j)
            } else {
                0
            };
            eligible[group] = true;
            let fit = if s.match_shape {
                a.map_or(0.5, |r| (target / r).min(r / target))
            } else {
                0.
            };
            let last = self.seen.get(path).copied().unwrap_or(0);
            let recency = if s.smart_shuffle { last } else { last.min(1) };
            let rank = (-(self.credit[group] + weights[group]), recency, -fit);
            if best.as_ref().is_none_or(|(old, _, _)| rank < *old) {
                best = Some((rank, path, group))
            }
        }
        // Smooth weighted round robin. Only folders with an eligible file earn
        // credit. A restricted tile cannot distort the mix on other tiles.
        let mut credit = self.credit;
        if mix && let Some((_, _, winner)) = best {
            for j in 0..SOURCES {
                if eligible[j] {
                    credit[j] += weights[j];
                    credit[winner] -= weights[j];
                }
            }
        }
        (best.map(|(_, p, _)| p.clone()), credit)
    }
}
