use super::*;
use eframe::egui::*;
use rfd::{FileDialog, MessageButtons, MessageDialog, MessageDialogResult};

pub(super) fn choice<T: Copy + PartialEq + std::fmt::Debug>(
    ui: &mut Ui,
    selected: &mut T,
    items: &[T],
) -> bool {
    let old = *selected;
    ui.horizontal_wrapped(|ui| {
        for &item in items {
            ui.selectable_value(selected, item, format!("{item:?}"));
        }
    });
    old != *selected
}
pub(super) fn action(ui: &mut Ui, label: &str) -> bool {
    ui.add_sized([ui.available_width(), 32.], Button::new(label))
        .clicked()
}
pub(super) fn section(ui: &mut Ui, label: &str) {
    ui.add_space(8.);
    ui.separator();
    ui.add_space(4.);
    ui.strong(label);
}
impl App {
    pub(super) fn leave(&mut self) -> bool {
        if !self.dirty {
            return true;
        }
        match MessageDialog::new()
            .set_title("Unsaved layout")
            .set_description("Save your changes before leaving?")
            .set_buttons(MessageButtons::YesNoCancel)
            .show()
        {
            MessageDialogResult::Yes => {
                let result = self.save(self.selected.is_some());
                let ok = result.is_ok();
                self.note(result);
                ok
            }
            MessageDialogResult::No => true,
            _ => false,
        }
    }
    fn folder(&mut self, add: bool) {
        if let Some(p) = FileDialog::new()
            .set_title("Select media folder")
            .pick_folder()
        {
            if add {
                if self.wall.folders.len() < 16 && !self.wall.folders.contains(&p) {
                    self.edit();
                    self.wall.folders.push(p);
                    self.pool.credit.fill(0);
                    self.scan()
                }
            } else if self.leave() {
                self.open(p);
                self.settings = false;
            }
        }
    }
    fn welcome(&mut self, ctx: &Context) {
        Area::new(Id::new("welcome"))
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .movable(false)
            .show(ctx, |ui| {
                ui.set_width(390.);
                ui.vertical_centered(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(70., 56.), Sense::hover());
                    for (x, y, w, h, c) in [
                        (0., 0., 37., 56., [101, 225, 199]),
                        (42., 0., 28., 21., [198, 219, 255]),
                        (42., 26., 28., 30., [105, 137, 226]),
                    ] {
                        ui.painter().rect_filled(
                            Rect::from_min_size(r.min + vec2(x, y), vec2(w, h)),
                            5.,
                            Color32::from_rgb(c[0], c[1], c[2]),
                        );
                    }
                    ui.add_space(18.);
                    ui.label(
                        RichText::new("Multi-Display")
                            .size(34.)
                            .strong()
                            .color(Color32::WHITE),
                    );
                    ui.add_space(8.);
                    ui.label("Arrange local photos and videos in a grid.");
                    ui.add_space(24.);
                    if ui
                        .add_sized(
                            [228., 43.],
                            Button::new(
                                RichText::new("Open media folder")
                                    .strong()
                                    .color(Color32::BLACK),
                            )
                            .fill(Color32::from_rgb(101, 225, 199)),
                        )
                        .clicked()
                    {
                        self.folder(false)
                    }
                    let path = self.store.0.join("session.json");
                    if path.exists()
                        && ui
                            .add_sized([228., 36.], Button::new("Resume last session"))
                            .clicked()
                    {
                        match store::read::<Wall>(&path).and_then(|w| {
                            store::validate(&w)?;
                            Ok(w)
                        }) {
                            Ok(w) => {
                                self.wall = w;
                                self.reset()
                            }
                            Err(e) => self.message = e.to_string(),
                        }
                    }
                    ui.add_space(9.);
                    self.workspace_picker(ui);
                    ui.weak("Or drop files here");
                    ui.small(concat!("Rust ", env!("CARGO_PKG_VERSION")));
                });
            });
    }
    fn saved(&mut self, ui: &mut Ui) {
        section(ui, "Saved layouts");
        for i in 0..self.presets.len() {
            let p = &self.presets[i];
            let (id, kind, name) = (p.id, p.kind, p.name.clone());
            if ui
                .selectable_label(
                    self.selected == Some(id),
                    format!(
                        "{}   ·   {:?}   ·   {} tiles",
                        name,
                        kind,
                        p.wall.tiles.len()
                    ),
                )
                .on_hover_ui(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(220., 140.), Sense::hover());
                    for tile in &p.wall.tiles {
                        let a = tile.area;
                        let rect = Rect::from_min_max(
                            r.min + vec2(a.left * 220., a.top * 140.),
                            r.min + vec2(a.right * 220., a.bottom * 140.),
                        )
                        .shrink(1.);
                        ui.painter().rect_filled(
                            rect,
                            1.,
                            if tile.locked {
                                Color32::from_rgb(50, 130, 115)
                            } else {
                                Color32::DARK_GRAY
                            },
                        );
                        if let Some(path) = &tile.file {
                            self.library.request(path, 192);
                            if let Some(pic) = self.library.pictures.get(&(path.clone(), 192)) {
                                ui.painter().image(
                                    pic.texture.id(),
                                    rect,
                                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                                    Color32::WHITE,
                                );
                            }
                        }
                    }
                })
                .clicked()
            {
                let mut w = p.wall.clone();
                if self.leave() {
                    if kind == Save::Template {
                        w.folders = self.wall.folders.clone();
                        w.loose = self.wall.loose.clone();
                    }
                    self.wall = w;
                    self.reset();
                    self.selected = Some(id);
                    self.title = name;
                    self.save_kind = kind;
                    return;
                }
            }
        }
        section(ui, "Save as");
        if choice(
            ui,
            &mut self.save_kind,
            &[Save::Layout, Save::Exact, Save::Template],
        ) {
            self.selected = None
        }
        ui.weak(match self.save_kind {
            Save::Layout => "Keep the layout and locked files.",
            Save::Exact => "Keep every file, crop and playback position.",
            Save::Template => "Use the layout with any folder.",
        });
        ui.add(
            TextEdit::singleline(&mut self.title)
                .hint_text("Layout name")
                .char_limit(80),
        );
        ui.horizontal(|ui| {
            if ui.button("Save new").clicked() {
                let r = self.save(false);
                self.note(r)
            }
            if ui
                .add_enabled(self.selected.is_some(), Button::new("Overwrite"))
                .clicked()
            {
                let r = self.save(true);
                self.note(r)
            }
        });
        if let Some(id) = self.selected
            && ui.button("Delete saved layout").clicked()
            && MessageDialog::new()
                .set_title("Delete saved layout?")
                .set_description("The current grid will stay open.")
                .set_buttons(MessageButtons::YesNo)
                .show()
                == MessageDialogResult::Yes
        {
            match self
                .store
                .change(self.owner(self.save_kind), Some(id), None)
            {
                Ok(()) => {
                    self.selected = None;
                    self.title.clear();
                    self.reload_presets()
                }
                Err(e) => self.message = e.to_string(),
            }
        }
        if action(ui, "Remember for next launch") {
            let r = self.remember();
            self.note(r)
        }
        if self.dirty {
            ui.label("Unsaved changes");
        }
        section(ui, "Ignored files");
        for path in self.wall.ignored.clone() {
            if ui
                .button(format!(
                    "Restore  {}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                ))
                .clicked()
            {
                self.edit();
                self.wall.ignored.remove(&path);
                self.fill()
            }
        }
    }
    pub(super) fn layout_settings(&mut self, ui: &mut Ui) {
        let before = self.wall.clone();
        let mut n = self.wall.tiles.len();
        let s = &mut self.wall.settings;
        section(ui, "Grid mode");
        let mode = choice(
            ui,
            &mut s.layout,
            &[Mode::Uniform, Mode::Masonry, Mode::Smart],
        );
        let slots = ui
            .add(Slider::new(&mut n, 1..=48).text("Visible tiles"))
            .changed();
        ui.add(
            Slider::new(&mut s.gap, 0.0..=24.)
                .integer()
                .text("Gap (px)"),
        );
        choice_fit(ui, &mut s.fit);
        ui.checkbox(&mut s.snap, "Snap dividers into alignment");
        ui.checkbox(&mut s.redraw, "Redraw grid on rotation");
        if mode || slots {
            self.wall.grid(n, self.viewport);
            self.cancel_selection();
            self.fill();
            self.arrange()
        } else if before.settings.gap != self.wall.settings.gap
            && self.wall.settings.layout == Mode::Smart
            && !self.wall.manual
        {
            self.resize_at = Some(Instant::now());
        }
        if action(ui, "Optimize current grid") {
            self.wall.settings.layout = Mode::Smart;
            self.wall.manual = true;
            self.arrange();
        }
        if self.job.is_some() {
            ui.spinner();
        }
        section(ui, "Source folders");
        let multiple = self.wall.folders.len() > 1;
        if multiple {
            ui.checkbox(&mut self.wall.settings.mix_folders, "Mix folders by weight");
        }
        let mix = multiple && self.wall.settings.mix_folders;
        if mix {
            ui.weak("A weight of 2 gives a folder twice as many turns as 1 when both have a suitable file.");
            if !self.wall.loose.is_empty() {
                ui.weak("Dropped files outside these folders share a weight of 1.");
            }
        }
        let mut remove = None;
        for (i, p) in self.wall.folders.clone().iter().enumerate() {
            ui.horizontal(|ui| {
                if mix {
                    let weights = &mut self.wall.settings.folder_weights;
                    let mut weight = weights.get(i).copied().unwrap_or(1);
                    if ui
                        .add(DragValue::new(&mut weight).range(1..=10).prefix("× "))
                        .on_hover_text("Folder weight (1–10)")
                        .changed()
                    {
                        weights.resize(self.wall.folders.len(), 1);
                        weights[i] = weight;
                    }
                }
                if i > 0 && ui.small_button("Remove").clicked() {
                    remove = Some(i);
                }
                ui.add(Label::new(p.display().to_string()).truncate())
                    .on_hover_text(p.display().to_string());
            });
        }
        if let Some(i) = remove {
            let p = self.wall.folders.remove(i);
            if self.wall.settings.folder_weights.len() > i {
                self.wall.settings.folder_weights.remove(i);
            }
            for t in &mut self.wall.tiles {
                if t.rules.source.as_ref() == Some(&p) {
                    t.rules.source = None;
                }
            }
            self.scan();
        }
        if before.settings.mix_folders != self.wall.settings.mix_folders
            || before.settings.folder_weights != self.wall.settings.folder_weights
            || remove.is_some()
        {
            self.pool.credit.fill(0);
            self.upcoming = None;
        }
        if mix && self.loading.is_none() && action(ui, "Shuffle unlocked tiles now") {
            self.shuffle();
        }
        if ui
            .add_enabled(self.wall.folders.len() < 16, Button::new("Add folder"))
            .clicked()
        {
            self.folder(true);
            return;
        }
        if ui
            .checkbox(&mut self.wall.settings.recursive, "Include subfolders")
            .changed()
            | ui.checkbox(&mut self.wall.settings.watch, "Watch for file changes")
                .changed()
        {
            self.scan()
        }
        if before != self.wall {
            self.history.save(&before);
            self.dirty = true
        }
    }
    pub(super) fn playback_settings(&mut self, ui: &mut Ui, ctx: &Context) {
        let before = self.wall.clone();
        let s = &mut self.wall.settings;
        section(ui, "Playback mode");
        ui.add(
            Slider::new(&mut s.crossfade_ms, 0..=1500)
                .step_by(50.)
                .suffix(" ms")
                .text("Crossfade"),
        )
        .on_hover_text(
            "Blend files during rotation, shuffle and browsing. Set to 0 for an immediate switch.",
        );
        if ui
            .checkbox(&mut s.smart_shuffle, "Smart shuffle")
            .on_hover_text("Show unseen files first. Then prefer the least recently shown files.")
            .changed()
        {
            self.upcoming = None;
            self.pool.seen.clear();
        }
        ui.checkbox(&mut s.preload, "Preload upcoming tiles");
        ui.checkbox(&mut s.proxies, "Cache smaller videos for large grids")
            .on_hover_text("Create silent playback copies for demanding tiles. The cache uses up to 1 GiB in local app data. Audio still comes from the original.");
        if s.proxies {
            ui.weak(self.proxies.status());
        }
        let dynamic = choice(
            ui,
            &mut s.play,
            &[Play::Static, Play::Slideshow, Play::Dynamic],
        ) && s.play == Play::Dynamic;
        ui.add(
            Slider::new(&mut s.seconds, 3.0..=120.)
                .integer()
                .text("Photo time (s)"),
        );
        let filter = choice(ui, &mut s.filter, &[Kind::Mixed, Kind::Image, Kind::Video]);
        ui.checkbox(&mut s.video_loop, "Loop videos");
        ui.checkbox(&mut s.favourites, "Favourites only");
        ui.checkbox(&mut s.audio_focus, "One audible video at a time");
        ui.checkbox(&mut s.random_start, "Random video starts");
        ui.checkbox(&mut s.hover, "Hold tile while hovering");
        ui.checkbox(&mut s.match_shape, "Prefer similar shapes");
        ui.add(Slider::new(&mut s.limit, 0..=48).text("Video limit"));
        let mut target = s.target.is_some();
        if ui.checkbox(&mut target, "Set a video target").changed() {
            s.target = target.then_some(1)
        }
        if let Some(t) = &mut s.target {
            ui.add(Slider::new(t, 0..=48).text("Video target"));
        }
        if self.wall.settings.audio_focus
            && !before.settings.audio_focus
            && let Some(i) = self.wall.tiles.iter().position(|t| !t.video.muted)
        {
            self.audio_focus(i)
        }
        if dynamic {
            self.wall.settings.layout = Mode::Smart;
            self.wall.manual = false;
            self.arrange()
        }
        if filter
            || self.wall.settings.favourites != before.settings.favourites
            || self.wall.settings.limit != before.settings.limit
            || self.wall.settings.target != before.settings.target
        {
            self.shuffle()
        }
        if self.wall != before {
            self.history.save(&before);
            self.dirty = true
        }
        if action(ui, "Shuffle unlocked") {
            self.edit();
            self.shuffle()
        }
        if action(
            ui,
            if self.wall.paused {
                "Resume all"
            } else {
                "Pause all"
            },
        ) {
            self.wall.paused ^= true
        }
        if self.satellite {
            return;
        }
        if action(ui, "Toggle fullscreen") {
            self.fullscreen ^= true;
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.fullscreen))
        }
        ui.checkbox(&mut self.performance.visible, "Performance overlay (F3)");
        section(ui, "Displays");
        if action(ui, "Screen workspaces") {
            self.tab = Panel::Screens;
        }
        if self.studio.live {
            if action(ui, "Stop workspace outputs") {
                self.stop_outputs();
            }
        } else {
            if self.displays.mirror.is_some() || self.displays.waiting.is_some() {
                if action(
                    ui,
                    if self.displays.waiting.is_some() {
                        "Cancel Cast"
                    } else {
                        "Stop showing grid"
                    },
                ) {
                    let r = self.displays.stop();
                    self.note(r)
                }
            } else if cfg!(windows) && action(ui, "Cast") {
                match crate::display::picker() {
                    Ok(()) => {
                        self.displays.extended = false;
                        self.displays.waiting =
                            Some((self.displays.screens.clone(), Instant::now()))
                    }
                    Err(e) => self.message = e.to_string(),
                }
            }
            for (i, s) in self.displays.screens.clone().into_iter().enumerate() {
                ui.label(format!("Display {}    {} × {}", i + 1, s.width, s.height));
                ui.horizontal(|ui| {
                    if ui.button("Move here").clicked() {
                        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
                        self.fullscreen = false;
                        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(
                            pos2(s.x as f32, s.y as f32) / ctx.pixels_per_point(),
                        ))
                    }
                    if ui.button("New window").clicked() {
                        let r = self.copy_window(&s.key);
                        self.note(r)
                    }
                    let current = ctx.input(|i| i.viewport().outer_rect).is_some_and(|r| {
                        Rect::from_min_size(
                            pos2(s.x as f32, s.y as f32),
                            vec2(s.width as f32, s.height as f32),
                        )
                        .contains(r.center() * ctx.pixels_per_point())
                    });
                    if ui
                        .add_enabled(
                            !current && self.displays.receiver.is_none(),
                            Button::new("Show grid"),
                        )
                        .clicked()
                    {
                        self.displays.mirror = Some(s)
                    }
                });
            }
        }
        section(ui, "Export");
        choice(ui, &mut self.output_width, &[1920, 2560, 3840]);
        if action(ui, "Save PNG") {
            self.export(false)
        }
        if action(
            ui,
            if self.recording.is_some() {
                "Stop recording"
            } else {
                "Record WebM"
            },
        ) {
            self.export(true)
        }
    }
    fn copy_window(&self, key: &str) -> io::Result<()> {
        let mut child = std::process::Command::new(std::env::current_exe()?)
            .args(["--copy", key])
            .stdin(std::process::Stdio::piped())
            .spawn()?;
        serde_json::to_writer(child.stdin.take().unwrap(), &self.wall)?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
    pub(super) fn controls(&mut self, ctx: &Context) {
        if self.wall.tiles.is_empty() {
            self.welcome(ctx)
        } else {
            self.toolbar(ctx);
            if !self.settings && self.last_move.elapsed().as_secs() < 3 {
                Area::new(Id::new("settings-toggle"))
                    .anchor(Align2::RIGHT_TOP, vec2(-14., 14.))
                    .movable(false)
                    .show(ctx, |ui| {
                        if ui.button(" ⚙  Settings ").clicked() {
                            self.settings = true;
                            self.menu = None
                        }
                    });
            }
            if self.settings {
                let mut open = true;
                Window::new("Settings")
                    .open(&mut open)
                    .default_width(345.)
                    .anchor(Align2::RIGHT_TOP, vec2(-10., 10.))
                    .max_height(ctx.screen_rect().height() - 60.)
                    .vscroll(true)
                    .show(ctx, |ui| {
                        if action(ui, "Open media folder") {
                            self.folder(false)
                        }
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(!self.history.undo.is_empty(), Button::new("Undo"))
                                .clicked()
                            {
                                self.travel(false)
                            }
                            if ui
                                .add_enabled(!self.history.redo.is_empty(), Button::new("Redo"))
                                .clicked()
                            {
                                self.travel(true)
                            }
                            if ui.button("Shortcuts").clicked() {
                                self.guide = true
                            }
                        });
                        choice(
                            ui,
                            &mut self.tab,
                            &[
                                Panel::Layout,
                                Panel::Playback,
                                Panel::History,
                                Panel::Saved,
                                Panel::Screens,
                            ],
                        );
                        match self.tab {
                            Panel::Layout => self.layout_settings(ui),
                            Panel::Playback => self.playback_settings(ui, ctx),
                            Panel::History => self.display_history(ui),
                            Panel::Saved => self.saved(ui),
                            Panel::Screens => self.screens_panel(ui, ctx),
                        }
                    });
                self.settings &= open;
            }
            if let Some(i) = self.menu.filter(|&i| i < self.wall.tiles.len()) {
                let mut open = true;
                Window::new(format!("Tile {}", i + 1))
                    .id(Id::new("tile"))
                    .open(&mut open)
                    .default_width(340.)
                    .vscroll(true)
                    .max_height(ctx.screen_rect().height() - 64.)
                    .show(ctx, |ui| self.tile_options(ui, i));
                if !open {
                    self.menu = None
                }
            }
        }
        if self.guide {
            Window::new("Gestures and shortcuts").open(&mut self.guide).show(ctx,|ui|{
    ui.label("Right-click to lock a tile. Double-click for spotlight.\nUse the wheel to zoom. Drag to pan or resize an edge.\nShift-drag to swap tiles. Ctrl-click adjoining tiles to merge.\nUse Shift-scroll or the arrow keys to browse.\nTab selects a tile. M opens its menu. Enter toggles its lock.\nH opens display history for the selected tile.\nCtrl+Z undoes an edit. Ctrl+Y restores it.\nS opens settings. Space pauses. F toggles fullscreen.\nEsc cancels a selection or closes the panel.");
   });
        }
        if !self.message.is_empty()
            || self.loading.is_some()
            || self.swap.is_some()
            || !self.merge.is_empty()
        {
            Area::new(Id::new("notice"))
                .anchor(Align2::CENTER_BOTTOM, vec2(0., -16.))
                .show(ctx, |ui| {
                    Frame::popup(ui.style()).show(ui, |ui| {
                        if !self.message.is_empty() {
                            ui.label(&self.message);
                            if ui.small_button("Dismiss").clicked() {
                                self.message.clear()
                            }
                        } else {
                            ui.label(if self.loading.is_some() {
                                "Scanning media…"
                            } else if self.swap.is_some() {
                                "Choose another tile to swap. Esc cancels."
                            } else {
                                "Select adjoining tiles. Esc cancels."
                            });
                        }
                    });
                });
        }
    }
}
fn choice_fit(ui: &mut Ui, fit: &mut bool) {
    ui.horizontal(|ui| {
        ui.selectable_value(fit, false, "Crop");
        ui.selectable_value(fit, true, "Fit");
    });
}
