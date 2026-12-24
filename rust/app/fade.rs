use super::*;
use crate::media::Still;

pub(super) struct Fade {
    target: PathBuf,
    frame: Still,
    crop: Crop,
    waiting: f32,
    elapsed: Option<f32>,
}

pub(crate) struct Layer<'a> {
    pub view: View<'a>,
    pub crop: &'a Crop,
    pub weight: u8,
}

impl App {
    // Change the selection first so an empty pool or a one-file loop never
    // interrupts the current player. Only the outgoing frame survives.
    pub(super) fn change_media(&mut self, i: usize, browse: Option<bool>) {
        let before = self.wall.tiles[i].file.clone();
        let crop = self.wall.tiles[i].crop.clone();
        if let Some(previous) = browse {
            if !self.wall.tiles[i].browse(previous) && !previous {
                self.next(i);
            }
        } else {
            self.next(i);
        }
        let tile = &self.wall.tiles[i];
        if tile.file == before {
            return;
        }
        let Some(target) = tile.file.clone() else {
            self.fades.remove(&i);
            return;
        };
        let Some(path) = before else {
            return;
        };
        if self.wall.settings.crossfade_ms == 0 || self.wall.paused {
            self.fades.remove(&i);
            return;
        }
        let frame = if kind(&path) == Some(Kind::Video) {
            self.players
                .remove(&i)
                .filter(|p| p.path == path)
                .and_then(Player::into_still)
        } else {
            self.library
                .pictures
                .get(&(path, self.limit()))
                .map(|pic| Still::Image(pic.snapshot()))
        };
        if let Some(frame) = frame {
            self.fades.insert(
                i,
                Fade {
                    target,
                    frame,
                    crop,
                    waiting: 0.,
                    elapsed: None,
                },
            );
        } else if let Some(old) = self.fades.get_mut(&i) {
            // Rapid browsing can replace a pending file before it has a frame.
            old.target = target;
            old.elapsed = None;
        }
    }

    pub(super) fn advance_fades(&mut self, dt: f32) {
        let duration = self.wall.settings.crossfade_ms as f32 / 1000.;
        let mut fades = std::mem::take(&mut self.fades);
        fades.retain(|&i, fade| {
            if duration == 0.
                || self.wall.tiles.get(i).and_then(|t| t.file.as_ref()) != Some(&fade.target)
                || self.library.failed.contains(&fade.target)
            {
                return false;
            }
            if self.wall.paused {
                return true;
            }
            if self.picture(i).is_some() {
                let elapsed = fade.elapsed.map_or(0., |t| t + dt);
                fade.elapsed = Some(elapsed);
                elapsed < duration
            } else {
                fade.waiting += dt;
                fade.waiting < 5.
            }
        });
        self.fades = fades;
    }

    pub(super) fn fading(&self) -> bool {
        !self.wall.paused && !self.fades.is_empty()
    }

    // The control window, mirrors and exports all use the same sample.
    pub(crate) fn layers(&self, i: usize) -> [Option<Layer<'_>>; 2] {
        let tile = &self.wall.tiles[i];
        let current = self.picture(i);
        let mut weight = 255;
        let old = self
            .fades
            .get(&i)
            .filter(|f| {
                Some(&f.target) == tile.file.as_ref() && self.wall.settings.crossfade_ms > 0
            })
            .map(|fade| {
                let t = if current.is_some() {
                    (fade.elapsed.unwrap_or(0.) * 1000. / self.wall.settings.crossfade_ms as f32)
                        .clamp(0., 1.)
                } else {
                    0.
                };
                weight = (255. * t * t * (3. - 2. * t)).round() as u8;
                Layer {
                    view: fade.frame.view(),
                    crop: &fade.crop,
                    weight: 255 - weight,
                }
            });
        [
            old,
            current.map(|view| Layer {
                view,
                crop: &tile.crop,
                weight,
            }),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::Picture;
    use image::{Rgba, RgbaImage};

    #[test]
    fn fade_waits_for_pixels_pauses_and_releases_the_old_texture() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new(dir.path().into(), false);
        let ctx = egui::Context::default();
        app.wall.grid(1, app.viewport);
        let red = dir.path().join("red.png");
        let blue = dir.path().join("blue.png");
        let image = |colour| Picture::upload(&ctx, RgbaImage::from_pixel(8, 8, Rgba(colour)));
        app.wall.tiles[0].file = Some(red.clone());
        app.library
            .pictures
            .insert((red, app.limit()), image([255, 0, 0, 255]));
        app.pool.replace(vec![blue.clone()]);
        app.shuffle();
        app.library.pictures.clear();
        app.advance_fades(0.8);
        let sample = |app: &App| app.compose([20, 10])[(10, 5)].0;
        assert_eq!(sample(&app), [255, 0, 0, 255]);
        app.wall.tiles[0].crop.fit = Some(true);
        app.library
            .pictures
            .insert((blue, app.limit()), image([0, 0, 255, 255]));
        app.advance_fades(0.3);
        assert_eq!(sample(&app), [255, 0, 0, 255]);
        app.advance_fades(0.2);
        assert_eq!(sample(&app), [127, 0, 128, 255]);
        assert_eq!(app.compose([20, 10])[(0, 5)].0, [127, 0, 0, 255]);
        assert_eq!(app.wake_ms(), 12);
        app.wall.paused = true;
        app.advance_fades(1.);
        assert_eq!(sample(&app), [127, 0, 128, 255]);
        assert!(!app.fading());
        app.wall.paused = false;
        app.advance_fades(0.21);
        assert!(app.fades.is_empty());
        assert_eq!(sample(&app), [0, 0, 255, 255]);
        app.wall.settings.crossfade_ms = 0;
        app.browse(0, true);
        assert!(app.fades.is_empty());
    }

    #[test]
    fn rapid_browsing_cancels_stale_fades_and_failed_loads() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new(dir.path().into(), false);
        let ctx = egui::Context::default();
        app.wall.grid(1, app.viewport);
        let path = dir.path().join("first.jpg");
        app.wall.tiles[0].file = Some(path.clone());
        app.library.pictures.insert(
            (path, app.limit()),
            Picture::upload(&ctx, RgbaImage::new(1, 1)),
        );
        for name in ["second.jpg", "third.jpg"] {
            let file = dir.path().join(name);
            app.pool.replace(vec![file.clone()]);
            app.browse(0, false);
            assert_eq!(app.fades[&0].target, file);
        }
        app.library.failed.insert(dir.path().join("third.jpg"));
        app.advance_fades(0.);
        assert!(app.fades.is_empty());
    }
}
