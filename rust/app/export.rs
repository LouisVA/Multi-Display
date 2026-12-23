use super::*;
impl App {
    pub(super) fn export(&mut self, video: bool) {
        if video && let Some(mut r) = self.recording.take() {
            self.note(r.finish());
            return;
        }
        let ext = if video { "webm" } else { "png" };
        let Some(p) = rfd::FileDialog::new()
            .set_file_name(format!("Multi-Display.{ext}"))
            .add_filter(ext, &[ext])
            .save_file()
        else {
            return;
        };
        if !p.extension().is_some_and(|s| s.eq_ignore_ascii_case(ext)) {
            self.message = format!("Choose a .{ext} file");
            return;
        }
        let size = [
            self.output_width,
            ((self.output_width as f32 * self.viewport[1] / self.viewport[0] / 2.).round() as u32
                * 2)
            .clamp(2, 8192),
        ];
        if video {
            match Recording::start(&p, size) {
                Ok(r) => self.recording = Some(r),
                Err(e) => self.message = e.to_string(),
            }
        } else if let Err(e) = self.compose(size).save(p) {
            self.message = e.to_string()
        }
    }
    pub(super) fn record(&mut self) {
        if let Some(mut r) = self.recording.take() {
            if r.start.elapsed().as_secs() >= 60 || r.frames >= 900 {
                self.note(r.finish());
                return;
            }
            if r.frames as f32 <= r.start.elapsed().as_secs_f32() * 15.
                && let Err(e) = r.push(&self.compose(r.size))
            {
                self.message = e.to_string();
                return;
            }
            self.recording = Some(r)
        }
    }
}
