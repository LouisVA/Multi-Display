use crate::{
    animation::Animation,
    store,
    wall::{Kind, Playback, kind},
};
use crossbeam_channel::{Receiver, Sender, bounded, unbounded};
use eframe::egui::{ColorImage, Context, TextureHandle, TextureOptions};
use image::{ImageDecoder, ImageReader, RgbaImage, metadata::Orientation};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant, UNIX_EPOCH},
};

pub const POSTER: u32 = 480;

pub fn tool(name: &str) -> Command {
    // A package must always use its own binaries, regardless of the working
    // directory. Only development builds without a bundle need PATH.
    let bundled = std::env::current_exe().ok().and_then(|exe| {
        let dir = exe.parent()?.join("ffmpeg").join("bin");
        (matches!(name, "ffmpeg" | "ffplay" | "ffprobe") && dir.is_dir())
            .then(|| dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)))
    });
    let mut command = Command::new(bundled.as_deref().unwrap_or_else(|| Path::new(name)));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    command
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped());
    command
}
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Info {
    pub width: u32,
    pub height: u32,
    pub duration: f32,
    // Missing in pre-orientation dimension caches. Reprobe those entries.
    pub(crate) rotation: i16,
    pub(crate) stamp: (u64, u64),
}
impl Info {
    pub fn aspect(self) -> f32 {
        self.width as f32 / self.height as f32
    }
}
pub(crate) fn stamp(p: &Path) -> Option<(u64, u64)> {
    let m = p.symlink_metadata().ok()?;
    Some((
        m.len(),
        m.modified()
            .ok()?
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_nanos() as u64,
    ))
}

fn timed(mut child: Child) -> io::Result<Vec<u8>> {
    let mut out = child.stdout.take().unwrap();
    let reader = thread::spawn(move || {
        let mut b = vec![];
        out.read_to_end(&mut b).map(|_| b)
    });
    let start = Instant::now();
    while child.try_wait()?.is_none() {
        if start.elapsed() > Duration::from_secs(8) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::other("Decoder timed out"));
        }
        thread::sleep(Duration::from_millis(5))
    }
    reader
        .join()
        .map_err(|_| io::Error::other("Decoder stopped"))?
}

fn image_info(p: &Path) -> Option<(u32, u32)> {
    let mut decoder = ImageReader::open(p).ok()?.into_decoder().ok()?;
    let (w, h) = decoder.dimensions();
    Some(match decoder.orientation().ok() {
        Some(
            Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH,
        ) => (h, w),
        _ => (w, h),
    })
}

fn oriented_image(p: &Path) -> Option<image::DynamicImage> {
    let mut decoder = ImageReader::open(p).ok()?.into_decoder().ok()?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut image = image::DynamicImage::from_decoder(decoder).ok()?;
    image.apply_orientation(orientation);
    Some(image)
}

