use crate::{
    display::Displays,
    layout::{self, Mode},
    media::{Library, Picture, Player},
    output::Recording,
    store::{self, Preset, Store},
    wall::*,
};
use crossbeam_channel::Receiver;
use eframe::egui;
use rand::Rng;
use std::{
    collections::{HashMap, HashSet},
    io,
    path::{Path, PathBuf},
    time::Instant,
};

mod canvas;
mod controls;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Panel {
    #[default]
    Layout,
    Playback,
    Saved,
}
pub struct App {
    pub wall: Wall,
    pub pool: Pool,
    pub library: Library,
    pub players: HashMap<usize, Player>,
    pub store: Store,
    pub history: History,
    pub viewport: [f32; 2],
    pub job: Option<layout::Job>,
    pub displays: Displays,
    pub loading: Option<Receiver<Vec<PathBuf>>>,
    pub dirty: bool,
    pub message: String,
    watching: Option<(notify::RecommendedWatcher, Receiver<()>)>,
    changed: Option<Instant>,
    layout_needed: bool,
    last_poll: Instant,
    last_move: Instant,
    hover: Option<usize>,
    focus: usize,
    keyboard: bool,
    spot: Option<usize>,
    swap: Option<usize>,
    merge: Vec<usize>,
    drag: Option<canvas::Drag>,
    settings: bool,
    tab: Panel,
    menu: Option<usize>,
    guide: bool,
    fullscreen: bool,
    search: String,
    gallery_size: f32,
    stars_only: bool,
    sort: bool,
    filter: Kind,
    presets: Vec<Preset>,
    selected: Option<u128>,
    title: String,
    save_kind: Save,
    session: bool,
    output_width: u32,
    recording: Option<Recording>,
    gallery_drag: Option<PathBuf>,
    preview: Option<Player>,
    transition: Option<(Instant, Vec<layout::Area>)>,
    pub bench: Option<crate::benchmark::Suite>,
}
impl App {
    pub fn new(root: PathBuf, session: bool) -> Self {
        let favourites = store::read(&root.join("favourites.json")).unwrap_or_default();
        Self {
            wall: Wall::default(),
            pool: Pool {
                favourites,
                ..Default::default()
            },
            library: Library::new(&root.join("dimensions.json")),
            players: HashMap::new(),
            store: Store(root),
            history: History::default(),
            viewport: [1280., 800.],
            job: None,
            displays: Displays::default(),
            loading: None,
            dirty: false,
            message: String::new(),
            watching: None,
            changed: None,
            layout_needed: false,
            last_poll: Instant::now(),
            last_move: Instant::now(),
            hover: None,
            focus: 0,
            keyboard: false,
            spot: None,
            swap: None,
            merge: vec![],
            drag: None,
            settings: false,
            tab: Panel::default(),
            menu: None,
            guide: false,
            fullscreen: false,
            search: String::new(),
            gallery_size: 86.,
            stars_only: false,
            sort: false,
            filter: Kind::Mixed,
            presets: vec![],
            selected: None,
            title: String::new(),
            save_kind: Save::Layout,
            session,
            output_width: 1920,
            recording: None,
            gallery_drag: None,
            preview: None,
            transition: None,
            bench: None,
        }
    }
    fn note(&mut self, result: io::Result<()>) {
        if let Err(e) = result {
            self.message = e.to_string()
        }
    }
    fn cancel_selection(&mut self) {
        self.transition = None;
        self.gallery_drag = None;
        self.merge.clear();
        self.swap = None;
        self.drag = None;
        self.spot = None;
        self.menu = None;
        self.focus = 0;
    }
    pub fn edit(&mut self) {
        self.transition = None;
        self.history.save(&self.wall);
        self.dirty = true
    }
    pub fn travel(&mut self, redo: bool) {
        if self.history.travel(&mut self.wall, redo) {
            self.cancel_selection();
            self.job = None;
            self.layout_needed = false;
            self.dirty = true;
            self.scan();
        }
    }
    fn star(&mut self, p: &Path) {
        if !self.pool.favourites.remove(p) {
            self.pool.favourites.insert(p.to_owned());
        }
        self.note(store::write(
            &self.store.0.join("favourites.json"),
            &self.pool.favourites,
        ))
    }
    pub fn scan(&mut self) {
        self.loading = Some(store::scan_async(&self.wall));
        self.changed = None;
        self.watching = None;
        if self.wall.settings.watch && !self.wall.folders.is_empty() {
            match store::watch(&self.wall) {
                Ok(w) => self.watching = Some(w),
                Err(e) => self.message = e.to_string(),
            }
        }
    }
    pub fn open(&mut self, folder: PathBuf) {
        self.wall = Wall {
            folders: vec![folder],
            ..Default::default()
        };
        self.wall.grid(12, self.viewport);
        self.reset();
    }
    pub fn reset(&mut self) {
        self.cancel_selection();
        self.history = History::default();
        self.job = None;
        self.layout_needed = false;
        self.pool.files.clear();
        self.players.clear();
        self.selected = None;
        self.dirty = false;
        self.title.clear();
        self.message.clear();
        self.reload_presets();
        self.scan();
    }
    fn reload_presets(&mut self) {
        self.presets.clear();
        for folder in [self.wall.folders.first().map(PathBuf::as_path), None] {
            if folder.is_none() && !self.presets.is_empty() && self.wall.folders.is_empty() {
                break;
            }
            match self.store.list(folder) {
                Ok(list) => self.presets.extend(list),
                Err(e) => self.message = e.to_string(),
            }
            if self.wall.folders.is_empty() {
                break;
            }
        }
    }
    fn owner(&self, kind: Save) -> Option<&Path> {
        if kind == Save::Template {
            None
        } else {
            self.wall.folders.first().map(PathBuf::as_path)
        }
    }
    fn save(&mut self, overwrite: bool) -> io::Result<()> {
        let id = if overwrite { self.selected } else { None };
        let key = id.unwrap_or_else(rand::random);
        let name = if self.title.trim().is_empty() {
            format!("Layout {}", self.presets.len() + 1)
        } else {
            self.title.trim().chars().take(80).collect()
        };
        let p = Preset {
            id: key,
            name,
            kind: self.save_kind,
            wall: self.wall.snapshot(self.save_kind),
        };
        self.store.change(self.owner(p.kind), id, Some(p))?;
        self.reload_presets();
        self.selected = Some(key);
        self.dirty = false;
        Ok(())
    }
    fn remember(&self) -> io::Result<()> {
        store::write(&self.store.0.join("session.json"), &self.wall)
    }
    pub fn next(&mut self, i: usize) {
        let r = self.wall.tiles[i].area;
        let aspect = r.width() * self.viewport[0] / (r.height() * self.viewport[1]);
        self.pool.next(
            &mut self.wall,
            i,
            |p| self.library.info.get(p).map(|m| m.aspect()),
            aspect,
        );
    }
    fn browse(&mut self, i: usize, prev: bool) {
        self.edit();
        if !self.wall.tiles[i].browse(prev) && !prev {
            self.next(i)
        }
    }
    fn shuffle(&mut self) {
        for i in 0..self.wall.tiles.len() {
            if !self.wall.tiles[i].locked {
                self.next(i)
            }
        }
    }
    fn fill(&mut self) {
        let n = self.wall.tiles.len();
        for i in 0..n {
            if self.wall.tiles[i].file.is_none() && !self.wall.tiles[i].locked {
                self.next(i);
                self.wall.tiles[i].elapsed = -(i as f32 / n as f32) * self.wall.settings.seconds;
            }
        }
    }
    pub fn audio_focus(&mut self, i: usize) {
        if self.wall.settings.audio_focus {
            for (j, t) in self.wall.tiles.iter_mut().enumerate() {
                if j != i {
                    t.video.muted = true
                }
            }
        }
    }
    pub fn arrange(&mut self) {
        self.job = None;
        self.layout_needed = self.wall.settings.layout != Mode::Uniform;
    }
    fn start_layout(&mut self) {
        let mut aspects = vec![];
        for t in &self.wall.tiles {
            let a = match &t.file {
                _ if self.wall.settings.layout == Mode::Masonry => {
                    rand::rng().random_range(0.65..2.)
                }
                Some(p) if !self.library.failed.contains(p) => {
                    let Some(m) = self.library.info.get(p) else {
                        return;
                    };
                    m.aspect()
                }
                _ => 1.,
            };
            aspects.push(a)
        }
        self.job = Some(layout::Job::start(layout::Plan {
            viewport: self.viewport,
            gap: self.wall.settings.gap,
            aspects,
            previous: if self.wall.settings.layout == Mode::Smart {
                self.wall.areas()
            } else {
                vec![]
            },
        }));
        self.layout_needed = false;
    }
    fn limit(&self) -> u32 {
        match self.wall.tiles.len() {
            0..=2 => 2160,
            3..=8 => 1280,
            9..=20 => 896,
            _ => 640,
        }
    }
    pub fn picture(&self, i: usize) -> Option<&Picture> {
        let p = self.wall.tiles[i].file.as_ref()?;
        if kind(p) == Some(Kind::Video) {
            self.players
                .get(&i)
                .filter(|v| v.path == *p)?
                .frame
                .as_ref()
        } else {
            self.library.pictures.get(&(p.clone(), self.limit()))
        }
    }
    fn playback(&mut self, ctx: &egui::Context, dt: f32) {
        let limit = self.limit();
        let s = &self.wall.settings;
        let mut rotate = vec![];
        self.players
            .retain(|i, v| self.wall.tiles.get(*i).and_then(|t| t.file.as_ref()) == Some(&v.path));
        let mut keep = HashSet::new();
        for (i, t) in self.wall.tiles.iter_mut().enumerate() {
            let Some(p) = &t.file else { continue };
            let video = kind(p) == Some(Kind::Video);
            keep.insert(p.clone());
            self.library.request(p, if video { 0 } else { limit });
            if self.library.failed.contains(p) {
                continue;
            }
            let held = s.hover && self.hover == Some(i) && self.last_move.elapsed().as_secs() < 3;
            let fixed = t.locked
                || s.play == Play::Static
                || self.wall.paused
                || held
                || self.menu == Some(i)
                || self.spot.is_some()
                || self.drag.is_some()
                || self.merge.contains(&i)
                || self.swap == Some(i);
            let interval = t.rules.seconds;
            if video {
                let Some(&meta) = self.library.info.get(p) else {
                    continue;
                };
                let v = &mut t.video;
                if self.players.get(&i).is_some_and(|player| {
                    player.position > v.time + 0.05 || v.time > player.position + 1.
                }) {
                    self.players.remove(&i);
                }
                if let std::collections::hash_map::Entry::Vacant(slot) = self.players.entry(i) {
                    if s.random_start
                        && v.time == 0.
                        && meta.duration > 10.
                        && v.end == 0.
                        && !t.locked
                    {
                        v.time = rand::rng().random_range(0.0..meta.duration - 5.)
                    }
                    match Player::open(p, meta, limit, v.time) {
                        Ok(player) => {
                            slot.insert(player);
                        }
                        Err(e) => {
                            self.message = format!("Cannot start FFmpeg. {e}");
                            self.library.failed.insert(p.clone());
                            continue;
                        }
                    }
                }
                let player = self.players.get_mut(&i).unwrap();
                player.update(ctx, v, self.wall.paused);
                if self.wall.paused || v.paused {
                    continue;
                }
                if player.ended && player.frame.is_none() {
                    self.library.failed.insert(p.clone());
                    self.players.remove(&i);
                    continue;
                }
                if player.frame.is_none() {
                    continue;
                }
                v.time += dt * v.speed;
                let section = v.end > v.start;
                let full_end = meta.duration > 0. && v.time >= meta.duration;
                if player.ended || full_end || (section && v.time >= v.end) {
                    if !fixed && !section && !s.video_loop && interval == 0 {
                        rotate.push(i)
                    }
                    if full_end && !section && !player.ended {
                        v.time -= meta.duration;
                        player.wrap(meta.duration);
                    } else {
                        v.time = if section { v.start } else { 0. };
                        self.players.remove(&i);
                    }
                }
                if section || interval == 0 {
                    continue;
                }
            }
            if !fixed {
                t.elapsed += dt;
                if t.elapsed
                    >= if interval == 0 {
                        s.seconds
                    } else {
                        interval as f32
                    }
                {
                    rotate.push(i)
                }
            }
        }
        let preview_count = self.library.pictures.len();
        self.library.pictures.retain(|(p, l), _| {
            if *l == 192 {
                self.menu.is_some()
                    || (self.settings && self.tab == Panel::Saved && preview_count < 512)
            } else {
                *l == limit && keep.contains(p)
            }
        });
        if !rotate.is_empty() {
            let redraw = (s.redraw || s.play == Play::Dynamic) && !self.wall.manual;
            for i in rotate {
                self.next(i)
            }
            if redraw {
                self.arrange()
            }
        }
    }
    pub fn tick(&mut self, ctx: &egui::Context, dt: f32) {
        if self.bench.is_none() && self.last_poll.elapsed().as_millis() > 750 {
            self.last_poll = Instant::now();
            if let Ok(screens) = crate::display::screens() {
                let result = self.displays.refresh(screens);
                self.note(result)
            }
        }
        if self
            .watching
            .as_ref()
            .is_some_and(|(_, rx)| rx.try_recv().is_ok())
        {
            self.changed = Some(Instant::now())
        }
        if self.changed.is_some_and(|t| t.elapsed().as_millis() > 700) && self.loading.is_none() {
            self.scan()
        }
        if let Some(files) = self.loading.as_ref().and_then(|r| r.try_recv().ok()) {
            self.loading = None;
            self.library.invalidate();
            self.players
                .retain(|_, player| self.library.info.contains_key(&player.path));
            let paths: HashSet<_> = files.iter().collect();
            for t in &mut self.wall.tiles {
                if t.file.as_ref().is_some_and(|p| !paths.contains(p)) && !t.locked {
                    t.set(None, false)
                }
            }
            self.pool.replace(files);
            self.fill();
        }
        let loaded = self.library.poll(ctx, dt, self.wall.paused);
        if self
            .wall
            .tiles
            .iter()
            .any(|t| t.rules.shape != Shape::Any && !t.locked)
        {
            self.library.probe_more(&self.pool.files);
            if loaded {
                self.fill()
            }
        }
        self.playback(ctx, dt);
        if self.layout_needed && self.loading.is_none() {
            self.start_layout()
        }
        if let Some(areas) = self.job.as_ref().and_then(|j| j.result.try_recv().ok()) {
            if areas.len() == self.wall.tiles.len() {
                if self.wall.settings.play == Play::Dynamic && !self.wall.manual {
                    self.transition = Some((Instant::now(), self.wall.areas()))
                }
                self.wall.apply(&areas)
            }
            self.job = None;
        }
    }
}
impl eframe::App for App {
    fn raw_input_hook(&mut self, _: &egui::Context, input: &mut egui::RawInput) {
        if let Some(suite) = &self.bench {
            suite.input(input, self.viewport);
        }
    }
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let dt = ctx.input(|i| i.unstable_dt.min(0.15));
        self.viewport = ctx.screen_rect().size().into();
        if ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO || i.pointer.any_pressed()) {
            self.last_move = Instant::now();
            self.keyboard = false
        }
        if ctx.input(|i| i.viewport().close_requested()) && self.bench.is_none() {
            if self.leave() {
                self.dirty = false;
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose)
            }
        }
        self.tick(ctx, dt);
        if self.menu.is_none() {
            self.preview = None;
            self.gallery_drag = None
        }
        if self.transition.as_ref().is_some_and(|(start, areas)| {
            start.elapsed().as_millis() > 450 || areas.len() != self.wall.tiles.len()
        }) {
            self.transition = None
        }
        self.canvas(ctx);
        self.controls(ctx);
        self.mirror(ctx);
        self.record();
        if let Some(mut bench) = self.bench.take() {
            bench.step(self, ctx);
            self.bench = Some(bench)
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(if self.bench.is_some() {
            2
        } else if self.players.is_empty() && self.recording.is_none() && self.transition.is_none() {
            40
        } else {
            12
        }));
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.recording.take();
        if self.session && !self.wall.tiles.is_empty() {
            let _ = self.remember();
        }
        let _ = self.library.save(&self.store.0.join("dimensions.json"));
        let _ = self.displays.stop();
    }
}
mod export;
mod tile;
