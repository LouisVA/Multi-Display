use super::controls::{action, choice, section};
use super::*;
use egui::*;
use rfd::{MessageButtons, MessageDialog, MessageDialogResult};

#[derive(Default)]
pub(super) struct Browser {
    pub(super) electron: bool,
    catalog: Option<crate::legacy::Catalog>,
    query: String,
}

fn name_and_details(p: &Preset) -> (String, String) {
    let date = p.dates.label();
    let name = p.name.trim();
    let title = if name.is_empty() {
        date.clone()
            .unwrap_or_else(|| format!("Untitled {:?} · {:04x}", p.kind, p.id & 0xffff))
    } else {
        name.to_string()
    };
    let when = match date {
        Some(when) if !name.is_empty() => format!("{when}   ·   "),
        None => "Date unavailable   ·   ".to_owned(),
        _ => String::new(),
    };
    (
        title,
        format!(
            "{when}{:?}   ·   {} tiles   ·   {}",
            p.kind,
            p.wall.tiles.len(),
            if p.wall.settings.fit { "Fit" } else { "Crop" }
        ),
    )
}

fn row(
    ui: &mut Ui,
    p: &Preset,
    selected: bool,
    external: bool,
    query: &str,
    library: &mut Library,
) -> bool {
    let (title, details) = name_and_details(p);
    let source = p
        .wall
        .folders
        .first()
        .and_then(|f| f.file_name())
        .map(|n| n.to_string_lossy())
        .unwrap_or_default();
    if !query.is_empty()
        && !format!("{title} {details} {source}")
            .to_lowercase()
            .contains(query)
    {
        return false;
    }
    let height = if external && !source.is_empty() {
        81.
    } else {
        62.
    };
    let (area, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    if !ui.is_rect_visible(area) {
        return false;
    }
    let hover = response.hovered();
    let paint = ui.painter();
    let bg = if selected {
        Color32::from_rgb(25, 75, 72)
    } else if hover {
        Color32::from_rgb(52, 63, 79)
    } else {
        Color32::from_rgb(36, 43, 56)
    };
    paint.rect_filled(area, 7., bg);
    if selected {
        paint.rect_stroke(
            area,
            7.,
            Stroke::new(1_f32, Color32::from_rgb(91, 209, 187)),
            StrokeKind::Inside,
        );
    }
    let icon = Rect::from_center_size(area.left_center() + vec2(38., 0.), vec2(54., 36.));
    for tile in &p.wall.tiles {
        let r = super::canvas::frame(tile.area, icon, 1.);
        if r.is_positive() {
            paint.rect_filled(
                r,
                1.,
                if tile.locked {
                    Color32::from_rgb(98, 209, 184)
                } else {
                    Color32::from_rgb(111, 131, 164)
                },
            );
        }
    }
    let x = area.min.x + 77.;
    let clipped = paint.with_clip_rect(paint.clip_rect().intersect(area.shrink(5.)));
    clipped.text(
        pos2(x, area.min.y + 10.),
        Align2::LEFT_TOP,
        &title,
        FontId::proportional(15.),
        Color32::WHITE,
    );
    clipped.text(
        pos2(x, area.min.y + 33.),
        Align2::LEFT_TOP,
        &details,
        FontId::proportional(12.5),
        Color32::from_rgb(196, 207, 225),
    );
    if external {
        clipped.text(
            pos2(x, area.min.y + 53.),
            Align2::LEFT_TOP,
            source,
            FontId::proportional(12.),
            Color32::from_rgb(145, 220, 204),
        );
    }
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_ui(|ui| {
            ui.set_width(276.);
            ui.strong(&title);
            ui.small(details);
            let (preview, _) = ui.allocate_exact_size(vec2(276., 155.), Sense::hover());
            ui.painter().rect_filled(preview, 2., Color32::BLACK);
            for tile in &p.wall.tiles {
                let rect = super::canvas::frame(tile.area, preview, 1.);
                if !rect.is_positive() {
                    continue;
                }
                if let Some(path) = &tile.file {
                    library.request(path, 192);
                    if let Some(pic) = library.pictures.get(&(path.clone(), 192)) {
                        let [x, y, w, h] = tile.crop.bounds(
                            rect.width(),
                            rect.height(),
                            View::Image(pic).aspect(),
                            p.wall.settings.fit,
                        );
                        ui.painter().with_clip_rect(rect).image(
                            pic.texture.id(),
                            Rect::from_min_size(rect.min + vec2(x, y), vec2(w, h)),
                            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                            Color32::WHITE,
                        );
                        continue;
                    }
                }
                ui.painter().rect_filled(rect, 1., Color32::from_gray(44));
            }
            if let Some(path) = p.wall.folders.first() {
                ui.small(path.display().to_string());
            }
            let locked = p.wall.tiles.iter().filter(|t| t.locked).count();
            ui.small(format!(
                "{locked} locked · {} unlocked",
                p.wall.tiles.len() - locked
            ));
        })
        .clicked()
}

#[test]
fn untitled_layout_uses_local_save_time_and_restores_framing() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = App::new(tmp.path().into(), false);
    let date = store::Dates::from_electron("2026-11-04T22:13:55.799Z", "2026-11-04T22:13:55.799Z");
    let mut wall = Wall::default();
    wall.folders.push(tmp.path().to_owned());
    wall.grid(10, [1536., 864.]);
    wall.manual = true;
    wall.settings.fit = true;
    wall.settings.layout = Mode::Smart;
    wall.tiles[0].crop = Crop {
        fit: Some(false),
        x: 0.3,
        y: 0.55,
        zoom: 1.5,
    };
    wall.tiles[0].file = Some(tmp.path().join("photo.jpg"));
    wall.tiles[0].locked = true;
    let mut p = Preset {
        id: 42,
        name: String::new(),
        kind: Save::Layout,
        wall: wall.clone(),
        dates: date,
    };
    let (label, details) = name_and_details(&p);
    let local = chrono::DateTime::parse_from_rfc3339("2026-11-04T22:13:55.799Z")
        .unwrap()
        .with_timezone(&chrono::Local);
    assert_eq!(label, local.format("%d %b %Y  ·  %H:%M:%S").to_string());
    assert!(details.contains("10 tiles") && details.contains("Fit"));
    p.name = "Summer".into();
    let (named, meta) = name_and_details(&p);
    assert_eq!(named, "Summer");
    assert!(meta.contains(&label));
    a.open_saved(p.clone(), true);
    assert!(a.selected.is_none());
    assert_eq!(a.wall, wall);
    assert!(!a.layout_needed);

    // Load the same Electron entry through an independent screen's Saved tab.
    use super::panel_test::click;
    use crate::workspace::screen;
    a.wall.grid(4, a.viewport);
    a.wall.settings.fit = false;
    let primary = a.wall.clone();
    a.displays.screens = vec![screen("a", 0, 0), screen("b", 1920, 0)];
    a.choose_pair(super::targets::Pair::Different);
    let ctx = Context::default();
    let id = ViewportId::ROOT;
    let _ = ctx.run(RawInput::default(), |ctx| {
        assert_eq!(a.settings_window(ctx), None);
    });
    click(&mut a, &ctx, id, "Right");
    click(&mut a, &ctx, id, "Saved");
    click(&mut a, &ctx, id, "Electron layouts");
    let browser = &mut a.editing_grid().saved_list;
    assert!(browser.electron);
    browser.catalog = Some(crate::legacy::Catalog {
        items: vec![p],
        skipped: 0,
    });
    click(&mut a, &ctx, id, "Summer");
    let second = &a.studio.grids["b"];
    assert_eq!(second.wall, wall);
    assert!(second.selected.is_none());
    assert_eq!(a.wall, primary);
}
impl App {
    pub(super) fn refresh_saved(&mut self) {
        // Two grids can own the same folder. Pick up saves from the other grid
        // without changing this grid's search or chosen source.
        if self.saved_list.electron {
            self.saved_list.catalog = None;
        } else {
            self.reload_presets();
            if self
                .selected
                .is_some_and(|id| !self.presets.iter().any(|p| p.id == id))
            {
                self.selected = None;
            }
        }
    }