pub(crate) fn probe(p: &Path) -> Option<Info> {
    let stamp = stamp(p)?;
    let (width, height, duration, rotation) = if let Some((w, h)) = image_info(p) {
        (w, h, 0., 0)
    } else {
        let b = timed(
            tool("ffprobe")
                .args([
                    "-v",
                    "error",
                    "-select_streams",
                    "v:0",
                    "-show_entries",
                    "stream=width,height:stream_side_data=rotation:stream_tags=rotate:format=duration",
                    "-of",
                    "json",
                ])
                .arg(p)
                .spawn()
                .ok()?,
        )
        .ok()?;
        let v: serde_json::Value = serde_json::from_slice(&b).ok()?;
        let s = &v["streams"][0];
        let rotation = s["side_data_list"]
            .as_array()
            .and_then(|list| list.iter().find_map(|data| data["rotation"].as_i64()))
            .or_else(|| s["tags"]["rotate"].as_str()?.parse().ok())
            .unwrap_or(0)
            .rem_euclid(360) as i16;
        // FFmpeg autorotates before the scale filter. Size the output surface
        // in displayed coordinates so the filter cannot stretch a portrait.
        let (mut width, mut height) = (s["width"].as_u64()? as u32, s["height"].as_u64()? as u32);
        if matches!(rotation, 90 | 270) {
            std::mem::swap(&mut width, &mut height);
        }
        (
            width,
            height,
            v["format"]["duration"]
                .as_str()
                .and_then(|d| d.parse().ok())
                .unwrap_or(0.),
            rotation,
        )
    };
    (width > 0 && height > 0).then_some(Info {
        width,
        height,
        duration,
        rotation,
        stamp,
    })
}
fn scaled(info: Info, limit: u32) -> (u32, u32) {
    let scale = (limit as f32 / info.width.max(info.height) as f32).min(1.);
    (
        (info.width as f32 * scale).round().max(1.) as u32,
        (info.height as f32 * scale).round().max(1.) as u32,
    )
}
fn decoder(
    p: &Path,
    w: u32,
    h: u32,
    at: f32,
    still: bool,
    repeat: bool,
    limited: bool,
) -> io::Result<Child> {
    let mut c = tool("ffmpeg");
    if repeat {
        c.args(["-stream_loop", "-1"]);
    }
    if limited {
        c.args(["-skip_frame", "noref"]);
    }
    c.args([
        "-nostdin",
        "-loglevel",
        "error",
        "-threads",
        "1",
        "-ss",
        &at.to_string(),
        "-i",
    ])
    .arg(p);
    if still {
        c.args(["-frames:v", "1"]);
    }
    let filter = if limited {
        format!("fps=15,scale={w}:{h}:flags=fast_bilinear")
    } else {
        format!("scale={w}:{h},fps=30")
    };
    c.args([
        "-an",
        "-threads:v",
        "1",
        "-filter_threads",
        "1",
        "-vf",
        &filter,
        "-pix_fmt",
        "rgba",
        "-f",
        "rawvideo",
        "pipe:1",
    ])
    .spawn()
}
fn picture(p: &Path, info: Info, limit: u32) -> Option<RgbaImage> {
    let (w, h) = scaled(info, limit);
    if kind(p) == Some(Kind::Image)
        && let Some(img) = oriented_image(p)
    {
        return Some(if img.width() > limit || img.height() > limit {
            img.thumbnail(w, h).to_rgba8()
        } else {
            img.into_rgba8()
        });
    }
    RgbaImage::from_raw(
        w,
        h,
        timed(decoder(p, w, h, 0., true, false, false).ok()?).ok()?,
    )
}
pub struct Picture {
    pub pixels: Arc<RgbaImage>,
    pub texture: TextureHandle,
    animation: Option<Animation>,
    pub advances: u64,
}
impl Picture {
    pub fn upload(ctx: &Context, pixels: RgbaImage) -> Self {
        let img = ColorImage::from_rgba_unmultiplied(
            [pixels.width() as usize, pixels.height() as usize],
            pixels.as_raw(),
        );
        Self {
            pixels: Arc::new(pixels),
            texture: ctx.load_texture("media", img, TextureOptions::LINEAR),
            animation: None,
            advances: 0,
        }
    }
    pub fn snapshot(&self) -> Self {
        Self {
            pixels: self.pixels.clone(),
            texture: self.texture.clone(),
            animation: None,
            advances: 0,
        }
    }
    fn advance(&mut self, ctx: &Context, elapsed: Duration) {
        let Some(animation) = &mut self.animation else {
            return;
        };
        if let Some(pixels) = animation.advance(elapsed) {
            self.advances += 1;
            let size = [pixels.width() as usize, pixels.height() as usize];
            // Native GIF pixels are opaque or transparent black. Resampling
            // may produce intermediate alpha and still needs premultiplication.
            let img = if animation.resampled {
                ColorImage::from_rgba_unmultiplied(size, pixels.as_raw())
            } else {
                ColorImage::from_rgba_premultiplied(size, pixels.as_raw())
            };
            // A second tile can still be showing this GIF while the first
            // fades. Preserve the old texture only on that first write.
            if Arc::strong_count(&self.pixels) > 1 {
                self.texture = ctx.load_texture("media", img, TextureOptions::LINEAR);
            } else {
                self.texture.set(img, TextureOptions::LINEAR);
            }
            self.pixels = Arc::new(pixels);
        }
        let delay = animation.wake_after();
        if delay == Duration::MAX {
            self.animation = None;
        } else {
            ctx.request_repaint_after(delay);
        }
    }
    fn replace(&mut self, pixels: RgbaImage) {
        let size = [pixels.width() as usize, pixels.height() as usize];
        self.texture.set(
            ColorImage::from_rgba_unmultiplied(size, pixels.as_raw()),
            TextureOptions::LINEAR,
        );
        self.pixels = Arc::new(pixels);
    }
}

