//! Read version 1 Electron presets only when no native store exists. The first
//! change writes the entire converted list to the independent Rust data folder.
use crate::{
    layout::{Area, Mode},
    store::{self, Preset},
    wall::*,
};
use serde_json::Value;
use std::{
    io,
    path::{Path, PathBuf},
};

fn number(v: &Value, default: f32) -> f32 {
    v.as_f64().map_or(default, |n| n as f32)
}
fn flag(v: &Value) -> bool {
    v.as_bool().unwrap_or(false)
}
fn filter(v: &Value) -> Kind {
    match v.as_str() {
        Some("video") => Kind::Video,
        Some("image") => Kind::Image,
        _ => Kind::Mixed,
    }
}
fn invalid() -> io::Error {
    io::Error::other("Invalid version 1 layout")
}
fn paths(v: &Value) -> Vec<PathBuf> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s.as_str().map(PathBuf::from))
        .collect()
}
fn crop(v: &Value) -> Crop {
    Crop {
        zoom: number(&v["zoom"], 1.),
        x: number(&v["x"], 50.) / 100.,
        y: number(&v["y"], 50.) / 100.,
        fit: v["fit"].as_str().map(|f| f == "fit"),
    }
}
fn tile(v: &Value, area: Area) -> io::Result<Tile> {
    let r = &v["rules"];
    let p = &v["playback"];
    let mut t = Tile {
        area,
        file: v["key"].as_str().map(PathBuf::from),
        locked: flag(&v["locked"]),
        crop: crop(&v["crop"]),
        rules: Rules {
            source: v["source"].as_str().map(PathBuf::from),
            kind: filter(&r["type"]),
            inherit: r["type"].as_str().is_none_or(|s| s == "inherit"),
            shape: match r["orientation"].as_str() {
                Some("portrait") => Shape::Portrait,
                Some("landscape") => Shape::Landscape,
                Some("square") => Shape::Square,
                _ => Shape::Any,
            },
            favourites: flag(&r["favouritesOnly"]),
            seconds: number(&r["interval"], 0.) as u32,
            remember: flag(&r["rememberCrop"]),
        },
        video: Playback {
            time: number(&p["time"], 0.),
            muted: p["muted"].as_bool().unwrap_or(true),
            speed: number(&p["rate"], 1.),
            paused: flag(&p["paused"]),
            start: number(&p["start"], 0.),
            end: number(&p["end"], 0.),
        },
        ..Default::default()
    };
    for frame in v["frames"].as_array().into_iter().flatten() {
        t.frames.push_front((
            frame["key"].as_str().ok_or_else(invalid)?.into(),
            crop(&frame["crop"]),
        ));
    }
    for child in v["mergeOrigin"].as_array().into_iter().flatten() {
        t.children.push(tile(
            &child["tile"],
            serde_json::from_value(child["rect"].clone())?,
        )?);
    }
    Ok(t)
}
fn convert(entry: &Value, folder: Option<&Path>) -> io::Result<Preset> {
    let v = &entry["snapshot"];
    if v["version"] != 1 {
        return Err(invalid());
    }
    let g = &v["grid"];
    let s = &v["settings"];
    let o = &v["options"];
    let kind = match v["kind"].as_str() {
        Some("template") => Save::Template,
        Some("exact") => Save::Exact,
        _ => Save::Layout,
    };
    let mut w = Wall {
        folders: paths(&v["sources"]),
        loose: paths(&v["loose"]),
        ignored: paths(&v["ignored"]).into_iter().collect(),
        paused: flag(&v["paused"]),
        manual: !flag(&v["automatic"]),
        settings: Settings {
            layout: match s["gridMode"].as_str() {
                Some("masonry") => Mode::Masonry,
                Some("smart-masonry") => Mode::Smart,
                _ => Mode::Uniform,
            },
            play: match o["mode"].as_str() {
                Some("static") => Play::Static,
                Some("dynamic") => Play::Dynamic,
                _ => Play::Slideshow,
            },
            gap: number(&s["gap"], 2.),
            seconds: number(&s["imageTime"], 10.),
            filter: filter(&s["mediaFilter"]),
            fit: s["fitMode"] == "fit",
            redraw: flag(&s["redrawOnRefresh"]),
            video_loop: s["videoBehavior"] == "loop",
            limit: number(&o["videoLimit"], 48.) as usize,
            target: o["videoTarget"].as_u64().map(|n| n as usize),
            recursive: flag(&o["recursive"]),
            random_start: flag(&o["randomStart"]),
            favourites: flag(&o["favouritesOnly"]),
            audio_focus: o["audioFocus"] != false,
            hover: o["hoverHold"] != false,
            watch: o["watch"] != false,
            match_shape: o["match"] != false,
            ..Default::default()
        },
        ..Default::default()
    };
    if w.folders.is_empty()
        && let Some(p) = folder
    {
        w.folders.push(p.to_owned())
    }
    let edge = |key: &str, n: &str, i: u64| -> io::Result<f32> {
        let count = g[n]
            .as_u64()
            .filter(|n| (1..=48).contains(n))
            .ok_or_else(invalid)?;
        if i > count {
            return Err(invalid());
        }
        if g[key].is_array() {
            Ok(g[key][i as usize].as_f64().ok_or_else(invalid)? as f32)
        } else {
            Ok(i as f32 / count as f32)
        }
    };
    for (i, r) in v["geometry"]
        .as_array()
        .ok_or_else(invalid)?
        .iter()
        .enumerate()
    {
        let coord = |key: &str| {
            r[key]
                .as_u64()
                .filter(|n| (1..=48).contains(n))
                .ok_or_else(invalid)
        };
        let (x, y) = (coord("x")? - 1, coord("y")? - 1);
        let rect = Area {
            left: edge("xLines", "columns", x)?,
            right: edge("xLines", "columns", x + coord("w")?)?,
            top: edge("yLines", "rows", y)?,
            bottom: edge("yLines", "rows", y + coord("h")?)?,
        };
        w.tiles.push(tile(&v["tiles"][i], rect)?)
    }
    for pin in v["pins"].as_array().into_iter().flatten() {
        let i = pin["index"].as_u64().ok_or_else(invalid)? as usize;
        let t = w.tiles.get_mut(i).ok_or_else(invalid)?;
        t.file = Some(pin["mediaKey"].as_str().ok_or_else(invalid)?.into());
        t.locked = true;
    }
    store::validate(&w)?;
    let id = u128::from_str_radix(
        &entry["id"].as_str().ok_or_else(invalid)?.replace('-', ""),
        16,
    )
    .map_err(|_| invalid())?;
    Ok(Preset {
        dates: store::Dates::from_electron(
            entry["createdAt"].as_str().unwrap_or_default(),
            entry["updatedAt"].as_str().unwrap_or_default(),
        ),
        id,
        name: entry["title"].as_str().unwrap_or_default().into(),
        kind,
        wall: w,
    })
}
// Electron stores per-folder lists under the hash of the first folder.
// Older saves have no "sources" field. Only infer the folder when its hash
// matches the file, including for pins in a subfolder.
fn root_dir(root: &Path) -> Option<PathBuf> {
    if dirs::data_local_dir()?.join("Multi-Display-Rust") != root {
        return None;
    }
    let parent = dirs::config_dir()?;
    ["Multi-Display", "multi-display"]
        .into_iter()
        .map(|name| parent.join(name))
        .find(|dir| dir.is_dir())
}

