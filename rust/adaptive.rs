//! One playback budget per grid. A smaller output texture still requires
//! decoding the source, so account for source pixels before opening a player.
#[derive(Default)]
pub struct Budget {
    sessions: usize,
    pixels: u64,
}

impl Budget {
    const PIXELS: u64 = 16 * 1920 * 1080;
    const SESSIONS: usize = 25;

    pub fn reserve(&mut self, width: u32, height: u32) -> bool {
        // Allow a single oversize source. No additional session can join it.
        let cost = (u64::from(width) * u64::from(height)).min(Self::PIXELS);
        if self.sessions >= Self::SESSIONS || self.pixels + cost > Self::PIXELS {
            return false;
        }
        self.sessions += 1;
        self.pixels += cost;
        true
    }
}

#[derive(Default)]
pub struct Quality {
    level: u8,
    busy: u8,
    quiet: u8,
}

impl Quality {
    pub fn percent(&self) -> u32 {
        100 - u32::from(self.level) * 25
    }

    pub fn sample(&mut self, gpu: Option<f64>) {
        // Asymmetric thresholds and recovery time avoid resizing on brief spikes.
        self.busy = if gpu.is_some_and(|g| g >= 92.) {
            self.busy + 1
        } else {
            0
        };
        self.quiet = if gpu.is_some_and(|g| g <= 72.) {
            self.quiet + 1
        } else {
            0
        };
        if self.busy >= 2 {
            self.level = (self.level + 1).min(2);
            self.busy = 0;
        } else if self.quiet >= 5 {
            self.level = self.level.saturating_sub(1);
            self.quiet = 0;
        }
    }

    pub fn limit(&self, requested: u32) -> u32 {
        (requested * self.percent() / 100)
            .next_multiple_of(16)
            .max(32)
            .min(requested)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoder_budget_accounts_for_size_and_count() {
        for (height, count) in [(720, 25), (1080, 16), (2160, 4)] {
            let mut budget = Budget::default();
            for _ in 0..count {
                assert!(budget.reserve(height * 16 / 9, height));
            }
            assert!(!budget.reserve(height * 16 / 9, height));
        }
        let mut budget = Budget::default();
        for _ in 0..3 {
            assert!(budget.reserve(3840, 2160));
        }
        assert!(budget.reserve(1920, 1080));
        assert!(!budget.reserve(3840, 2160));
        assert!(budget.reserve(1280, 720));
    }

    #[test]
    fn reduce_gradually_and_restore_after_sustained_headroom() {
        let mut quality = Quality::default();
        for gpu in [99., 81., 98.] {
            quality.sample(Some(gpu));
        }
        assert_eq!(quality.limit(640), 640);
        quality.sample(Some(95.));
        assert_eq!(quality.limit(640), 480);
        for _ in 0..10 {
            quality.sample(Some(99.));
        }
        assert_eq!(quality.limit(640), 320);
        for _ in 0..4 {
            quality.sample(Some(60.));
        }
        quality.sample(None);
        assert_eq!(quality.percent(), 50);
        for _ in 0..10 {
            quality.sample(Some(60.));
        }
        assert_eq!(quality.percent(), 100);
    }
}
