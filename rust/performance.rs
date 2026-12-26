//! Share a single set of Windows counters between the overlay and playback.
use crate::media::Player;
use eframe::egui::{self, Color32, RichText};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Overlay {
    pub visible: bool,
    pub quality: crate::adaptive::Quality,
    last: Option<Instant>,
    paints: u64,
    totals: HashMap<usize, (u64, Option<u32>)>,
    rates: String,
    system_text: String,
    drops: String,
    #[cfg(windows)]
    sampler: Option<win::Sampler>,
}

impl Overlay {
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        players: &HashMap<usize, Player>,
        hz: f64,
        encoder: Option<u32>,
    ) {
        let adapt = players
            .values()
            .filter(|p| p.native() && !p.suspended)
            .take(2)
            .count()
            == 2;
        if !adapt {
            self.quality = Default::default();
        }
        if !self.visible && !adapt {
            if self.last.is_some() {
                *self = Self::default();
            }
            return;
        }
        let now = Instant::now();
        let delta = now.duration_since(self.last.unwrap_or(now));
        self.paints += 1;
        if self.last.is_none() || delta >= Duration::from_secs(1) {
            let mut frames = 0;
            let mut drops = 0;
            let mut reporting = 0;
            let mut count = 0;
            self.totals.retain(|i, _| players.contains_key(i));
            for (&i, p) in players.iter().filter(|_| self.visible) {
                let current = (p.frames(), p.drops());
                if let Some((before, prior)) = self.totals.insert(i, current)
                    && !p.suspended
                    && current.0 >= before
                {
                    frames += current.0 - before;
                    count += 1;
                    if let (Some(a), Some(b)) = (current.1, prior) {
                        drops += a.saturating_sub(b);
                        reporting += 1;
                    }
                }
            }
            self.rates = if delta.is_zero() {
                "Sampling…".into()
            } else {
                let sec = delta.as_secs_f64();
                let ui = self.paints as f64 / sec;
                if count == 0 {
                    format!("{ui:.1} UI")
                } else {
                    format!(
                        "{ui:.1} UI   {:.1} / video",
                        frames as f64 / count as f64 / sec
                    )
                }
            };
            self.drops = if reporting == 0 {
                "—".into()
            } else {
                format!("{drops}  ·  {reporting} reporting")
            };
            self.last = Some(now);
            self.paints = 0;
            #[cfg(windows)]
            self.sampler
                .get_or_insert_with(win::Sampler::start)
                .sample(players, encoder);
        }
        #[cfg(windows)]
        if let Some((text, load)) = self
            .sampler
            .as_ref()
            .and_then(|s| s.latest.try_iter().last())
        {
            self.system_text = text;
            if adapt {
                self.quality.sample(load);
            }
        }
        if !self.visible {
            self.totals.clear();
            return;
        }
        ctx.request_repaint_after(
            Duration::from_secs(1).saturating_sub(self.last.unwrap().elapsed()),
        );
        let mut native = 0;
        let mut soft = 0;
        let mut hidden = 0;
        let mut copies = 0;
        for player in players.values() {
            if player.suspended {
                hidden += 1;
            } else if player.native() {
                native += 1;
            } else {
                soft += 1;
                copies += usize::from(player.using_copy());
            }
        }
        let limited = players
            .values()
            .filter(|p| p.limited() && !p.suspended)
            .count();
        egui::Area::new(egui::Id::new("performance"))
            .anchor(egui::Align2::LEFT_TOP, [14., 14.])
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(14, 18, 24, 244))
                    .corner_radius(8.)
                    .inner_margin(12.)
                    .show(ui, |ui| {
                        ui.set_min_width(259.);
                        ui.visuals_mut().override_text_color =
                            Some(Color32::from_rgb(239, 244, 249));
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("PERFORMANCE")
                                    .strong()
                                    .color(Color32::from_rgb(98, 226, 194)),
                            );
                            ui.label(format!("{hz:.0} Hz   ·   F3"));
                        });
                        ui.separator();
                        ui.monospace(if self.system_text.is_empty() {
                            "CPU —    GPU —    RAM —"
                        } else {
                            &self.system_text
                        });
                        egui::Grid::new("rates").spacing([14., 4.]).show(ui, |ui| {
                            for (label, value) in [
                                ("FPS", self.rates.clone()),
                                ("Decoders", format!("{native} D3D11   {soft} FFmpeg")),
                                (
                                    "Video copies",
                                    if encoder.is_some() {
                                        format!("{copies} active   Creating…")
                                    } else {
                                        format!("{copies} active")
                                    },
                                ),
                                (
                                    "Grid scale",
                                    format!(
                                        "{}%   {limited} at 15 fps max",
                                        self.quality.percent()
                                    ),
                                ),
                                ("Suspended", hidden.to_string()),
                                ("Drops / sample", self.drops.clone()),
                            ] {
                                ui.label(
                                    RichText::new(label).color(Color32::from_rgb(181, 199, 217)),
                                );
                                ui.monospace(value);
                                ui.end_row();
                            }
                        });
                    });
            });
    }
}
#[cfg(windows)]
mod win {
    use super::*;
    use crossbeam_channel::{Receiver, Sender, bounded};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, FILETIME},
        System::{Performance::*, ProcessStatus::*, Threading::*},
    };

    pub struct Sampler {
        ids: Sender<Vec<u32>>,
        pub latest: Receiver<(String, Option<f64>)>,
    }
    impl Sampler {
        pub fn sample(&self, players: &HashMap<usize, Player>, encoder: Option<u32>) {
            let ids = std::iter::once(std::process::id())
                .chain(players.values().flat_map(Player::children))
                .chain(encoder)
                .collect();
            let _ = self.ids.try_send(ids);
        }
        pub fn start() -> Self {
            let (ids, rx) = bounded::<Vec<u32>>(1);
            let (tx, latest) = bounded(2);
            std::thread::spawn(move || {
                let query = Query::open();
                let cores = std::thread::available_parallelism().map_or(1, usize::from) as f64;
                let mut previous = HashMap::new();
                let mut last = Instant::now();
                for ids in rx {
                    let mut times = HashMap::new();
                    let mut bytes = 0;
                    let mut ticks = 0;
                    for &id in &ids {
                        if let Some((cpu, memory)) = process(id) {
                            if let Some(&prior) = previous.get(&id) {
                                ticks += cpu.saturating_sub(prior);
                            }
                            times.insert(id, cpu);
                            bytes += memory;
                        }
                    }
                    let cpu = if previous.is_empty() || times.is_empty() {
                        "—".into()
                    } else {
                        format!(
                            "{:.1}%",
                            ticks as f64 / (100_000. * cores * last.elapsed().as_secs_f64())
                        )
                    };
                    previous = times;
                    last = Instant::now();
                    let load = query.as_ref().and_then(|q| q.read(&ids));
                    let gpu = load.map_or("—".into(), |x| format!("{x:.0}%"));
                    let _ = tx.try_send((
                        format!("CPU {cpu}   GPU {gpu}   {} MiB", bytes / 1048576),
                        load,
                    ));
                }
            });
            Self { ids, latest }
        }
    }

    fn process(id: u32) -> Option<(u64, usize)> {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, 0, id);
            if h.is_null() {
                return None;
            }
            let mut start = std::mem::zeroed();
            let mut end = std::mem::zeroed();
            let mut kernel = std::mem::zeroed();
            let mut user = std::mem::zeroed();
            let mut mem: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
            mem.cb = size_of_val(&mem) as u32;
            let ok = GetProcessTimes(h, &mut start, &mut end, &mut kernel, &mut user) != 0
                && K32GetProcessMemoryInfo(h, (&raw mut mem).cast(), mem.cb) != 0;
            CloseHandle(h);
            let ticks =
                |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
            ok.then_some((ticks(kernel) + ticks(user), mem.PrivateUsage))
        }
    }
    // Read the busiest engine across this window and its media processes.
    struct Query {
        query: isize,
        counter: isize,
    }
    impl Drop for Query {
        fn drop(&mut self) {
            unsafe {
                PdhCloseQuery(self.query);
            }
        }
    }
    impl Query {
        fn open() -> Option<Self> {
            let mut handle = 0;
            unsafe {
                if PdhOpenQueryW(std::ptr::null(), 0, &mut handle) != 0 {
                    return None;
                }
                let mut q = Self {
                    query: handle,
                    counter: 0,
                };
                let name: Vec<_> = r"\GPU Engine(*)\Utilization Percentage"
                    .encode_utf16()
                    .chain([0])
                    .collect();
                (PdhAddEnglishCounterW(handle, name.as_ptr(), 0, &mut q.counter) == 0).then_some(q)
            }
        }
        fn read(&self, ids: &[u32]) -> Option<f64> {
            unsafe {
                if PdhCollectQueryData(self.query) != 0 {
                    return None;
                }
                let (mut len, mut n) = (0, 0);
                PdhGetFormattedCounterArrayW(
                    self.counter,
                    PDH_FMT_DOUBLE,
                    &mut len,
                    &mut n,
                    std::ptr::null_mut(),
                );
                if len == 0 || len > 64 * 1024 * 1024 {
                    return None;
                }
                // PDH puts both item structs and their UTF-16 names into this buffer.
                let mut buf = vec![0u64; (len as usize).div_ceil(8)];
                let ptr = buf.as_mut_ptr().cast();
                if PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut len, &mut n, ptr)
                    != 0
                {
                    return None;
                }
                let mut engines = HashMap::<String, f64>::new();
                for item in std::slice::from_raw_parts(ptr, n as usize) {
                    if item.FmtValue.CStatus > 1 || item.szName.is_null() {
                        continue;
                    }
                    let name = windows_core::PCWSTR(item.szName).to_string().ok()?;
                    if let Some((pid, engine)) =
                        name.strip_prefix("pid_").and_then(|s| s.split_once('_'))
                        && pid.parse::<u32>().is_ok_and(|pid| ids.contains(&pid))
                    {
                        *engines.entry(engine.to_owned()).or_default() +=
                            item.FmtValue.Anonymous.doubleValue;
                    }
                }
                engines
                    .into_values()
                    .reduce(f64::max)
                    .map(|p| p.clamp(0., 100.))
            }
        }
    }
}
