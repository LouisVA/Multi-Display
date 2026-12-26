use super::controls::{action, choice, section};
use super::*;
use crate::workspace::{self, Options, Output, Role, Workspace};
use egui::{Context, Ui};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Studio {
    pub(super) live: bool,
    pub(super) roles: BTreeMap<String, Role>,
    pub(super) grids: BTreeMap<String, Box<App>>,
    // Keep edits across role changes without keeping inactive players or workers.
    inactive: BTreeMap<String, Wall>,
    outputs: Vec<Output>,
    pub(super) options: Options,
    elapsed: f32,
    name: String,
    names: Option<Vec<String>>,
}

impl App {
    fn separate_grid(&self, wall: Wall) -> Box<App> {
        let mut g = Box::new(App::new(self.store.0.clone(), false));
        g.satellite = true;
        g.wall = wall;
        g.reset();
        g
    }

    pub(super) fn assign(&mut self, key: &str, role: Role) {
        if role == Role::Separate && !self.studio.grids.contains_key(key) {
            let wall = self.studio.inactive.remove(key).unwrap_or_else(|| {
                let mut wall = self.wall.clone();
                for t in &mut wall.tiles {
                    t.video.muted = true;
                }
                wall
            });
            let grid = self.separate_grid(wall);
            self.studio.grids.insert(key.to_owned(), grid);
        }
        if role == Role::Off {
            self.studio.roles.remove(key);
        } else {
            self.studio.roles.insert(key.to_owned(), role);
        }
        if role != Role::Separate
            && let Some(grid) = self.studio.grids.remove(key)
        {
            self.studio.inactive.insert(key.to_owned(), grid.wall);
        }
    }

    fn snapshot(&self) -> Workspace {
        Workspace {
            options: self.studio.options,
            main: self.wall.clone(),
            roles: self.studio.roles.clone(),
            grids: self
                .studio
                .grids
                .iter()
                .map(|(key, g)| (key.clone(), g.wall.clone()))
                .collect(),
        }
    }

    fn available(&self) -> io::Result<()> {
        if self.displays.waiting.is_some()
            || self.displays.mirror.is_some()
            || self.displays.receiver.is_some()
        {
            return Err(io::Error::other(
                "Stop casting or mirroring before starting a workspace.",
            ));
        }
        Ok(())
    }

    fn restore(&mut self, name: &str) -> io::Result<()> {
        self.available()?;
        let w = self
            .store
            .workspaces()?
            .remove(name)
            .ok_or_else(|| io::Error::other("Workspace no longer exists."))?;
        w.validate()?;
        if !self.leave() {
            return Ok(());
        }
        self.stop_outputs();
        self.wall = w.main;
        self.reset();
        self.studio = Studio {
            options: w.options,
            name: name.to_owned(),
            roles: w.roles,
            grids: w
                .grids
                .into_iter()
                .map(|(key, wall)| (key, self.separate_grid(wall)))
                .collect(),
            ..Default::default()
        };
        self.settings = true;
        self.tab = Panel::Screens;
        Ok(())
    }

    pub(super) fn start_outputs(&mut self) -> io::Result<()> {
        self.available()?;
        self.snapshot().validate()?;
        let outputs = workspace::plan(
            &self.displays.screens,
            &self.studio.roles,
            self.studio.options.bezel,
        )?;
        self.studio.elapsed = 0.;
        self.output_size = outputs
            .iter()
            .filter(|o| o.role != Role::Separate)
            .max_by_key(|o| (o.role == Role::Span, (o.size[0] * o.size[1]) as u64))
            .map(|o| o.size);
        if self.output_size.is_some() {
            self.resize_at = Some(Instant::now());
        }
        for o in &outputs {
            if let Some(g) = self.studio.grids.get_mut(&o.screen.key) {
                g.viewport = o.size;
                g.resize_at = Some(Instant::now());
            }
        }
        self.studio.outputs = outputs;
        self.studio.live = true;
        Ok(())
    }