type Locations = std::collections::BTreeMap<PathBuf, PathBuf>;
fn locations(root: &Path) -> io::Result<Locations> {
    match store::read(&root.join("electron-folders.json")) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Locations::new()),
        other => other,
    }
}

fn relocate(w: &mut Wall, from: &Path, to: &Path) {
    fn rebase(p: &mut PathBuf, from: &Path, to: &Path) {
        if p == from {
            *p = to.to_owned();
        } else if let Ok(rel) = p.strip_prefix(from) {
            *p = to.join(rel);
        }
    }
    fn update(t: &mut Tile, from: &Path, to: &Path) {
        for path in t.file.iter_mut().chain(&mut t.rules.source) {
            rebase(path, from, to);
        }
        for (path, _) in &mut t.frames {
            rebase(path, from, to);
        }
        for child in &mut t.children {
            update(child, from, to);
        }
    }
    for path in w.folders.iter_mut().chain(&mut w.loose) {
        rebase(path, from, to);
    }
    w.ignored = std::mem::take(&mut w.ignored)
        .into_iter()
        .map(|mut p| {
            rebase(&mut p, from, to);
            p
        })
        .collect();
    for t in &mut w.tiles {
        update(t, from, to);
    }
}

fn read_file(path: &Path) -> io::Result<Vec<Value>> {
    let mut data: Value = store::read(path)?;
    if data["version"] != 1 {
        return Err(invalid());
    }
    let entries = data["presets"].as_array_mut().ok_or_else(invalid)?;
    if entries.len() > 200 {
        return Err(invalid());
    }
    Ok(std::mem::take(entries))
}

