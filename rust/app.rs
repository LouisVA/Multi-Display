use crate::{
    display::Displays,
    layout::{self, Mode},
    media::{Library, POSTER, Player, View},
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
mod fade;
#[cfg(test)]
mod panel_test;
mod recent;
mod saved;
mod screens;
mod targets;

#[derive(Clone, Copy, PartialEq, Debug, Default, Hash)]
enum Panel {
    #[default]
    Layout,
    Playback,
    History,
    Saved,
    Screens,
}
pub struct App {
    pub wall: Wall,
    pub pool: Pool,
    pub library: Library,
    pub players: HashMap<usize, Player>,
    proxies: crate::proxy::Cache,
    upcoming: Option<(usize, Option<PathBuf>)>,
    performance: crate::performance::Overlay,
    #[cfg(windows)]
    gpu: crate::gpu::Runtime,
    pub store: Store,
    pub history: History,
    recent: recent::Recent,
    pub viewport: [f32; 2],
    pub job: Option<layout::Job>,
    pub displays: Displays,
    studio: screens::Studio,
    startup: Option<String>,
    rotation_due: Option<f32>,
    output_size: Option<[f32; 2]>,
    satellite: bool,
    // The panel can be on another viewport, even while the main controls are hidden.
    preview_panel: Option<Panel>,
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
    saved_list: saved::Browser,
    selected: Option<u128>,
    // Keep the loaded label separate from the editable Save as field.
    layout_label: Option<String>,
    title: String,
    save_kind: Save,
    session: bool,
    output_width: u32,
    recording: Option<Recording>,
    gallery_drag: Option<PathBuf>,
    preview: Option<Player>,
    transition: Option<(f32, Vec<layout::Area>)>,
    resize_at: Option<Instant>,
    fades: HashMap<usize, fade::Fade>,
    pub bench: Option<crate::benchmark::Suite>,
    playback_trace: Option<(Instant, u64)>,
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
            proxies: crate::proxy::Cache::new(root.join("proxies")),
            upcoming: None,
            performance: Default::default(),
            #[cfg(windows)]
            gpu: Default::default(),
            store: Store(root),
            history: History::default(),
            recent: Default::default(),
            viewport: [1280., 800.],
            job: None,
            displays: Displays::default(),
            studio: Default::default(),
            startup: None,
            rotation_due: None,
            output_size: None,
            satellite: false,
            preview_panel: None,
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
            saved_list: Default::default(),
            selected: None,
            layout_label: None,
            title: String::new(),
            save_kind: Save::Layout,
            session,
            output_width: 1920,
            recording: None,
            gallery_drag: None,
            preview: None,
            transition: None,
            resize_at: None,
            fades: HashMap::new(),
            bench: None,
            playback_trace: std::env::var_os("MULTI_DISPLAY_TRACE_PLAYBACK")
                .map(|_| (Instant::now(), 0)),
        }
    }
    fn note(&mut self, result: io::Result<()>) {
        if let Err(e) = result {
            self.message = e.to_string()
        }
    }
    fn cancel_selection(&mut self) {
        self.fades.clear();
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
            self.pool.credit.fill(0);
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
        self.upcoming = None;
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
        self.wall
            .grid(12, self.output_size.unwrap_or(self.viewport));
        self.reset();
        // A new folder starts with equal slots. Fit the grid to the selected
        // files once their dimensions arrive. Restored layouts keep their geometry.
        self.arrange();
    }
    pub fn reset(&mut self) {
        self.resize_at = None;
        self.proxies.poll(&HashSet::new());
        self.cancel_selection();
        self.history = History::default();
        self.recent = Default::default();
        self.pool.seen.clear();
        self.pool.credit.fill(0);
        self.job = None;
        self.layout_needed = false;
        self.pool.files.clear();
        self.players.clear();
        self.selected = None;
        self.layout_label = None;
        self.saved_list = Default::default();
        self.dirty = false;
        self.title.clear();
        self.message.clear();
        self.reload_presets();
        self.scan();
    }
    fn reload_presets(&mut self) {
        self.saved_list.electron = false;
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
        self.presets
            .sort_by_key(|p| std::cmp::Reverse(p.dates.saved()));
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
            dates: Default::default(),
            id: key,
            name: name.clone(),
            kind: self.save_kind,
            wall: self.wall.snapshot(self.save_kind),
        };
        self.store.change(self.owner(p.kind), id, Some(p))?;
        self.reload_presets();
        self.selected = Some(key);
        self.layout_label = Some(name);
        self.dirty = false;
        Ok(())
    }
    fn remember(&self) -> io::Result<()> {
        store::write(&self.store.0.join("session.json"), &self.wall)
    }
    pub fn next(&mut self, i: usize) {
        self.upcoming = None;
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
        self.upcoming = None;
        self.edit();
        self.change_media(i, Some(prev));
    }
    fn shuffle(&mut self) {
        for i in 0..self.wall.tiles.len() {
            if !self.wall.tiles[i].locked {
                self.change_media(i, None)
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
        self.resize_at = None;
        self.job = None;
        self.layout_needed =
            !self.wall.tiles.is_empty() && self.wall.settings.layout != Mode::Uniform;
    }
    pub(crate) fn display_area(&self, i: usize) -> layout::Area {
        let current = self.wall.tiles[i].area;
        let Some((elapsed, areas)) = &self.transition else {
            return current;
        };
        let Some(old) = areas.get(i) else {
            return current;
        };
        let t = (*elapsed / 0.45).clamp(0., 1.);
        let t = t * t * (3. - 2. * t);
        layout::Area {
            left: egui::lerp(old.left..=current.left, t),
            top: egui::lerp(old.top..=current.top, t),
            right: egui::lerp(old.right..=current.right, t),
            bottom: egui::lerp(old.bottom..=current.bottom, t),
        }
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
        self.job = Some(layout::Job::start(
            layout::Plan {
                viewport: self.output_size.unwrap_or(self.viewport),
                gap: self.wall.settings.gap,
                aspects,
                previous: if self.wall.settings.layout == Mode::Smart {
                    self.wall.areas()
                } else {
                    vec![]
                },
            },
            !self.wall.manual && self.wall.settings.layout == Mode::Smart,
        ));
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
    pub fn picture(&self, i: usize) -> Option<View<'_>> {
        let p = self.wall.tiles[i].file.as_ref()?;
        if kind(p) == Some(Kind::Video) {
            self.players
                .get(&i)
                .filter(|v| v.path == *p)
                .and_then(Player::view)
                .or_else(|| {
                    self.library
                        .pictures
                        .get(&(p.clone(), POSTER))
                        .map(View::Image)
                })
        } else {
            self.library
                .pictures
                .get(&(p.clone(), self.limit()))
                .map(View::Image)
        }
    }
    fn playback(&mut self, ctx: &egui::Context, dt: f32, mut frame: Option<&mut eframe::Frame>) {
        let scale = if self.satellite {
            1.
        } else {
            ctx.pixels_per_point()
        };
        let viewport = self.viewport.map(|x| x * scale);
        let mirror = self
            .displays
            .mirror
            .as_ref()
            .map(|s| [s.width as f32, s.height as f32]);
        let recording = self.recording.as_ref().map(|r| r.size.map(|x| x as f32));
        let full_grid = mirror.is_some() || recording.is_some() || self.output_size.is_some();
        let limit = self.limit();
        let s = &self.wall.settings;
        let mut rotate = vec![];
        self.players
            .retain(|i, v| self.wall.tiles.get(*i).and_then(|t| t.file.as_ref()) == Some(&v.path));
        // Prefer existing decoders. Reserve even paused sessions because
        // Windows retains their reference frames. An overflow tile entering
        // Spotlight can reclaim the hidden slots without moving its clock.
        let mut budget = crate::adaptive::Budget::default();
        let promoted = self.spot.filter(|i| {
            self.players.get(i).is_some_and(|p| {
                p.limited()
                    && self
                        .library
                        .info
                        .get(&p.path)
                        .is_some_and(|meta| budget.reserve(meta.width, meta.height))
            })
        });
        self.players.retain(|_, player| {
            !player.native()
                || self
                    .library
                    .info
                    .get(&player.path)
                    .is_some_and(|meta| budget.reserve(meta.width, meta.height))
        });
        let mut keep = HashSet::new();
        let mut wanted = HashSet::new();
        let mut due = None;
        let mut soonest = 2.;
        let mut consider = |i, remaining: f32| {
            if s.preload
                && remaining > 0.
                && (remaining < soonest || due.is_none() && remaining == soonest)
            {
                soonest = remaining;
                due = Some(i);
            }
        };
        for (i, t) in self.wall.tiles.iter_mut().enumerate() {
            let Some(p) = &t.file else { continue };
            let video = kind(p) == Some(Kind::Video);
            keep.insert(p.clone());
            if video && !full_grid && self.spot.is_some_and(|spot| spot != i) {
                if self
                    .players
                    .get_mut(&i)
                    .is_some_and(|player| !player.suspend(true))
                {
                    self.players.remove(&i);
                }
                continue;
            }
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
            let timed = interval != 0 || self.rotation_due.is_some();
            if video {
                let Some(&meta) = self.library.info.get(p) else {
                    continue;
                };
                let mut limit =
                    video_limit(t, s, meta.aspect(), viewport, scale, self.spot == Some(i));
                for output in [mirror, recording, self.output_size].into_iter().flatten() {
                    limit = limit.max(video_limit(t, s, meta.aspect(), output, 1., false));
                }
                let v = &mut t.video;
                if self.players.get(&i).is_some_and(|player| {
                    player.position > v.time + 0.05
                        || (player.native() && v.time > player.position + 1.)
                }) {
                    Player::seek(&mut self.players, i, v.time);
                }
                let needs_slot = self.players.get(&i).is_none_or(Player::limited);
                let limited =
                    needs_slot && promoted != Some(i) && !budget.reserve(meta.width, meta.height);
                if needs_slot && !limited {
                    self.players.remove(&i);
                }
                let protected = self.spot == Some(i) || recording.is_some() || t.crop.zoom > 1.;
                if !protected {
                    if limited {
                        limit = limit.min(480);
                    } else if self.players.get(&i).is_none_or(Player::native) {
                        limit = self.performance.quality.limit(limit);
                    }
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
                    let accelerated =
                        frame
                            .as_deref_mut()
                            .filter(|_| !limited)
                            .and_then(|_frame| {
                                #[cfg(windows)]
                                {
                                    Player::accelerated(&self.gpu, _frame, p, meta, limit, v.time)
                                }
                                #[cfg(not(windows))]
                                {
                                    None
                                }
                            });
                    match accelerated
                        .map_or_else(|| Player::software(p, meta, limit, v.time, limited), Ok)
                    {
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
                player.suspend(false);
                let copy = if s.proxies
                    && player.limited()
                    && !protected
                    && meta.width.max(meta.height) > 1280
                    && (!self.wall.paused && !v.paused || player.using_copy())
                {
                    wanted.insert(p.clone());
                    self.proxies.request(p, meta)
                } else {
                    None
                };
                let using_copy = player.using_copy() || copy.is_some();
                if let Err(error) = player
                    .resize(meta, limit, frame.as_deref_mut())
                    .and_then(|_| player.switch_source(copy.as_deref(), meta))
                    .and_then(|_| player.update(ctx, v, self.wall.paused, dt.min(0.15)))
                {
                    eprintln!("Video playback interrupted: {error}");
                    if using_copy {
                        self.proxies.reject(p, meta);
                    }
                    if let Err(e) = player.recover(meta, limit, v.time) {
                        self.message = format!("Cannot play video. {e}");
                        self.library.failed.insert(p.clone());
                        self.players.remove(&i);
                    }
                    continue;
                }
                if self.wall.paused || v.paused {
                    continue;
                }
                if player.ended && player.view().is_none() {
                    self.library.failed.insert(p.clone());
                    self.players.remove(&i);
                    continue;
                }
                if player.view().is_none() {
                    continue;
                }
                let section = v.end > v.start;
                if !fixed && !section && !s.video_loop && !timed {
                    consider(i, (meta.duration - v.time) / v.speed);
                }
                let full_end = meta.duration > 0. && v.time >= meta.duration;
                if player.ended || full_end || (section && v.time >= v.end) {
                    if !fixed && !section && !s.video_loop && !timed {
                        rotate.push(i)
                    }
                    if !section && (full_end && !player.ended || player.native()) {
                        v.time = (v.time - meta.duration).max(0.);
                        player.wrap(meta.duration);
                    } else {
                        v.time = if section { v.start } else { 0. };
                        Player::seek(&mut self.players, i, v.time);
                    }
                }
                if section || !timed {
                    continue;
                }
            }
            if !fixed {
                if let Some(remaining) = self.rotation_due {
                    consider(i, remaining);
                    if remaining <= 0. {
                        rotate.push(i);
                    }
                    continue;
                }
                t.elapsed += dt;
                let total = if interval == 0 {
                    s.seconds
                } else {
                    interval as f32
                };
                consider(i, total - t.elapsed);
                if t.elapsed >= total {
                    rotate.push(i)
                }
            }
        }
        #[cfg(windows)]
        crate::gpu::present(self.players.values_mut().filter_map(Player::gpu));
        self.proxies.poll(&wanted);
        if !rotate.is_empty() {
            let redraw = (s.redraw || s.play == Play::Dynamic) && !self.wall.manual;
            for i in rotate {
                self.change_media(i, None);
                if let Some(p) = &self.wall.tiles[i].file {
                    keep.insert(p.clone());
                }
            }
            if redraw {
                self.arrange()
            }
        } else if let Some(i) = due
            && (self.upcoming.is_some() || self.library.pending.len() < 4)
        {
            if self.upcoming.as_ref().map(|(index, _)| *index) != Some(i) {
                let r = self.wall.tiles[i].area;
                let aspect = r.width() * self.viewport[0] / (r.height() * self.viewport[1]);
                let path = self
                    .pool
                    .candidate(
                        &self.wall,
                        i,
                        |p| self.library.info.get(p).map(|m| m.aspect()),
                        aspect,
                    )
                    .filter(|p| !keep.contains(p));
                if let Some(p) = &path {
                    let size = if kind(p) == Some(Kind::Video) {
                        if s.random_start { 0 } else { POSTER }
                    } else {
                        limit
                    };
                    self.library.request(p, size);
                }
                self.upcoming = Some((i, path));
            }
            if let Some((_, Some(p))) = &self.upcoming {
                keep.insert(p.clone());
            }
        } else {
            self.upcoming = None;
        }
        let preview_count = self.library.pictures.len();
        let panel = self.preview_panel.take();
        self.library.pictures.retain(|(p, l), _| {
            if *l == 192 {
                self.menu.is_some()
                    || panel == Some(Panel::History)
                    || (panel == Some(Panel::Saved) && preview_count < 512)
            } else if *l == POSTER {
                keep.contains(p)
                    && !self
                        .players
                        .values()
                        .any(|v| v.path == *p && v.view().is_some())
            } else {
                *l == limit && keep.contains(p)
            }
        });
    }
    // Opt-in process diagnostics. No paths or media contents are logged.
    fn trace(&mut self) {
        let Some((start, last)) = &mut self.playback_trace else {
            return;
        };
        let ms = start.elapsed().as_millis() as u64;
        if ms < *last + 1000 {
            return;
        }
        *last = ms;
        let mut videos = Vec::new();
        for (i, p) in &self.players {
            videos.push(serde_json::json!({"tile":i,"native":p.native(),"limited":p.limited(),"proxy":p.using_copy(),"frames":p.frames(),"position":p.position,"loops":p.loops,"size":p.dimensions(),"suspended":p.suspended,"dropped":p.drops()}));
        }
        let visible = (0..self.wall.tiles.len())
            .filter(|&i| self.picture(i).is_some())
            .count();
        eprintln!(
            "{}",
            serde_json::json!({"ms":ms, "visible":visible, "videos":videos,
                "mirror":self.displays.mirror.is_some(),"scale_percent":self.performance.quality.percent(),
                "gif_frames":self.library.pictures.values().map(|p|p.advances).sum::<u64>()})
        );
    }
    fn wake_ms(&self) -> u64 {
        if self.bench.is_some() {
            return 2;
        }
        if self.recording.is_some()
            || self.fading()
            || (self.transition.is_some() && !self.wall.paused)
            || self.preview.is_some()
            || self.players.iter().any(|(i, player)| {
                !player.suspended
                    && (player.view().is_none()
                        || player.resizing()
                        || !self.wall.paused
                            && self.wall.tiles.get(*i).is_some_and(|t| !t.video.paused))
            })
        {
            return 12;
        }
        if self.loading.is_some() || self.job.is_some() || !self.library.pending.is_empty() {
            return 16;
        }
        // Input and GIF frame deadlines wake egui independently. Only the
        // file watcher and monitor list require polling on an idle grid.
        let mut delay = 750;
        if let Some(at) = self.resize_at {
            delay = delay.min(
                240u64
                    .saturating_sub(at.elapsed().as_millis() as u64)
                    .max(16),
            );
        }
        if !self.wall.paused && self.wall.settings.play != Play::Static {
            if let Some(remaining) = self.rotation_due {
                return delay.min((remaining * 1000.).max(16.) as u64);
            }
            for tile in self.wall.tiles.iter().filter(|t| !t.locked) {
                let interval = if tile.rules.seconds == 0 {
                    self.wall.settings.seconds
                } else {
                    tile.rules.seconds as f32
                };
                delay = delay.min(((interval - tile.elapsed) * 1000.).max(16.) as u64);
            }
        }
        delay
    }
    #[cfg(test)]
    pub fn tick(&mut self, ctx: &egui::Context, dt: f32) {
        self.tick_frame(ctx, dt, None)
    }
    fn tick_frame(&mut self, ctx: &egui::Context, dt: f32, frame: Option<&mut eframe::Frame>) {
        if let Some((elapsed, areas)) = &mut self.transition {
            if !self.wall.paused {
                *elapsed += dt;
            }
            if *elapsed >= 0.45 || areas.len() != self.wall.tiles.len() {
                self.transition = None;
            }
        }
        if self
            .resize_at
            .is_some_and(|at| at.elapsed().as_millis() >= 240)
        {
            self.resize_at = None;
            if self.wall.settings.layout == Mode::Smart && !self.wall.manual {
                self.arrange();
            }
        }
        if !self.satellite && self.bench.is_none() && self.last_poll.elapsed().as_millis() > 750 {
            self.last_poll = Instant::now();
            if let Ok(screens) = crate::display::screens() {
                let result = self.displays.refresh(screens);
                self.check_outputs();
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
            self.recent.prune(&paths);
            for t in &mut self.wall.tiles {
                if t.file.as_ref().is_some_and(|p| !paths.contains(p)) && !t.locked {
                    t.set(None, false)
                }
            }
            if !self.wall.settings.smart_shuffle {
                self.pool.seen.clear();
            }
            self.pool.replace(files);
            self.fill();
        }
        let only = self
            .spot
            .filter(|_| {
                self.displays.mirror.is_none()
                    && self.recording.is_none()
                    && self.output_size.is_none()
            })
            .and_then(|i| self.wall.tiles.get(i)?.file.as_deref());
        let upcoming = self.upcoming.as_ref().and_then(|(_, p)| p.as_deref());
        let loaded = self.library.poll(ctx, dt, self.wall.paused, only, upcoming);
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
        self.playback(ctx, dt, frame);
        self.advance_fades(dt);
        if self.layout_needed && self.loading.is_none() {
            self.start_layout()
        }
        if let Some(areas) = self.job.as_ref().and_then(|j| j.result.try_recv().ok()) {
            if areas.len() == self.wall.tiles.len() {
                if self.wall.settings.play == Play::Dynamic
                    && !self.wall.manual
                    && !self.wall.paused
                    && self.wall.areas() != areas
                {
                    let previous = (0..areas.len()).map(|i| self.display_area(i)).collect();
                    self.transition = Some((0., previous))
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
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let dt = ctx.input(|i| i.unstable_dt.min(1.));
        let viewport = ctx.screen_rect().size().into();
        if self.viewport != viewport
            && !self.wall.tiles.is_empty()
            && self.wall.settings.layout == Mode::Smart
            && !self.wall.manual
        {
            self.resize_at = Some(Instant::now());
        }
        self.viewport = viewport;
        if ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO || i.pointer.any_pressed()) {
            self.last_move = Instant::now();
            self.keyboard = false
        }
        if ctx.input(|i| i.viewport().close_requested()) && self.bench.is_none() {
            if self.leave_workspace() {
                self.dirty = false;
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose)
            }
        }
        self.tick_outputs(ctx, dt, frame);
        self.tick_frame(ctx, dt, Some(frame));
        if self.menu.is_none() {
            self.preview = None;
            self.gallery_drag = None
        }
        let paused = self.wall.paused;
        let spot = self.spot;
        self.canvas(ctx);
        self.controls(ctx);
        // Controls run after playback. Apply the new pause state before
        // switching to the longer idle delay.
        if self.wall.paused != paused || spot != self.spot {
            ctx.request_repaint();
        }
        self.mirror(ctx);
        self.show_outputs(ctx);
        self.record();
        self.trace();
        if let Some(mut bench) = self.bench.take() {
            bench.step(self, ctx);
            self.bench = Some(bench)
        }
        let hz = self.refresh(ctx);
        self.performance
            .show(ctx, &self.players, hz, self.proxies.encoder());
        let delay = self.wake_ms().min(self.output_delay());
        if delay == 12 {
            // egui subtracts the predicted render time from this deadline.
            // The vsynced buffer swap gates fast frames at the monitor rate.
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(1. / hz));
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(delay));
        }
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.stop_outputs();
        self.fades.clear();
        self.players.clear();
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

impl App {
    fn refresh(&self, ctx: &egui::Context) -> f64 {
        let center = ctx.input(|i| {
            i.viewport()
                .outer_rect
                .map(|r| r.center() * i.pixels_per_point)
        });
        let local = self
            .displays
            .screens
            .iter()
            .find(|s| {
                center.is_some_and(|c| {
                    let x = c.x - s.x as f32;
                    let y = c.y - s.y as f32;
                    x >= 0. && y >= 0. && x < s.width as f32 && y < s.height as f32
                })
            })
            .map_or(60., |s| s.hz);
        self.displays
            .mirror
            .as_ref()
            .map_or(local, |s| local.min(s.hz))
            .clamp(20., 500.)
    }
}

fn video_limit(t: &Tile, s: &Settings, aspect: f32, view: [f32; 2], scale: f32, spot: bool) -> u32 {
    let gap = s.gap * scale;
    let [width, height] = if spot {
        view
    } else {
        [
            (view[0] + gap) * t.area.width() - gap,
            (view[1] + gap) * t.area.height() - gap,
        ]
    };
    let crop = if spot {
        Crop {
            fit: Some(true),
            ..Crop::default()
        }
    } else {
        t.crop.clone()
    };
    let [_, _, w, h] = crop.bounds(width.max(1.), height.max(1.), aspect, s.fit);
    // Round up to avoid reallocating on single-pixel divider movements.
    (w.max(h).ceil() as u32)
        .clamp(32, 8192)
        .next_multiple_of(16)
}
#[cfg(all(test, windows))]
mod video_test;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn size_tracks_physical_pixels_zoom_and_spotlight() {
        let mut t = Tile::default();
        let s = Settings {
            gap: 0.,
            fit: true,
            ..Default::default()
        };
        t.area.right = 0.5;
        let fit = video_limit(&t, &s, 16. / 9., [1280., 720.], 1., false);
        assert_eq!(fit, 640);
        t.crop.zoom = 2.;
        assert_eq!(
            video_limit(&t, &s, 16. / 9., [1280., 720.], 1., false),
            1280
        );
        t.crop.zoom = 1.;
        assert_eq!(
            video_limit(&t, &s, 16. / 9., [1920., 1080.], 1.5, true),
            1920
        );
        assert_eq!(
            video_limit(&t, &s, 16. / 9., [1920., 1080.], 1.5, false),
            960
        );
        t.crop.fit = Some(false);
        assert_eq!(
            video_limit(&t, &s, 16. / 9., [1280., 720.], 1., false),
            1280
        );
    }
    #[test]
    fn resize_reflows_automatic_smart_grids_only() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new(dir.path().into(), false);
        let ctx = egui::Context::default();
        app.wall.grid(2, [800., 400.]);
        app.wall.settings.layout = Mode::Smart;
        app.viewport = [400., 800.];
        let original = app.wall.areas();
        let settled = Instant::now() - std::time::Duration::from_millis(300);
        app.wall.manual = true;
        app.resize_at = Some(settled);
        app.tick(&ctx, 0.);
        assert!(app.job.is_none() && !app.layout_needed);
        assert_eq!(app.wall.areas(), original);
        app.wall.manual = false;
        app.resize_at = Some(settled);
        app.tick(&ctx, 0.);
        let deadline = Instant::now() + std::time::Duration::from_secs(3);
        while app.job.is_some() {
            app.tick(&ctx, 0.);
            assert!(Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(app.wall.tiles.iter().all(|tile| tile.area.width() == 1.));
    }

    #[test]
    fn idle_grid_sleeps_until_rotation_or_poll() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new(dir.path().into(), false);
        app.wall.grid(2, app.viewport);
        app.wall.settings.seconds = 10.;
        app.wall.tiles[0].elapsed = 9.75;
        assert_eq!(app.wake_ms(), 250);
        app.wall.paused = true;
        assert_eq!(app.wake_ms(), 750);
        app.wall.paused = false;
        app.wall.tiles[0].locked = true;
        assert_eq!(app.wake_ms(), 750);
        app.wall.tiles[0].locked = false;
        app.wall.settings.play = Play::Static;
        assert_eq!(app.wake_ms(), 750);
        app.transition = Some((0., vec![]));
        assert_eq!(app.wake_ms(), 12);
    }
}
