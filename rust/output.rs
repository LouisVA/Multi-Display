use crate::{app::App, media::tool};
use image::{Rgba, RgbaImage};
use std::{
    io::{self, Write},
    path::Path,
    process::{Child, Stdio},
    time::Instant,
};

pub struct Recording {
    child: Child,
    pub start: Instant,
    pub frames: u32,
    pub size: [u32; 2],
}
impl Recording {
    pub fn start(path: &Path, size: [u32; 2]) -> io::Result<Self> {
        let child = tool("ffmpeg")
            .stdin(Stdio::piped())
            .args([
                "-y",
                "-v",
                "error",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgba",
                "-s",
                &format!("{}x{}", size[0], size[1]),
                "-r",
                "15",
                "-i",
                "pipe:0",
                "-an",
                "-c:v",
                "libvpx",
                "-deadline",
                "realtime",
                "-cpu-used",
                "8",
                "-b:v",
                "5M",
                "-pix_fmt",
                "yuv420p",
                "-f",
                "webm",
            ])
            .arg(path)
            .spawn()?;
        Ok(Self {
            child,
            start: Instant::now(),
            frames: 0,
            size,
        })
    }
    pub fn push(&mut self, frame: &RgbaImage) -> io::Result<()> {
        self.child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(frame.as_raw())?;
        self.frames += 1;
        Ok(())
    }
    pub fn finish(&mut self) -> io::Result<()> {
        self.child.stdin.take();
        if !self.child.wait()?.success() {
            return Err(io::Error::other("FFmpeg could not save the recording"));
        }
        Ok(())
    }
}
impl Drop for Recording {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}
impl App {
    pub fn compose(&self, [w, h]: [u32; 2]) -> RgbaImage {
        let mut out = RgbaImage::from_pixel(w, h, Rgba([0, 0, 0, 255]));
        let gap = self.wall.settings.gap * w as f32 / self.viewport[0];
        for i in 0..self.wall.tiles.len() {
            let a = self.display_area(i);
            let x0 = (a.left * (w as f32 + gap)).round() as u32;
            let y0 = (a.top * (h as f32 + gap)).round() as u32;
            let x1 = (a.right * (w as f32 + gap) - gap).round() as u32;
            let y1 = (a.bottom * (h as f32 + gap) - gap).round() as u32;
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            for layer in self
                .layers(i)
                .into_iter()
                .flatten()
                .filter(|l| l.weight > 0)
            {
                let img = layer.view.pixels();
                let [left, top, width, height] = layer.crop.bounds(
                    (x1 - x0) as f32,
                    (y1 - y0) as f32,
                    img.width() as f32 / img.height() as f32,
                    self.wall.settings.fit,
                );
                for y in y0..y1.min(h) {
                    let py = ((y - y0) as f32 + 0.5 - top) * img.height() as f32 / height;
                    if !(0.0..img.height() as f32).contains(&py) {
                        continue;
                    }
                    for x in x0..x1.min(w) {
                        let px = ((x - x0) as f32 + 0.5 - left) * img.width() as f32 / width;
                        if (0.0..img.width() as f32).contains(&px) {
                            let source = img.get_pixel(px as u32, py as u32);
                            if layer.weight == 255 {
                                out.put_pixel(x, y, *source);
                            } else {
                                let pixel = out.get_pixel_mut(x, y);
                                let opacity = u32::from(layer.weight) * u32::from(source[3]);
                                for c in 0..3 {
                                    let value = (u32::from(source[c]) * opacity + 32512) / 65025;
                                    pixel[c] = pixel[c].saturating_add(value as u8);
                                }
                            }
                        }
                    }
                }
            }
        }
        out
    }
}
