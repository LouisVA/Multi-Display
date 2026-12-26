use super::*;
use crate::layout::Area as Bounds;
use eframe::egui::{Area as Overlay, *};

pub(super) enum Drag {
    Edge(usize, bool, Vec<Bounds>, Pos2),
    Pan(usize),
    Swap(usize),
}
const ACCENT: Color32 = Color32::from_rgb(98, 226, 194);

fn output_rect(screen: &crate::display::Screen, pixels_per_point: f32) -> Rect {
    Rect::from_min_size(
        pos2(screen.x as f32, screen.y as f32) / pixels_per_point,
        vec2(screen.width as f32, screen.height as f32) / pixels_per_point,
    )
}

#[test]
fn mirror_uses_output_scale_for_size_and_desktop_offset() {
    let mut screen = crate::display::Screen {
        key: "external".into(),
        x: 1920,
        y: 0,
        width: 1920,
        height: 1080,
        hz: 60.,
        wireless: false,
    };
    let output = output_rect(&screen, 1.);
    assert_eq!(output.min, pos2(1920., 0.));
    assert_eq!(output.size(), vec2(1920., 1080.));
    screen.x = -3840;
    screen.y = -120;
    let output = output_rect(&screen, 1.25);
    assert_eq!(output.min, pos2(-3072., -96.));
    assert_eq!(output.size(), vec2(1536., 864.));
}

