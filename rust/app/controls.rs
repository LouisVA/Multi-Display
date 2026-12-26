use super::*;
use eframe::egui::*;
use rfd::{FileDialog, MessageButtons, MessageDialog, MessageDialogResult};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum ControlAction {
    ToggleSettings,
    StopOutputs,
}

// Draw the square and keycaps directly so the controls need no symbol font.
fn live_button(ui: &mut Ui, action: ControlAction, shortcut: bool) -> Response {
    let (label, key, width) = match action {
        ControlAction::ToggleSettings => ("Settings", "S", 112.),
        ControlAction::StopOutputs => ("Stop outputs", "Esc", if shortcut { 178. } else { 134. }),
    };
    let stop = action == ControlAction::StopOutputs;
    let size = vec2(width, 36.);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    let fill = if !stop {
        if response.hovered() {
            Color32::from_rgb(52, 73, 93)
        } else {
            Color32::from_rgb(43, 51, 66)
        }
    } else if response.is_pointer_button_down_on() {
        Color32::from_rgb(145, 29, 49)
    } else if response.hovered() {
        Color32::from_rgb(201, 49, 68)
    } else {
        Color32::from_rgb(174, 39, 58)
    };
    let ink = Color32::WHITE;
    let paint = ui.painter();
    paint.rect_filled(rect, 7., fill);
    if response.has_focus() {
        paint.rect_stroke(rect, 7., Stroke::new(1.5_f32, ink), StrokeKind::Inside);
    }
    let left = rect.left_center();
    if stop {
        paint.rect_filled(
            Rect::from_center_size(left + vec2(19., 0.), Vec2::splat(11.)),
            2.,
            ink,
        );
    }
    paint.text(
        left + vec2(if stop { 33. } else { 12. }, 0.),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(14.5),
        ink,
    );
    if shortcut {
        let w = if stop { 35. } else { 23. };
        let cap =
            Rect::from_center_size(rect.right_center() - vec2(10. + w / 2., 0.), vec2(w, 22.));
        paint.rect_filled(cap, 4., Color32::from_black_alpha(58));
        paint.text(
            cap.center(),
            Align2::CENTER_CENTER,
            key,
            FontId::proportional(12.5),
            ink,
        );
    }
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    if stop {
        response.on_hover_text("Return to the main window. All grids and settings stay loaded.")
    } else {
        response
    }
}

