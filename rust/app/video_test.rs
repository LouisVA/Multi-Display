//! Opt-in desktop test. The normal suite remains usable without a GPU.
use super::*;
use std::{cell::Cell, rc::Rc, time::Duration};
use winit::platform::windows::EventLoopBuilderExtWindows;

struct Check {
    app: App,
    started: Instant,
    phase: u8,
    at: f32,
    paused: Instant,
    hidden_frames: u64,
    outputs: Vec<crate::display::Screen>,
    settled: u8,
    done: Rc<Cell<bool>>,
}

impl eframe::App for Check {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        assert!(
            self.started.elapsed() < Duration::from_secs(30),
            "Playback timed out in phase {}",
            self.phase
        );
        ctx.request_repaint_after(Duration::from_millis(12));
        self.app.tick_outputs(ctx, 0.016, frame);
        self.app.tick_frame(ctx, 0.016, Some(frame));
        if self.phase == 13 && self.settled == 4 {
            self.app.tab = Panel::Layout;
            ctx.input_mut(|i| i.events.push(super::panel_test::key(egui::Key::S)));
        }
        if matches!(self.phase, 17 | 18) {
            ctx.input_mut(|i| i.events.push(super::panel_test::key(egui::Key::Escape)));
        }
        self.app.canvas(ctx);
        self.app.mirror(ctx);
        self.app.show_outputs(ctx);
        if self.phase == 17 {
            assert!(self.app.studio.live && self.app.studio.panel.is_none());
            self.phase = 18;
            return;
        }
        if self.phase == 18 {
            assert!(!self.app.studio.live && self.app.studio.outputs.is_empty());
            assert!(self.app.settings && self.app.tab == Panel::Screens);
            println!(
                "First Esc hid Settings. Second Esc stopped the outputs and returned to Screens."
            );
            if let Some(folder) = std::env::var_os("MULTI_DISPLAY_TEST_ORIENTATION") {
                self.app.wall.grid(3, self.app.viewport);
                self.app.wall.settings.play = Play::Static;
                for (t, degrees) in self.app.wall.tiles.iter_mut().zip([90, 180, 270]) {
                    t.set(
                        Some(PathBuf::from(&folder).join(format!("rotate{degrees}.mp4"))),
                        false,
                    );
                    t.locked = true;
                }
                self.phase = 14;
                return;
            }
            self.phase = 15;
            self.done.set(true);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if self.phase == 14 {
            if self.app.players.len() != 3 || self.app.players.values().any(|p| p.frames() < 2) {
                return;
            }
            for (i, degrees) in [90, 180, 270].into_iter().enumerate() {
                let player = &self.app.players[&i];
                let view = player.view().unwrap();
                let img = view.pixels();
                let (w, h) = img.dimensions();
                let a = img[(w / 4, h / 4)];
                let b = img[(w * 3 / 4, h * 3 / 4)];
                println!(
                    "Rotation {degrees}, native {}, dimensions {w}x{h}, first {a:?}, last {b:?}",
                    player.native()
                );
                assert!(player.native());
                // Surface size follows the tile. The display aspect and both
                // axes of the colour pattern must survive adaptive resizing.
                let expected = if degrees == 180 { 16. / 9. } else { 9. / 16. };
                assert!((view.aspect() - expected).abs() <= 1. / h as f32);
                let c = img[(3 * w / 4, h / 4)];
                let d = img[(w / 4, 3 * h / 4)];
                let red = |p: image::Rgba<u8>| p[0] > 200 && p[2] < 30;
                let blue = |p: image::Rgba<u8>| p[2] > 200 && p[0] < 30;
                assert!(match degrees {
                    90 => blue(a) && blue(c) && red(d) && red(b),
                    180 => blue(a) && red(c) && blue(d) && red(b),
                    _ => red(a) && red(c) && blue(d) && blue(b),
                });
            }
            self.done.set(true);
            self.phase = 15;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        let Some(player) = self.app.players.get(&0) else {
            return;
        };
        assert!(
            player.native(),
            "Fell back to software in phase {}",
            self.phase
        );
        if player.view().is_none() {
            return;
        }
        let time = player.position;
        match self.phase {
            0 if time > 0.3 && self.app.players.get(&1).is_some_and(|p| p.frames() > 2) => {
                assert!(self.app.players[&1].native());
                let pixels = self.app.compose([160, 90]);
                assert!(pixels.pixels().any(|p| p[0] > 180 && p[1] < 80));
                assert!(pixels.pixels().any(|p| p[0] < 80 && p[1] > 180));
                self.hidden_frames = self.app.players[&1].frames();
                self.app.spot = Some(0);
                self.phase = 1;
            }
            1 => {
                assert!(self.app.players[&1].suspended);
                assert_eq!(self.app.players[&1].frames(), self.hidden_frames);
                self.app.wall.paused = true;
                self.phase = 5;
            }
            5 => {
                self.at = time;
                self.paused = Instant::now();
                self.phase = 2;
            }
            2 if self.paused.elapsed() > Duration::from_millis(300) => {
                assert!((time - self.at).abs() < 0.1);
                assert_eq!(self.app.players[&1].frames(), self.hidden_frames);
                self.app.spot = None;
                Player::seek(&mut self.app.players, 0, 8.);
                let video = &mut self.app.wall.tiles[0].video;
                video.time = 8.;
                video.speed = 1.5;
                self.app.wall.paused = false;
                self.phase = 3;
            }
            3 if time > 8.1 => self.phase = 4,
            4 if player.loops > 0 && time > 0.15 && time < 5. => {
                assert!(player.frames() > 5);
                assert!(!self.app.players[&1].suspended);
                assert!(self.app.players[&1].frames() > self.hidden_frames);
                self.phase = 6;
            }
            6 => {
                let Some(screen) = self.outputs.last() else {
                    self.app.wall.settings.play = Play::Slideshow;
                    self.app.wall.settings.hover = false;
                    self.app.wall.settings.crossfade_ms = 320;
                    self.app.wall.tiles[1].locked = false;
                    self.app.wall.tiles[1].rules.seconds = 1;
                    self.app.wall.tiles[1].elapsed = 0.999;
                    self.app
                        .pool
                        .replace(vec![self.app.store.0.join("white.png")]);
                    self.phase = 7;
                    return;
                };
                self.app.displays.mirror = Some(screen.clone());
                let id = egui::ViewportId::from_hash_of(&screen.key);
                let zoom = ctx.zoom_factor();
                let actual = ctx.input(|i| {
                    let info = i.raw.viewports.get(&id)?;
                    Some(info.outer_rect? * (info.native_pixels_per_point? * zoom))
                });
                let matched = actual.is_some_and(|r| {
                    r.min.x.round() as i32 == screen.x
                        && r.min.y.round() as i32 == screen.y
                        && r.width().round() as u32 == screen.width
                        && r.height().round() as u32 == screen.height
                });
                self.settled = if matched { self.settled + 1 } else { 0 };
                if self.settled >= 5 {
                    println!("Confirmed mirror bounds {actual:?} on {}", screen.key);
                    self.outputs.pop();
                    self.settled = 0;
                }
            }
            7 => {
                assert!(!self.app.players.contains_key(&1));
                let [Some(old), next] = self.app.layers(1) else {
                    panic!("Lost the outgoing video frame")
                };
                assert!(matches!(old.view, View::Video(_)));
                if next.is_some_and(|layer| layer.weight > 0) {
                    let frame = self.app.compose([160, 90]);
                    assert!(
                        frame
                            .pixels()
                            .skip(160 * 44)
                            .take(160)
                            .skip(85)
                            .any(|p| p[0] < 230 || p[1] < 230)
                    );
                    self.phase = 8;
                }
            }
            8 if self.app.fades.is_empty() => {
                self.app
                    .pool
                    .replace(vec![self.app.store.0.join("red.png")]);
                self.app.wall.tiles[1].elapsed = 0.999;
                self.phase = 9;
            }
            9 => {
                if let [Some(_), Some(new)] = self.app.layers(1)
                    && (126..=129).contains(&new.weight)
                {
                    let frame = self.app.compose([160, 90]);
                    assert!((126..=129).contains(&frame[(120, 45)][1]));
                    self.app.wall.paused = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                    self.phase = 10;
                }
            }
            10 => {
                if let Some(pixel) = ctx.input(|input| {
                    input.events.iter().find_map(|e| match e {
                        egui::Event::Screenshot { image, .. } => {
                            Some(image[(image.width() * 3 / 4, image.height() / 2)])
                        }
                        _ => None,
                    })
                }) {
                    println!("Halfway from white to red on the rendered grid: {pixel:?}");
                    assert!(
                        pixel.r() >= 250
                            && (122..=133).contains(&pixel.g())
                            && (122..=133).contains(&pixel.b())
                    );
                    // Reopening a video after the fade releases its last
                    // frame exercises reuse of the graphics registration.
                    self.app.wall.paused = false;
                    self.app
                        .pool
                        .replace(vec![self.app.wall.tiles[0].file.clone().unwrap()]);
                    self.app.wall.tiles[1].elapsed = 0.999;
                    self.phase = 11;
                }
            }
            11 => {
                if let Some(resumed) = self.app.players.get(&1)
                    && resumed.frames() >= 5
                    && self.app.fades.is_empty()
                {
                    assert!(resumed.native());
                    assert!(resumed.position > 0.);
                    println!("Windows playback resumed after the crossfade");
                    if std::env::var_os("MULTI_DISPLAY_TEST_MIRROR").is_some() {
                        self.app.displays.mirror = None;
                        self.app.displays.screens = crate::display::screens().unwrap();
                        let key = self
                            .app
                            .displays
                            .screens
                            .iter()
                            .find(|s| (s.x, s.y) != (0, 0))
                            .unwrap()
                            .key
                            .clone();
                        self.app.assign(&key, crate::workspace::Role::Separate);
                        let grid = self.app.studio.grids.get_mut(&key).unwrap();
                        grid.wall.grid(1, grid.viewport);
                        grid.wall.settings.fit = false;
                        grid.wall.tiles[0].locked = true;
                        grid.wall.tiles[0].file = Some(self.app.store.0.join("red.png"));
                        self.app.start_outputs().unwrap();
                        self.phase = 12;
                        return;
                    }
                    self.done.set(true);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            12 | 13 | 16 => {
                let ready = self
                    .app
                    .displays
                    .screens
                    .iter()
                    .filter(|s| self.app.studio.roles.contains_key(&s.key))
                    .all(|s| {
                        let id = egui::ViewportId::from_hash_of(&s.key);
                        let zoom = ctx.zoom_factor();
                        ctx.input(|i| {
                            let info = i.raw.viewports.get(&id)?;
                            Some(info.outer_rect? * (info.native_pixels_per_point? * zoom))
                        })
                        .is_some_and(|r| {
                            r.min.x.round() as i32 == s.x
                                && r.min.y.round() as i32 == s.y
                                && r.width().round() as u32 == s.width
                                && r.height().round() as u32 == s.height
                        })
                    });
                self.settled = if ready { self.settled + 1 } else { 0 };
                if self.settled < 5 {
                    return;
                }
                if self.phase == 12 {
                    let grid = self.app.studio.grids.values().next().unwrap();
                    if grid.picture(0).is_none() {
                        return;
                    }
                    println!("Separate grid loaded on the extended display");
                    self.app.stop_outputs();
                    for s in self.app.displays.screens.clone() {
                        self.app.assign(&s.key, crate::workspace::Role::Span);
                    }
                    self.app.start_outputs().unwrap();
                    self.phase = 13;
                    self.settled = 0;
                } else {
                    if self.settled == 5 {
                        assert!(
                            self.app.studio.panel.is_some(),
                            "S did not open settings on the span"
                        );
                        self.hidden_frames = player.frames();
                    }
                    if self.settled < 11 || player.frames() == self.hidden_frames {
                        return;
                    }
                    assert!(self.app.studio.live && self.app.studio.panel.is_some());
                    if self.phase == 13 {
                        println!(
                            "Span bounds confirmed across {} displays. Video advanced with Settings open.",
                            self.app.studio.roles.len()
                        );
                        // Keep the output windows and active video while switching
                        // to independent grids from the secondary monitor.
                        if let Some((_, other)) = self.app.pair_screens() {
                            self.app.studio.panel =
                                Some(egui::ViewportId::from_hash_of(&other.key));
                            self.app.choose_pair(targets::Pair::Different);
                            self.phase = 16;
                            self.settled = 0;
                            return;
                        }
                    } else {
                        let (_, other) = self.app.pair_screens().unwrap();
                        assert_eq!(self.app.studio.editing.as_ref(), Some(&other.key));
                        let grid = &self.app.studio.grids[&other.key];
                        let Some(picture) = grid.picture(0) else {
                            return;
                        };
                        assert_eq!(picture.pixels()[(0, 0)].0, [255, 0, 0, 255]);
                        assert!(!grid.wall.settings.fit && self.app.wall.settings.fit);
                        assert_eq!(grid.wall.tiles.len(), 1);
                        assert_eq!(self.app.wall.tiles.len(), 2);
                        println!(
                            "Changed the running span to two grids. Secondary Crop and primary Fit verified while video advanced."
                        );
                    }
                    self.phase = 17;
                }
            }
            _ => {}
        }
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.app.players.clear();
    }
}

#[test]
#[ignore = "Requires a Windows GPU and the 10-second testsrc2 file in MULTI_DISPLAY_TEST_MP4"]
fn native_playback() {
    let dir = tempfile::tempdir().unwrap();
    for (name, colour) in [
        ("white.png", [255, 255, 255, 255]),
        ("red.png", [255, 0, 0, 255]),
    ] {
        image::RgbaImage::from_pixel(32, 32, image::Rgba(colour))
            .save(dir.path().join(name))
            .unwrap();
    }
    let mut app = App::new(dir.path().into(), false);
    app.viewport = [640., 360.];
    app.wall.grid(2, app.viewport);
    app.wall.settings.fit = true;
    app.wall.settings.play = Play::Static;
    app.wall.tiles[0].file =
        Some(std::path::absolute(std::env::var_os("MULTI_DISPLAY_TEST_MP4").unwrap()).unwrap());
    app.wall.tiles[0].locked = true;
    app.wall.tiles[1].file = app.wall.tiles[0].file.clone();
    app.wall.tiles[1].locked = true;
    let done = Rc::new(Cell::new(false));
    let check = Check {
        app,
        started: Instant::now(),
        phase: 0,
        at: 0.,
        paused: Instant::now(),
        hidden_frames: 0,
        outputs: if std::env::var_os("MULTI_DISPLAY_TEST_MIRROR").is_some() {
            let screens: Vec<_> = crate::display::screens()
                .unwrap()
                .into_iter()
                .filter(|s| (s.x, s.y) != (0, 0))
                .collect();
            assert!(
                !screens.is_empty(),
                "Attach an extended display for the mirror test"
            );
            screens
        } else {
            Vec::new()
        },
        settled: 0,
        done: done.clone(),
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([640., 360.])
            .with_active(false),
        event_loop_builder: Some(Box::new(|builder| {
            builder.with_any_thread(true);
        })),
        ..Default::default()
    };
    eframe::run_native(
        "Video integration test",
        options,
        Box::new(move |_| Ok(Box::new(check))),
    )
    .unwrap();
    assert!(done.get());
}