type Request = (PathBuf, u32, Option<Info>);
type Reply = (
    PathBuf,
    u32,
    Option<Info>,
    Option<(RgbaImage, Option<Animation>)>,
);
pub struct Library {
    tx: Sender<Request>,
    rx: Receiver<Reply>,
    pub(crate) pending: HashSet<(PathBuf, u32)>,
    pub failed: HashSet<PathBuf>,
    failed_thumbnails: HashSet<PathBuf>,
    pub info: HashMap<PathBuf, Info>,
    pub pictures: HashMap<(PathBuf, u32), Picture>,
    pub peak: Arc<AtomicUsize>,
}
impl Library {
    pub fn new(cache: &Path) -> Self {
        let (tx, jobs) = unbounded::<Request>();
        let (reply, rx) = bounded(8);
        let peak = Arc::new(AtomicUsize::new(0));
        let active = Arc::new(AtomicUsize::new(0));
        for _ in 0..4 {
            let (jobs, reply, peak, active) =
                (jobs.clone(), reply.clone(), peak.clone(), active.clone());
            thread::spawn(move || {
                while let Ok((p, limit, cached)) = jobs.recv() {
                    let count = active.fetch_add(1, Ordering::Relaxed) + 1;
                    peak.fetch_max(count, Ordering::Relaxed);
                    let info = cached
                        .filter(|m| Some(m.stamp) == stamp(&p))
                        .or_else(|| probe(&p));
                    let image = info.filter(|_| limit > 0).and_then(|m| {
                        // Gallery thumbnails stay still. The wall shares one
                        // stream per visible GIF, including duplicate tiles.
                        if limit != 192
                            && p.extension()
                                .is_some_and(|ext| ext.eq_ignore_ascii_case("gif"))
                        {
                            Animation::open(&p, limit).map(|(img, stream)| (img, Some(stream)))
                        } else {
                            picture(&p, m, limit).map(|img| (img, None))
                        }
                    });
                    active.fetch_sub(1, Ordering::Relaxed);
                    if reply.send((p, limit, info, image)).is_err() {
                        break;
                    }
                }
            });
        }
        let info: HashMap<PathBuf, Info> = store::read(cache).unwrap_or_default();
        Self {
            tx,
            rx,
            pending: HashSet::new(),
            failed: HashSet::new(),
            failed_thumbnails: HashSet::new(),
            pictures: HashMap::new(),
            info,
            peak,
        }
    }
    pub fn invalidate(&mut self) {
        self.info.retain(|p, m| stamp(p) == Some(m.stamp));
        self.pictures.retain(|(p, _), _| self.info.contains_key(p));
        self.failed.clear();
        self.failed_thumbnails.clear();
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let entries: HashMap<_, _> = self
            .info
            .iter()
            .filter(|(p, _)| p.as_os_str().len() <= 1024)
            .take(2000)
            .collect();
        store::write(path, &entries)
    }
    pub fn request(&mut self, p: &Path, limit: u32) {
        let key = (p.to_owned(), limit);
        if self.failed.contains(p)
            || (limit == 192 && self.failed_thumbnails.contains(p))
            || self.pictures.contains_key(&key)
            || (limit == 0 && self.info.contains_key(p))
            || !self.pending.insert(key)
        {
            return;
        }
        let _ = self
            .tx
            .send((p.to_owned(), limit, self.info.get(p).copied()));
    }
    pub fn probe_more(&mut self, paths: &[PathBuf]) {
        let mut available = 8usize.saturating_sub(self.pending.len());
        for p in paths {
            if available == 0 {
                break;
            }
            if !self.failed.contains(p) && !self.info.contains_key(p) {
                self.request(p, 0);
                available -= 1;
            }
        }
    }
    pub fn poll(
        &mut self,
        ctx: &Context,
        dt: f32,
        paused: bool,
        only: Option<&Path>,
        upcoming: Option<&Path>,
    ) -> bool {
        if !paused {
            for ((path, _), picture) in &mut self.pictures {
                if only.is_none_or(|p| p == path) && upcoming != Some(path.as_path()) {
                    picture.advance(ctx, Duration::from_secs_f32(dt));
                }
            }
        }
        let mut changed = false;
        while let Ok((p, limit, m, img)) = self.rx.try_recv() {
            self.pending.remove(&(p.clone(), limit));
            if let Some(info) = m {
                self.info.insert(p.clone(), info);
            }
            if let Some((img, animation)) = img {
                let mut picture = Picture::upload(ctx, img);
                // New pictures missed the advance pass above. Schedule the
                // first GIF deadline before the idle grid goes to sleep.
                if !paused
                    && upcoming != Some(p.as_path())
                    && only.is_none_or(|path| path == p)
                    && let Some(stream) = &animation
                {
                    ctx.request_repaint_after(stream.wake_after());
                }
                picture.animation = animation;
                self.pictures.insert((p, limit), picture);
            } else if limit == 192 {
                // A missing gallery or history thumbnail must not stop playback.
                self.failed_thumbnails.insert(p);
            } else if limit != POSTER && (m.is_none() || limit > 0) {
                self.failed.insert(p);
            }
            changed = true;
        }
        changed
    }
}