pub(super) fn frame(a: Bounds, rect: Rect, gap: f32) -> Rect {
    let v = rect.size() + Vec2::splat(gap);
    Rect::from_min_max(
        rect.min + vec2(a.left * v.x, a.top * v.y),
        rect.min + vec2(a.right * v.x - gap, a.bottom * v.y - gap),
    )
}
impl App {
    fn draw(&self, ctx: &Context, output: bool) {
        self.draw_region(ctx, output, ctx.screen_rect(), self.wall.settings.gap);
    }
    fn draw_region(&self, ctx: &Context, output: bool, screen: Rect, gap: f32) {
        let painter = ctx.layer_painter(LayerId::background());
        painter.rect_filled(ctx.screen_rect(), 0., Color32::BLACK);
        for (i, t) in self.wall.tiles.iter().enumerate() {
            if self.spot.is_some_and(|j| j != i) && !output {
                continue;
            }
            let spotlight = self.spot == Some(i) && !output;
            let rect = if spotlight {
                screen
            } else {
                frame(self.display_area(i), screen, gap)
            };
            if !rect.is_positive() || !rect.intersects(ctx.screen_rect()) {
                continue;
            }
            let p = painter.with_clip_rect(rect);
            let layers = self.layers(i);
            if layers[0].is_some() {
                p.rect_filled(rect, 0., Color32::BLACK);
            }
            if layers.iter().any(Option::is_some) {
                let fit = Crop {
                    fit: Some(true),
                    ..Default::default()
                };
                for layer in layers.into_iter().flatten().filter(|l| l.weight > 0) {
                    let pic = layer.view;
                    let c = if spotlight { &fit } else { layer.crop };
                    let [x, y, w, h] = c.bounds(
                        rect.width(),
                        rect.height(),
                        pic.aspect(),
                        self.wall.settings.fit,
                    );
                    p.image(
                        pic.id(),
                        Rect::from_min_size(rect.min + vec2(x, y), vec2(w, h)),
                        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                        // Sum the weighted textures on black. This also fades
                        // transparent GIF pixels and the bars around fitted media.
                        if layer.weight == 255 {
                            Color32::WHITE
                        } else {
                            Color32::from_additive_luminance(layer.weight)
                        },
                    );
                }
            } else if !output {
                p.rect_filled(rect, 0., Color32::from_rgb(21, 24, 31));
                let label = match &t.file {
                    None => "Drop a file",
                    Some(path) if self.library.failed.contains(path) => {
                        "File missing or unreadable"
                    }
                    _ => "Loading…",
                };
                p.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional(14.),
                    Color32::GRAY,
                );
            }
            if output {
                continue;
            }
            if t.locked {
                p.rect_filled(
                    Rect::from_min_size(rect.min + vec2(8., 8.), vec2(58., 22.)),
                    5.,
                    Color32::from_black_alpha(185),
                );
                p.text(
                    rect.min + vec2(37., 19.),
                    Align2::CENTER_CENTER,
                    "Locked",
                    FontId::proportional(12.),
                    Color32::WHITE,
                );
            }
            if (self.keyboard && self.focus == i)
                || self.merge.contains(&i)
                || self.swap == Some(i)
                || (self.swap.is_some() || self.gallery_drag.is_some()) && self.hover == Some(i)
            {
                p.rect_stroke(rect, 0., Stroke::new(4_f32, ACCENT), StrokeKind::Inside);
            }
        }
    }
    pub(super) fn mirror(&mut self, ctx: &Context) {
        if let Some(s) = self.displays.mirror.clone() {
            self.output_window(ctx, &s, None);
        }
    }
    pub(super) fn output_window(
        &mut self,
        ctx: &Context,
        s: &crate::display::Screen,
        source: Option<&crate::workspace::Output>,
    ) -> bool {
        let mut stop = false;
        let id = ViewportId::from_hash_of(&s.key);
        // The parent scale is only a hint until the output window exists.
        let scale = ctx
            .input(|i| {
                i.raw
                    .viewports
                    .get(&id)
                    .and_then(|v| v.native_pixels_per_point)
            })
            .map_or_else(
                || ctx.pixels_per_point(),
                |native| native * ctx.zoom_factor(),
            );
        let target = output_rect(s, scale);
        let view = ViewportBuilder::default()
            .with_title("Multi-Display Output")
            .with_active(false)
            .with_decorations(false)
            .with_position(target.min)
            .with_inner_size(target.size())
            .with_fullscreen(true);
        // Native file pickers and confirmation dialogs must be visible while
        // editing on an output that covers the controller.
        let view = if source.is_some() {
            view.with_window_level(if self.studio.panel.is_none() {
                WindowLevel::AlwaysOnTop
            } else {
                WindowLevel::Normal
            })
        } else {
            view
        };
        ctx.show_viewport_immediate(id, view, |other, _| {
            // A monitor change can update the output DPI after creation.
            // Correct only real pixel differences, never rounding noise.
            let scale = other.pixels_per_point();
            let target = output_rect(s, scale);
            if let Some(actual) = other.input(|i| i.viewport().outer_rect) {
                if (actual.min - target.min).abs().max_elem() * scale >= 0.5 {
                    other.send_viewport_cmd(ViewportCommand::OuterPosition(target.min));
                }
                if (actual.size() - target.size()).abs().max_elem() * scale >= 0.5 {
                    other.send_viewport_cmd(ViewportCommand::InnerSize(target.size()));
                }
            }
            if let Some(o) = source {
                let screen = Rect::from_min_size(
                    pos2(o.origin[0], o.origin[1]) / scale,
                    vec2(o.size[0], o.size[1]) / scale,
                );
                let source = self.studio.grids.get(&s.key).map_or(&*self, Box::as_ref);
                source.draw_region(other, true, screen, source.wall.settings.gap / scale);
                stop = self.output_controls(other, id);
            } else {
                self.draw(other, true)
            }
        });
        stop
    }
    fn covering_output(&self, ctx: &Context) -> Option<ViewportId> {
        if !self.studio.live {
            return None;
        }
        let scale = ctx.pixels_per_point();
        let center = ctx
            .input(|i| i.viewport().outer_rect)
            .map(|r| r.center() * scale)
            .unwrap_or_default();
        self.studio
            .outputs
            .iter()
            .find(|o| output_rect(&o.screen, 1.).contains(center))
            .map(|o| ViewportId::from_hash_of(&o.screen.key))
    }
    fn hide_live_panel(&mut self, ctx: &Context) -> bool {
        let open = self
            .studio
            .panel
            .take()
            .or(self.settings.then_some(ViewportId::ROOT));
        let Some(id) = open else {
            return false;
        };
        self.settings = false;
        // Show the exit shortcut as soon as the user dismisses Settings.
        self.studio.motion = Some((id, Instant::now()));
        ctx.request_repaint_of(ViewportId::ROOT);
        true
    }

    fn toggle_panel(&mut self, ctx: &Context, id: ViewportId) {
        let root = id == ViewportId::ROOT;
        if self.studio.panel == Some(id) || (root && self.settings) {
            self.hide_live_panel(ctx);
            return;
        }
        self.settings = root;
        self.studio.panel = (!root).then_some(id);
        self.studio.started = None;
        self.studio.motion = None;
        self.menu = None;
        if !root {
            self.select_output_grid(id);
            if self.tab == Panel::Screens {
                self.tab = Panel::Layout;
            }
        }
        if ctx.viewport_id() != id {
            ctx.send_viewport_cmd_to(id, ViewportCommand::Focus);
        }
        ctx.request_repaint_of(ViewportId::ROOT);
    }

    // Only the active viewport owns Settings. Each output can stop the whole workspace.
    pub(super) fn live_controls(&mut self, ctx: &Context, id: ViewportId) -> bool {
        use super::controls::{self, ControlAction};
        let action = if self.studio.panel == Some(id) || (id == ViewportId::ROOT && self.settings) {
            self.settings_window(ctx)
        } else {
            if ctx.input(|i| {
                i.events.iter().any(|e| {
                    matches!(
                        e,
                        Event::PointerMoved(_) | Event::PointerButton { pressed: true, .. }
                    )
                })
            }) {
                self.studio.motion = Some((id, Instant::now()));
            }
            let starting = self
                .studio
                .started
                .is_some_and(|at| at.elapsed().as_secs() < 4);
            let active = self
                .studio
                .motion
                .is_some_and(|(on, at)| on == id && at.elapsed().as_secs() < 3);
            if !starting && !active {
                return false;
            }
            let (action, hovered) =
                controls::output_bar(ctx, self.studio.panel.is_none() && !self.settings);
            if hovered {
                self.studio.motion = Some((id, Instant::now()));
            }
            action
        };
        match action {
            None => (),
            Some(ControlAction::ToggleSettings) => self.toggle_panel(ctx, id),
            Some(ControlAction::StopOutputs) => return true,
        }
        false
    }
    pub(super) fn output_controls(&mut self, ctx: &Context, id: ViewportId) -> bool {
        if ctx.input(|i| i.viewport().close_requested()) {
            return true;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            return !self.hide_live_panel(ctx);
        }
        if !ctx.wants_keyboard_input() {
            if ctx.input(|i| i.key_pressed(Key::S)) {
                self.toggle_panel(ctx, id);
            }
            if ctx.input(|i| i.key_pressed(Key::Space)) {
                self.pause_grids(!self.wall.paused);
            }
            if self.studio.panel == Some(id) {
                self.settings_undo(ctx);
            }
        }
        if self.live_controls(ctx, id) {
            return true;
        }
        if self.studio.panel == Some(id) && !self.message.is_empty() {
            Overlay::new(Id::new(("output-note", id)))
                .anchor(Align2::CENTER_BOTTOM, vec2(0., -15.))
                .show(ctx, |ui| {
                    Frame::popup(ui.style()).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(&self.message);
                            if ui.small_button("Dismiss").clicked() {
                                self.message.clear();
                            }
                        });
                    });
                });
        }
        if ctx.input(|i| !i.events.is_empty()) {
            ctx.request_repaint_of(ViewportId::ROOT);
        }
        !ctx.is_pointer_over_area()
            && ctx.input(|i| i.pointer.button_double_clicked(PointerButton::Primary))
    }
    fn toggle_lock(&mut self, i: usize) {
        self.edit();
        if self.wall.tiles[i]
            .file
            .as_ref()
            .is_none_or(|p| self.library.failed.contains(p))
        {
            self.next(i);
            self.wall.tiles[i].locked = true
        } else {
            self.wall.tiles[i].locked ^= true
        }
    }
    fn click(&mut self, i: usize, ctrl: bool) {
        if let Some(a) = self.swap.take() {
            if a != i {
                self.edit();
                self.wall.swap(a, i)
            }
            return;
        }
        if ctrl || !self.merge.is_empty() {
            if self.merge.is_empty() {
                self.merge.push(i);
                return;
            }
            if self.merge.contains(&i) {
                self.merge.clear();
                return;
            }
            self.merge.push(i);
            match self.wall.merge_bounds(&self.merge) {
                None => {
                    self.merge.pop();
                }
                Some((_, true)) => {
                    self.edit();
                    self.wall.merge(&self.merge);
                    self.job = None;
                    self.layout_needed = false;
                    self.cancel_selection()
                }
                _ => {}
            }
        }
    }
    fn shortcuts(&mut self, ctx: &Context) {
        let key = |key| ctx.input(|i| i.key_pressed(key));
        if key(Key::F3) {
            self.performance.visible ^= true;
        }
        if key(Key::Escape) {
            if self.studio.live {
                if !self.hide_live_panel(ctx) {
                    self.return_to_screens(ctx);
                }
                return;
            }
            self.settings = false;
            self.guide = false;
            self.cancel_selection();
            return;
        }
        if ctx.wants_keyboard_input() {
            return;
        }
        if key(Key::S) && !self.wall.tiles.is_empty() {
            if self.studio.live {
                self.toggle_panel(ctx, self.covering_output(ctx).unwrap_or(ViewportId::ROOT));
            } else {
                self.settings ^= true;
            }
            self.menu = None
        }
        if key(Key::F) {
            self.fullscreen ^= true;
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.fullscreen))
        }
        if key(Key::Questionmark) {
            self.guide ^= true
        }
        if self.wall.tiles.is_empty() {
            return;
        }
        if key(Key::Space) {
            if self.studio.live {
                self.pause_grids(!self.wall.paused);
            } else {
                self.wall.paused ^= true;
            }
        }
        self.settings_undo(ctx);
        if key(Key::Tab) {
            self.focus = if self.keyboard {
                (self.focus + 1) % self.wall.tiles.len()
            } else {
                0
            };
            self.keyboard = true;
            self.last_move = Instant::now()
        }
        if self.wall.tiles.is_empty() {
            return;
        }
        let i = if self.keyboard {
            self.focus
        } else {
            self.hover.unwrap_or(self.focus)
        }
        .min(self.wall.tiles.len() - 1);
        if key(Key::Enter) {
            self.toggle_lock(i)
        }
        if key(Key::M) {
            self.menu = Some(i);
            self.settings = false
        }
        if key(Key::H) {
            self.settings = !(self.settings && self.tab == Panel::History);
            self.tab = Panel::History;
            self.studio.editing = None;
            self.recent.target = i;
            self.menu = None;
        }
        if key(Key::ArrowLeft) || key(Key::ArrowRight) {
            self.browse(i, key(Key::ArrowLeft))
        }
    }
    fn edge_at(&self, screen: Rect, pos: Pos2) -> Option<(usize, bool, Rect)> {
        let gap = self.wall.settings.gap;
        for (i, t) in self.wall.tiles.iter().enumerate() {
            let r = frame(t.area, screen, gap).expand(gap / 2.);
            let tol = 5_f32.max(gap / 2.);
            if t.area.right < 1. && r.y_range().contains(pos.y) && (r.right() - pos.x).abs() < tol {
                return Some((
                    i,
                    false,
                    Rect::from_center_size(r.right_center(), vec2(4., r.height())),
                ));
            }
            if t.area.bottom < 1. && r.x_range().contains(pos.x) && (r.bottom() - pos.y).abs() < tol
            {
                return Some((
                    i,
                    true,
                    Rect::from_center_size(r.center_bottom(), vec2(r.width(), 4.)),
                ));
            }
        }
        None
    }
    pub(super) fn canvas(&mut self, ctx: &Context) {
        let screen = ctx.screen_rect();
        let pos = ctx.pointer_hover_pos().unwrap_or(pos2(-100., -100.));
        let blocked = ctx
            .layer_id_at(pos)
            .is_some_and(|l| l.order != Order::Background);
        self.hover = if blocked {
            None
        } else {
            self.spot.or_else(|| {
                self.wall
                    .tiles
                    .iter()
                    .position(|t| frame(t.area, screen, self.wall.settings.gap).contains(pos))
            })
        };
        self.shortcuts(ctx);
        if self.spot.is_some_and(|i| i >= self.wall.tiles.len()) {
            self.spot = None
        }
        self.track_displayed();
        self.draw(ctx, false);
        let files: Vec<_> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .filter(|p| store::regular(p))
                .collect()
        });
        if !files.is_empty() {
            if self.wall.tiles.is_empty() {
                self.wall.folders.clear();
                self.wall.grid(files.len(), self.viewport);
                self.arrange();
            }
            self.edit();
            self.wall.drop_files(self.hover.unwrap_or(0), files);
            self.scan();
        }
        if self.wall.tiles.is_empty() {
            return;
        }
        let (pointer, mods, scroll) =
            ctx.input(|i| (i.pointer.clone(), i.modifiers, i.raw_scroll_delta));
        if let Some(file) = self.gallery_drag.take() {
            if pointer.primary_down() {
                self.gallery_drag = Some(file);
                ctx.set_cursor_icon(CursorIcon::Grabbing)
            } else if let Some(i) = self.hover {
                self.edit();
                let t = &mut self.wall.tiles[i];
                t.set(Some(file), true);
                t.locked = true;
                self.menu = None
            }
            return;
        }
        if let Some(drag) = self.drag.take() {
            if pointer.primary_down() {
                match &drag {
                    Drag::Edge(i, h, a, start) => {
                        let size = if *h { screen.height() } else { screen.width() }
                            + self.wall.settings.gap;
                        let offset = if *h { pos.y - start.y } else { pos.x - start.x };
                        self.wall.apply(&layout::resize(
                            a,
                            *i,
                            *h,
                            offset / size,
                            (44. + self.wall.settings.gap) / size,
                            if self.wall.settings.snap && !mods.alt {
                                7. / size
                            } else {
                                0.
                            },
                        ));
                        self.wall.manual = true;
                    }
                    Drag::Pan(i) => {
                        let r = frame(self.wall.tiles[*i].area, screen, self.wall.settings.gap);
                        let aspect = self.wall.tiles[*i]
                            .file
                            .as_ref()
                            .and_then(|p| self.library.info.get(p))
                            .map_or(1., |m| m.aspect());
                        let t = &mut self.wall.tiles[*i];
                        let [_, _, w, h] =
                            t.crop
                                .bounds(r.width(), r.height(), aspect, self.wall.settings.fit);
                        let d = pointer.delta();
                        if (r.width() - w).abs() > 0.1 {
                            t.crop.x = (t.crop.x + d.x / (r.width() - w)).clamp(0., 1.)
                        }
                        if (r.height() - h).abs() > 0.1 {
                            t.crop.y = (t.crop.y + d.y / (r.height() - h)).clamp(0., 1.)
                        }
                        t.locked = true;
                        t.remember();
                    }
                    Drag::Swap(_) => {}
                }
                self.drag = Some(drag);
            } else if let Drag::Swap(src) = drag {
                if let Some(dst) = self.hover.filter(|&j| j != src) {
                    self.edit();
                    self.wall.swap(src, dst)
                }
                self.swap = None;
            }
            return;
        }
        if !blocked
            && self.spot.is_none()
            && !mods.ctrl
            && !mods.shift
            && let Some((i, h, r)) = self.edge_at(screen, pos)
        {
            ctx.set_cursor_icon(if h {
                CursorIcon::ResizeVertical
            } else {
                CursorIcon::ResizeHorizontal
            });
            ctx.layer_painter(LayerId::background())
                .rect_filled(r, 2., ACCENT);
            if pointer.primary_pressed() {
                self.edit();
                self.arrange_cancel();
                self.drag = Some(Drag::Edge(i, h, self.wall.areas(), pos));
            }
            return;
        }
        let Some(i) = self.hover.filter(|&j| j < self.wall.tiles.len()) else {
            return;
        };
        let r = if self.spot.is_some() {
            screen
        } else {
            frame(self.wall.tiles[i].area, screen, self.wall.settings.gap)
        };
        if pointer.secondary_clicked() {
            self.toggle_lock(i)
        }
        if pointer.button_clicked(PointerButton::Middle) {
            self.edit();
            let t = &mut self.wall.tiles[i];
            t.crop = Crop::default();
            t.remember()
        }
        if !mods.ctrl
            && self.merge.is_empty()
            && self.swap.is_none()
            && pointer.button_double_clicked(PointerButton::Primary)
        {
            self.spot = if self.spot.is_none() { Some(i) } else { None }
        } else if pointer.primary_clicked() {
            self.click(i, mods.ctrl);
            return;
        }
        if pointer.primary_down()
            && self.spot.is_none()
            && !mods.ctrl
            && self.merge.is_empty()
            && self.swap.is_none()
            && pointer.is_decidedly_dragging()
            && !ctx.is_using_pointer()
        {
            let i = pointer
                .press_origin()
                .and_then(|origin| {
                    self.wall.tiles.iter().position(|t| {
                        frame(t.area, screen, self.wall.settings.gap).contains(origin)
                    })
                })
                .unwrap_or(i);
            if mods.shift {
                self.swap = Some(i);
                self.drag = Some(Drag::Swap(i))
            } else {
                self.edit();
                self.drag = Some(Drag::Pan(i))
            }
        }
        if scroll != Vec2::ZERO {
            if mods.shift {
                self.browse(i, scroll.x + scroll.y > 0.)
            } else {
                self.edit();
                let t = &mut self.wall.tiles[i];
                let aspect = t
                    .file
                    .as_ref()
                    .and_then(|p| self.library.info.get(p))
                    .map_or(1., |m| m.aspect());
                let b = t
                    .crop
                    .bounds(r.width(), r.height(), aspect, self.wall.settings.fit);
                t.crop.zoom_at(
                    r.size().into(),
                    b,
                    (pos - r.min).into(),
                    (scroll.y * 0.003).exp(),
                );
                t.locked = true;
                t.remember();
            }
        }
        if !self.merge.is_empty() {
            let mut group = self.merge.clone();
            group.push(i);
            if let Some((a, done)) = self.wall.merge_bounds(&group) {
                let p = ctx.layer_painter(LayerId::background());
                p.rect_filled(
                    frame(a, screen, 0.),
                    0.,
                    Color32::from_rgba_unmultiplied(98, 226, 194, 50),
                );
                if !done {
                    p.text(
                        pos,
                        Align2::CENTER_BOTTOM,
                        "Select adjoining tiles to fill the rectangle",
                        FontId::proportional(16.),
                        Color32::WHITE,
                    );
                }
            }
        }
    }
    pub(super) fn toolbar(&mut self, ctx: &Context) {
        if self.last_move.elapsed().as_secs() >= 3
            || self.drag.is_some()
            || self.menu.is_some()
            || self.settings
            || self.wall.tiles.is_empty()
        {
            return;
        }
        let pos = ctx.pointer_hover_pos().unwrap_or(Pos2::ZERO);
        let index = self
            .spot
            .or_else(|| {
                self.wall.tiles.iter().position(|t| {
                    frame(t.area, ctx.screen_rect(), self.wall.settings.gap).contains(pos)
                })
            })
            .unwrap_or(self.focus);
        let Some(t) = self.wall.tiles.get(index) else {
            return;
        };
        let r = if self.spot.is_some() {
            ctx.screen_rect()
        } else {
            frame(t.area, ctx.screen_rect(), self.wall.settings.gap)
        };
        Overlay::new(Id::new("tools"))
            .fixed_pos(r.center_bottom() - vec2(55., 42.))
            .movable(false)
            .show(ctx, |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if ui.button(" ◀ ").on_hover_text("Previous").clicked() {
                            self.browse(index, true)
                        }
                        if ui.button(" ▶ ").on_hover_text("Next").clicked() {
                            self.browse(index, false)
                        }
                        if ui.button(" ••• ").on_hover_text("Tile options").clicked() {
                            self.menu = Some(index)
                        }
                    })
                });
            });
    }
    fn arrange_cancel(&mut self) {
        self.job = None;
        self.layout_needed = false
    }
}
