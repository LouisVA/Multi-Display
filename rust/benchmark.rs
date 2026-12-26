//! The JS launcher builds the media tree. Drive the same App that handles user
//! input, in a real window. Each step runs after drawing, once per UI frame.
use crate::{
    App,
    display::{Displays, Screen},
    layout::{self, Mode},
    media::Library,
    store::{self, Preset},
    wall::*,
};
use eframe::egui::{Context, ViewportCommand, ViewportId};
use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

const CASES: [&str; 11] = [
    "first-grid-large-folder",
    "bounded-metadata-probes",
    "smart-worker-responsiveness",
    "obsolete-work-cancellation",
    "video-resource-release",
    "cache-invalidation-and-failures",
    "grid-interactions-and-saved-layouts",
    "ctrl-click-tile-merging",
    "smart-grid-optimization-and-undo",
    "saved-layout-deletion",
    "grid-on-display",
];
pub fn folder() -> PathBuf {
    std::env::current_dir()
        .unwrap()
        .join("out/benchmark-session/media")
}
pub fn fixtures() {
    let files = store::scan(vec![folder()], false, vec![]);
    assert_eq!(files.len(), 1001);
    assert_eq!(
        files
            .iter()
            .filter(|p| kind(p) == Some(Kind::Image))
            .count(),
        1000
    );
    assert!(folder().join("clip.webm").is_file());
    assert!(fs2::available_space(folder()).unwrap() > 32 * 1024 * 1024);
}
pub struct Suite {
    start: Instant,
    results: Vec<Value>,
    frame: u32,
    stage: u32,
    ready: bool,
    done: bool,
    dir: tempfile::TempDir,
}
impl Suite {
    pub fn profile(&self) -> PathBuf {
        self.dir.path().join("profile")
    }
    pub fn new() -> Self {
        fixtures();
        Self {
            start: Instant::now(),
            results: vec![],
            frame: 0,
            stage: 0,
            ready: false,
            done: false,
            dir: tempfile::tempdir().unwrap(),
        }
    }
    // Send synthetic input only to the fixture window through eframe. No
    // desktop cursor movement or OS-wide keystrokes are needed.
    pub fn input(&self, input: &mut eframe::egui::RawInput, [w, h]: [f32; 2]) {
        use eframe::egui::{DroppedFile, Event, Modifiers, PointerButton, pos2};
        if !self.ready || input.viewport_id != ViewportId::ROOT {
            return;
        }
        let case = self.results.len() / 3;
        let left = pos2(w * 0.2, h * 0.2);
        let right = pos2(w * 0.7, h * 0.2);
        let mut button = PointerButton::Primary;
        let mut mods = Modifiers::default();
        let (pos, press) = match (case, self.frame) {
            (6, 0 | 1) => {
                button = PointerButton::Secondary;
                (left, Some(self.frame == 0))
            }
            (6, 2..=5) => {
                mods.shift = true;
                match self.frame {
                    2 => (left, Some(true)),
                    3 => (left + eframe::egui::vec2(20., 0.), None),
                    4 => (right, None),
                    _ => (right, Some(false)),
                }
            }
            (6, 6) => {
                input.dropped_files.push(DroppedFile {
                    path: Some(folder().join("77.png")),
                    ..Default::default()
                });
                (left, None)
            }
            (7, 0..=3) => {
                mods.ctrl = true;
                (
                    if self.frame < 2 { right } else { left },
                    Some(self.frame.is_multiple_of(2)),
                )
            }
            _ => return,
        };
        input.modifiers = mods;
        input.events.push(Event::PointerMoved(pos));
        if let Some(pressed) = press {
            input.events.push(Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: mods,
            })
        }
    }
    fn prepare(&mut self, a: &mut App, case: usize) {
        a.wall = Wall::default();
        a.wall.folders = vec![folder()];
        a.wall.settings.watch = false;
        a.wall.settings.filter = Kind::Image;
        a.wall.grid(12, a.viewport);
        a.reset();
        a.loading = None;
        a.library = Library::new(&self.dir.path().join("empty"));
        self.frame = 0;
        self.stage = 0;
        self.start = Instant::now();
        match case {
            0 => {
                assert_eq!(a.wall.settings.layout, Mode::Smart);
                assert!(!a.wall.settings.fit);
                a.scan();
                a.arrange();
            }
            1 => {
                for i in 0..100 {
                    a.library.request(&folder().join(format!("{i}.png")), 0)
                }
            }
            2 | 3 => {
                a.wall.grid(if case == 2 { 24 } else { 48 }, a.viewport);
                a.wall.settings.layout = Mode::Smart;
                for (i, t) in a.wall.tiles.iter_mut().enumerate() {
                    t.file = Some(folder().join(format!("{i}.png")))
                }
                a.arrange();
            }
            4 | 10 => {
                a.wall.grid(4, [1000., 1000.]);
                a.wall.settings.video_loop = true;
                for (i, t) in a.wall.tiles.iter_mut().enumerate() {
                    t.file = Some(folder().join(format!("{i}.png")))
                }
                a.wall.tiles[0].file = Some(folder().join("clip.webm"));
            }
            5 => {
                let file = self.dir.path().join("test.png");
                fs::copy(folder().join("0.png"), &file).unwrap();
                a.library.request(&file, 0);
            }
            _ => {
                a.wall.grid(4, [1000., 1000.]);
                for (i, t) in a.wall.tiles.iter_mut().enumerate() {
                    t.file = Some(folder().join(format!("{i}.png")))
                }
                if case == 8 {
                    for (i, t) in a.wall.tiles.iter_mut().enumerate() {
                        t.area = layout::Area {
                            top: i as f32 / 4.,
                            bottom: (i + 1) as f32 / 4.,
                            ..Default::default()
                        };
                        t.locked = i == 0
                    }
                    a.edit();
                    a.wall.settings.layout = Mode::Smart;
                    a.arrange()
                }
            }
        }
    }
    fn run(&mut self, a: &mut App, ctx: &Context, case: usize) -> Option<Value> {
        let mut metrics = json!({});
        match case {
            0 => {
                if a.loading.is_some()
                    || a.job.is_some()
                    || !(0..12).all(|i| a.picture(i).is_some())
                {
                    return None;
                }
                if self.stage < 2 {
                    self.stage += 1;
                    return None;
                }
                assert_eq!(a.wall.tiles.len(), 12);
                coverage(&a.wall);
                assert_eq!(a.library.info.len(), 12);
                assert_eq!(a.pool.files.len(), 1001);
                let elapsed = self.start.elapsed().as_secs_f64() * 1000.;
                assert!(elapsed < 500., "First grid took {elapsed} ms");
                metrics = json!({"firstGridMs":elapsed,"images":1000,"measured":12});
            }
            1 => {
                if a.library.info.len() < 100 {
                    return None;
                }
                let peak = a.library.peak.load(Ordering::Relaxed);
                assert!((1..=4).contains(&peak));
                metrics = json!({"peak":peak,"probes":a.library.info.len()});
            }
            2 => {
                if a.job.is_some() {
                    self.stage += 1;
                    return None;
                }
                if self.stage == 0 {
                    return None;
                }
                assert!(self.frame > 1);
                assert_eq!(a.wall.tiles.len(), 24);
                coverage(&a.wall);
                metrics = json!({"eventLoopTicks":self.stage,"tiles":24});
            }
            3 => {
                if self.stage == 0 {
                    let job = a.job.take()?;
                    let result = job.result.clone();
                    drop(job);
                    assert_eq!(
                        result.recv_timeout(Duration::from_secs(1)),
                        Err(crossbeam_channel::RecvTimeoutError::Disconnected)
                    );
                    a.wall.settings.layout = Mode::Uniform;
                    a.wall.grid(4, a.viewport);
                    a.arrange();
                    self.stage = 1;
                    return None;
                }
                if self.frame < 10 {
                    return None;
                }
                assert_eq!(a.wall.tiles.len(), 4);
                assert!(a.job.is_none());
                assert_eq!(a.wall.areas(), layout::uniform(4, a.viewport, 2.));
            }
            4 => {
                if self.stage == 0 {
                    let img = a.picture(0)?.pixels();
                    assert_eq!(img.dimensions(), (48, 32));
                    assert!(img.get_pixel(0, 0)[2] > 200);
                    self.stage = 4;
                    return None;
                }
                if self.stage == 4 {
                    assert!(
                        a.picture(0).is_some(),
                        "Looping video flashed an empty frame"
                    );
                    if a.players[&0].loops < 2 {
                        return None;
                    }
                    a.wall.tiles[0].file = Some(folder().join("5.png"));
                    self.stage = 1;
                    return None;
                }
                if self.stage == 1 {
                    assert!(a.players.is_empty());
                    a.wall.tiles[0].file = Some(folder().join("clip.webm"));
                    self.stage = 2;
                    return None;
                }
                if self.stage == 2 {
                    a.picture(0)?;
                    a.wall.tiles.clear();
                    self.stage = 3;
                    return None;
                }
                assert!(a.players.is_empty());
            }
            5 => {
                let file = self.dir.path().join("test.png");
                let cache = self.dir.path().join("cache.json");
                if self.stage == 0 {
                    assert_eq!(a.library.info.get(&file)?.width, 16);
                    a.library.save(&cache).unwrap();
                    a.library = Library::new(&cache);
                    a.library.invalidate();
                    assert_eq!(a.library.info[&file].width, 16);
                    fs::copy(folder().join("5.png"), &file).unwrap();
                    a.library.invalidate();
                    assert!(!a.library.info.contains_key(&file));
                    a.library.request(&file, 0);
                    a.library.request(&self.dir.path().join("missing.png"), 0);
                    self.stage = 1;
                    return None;
                }
                if a.library.failed.is_empty() {
                    return None;
                }
                assert_eq!(a.library.info.get(&file)?.width, 56);
                a.library.save(&cache).unwrap();
                assert_eq!(Library::new(&cache).info.len(), 1);
            }
            6 => {
                if self.frame == 2 {
                    assert!(
                        a.wall.tiles[0].locked,
                        "Right-click must lock the first file"
                    );
                }
                if self.frame < 7 {
                    return None;
                }
                assert_eq!(
                    a.wall.tiles[1].file,
                    Some(folder().join("0.png")),
                    "Shift-drag must move the original file"
                );
                assert!(a.wall.tiles[1].locked);
                assert_eq!(a.wall.tiles[0].file, Some(folder().join("77.png")));
                assert!(a.wall.tiles[0].locked);
                a.travel(false);
                assert_eq!(a.wall.tiles[0].file, Some(folder().join("1.png")));
                assert!(!a.wall.tiles[0].locked);
                a.wall.ignored.insert(folder().join("9.png"));
                a.wall.tiles[1].file = Some(folder().join("missing.jpg"));
                let p = Preset {
                    dates: Default::default(),
                    id: 42,
                    name: "Locked".into(),
                    kind: Save::Layout,
                    wall: a.wall.snapshot(Save::Layout),
                };
                let owner = Some(self.dir.path());
                a.store.change(owner, None, Some(p)).unwrap();
                let saved = a.store.list(owner).unwrap();
                let restored = &saved[0].wall;
                assert!(restored.tiles[1].locked);
                assert_eq!(restored.tiles[1].file, a.wall.tiles[1].file);
                assert_eq!(restored.areas(), a.wall.areas());
                assert_eq!(restored.ignored, a.wall.ignored);
                assert!(restored.tiles[0].file.is_none());
                a.store.change(owner, Some(42), None).unwrap();
            }
            7 => {
                if self.frame < 4 {
                    return None;
                }
                assert_eq!(
                    a.wall.tiles[0].file,
                    Some(folder().join("1.png")),
                    "Ctrl-click must retain the first file"
                );
                assert_eq!(a.wall.tiles.len(), 3);
                assert!(!a.wall.merge_bounds(&[0, 1]).unwrap().1);
                a.wall.merge(&[0, 1, 2]);
                assert_eq!(a.wall.tiles.len(), 1);
                coverage(&a.wall);
                let mut copy: Wall =
                    serde_json::from_slice(&serde_json::to_vec(&a.wall).unwrap()).unwrap();
                copy.restore(0);
                copy.restore(0);
                assert_eq!(copy.tiles.len(), 4);
                coverage(&copy);
            }
            8 => {
                if a.job.is_some() {
                    self.stage = 1;
                    return None;
                }
                if self.stage == 0 {
                    return None;
                }
                let old = a.history.undo.front().unwrap().clone();
                let score = |w: &Wall| {
                    w.tiles
                        .iter()
                        .map(|t| {
                            layout::visibility(
                                t.area,
                                a.viewport,
                                2.,
                                a.library.info[t.file.as_ref().unwrap()].aspect(),
                            )
                        })
                        .sum::<f32>()
                        / 4.
                };
                assert!(score(&a.wall) > score(&old) + 0.1);
                for (t, b) in a.wall.tiles.iter().zip(&old.tiles) {
                    assert_eq!(t.file, b.file);
                    assert_eq!(t.locked, b.locked)
                }
                let optimized = a.wall.areas();
                a.travel(false);
                assert_eq!(a.wall.areas(), old.areas());
                a.travel(true);
                assert_eq!(a.wall.areas(), optimized);
                let p = Preset {
                    dates: Default::default(),
                    id: 12,
                    name: "Optimized".into(),
                    kind: Save::Exact,
                    wall: a.wall.clone(),
                };
                a.store.change(None, None, Some(p)).unwrap();
                assert_eq!(a.store.list(None).unwrap()[0].wall.areas(), optimized);
                a.store.change(None, Some(12), None).unwrap();
            }
            9 => {
                let snapshot = a.wall.clone();
                for dirty in [true, false] {
                    a.dirty = dirty;
                    let p = Preset {
                        dates: Default::default(),
                        id: 3,
                        name: "Delete".into(),
                        kind: Save::Exact,
                        wall: a.wall.clone(),
                    };
                    a.store.change(None, None, Some(p)).unwrap();
                    assert!(
                        a.store
                            .change(Some(self.dir.path()), Some(3), None)
                            .is_err()
                    );
                    a.store.change(None, Some(3), None).unwrap();
                    assert!(a.store.list(None).unwrap().is_empty());
                    assert_eq!(a.wall, snapshot);
                    assert_eq!(a.dirty, dirty)
                }
            }
            10 => {
                let id = ViewportId::from_hash_of("test-receiver");
                if self.stage == 0 {
                    a.picture(0)?;
                    let primary = crate::display::screens()
                        .unwrap()
                        .into_iter()
                        .next()
                        .unwrap_or(Screen {
                            key: "local".into(),
                            x: 0,
                            y: 0,
                            width: 1280,
                            height: 800,
                            hz: 60.,
                            wireless: false,
                        });
                    assert!(primary.width > 0);
                    let mock = Screen {
                        key: "test-receiver".into(),
                        x: primary.x + primary.width as i32,
                        y: 0,
                        width: 640,
                        height: 480,
                        hz: 60.,
                        wireless: true,
                    };
                    a.displays = Displays {
                        waiting: Some((vec![primary.clone()], Instant::now())),
                        ..Default::default()
                    };
                    a.displays.refresh(vec![primary, mock]).unwrap();
                    assert!(a.displays.mirror.is_some());
                    self.stage = 1;
                    return None;
                }
                if self.stage == 1 {
                    if !ctx.input(|i| {
                        i.raw
                            .viewports
                            .get(&id)
                            .is_some_and(|v| v.fullscreen == Some(true))
                    }) {
                        return None;
                    }
                    a.wall.merge(&[0, 1]);
                    a.wall.tiles[1].set(Some(folder().join("19.png")), true);
                    self.stage = 2;
                    return None;
                }
                if self.stage == 2 {
                    assert_eq!(a.wall.tiles.len(), 3);
                    assert!(a.displays.mirror.is_some());
                    assert!(a.players.contains_key(&0));
                    a.displays.refresh(vec![]).unwrap();
                    assert!(a.displays.mirror.is_none());
                    self.stage = 3;
                    return None;
                }
                if ctx.input(|i| i.raw.viewports.contains_key(&id)) {
                    return None;
                }
                metrics = json!({"nativeOutput":true,"fullscreen":true,"simulatedReceiver":true});
            }
            _ => unreachable!(),
        }
        Some(metrics)
    }
    pub fn step(&mut self, a: &mut App, ctx: &Context) {
        if self.done {
            return;
        }
        let case = self.results.len() / 3;
        if !self.ready {
            if self.results.is_empty() && self.start.elapsed() < Duration::from_millis(350) {
                return;
            }
            self.prepare(a, case);
            self.ready = true;
            return;
        }
        self.frame += 1;
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            assert!(
                self.start.elapsed().as_secs() < 15,
                "Timeout at stage {}",
                self.stage
            );
            self.run(a, ctx, case)
        }));
        let mut metrics = match outcome {
            Ok(Some(m)) => m,
            Ok(None) => return,
            Err(e) => {
                let error = e
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_default();
                self.finish(
                    ctx,
                    Some(format!(
                        "{} repetition {}: {error}",
                        CASES[case],
                        self.results.len() % 3 + 1
                    )),
                );
                return;
            }
        };
        metrics["name"] = json!(CASES[case]);
        metrics["repetition"] = json!(self.results.len() % 3 + 1);
        metrics["elapsedMs"] = json!(self.start.elapsed().as_secs_f64() * 1000.);
        self.results.push(metrics);
        self.ready = false;
        if self.results.len() == 33 {
            editing(a);
            self.finish(ctx, None)
        }
    }
    fn finish(&mut self, ctx: &Context, error: Option<String>) {
        let report = json!({"passed":error.is_none(),"cases":11,"repetitions":3,"results":self.results,"error":error,"editing":error.is_none()});
        store::write(
            std::path::Path::new("out/benchmark-session/native-results.json"),
            &report,
        )
        .unwrap();
        self.done = true;
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }
}
fn coverage(w: &Wall) {
    let areas = w.areas();
    assert!((areas.iter().map(|a| a.size()).sum::<f32>() - 1.).abs() < 0.00001);
    for (i, a) in areas.iter().enumerate() {
        assert!(a.valid());
        for b in &areas[..i] {
            assert!(
                a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top
            )
        }
    }
}
fn editing(a: &mut App) {
    let before = a.wall.clone();
    a.edit();
    a.wall
        .drop_files(1, vec![folder().join("8.png"), folder().join("9.png")]);
    assert!(a.wall.tiles[1].locked);
    a.travel(false);
    assert_eq!(a.wall, before);
    a.travel(true);
    assert!(a.wall.tiles[1].locked);
    a.wall.split(1, true);
    let size = a.wall.tiles.len();
    assert_eq!(size, 4);
    let t = &mut a.wall.tiles[1];
    t.rules.remember = true;
    t.crop.zoom = 2.;
    t.remember();
    t.set(Some(folder().join("4.png")), true);
    assert!(t.browse(true));
    assert_eq!(t.crop.zoom, 2.);
    a.wall.settings.gap = 7.;
    a.wall.paused = true;
    a.wall.tiles[0].video.speed = 1.5;
    let template = a.wall.snapshot(Save::Template);
    assert!(template.folders.is_empty() && template.tiles.iter().all(|t| t.file.is_none()));
    let exact = a.wall.snapshot(Save::Exact);
    assert!(exact.paused);
    assert_eq!(exact.tiles[0].video.speed, 1.5);
    let pixels = a.compose([320, 200]);
    assert!(pixels.pixels().any(|p| p[2] > 0));
    let export = a.store.0.join("grid.png");
    pixels.save(&export).unwrap();
    assert_eq!(image::open(export).unwrap().to_rgba8(), pixels);
    let movie = a.store.0.join("grid.webm");
    let mut recording = crate::output::Recording::start(&movie, [320, 200]).unwrap();
    for _ in 0..4 {
        recording.push(&pixels).unwrap()
    }
    recording.finish().unwrap();
    let decoded = crate::media::tool("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height",
            "-of",
            "csv=p=0",
        ])
        .arg(movie)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&decoded.stdout).trim(), "320,200");
    a.wall.tiles[0].video.muted = false;
    a.wall.tiles[1].video.muted = false;
    a.audio_focus(1);
    assert!(a.wall.tiles[0].video.muted && !a.wall.tiles[1].video.muted);
    let star = folder().join("21.png");
    a.pool.replace(vec![star.clone(), folder().join("22.png")]);
    a.pool.favourites.insert(star.clone());
    a.wall.tiles[1].rules.favourites = true;
    a.next(1);
    assert_eq!(a.wall.tiles[1].file, Some(star));
    a.wall.ignored.insert(folder().join("21.png"));
    a.next(1);
    assert!(a.wall.tiles[1].file.is_none());
    a.wall.ignored.clear();
    a.next(1);
    assert!(a.wall.tiles[1].file.is_some());
}