struct Process(Child);

#[test]
fn exif_rotation_is_applied_before_measuring_and_scaling() {
    use image::ImageEncoder;
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("turn.jpg");
    let img = image::RgbImage::from_fn(160, 80, |x, _| {
        if x < 80 {
            image::Rgb([250, 0, 0])
        } else {
            image::Rgb([0, 0, 250])
        }
    });
    let mut enc = image::codecs::jpeg::JpegEncoder::new(std::fs::File::create(&path).unwrap());
    let exif = vec![
        73, 73, 42, 0, 8, 0, 0, 0, 1, 0, 18, 1, 3, 0, 1, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0,
    ];
    enc.set_exif_metadata(exif).unwrap();
    enc.encode_image(&img).unwrap();
    drop(enc);
    let info = probe(&path).unwrap();
    assert_eq!((info.width, info.height), (80, 160));
    let pic = picture(&path, info, 100).unwrap();
    assert_eq!(pic.dimensions(), (50, 100));
    assert!(pic[(25, 5)][2] > 200 && pic[(25, 95)][0] > 200);
}

#[cfg(all(test, windows))]
#[test]
fn rotated_video_and_poster_have_same_orientation() {
    let Some(dir) = std::env::var_os("MULTI_DISPLAY_TEST_ORIENTATION") else {
        return;
    };
    for angle in [90, 180, 270] {
        let p = PathBuf::from(&dir).join(format!("rotate{angle}.mp4"));
        let info = probe(&p).unwrap();
        let dims = if angle == 180 { (320, 180) } else { (180, 320) };
        assert_eq!((info.width, info.height), dims);
        let poster = picture(&p, info, POSTER).unwrap();
        let ctx = Context::default();
        let mut player = Player::software(&p, info, 320, 0., false).unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        while player.frames() == 0 {
            assert!(Instant::now() < deadline);
            player
                .update(&ctx, &mut Playback::default(), false, 0.02)
                .unwrap();
            thread::sleep(Duration::from_millis(10));
        }
        let frame = player.view().unwrap().pixels();
        for pic in [&poster, frame.as_ref()] {
            assert_eq!(pic.dimensions(), dims);
            let (w, h) = dims;
            for (x, y) in [(5, 5), (w - 5, 5), (5, h - 5), (w - 5, h - 5)] {
                let red = match angle {
                    90 => y > h / 2,
                    180 => x > w / 2,
                    _ => y < h / 2,
                };
                assert!(pic[(x, y)][if red { 0 } else { 2 }] > 200);
            }
        }
    }
}