pub fn list(root: &Path, folder: Option<&Path>, file: &Path) -> io::Result<Vec<Preset>> {
    let Some(dir) = root_dir(root) else {
        return Ok(vec![]);
    };
    let moved = locations(root)?;
    let old = folder.and_then(|folder| {
        moved
            .iter()
            .find(|(_, to)| **to == folder)
            .map(|(from, _)| from.as_path())
    });
    let mut path = match folder {
        Some(_) => dir
            .join("presets")
            .join(file.file_name().ok_or_else(invalid)?),
        None => dir.join("templates.json"),
    };
    let original = if !path.is_file()
        && let Some(from) = old
    {
        let name = store::Store(root.to_owned()).path(Some(from));
        path.set_file_name(name.file_name().ok_or_else(invalid)?);
        Some(from)
    } else {
        None
    };
    if !path.is_file() {
        return Ok(vec![]);
    }
    read_file(&path)?
        .into_iter()
        .map(|entry| {
            let mut p = convert(&entry, original.or(folder))?;
            if let (Some(from), Some(to)) = (original, folder) {
                relocate(&mut p.wall, from, to);
                store::validate(&p.wall)?;
            }
            Ok(p)
        })
        .collect()
}

#[derive(Default)]
pub struct Catalog {
    pub items: Vec<Preset>,
    pub skipped: usize,
}

pub fn catalog(store: &store::Store) -> io::Result<Catalog> {
    let Some(dir) = root_dir(&store.0) else {
        return Ok(Catalog::default());
    };
    collect(store, &dir)
}

