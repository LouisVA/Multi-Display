use crate::{layout::*, store::*, wall::*};
use serde_json::Value;
use std::sync::atomic::AtomicBool;

#[test]
fn preload_does_not_consume_history_or_shuffle() {
    use std::time::{Duration, Instant};
    let dir = tempfile::tempdir().unwrap();
    let red = dir.path().join("red.png");
    let green = dir.path().join("green.png");
    for (p, colour) in [(&red, [255, 0, 0, 255]), (&green, [0, 255, 0, 255])] {
        image::RgbaImage::from_pixel(8, 8, image::Rgba(colour))
            .save(p)
            .unwrap();
    }
    let mut app = crate::App::new(dir.path().into(), false);
    app.wall.grid(1, app.viewport);
    app.wall.tiles[0].file = Some(red.clone());
    app.wall.tiles[0].elapsed = 9.;
    app.pool.replace(vec![red.clone(), green.clone()]);
    let ctx = eframe::egui::Context::default();
    app.wall.tiles[0].locked = true;
    app.tick(&ctx, 0.);
    assert!(!app.library.pending.iter().any(|(p, _)| p == &green));
    app.wall.tiles[0].locked = false;
    app.wall.settings.preload = false;
    app.tick(&ctx, 0.);
    assert!(!app.library.pending.iter().any(|(p, _)| p == &green));
    app.wall.settings.preload = true;
    let until = Instant::now() + Duration::from_secs(3);
    while app.library.pictures.len() < 2 {
        app.tick(&ctx, 0.);
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(app.pool.seen.is_empty());
    assert!(app.wall.tiles[0].back.is_empty());
    assert_eq!(app.wall.tiles[0].file.as_ref(), Some(&red));
    app.tick(&ctx, 1.1);
    assert_eq!(app.wall.tiles[0].file.as_ref(), Some(&green));
    assert_eq!(app.wall.tiles[0].back.front(), Some(&red));
    assert_eq!(app.pool.seen.len(), 1);
    assert_eq!(
        app.picture(0).unwrap().pixels().get_pixel(0, 0).0,
        [0, 255, 0, 255]
    );
}

#[test]
fn failed_history_thumbnail_does_not_block_the_grid() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("late.png");
    let mut library = crate::media::Library::new(&dir.path().join("dimensions.json"));
    let ctx = eframe::egui::Context::default();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(3);
    for size in [192, 640] {
        library.request(&path, size);
        while !library.pending.is_empty() {
            library.poll(&ctx, 0., false, None, None);
            assert!(std::time::Instant::now() < until);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(!library.failed.contains(&path));
        if size == 192 {
            image::RgbaImage::new(4, 4).save(&path).unwrap();
        }
    }
    assert!(library.pictures.contains_key(&(path, 640)));
}

#[test]
fn previous_settings_load_with_playback_defaults() {
    let mut json = serde_json::to_value(Settings::default()).unwrap();
    for key in [
        "proxies",
        "preload",
        "smart_shuffle",
        "mix_folders",
        "folder_weights",
        "crossfade_ms",
    ] {
        json.as_object_mut().unwrap().remove(key);
    }
    assert_eq!(
        serde_json::from_value::<Settings>(json).unwrap(),
        Settings::default()
    );
}

#[test]
#[ignore = "Requires bundled FFmpeg and MULTI_DISPLAY_TEST_MP4"]
fn video_poster_bridges_rotation_until_first_frame() {
    use std::time::{Duration, Instant};
    let dir = tempfile::tempdir().unwrap();
    let mut app = crate::App::new(dir.path().into(), false);
    let image = dir.path().join("first.png");
    image::RgbaImage::new(8, 8).save(&image).unwrap();
    let video = std::path::PathBuf::from(std::env::var_os("MULTI_DISPLAY_TEST_MP4").unwrap());
    app.wall.grid(1, app.viewport);
    app.wall.tiles[0].file = Some(image);
    app.wall.tiles[0].elapsed = 9.;
    app.pool.replace(vec![video.clone()]);
    let ctx = eframe::egui::Context::default();
    let until = Instant::now() + Duration::from_secs(8);
    let poster = (video, crate::media::POSTER);
    while !app.library.pictures.contains_key(&poster) {
        app.tick(&ctx, 0.);
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(app.players.is_empty());
    app.tick(&ctx, 1.1);
    assert_eq!(app.picture(0).unwrap().pixels().width(), 480);
    while app.library.pictures.contains_key(&poster) {
        app.tick(&ctx, 0.01);
        assert!(Instant::now() < until);
        assert!(app.picture(0).is_some());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(app.players[&0].frames() > 0);
}

#[test]
fn paused_gif_and_exports_share_the_displayed_frame() {
    use image::{
        Delay, Frame, Rgba, RgbaImage,
        codecs::gif::{GifEncoder, Repeat},
    };
    use std::time::{Duration, Instant};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("two-colours.GIF");
    let red = Rgba([255, 0, 0, 255]);
    let green = Rgba([0, 255, 0, 255]);
    {
        let mut writer = GifEncoder::new(std::fs::File::create(&path).unwrap());
        writer.set_repeat(Repeat::Infinite).unwrap();
        for colour in [red, green] {
            writer
                .encode_frame(Frame::from_parts(
                    RgbaImage::from_pixel(8, 8, colour),
                    0,
                    0,
                    Delay::from_numer_denom_ms(100, 1),
                ))
                .unwrap();
        }
    }
    let mut app = crate::App::new(dir.path().to_owned(), false);
    app.wall.grid(2, [640., 320.]);
    app.wall.settings.play = Play::Static;
    for tile in &mut app.wall.tiles {
        tile.file = Some(path.clone());
        tile.locked = true;
    }
    let ctx = eframe::egui::Context::default();
    let deadline = Instant::now() + Duration::from_secs(3);
    while app.picture(0).is_none() {
        app.tick(&ctx, 0.);
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(app.library.pictures.len(), 1);
    assert!(app.players.is_empty());
    assert_eq!(app.picture(0).unwrap().id(), app.picture(1).unwrap().id());
    assert_eq!(*app.compose([64, 32]).get_pixel(16, 16), red);
    app.wall.paused = true;
    app.tick(&ctx, 0.12);
    assert_eq!(*app.compose([64, 32]).get_pixel(16, 16), red);
    app.wall.paused = false;
    for colour in [green, red] {
        app.tick(&ctx, 0.1);
        while *app.picture(0).unwrap().pixels().get_pixel(0, 0) != colour {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
            app.tick(&ctx, 0.);
        }
        assert_eq!(*app.compose([64, 32]).get_pixel(48, 16), colour);
    }
    app.wall.tiles.clear();
    app.tick(&ctx, 0.);
    assert!(app.library.pictures.is_empty());
}

fn coverage(areas: &[Area]) {
    assert!((areas.iter().map(|a| a.size()).sum::<f32>() - 1.).abs() < 0.00001);
    for (i, a) in areas.iter().enumerate() {
        assert!(a.valid());
        for b in &areas[..i] {
            assert!(
                a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top
            )
        }
    }
}
fn quality(f: Vec<f32>) -> [f32; 4] {
    [
        f.iter().filter(|v| **v < 0.6).count() as f32,
        f.iter().filter(|v| **v < 0.7).count() as f32,
        -f.iter().copied().fold(1., f32::min),
        f.iter().map(|v| 1. - v).sum(),
    ]
}
#[test]
fn original_crop_quality_and_coverage() {
    let fixtures: Vec<Value> =
        serde_json::from_str(include_str!("../tests/layout-cases.json")).unwrap();
    let num = |n: &Value| n.as_f64().unwrap() as f32;
    for f in fixtures {
        let view = &f["context"]["viewport"];
        let viewport = [num(&view["width"]), num(&view["height"])];
        let gap = num(&f["context"]["settings"]["gap"]);
        let mut previous = vec![];
        for (desc, expected) in [
            ("descriptors", "expected"),
            ("refreshDescriptors", "refreshExpected"),
        ] {
            let aspects: Vec<_> = f[desc]
                .as_array()
                .unwrap()
                .iter()
                .map(|d| num(&d["aspect"]))
                .collect();
            let original = &f[expected];
            let baseline = quality(
                original["placements"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|t| {
                        let a = Area {
                            right: num(&t["w"]) / num(&original["columns"]),
                            bottom: num(&t["h"]) / num(&original["rows"]),
                            ..Default::default()
                        };
                        visibility(
                            a,
                            viewport,
                            gap,
                            aspects[t["index"].as_u64().unwrap() as usize],
                        )
                    })
                    .collect(),
            );
            let plan = Plan {
                aspects,
                viewport,
                gap,
                previous,
            };
            previous = plan.solve(&AtomicBool::new(false));
            coverage(&previous);
            let actual = quality(
                previous
                    .iter()
                    .zip(&plan.aspects)
                    .map(|(r, a)| visibility(*r, viewport, gap, *a))
                    .collect(),
            );
            for (a, b) in actual.into_iter().zip(baseline) {
                if (a - b).abs() > 0.0001 {
                    assert!(a < b, "{} {desc}: {actual:?} vs {baseline:?}", f["name"]);
                    break;
                }
            }
        }
    }
}
#[test]
fn mixed_and_landscape() {
    for (viewport, aspects, minimum) in [
        ([1280., 800.], vec![2.2; 4], 0.7),
        (
            [540., 960.],
            vec![
                2.2, 1.8, 1.55, 1.3, 1.1, 0.95, 0.8, 0.68, 0.58, 0.5, 0.42, 0.35,
            ],
            0.75,
        ),
        (
            [1280., 800.],
            vec![2.2, 1.8, 1.55, 1.3, 1.1, 0.95, 0.8, 0.68],
            0.75,
        ),
    ] {
        let plan = Plan {
            aspects,
            viewport,
            gap: 2.,
            previous: vec![],
        };
        let areas = plan.solve(&AtomicBool::new(false));
        coverage(&areas);
        for (a, r) in areas.iter().zip(plan.aspects) {
            assert!(visibility(*a, viewport, 2., r) >= minimum)
        }
    }
}
#[test]
fn seam_and_merge() {
    let mut w = Wall::default();
    w.grid(4, [1000., 1000.]);
    w.split(1, true);
    let moved = resize(&w.areas(), 0, false, -0.17, 0.08, 0.007);
    coverage(&moved);
    assert_eq!(moved[0].right, 1. / 3.);
    assert_eq!(moved[4].left, moved[0].right);
    assert_eq!(moved[2].right, 0.5);
    w.apply(&moved);
    assert!(w.merge_bounds(&[0, 3]).is_none());
    assert!(!w.merge_bounds(&[0, 1]).unwrap().1);
    w.merge(&[0, 1, 4]);
    assert_eq!(w.tiles.len(), 3);
    w.merge(&[0, 1, 2]);
    assert_eq!(w.tiles.len(), 1);
    w.restore(0);
    w.restore(0);
    assert_eq!(w.tiles.len(), 5);
    coverage(&w.areas());
}
#[test]
fn zoom_preserves_pointer() {
    let mut c = Crop::default();
    let b = c.bounds(400., 300., 2., false);
    c.zoom_at([400., 300.], b, [90., 110.], 2.);
    let after = c.bounds(400., 300., 2., false);
    assert!(((90. - b[0]) / b[2] - (90. - after[0]) / after[2]).abs() < 0.00001);
    assert_eq!(
        Crop::default().bounds(200., 100., 1., true),
        [50., 0., 100., 100.]
    );
}
#[test]
fn store_concurrency_and_corruption() {
    let root = tempfile::tempdir().unwrap();
    let store = Store(root.path().to_owned());
    let mut wall = Wall::default();
    wall.grid(1, [100., 100.]);
    std::thread::scope(|s| {
        for id in 0..8 {
            let p = Preset {
                dates: Default::default(),
                id,
                name: id.to_string(),
                kind: Save::Exact,
                wall: wall.clone(),
            };
            let store = &store;
            s.spawn(move || store.change(None, None, Some(p)).unwrap());
        }
    });
    assert_eq!(store.list(None).unwrap().len(), 8);
    store.change(None, Some(3), None).unwrap();
    assert!(store.change(None, Some(3), None).is_err());
    assert_eq!(store.list(None).unwrap().len(), 7);
    let path = store.path(None);
    std::fs::write(&path, "{broken").unwrap();
    assert!(store.change(None, Some(4), None).is_err());
    assert_eq!(std::fs::read_to_string(path).unwrap(), "{broken");
}
#[test]
fn scan_nested_files_and_skip_links() {
    let root = tempfile::tempdir().unwrap();
    let p = root.path();
    let nested = p.join("photos");
    std::fs::create_dir(&nested).unwrap();
    std::fs::write(p.join("A #1.PNG"), "image").unwrap();
    std::fs::write(p.join("notes.txt"), "note").unwrap();
    std::fs::write(nested.join("v.WEBM"), "video").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(p, nested.join("loop")).unwrap();
    assert_eq!(scan(vec![p.into()], false, vec![]).len(), 1);
    assert_eq!(scan(vec![p.into()], true, vec![]).len(), 2);
}
#[test]
fn rotation_selection_and_history() {
    let mut w = Wall::default();
    w.grid(1, [100., 100.]);
    let mut pool = Pool::default();
    for i in 0..20 {
        pool.files.push(format!("{i}.png").into())
    }
    pool.files.push("wide.mp4".into());
    pool.next(
        &mut w,
        0,
        |p| {
            if kind(p) == Some(Kind::Video) {
                Some(1.8)
            } else {
                Some(0.5)
            }
        },
        1.8,
    );
    assert_eq!(w.tiles[0].file.as_ref().unwrap().to_str(), Some("wide.mp4"));
    w.settings.limit = 0;
    pool.next(&mut w, 0, |_| None, 1.);
    assert_eq!(kind(w.tiles[0].file.as_ref().unwrap()), Some(Kind::Image));
    let mut h = History::default();
    for _ in 0..50 {
        h.save(&w)
    }
    assert_eq!(h.undo.len(), 40);
}

#[test]
fn weighted_folders_ignore_size_and_preserve_turns_on_preview() {
    let mut wall = Wall {
        folders: vec!["photos".into(), "photos/trips".into()],
        ..Default::default()
    };
    wall.grid(1, [640., 480.]);
    wall.settings.mix_folders = true;
    wall.settings.folder_weights = vec![1, 3];
    let mut pool = Pool::default();
    let files = (0..60)
        .map(|i| format!("photos/{i}.jpg").into())
        .chain((0..4).map(|i| format!("photos/trips/{i}.png").into()))
        .collect();
    pool.replace(files);
    let mut trips = 0;
    for _ in 0..80 {
        let credit = pool.credit;
        let prediction = pool.candidate(&wall, 0, |_| None, 1.);
        assert_eq!(credit, pool.credit);
        assert_ne!(prediction, wall.tiles[0].file);
        pool.next(&mut wall, 0, |_| None, 1.);
        assert_eq!(prediction, wall.tiles[0].file);
        trips += usize::from(prediction.unwrap().starts_with("photos/trips"));
    }
    assert_eq!(trips, 60);
    let credit = pool.credit;
    wall.tiles[0].rules.source = Some("photos/trips".into());
    pool.next(&mut wall, 0, |_| None, 1.);
    assert!(
        wall.tiles[0]
            .file
            .as_ref()
            .unwrap()
            .starts_with("photos/trips")
    );
    assert_eq!(pool.credit, credit);
    wall.tiles[0].rules.source = None;
    wall.settings.favourites = true;
    pool.favourites.insert("photos/3.jpg".into());
    pool.next(&mut wall, 0, |_| None, 1.);
    assert_eq!(wall.tiles[0].file, Some("photos/3.jpg".into()));
    assert_eq!(pool.credit, credit);
}

#[test]
fn smart_shuffle_retains_recency_across_rescans_and_filters() {
    let mut wall = Wall::default();
    wall.grid(1, [640., 480.]);
    let mut pool = Pool::default();
    let files: Vec<std::path::PathBuf> = (0..5).map(|i| format!("{i}.png").into()).collect();
    pool.replace(files.clone());
    let mut choices = vec![];
    for _ in 0..5 {
        pool.next(&mut wall, 0, |_| None, 1.);
        let path = wall.tiles[0].file.clone().unwrap();
        assert!(!choices.contains(&path));
        choices.push(path);
        pool.replace(files.clone());
    }
    pool.favourites.insert(choices[2].clone());
    wall.settings.favourites = true;
    pool.next(&mut wall, 0, |_| None, 1.);
    assert_eq!(wall.tiles[0].file.as_ref(), Some(&choices[2]));
    wall.settings.favourites = false;
    pool.next(&mut wall, 0, |_| None, 1.);
    assert_eq!(wall.tiles[0].file.as_ref(), Some(&choices[0]));
    let mut changed = files;
    changed.retain(|p| p != &choices[3]);
    changed.push("new.jpg".into());
    pool.replace(changed);
    assert!(!pool.seen.contains_key(&choices[3]));
    pool.next(&mut wall, 0, |_| None, 1.);
    assert_eq!(wall.tiles[0].file, Some("new.jpg".into()));
}

#[test]
fn folder_weights_follow_saved_grids_and_leave_templates_portable() {
    let dir = tempfile::tempdir().unwrap();
    let mut wall = Wall {
        folders: vec![dir.path().join("a"), dir.path().join("b")],
        ..Default::default()
    };
    wall.grid(2, [640., 480.]);
    wall.settings.mix_folders = true;
    wall.settings.smart_shuffle = false;
    wall.settings.folder_weights = vec![4, 1];
    for mode in [Save::Layout, Save::Exact, Save::Template] {
        let saved = wall.snapshot(mode);
        let loaded: Wall = serde_json::from_slice(&serde_json::to_vec(&saved).unwrap()).unwrap();
        validate(&loaded).unwrap();
        assert_eq!(loaded, saved);
        if mode == Save::Template {
            assert!(loaded.settings.folder_weights.is_empty());
        } else {
            assert_eq!(loaded.settings.folder_weights, vec![4, 1]);
        }
    }
    for invalid in [vec![0], vec![11, 1], vec![1, 2, 3]] {
        wall.settings.folder_weights = invalid;
        assert!(validate(&wall).is_err());
    }
}
