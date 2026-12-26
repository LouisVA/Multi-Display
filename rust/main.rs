#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod adaptive;
mod animation;
mod app;
mod benchmark;
mod display;
#[cfg(windows)]
mod gpu;
mod layout;
mod legacy;
mod media;
mod output;
mod performance;
mod proxy;
mod store;
mod wall;
mod workspace;
use app::App;
use eframe::egui;
fn main() -> eframe::Result {
    let mut args = std::env::args_os().skip(1);
    let arg = args.next();
    if arg.as_deref() == Some(std::ffi::OsStr::new("--check-fixtures")) {
        benchmark::fixtures();
        return Ok(());
    }
    let bench = arg.as_deref() == Some(std::ffi::OsStr::new("--benchmark"));
    let copy = arg.as_deref() == Some(std::ffi::OsStr::new("--copy"));
    let suite = bench.then(benchmark::Suite::new);
    let study = copy && std::env::var_os("MULTI_DISPLAY_TRACE_PLAYBACK").is_some();
    let isolated = study.then(|| tempfile::tempdir().expect("Cannot isolate playback study"));
    let root = if let Some(folder) = &isolated {
        folder.path().to_owned()
    } else if let Some(s) = &suite {
        s.profile()
    } else {
        dirs::data_local_dir()
            .expect("No app data directory")
            .join("Multi-Display-Rust")
    };
    let mut app = App::new(root, !copy && !bench);
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1280., 800.])
        .with_min_inner_size([640., 480.])
        .with_active(!bench && !study);
    if study {
        viewport = viewport.with_position([32., 32.]);
    }
    if let Some(suite) = suite {
        app.bench = Some(suite)
    } else if copy {
        let key = args
            .next()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        if let Some(s) = display::screens()
            .unwrap_or_default()
            .iter()
            .find(|s| s.key == key)
        {
            viewport = viewport.with_position([s.x as f32, s.y as f32])
        }
        if let Ok(w) = serde_json::from_reader(std::io::stdin())
            && store::validate(&w).is_ok()
        {
            app.wall = w;
            app.reset();
            if args.next().as_deref() == Some(std::ffi::OsStr::new("--mirror-secondary")) {
                app.displays.mirror = display::screens()
                    .unwrap_or_default()
                    .into_iter()
                    .find(|s| (s.x, s.y) != (0, 0) && s.key != key);
            }
        }
    } else {
        let named = arg.as_deref() == Some(std::ffi::OsStr::new("--workspace"));
        let requested = named.then(|| {
            args.next()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string()
        });
        if let Err(e) = app.launch_workspace(requested, arg.is_none()) {
            app.message = e.to_string();
        }
        if !named
            && let Some(path) = arg
            && let Ok(p) = std::path::absolute(path)
            && p.is_dir()
        {
            app.open(p)
        }
    }
    eframe::run_native(
        "Multi-Display",
        eframe::NativeOptions {
            viewport,
            vsync: true,
            ..Default::default()
        },
        Box::new(move |cc| {
            let mut visuals = egui::Visuals::dark();
            visuals.window_fill = egui::Color32::from_rgb(25, 29, 38);
            visuals.selection.bg_fill = egui::Color32::from_rgb(26, 104, 96);
            cc.egui_ctx.set_theme(egui::Theme::Dark);
            cc.egui_ctx.set_visuals(visuals);
            cc.egui_ctx.style_mut(|s| {
                s.spacing.item_spacing = egui::vec2(8., 7.);
                s.spacing.button_padding = egui::vec2(9., 6.);
                s.spacing.window_margin = egui::Margin::same(15);
            });
            Ok(Box::new(app))
        }),
    )
}
#[cfg(test)]
mod tests;
