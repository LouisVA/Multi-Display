use super::controls::{action, choice, section};
use super::targets::Pair;
use super::*;
use crate::workspace::{self, Options, Output, Role, Workspace};
use egui::{Context, Ui};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Studio {
    pub(super) live: bool,
    pub(super) panel: Option<egui::ViewportId>,
    pub(super) motion: Option<(egui::ViewportId, Instant)>,
    pub(super) started: Option<Instant>,
    pub(super) roles: BTreeMap<String, Role>,
    pub(super) grids: BTreeMap<String, Box<App>>,
    // None selects the main grid. An output window can edit any grid.
    pub(super) editing: Option<String>,
    pub(super) focus_name: bool,
    next_pair: Option<Pair>,
    // Keep edits across role changes without keeping inactive players or workers.
    inactive: BTreeMap<String, InactiveGrid>,
    pub(super) outputs: Vec<Output>,
    pub(super) options: Options,
    elapsed: f32,
    name: String,
    names: Option<Vec<String>>,
}

// Returning from Span or Mirror must keep the layout name and save destination,
// without retaining video decoders, directory watchers or background workers.
struct InactiveGrid {
    wall: Wall,
    title: String,
    label: Option<String>,
    selected: Option<u128>,
    kind: Save,
    dirty: bool,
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
            let mut grid = if let Some(saved) = self.studio.inactive.remove(key) {
                let mut grid = self.separate_grid(saved.wall);
                grid.title = saved.title;
                grid.layout_label = saved.label;
                grid.selected = saved.selected;
                grid.save_kind = saved.kind;
                grid.dirty = saved.dirty;
                grid
            } else {
                let mut wall = self.wall.clone();
                for t in &mut wall.tiles {
                    t.video.muted = true;
                }
                self.separate_grid(wall)
            };
            if let Some(screen) = self.displays.screens.iter().find(|s| s.key == key) {
                grid.viewport = [screen.width as f32, screen.height as f32];
            }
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
            if self.studio.editing.as_deref() == Some(key) {
                self.studio.editing = None;
            }
            self.studio.inactive.insert(
                key.to_owned(),
                InactiveGrid {
                    wall: grid.wall,
                    title: grid.title,
                    label: grid.layout_label,
                    selected: grid.selected,
                    kind: grid.save_kind,
                    dirty: grid.dirty,
                },
            );
        }
    }

    pub(super) fn leave_workspace(&mut self) -> bool {
        if !self.leave() {
            return false;
        }
        let screens = &self.displays.screens;
        for (key, grid) in &mut self.studio.grids {
            let name = screens
                .iter()
                .find(|s| &s.key == key)
                .map(|s| super::targets::screen_name(s, screens))
                .unwrap_or_else(|| "Disconnected screen".into());
            if !grid.confirm_leave(&name) {
                self.studio.editing = Some(key.clone());
                return false;
            }
        }
        true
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
        if !self.leave_workspace() {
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
        self.apply_outputs(outputs);
        self.settings = false;
        self.studio.started = Some(Instant::now());
        Ok(())
    }

    fn apply_outputs(&mut self, outputs: Vec<Output>) {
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
    }

    pub(super) fn stop_outputs(&mut self) {
        if !self.studio.live {
            return;
        }
        self.studio.live = false;
        self.studio.next_pair = None;
        self.studio.panel = None;
        self.studio.motion = None;
        self.studio.started = None;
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
        if self
            .studio
            .editing
            .as_ref()
            .is_some_and(|key| !self.displays.screens.iter().any(|s| &s.key == key))
        {
            self.studio.editing = None;
            self.tab = Panel::Screens;
        }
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
        // A live Settings panel can update the span or stop all the outputs.
        for o in self.studio.outputs.clone() {
            if self.output_window(ctx, &o.screen, Some(&o)) || !self.studio.live {
                self.return_to_screens(ctx);
                break;
            }
        }
        self.finish_pair_change(ctx);
    }

    pub(super) fn return_to_screens(&mut self, ctx: &Context) {
        self.stop_outputs();
        self.settings = true;
        self.tab = Panel::Screens;
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
        ctx.request_repaint_of(egui::ViewportId::ROOT);
    }

    // All windows must finish drawing the previous grid before its players are released.
    pub(super) fn finish_pair_change(&mut self, ctx: &Context) {
        if let Some(pair) = self.studio.next_pair.take() {
            self.change_pair(pair);
            ctx.request_repaint();
        }
    }

    pub(super) fn choose_pair(&mut self, pair: Pair) {
        if self.studio.live {
            self.studio.next_pair = Some(pair);
        } else {
            self.change_pair(pair);
        }
    }

    fn change_pair(&mut self, pair: Pair) {
        let Some((primary, other)) = self.pair_screens() else {
            return;
        };
        let (a, b) = pair.roles();
        let roles = BTreeMap::from([(primary.key.clone(), a), (other.key.clone(), b)]);
        // Validate the new geometry before changing the current assignment.
        let outputs =
            match workspace::plan(&self.displays.screens, &roles, self.studio.options.bezel) {
                Ok(outputs) => outputs,
                Err(error) => {
                    self.message = error.to_string();
                    return;
                }
            };
        for (key, role) in roles {
            self.assign(&key, role);
        }
        if self.studio.live {
            self.apply_outputs(outputs);
            if let Some(id) = self.studio.panel {
                self.select_output_grid(id);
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
        let entry = ui.add(
            egui::TextEdit::singleline(&mut self.studio.name)
                .hint_text("Workspace name")
                .desired_width(ui.available_width())
                .char_limit(80),
        );
        if std::mem::take(&mut self.studio.focus_name) {
            entry.request_focus();
            entry.scroll_to_me(Some(egui::Align::Center));
        }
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
                    if save {
                        for grid in self.studio.grids.values_mut() {
                            grid.dirty = false;
                        }
                    }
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

    pub(super) fn pause_grids(&mut self, paused: bool) {
        self.wall.paused = paused;
        for g in self.studio.grids.values_mut() {
            g.wall.paused = paused;
        }
    }

    fn apply_live_options(&mut self, old: Options) -> io::Result<()> {
        if old.interval != self.studio.options.interval {
            self.studio.elapsed = 0.;
            self.rotation_due = None;
            for g in self.studio.grids.values_mut() {
                g.rotation_due = None;
            }
        }
        if old.bezel != self.studio.options.bezel {
            let outputs = workspace::plan(
                &self.displays.screens,
                &self.studio.roles,
                self.studio.options.bezel,
            )?;
            if let Some(span) = outputs.iter().find(|o| o.role == Role::Span) {
                self.output_size = Some(span.size);
                self.resize_at = Some(Instant::now());
            }
            self.studio.outputs = outputs;
        }
        Ok(())
    }
    pub(super) fn screens_panel(&mut self, ui: &mut Ui, ctx: &Context) {
        let screens = self.displays.screens.clone();
        let live = self.studio.live;
        let old = self.studio.options;
        let pair = self.pair_screens().is_some();
        if pair {
            self.pair_buttons(ui);
        }
        let custom = self.current_pair().is_none() && !self.studio.roles.is_empty();
        if !pair || custom {
            self.assignments(ui, &screens);
        }
        if !self.studio.grids.is_empty() {
            ui.small("Choose a screen to change its layout, framing or playback.");
            self.grid_picker(ui, true);
        }
        if live {
            ui.horizontal_wrapped(|ui| {
                let paused =
                    self.wall.paused && self.studio.grids.values().all(|grid| grid.wall.paused);
                if ui
                    .button(if paused { "Resume all" } else { "Pause all" })
                    .clicked()
                {
                    self.pause_grids(!paused);
                }
                if ui.button("Shuffle all").clicked() {
                    self.shuffle();
                    for g in self.studio.grids.values_mut() {
                        g.shuffle();
                    }
                }
            });
            ui.small("Select Stop outputs to return to the main window.");
        } else {
            let label = egui::RichText::new("Start outputs")
                .strong()
                .color(egui::Color32::from_rgb(12, 40, 36));
            if ui
                .add_enabled_ui(!self.studio.roles.is_empty(), |ui| {
                    ui.add_sized(
                        [ui.available_width(), 36.],
                        egui::Button::new(label).fill(egui::Color32::from_rgb(114, 223, 198)),
                    )
                })
                .inner
                .clicked()
            {
                self.message.clear();
                let result = self.start_outputs();
                self.note(result);
                ctx.request_repaint();
            }
            ui.small("Press S for Settings. Press Esc or select Stop outputs to return.");
        }
        if pair && !custom {
            ui.collapsing("Display assignments", |ui| self.assignments(ui, &screens));
        }
        self.save_controls(ui);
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
                        if self.studio.editing.as_ref() == Some(&key) {
                            self.studio.editing = Some(s.key.clone());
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
        section(ui, "Timing");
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
            ui.add(egui::Slider::new(&mut options.bezel[0], 0..=500).text("Column gap (px)"));
            ui.add(egui::Slider::new(&mut options.bezel[1], 0..=500).text("Row gap (px)"));
        }
        if live && old != self.studio.options {
            let result = self.apply_live_options(old);
            self.note(result);
        }
        if !self.studio.live {
            ui.collapsing("Cast and single-screen controls", |ui| {
                self.single_display(ui, ctx)
            });
            if self.displays.waiting.is_some() || self.displays.mirror.is_some() {
                ui.label("Stop the single-screen output before starting a workspace.");
            }
        }
    }

    fn assignments(&mut self, ui: &mut Ui, screens: &[crate::display::Screen]) {
        ui.small(if self.studio.live {
            "Stop outputs to reassign individual displays."
        } else {
            "Mirror shows the main grid. Span shares one wide grid. Separate gives a screen its own grid."
        });
        for s in screens {
            ui.push_id(&s.key, |ui| {
                let title = super::targets::screen_name(s, screens);
                section(
                    ui,
                    &format!(
                        "{title}  ·  {} × {}   ({}, {})",
                        s.width, s.height, s.x, s.y
                    ),
                );
                let mut role = self.studio.roles.get(&s.key).copied().unwrap_or_default();
                if self.studio.live {
                    ui.label(format!("{role:?}"));
                } else if choice(
                    ui,
                    &mut role,
                    &[Role::Off, Role::Mirror, Role::Separate, Role::Span],
                ) {
                    self.assign(&s.key, role);
                }
            });
        }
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
