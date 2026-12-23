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
        self.app.tick_frame(ctx, 0.016, Some(frame));
        self.app.canvas(ctx);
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
                self.done.set(true);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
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