#[cfg(all(test, windows))]
#[test]
#[ignore = "Requires bundled FFmpeg and MULTI_DISPLAY_TEST_MP4"]
fn limited_video_advances_at_half_cadence_and_pauses() {
    let path = PathBuf::from(std::env::var_os("MULTI_DISPLAY_TEST_MP4").unwrap());
    let mut player = Player::software(&path, probe(&path).unwrap(), 320, 1., true).unwrap();
    assert!(player.limited());
    assert_eq!(player.dimensions(), (320, 180));
    let mut playback = Playback {
        time: 1.,
        muted: true,
        ..Default::default()
    };
    let ctx = Context::default();
    let deadline = Instant::now() + Duration::from_secs(8);
    while player.frames() < 4 {
        assert!(Instant::now() < deadline);
        player.update(&ctx, &mut playback, false, 1. / 60.).unwrap();
        thread::sleep(Duration::from_millis(16));
    }
    assert!((player.position - 1.2).abs() < 0.001);
    let current = playback.time;
    for _ in 0..5 {
        player.update(&ctx, &mut playback, true, 0.1).unwrap();
    }
    assert_eq!(playback.time, current);
    assert!(player.view().is_some());
}

#[cfg(all(test, windows))]
#[test]
#[ignore = "Requires bundled FFmpeg and MULTI_DISPLAY_TEST_MP4"]
fn interrupted_reader_keeps_frame_and_limits_restarts() {
    let source = PathBuf::from(std::env::var_os("MULTI_DISPLAY_TEST_MP4").unwrap());
    let info = probe(&source).unwrap();
    let mut player = Player::software(&source, info, 320, 2., true).unwrap();
    let mut playback = Playback {
        time: 2.,
        muted: true,
        ..Default::default()
    };
    let ctx = Context::default();
    let deadline = Instant::now() + Duration::from_secs(12);
    for attempt in 0..=2 {
        let frames = player.frames();
        while player.frames() == frames {
            player.update(&ctx, &mut playback, false, 0.05).unwrap();
            thread::sleep(Duration::from_millis(5));
            assert!(Instant::now() < deadline);
        }
        let Backend::Software(reader) = &mut player.backend else {
            panic!()
        };
        reader._video.0.kill().unwrap();
        while player.update(&ctx, &mut playback, false, 0.05).is_ok() {
            thread::sleep(Duration::from_millis(5));
            assert!(Instant::now() < deadline);
        }
        let frame = player.view().unwrap().id();
        let result = player.recover(info, 320, playback.time);
        if attempt == 2 {
            assert!(result.is_err());
        } else {
            result.unwrap();
            assert_eq!(player.position, playback.time);
            assert_eq!(player.view().unwrap().id(), frame);
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
pub enum Still {
    Image(Picture),
    #[cfg(windows)]
    Video(crate::gpu::Surface),
}
impl Still {
    pub fn view(&self) -> View<'_> {
        match self {
            Self::Image(pic) => View::Image(pic),
            #[cfg(windows)]
            Self::Video(surface) => View::Video(surface),
        }
    }
}
pub enum View<'a> {
    Image(&'a Picture),
    #[cfg(windows)]
    Video(&'a crate::gpu::Surface),
}
impl<'a> View<'a> {
    pub fn id(&self) -> eframe::egui::TextureId {
        match self {
            Self::Image(pic) => pic.texture.id(),
            #[cfg(windows)]
            Self::Video(surface) => surface.id(),
        }
    }
    pub fn aspect(&self) -> f32 {
        let (w, h) = match self {
            Self::Image(pic) => pic.pixels.dimensions(),
            #[cfg(windows)]
            Self::Video(surface) => surface.size,
        };
        w as f32 / h as f32
    }
    pub fn pixels(&self) -> std::borrow::Cow<'a, RgbaImage> {
        match self {
            Self::Image(pic) => std::borrow::Cow::Borrowed(&pic.pixels),
            #[cfg(windows)]
            Self::Video(surface) => std::borrow::Cow::Owned(surface.read()),
        }
    }
}

struct Software {
    limited: bool,
    copy: Option<PathBuf>,
    started: bool,
    last_frame: Instant,
    retries: u8,
    last_retry: Option<Instant>,
    repeat: bool,
    _video: Process,
    rx: Receiver<RgbaImage>,
    audio: Option<Process>,
    rate: f32,
    frame: Option<Picture>,
}
impl Software {
    fn reader(
        path: &Path,
        (w, h): (u32, u32),
        at: f32,
        repeat: bool,
        limited: bool,
    ) -> io::Result<(Process, Receiver<RgbaImage>)> {
        let mut process = Process(decoder(path, w, h, at, false, repeat, limited)?);
        let mut stream = process.0.stdout.take().unwrap();
        let (tx, rx) = bounded(2);
        thread::Builder::new()
            .name("video reader".into())
            .spawn(move || {
                loop {
                    let mut frame = RgbaImage::new(w, h);
                    if stream.read_exact(frame.as_mut()).is_err() || tx.send(frame).is_err() {
                        break;
                    }
                }
            })?;
        Ok((process, rx))
    }

    fn restart(&mut self, path: &Path, size: (u32, u32), at: f32, repeat: bool) -> io::Result<()> {
        let (process, rx) = Self::reader(path, size, at, repeat, self.limited)?;
        self._video = process;
        self.rx = rx;
        self.last_frame = Instant::now();
        self.started = false;
        self.audio = None;
        self.repeat = repeat;
        Ok(())
    }
}
enum Backend {
    Software(Software),
    #[cfg(windows)]
    Windows(crate::gpu::Video),
}
pub struct Player {
    pub path: PathBuf,
    backend: Backend,
    software_frames: u64,
    size: (u32, u32),
    resizing: Option<((u32, u32), Instant)>,
    pub suspended: bool,
    pub position: f32,
    pub ended: bool,
    pub loops: u64,
}
impl Player {
    pub fn into_still(self) -> Option<Still> {
        match self.backend {
            Backend::Software(s) => s.frame.map(Still::Image),
            #[cfg(windows)]
            Backend::Windows(video) => video.into_surface().map(Still::Video),
        }
    }
    pub fn recover(&mut self, info: Info, limit: u32, at: f32) -> io::Result<()> {
        match &mut self.backend {
            Backend::Software(s) => {
                if s.last_retry
                    .is_none_or(|t| t.elapsed() >= Duration::from_secs(30))
                {
                    s.retries = 0;
                }
                if s.retries >= 2 {
                    return Err(io::Error::other("Video failed after two restarts"));
                }
                s.restart(&self.path, self.size, at, info.duration > 0.)?;
                s.copy = None;
                s.retries += 1;
                s.last_retry = Some(Instant::now());
                self.position = at;
                self.ended = false;
            }
            #[cfg(windows)]
            Backend::Windows(_) => *self = Self::open(&self.path, info, limit, at)?,
        }
        Ok(())
    }
    pub fn using_copy(&self) -> bool {
        matches!(&self.backend, Backend::Software(s) if s.copy.is_some())
    }

    // Keep the last displayed texture and playback clock until the replacement
    // reader produces a frame. Audio always reads the original file.
    pub fn switch_source(&mut self, copy: Option<&Path>, info: Info) -> io::Result<()> {
        if let Backend::Software(s) = &mut self.backend
            && s.copy.as_deref() != copy
        {
            s.restart(
                copy.unwrap_or(&self.path),
                self.size,
                self.position,
                info.duration > 0.,
            )?;
            s.copy = copy.map(Path::to_owned);
        }
        Ok(())
    }
    pub fn limited(&self) -> bool {
        matches!(&self.backend, Backend::Software(s) if s.limited)
    }
    #[cfg(windows)]
    pub fn gpu(&mut self) -> Option<&mut crate::gpu::Video> {
        match &mut self.backend {
            Backend::Windows(v) => Some(v),
            _ => None,
        }
    }
    pub fn drops(&self) -> Option<u32> {
        match &self.backend {
            #[cfg(windows)]
            Backend::Windows(v) => v.dropped(),
            _ => None,
        }
    }
    #[cfg(windows)]
    pub fn children(&self) -> Vec<u32> {
        match &self.backend {
            Backend::Windows(_) => vec![],
            Backend::Software(s) => std::iter::once(s._video.0.id())
                .chain(s.audio.as_ref().map(|p| p.0.id()))
                .collect(),
        }
    }
    pub fn suspend(&mut self, hidden: bool) -> bool {
        if self.suspended == hidden {
            return true;
        }
        self.suspended = hidden;
        match &mut self.backend {
            #[cfg(windows)]
            Backend::Windows(v) if hidden => return v.suspend().is_ok(),
            #[cfg(windows)]
            Backend::Windows(v) => v.resume(),
            Backend::Software(s) => {
                s.audio = None;
                s.last_frame = Instant::now();
            } // The bounded pipe stops decoding when we stop reading.
        }
        true
    }
    pub fn resize(
        &mut self,
        info: Info,
        limit: u32,
        _frame: Option<&mut eframe::Frame>,
    ) -> io::Result<()> {
        let size = scaled(info, limit);
        if size == self.size {
            self.resizing = None;
            return Ok(());
        }
        if !matches!(self.resizing, Some((target,_)) if target==size) {
            self.resizing = Some((size, Instant::now()));
            return Ok(());
        }
        if self
            .resizing
            .is_some_and(|(_, since)| since.elapsed() < Duration::from_millis(180))
        {
            return Ok(());
        }
        match &mut self.backend {
            #[cfg(windows)]
            Backend::Windows(video) => {
                if let Some(frame) = _frame {
                    video.resize(frame, size).map_err(io::Error::other)?;
                }
            }
            Backend::Software(s) => {
                let path = s.copy.clone().unwrap_or_else(|| self.path.clone());
                s.restart(&path, size, self.position, info.duration > 0.)?;
            }
        }
        self.size = size;
        self.resizing = None;
        Ok(())
    }
    pub fn resizing(&self) -> bool {
        self.resizing.is_some()
    }
    pub fn dimensions(&self) -> (u32, u32) {
        self.size
    }
    pub fn frames(&self) -> u64 {
        match &self.backend {
            Backend::Software(_) => self.software_frames,
            #[cfg(windows)]
            Backend::Windows(video) => video.frames,
        }
    }
    pub fn native(&self) -> bool {
        !matches!(self.backend, Backend::Software(_))
    }
    pub fn view(&self) -> Option<View<'_>> {
        match &self.backend {
            Backend::Software(s) => s.frame.as_ref().map(View::Image),
            #[cfg(windows)]
            Backend::Windows(video) => video.surface().map(View::Video),
        }
    }
    #[cfg(windows)]
    pub fn accelerated(
        runtime: &crate::gpu::Runtime,
        frame: &mut eframe::Frame,
        path: &Path,
        info: Info,
        limit: u32,
        at: f32,
    ) -> Option<Self> {
        let video = runtime.open(frame, path, scaled(info, limit), at)?;
        Some(Self {
            path: path.to_owned(),
            backend: Backend::Windows(video),
            size: scaled(info, limit),
            resizing: None,
            suspended: false,
            software_frames: 0,
            position: at,
            ended: false,
            loops: 0,
        })
    }
    pub fn open(path: &Path, info: Info, limit: u32, at: f32) -> io::Result<Self> {
        Self::software(path, info, limit, at, false)
    }
    pub fn software(
        path: &Path,
        info: Info,
        limit: u32,
        at: f32,
        limited: bool,
    ) -> io::Result<Self> {
        let (w, h) = scaled(info, limit);
        let (process, rx) = Software::reader(path, (w, h), at, info.duration > 0., limited)?;
        Ok(Self {
            path: path.to_owned(),
            backend: Backend::Software(Software {
                limited,
                copy: None,
                started: false,
                last_frame: Instant::now(),
                retries: 0,
                last_retry: None,
                repeat: info.duration > 0.,
                _video: process,
                rx,
                frame: None,
                audio: None,
                rate: 1.,
            }),
            size: (w, h),
            resizing: None,
            suspended: false,
            software_frames: 0,
            position: at,
            loops: 0,
            ended: false,
        })
    }
    // Keep the decoder, audio clock and shared texture when moving within
    // a file. The FFmpeg pipe has no seek command, so recreate only that path.
    pub fn seek(players: &mut HashMap<usize, Self>, index: usize, time: f32) {
        if let Some(player) = players.get_mut(&index) {
            match &mut player.backend {
                Backend::Software(_) => {
                    players.remove(&index);
                }
                #[cfg(windows)]
                Backend::Windows(video) => {
                    video.seek(time);
                    player.position = time;
                    player.ended = false;
                }
            }
        }
    }
    pub fn wrap(&mut self, duration: f32) {
        self.position = (self.position - duration).max(0.);
        self.ended = false;
        self.loops += 1;
        match &mut self.backend {
            Backend::Software(s) => s.audio = None,
            #[cfg(windows)]
            Backend::Windows(video) => video.seek(0.),
        }
    }
    pub fn update(
        &mut self,
        ctx: &Context,
        p: &mut Playback,
        paused: bool,
        dt: f32,
    ) -> io::Result<()> {
        let s = match &mut self.backend {
            Backend::Software(s) => s,
            #[cfg(windows)]
            Backend::Windows(video) => {
                let (time, ended) = video.update(p, paused).map_err(io::Error::other)?;
                p.time = time;
                self.position = time;
                self.ended = ended;
                return Ok(());
            }
        };
        let step = if s.limited { 1. / 15. } else { 1. / 30. };
        if paused || p.paused {
            s.last_frame = Instant::now();
        }
        if !s.started || self.position + step <= p.time {
            let mut latest = None;
            loop {
                match s.rx.try_recv() {
                    Ok(img) => {
                        if latest.is_some() || s.started {
                            self.position += step
                        }
                        latest = Some(img);
                        if self.position + step > p.time {
                            break;
                        }
                    }
                    Err(crossbeam_channel::TryRecvError::Disconnected) => {
                        if !s.repeat && s.started {
                            self.ended = true;
                            break;
                        }
                        if latest.is_none() {
                            return Err(io::Error::other("Video reader closed"));
                        }
                        break;
                    }
                    Err(_) => break,
                }
            }
            if let Some(img) = latest {
                s.started = true;
                s.last_frame = Instant::now();
                self.software_frames += 1;
                if let Some(frame) = &mut s.frame {
                    frame.replace(img);
                } else {
                    s.frame = Some(Picture::upload(ctx, img));
                }
            } else if s.last_frame.elapsed() > Duration::from_secs(if s.started { 5 } else { 15 }) {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "Video stopped advancing",
                ));
            }
        }
        if paused || p.muted || p.paused || s.rate != p.speed {
            s.audio = None;
        }
        if !paused && !p.muted && !p.paused && s.audio.is_none() && s.started {
            s.rate = p.speed;
            s.audio = tool("ffplay")
                .args([
                    "-nodisp",
                    "-autoexit",
                    "-ss",
                    &p.time.to_string(),
                    "-af",
                    &format!("atempo={},atempo={}", p.speed.sqrt(), p.speed.sqrt()),
                ])
                .arg(&self.path)
                .spawn()
                .ok()
                .map(Process)
        }
        if !paused && !p.paused && s.started && p.time - self.position < 0.5 {
            p.time += dt * p.speed;
        }
        Ok(())
    }
}
