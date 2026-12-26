//! A display can show part of a grid, a copy, or an independent grid.
//! Settings selects a grid. Only Screens changes the physical assignments.
use super::{App, Panel, Wall};
use crate::{display::Screen, workspace::Role};
use eframe::egui::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Pair {
    Mirror,
    Span,
    Different,
}

impl Pair {
    pub(super) fn roles(self) -> (Role, Role) {
        match self {
            Self::Mirror => (Role::Mirror, Role::Mirror),
            Self::Span => (Role::Span, Role::Span),
            Self::Different => (Role::Mirror, Role::Separate),
        }
    }
}

fn direction(s: &Screen) -> &'static str {
    if (s.x, s.y) == (0, 0) {
        "Primary"
    } else if s.x.unsigned_abs() >= s.y.unsigned_abs() {
        if s.x < 0 { "Left" } else { "Right" }
    } else if s.y < 0 {
        "Above"
    } else {
        "Below"
    }
}

pub(super) fn screen_name(s: &Screen, screens: &[Screen]) -> String {
    let name = direction(s);
    let same = screens.iter().filter(|other| direction(other) == name);
    if same.clone().count() > 1 {
        let rank = same
            .filter(|other| (other.x, other.y, &other.key) < (s.x, s.y, &s.key))
            .count();
        format!("{name} {}", rank + 1)
    } else {
        name.into()
    }
}

const ACCENT: Color32 = Color32::from_rgb(111, 226, 198);

fn selection(ui: &mut Ui, size: Vec2, title: &str, active: bool) -> (Rect, Response, Painter) {
    let (area, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, active, title));
    let bg = if active {
        Color32::from_rgb(25, 68, 66)
    } else if response.hovered() {
        Color32::from_rgb(49, 64, 82)
    } else {
        Color32::from_rgb(35, 44, 58)
    };
    let line = if active || response.has_focus() {
        ACCENT
    } else {
        Color32::from_rgb(64, 78, 99)
    };
    let paint = ui.painter().with_clip_rect(ui.clip_rect().intersect(area));
    paint.rect(area, 7., bg, Stroke::new(1_f32, line), StrokeKind::Inside);
    (
        area,
        response.on_hover_cursor(CursorIcon::PointingHand),
        paint,
    )
}

fn card(ui: &mut Ui, width: f32, title: &str, wall: &Wall, active: bool) -> Response {
    let (area, response, paint) = selection(ui, vec2(width, 59.), title, active);
    if active && width >= 176. {
        let center = area.right_top() + vec2(-16., 17.);
        paint.circle_filled(center, 7., ACCENT);
        paint.add(Shape::line(
            vec![
                center + vec2(-3.5, 0.),
                center + vec2(-1., 2.5),
                center + vec2(3.5, -2.5),
            ],
            Stroke::new(1.6_f32, Color32::from_rgb(21, 62, 60)),
        ));
    }
    let mut x = area.left() + 11.;
    if width >= 164. {
        let icon = Rect::from_min_size(pos2(x, area.top() + 14.), vec2(47., 29.));
        let ink = if active {
            ACCENT
        } else {
            Color32::from_rgb(148, 166, 196)
        };
        for tile in &wall.tiles {
            let r = super::canvas::frame(tile.area, icon, 1.5);
            if r.is_positive() {
                paint.rect_filled(
                    r,
                    1.,
                    if tile.locked {
                        ink
                    } else {
                        ink.gamma_multiply(0.7)
                    },
                );
            }
        }
        paint.hline(
            icon.center().x - 6. ..=icon.center().x + 6.,
            icon.bottom() + 4.,
            Stroke::new(2_f32, ink),
        );
        x += 59.;
    }
    paint.text(
        pos2(x, area.top() + 10.),
        Align2::LEFT_TOP,
        title,
        FontId::proportional(15.),
        if active { ACCENT } else { Color32::WHITE },
    );
    paint.text(
        pos2(x, area.top() + 31.),
        Align2::LEFT_TOP,
        grid_summary(wall),
        FontId::proportional(12.5),
        Color32::from_rgb(199, 212, 229),
    );
    response
}