    pub(super) fn stop_outputs(&mut self) {
        if !self.studio.live {
            return;
        }
        self.studio.live = false;
        self.rotation_due = None;
        self.studio.outputs.clear();
        if self.output_size.take().is_some() {
            self.resize_at = Some(Instant::now());
        }
        for g in self.studio.grids.values_mut() {
            g.rotation_due = None;
            g.players.clear();
            g.fades.clear();
            g.preview = None;
            g.proxies.poll(&HashSet::new());
            g.library.pictures.clear();
        }
    }

    pub(super) fn check_outputs(&mut self) {
        if self.studio.live
            && self.studio.outputs.iter().any(|o| {
                !self.displays.screens.contains(&o.screen)
                    || self
                        .displays
                        .screens
                        .iter()
                        .any(|s| s.key != o.screen.key && (s.x, s.y) == (o.screen.x, o.screen.y))
            })
        {
            self.stop_outputs();
            self.settings = true;
            self.tab = Panel::Screens;
            self.message =
                "Display setup changed. Check the assignments and start outputs again.".into();
        }
    }

    fn advance_rotation(&mut self, dt: f32) {
        let interval = self.studio.options.interval as f32;
        if interval == 0. {
            return;
        }
        if !self.wall.paused || self.studio.grids.values().any(|g| !g.wall.paused) {
            self.studio.elapsed += dt;
        }
        let remaining = interval - self.studio.elapsed;
        if remaining <= 0. {
            self.studio.elapsed %= interval;
        }
        self.rotation_due = Some(remaining);
        for g in self.studio.grids.values_mut() {
            g.rotation_due = self.rotation_due;
        }
    }

    pub(super) fn tick_outputs(&mut self, ctx: &Context, dt: f32, frame: &mut eframe::Frame) {
        if !self.studio.live {
            return;
        }
        self.advance_rotation(dt);
        for g in self.studio.grids.values_mut() {
            g.tick_frame(ctx, dt, Some(&mut *frame));
            g.track_displayed();
        }
    }

    pub(super) fn output_delay(&self) -> u64 {
        if !self.studio.live {
            return u64::MAX;
        }
        self.studio
            .grids
            .values()
            .map(|g| g.wake_ms())
            .min()
            .unwrap_or(750)
    }

    pub(super) fn show_outputs(&mut self, ctx: &Context) {
        for o in &self.studio.outputs {
            let source = self
                .studio
                .grids
                .get(&o.screen.key)
                .map_or(&*self, Box::as_ref);
            if source.output_window(ctx, &o.screen, Some(o)) {
                self.stop_outputs();
                self.settings = true;
                self.tab = Panel::Screens;
                ctx.request_repaint();
                break;
            }
        }
    }

    fn names(&mut self) -> Vec<String> {
        if self.studio.names.is_none() {
            match self.store.workspaces() {
                Ok(list) => self.studio.names = Some(list.into_keys().collect()),
                Err(e) => {
                    self.message = e.to_string();
                    self.studio.names = Some(vec![]);
                }
            }
        }
        self.studio.names.clone().unwrap_or_default()
    }

    pub fn launch_workspace(
        &mut self,
        requested: Option<String>,
        use_default: bool,
    ) -> io::Result<()> {
        self.startup = self.store.startup()?;
        if let Some(name) = requested.or_else(|| self.startup.clone().filter(|_| use_default)) {
            self.restore(&name)?;
            self.displays.screens = crate::display::screens()?;
            self.start_outputs()?;
        }
        Ok(())
    }

    pub(super) fn workspace_picker(&mut self, ui: &mut Ui) {
        if let Some(name) = &self.startup {
            ui.label(format!("On launch: {name}"));
            if ui.button("Turn off automatic start").clicked() {
                let result = self.store.set_startup(None);
                if result.is_ok() {
                    self.startup = None;
                }
                self.note(result);
            }
        }
        let names = self.names();
        if names.is_empty() {
            return;
        }
        ui.collapsing("Open a workspace", |ui| {
            for name in names {
                if action(ui, &name) {
                    let result = self.restore(&name);
                    self.note(result);
                }
            }
        });
    }