pub(super) fn output_bar(ctx: &Context, escape: bool) -> (Option<ControlAction>, bool) {
    let mut action = None;
    let width = if escape { 296. } else { 252. };
    let bar = Area::new(Id::new(("output-bar", ctx.viewport_id())))
        .anchor(Align2::RIGHT_TOP, vec2(-12., 12.))
        .movable(false)
        .order(Order::Foreground)
        .show(ctx, |ui| {
            Frame::new()
                .fill(Color32::from_rgb(23, 28, 37))
                .corner_radius(11)
                .stroke(Stroke::new(1_f32, Color32::from_rgb(68, 79, 96)))
                .inner_margin(6)
                .show(ui, |ui| {
                    ui.set_width(width);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.;
                        if live_button(ui, ControlAction::ToggleSettings, true).clicked() {
                            action = Some(ControlAction::ToggleSettings);
                        }
                        if live_button(ui, ControlAction::StopOutputs, escape).clicked() {
                            action = Some(ControlAction::StopOutputs);
                        }
                    });
                });
        });
    (action, bar.response.contains_pointer())
}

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
    ui.add_space(6.);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(label)
                .size(14.)
                .strong()
                .color(Color32::from_rgb(121, 225, 203)),
        );
        let rect = ui.available_rect_before_wrap();
        let y = ui.cursor().min.y + ui.spacing().interact_size.y * 0.5;
        ui.painter().hline(
            rect.x_range(),
            y,
            Stroke::new(1_f32, Color32::from_rgb(53, 64, 80)),
        );
    });
}
impl App {
    pub(super) fn leave(&mut self) -> bool {
        self.confirm_leave(if self.satellite {
            "Separate grid"
        } else {
            "Main grid"
        })
    }
    pub(super) fn confirm_leave(&mut self, label: &str) -> bool {
        if !self.dirty {
            return true;
        }
        match MessageDialog::new()
            .set_title(format!("Unsaved layout · {label}"))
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
                    if ui
                        .add_sized([228., 36.], Button::new("Open Electron layout"))
                        .clicked()
                    {
                        self.settings = true;
                        self.tab = Panel::Saved;
                    }
                    self.workspace_picker(ui);
                    ui.weak("Or drop files here");
                    ui.small(concat!("Rust ", env!("CARGO_PKG_VERSION")));
                });
            });
    }
    pub(super) fn layout_settings(&mut self, ui: &mut Ui) {
        let before = self.wall.clone();
        let mut n = self.wall.tiles.len();
        let s = &mut self.wall.settings;
        section(ui, "Framing");
        choice_fit(ui, &mut s.fit);
        let overrides = self
            .wall
            .tiles
            .iter()
            .filter(|t| t.crop.fit.is_some())
            .count();
        if overrides > 0 {
            ui.horizontal_wrapped(|ui| {
                ui.small(if overrides == 1 {
                    "1 tile uses its own framing.".to_string()
                } else {
                    format!("{overrides} tiles use their own framing.")
                });
                if ui
                    .small_button("Use grid framing")
                    .on_hover_text(
                        "Keep zoom and position. Remove individual Fit and Crop choices.",
                    )
                    .clicked()
                {
                    for t in &mut self.wall.tiles {
                        t.crop.fit = None;
                    }
                }
            });
        }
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
        ui.checkbox(&mut s.snap, "Snap dividers into alignment");
        ui.checkbox(&mut s.redraw, "Redraw grid on rotation");
        if mode || slots {
            self.wall.grid(n, self.output_size.unwrap_or(self.viewport));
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
        section(ui, "Play and rotate");
        let dynamic = choice(
            ui,
            &mut s.play,
            &[Play::Static, Play::Slideshow, Play::Dynamic],
        ) && s.play == Play::Dynamic;
        ui.small(match s.play {
            Play::Static => "Keep the current files until you change them.",
            Play::Slideshow => "Rotate unlocked tiles. Keep the current grid.",
            Play::Dynamic => "Rotate files and adjust the grid to their shapes.",
        });
        ui.add(
            Slider::new(&mut s.seconds, 3.0..=120.)
                .integer()
                .text("Photo time (s)"),
        );
        ui.add(
            Slider::new(&mut s.crossfade_ms, 0..=1500)
                .step_by(50.)
                .suffix(" ms")
                .text("Crossfade"),
        );
        if ui
            .checkbox(&mut s.smart_shuffle, "Smart shuffle")
            .on_hover_text("Prefer unseen files, then those shown least recently.")
            .changed()
        {
            self.upcoming = None;
            self.pool.seen.clear();
        }
        ui.checkbox(&mut s.hover, "Hold tile while hovering");
        section(ui, "Media");
        let filter = choice(ui, &mut s.filter, &[Kind::Mixed, Kind::Image, Kind::Video]);
        ui.checkbox(&mut s.favourites, "Favourites only");
        ui.checkbox(&mut s.match_shape, "Prefer similar shapes");
        section(ui, "Video and sound");
        ui.checkbox(&mut s.video_loop, "Loop videos");
        ui.checkbox(&mut s.random_start, "Random video starts");
        ui.checkbox(&mut s.audio_focus, "One audible video at a time");
        ui.add(Slider::new(&mut s.limit, 0..=48).text("Video limit"));
        let mut target = s.target.is_some();
        if ui.checkbox(&mut target, "Set a video target").changed() {
            s.target = target.then_some(1);
        }
        if let Some(t) = &mut s.target {
            ui.add(Slider::new(t, 0..=48).text("Video target"));
        }
        section(ui, "Performance");
        ui.checkbox(&mut s.preload, "Preload upcoming tiles");
        ui.checkbox(&mut s.proxies, "Cache smaller videos for large grids")
            .on_hover_text("Create silent playback copies. Audio comes from the original.");
        if s.proxies {
            ui.weak(self.proxies.status());
        }
        if !self.satellite {
            ui.checkbox(&mut self.performance.visible, "Performance overlay (F3)");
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
                "Resume this grid"
            } else {
                "Pause this grid"
            },
        ) {
            self.wall.paused = !self.wall.paused;
            ctx.request_repaint_of(ViewportId::ROOT);
        }
        if self.satellite {
            return;
        }
        if ctx.viewport_id() == ViewportId::ROOT && action(ui, "Toggle fullscreen") {
            self.fullscreen ^= true;
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.fullscreen))
        }
        if action(ui, "Set up screens") {
            self.tab = Panel::Screens;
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
    pub(super) fn single_display(&mut self, ui: &mut Ui, ctx: &Context) {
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
                    self.displays.waiting = Some((self.displays.screens.clone(), Instant::now()))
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

    pub(super) fn settings_undo(&mut self, ctx: &Context) {
        let redo = ctx.input(|i| {
            match (
                i.modifiers.command,
                i.key_pressed(Key::Z),
                i.key_pressed(Key::Y),
            ) {
                (true, true, _) => Some(false),
                (true, _, true) => Some(true),
                _ => None,
            }
        });
        if let Some(redo) = redo {
            if self.settings || self.studio.panel.is_some() {
                if self.tab != Panel::Screens {
                    self.editing_grid().travel(redo);
                }
            } else {
                self.travel(redo);
            }
        }
    }

    fn grid_toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("Open folder…").clicked() {
                self.folder(false);
            }
            if ui
                .add_enabled(!self.history.undo.is_empty(), Button::new("Undo"))
                .clicked()
            {
                self.travel(false);
            }
            if ui
                .add_enabled(!self.history.redo.is_empty(), Button::new("Redo"))
                .clicked()
            {
                self.travel(true);
            }
            let locked = self.wall.tiles.iter().filter(|t| t.locked).count();
            if let Some(title) = self.layout_label.as_deref() {
                ui.add(Label::new(RichText::new(title).small()).truncate())
                    .on_hover_text(format!("{title}  ·  {locked} locked"));
            } else {
                ui.small(format!(
                    "{} tiles  ·  {} locked",
                    self.wall.tiles.len(),
                    locked
                ));
            }
        });
    }

    fn grid_controls(&mut self, ui: &mut Ui, ctx: &Context, compact: bool) {
        let tab = self.tab;
        let live = self.studio.live;
        let shared_timer = self.studio.options.interval;
        let multiple = !self.studio.grids.is_empty();
        let grid = self.editing_grid();
        if compact {
            grid.grid_toolbar(ui);
        }
        if grid.satellite && !grid.message.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label(&grid.message);
                if ui.small_button("Dismiss").clicked() {
                    grid.message.clear();
                }
            });
        }
        grid.preview_panel = Some(tab);
        if grid.satellite && !live && matches!(tab, Panel::Saved | Panel::History) {
            // Thumbnails can load before Start outputs. Do not start a player.
            grid.library.poll(ctx, 0., true, None, None);
            if !grid.library.pending.is_empty() {
                ctx.request_repaint_after(std::time::Duration::from_millis(32));
            }
            if grid.library.pictures.len() > 512 {
                grid.library.pictures.clear();
            }
        }
        match tab {
            Panel::Layout => grid.layout_settings(ui),
            Panel::Playback => {
                if shared_timer != 0 {
                    ui.small(format!(
                        "All grids use the {shared_timer} s timer. Change it in Screens."
                    ));
                }
                grid.playback_settings(ui, ctx);
            }
            Panel::History => grid.display_history(ui),
            Panel::Saved => {
                if multiple && action(ui, "Save all grids in a workspace…") {
                    self.studio.focus_name = true;
                    self.tab = Panel::Screens;
                    return;
                }
                grid.saved(ui);
            }
            Panel::Screens => unreachable!("Screen assignments belong to the whole workspace"),
        }
    }

    pub(super) fn settings_window(&mut self, ctx: &Context) -> Option<ControlAction> {
        let mut action = None;
        let output = ctx.viewport_id() != ViewportId::ROOT;
        let width = (ctx.screen_rect().width() - 60.).clamp(280., 446.);
        let height = (ctx.screen_rect().height() - 58.).max(200.);
        Window::new("Settings")
            .id(Id::new(("settings", ctx.viewport_id())))
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .movable(false)
            .anchor(Align2::RIGHT_TOP, vec2(-12., 12.))
            .fixed_size(vec2(width, height))
            .frame(
                Frame::window(&ctx.style())
                    .fill(Color32::from_rgb(23, 28, 37))
                    .inner_margin(16)
                    .corner_radius(12),
            )
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
                ui.spacing_mut().interact_size.y = 26.;
                ui.spacing_mut().item_spacing = vec2(7., 7.);
                ui.spacing_mut().slider_width = width * 0.49;
                ui.style_mut()
                    .text_styles
                    .insert(TextStyle::Body, FontId::proportional(14.));
                ui.style_mut()
                    .text_styles
                    .insert(TextStyle::Button, FontId::proportional(14.));
                ui.style_mut()
                    .text_styles
                    .insert(TextStyle::Small, FontId::proportional(12.5));
                ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::from_rgb(43, 51, 66);
                ui.visuals_mut().widgets.hovered.weak_bg_fill = Color32::from_rgb(52, 73, 93);
                ui.visuals_mut().selection.bg_fill = Color32::from_rgb(25, 106, 94);
                ui.visuals_mut().override_text_color = Some(Color32::from_rgb(223, 230, 242));
                let live = self.studio.live;
                let header = vec2(width, if live { 36. } else { 28. });
                ui.allocate_ui_with_layout(header, Layout::left_to_right(Align::Center), |ui| {
                    ui.label(
                        RichText::new("Settings")
                            .size(if width < 360. { 17. } else { 21. })
                            .strong()
                            .color(Color32::WHITE),
                    );
                    if live && width >= 380. {
                        let accent = Color32::from_rgb(111, 227, 196);
                        let (dot, _) = ui.allocate_exact_size(vec2(7., 7.), Sense::hover());
                        ui.painter().circle_filled(dot.center(), 3.5, accent);
                        ui.label(RichText::new("Live").size(13.).color(accent));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if live && live_button(ui, ControlAction::StopOutputs, false).clicked() {
                            action = Some(ControlAction::StopOutputs);
                        }
                        let label = match (live, width < 360.) {
                            (true, false) => "Hide settings",
                            (true, true) => "Hide",
                            _ => "Close  ×",
                        };
                        if ui
                            .button(label)
                            .on_hover_text("Hide Settings (S or Esc)")
                            .clicked()
                        {
                            action = Some(ControlAction::ToggleSettings);
                        }
                        if !output && !live && ui.button("Shortcuts").clicked() {
                            self.guide = true;
                        }
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.;
                    let button_width = ((width - 12.) / 5.).max(68.).floor();
                    for (panel, label) in [
                        (Panel::Layout, "Layout"),
                        (Panel::Playback, "Playback"),
                        (Panel::Saved, "Saved"),
                        (Panel::History, "History"),
                        (Panel::Screens, "Screens"),
                    ] {
                        let active = self.tab == panel;
                        if ui
                            .add_sized(
                                [button_width, 33.],
                                Button::new(label).corner_radius(6).selected(active),
                            )
                            .clicked()
                        {
                            self.tab = panel;
                            if panel == Panel::Saved {
                                self.editing_grid().refresh_saved();
                            }
                        }
                    }
                });
                if self.tab != Panel::Screens {
                    self.grid_picker(ui, false);
                }
                let setup = self.tab == Panel::Screens;
                let id = (
                    ctx.viewport_id(),
                    self.tab,
                    self.studio.editing.as_ref().filter(|_| !setup),
                );
                let id = Id::new(id);
                let top = ui.min_rect().min.y;
                ui.push_id(id, |ui| {
                    let compact = height < 460.;
                    if !setup && !compact {
                        self.editing_grid().grid_toolbar(ui);
                    }
                    ui.separator();
                    let remaining = height - (ui.cursor().min.y - top);
                    ScrollArea::vertical()
                        .id_salt("settings-body")
                        .max_height(remaining.max(95.))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_width((width - 14.).min(ui.available_width()));
                            if setup {
                                self.screens_panel(ui, ctx);
                            } else {
                                self.grid_controls(ui, ctx, compact);
                            }
                            ui.add_space(4.);
                        });
                });
            });
        action
    }
    pub(super) fn controls(&mut self, ctx: &Context) {
        if self.wall.tiles.is_empty() {
            if self.settings {
                self.electron_picker(ctx);
            } else {
                self.welcome(ctx)
            }
        } else {
            self.toolbar(ctx);
            if self.studio.live {
                if self.live_controls(ctx, ViewportId::ROOT) {
                    self.return_to_screens(ctx);
                }
            } else if self.settings {
                if self.settings_window(ctx) == Some(ControlAction::ToggleSettings) {
                    self.settings = false;
                }
            } else if self.last_move.elapsed().as_secs() < 3 {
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
    ui.label("Right-click to lock a tile. Double-click for spotlight.\nUse the wheel to zoom. Drag to pan or resize an edge.\nShift-drag to swap tiles. Ctrl-click adjoining tiles to merge.\nUse Shift-scroll or the arrow keys to browse.\nTab selects a tile. M opens its menu. Enter toggles its lock.\nH opens display history for the selected tile.\nCtrl+Z undoes an edit. Ctrl+Y restores it.\nS opens settings. Space pauses. F toggles fullscreen.\nEsc cancels a selection or closes the panel.\nDuring playback on multiple screens, move the pointer to show Stop outputs.\nEsc hides Settings. With Settings closed, Esc stops all outputs.");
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
        let width = (ui.available_width() - ui.spacing().item_spacing.x) * 0.5;
        for (value, label) in [(false, "Crop  ·  Fill tile"), (true, "Fit  ·  Show all")] {
            if ui
                .add_sized([width, 32.], Button::new(label).selected(*fit == value))
                .clicked()
            {
                *fit = value;
            }
        }
    });
}
