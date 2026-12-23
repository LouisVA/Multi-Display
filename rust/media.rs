use crate::{
    animation::Animation,
    store,
    wall::{Kind, Playback, kind},
};
use crossbeam_channel::{Receiver, Sender, bounded, unbounded};
use eframe::egui::{ColorImage, Context, TextureHandle, TextureOptions};
use image::RgbaImage;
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
    stamp: (u64, u64),
}
impl Info {
    pub fn aspect(self) -> f32 {
        self.width as f32 / self.height as f32
    }
}
fn stamp(p: &Path) -> Option<(u64, u64)> {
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

fn probe(p: &Path) -> Option<Info> {
    let stamp = stamp(p)?;
    let (width, height, duration) = if let Ok((w, h)) = image::image_dimensions(p) {
        (w, h, 0.)
    } else {
        let b = timed(
            tool("ffprobe")
                .args([
                    "-v",
                    "error",
                    "-select_streams",
                    "v:0",
                    "-show_entries",
                    "stream=width,height:format=duration",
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
        (
            s["width"].as_u64()? as u32,
            s["height"].as_u64()? as u32,
            v["format"]["duration"]
                .as_str()
                .and_then(|d| d.parse().ok())
                .unwrap_or(0.),
        )
    };
    (width > 0 && height > 0).then_some(Info {
        width,
        height,
        duration,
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
        && let Ok(img) = image::open(p)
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
    pub pixels: RgbaImage,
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
            pixels,
            texture: ctx.load_texture("media", img, TextureOptions::LINEAR),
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
            self.texture.set(img, TextureOptions::LINEAR);
            self.pixels = pixels;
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
        self.pixels = pixels;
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
            pictures: HashMap::new(),
            info,
            peak,
        }
    }
    pub fn invalidate(&mut self) {
        self.info.retain(|p, m| stamp(p) == Some(m.stamp));
        self.pictures.retain(|(p, _), _| self.info.contains_key(p));
        self.failed.clear();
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
    pub fn poll(&mut self, ctx: &Context, dt: f32, paused: bool, only: Option<&Path>) -> bool {
        if !paused {
            for ((path, _), picture) in &mut self.pictures {
                if only.is_none_or(|p| p == path) {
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
                    && only.is_none_or(|path| path == p)
                    && let Some(stream) = &animation
                {
                    ctx.request_repaint_after(stream.wake_after());
                }
                picture.animation = animation;
                self.pictures.insert((p, limit), picture);
            } else if m.is_none() || limit > 0 {
                self.failed.insert(p);
            }
            changed = true;
        }
        changed
    }
}

struct Process(Child);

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

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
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
    _video: Process,
    rx: Receiver<RgbaImage>,
    audio: Option<Process>,
    rate: f32,
    frame: Option<Picture>,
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
                let mut next = Self::software(&self.path, info, limit, self.position, s.limited)?;
                next.software_frames = self.software_frames;
                next.loops = self.loops;
                *self = next;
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
        let mut child = decoder(path, w, h, at, false, info.duration > 0., limited)?;
        let mut stream = child.stdout.take().unwrap();
        let (tx, rx) = bounded(2);
        thread::spawn(move || {
            loop {
                let mut frame = RgbaImage::new(w, h);
                if stream.read_exact(frame.as_mut()).is_err() || tx.send(frame).is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            path: path.to_owned(),
            backend: Backend::Software(Software {
                limited,
                _video: Process(child),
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
        if s.frame.is_none() || self.position + step <= p.time {
            let mut latest = None;
            loop {
                match s.rx.try_recv() {
                    Ok(img) => {
                        if latest.is_some() || s.frame.is_some() {
                            self.position += step
                        }
                        latest = Some(img);
                        if self.position + step > p.time {
                            break;
                        }
                    }
                    Err(crossbeam_channel::TryRecvError::Disconnected) => {
                        self.ended = true;
                        break;
                    }
                    Err(_) => break,
                }
            }
            if let Some(img) = latest {
                self.software_frames += 1;
                if let Some(frame) = &mut s.frame {
                    frame.replace(img);
                } else {
                    s.frame = Some(Picture::upload(ctx, img));
                }
            }
        }
        if paused || p.muted || p.paused || s.rate != p.speed {
            s.audio = None;
        }
        if !paused && !p.muted && !p.paused && s.audio.is_none() && s.frame.is_some() {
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
        if !paused && !p.paused && s.frame.is_some() {
            p.time += dt * p.speed;
        }
        Ok(())
    }
}
