//! Local, disposable video copies. Only the worker touches the filesystem.
use crate::media::{Info, probe, stamp, tool};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    thread,
    time::Duration,
};

const CACHE_BYTES: u64 = 1024 * 1024 * 1024;
const MAX_COPY: u64 = CACHE_BYTES / 4;

struct Job {
    path: PathBuf,
    info: Info,
    cancel: Arc<AtomicBool>,
    worker: thread::JoinHandle<io::Result<PathBuf>>,
}

pub struct Cache {
    root: PathBuf,
    job: Option<Job>,
    encoder: Arc<AtomicU32>,
    entries: HashMap<PathBuf, (Info, Option<PathBuf>)>,
}

impl Cache {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            job: None,
            encoder: Arc::default(),
            entries: HashMap::new(),
        }
    }

    pub fn encoder(&self) -> Option<u32> {
        let id = self.encoder.load(Ordering::Acquire);
        (id != 0).then_some(id)
    }

    pub fn status(&self) -> String {
        let ready = self
            .entries
            .values()
            .filter(|(_, path)| path.is_some())
            .count();
        let skipped = self.entries.len() - ready;
        let activity = if self.encoder().is_some() {
            " · Creating a copy"
        } else if self.job.is_some() {
            " · Checking cache"
        } else {
            ""
        };
        format!("{ready} ready · {skipped} skipped · 1 GiB limit{activity}")
    }

    pub fn request(&mut self, source: &Path, info: Info) -> Option<PathBuf> {
        if let Some((old, file)) = self.entries.get(source)
            && *old == info
        {
            return file.clone();
        }
        if self.job.is_none() {
            let root = self.root.clone();
            let path = source.to_owned();
            let cancel = Arc::new(AtomicBool::new(false));
            let stop = cancel.clone();
            let encoder = self.encoder.clone();
            let worker = thread::Builder::new()
                .name("proxy".into())
                .spawn(move || generate(&root, &path, info, &stop, &encoder))
                .ok()?;
            self.job = Some(Job {
                path: source.to_owned(),
                info,
                cancel,
                worker,
            });
        }
        None
    }

    pub fn reject(&mut self, source: &Path, info: Info) {
        self.entries.insert(source.to_owned(), (info, None));
    }

    pub fn poll(&mut self, wanted: &HashSet<PathBuf>) {
        self.entries.retain(|p, _| wanted.contains(p));
        if let Some(job) = &self.job {
            if !wanted.contains(&job.path) {
                job.cancel.store(true, Ordering::Release);
            }
            if job.worker.is_finished() {
                let job = self.job.take().unwrap();
                self.encoder.store(0, Ordering::Release);
                let result = job.worker.join().ok().and_then(Result::ok);
                if !job.cancel.load(Ordering::Acquire) {
                    self.entries.insert(job.path, (job.info, result));
                }
            }
        }
    }
}

impl Drop for Cache {
    fn drop(&mut self) {
        if let Some(job) = self.job.take() {
            job.cancel.store(true, Ordering::Release);
            let _ = job.worker.join();
        }
    }
}

fn name(source: &Path, info: Info) -> String {
    let mut hash = Sha256::new();
    hash.update(source.as_os_str().as_encoded_bytes());
    hash.update(info.stamp.0.to_le_bytes());
    hash.update(info.stamp.1.to_le_bytes());
    format!("{:x}.proxy", hash.finalize())
}

// All writers take the same lock. Ignore every file except cache-owned names.
fn make_room(root: &Path, limit: u64) -> io::Result<()> {
    let mut files = vec![];
    let mut total = 0;
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        if !entry.file_type()?.is_file()
            || path.extension().is_none_or(|x| x != "proxy")
            || !path
                .file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            continue;
        }
        let m = entry.metadata()?;
        files.push((m.modified()?, path, m.len()));
        total += m.len();
    }
    files.sort();
    for (_, file, bytes) in files {
        if total <= limit {
            break;
        }
        if fs::remove_file(file).is_ok() {
            total -= bytes;
        }
    }
    if total > limit {
        return Err(io::Error::other("Cache is busy"));
    }
    Ok(())
}