fn collect(store: &store::Store, dir: &Path) -> io::Result<Catalog> {
    let mut out = Catalog::default();
    let moved = locations(&store.0)?;
    let mut files = vec![
        dir.join("templates.json"),
        store.0.join("electron-session.json"),
    ];
    let presets = dir.join("presets");
    if presets.is_dir() {
        for file in std::fs::read_dir(presets)? {
            let file = file?;
            let path = file.path();
            if file.file_type()?.is_file()
                && path.extension().is_some_and(|s| s == "json")
                && path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            {
                files.push(path);
            }
        }
    }
    for path in files.into_iter().filter(|p| p.is_file()) {
        let Ok(entries) = read_file(&path) else {
            out.skipped += 1;
            continue;
        };
        let mut folder = None;
        for entry in &entries {
            let snapshot = &entry["snapshot"];
            let candidates = snapshot["sources"].as_array().into_iter().flatten().chain(
                snapshot["pins"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|p| &p["mediaKey"]),
            );
            folder = candidates
                .filter_map(Value::as_str)
                .map(Path::new)
                .flat_map(Path::ancestors)
                .find(|p| p.is_absolute() && store.path(Some(p)).file_name() == path.file_name());
            if folder.is_some() {
                break;
            }
        }
        for entry in &entries {
            match convert(entry, folder) {
                Ok(mut p) => {
                    if let Some(from) = p.wall.folders.first().cloned()
                        && let Some(to) = moved.get(&from)
                        && to.is_absolute()
                    {
                        relocate(&mut p.wall, &from, to);
                    }
                    out.items.push(p);
                }
                Err(_) => out.skipped += 1,
            }
        }
    }
    out.items
        .sort_by_key(|p| std::cmp::Reverse(p.dates.saved()));
    Ok(out)
}
#[test]
fn catalog_matches_old_pins_by_folder_and_relocates_media() {
    let tmp = tempfile::tempdir().unwrap();
    let store = store::Store(tmp.path().join("rust"));
    let old = tmp.path().join("original");
    let new = tmp.path().join("moved");
    let dir = tmp.path().join("electron");
    let path = dir
        .join("presets")
        .join(store.path(Some(&old)).file_name().unwrap());
    let file = old.join("sub").join("portrait.jpg");
    let entry = serde_json::json!({
        "id":"abcdef81-12ac-4f02-a508-6fa0033902bb",
        "title":"","createdAt":"2026-11-04T22:13:55.799Z","updatedAt":"2026-11-04T22:13:55.799Z",
        "snapshot":{"version":1,"kind":"layout","settings":{"fitMode":"fit","gridMode":"smart-masonry"},
        "grid":{"columns":2,"rows":1},"geometry":[{"x":1,"y":1,"w":1,"h":1},{"x":2,"y":1,"w":1,"h":1}],
        "pins":[{"index":0,"mediaKey":file}],"ignored":[old.join("skip.jpg")]}
    });
    let mut second = entry.clone();
    second["id"] = "aaaaaaaa-12ac-4f02-a508-6fa0033902bb".into();
    second["title"] = "Evening".into();
    second["snapshot"]["sources"] = serde_json::json!([old]);
    second["snapshot"]["tiles"] = serde_json::json!([{"crop":{"fit":"crop","x":32.5,"y":22,"zoom":1.2},"source":old,"frames":[{"key":file,"crop":{"fit":"fit"}}]}]);
    second["updatedAt"] = "2026-12-10T12:34:56.000Z".into();
    store::write(
        &path,
        &serde_json::json!({"version":1,"presets":[entry,second,{"id":"bad"}]}),
    )
    .unwrap();
    let before = std::fs::read(&path).unwrap();
    store::write(
        &store.0.join("electron-folders.json"),
        &Locations::from([(old.clone(), new.clone())]),
    )
    .unwrap();
    let all = collect(&store, &dir).unwrap();
    assert_eq!((all.items.len(), all.skipped), (2, 1));
    let recent = &all.items[0];
    assert_eq!(recent.name, "Evening");
    assert!(recent.dates.saved() > all.items[1].dates.saved());
    let moved = new.join("sub").join("portrait.jpg");
    for p in &all.items {
        assert_eq!(p.wall.folders.as_slice(), std::slice::from_ref(&new));
        assert_eq!(p.wall.tiles[0].file.as_ref(), Some(&moved));
        assert!(p.wall.tiles[0].locked && p.wall.tiles[1].file.is_none());
        assert!(p.wall.ignored.contains(&new.join("skip.jpg")));
        assert!(p.wall.settings.fit && p.wall.manual);
    }
    let tile = &recent.wall.tiles[0];
    assert_eq!(tile.rules.source.as_ref(), Some(&new));
    assert_eq!(tile.frames[0].0, moved);
    assert_eq!(tile.crop.fit, Some(false));
    assert_eq!(all.items[1].wall.tiles[0].crop.fit, None);
    // Compare the same 2:1 source at a 1:1 tile against Electron's
    // object-fit, object-position and transform-origin calculation.
    let [x, y, w, h] = tile.crop.bounds(100., 100., 2., true);
    for (got, expected) in [x, y, w, h].into_iter().zip([-45.5, -4.4, 240., 120.]) {
        assert!((got - expected).abs() < 0.001);
    }
    assert_eq!(
        all.items[1].wall.tiles[0].crop.bounds(100., 100., 2., true),
        [0., 25., 100., 50.]
    );
    assert_eq!(std::fs::read(path).unwrap(), before);
}
#[test]
fn import_custom_grid_and_missing_pin() {
    let file = std::env::temp_dir().join("not-present.png");
    let entry = serde_json::json!({"id":"4da5f84b-12ac-4f02-a508-6fa0033902bb","title":"Test","snapshot":{
     "version":1,"grid":{"columns":2,"rows":1,"xLines":[0,0.3,1],"yLines":[0,1]},"geometry":[{"x":1,"y":1,"w":1,"h":1},{"x":2,"y":1,"w":1,"h":1}],
     "pins":[{"index":1,"mediaKey":file}],"tiles":[{},{"crop":{"x":35,"zoom":2}}]
    }});
    let converted = convert(&entry, Some(&std::env::temp_dir())).unwrap();
    let tile = &converted.wall.tiles[1];
    assert_eq!(tile.area.left, 0.3);
    assert!(tile.locked);
    assert_eq!(tile.file, Some(file));
    assert_eq!(tile.crop.x, 0.35);
}
