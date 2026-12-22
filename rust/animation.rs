//! Stream composited GIF frames. Dropping the cached picture disconnects the
//! bounded queue and stops its decoder, including when playback is paused.
use crossbeam_channel::{Receiver, Sender, bounded};
use image::{
    AnimationDecoder, ImageDecoder, Limits, RgbaImage, codecs::gif::GifDecoder, metadata::LoopCount,
};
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
}

pub struct Animation {
    frames: Receiver<Frame>,
    remaining: Duration,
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
            latest = Some(next.pixels);
        }
        self.remaining -= elapsed;
        latest
    }

    pub fn wake_after(&self) -> Duration {
        self.remaining.max(Duration::from_millis(5))
    }
}

fn decode(file: File, limit: u32, tx: Sender<Frame>) -> image::ImageResult<()> {
    let mut input = BufReader::new(file);
    let mut completed = 0;
    loop {
        let mut decoder = GifDecoder::new(&mut input)?;
        let mut limits = Limits::default();
        limits.max_alloc = Some(128 * 1024 * 1024);
        decoder.set_limits(limits)?;
        let repeats = decoder.loop_count();
        let mut count = 0;
        for frame in decoder.into_frames() {
            let frame = frame?;
            // Browsers display zero and one-centisecond frames for 100 ms.
            let mut delay = Duration::from(frame.delay());
            if delay < Duration::from_millis(20) {
                delay = Duration::from_millis(100);
            }
            let mut pixels = frame.into_buffer();
            if pixels.width().max(pixels.height()) > limit {
                pixels = image::DynamicImage::ImageRgba8(pixels)
                    .thumbnail(limit, limit)
                    .into_rgba8();
            }
            if tx.send(Frame { pixels, delay }).is_err() {
                return Ok(());
            }
            count += 1;
        }
        if count <= 1 || matches!(repeats, LoopCount::Finite(n) if completed >= n.get()) {
            return Ok(());
        }
        completed += 1;
        input.rewind()?;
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