    fn save_controls(&mut self, ui: &mut Ui) {
        section(ui, "Saved workspaces");
        let known = self.names();
        ui.add(
            egui::TextEdit::singleline(&mut self.studio.name)
                .hint_text("Workspace name")
                .char_limit(80),
        );
        let name = self.studio.name.trim().to_owned();
        let existing = known.contains(&name);
        ui.horizontal_wrapped(|ui| {
            let save = ui
                .add_enabled(
                    !name.is_empty(),
                    egui::Button::new(if existing {
                        "Update workspace"
                    } else {
                        "Save workspace"
                    }),
                )
                .clicked();
            let delete = existing
                && ui.button("Delete").clicked()
                && rfd::MessageDialog::new()
                    .set_title("Delete workspace?")
                    .set_description(&name)
                    .set_buttons(rfd::MessageButtons::YesNo)
                    .show()
                    == rfd::MessageDialogResult::Yes;
            if save || delete {
                let result =
                    self.store
                        .save_workspace(&name, save.then(|| self.snapshot()), existing);
                if result.is_ok() {
                    self.message = if delete {
                        "Workspace deleted."
                    } else {
                        "Workspace saved."
                    }
                    .into();
                    self.dirty &= !save;
                    if delete && self.startup.as_deref() == Some(&name) {
                        self.startup = None;
                    }
                }
                self.note(result);
                self.studio.names = None;
            }
            if ui.button("Refresh").clicked() {
                self.studio.names = None;
            }
        });
        if existing
            && self.startup.as_deref() != Some(&name)
            && action(ui, "Start this saved workspace when the app opens")
        {
            let result = self.store.set_startup(Some(&name));
            if result.is_ok() {
                self.startup = Some(name);
            }
            self.note(result);
        }
        self.workspace_picker(ui);
    }

    fn pause_grids(&mut self, paused: bool) {
        self.wall.paused = paused;
        for g in self.studio.grids.values_mut() {
            g.wall.paused = paused;
        }
    }