    pub(super) fn electron_picker(&mut self, ctx: &Context) {
        let mut open = true;
        Window::new("Electron layouts")
            .id(Id::new("electron-welcome"))
            .open(&mut open)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .resizable(false)
            .collapsible(false)
            .fixed_size(vec2(452., (ctx.screen_rect().height() - 110.).min(660.)))
            .show(ctx, |ui| {
                ui.set_width(452.);
                ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
                self.saved_list.electron = true;
                self.layout_browser(ui);
            });
        self.settings &= open && self.wall.tiles.is_empty();
    }

    fn layout_browser(&mut self, ui: &mut Ui) {
        if !self.wall.tiles.is_empty() {
            ui.horizontal(|ui| {
                if ui
                    .selectable_value(&mut self.saved_list.electron, false, "This folder")
                    .clicked()
                {
                    self.saved_list.query.clear();
                }
                if ui
                    .selectable_value(&mut self.saved_list.electron, true, "Electron layouts")
                    .clicked()
                {
                    self.saved_list.catalog = None;
                    self.saved_list.query.clear();
                }
            });
        }
        let external = self.saved_list.electron;
        if external && self.saved_list.catalog.is_none() {
            self.saved_list.catalog =
                Some(crate::legacy::catalog(&self.store).unwrap_or_else(|e| {
                    self.message = e.to_string();
                    Default::default()
                }));
        }
        if external {
            ui.label("Open a layout from any Electron folder. Use Save new to keep a Rust copy.");
        }
        let list = if external {
            let catalog = self.saved_list.catalog.as_ref().unwrap();
            if catalog.skipped > 0 {
                ui.colored_label(
                    Color32::LIGHT_RED,
                    format!("Could not read {} entries.", catalog.skipped),
                );
            }
            &catalog.items
        } else {
            &self.presets
        };
        if !list.is_empty() {
            ui.horizontal(|ui| {
                ui.add(
                    TextEdit::singleline(&mut self.saved_list.query)
                        .hint_text("Find a name, date or folder")
                        .desired_width(ui.available_width() - 92.),
                );
                ui.small(format!("{} saved", list.len()));
            });
        } else if external {
            ui.label("No Electron layouts found.");
        } else {
            ui.weak("Save a layout below or open one from Electron.");
        }
        let query = self.saved_list.query.trim().to_lowercase();
        let mut clicked = None;
        let mut draw = |ui: &mut Ui| {
            for p in list {
                if ui
                    .push_id(p.id, |ui| {
                        row(
                            ui,
                            p,
                            self.selected == Some(p.id),
                            external,
                            &query,
                            &mut self.library,
                        )
                    })
                    .inner
                {
                    clicked = Some(p.clone());
                }
            }
        };
        if self.wall.tiles.is_empty() {
            ScrollArea::vertical()
                .id_salt("electron-catalog")
                .show(ui, &mut draw);
        } else {
            draw(ui);
        }
        if let Some(p) = clicked {
            self.open_saved(p, external);
        }
    }
    fn open_saved(&mut self, p: Preset, external: bool) {
        let label = name_and_details(&p).0;
        let mut wall = p.wall;
        if p.kind == Save::Template {
            wall.folders = self.wall.folders.clone();
            wall.loose = self.wall.loose.clone();
        }
        if wall.folders.is_empty() && wall.loose.is_empty() {
            let Some(folder) = rfd::FileDialog::new()
                .set_title("Choose the media folder for this layout")
                .pick_folder()
            else {
                return;
            };
            wall.folders.push(folder);
        }
        if !self.leave() {
            return;
        }
        self.wall = wall;
        self.reset();
        // Direct Electron browsing never gives an external item overwrite rights.
        self.selected = (!external).then_some(p.id);
        self.layout_label = Some(label);
        self.title = p.name;
        self.save_kind = p.kind;
    }
    pub(super) fn saved(&mut self, ui: &mut Ui) {
        self.layout_browser(ui);
        section(ui, "Save as");
        if choice(
            ui,
            &mut self.save_kind,
            &[Save::Layout, Save::Exact, Save::Template],
        ) {
            self.selected = None;
        }
        ui.weak(match self.save_kind {
            Save::Layout => "Keep the grid and locked files. Unlocked tiles can change.",
            Save::Exact => "Restore every file, crop and video position.",
            Save::Template => "Reuse the grid with another media folder.",
        });
        ui.add(
            TextEdit::singleline(&mut self.title)
                .hint_text("Layout name")
                .char_limit(80)
                .desired_width(f32::INFINITY),
        );
        ui.horizontal_wrapped(|ui| {
            if ui.button("Save new").clicked() {
                let r = self.save(false);
                self.note(r);
            }
            if ui
                .add_enabled(self.selected.is_some(), Button::new("Overwrite"))
                .clicked()
            {
                let r = self.save(true);
                self.note(r);
            }
            if let Some(id) = self.selected
                && ui.button("Delete…").clicked()
                && MessageDialog::new()
                    .set_title("Delete saved layout?")
                    .set_description(
                        "The current grid will stay open. Electron files will stay unchanged.",
                    )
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
                        self.layout_label = None;
                        self.title.clear();
                        self.reload_presets();
                    }
                    Err(e) => self.message = e.to_string(),
                }
            }
        });
        if !self.satellite && self.studio.grids.is_empty() && action(ui, "Remember for next launch")
        {
            let r = self.remember();
            self.note(r);
        }
        if self.dirty {
            ui.label("Unsaved changes");
        }
        if !self.wall.ignored.is_empty() {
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
    }
}
