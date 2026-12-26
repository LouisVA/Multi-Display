use super::*;
use eframe::egui::{Button, ComboBox, Image, ScrollArea, Ui, Vec2};
use std::collections::VecDeque;

#[derive(Default)]
pub(super) struct Recent {
    pub(super) target: usize,
    displayed: Vec<Option<PathBuf>>,
    files: VecDeque<(PathBuf, usize)>,
}

impl Recent {
    pub(super) fn prune(&mut self, paths: &HashSet<&PathBuf>) {
        self.files.retain(|(file, _)| paths.contains(file));
    }
}

impl App {
    // Record a change only when the tile can draw its first frame. Gallery
    // thumbnails, background preloads and hidden tiles do not count.
    pub(super) fn track_displayed(&mut self) {
        self.recent.displayed.resize(self.wall.tiles.len(), None);
        for (i, tile) in self.wall.tiles.iter().enumerate() {
            if self.spot.is_some_and(|spot| spot != i)
                && self.displays.mirror.is_none()
                && self.output_size.is_none()
            {
                continue;
            }
            let Some(path) = &tile.file else {
                self.recent.displayed[i] = None;
                continue;
            };
            if self.recent.displayed[i].as_ref() == Some(path) || self.picture(i).is_none() {
                continue;
            }
            self.recent.displayed[i] = Some(path.clone());
            self.recent.files.retain(|(p, _)| p != path);
            self.recent.files.push_front((path.clone(), i));
            self.recent.files.truncate(100);
            if self.wall.settings.smart_shuffle {
                self.pool.remember(path);
            }
        }
    }

    fn show_again(&mut self, path: PathBuf) {
        if self.wall.ignored.contains(&path) || !store::regular(&path) {
            self.message = "This file is no longer available.".into();
            self.recent.files.retain(|(p, _)| *p != path);
            return;
        }
        let i = self.recent.target;
        if i >= self.wall.tiles.len() {
            return;
        }
        self.edit();
        self.upcoming = None;
        let tile = &mut self.wall.tiles[i];
        tile.set(Some(path), true);
        tile.locked = true;
        tile.elapsed = 0.;
        if self.spot.is_some() {
            self.spot = Some(i);
        }
        self.settings = false;
    }