    pub(super) fn screens_panel(&mut self, ui: &mut Ui, ctx: &Context) {
        section(ui, "Workspace controls");
        if self.studio.live {
            if action(ui, "Stop outputs") {
                self.stop_outputs();
            }
        } else if action(ui, "Start outputs") {
            let result = self.start_outputs();
            self.note(result);
            ctx.request_repaint();
        }
        ui.small("Press Esc or double-click an output to stop all outputs.");
        ui.horizontal_wrapped(|ui| {
            if ui.button("Pause all").clicked() {
                self.pause_grids(true);
            }
            if ui.button("Resume all").clicked() {
                self.pause_grids(false);
            }
            if ui.button("Shuffle all").clicked() {
                self.shuffle();
                for g in self.studio.grids.values_mut() {
                    g.shuffle();
                }
            }
        });
        ui.small("Mirror shows the main grid. Span joins screens in the Windows layout. Separate gives a screen its own grid.");
        let screens = self.displays.screens.clone();
        let live = self.studio.live;
        ui.add_enabled_ui(!live, |ui| {
            let options = &mut self.studio.options;
            let mut sync = options.interval != 0;
            if ui.checkbox(&mut sync, "Rotate grids together").changed() {
                options.interval = if sync { 10 } else { 0 };
            }
            if sync {
                ui.add(egui::Slider::new(&mut options.interval, 3..=120).text("Seconds"));
                ui.small("Unlocked tiles rotate together in Slideshow and Dynamic modes.");
            }
            if self.studio.roles.values().any(|&r| r == Role::Span) {
                section(ui, "Monitor frame compensation");
                ui.small("Hide pixels behind the frames between adjacent screens.");
                ui.add(
                    egui::Slider::new(&mut options.bezel[0], 0..=500).text("Between columns (px)"),
                );
                ui.add(egui::Slider::new(&mut options.bezel[1], 0..=500).text("Between rows (px)"));
            }
        });
        for (i, s) in screens.iter().enumerate() {
            ui.push_id(&s.key, |ui| {
                section(
                    ui,
                    &format!(
                        "{} · {} × {} · ({}, {}){}",
                        i + 1,
                        s.width,
                        s.height,
                        s.x,
                        s.y,
                        if (s.x, s.y) == (0, 0) {
                            " · Primary"
                        } else {
                            ""
                        }
                    ),
                );
                let mut role = self.studio.roles.get(&s.key).copied().unwrap_or_default();
                if ui
                    .add_enabled_ui(!live, |ui| {
                        choice(
                            ui,
                            &mut role,
                            &[Role::Off, Role::Mirror, Role::Separate, Role::Span],
                        )
                    })
                    .inner
                {
                    self.assign(&s.key, role);
                }
                if let Some(g) = self.studio.grids.get_mut(&s.key) {
                    if action(ui, "Choose media folder")
                        && let Some(path) = rfd::FileDialog::new().pick_folder()
                    {
                        g.viewport = [s.width as f32, s.height as f32];
                        g.open(path);
                    }
                    ui.collapsing("Grid and folders", |ui| g.layout_settings(ui));
                    ui.collapsing("Playback", |ui| g.playback_settings(ui, ctx));
                    if !g.message.is_empty() {
                        ui.label(&g.message);
                    }
                }
            });
        }
        for (key, role) in self.studio.roles.clone() {
            if screens.iter().any(|s| s.key == key) {
                continue;
            }
            ui.push_id(&key, |ui| {
                section(ui, &format!("Disconnected display · {role:?}"));
                if let Some(g) = self.studio.grids.get(&key) {
                    for p in &g.wall.folders {
                        ui.label(p.display().to_string());
                    }
                }
                for (i, s) in screens.iter().enumerate() {
                    if !self.studio.roles.contains_key(&s.key)
                        && ui.button(format!("Move to screen {}", i + 1)).clicked()
                    {
                        if let Some(grid) = self.studio.grids.remove(&key) {
                            self.studio.grids.insert(s.key.clone(), grid);
                        }
                        self.studio.roles.remove(&key);
                        self.studio.roles.insert(s.key.clone(), role);
                    }
                }
                if ui.button("Forget display").clicked() {
                    self.assign(&key, Role::Off);
                    self.studio.inactive.remove(&key);
                }
            });
        }
        self.save_controls(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use workspace::screen;
    #[test]
    fn shared_clock_advances_unlocked_tiles_once_and_freezes_while_paused() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = App::new(dir.path().into(), false);
        let first = dir.path().join("first.png");
        let next = dir.path().join("next.png");
        let locked = dir.path().join("locked.png");
        a.wall.grid(2, a.viewport);
        a.wall.tiles[0].file = Some(first.clone());
        a.wall.tiles[0].rules.seconds = 1;
        a.wall.tiles[1].file = Some(locked.clone());
        a.wall.tiles[1].locked = true;
        a.displays.screens = vec![screen("b", 1920, 0)];
        a.assign("b", Role::Separate);
        a.studio.options.interval = 3;
        a.start_outputs().unwrap();
        a.pool.replace(vec![next.clone()]);
        let b = a.studio.grids.get_mut("b").unwrap();
        b.wall.tiles[0].rules.seconds = 15;
        b.pool.replace(vec![next.clone()]);
        let ctx = Context::default();
        for (dt, paused, expected) in [(2., false, &first), (2., true, &first), (1., false, &next)]
        {
            a.pause_grids(paused);
            a.advance_rotation(dt);
            a.playback(&ctx, dt, None);
            let b = a.studio.grids.get_mut("b").unwrap();
            b.playback(&ctx, dt, None);
            for grid in [&a, &a.studio.grids["b"]] {
                assert_eq!(grid.wall.tiles[0].file.as_ref(), Some(expected));
                assert_eq!(grid.wall.tiles[1].file.as_ref(), Some(&locked));
            }
        }
        a.advance_rotation(0.1);
        assert!(a.rotation_due.unwrap() > 2.8);
        a.stop_outputs();
        assert!(a.rotation_due.is_none());
    }

    #[test]
    fn startup_is_optional_and_legacy_workspaces_have_no_timing_or_bezels() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = App::new(dir.path().into(), false);
        a.wall.grid(1, a.viewport);
        a.assign("missing", Role::Mirror);
        let mut legacy = serde_json::to_value(a.snapshot()).unwrap();
        legacy.as_object_mut().unwrap().remove("options");
        let w: Workspace = serde_json::from_value(legacy).unwrap();
        assert_eq!(w.options, Options::default());
        a.store.save_workspace("Wall", Some(w), false).unwrap();
        assert_eq!(a.store.startup().unwrap(), None);
        a.store.set_startup(Some("Wall")).unwrap();
        let mut b = App::new(dir.path().into(), false);
        b.launch_workspace(None, false).unwrap();
        assert!(b.wall.tiles.is_empty());
        assert!(b.launch_workspace(None, true).is_err());
        assert!(!b.studio.live);
        assert_eq!(b.studio.name, "Wall");
        b.store.save_workspace("Wall", None, true).unwrap();
        assert_eq!(b.store.startup().unwrap(), None);
    }
    #[test]
    fn launch_saved_workspace_on_an_attached_screen() {
        let Ok(screens) = crate::display::screens() else {
            return;
        };
        let Some(s) = screens.iter().find(|s| {
            !screens
                .iter()
                .any(|other| other.key != s.key && (s.x, s.y) == (other.x, other.y))
        }) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let mut a = App::new(dir.path().into(), false);
        a.wall.grid(2, a.viewport);
        a.assign(&s.key, Role::Mirror);
        a.studio.options = Options {
            interval: 7,
            bezel: [80, 30],
        };
        a.store
            .save_workspace("Wall", Some(a.snapshot()), false)
            .unwrap();
        a.store.set_startup(Some("Wall")).unwrap();
        let mut b = App::new(dir.path().into(), false);
        b.launch_workspace(None, true).unwrap();
        assert!(b.studio.live);
        assert_eq!(b.studio.options, a.studio.options);
        b.stop_outputs();
        b.store.set_startup(None).unwrap();
        b.launch_workspace(Some("Wall".into()), false).unwrap();
        assert!(b.studio.live);
    }

