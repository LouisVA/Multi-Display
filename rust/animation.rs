//! Stream composited GIF frames. Dropping the cached picture disconnects the
//! bounded queue and stops its decoder, including when playback is paused.
use crossbeam_channel::{Receiver, Sender, bounded};
use gif::{DecodeOptions, DisposalMethod};
use image::RgbaImage;
use std::{
    fs::File,
    io::{BufReader, Seek},
    path::Path,
    thread,
    time::Duration,
};

struct Frame {
    pixels: RgbaImage,
    delay: Duration,
    resampled: bool,
}

pub struct Animation {
    frames: Receiver<Frame>,
    remaining: Duration,
    pub resampled: bool,
}

impl Animation {
    pub fn open(path: &Path, limit: u32) -> Option<(RgbaImage, Self)> {
        let file = File::open(path).ok()?;
        let (tx, frames) = bounded(2);
        thread::Builder::new()
            .name("gif".into())
            .spawn(move || {
                // A partial or corrupt stream ends at the last complete frame.
                let _ = decode(file, limit, tx);
            })
            .ok()?;
        // Called on the image worker, never on the UI thread.
        let first = frames.recv().ok()?;
        Some((
            first.pixels,
            Self {
                frames,
                remaining: first.delay,
                resampled: first.resampled,
            },
        ))
    }

    pub fn advance(&mut self, elapsed: Duration) -> Option<RgbaImage> {
        let mut elapsed = elapsed;
        let mut latest = None;
        while elapsed >= self.remaining {
            elapsed -= self.remaining;
            let next = match self.frames.try_recv() {
                Ok(frame) => frame,
                Err(crossbeam_channel::TryRecvError::Empty) => {
                    self.remaining = Duration::ZERO;
                    return latest;
                }
                Err(crossbeam_channel::TryRecvError::Disconnected) => {
                    self.remaining = Duration::MAX;
                    return latest;
                }
            };
            self.remaining = next.delay;
            self.resampled = next.resampled;
            latest = Some(next.pixels);
        }
        self.remaining -= elapsed;
        latest
    }

    pub fn wake_after(&self) -> Duration {
        self.remaining.max(Duration::from_millis(5))
    }
}

// Composite indexed rectangles directly into the canvas. Avoid expanding
// each patch into a second RGBA image and scanning the entire canvas.
fn compose(
    canvas: &mut RgbaImage,
    src: &gif::Frame<'_>,
    global: &[u8],
    limit: u32,
) -> Option<Frame> {
    let (w, h) = (src.width as usize, src.height as usize);
    let (x, y) = (src.left as usize, src.top as usize);
    let stride = canvas.width() as usize * 4;
    if w == 0
        || h == 0
        || src.buffer.len() != w * h
        || (x + w) * 4 > stride
        || y + h > canvas.height() as usize
    {
        return None;
    }
    let mut colors = [[0u8; 4]; 256];
    let palette = src.palette.as_deref().unwrap_or(global);
    if palette.is_empty() {
        return None;
    }
    for (out, rgb) in colors.iter_mut().zip(palette.as_chunks::<3>().0) {
        *out = [rgb[0], rgb[1], rgb[2], 255];
    }
    let previous = (src.dispose == DisposalMethod::Previous).then(|| canvas.clone());
    let start = y * stride + x * 4;
    for (row, indices) in src.buffer.chunks_exact(w).enumerate() {
        let offset = start + row * stride;
        let dst = &mut canvas.as_mut()[offset..offset + w * 4];
        for (pixel, &index) in dst.as_chunks_mut::<4>().0.iter_mut().zip(indices) {
            if Some(index) != src.transparent {
                *pixel = colors[index as usize];
            }
        }
    }
    let resampled = canvas.width().max(canvas.height()) > limit;
    let pixels = if let Some(old) = previous {
        std::mem::replace(canvas, old)
    } else {
        canvas.clone()
    };
    if src.dispose == DisposalMethod::Background {
        for row in 0..h {
            let offset = start + row * stride;
            canvas.as_mut()[offset..offset + w * 4].fill(0);
        }
    }
    let pixels = if resampled {
        image::DynamicImage::ImageRgba8(pixels)
            .thumbnail(limit, limit)
            .into_rgba8()
    } else {
        pixels
    };
    let delay = Duration::from_millis(if src.delay < 2 {
        100
    } else {
        u64::from(src.delay) * 10
    });
    Some(Frame {
        pixels,
        delay,
        resampled,
    })
}