fn grid_summary(wall: &Wall) -> String {
    let count = wall.tiles.len();
    let unit = if count == 1 { "tile" } else { "tiles" };
    let fit = if wall.settings.fit { "Fit" } else { "Crop" };
    format!("{count} {unit}  ·  {fit}")
}

impl App {
    pub(super) fn pair_buttons(&mut self, ui: &mut Ui) {
        let current = self.current_pair();
        let w = ((ui.available_width() - 2. * ui.spacing().item_spacing.x) / 3.).floor();
        ui.horizontal(|ui| {
            for (mode, label) in [
                (Pair::Mirror, "Mirror both"),
                (Pair::Span, "Span both"),
                (
                    Pair::Different,
                    if w >= 107. {
                        "Different grids"
                    } else {
                        "Separate"
                    },
                ),
            ] {
                let active = Some(mode) == current;
                let (r, response, paint) = selection(ui, vec2(w, 68.), label, active);
                let ink = if active {
                    ACCENT
                } else {
                    Color32::from_rgb(170, 192, 220)
                };
                for right in [false, true] {
                    let center = pos2(r.center().x + if right { 17. } else { -17. }, r.top() + 21.);
                    let screen = Rect::from_center_size(center, vec2(31., 20.));
                    paint.rect_stroke(screen, 3., Stroke::new(1_f32, ink), StrokeKind::Inside);
                    let inside = screen.shrink(3.);
                    let cols = match (mode, right) {
                        (Pair::Span, _) => 1,
                        (Pair::Different, true) => 3,
                        _ => 2,
                    };
                    for i in 0..cols {
                        let col = inside.width() / cols as f32;
                        let start = inside.left_top() + vec2(i as f32 * col, 0.);
                        let part = Rect::from_min_size(start, vec2(col - 1., inside.height()));
                        paint.rect_filled(
                            part,
                            1.,
                            if i % 2 == 0 {
                                ink
                            } else {
                                ink.gamma_multiply(0.55)
                            },
                        );
                    }
                    paint.hline(
                        center.x - 4. ..=center.x + 4.,
                        screen.bottom() + 3.,
                        Stroke::new(1.5_f32, ink),
                    );
                }
                paint.text(
                    pos2(r.center().x, r.bottom() - 18.),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional(14.),
                    if active { ink } else { Color32::WHITE },
                );
                if response.clicked() && !active {
                    self.choose_pair(mode);
                }
            }
        });
        match self.current_pair() {
            Some(Pair::Mirror) => {
                ui.small("Both screens show the same grid and share its settings.")
            }
            Some(Pair::Span) => {
                ui.small("One wide grid spans both screens. Its settings apply to both.")
            }
            Some(Pair::Different) => return,
            None => ui.small("Choose how to use your two screens."),
        };
    }

    pub(super) fn pair_screens(&self) -> Option<(&Screen, &Screen)> {
        let screens = &self.displays.screens;
        if screens.len() != 2
            || (self.studio.live && self.studio.outputs.len() != 2)
            || self
                .studio
                .roles
                .keys()
                .any(|key| !screens.iter().any(|s| &s.key == key))
        {
            return None;
        }
        Some((
            screens.iter().find(|s| (s.x, s.y) == (0, 0))?,
            screens.iter().find(|s| (s.x, s.y) != (0, 0))?,
        ))
    }

    pub(super) fn current_pair(&self) -> Option<Pair> {
        let (a, b) = self.pair_screens()?;
        let roles = (
            *self.studio.roles.get(&a.key)?,
            *self.studio.roles.get(&b.key)?,
        );
        [Pair::Mirror, Pair::Span, Pair::Different]
            .into_iter()
            .find(|pair| pair.roles() == roles)
    }