    pub(super) fn display_history(&mut self, ui: &mut Ui) {
        super::controls::section(ui, "Recently displayed");
        ui.weak("Select a file to show it again. This list holds up to 100 files for this grid.");
        self.recent.target = self
            .recent
            .target
            .min(self.wall.tiles.len().saturating_sub(1));
        ui.horizontal(|ui| {
            ui.label("Show and lock in");
            ComboBox::from_id_salt("history-target")
                .selected_text(format!("Tile {}", self.recent.target + 1))
                .show_ui(ui, |ui| {
                    for i in 0..self.wall.tiles.len() {
                        ui.selectable_value(&mut self.recent.target, i, format!("Tile {}", i + 1));
                    }
                });
            if ui
                .add_enabled(!self.recent.files.is_empty(), Button::new("Clear"))
                .clicked()
            {
                self.recent.files.clear();
            }
        });
        let entries: Vec<_> = self
            .recent
            .files
            .iter()
            .filter(|(p, _)| !self.wall.ignored.contains(p))
            .collect();
        if entries.is_empty() {
            ui.weak("No recent files.");
        }
        let mut selected = None;
        let mut visible = HashSet::new();
        ScrollArea::vertical()
            .id_salt("recent")
            .max_height(380.)
            .show_rows(ui, 52., entries.len(), |ui, range| {
                for index in range {
                    let (path, tile) = entries[index];
                    visible.insert(path.clone());
                    self.library.request(path, 192);
                    let preview = self.library.pictures.get(&(path.clone(), 192)).map(|pic| {
                        Image::new((pic.texture.id(), pic.texture.size_vec2()))
                            .fit_to_exact_size(Vec2::new(72., 46.))
                            .maintain_aspect_ratio(true)
                    });
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    let row = Button::opt_image_and_text(preview, Some(name.into_owned().into()))
                        .shortcut_text(format!("Tile {}", tile + 1))
                        .truncate();
                    if ui
                        .push_id(path, |ui| ui.add_sized([ui.available_width(), 52.], row))
                        .inner
                        .on_hover_text(path.display().to_string())
                        .clicked()
                    {
                        selected = Some(path.clone());
                    }
                }
            });
        self.library
            .pictures
            .retain(|(p, l), _| *l != 192 || visible.contains(p));
        if let Some(path) = selected {
            self.show_again(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::Picture;

    #[test]
    fn shortcut_and_history_row_restore_the_hovered_tile() {
        use egui::{Event, Key, PointerButton, RawInput, Rect, pos2};
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = App::new(dir.path().into(), false);
        app.wall.grid(2, app.viewport);
        let file = dir.path().join("recent.png");
        image::RgbaImage::new(4, 4).save(&file).unwrap();
        app.recent.files.push_back((file.clone(), 0));
        let frame = |app: &mut App, events| {
            ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_max(pos2(0., 0.), pos2(1280., 800.))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    app.canvas(ctx);
                    app.controls(ctx);
                },
            )
        };
        frame(
            &mut app,
            vec![
                Event::PointerMoved(pos2(720., 200.)),
                Event::Key {
                    key: Key::H,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                },
            ],
        );
        assert!(app.settings && app.tab == Panel::History);
        assert_eq!(app.recent.target, 1);
        frame(&mut app, vec![]);
        let out = frame(&mut app, vec![]);
        let pos = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "recent.png" => {
                    Some(t.pos + egui::vec2(4., 6.))
                }
                _ => None,
            })
            .expect("History lists the file");
        for pressed in [true, false] {
            frame(
                &mut app,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
            );
        }
        assert_eq!(app.wall.tiles[1].file, Some(file));
        assert!(app.wall.tiles[1].locked);
        assert!(!app.settings);
    }

    #[test]
    fn history_only_records_visible_files_and_replays_into_target() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = App::new(dir.path().into(), false);
        app.wall.grid(2, app.viewport);
        let a = dir.path().join("a.png");
        let b = dir.path().join("b.png");
        let c = dir.path().join("preload.png");
        app.wall.tiles[0].file = Some(a.clone());
        app.wall.tiles[1].file = Some(b.clone());
        app.track_displayed();
        assert!(app.recent.files.is_empty());
        for path in [&a, &b, &c] {
            let image = image::RgbaImage::new(8, 8);
            image.save(path).unwrap();
            app.library
                .pictures
                .insert((path.clone(), app.limit()), Picture::upload(&ctx, image));
        }
        app.spot = Some(0);
        app.track_displayed();
        assert_eq!(app.recent.files.len(), 1);
        app.spot = None;
        app.track_displayed();
        app.track_displayed();
        assert_eq!(app.recent.files, [(b.clone(), 1), (a.clone(), 0)]);
        assert!(!app.pool.seen.contains_key(&c));
        app.recent.target = 1;
        app.show_again(a.clone());
        assert!(app.wall.tiles[1].locked);
        assert_eq!(app.wall.tiles[1].file.as_ref(), Some(&a));
        app.track_displayed();
        assert_eq!(app.recent.files, [(a.clone(), 1), (b.clone(), 1)]);
        assert!(app.history.travel(&mut app.wall, false));
        assert!(!app.wall.tiles[1].locked);
        assert_eq!(app.wall.tiles[1].file.as_ref(), Some(&b));
        app.track_displayed();
        app.recent.files.clear();
        app.track_displayed();
        assert!(app.recent.files.is_empty());
        app.wall.ignored.insert(a.clone());
        app.show_again(a);
        assert_eq!(app.wall.tiles[1].file, Some(b));
    }

    #[test]
    fn history_is_bounded_and_pruned_on_rescan() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = App::new(dir.path().into(), false);
        app.wall.grid(1, app.viewport);
        for i in 0..105 {
            let p = dir.path().join(format!("{i}.png"));
            app.wall.tiles[0].file = Some(p.clone());
            app.library.pictures.insert(
                (p, app.limit()),
                Picture::upload(&ctx, image::RgbaImage::new(1, 1)),
            );
            app.track_displayed();
        }
        assert_eq!(app.recent.files.len(), 100);
        assert_eq!(app.recent.files.back().unwrap().0, dir.path().join("5.png"));
        let allowed = dir.path().join("12.png");
        app.recent.prune(&HashSet::from([&allowed]));
        assert_eq!(app.recent.files, [(allowed, 0)]);
    }
}
