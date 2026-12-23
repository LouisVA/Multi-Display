use super::controls::{action, choice, section};
use super::*;
use eframe::egui::*;

impl App {
    pub(super) fn tile_options(&mut self, ui: &mut Ui, i: usize) {
        let path = self.wall.tiles[i].file.clone();
        if let Some(p) = &path {
            ui.strong(p.file_name().unwrap_or_default().to_string_lossy());
            ui.horizontal(|ui| {
                let star = self.pool.favourites.contains(p);
                if ui
                    .button(if star {
                        "★ Remove favourite"
                    } else {
                        "☆ Favourite"
                    })
                    .clicked()
                {
                    self.star(p)
                }
                if ui.button("Show in Explorer").clicked() && store::regular(p) {
                    #[cfg(windows)]
                    {
                        let r = crate::media::tool("explorer.exe")
                            .arg("/select,")
                            .arg(p)
                            .spawn()
                            .map(|_| ());
                        self.note(r)
                    }
                    #[cfg(not(windows))]
                    {
                        let _ = std::process::Command::new(if cfg!(target_os = "macos") {
                            "open"
                        } else {
                            "xdg-open"
                        })
                        .arg(p.parent().unwrap())
                        .spawn();
                    }
                }
            });
            if action(ui, "Ignore media") {
                self.edit();
                self.wall.ignored.insert(p.clone());
                for j in 0..self.wall.tiles.len() {
                    if self.wall.tiles[j].file.as_ref() == Some(p) {
                        self.wall.tiles[j].locked = false;
                        self.next(j)
                    }
                }
                self.menu = None;
                return;
            }
        }
        if action(
            ui,
            if self.wall.tiles[i].locked {
                "Unlock"
            } else {
                "Lock"
            },
        ) {
            self.edit();
            self.wall.tiles[i].locked ^= true
        }
        if action(ui, "Swap with…") {
            self.swap = Some(i);
            self.menu = None;
            return;
        }
        ui.collapsing("Choose media", |ui| self.gallery(ui, i));
        let old = self.wall.tiles[i].clone();
        let t = &mut self.wall.tiles[i];
        ui.collapsing("Crop and position", |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut t.crop.fit, None, "Default");
                ui.selectable_value(&mut t.crop.fit, Some(false), "Crop");
                ui.selectable_value(&mut t.crop.fit, Some(true), "Fit");
            });
            ui.add(Slider::new(&mut t.crop.zoom, 1.0..=6.).text("Zoom"));
            ui.add(Slider::new(&mut t.crop.x, 0.0..=1.).text("Horizontal"));
            ui.add(Slider::new(&mut t.crop.y, 0.0..=1.).text("Vertical"));
            if ui.button("Reset framing").clicked() {
                t.crop = Crop::default()
            }
            ui.checkbox(&mut t.rules.remember, "Remember crops in this tile");
            if ui.button("Forget saved crops in this tile").clicked() {
                t.frames.clear()
            }
            if t.crop != old.crop {
                t.locked = true;
                t.remember()
            }
        });
        if let Some(p) = path.as_ref().filter(|p| kind(p) == Some(Kind::Video)) {
            let duration = self.library.info.get(p).map_or(0., |m| m.duration);
            ui.collapsing("Video controls", |ui| {
                let v = &mut t.video;
                if ui.checkbox(&mut v.paused, "Paused").changed() {
                    ui.ctx().request_repaint();
                }
                ui.checkbox(&mut v.muted, "Muted");
                if ui
                    .add(Slider::new(&mut v.time, 0.0..=duration).text("Position (s)"))
                    .changed()
                {
                    Player::seek(&mut self.players, i, v.time);
                    ui.ctx().request_repaint();
                }
                ui.add(Slider::new(&mut v.speed, 0.25..=4.).text("Speed"));
                ui.add(Slider::new(&mut v.start, 0.0..=duration).text("Loop start"));
                ui.add(Slider::new(&mut v.end, 0.0..=duration).text("Loop end"));
                if v.end > v.start && v.time < v.start {
                    v.time = v.start;
                    Player::seek(&mut self.players, i, v.time);
                }
                if ui.button("Clear loop").clicked() {
                    v.start = 0.;
                    v.end = 0.
                }
            });
        }
        ui.collapsing("Rotation", |ui| {
            let r = &mut t.rules;
            ComboBox::from_label("Source")
                .selected_text(
                    r.source
                        .as_ref()
                        .map_or_else(|| "All folders".to_owned(), |p| p.display().to_string()),
                )
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut r.source, None, "All folders");
                    for folder in &self.wall.folders {
                        ui.selectable_value(
                            &mut r.source,
                            Some(folder.clone()),
                            folder.display().to_string(),
                        );
                    }
                });
            ui.checkbox(&mut r.inherit, "Use grid media filter");
            if !r.inherit {
                choice(ui, &mut r.kind, &[Kind::Mixed, Kind::Image, Kind::Video]);
            }
            choice(
                ui,
                &mut r.shape,
                &[
                    crate::wall::Shape::Any,
                    crate::wall::Shape::Landscape,
                    crate::wall::Shape::Portrait,
                    crate::wall::Shape::Square,
                ],
            );
            ui.checkbox(&mut r.favourites, "Favourites only");
            ui.horizontal(|ui| {
                ui.label("Change every (s)");
                ui.add(DragValue::new(&mut r.seconds).range(0..=86400));
                ui.weak("0 uses default");
            });
            if old.rules.source != r.source {
                t.locked = false
            }
        });
        if *t != old {
            let unmute = old.video.muted && !t.video.muted;
            let replace = !t.locked && old.rules != t.rules;
            let mut before = self.wall.clone();
            before.tiles[i] = old;
            self.history.save(&before);
            self.dirty = true;
            if unmute {
                self.audio_focus(i)
            }
            if replace {
                self.next(i)
            }
        }
        section(ui, "Arrange tile");
        if self.wall.tiles.len() < 48 {
            ui.horizontal(|ui| {
                for (name, h) in [("Side by side", false), ("Top and bottom", true)] {
                    if ui.button(name).clicked() {
                        self.edit();
                        self.wall.split(i, h);
                        self.fill();
                        self.job = None;
                        self.layout_needed = false;
                        self.menu = None
                    }
                }
            });
        }
        if !self.wall.tiles[i].children.is_empty()
            && self.wall.tiles.len() + self.wall.tiles[i].children.len() <= 49
            && action(ui, "Restore original tiles")
        {
            self.edit();
            self.wall.restore(i);
            self.menu = None;
            self.job = None;
            self.layout_needed = false;
        }
    }
    fn gallery(&mut self, ui: &mut Ui, i: usize) {
        ui.add(TextEdit::singleline(&mut self.search).hint_text("Search files"));
        ui.add(Slider::new(&mut self.gallery_size, 56.0..=150.).text("Thumbnail size"));
        choice(
            ui,
            &mut self.filter,
            &[Kind::Mixed, Kind::Image, Kind::Video],
        );
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.stars_only, "Favourites");
            ui.checkbox(&mut self.sort, "Sort by name");
        });
        let query = self.search.to_lowercase();
        let mut files: Vec<_> = self
            .pool
            .files
            .iter()
            .filter(|p| {
                (!self.stars_only || self.pool.favourites.contains(*p))
                    && (self.filter == Kind::Mixed || kind(p) == Some(self.filter))
                    && !self.wall.ignored.contains(*p)
                    && p.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase()
                        .contains(&query)
            })
            .collect();
        if self.sort {
            files.sort_by_key(|p| p.file_name())
        }
        let cols = (ui.available_width() / (self.gallery_size + 12.))
            .floor()
            .max(1.) as usize;
        let mut selected = None;
        let mut visible = HashSet::new();
        let mut hovered = None;
        let mut favourite = None;
        ScrollArea::vertical().max_height(280.).show_rows(
            ui,
            self.gallery_size + 12.,
            files.len().div_ceil(cols),
            |ui, range| {
                for row in range {
                    ui.horizontal(|ui| {
                        for &path in files.iter().skip(row * cols).take(cols) {
                            visible.insert(path.clone());
                            self.library.request(path, 192);
                            let size = Vec2::splat(self.gallery_size);
                            let b = if let Some(pic) =
                                self.library.pictures.get(&(path.clone(), 192))
                            {
                                let texture = self
                                    .preview
                                    .as_ref()
                                    .filter(|v| v.path == *path)
                                    .and_then(Player::view)
                                    .map_or_else(|| pic.texture.id(), |v| v.id());
                                ui.add_sized(
                                    size,
                                    ImageButton::new((texture, size))
                                        .sense(Sense::click_and_drag()),
                                )
                            } else {
                                ui.add_sized(size, Button::new("…"))
                            };
                            if b.drag_started() {
                                self.gallery_drag = Some(path.clone())
                            }
                            if b.hovered() && kind(path) == Some(Kind::Video) {
                                hovered = Some(path.clone())
                            }
                            if b.secondary_clicked() {
                                favourite = Some(path.clone())
                            }
                            if self.pool.favourites.contains(path) {
                                ui.painter().text(
                                    b.rect.left_top(),
                                    Align2::LEFT_TOP,
                                    "★",
                                    FontId::proportional(18.),
                                    Color32::GOLD,
                                );
                            }
                            if b.on_hover_text(format!(
                                "{}\nRight-click to change favourite status",
                                path.display()
                            ))
                            .clicked()
                            {
                                selected = Some(path.clone())
                            }
                        }
                    });
                }
            },
        );
        if let Some(p) = favourite {
            self.star(&p)
        }
        if let Some(p) = hovered
            && let Some(&info) = self.library.info.get(&p)
        {
            if self.preview.as_ref().is_none_or(|v| v.path != p) {
                self.preview = Player::open(&p, info, 192, 0.).ok()
            }
            if let Some(v) = self.preview.as_mut() {
                let _ = v.update(
                    ui.ctx(),
                    &mut Playback {
                        time: v.position + 1. / 30.,
                        ..Default::default()
                    },
                    true,
                    0.,
                );
            }
        } else {
            self.preview = None
        }
        self.library
            .pictures
            .retain(|(p, l), _| *l != 192 || visible.contains(p));
        if let Some(p) = selected {
            self.edit();
            let t = &mut self.wall.tiles[i];
            t.set(Some(p), true);
            t.locked = true;
            self.menu = None
        }
    }
}