fn generate(
    root: &Path,
    source: &Path,
    info: Info,
    cancel: &AtomicBool,
    encoder: &AtomicU32,
) -> io::Result<PathBuf> {
    fs::create_dir_all(root)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(root.join("writer.lock"))?;
    loop {
        if cancel.load(Ordering::Acquire) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        match fs2::FileExt::try_lock_exclusive(&lock) {
            Ok(()) => break,
            Err(e) if e.raw_os_error() == fs2::lock_contended_error().raw_os_error() => {
                thread::sleep(Duration::from_millis(100))
            }
            Err(e) => return Err(e),
        }
    }
    if stamp(source) != Some(info.stamp) {
        return Err(io::Error::other("Video changed"));
    }
    let output = root.join(name(source, info));
    let valid = |p: &Path| {
        probe(p).is_some_and(|m| {
            m.width.max(m.height) <= 640
                && m.duration > 0.
                && (m.duration - info.duration).abs() < 0.5
        })
    };
    if output.is_file() && valid(&output) {
        return Ok(output);
    }
    if fs2::available_space(root)? < MAX_COPY + 2 * CACHE_BYTES
        || info.duration <= 0.
        || info.duration > 1800.
    {
        return Err(io::Error::other("Video exceeds cache budget"));
    }
    make_room(root, CACHE_BYTES - MAX_COPY)?;
    // The writer lock also covers this path. Remove an interrupted write
    // before reserving space for another encoder.
    let staging = root.join("encoding.part");
    if staging.exists() {
        fs::remove_file(&staging)?;
    }
    let temp = tempfile::Builder::new()
        .prefix("encoding")
        .rand_bytes(0)
        .suffix(".part")
        .tempfile_in(root)?
        .into_temp_path();
    let filter = concat!(
        "fps=15,scale=640:640:force_original_aspect_ratio=decrease:",
        "force_divisible_by=2:flags=fast_bilinear"
    );
    let mut child = tool("ffmpeg")
        .args(["-nostdin", "-v", "error", "-y", "-threads", "1", "-i"])
        .arg(source)
        .args([
            "-map",
            "0:v:0",
            "-an",
            "-sn",
            "-map_metadata",
            "-1",
            "-filter_threads",
            "1",
        ])
        .args([
            "-vf",
            filter,
            "-c:v",
            "libopenh264",
            "-threads:v",
            "1",
            "-pix_fmt",
            "yuv420p",
        ])
        .args([
            "-b:v",
            "900k",
            "-g",
            "30",
            "-fs",
            &MAX_COPY.to_string(),
            "-f",
            "mp4",
        ])
        .arg(&temp)
        .stdout(Stdio::null())
        .spawn()?;
    encoder.store(child.id(), Ordering::Release);
    let started = std::time::Instant::now();
    loop {
        if cancel.load(Ordering::Acquire) || started.elapsed() > Duration::from_secs(1800) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::ErrorKind::Interrupted.into());
        }
        if let Some(exit) = child.try_wait()? {
            encoder.store(0, Ordering::Release);
            if !exit.success() {
                return Err(io::Error::other("Cannot encode copy"));
            }
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    if stamp(source) != Some(info.stamp) || fs::metadata(&temp)?.len() > MAX_COPY || !valid(&temp) {
        return Err(io::Error::other("Invalid video copy"));
    }
    temp.persist(&output)?;
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleanup_preserves_unrelated_files() {
        let dir = tempfile::tempdir().unwrap();
        let owned = dir.path().join(format!("{}.proxy", "a".repeat(64)));
        let other = dir.path().join("family.mp4");
        fs::write(&owned, "copy").unwrap();
        fs::write(&other, "original").unwrap();
        make_room(dir.path(), 0).unwrap();
        assert!(!owned.exists());
        assert_eq!(fs::read(other).unwrap(), b"original");
    }

    #[test]
    #[ignore = "Requires bundled FFmpeg and MULTI_DISPLAY_TEST_MP4"]
    fn generate_reuse_switch_and_cancel() {
        use crate::{media::Player, wall::Playback};
        use std::time::Instant;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("input.mp4");
        fs::copy(std::env::var_os("MULTI_DISPLAY_TEST_MP4").unwrap(), &path).unwrap();
        let info = probe(&path).unwrap();
        let root = dir.path().join("proxies");
        let mut cache = Cache::new(root.clone());
        let wanted = HashSet::from([path.clone()]);
        let until = Instant::now() + Duration::from_secs(30);
        assert!(cache.request(&path, info).is_none());
        while cache.job.is_some() {
            cache.poll(&wanted);
            assert!(Instant::now() < until);
            thread::sleep(Duration::from_millis(10));
        }
        let copy = cache.request(&path, info).expect("proxy output");
        let saved = probe(&copy).unwrap();
        assert_eq!((saved.width, saved.height), (640, 360));
        assert!((saved.duration - info.duration).abs() < 0.5);
        let stop = AtomicBool::new(false);
        let encoder = AtomicU32::default();
        assert_eq!(generate(&root, &path, info, &stop, &encoder).unwrap(), copy);
        assert_eq!(probe(&copy), Some(saved));
        let mut player = Player::software(&path, info, 320, 1., true).unwrap();
        let mut playback = Playback {
            time: 1.,
            muted: true,
            ..Default::default()
        };
        let ctx = eframe::egui::Context::default();
        for source in [None, Some(copy.as_path()), None] {
            let old = player.frames();
            let at = player.position;
            player.switch_source(source, info).unwrap();
            assert_eq!(player.position, at);
            assert_eq!(player.using_copy(), source.is_some());
            assert_eq!(player.path, path);
            assert!(old == 0 || player.view().is_some());
            while player.frames() == old {
                player.update(&ctx, &mut playback, false, 0.05).unwrap();
                thread::sleep(Duration::from_millis(5));
                assert!(Instant::now() < until);
            }
        }
        drop(player);
        assert_eq!(stamp(&path), Some(info.stamp));
        cache.poll(&HashSet::new());
        cache.request(&path, info);
        cache.poll(&HashSet::new());
        drop(cache);
        fs::write(&path, "changed").unwrap();
        assert!(generate(&root, &path, info, &stop, &encoder).is_err());
        let changed = Info {
            stamp: stamp(&path).unwrap(),
            ..info
        };
        assert_ne!(name(&path, info), name(&path, changed));
        stop.store(true, Ordering::Release);
        assert_eq!(
            generate(&root, &path, changed, &stop, &encoder)
                .unwrap_err()
                .kind(),
            io::ErrorKind::Interrupted
        );
    }
}