fn decode(file: File, limit: u32, tx: Sender<Frame>) -> Option<()> {
    let mut input = BufReader::new(file);
    let mut completed = 0u64;
    let mut cached = Vec::new();
    loop {
        let mut reader = DecodeOptions::new().read_info(&mut input).ok()?;
        let (w, h) = (u32::from(reader.width()), u32::from(reader.height()));
        if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 16 * 1024 * 1024 {
            return None;
        }
        let mut canvas = RgbaImage::new(w, h);
        let global = reader.global_palette().unwrap_or_default().to_vec();
        let repeats = reader.repeat();
        // Keep short loops as palette indices. Drop the whole cache if the
        // cycle does not fit. Large animations continue streaming two frames ahead.
        let mut room = if completed == 0 { 2 * 1024 * 1024 } else { 0 };
        let mut count = 0;
        while let Some(src) = reader.read_next_frame().ok()? {
            tx.send(compose(&mut canvas, src, &global, limit)?).ok()?;
            count += 1;
            let cost = src.buffer.len()
                + src.palette.as_ref().map_or(0, Vec::len)
                + std::mem::size_of_val(src);
            if cost <= room {
                cached.push(src.clone());
                room -= cost;
            } else {
                room = 0;
                cached.clear();
            }
        }
        if count <= 1 {
            return Some(());
        }
        loop {
            if matches!(repeats, gif::Repeat::Finite(n @ 1..) if completed >= u64::from(n)) {
                return Some(());
            }
            completed += 1;
            if cached.is_empty() {
                break;
            }
            canvas.as_mut().fill(0);
            for src in &cached {
                tx.send(compose(&mut canvas, src, &global, limit)?).ok()?;
            }
        }
        input.rewind().ok()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{
        Delay, Frame as ImageFrame, Rgba,
        codecs::gif::{GifEncoder, Repeat},
    };

    #[test]
    fn indexed_patches_preserve_transparency_and_disposal() {
        let mut canvas = RgbaImage::from_pixel(3, 2, Rgba([255, 0, 0, 255]));
        let mut patch = gif::Frame {
            width: 2,
            height: 1,
            left: 1,
            top: 1,
            buffer: std::borrow::Cow::Borrowed(&[0, 1]),
            transparent: Some(0),
            dispose: DisposalMethod::Previous,
            palette: Some(vec![0, 0, 0, 0, 255, 0]),
            ..Default::default()
        };
        let first = compose(&mut canvas, &patch, &[], 16).unwrap();
        assert_eq!(first.pixels[(1, 1)], Rgba([255, 0, 0, 255]));
        assert_eq!(first.pixels[(2, 1)], Rgba([0, 255, 0, 255]));
        assert_eq!(canvas[(2, 1)], Rgba([255, 0, 0, 255]));
        patch.dispose = DisposalMethod::Background;
        patch.palette = None;
        let second = compose(&mut canvas, &patch, &[0, 0, 0, 0, 0, 255], 16).unwrap();
        assert_eq!(second.pixels[(2, 1)], Rgba([0, 0, 255, 255]));
        assert_eq!(canvas[(1, 1)], Rgba([0, 0, 0, 0]));
        assert_eq!(canvas[(2, 1)], Rgba([0, 0, 0, 0]));
        assert_eq!(canvas[(0, 1)], Rgba([255, 0, 0, 255]));
        patch.left = 2;
        assert!(compose(&mut canvas, &patch, &[], 16).is_none());
    }

    #[test]
    fn gif_delays_pause_and_repeat() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("animation.GIF");
        {
            let mut encoder = GifEncoder::new(File::create(&file).unwrap());
            encoder.set_repeat(Repeat::Infinite).unwrap();
            for (red, ms) in [(255, 60), (0, 120)] {
                encoder
                    .encode_frame(ImageFrame::from_parts(
                        RgbaImage::from_pixel(4, 2, Rgba([red, 0, 0, 255])),
                        0,
                        0,
                        Delay::from_numer_denom_ms(ms, 1),
                    ))
                    .unwrap();
            }
        }
        let (first, mut animation) = Animation::open(&file, 2).unwrap();
        assert_eq!(first.dimensions(), (2, 1));
        assert_eq!(first.get_pixel(0, 0)[0], 255);
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while animation.frames.len() < 2 {
            assert!(std::time::Instant::now() < deadline);
            thread::sleep(Duration::from_millis(1));
        }
        assert!(animation.advance(Duration::from_millis(59)).is_none());
        assert!(animation.advance(Duration::ZERO).is_none());
        assert_eq!(
            animation
                .advance(Duration::from_millis(1))
                .unwrap()
                .get_pixel(0, 0)[0],
            0
        );
        assert!(animation.advance(Duration::from_millis(119)).is_none());
        assert_eq!(
            animation
                .advance(Duration::from_millis(1))
                .unwrap()
                .get_pixel(0, 0)[0],
            255
        );
    }
}