    #[test]
    fn separate_grids_restore_and_stop_on_display_changes() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = App::new(dir.path().into(), false);
        a.wall.grid(2, a.viewport);
        a.wall.tiles[0].video.muted = false;
        a.displays.screens = vec![screen("a", 0, 0), screen("b", 1920, 0)];
        a.assign("a", Role::Mirror);
        a.assign("b", Role::Separate);
        let b = a.studio.grids.get_mut("b").unwrap();
        assert!(b.wall.tiles[0].video.muted);
        b.wall.grid(3, b.viewport);
        a.pause_grids(true);
        assert!(a.studio.grids["b"].wall.paused);
        let saved = a.snapshot();
        a.store
            .save_workspace("Desk", Some(saved.clone()), false)
            .unwrap();
        assert!(
            a.store
                .save_workspace("Desk", Some(saved.clone()), false)
                .is_err()
        );
        let mut invalid = saved.clone();
        invalid.grids.clear();
        assert!(a.store.save_workspace("Desk", Some(invalid), true).is_err());
        a.assign("b", Role::Off);
        assert!(a.snapshot().grids.is_empty());
        a.assign("b", Role::Separate);
        assert_eq!(a.studio.grids["b"].wall, saved.grids["b"]);
        a.restore("Desk").unwrap();
        assert_eq!(a.wall, saved.main);
        assert_eq!(a.studio.grids["b"].wall, saved.grids["b"]);
        a.start_outputs().unwrap();
        a.displays.screens[1].x = -1920;
        a.check_outputs();
        assert!(!a.studio.live);
        a.start_outputs().unwrap();
        a.displays.screens.pop();
        a.check_outputs();
        assert!(!a.studio.live);
        assert!(a.start_outputs().is_err());
        assert_eq!(a.studio.grids["b"].wall.tiles.len(), 3);
        a.store.save_workspace("Desk", None, true).unwrap();
        assert!(a.store.workspaces().unwrap().is_empty());
    }
}