    pub(super) fn select_output_grid(&mut self, id: ViewportId) {
        let key = self
            .studio
            .grids
            .keys()
            .find(|key| ViewportId::from_hash_of(key) == id)
            .cloned();
        self.select_grid(key);
    }

    pub(super) fn editing_grid(&mut self) -> &mut App {
        match &self.studio.editing {
            None => self,
            Some(key) => self.studio.grids.get_mut(key).expect("assigned grid"),
        }
    }

    fn select_grid(&mut self, key: Option<String>) {
        self.studio.editing = key;
        if self.tab == Panel::Saved {
            self.editing_grid().refresh_saved();
        }
    }

    // One choice per editable grid, even when several outputs share it.
    fn grid_choices(&self) -> Vec<(Option<String>, String)> {
        let screens = &self.displays.screens;
        let mut ordered: Vec<_> = screens
            .iter()
            .filter_map(|s| self.studio.roles.get(&s.key).map(|&r| (s, r)))
            .collect();
        ordered.sort_by_key(|(s, _)| (s.x, s.y));
        let shared = ordered.iter().filter(|(_, r)| *r != Role::Separate).count();
        let mut choices = Vec::new();
        if shared == 0 {
            choices.push((None, "Main grid".into()));
        }
        let mut added = false;
        for (s, role) in ordered {
            if role == Role::Separate {
                choices.push((Some(s.key.clone()), screen_name(s, screens)));
            } else if !added {
                let name = if shared == 1 {
                    screen_name(s, screens)
                } else {
                    match self.current_pair() {
                        Some(Pair::Span) => "Both · Span".into(),
                        Some(Pair::Mirror) => "Both · Mirror".into(),
                        _ => format!("Shared · {shared} screens"),
                    }
                };
                choices.push((None, name));
                added = true;
            }
        }
        choices
    }

    pub(super) fn grid_picker(&mut self, ui: &mut Ui, setup: bool) {
        let choices = self.grid_choices();
        if choices.len() == 1 && (setup || self.displays.screens.len() < 2) {
            return;
        }
        let selected = &self.studio.editing;
        let mut next = None;
        let split = matches!(self.current_pair(), Some(Pair::Mirror | Pair::Span));
        let mut configure = false;
        let wall = |key: &Option<String>| match key {
            Some(key) => &self.studio.grids[key].wall,
            None => &self.wall,
        };
        let width = ui.available_width();
        if choices.len() > 3 || (choices.len() > 2 && width < 375.) {
            let Some((key, title)) = choices.iter().find(|(k, _)| k == selected) else {
                return;
            };
            ComboBox::from_id_salt("edit-grid")
                .width(width)
                .selected_text(format!(
                    "Editing   {title}    ·    {}",
                    grid_summary(wall(key))
                ))
                .show_ui(ui, |ui| {
                    for (key, title) in &choices {
                        let label = format!("{title}    ·    {}", grid_summary(wall(key)));
                        if ui.selectable_label(key == selected, label).clicked() {
                            next = Some(key.clone());
                        }
                    }
                });
        } else {
            let count = choices.len().max(2) as f32;
            let w = ((width - ui.spacing().item_spacing.x * (count - 1.)) / count).floor();
            ui.horizontal(|ui| {
                for (key, title) in &choices {
                    if card(ui, w, title, wall(key), !setup && selected == key)
                        .on_hover_text(format!("Edit {title}"))
                        .clicked()
                    {
                        next = Some(key.clone());
                    }
                }
                if choices.len() == 1 {
                    let label = if split {
                        "Different grids"
                    } else {
                        "Set up screens"
                    };
                    configure = ui
                        .add_sized([w, 59.], Button::new(label).corner_radius(7))
                        .on_hover_text("Choose a layout, framing and playback for each screen.")
                        .clicked();
                }
            });
        }
        if configure {
            if split {
                self.choose_pair(Pair::Different);
            } else {
                self.tab = Panel::Screens;
            }
        }
        if let Some(key) = next {
            self.select_grid(key);
            if setup {
                self.tab = Panel::Layout;
            }
        }
    }
}
