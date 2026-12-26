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
        let stop = if id != ViewportId::ROOT {
            app.output_controls(ctx, id)
        } else if app.studio.live {
            app.live_controls(ctx, id)
        } else {
            assert_eq!(app.settings_window(ctx), None);
            false
        };
        if stop {
            app.return_to_screens(ctx);
        }
        app.finish_pair_change(ctx);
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

pub(super) fn click(app: &mut App, ctx: &Context, id: ViewportId, text: &str) {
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
fn stop_is_pinned_above_every_tab_and_keeps_both_grids() {
    use crate::workspace::screen;
    let temp = tempfile::tempdir().unwrap();
    let mut app = App::new(temp.path().into(), false);
    app.wall.grid(8, app.viewport);
    app.displays.screens = vec![screen("a", 0, 0), screen("b", 1920, -97)];
    app.choose_pair(super::targets::Pair::Different);
    let second = app.studio.grids.get_mut("b").unwrap();
    second.wall.grid(4, second.viewport);
    second.wall.settings.fit = true;
    let primary = app.wall.clone();
    let right = app.studio.grids["b"].wall.clone();
    for (i, label) in ["Layout", "Playback", "Saved", "History", "Screens"]
        .iter()
        .enumerate()
    {
        let ctx = Context::default();
        let id = ViewportId::from_hash_of(if i % 2 == 0 { "a" } else { "b" });
        app.start_outputs().unwrap();
        draw(&mut app, &ctx, id, vec![key(Key::S)]);
        click(&mut app, &ctx, id, label);
        let labels = draw(&mut app, &ctx, id, vec![]);
        let positions: Vec<_> = labels.iter().filter(|(t, _)| t == "Stop outputs").collect();
        assert_eq!(positions.len(), 1);
        assert!(positions[0].1.y < 70.);
        assert!(labels.iter().any(|(t, _)| t == "Hide settings"));
        click(&mut app, &ctx, id, "Stop outputs");
        assert!(!app.studio.live && app.settings);
        assert_eq!(app.tab, Panel::Screens);
        assert!(app.studio.outputs.is_empty() && app.studio.panel.is_none());
        assert_eq!(app.wall, primary);
        assert_eq!(app.studio.grids["b"].wall, right);
    }
}

#[test]
fn exit_controls_appear_at_start_and_return_on_pointer_movement() {
    use crate::workspace::screen;
    let temp = tempfile::tempdir().unwrap();
    let mut app = App::new(temp.path().into(), false);
    app.wall.grid(4, app.viewport);
    app.displays.screens = vec![screen("a", 0, 0), screen("b", 1920, -97)];
    app.choose_pair(super::targets::Pair::Span);
    app.start_outputs().unwrap();
    let ctx = Context::default();
    for key in ["a", "b"] {
        let id = ViewportId::from_hash_of(key);
        draw(&mut app, &ctx, id, vec![]);
        let labels = draw(&mut app, &ctx, id, vec![]);
        for expected in ["Settings", "S", "Stop outputs", "Esc"] {
            assert!(labels.iter().any(|(s, _)| s == expected), "{labels:?}");
        }
    }
    let right = ViewportId::from_hash_of("b");
    app.studio.started = Some(Instant::now() - std::time::Duration::from_secs(5));
    let idle = draw(&mut app, &ctx, right, vec![]);
    assert!(!idle.iter().any(|(s, _)| s == "Stop outputs"));
    draw(
        &mut app,
        &ctx,
        right,
        vec![Event::PointerMoved(Pos2::new(500., 250.))],
    );
    click(&mut app, &ctx, right, "Stop outputs");
    assert!(!app.studio.live && app.settings);
    assert_eq!(app.tab, Panel::Screens);
}

#[test]
fn stop_works_from_a_different_screen_while_settings_are_open() {
    use crate::workspace::{Role, screen};
    let temp = tempfile::tempdir().unwrap();
    let mut app = App::new(temp.path().into(), false);
    app.wall.grid(4, app.viewport);
    app.displays.screens = vec![
        screen("main", 0, 0),
        screen("left", -1920, 0),
        screen("right", 1920, 0),
    ];
    app.assign("left", Role::Mirror);
    app.assign("right", Role::Mirror);
    let left = ViewportId::from_hash_of("left");
    for id in [ViewportId::ROOT, ViewportId::from_hash_of("right")] {
        let ctx = Context::default();
        app.start_outputs().unwrap();
        draw(&mut app, &ctx, left, vec![key(Key::S)]);
        assert_eq!(app.studio.panel, Some(left));
        draw(
            &mut app,
            &ctx,
            id,
            vec![Event::PointerMoved(Pos2::new(700., 120.))],
        );
        let labels = draw(&mut app, &ctx, id, vec![]);
        // Esc would hide Settings on the left screen. The button stops all outputs.
        assert!(!labels.iter().any(|(s, _)| s == "Esc"));
        click(&mut app, &ctx, id, "Stop outputs");
        assert!(!app.studio.live && app.settings);
        assert!(app.studio.panel.is_none());
        assert_eq!(app.tab, Panel::Screens);
    }
}

#[test]
fn hide_settings_and_escape_reveal_the_exit_shortcut() {
    use crate::workspace::screen;
    let temp = tempfile::tempdir().unwrap();
    let mut app = App::new(temp.path().into(), false);
    app.wall.grid(4, app.viewport);
    app.displays.screens = vec![screen("a", 0, 0), screen("b", 1920, 0)];
    app.choose_pair(super::targets::Pair::Mirror);
    app.start_outputs().unwrap();
    let ctx = Context::default();
    let id = ViewportId::from_hash_of("a");
    draw(&mut app, &ctx, id, vec![key(Key::S)]);
    click(&mut app, &ctx, id, "Hide settings");
    assert!(app.studio.live && app.studio.panel.is_none());
    draw(&mut app, &ctx, id, vec![]);
    click(&mut app, &ctx, id, "Settings");
    assert_eq!(app.studio.panel, Some(id));
    draw(&mut app, &ctx, id, vec![key(Key::Escape)]);
    assert!(app.studio.live && app.studio.panel.is_none());
    let labels = draw(&mut app, &ctx, id, vec![]);
    assert!(labels.iter().any(|(s, _)| s == "Esc"));
    draw(&mut app, &ctx, id, vec![key(Key::Escape)]);
    assert!(!app.studio.live && app.settings);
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
fn change_a_live_span_to_independent_grids_and_edit_from_either_output() {
    use crate::workspace::{Role, screen};
    let temp = tempfile::tempdir().unwrap();
    let mut app = App::new(temp.path().into(), false);
    app.wall.grid(6, app.viewport);
    app.wall.settings.fit = false;
    app.displays.screens = vec![screen("a", 0, 0), screen("b", 1920, -97)];
    app.assign("a", Role::Span);
    app.assign("b", Role::Span);
    app.start_outputs().unwrap();
    let ctx = Context::default();
    let right = ViewportId::from_hash_of("b");
    let primary = ViewportId::from_hash_of("a");
    draw(&mut app, &ctx, right, vec![key(Key::S)]);
    click(&mut app, &ctx, right, "Different grids");
    assert_eq!(app.studio.editing.as_deref(), Some("b"));
    assert!(app.studio.live);
    assert_eq!(app.studio.panel, Some(right));
    assert_eq!(app.output_size, Some([1920., 1080.]));
    let original = app.wall.clone();
    click(&mut app, &ctx, right, "Fit  ·  Show all");
    assert!(app.studio.grids["b"].wall.settings.fit);
    assert_eq!(app.wall, original);
    click(&mut app, &ctx, right, "Undo");
    assert!(!app.studio.grids["b"].wall.settings.fit);
    click(&mut app, &ctx, right, "Redo");
    click(&mut app, &ctx, right, "Playback");
    click(&mut app, &ctx, right, "Static");
    assert_eq!(app.studio.grids["b"].wall.settings.play, Play::Static);
    assert_eq!(app.wall, original);
    click(&mut app, &ctx, right, "Primary");
    assert_eq!(app.tab, Panel::Playback);
    assert_eq!(app.studio.editing, None);
    click(&mut app, &ctx, right, "Layout");
    click(&mut app, &ctx, right, "Right");
    assert_eq!(app.studio.editing.as_deref(), Some("b"));
    draw(&mut app, &ctx, primary, vec![key(Key::S)]);
    assert_eq!(app.studio.editing, None);
    draw(&mut app, &ctx, right, vec![key(Key::S)]);
    assert_eq!(app.studio.editing.as_deref(), Some("b"));
    click(&mut app, &ctx, right, "Screens");
    click(&mut app, &ctx, right, "Mirror both");
    assert!(app.studio.grids.is_empty());
    assert_eq!(app.studio.editing, None);
    click(&mut app, &ctx, right, "Different grids");
    assert!(app.studio.grids["b"].wall.settings.fit);
    assert_eq!(app.wall, original);
    assert!(app.studio.live);
}

#[test]
fn open_and_save_two_independent_layouts_before_starting_the_outputs() {
    use crate::workspace::screen;
    let temp = tempfile::tempdir().unwrap();
    let mut app = App::new(temp.path().into(), false);
    app.wall.folders.push(temp.path().to_owned());
    app.wall.grid(4, app.viewport);
    app.wall.settings.layout = Mode::Uniform;
    app.wall.settings.fit = true;
    app.title = "Four photos".into();
    app.save(false).unwrap();
    app.wall.grid(8, app.viewport);
    app.wall.settings.layout = Mode::Smart;
    app.wall.settings.fit = false;
    app.title = "Eight photos".into();
    app.save(false).unwrap();
    app.displays.screens = vec![screen("b", 1920, -97), screen("a", 0, 0)];
    let ctx = Context::default();
    let id = ViewportId::ROOT;
    draw(&mut app, &ctx, id, vec![]);
    click(&mut app, &ctx, id, "Set up screens");
    click(&mut app, &ctx, id, "Different grids");
    click(&mut app, &ctx, id, "Right");
    assert_eq!(app.tab, Panel::Layout);
    assert_eq!(app.studio.editing.as_deref(), Some("b"));
    click(&mut app, &ctx, id, "Saved");
    click(&mut app, &ctx, id, "Four photos");
    assert_eq!(app.studio.grids["b"].wall.tiles.len(), 4);
    assert_eq!(app.studio.grids["b"].wall.settings.layout, Mode::Uniform);
    assert!(app.studio.grids["b"].wall.settings.fit);
    assert_eq!(
        app.studio.grids["b"].layout_label.as_deref(),
        Some("Four photos")
    );
    assert_eq!(app.wall.tiles.len(), 8);
    assert_eq!(app.wall.settings.layout, Mode::Smart);
    assert!(!app.wall.settings.fit);
    let other = app.studio.grids["b"].wall.clone();
    click(&mut app, &ctx, id, "Primary");
    click(&mut app, &ctx, id, "Eight photos");
    assert_eq!(app.studio.grids["b"].wall, other);
    assert_eq!(app.wall.tiles.len(), 8);
    click(&mut app, &ctx, id, "Save all grids in a workspace…");
    draw(&mut app, &ctx, id, vec![]);
    draw(&mut app, &ctx, id, vec![Event::Text("Desk".into())]);
    click(&mut app, &ctx, id, "Save workspace");
    let workspace = app.store.workspaces().unwrap().remove("Desk").unwrap();
    assert_eq!(workspace.main, app.wall);
    assert_eq!(workspace.grids["b"], other);
    click(&mut app, &ctx, id, "Start outputs");
    assert!(app.studio.live);
    assert_eq!(app.studio.grids["b"].wall, other);
}

#[test]
fn three_screens_keep_the_selection_when_the_list_changes() {
    use crate::workspace::{Role, screen};
    let temp = tempfile::tempdir().unwrap();
    let mut app = App::new(temp.path().into(), false);
    app.wall.grid(3, app.viewport);
    app.displays.screens = vec![
        screen("right", 1920, 0),
        screen("middle", 0, 0),
        screen("left", -1920, 0),
    ];
    app.assign("middle", Role::Mirror);
    app.assign("right", Role::Separate);
    app.assign("left", Role::Separate);
    app.start_outputs().unwrap();
    let ctx = Context::default();
    let id = ViewportId::from_hash_of("middle");
    draw(&mut app, &ctx, id, vec![key(Key::S)]);
    click(&mut app, &ctx, id, "Left");
    app.displays.screens.reverse();
    app.check_outputs();
    click(&mut app, &ctx, id, "Fit  ·  Show all");
    assert!(app.studio.grids["left"].wall.settings.fit);
    assert!(!app.studio.grids["right"].wall.settings.fit);
    assert!(!app.wall.settings.fit);
    app.displays.screens.retain(|s| s.key != "left");
    app.check_outputs();
    assert_eq!(app.studio.editing, None);
    assert_eq!(app.tab, Panel::Screens);
    assert!(!app.studio.live);
    assert!(app.pair_screens().is_none());
    assert!(app.studio.grids["left"].wall.settings.fit);
}

#[test]
fn new_folders_and_first_file_drops_apply_smart_crop_to_real_dimensions() {
    let temp = tempfile::tempdir().unwrap();
    let media = temp.path().join("media");
    std::fs::create_dir(&media).unwrap();
    let paths: Vec<_> = (0..12)
        .map(|i| {
            let path = media.join(format!("{i}.png"));
            let (w, h) = if i % 2 == 0 { (30, 120) } else { (120, 30) };
            image::RgbImage::new(w, h).save(&path).unwrap();
            path
        })
        .collect();
    for drop in [false, true] {
        let mut app = App::new(temp.path().join("profile"), false);
        let ctx = Context::default();
        if drop {
            let input = RawInput {
                dropped_files: paths
                    .iter()
                    .map(|p| egui::DroppedFile {
                        path: Some(p.clone()),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| app.canvas(ctx));
        } else {
            // Opening a different folder starts fresh, including on an output.
            app.wall.settings.layout = Mode::Masonry;
            app.wall.settings.fit = true;
            app.open(media.clone());
        }
        assert_eq!(app.wall.settings.layout, Mode::Smart);
        assert!(!app.wall.settings.fit);
        assert_eq!(app.wall.tiles.len(), 12);
        let slots = app.wall.areas();
        let deadline = Instant::now() + std::time::Duration::from_secs(5);
        while app.loading.is_some() || app.layout_needed || app.job.is_some() {
            app.tick(&ctx, 0.);
            assert!(Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let visible = |areas: &[layout::Area]| -> f32 {
            areas
                .iter()
                .zip(&app.wall.tiles)
                .map(|(area, tile)| {
                    let info = &app.library.info[tile.file.as_ref().unwrap()];
                    layout::visibility(*area, app.viewport, app.wall.settings.gap, info.aspect())
                })
                .sum()
        };
        assert!(visible(&app.wall.areas()) > visible(&slots));
        assert!(
            app.wall
                .tiles
                .iter()
                .all(|t| t.locked == drop && t.crop.fit.is_none())
        );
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
