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
        id,
        name: entry["title"].as_str().unwrap_or_default().into(),
        kind,
        wall: w,
    })
}
pub fn list(root: &Path, folder: Option<&Path>, file: &Path) -> io::Result<Vec<Preset>> {
    if dirs::data_local_dir().is_none_or(|dir| dir.join("Multi-Display-Rust") != root) {
        return Ok(vec![]);
    }
    let Some(parent) = dirs::config_dir() else {
        return Ok(vec![]);
    };
    for name in ["Multi-Display", "multi-display"] {
        let dir = parent.join(name);
        let path = if folder.is_some() {
            dir.join("presets").join(file.file_name().unwrap())
        } else {
            dir.join("templates.json")
        };
        if !path.is_file() {
            continue;
        }
        let data: Value = store::read(&path)?;
        if data["version"] != 1 {
            return Err(invalid());
        }
        return data["presets"]
            .as_array()
            .ok_or_else(invalid)?
            .iter()
            .map(|e| convert(e, folder))
            .collect();
    }
    Ok(vec![])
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
