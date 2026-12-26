use super::*;
use egui::{Context, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, ViewportId, vec2};

pub(super) fn key(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::default(),
    }
}

fn pointer(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        pressed,
        button: PointerButton::Primary,
        modifiers: Modifiers::default(),
    }
}

fn draw(app: &mut App, ctx: &Context, id: ViewportId, events: Vec<Event>) -> Vec<(String, Pos2)> {
    let mut input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1024., 744.))),
        viewport_id: id,
        events,
        ..Default::default()
    };
    input.viewports.entry(id).or_default();
    let output = ctx.run(input, |ctx| {
        assert!(!app.output_controls(ctx, id));
    });
    let mut labels = vec![];
    fn record(s: &egui::Shape, labels: &mut Vec<(String, Pos2)>) {
        match s {
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    record(shape, labels);
                }
            }
            egui::Shape::Text(t) => labels.push((
                t.galley.text().to_owned(),
                t.visual_bounding_rect().center(),
            )),
            _ => {}
        }
    }
    for clipped in output.shapes {
        record(&clipped.shape, &mut labels);
    }
    labels
}

fn click(app: &mut App, ctx: &Context, id: ViewportId, text: &str) {
    let labels = draw(app, ctx, id, vec![]);
    let pos = labels
        .iter()
        .find(|(t, _)| t == text)
        .unwrap_or_else(|| panic!("Missing {text} in {labels:?}"))
        .1;
    draw(
        app,
        ctx,
        id,
        vec![Event::PointerMoved(pos), pointer(pos, true)],
    );
    draw(app, ctx, id, vec![pointer(pos, false)]);
}

#[test]
fn edit_on_either_screen_without_stopping_the_span() {
    use crate::workspace::{Role, screen};
    let temp = tempfile::tempdir().unwrap();
    let mut app = App::new(temp.path().into(), false);
    app.wall.grid(2, app.viewport);
    app.wall.settings.fit = false;
    app.displays.screens = vec![screen("left", 0, 0), screen("right", 1920, -97)];
    app.assign("left", Role::Span);
    app.assign("right", Role::Span);
    app.start_outputs().unwrap();
    let ctx = Context::default();
    for key_name in ["left", "right"] {
        let id = ViewportId::from_hash_of(key_name);
        draw(&mut app, &ctx, id, vec![key(Key::S)]);
        assert_eq!(app.studio.panel, Some(id));
        click(&mut app, &ctx, id, "Layout");
        click(&mut app, &ctx, id, "Fit  ·  Show all");
        assert!(app.wall.settings.fit);
        click(&mut app, &ctx, id, "Crop  ·  Fill tile");
        assert!(!app.wall.settings.fit);
        click(&mut app, &ctx, id, "Screens");
        click(&mut app, &ctx, id, "Rotate grids together");
        assert_eq!(app.studio.options.interval != 0, key_name == "left");
        draw(&mut app, &ctx, id, vec![key(Key::Escape)]);
        assert!(app.studio.panel.is_none());
        assert!(app.studio.live);
    }
}

#[test]
fn saved_dates_survive_reload_and_overwrite() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = App::new(temp.path().into(), false);
    app.wall.grid(3, app.viewport);
    app.wall.folders.push(temp.path().to_owned());
    app.title = "Desk".into();
    app.save(false).unwrap();
    let created = app.presets[0].dates.created.unwrap();
    assert_eq!(app.presets[0].dates.updated, Some(created));
    app.title = "Studio".into();
    app.save(true).unwrap();
    assert_eq!(app.presets[0].dates.created, Some(created));
    assert!(app.presets[0].dates.updated.unwrap() >= created);
    assert_eq!(app.presets[0].name, "Studio");
    let old = serde_json::json!({"id":11,"name":"Old","kind":"Layout","wall":app.wall});
    let p: Preset = serde_json::from_value(old).unwrap();
    assert_eq!(p.dates, store::Dates::default());
}
