use crate::wall::*;
use crossbeam_channel::{Receiver, bounded};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
};

pub fn read<T: DeserializeOwned>(path: &Path) -> io::Result<T> {
    let f = fs::File::open(path)?;
    if f.metadata()?.len() > 64 * 1024 * 1024 {
        return Err(io::Error::other("File exceeds 64 MiB"));
    }
    Ok(serde_json::from_reader(io::BufReader::new(f))?)
}
pub fn write(path: &Path, value: &impl Serialize) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("No data directory"))?;
    fs::create_dir_all(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    let bytes = serde_json::to_vec(value)?;
    if bytes.len() > 64 * 1024 * 1024 {
        return Err(io::Error::other("File exceeds 64 MiB"));
    }
    use std::io::Write;
    tmp.write_all(&bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}
#[derive(Serialize, Deserialize, Default, Clone, Copy, PartialEq, Debug)]
pub struct Dates {
    pub created: Option<i64>,
    pub updated: Option<i64>,
}

impl Dates {
    pub fn from_electron(created: &str, updated: &str) -> Self {
        let parse = |s: &str| {
            chrono::DateTime::parse_from_rfc3339(s)
                .ok()
                .map(|t| t.timestamp_millis())
        };
        Self {
            created: parse(created),
            updated: parse(updated),
        }
    }

    pub fn saved(&self) -> Option<i64> {
        self.updated.or(self.created)
    }

    pub fn label(&self) -> Option<String> {
        let local =
            chrono::DateTime::from_timestamp_millis(self.saved()?)?.with_timezone(&chrono::Local);
        Some(local.format("%d %b %Y  ·  %H:%M:%S").to_string())
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Preset {
    #[serde(default)]
    pub dates: Dates,
    pub id: u128,
    pub name: String,
    pub kind: Save,
    pub wall: Wall,
}

pub fn validate(w: &Wall) -> io::Result<()> {
    fn valid_tile(t: &Tile) -> bool {
        t.area.valid()
            && t.file.as_ref().is_none_or(|p| p.is_absolute())
            && t.frames.len() <= 50
            && (1.0..=6.).contains(&t.crop.zoom)
            && (0.25..=4.).contains(&t.video.speed)
            && t.video.time >= 0.
            && t.children.len() <= 48
            && t.children.iter().all(valid_tile)
    }
    if w.folders.len() > 16
        || w.settings.folder_weights.len() > w.folders.len()
        || w.settings
            .folder_weights
            .iter()
            .any(|n| !(1..=10).contains(n))
        || !w.folders.iter().chain(&w.loose).all(|p| p.is_absolute())
        || !(1..=48).contains(&w.tiles.len())
        || !w.tiles.iter().all(valid_tile)
        || !(0.0..=24.).contains(&w.settings.gap)
        || !(3.0..=120.).contains(&w.settings.seconds)
    {
        return Err(io::Error::other("Invalid saved layout"));
    }
    Ok(())
}

#[derive(Clone)]
pub struct Store(pub PathBuf);
impl Store {
    pub fn path(&self, folder: Option<&Path>) -> PathBuf {
        let Some(p) = folder else {
            return self.0.join("templates.json");
        };
        let key = p.to_string_lossy();
        let key = if cfg!(windows) {
            key.to_lowercase()
        } else {
            key.into_owned()
        };
        self.0.join(format!("{:x}.json", Sha256::digest(key)))
    }
    pub fn list(&self, folder: Option<&Path>) -> io::Result<Vec<Preset>> {
        let mut entries: Vec<Preset> = match read(&self.path(folder)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return crate::legacy::list(&self.0, folder, &self.path(folder));
            }
            other => other?,
        };
        if entries.len() > 200 {
            return Err(io::Error::other("Too many layouts"));
        }
        for p in &entries {
            validate(&p.wall)?
        }
        // Rust 2.1 wrote converted presets without their original dates.
        // Match by ID, never by file modification time shared by the whole list.
        if entries.iter().any(|p| p.dates.created.is_none())
            && let Ok(old) = crate::legacy::list(&self.0, folder, &self.path(folder))
        {
            for entry in &mut entries {
                if let Some(source) = old.iter().find(|p| p.id == entry.id) {
                    entry.dates.created = entry.dates.created.or(source.dates.created);
                    entry.dates.updated = entry.dates.updated.or(source.dates.updated);
                }
            }
        }
        Ok(entries)
    }
    pub fn change(
        &self,
        folder: Option<&Path>,
        id: Option<u128>,
        new: Option<Preset>,
    ) -> io::Result<()> {
        fs::create_dir_all(&self.0)?;
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.0.join("layouts.lock"))?;
        lock.lock()?;
        let mut entries = self.list(folder)?;
        if let Some(p) = &new {
            validate(&p.wall)?
        }
        let now = chrono::Utc::now().timestamp_millis();
        if let Some(id) = id {
            let i = entries
                .iter()
                .position(|p| p.id == id)
                .ok_or_else(|| io::Error::other("This layout no longer exists"))?;
            if let Some(mut p) = new {
                p.dates = Dates {
                    created: entries[i].dates.created,
                    updated: Some(now),
                };
                entries[i] = p
            } else {
                entries.remove(i);
            }
        } else if let Some(mut p) = new {
            if entries.len() >= 200 {
                return Err(io::Error::other("This folder has 200 layouts"));
            }
            p.dates = Dates {
                created: Some(now),
                updated: Some(now),
            };
            entries.push(p);
        }
        write(&self.path(folder), &entries)
    }
}

pub fn regular(p: &Path) -> bool {
    p.is_absolute()
        && kind(p).is_some()
        && p.symlink_metadata()
            .is_ok_and(|m| m.is_file() && !linked(&m))
}
fn linked(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    m.is_symlink()
}
pub fn scan(mut dirs: Vec<PathBuf>, recursive: bool, loose: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut files: HashSet<_> = loose.into_iter().filter(|p| regular(p)).collect();
    let mut visited = HashSet::new();
    while let Some(dir) = dirs.pop() {
        if !visited.insert(dir.clone())
            || !dir.is_absolute()
            || !dir
                .symlink_metadata()
                .is_ok_and(|m| m.is_dir() && !linked(&m))
        {
            continue;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for e in entries.flatten() {
            let Ok(m) = e.metadata() else { continue };
            if linked(&m) {
                continue;
            }
            if m.is_dir() && recursive {
                dirs.push(e.path())
            } else if m.is_file() && kind(&e.path()).is_some() {
                files.insert(e.path());
            }
        }
    }
    files.into_iter().collect()
}
pub fn scan_async(w: &Wall) -> Receiver<Vec<PathBuf>> {
    let (tx, rx) = bounded(1);
    let args = (w.folders.clone(), w.settings.recursive, w.loose.clone());
    std::thread::spawn(move || {
        let _ = tx.send(scan(args.0, args.1, args.2));
    });
    rx
}
pub fn watch(w: &Wall) -> notify::Result<(RecommendedWatcher, Receiver<()>)> {
    let (tx, rx) = bounded(1);
    let mut watcher = notify::recommended_watcher(move |_: notify::Result<notify::Event>| {
        let _ = tx.try_send(());
    })?;
    for path in &w.folders {
        watcher.watch(
            path,
            if w.settings.recursive {
                RecursiveMode::Recursive
            } else {
                RecursiveMode::NonRecursive
            },
        )?;
    }
    Ok((watcher, rx))
}
