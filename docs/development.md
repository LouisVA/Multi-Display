# Development and testing

## Build on Windows

Install Rust 1.89 or later with the Microsoft compiler tools and a Windows SDK. Build and start the application from the repository root.

```powershell
cargo build --release --locked
cargo run --release --locked
```

You can pass a media folder as the first argument to `target\release\multi-display.exe`. The app uses egui with the OpenGL renderer. Windows display controls use the Windows display configuration API. Other platforms have no monitor picker or Cast integration in this version.

For local development, copy the packaged `ffmpeg` folder into `target\release` or put `ffmpeg.exe`, `ffprobe.exe` and `ffplay.exe` on your `PATH`. The app uses `ffmpeg\bin` beside its executable when that directory exists. A packaged copy can run offline. GIF playback works in the Rust executable alone.

## Package for Windows x64

Install Node.js and put NSIS 3 on your `PATH`. Run `npm run dist` from the repository root. This produces `dist\Multi-Display-Rust-Setup.exe` and `dist\Multi-Display-Rust-Portable.zip`. The per-user installer registers a separate Windows application. It leaves the user's data in place on uninstall.

`scripts/windows.cjs` uses Windows `curl.exe` and `tar.exe`. The first build downloads a pinned [FFmpeg-Builds release](https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/tag/autobuild-2026-11-30-12-45) and the accompanying GPL text. Each build verifies the SHA-256 checksums in `%LOCALAPPDATA%\Multi-Display-Build\cache`. It checks that all three programs start before it packages them with their shared libraries. Both packages include the license texts, source links and build details under `ffmpeg`. When changing the build, update the checksums, source revision and list of libraries in the uninstaller.

The npm commands are convenience scripts. The application does not load JavaScript, Node.js or Electron. The benchmark launcher uses Node.js built-in modules. There are no npm dependencies to install.

## Rust source

- `rust/app.rs` and `rust/app/` handle window updates, settings, tile input, playback and export controls.
- `rust/wall.rs` holds the editable state, file selection rules, crop memory and undo history.
- Folder mixing uses smooth weighted round robin. Each eligible folder earns its weight per turn. The chosen folder spends the sum of those weights. Preloading predicts the choice without changing the balance. Tiles with a fixed source bypass the mix.
- `rust/app/recent.rs` tracks the latest 100 distinct files with a frame ready for display. It excludes hidden tiles unless the mirror shows them. The list stays in memory. Smart shuffle separately tracks selection order across folder rescans.
- `rust/layout.rs` stores edges as fractions of the viewport. Smart layout compares horizontal and vertical bands. It gives priority to avoiding severe crops. Cancelling a job drops its result channel and signals the worker to stop.
- Smart Grid adjusts shared dividers in four passes. Automatic layouts keep their positions if the numbers of severe crops do not increase and visibility stays within three percentage points on the worst tile and one point on average. If necessary, the grid tries local divider changes before it uses a new arrangement. The automatic resize delay is 240 ms. Explicit optimization skips the stability check.
- `rust/app/fade.rs` retains one outgoing frame per changing tile. A Windows player releases its decoder and transfers its last shared texture to the fade. A software player releases the FFmpeg reader. Photos share the existing texture. An animated GIF creates a separate texture on the next update if another tile still needs the old frame. A smoothstep curve controls the blend. The mirror and exports use the same frame weights as the control window.
- `rust/media.rs` uses four background workers. The app requests visible files first. Shape filters can request more dimensions. The disk cache keeps up to 2,000 entries. The app checks file size and modification time on rescan. Software playback uses FFmpeg with a bounded frame queue.
- The slideshow can preload one candidate in the last two seconds of a tile. It uses the same selection rules as rotation. Rotation checks the rules again. A video preview uses one 480-pixel frame. A failed preview does not block the player. A preloaded GIF waits for display before it advances.
- `rust/proxy.rs` uses a shared writer lock. The bundled FFmpeg creates a silent H.264 file at 15 frames per second with a 640-pixel long edge. The file name depends on the source path, size and modification time. The worker checks dimensions and duration before it publishes a copy. It reserves 256 MiB within a 1 GiB cache and leaves 2 GiB free. It removes the oldest copies first. The .proxy extension keeps these files out of media scans.
- Software playback allows 15 seconds for the first frame and five seconds for each subsequent frame when the player needs one. If the reader stops or times out, the player retains the texture and resumes from the original file. It allows two retries. The count resets after 30 seconds without a retry.
- `rust/gpu.rs` uses [Windows Media Foundation](https://learn.microsoft.com/en-us/windows/win32/api/mfmediaengine/nf-mfmediaengine-imfmediaengine-onvideostreamtick) for compatible MP4, MOV, M4V, AVI and MKV files. The engine handles the playback clock, decoding and audio. It transfers new frames to a Direct3D 11 texture. The OpenGL renderer shares the texture through WGL. Only exports read pixels back to the CPU. Driver or playback errors switch the tile to FFmpeg.
- Windows video keeps the Direct3D texture and OpenGL registration together. Rebinding a retired OpenGL name to a different Direct3D texture caused the app to exit on return from a GIF to an MP4 on the test PC. The cache reuses matching dimensions and evicts the oldest idle registrations above 25 surfaces or 64 MiB of pixel data. The window owns the OpenGL names until exit.
- An idle grid waits up to 750 ms before it checks for changes. Input and GIF deadlines can wake it earlier. Pending work, playing video, transitions and recording use shorter deadlines.
- Windows reports the current refresh rate through the display configuration API. The video timer uses that rate with vertical synchronization. Mirroring uses the slower display as its target. The app batches shared texture unlocks and locks across all ready video tiles.
- Video surfaces follow physical tile dimensions, crop, zoom, Spotlight and output size. The long edge rounds up to a multiple of 16 pixels and never exceeds the source size. The app waits 180 ms after a size change before replacing a surface. Media Foundation and FFmpeg can still decode full source frames internally.
- `rust/performance.rs` samples Windows process time, private bytes and GPU engine counters on a background thread when the overlay is visible or two or more Windows players are active. Two consecutive samples at 92% load or higher reduce the target dimensions by 25 percentage points, down to 50%. Five consecutive samples at or below 72% restore one step. Missing readings do not trigger a resize.
- `rust/adaptive.rs` budgets 25 Windows sessions and 33,177,600 source pixels per window. One oversized video can use the entire budget. These defaults come from measurements on an AMD Ryzen 5 5500U. Each Windows session counts even when paused. Existing players keep priority. A video in Spotlight can reclaim a slot. The budget limits Windows sessions, not total CPU load. FFmpeg skips non-reference frames for overflow videos and produces 15 frames per second before scaling. Its output can include repeated frames.
- `rust/animation.rs` composites indexed GIF rectangles in a background thread. Tiles that show the same GIF share a decoder. It queues up to two frames. Short loops reuse up to 2 MiB of indexed frame data per animation. Longer loops stream from disk. Hidden GIFs stop advancing in Spotlight unless the mirror or recorder needs them.
- `rust/output.rs` composes grid pixels for PNG and silent WebM output. `rust/display.rs` handles display changes and the Windows wireless picker.
- `rust/workspace.rs` stores named workspaces in `workspaces.json`. It matches Windows monitor device paths when available. It uses physical desktop coordinates to place each part of a span. Frame compensation increases the space between complete columns and rows before the renderer clips the grid to each screen.
- `rust/app/screens.rs` runs each separate grid with its own players, worker pool and playback limits. Mirror and Span reuse the main grid's media. The control window advances the shared rotation timer once per update. It passes the same deadline to each grid. File loading and individual video playback can still differ between grids.
- `rust/app/targets.rs` lists each editable grid once. The Settings panel tracks the selected grid by its display key independently of the window that shows the panel. Screens manages the whole workspace. Live mode changes take effect after all output windows finish drawing the current frame.
- `startup.json` holds the optional workspace name. The benchmark and copied windows skip this setting. Normal launches validate the workspace before opening output windows. A missing display leaves the workspace open for reassignment.
- `rust/store.rs` scans sources and saves files with a temporary file and atomic replacement. A file lock serializes changes from multiple windows. `rust/legacy.rs` reads version 1 layout files without writing to the original location.
- Native layouts record creation and update times in UTC milliseconds. An older Rust copy can recover missing dates from an Electron record with the same ID. The list shows local time and uses the update time when available.
- The Electron browser reads the original preset and template lists on demand. Some early layouts contain pins without a source folder. The browser uses a parent folder only if its normalized path matches the stored folder hash. A missing folder can be mapped to a new location in `electron-folders.json` in the Rust data directory. Keys are original absolute paths and values are replacement absolute paths. An optional `electron-session.json` in that directory uses the Electron version 1 preset list format. It holds a separate snapshot. The application never opens the Electron browser database.
- Image dimensions and decoded pixels use the image orientation. FFprobe reports video rotation before Windows or FFmpeg decodes the frame. The app swaps the output dimensions for a quarter turn and lets the decoder handle the pixel rotation. Old dimension caches without rotation data are rebuilt.

## Verification

Run the checks from the repository root. The optional GPU test below requires a Windows desktop.

```powershell
cargo fmt --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked
npm run benchmark -- --prepare-only
npm run benchmark
```

To check the GPU path, use an FFmpeg build with the `libx264` encoder to generate a test video. The following test requires a compatible video driver. It checks the displayed colours through the export path, pause, seek and looping. It fails if the app switches to software playback.

```powershell
New-Item -ItemType Directory -Force out | Out-Null
ffmpeg -f lavfi -i "testsrc2=s=1280x720:r=30" -t 10 -c:v libx264 -preset veryfast -b:v 1900k -pix_fmt yuv420p -an out/testsrc2.mp4
$env:MULTI_DISPLAY_TEST_MP4 = (Resolve-Path out/testsrc2.mp4).Path
$env:Path = "$PWD\target\release\ffmpeg\bin;$env:Path"
cargo test --release --locked -- --include-ignored
```

The optional tests also stop a real FFmpeg reader, check the video preview and switch between an original and its proxy. The commands assume you copied the packaged `ffmpeg` folder into `target\release`. The proxy test needs the bundled `libopenh264` encoder.

Set `MULTI_DISPLAY_TEST_MIRROR=1` before the opt-in GPU test to verify each extended display in turn. The test checks the actual output position and size in physical pixels for five consecutive updates. At least one extended display must be available.

To check rotated videos, create the following files with the same test encoder before running the tests. The FFmpeg test checks the poster and software playback. The Windows test checks the four corners and proportions of each video after the span test. The tests use synthetic colours and never open personal media.

```powershell
ffmpeg -v error -f lavfi -i "color=red:s=320x180:r=15,drawbox=x=160:y=0:w=160:h=180:color=blue:t=fill" -c:v libx264 -pix_fmt yuv420p -t 3 -an out/landscape.mp4
foreach ($angle in 90, 180, 270) {
    ffmpeg -v error -i out/landscape.mp4 -c copy -metadata:s:v:0 rotate=$angle "out/rotate$angle.mp4"
}
$env:MULTI_DISPLAY_TEST_ORIENTATION = (Resolve-Path out).Path
$env:MULTI_DISPLAY_TEST_MIRROR = '1'
```

Set `MULTI_DISPLAY_TRACE_PLAYBACK=1` and redirect standard error to record tile counts, video positions, loop counts, surface sizes, suspension, dropped frames and cumulative frame transfers. The native flag identifies the Windows playback path. Use the Windows GPU engine counters to confirm hardware decoding. A transfer count measures frames ready for drawing. It cannot confirm what the display physically presented.

The [Windows resource comparison](../tests/performance/README.md) runs separate playback workloads against the Electron reference. See the [adaptive playback results and mixed scaling verification](adaptive-playback.md) and [earlier measurements](performance.md). The comparison does not replace the regression benchmark.

The tests use the original `tests/layout-cases.json` fixtures to check full coverage and crop quality for both initial and refreshed grids. They also check mixed aspect ratios, resizing, merging, zoom, rotation, folder recursion, concurrent writes, corrupt stores and conversion of a version 1 layout.

The original launcher used Electron to inject scripts into browser windows. An egui window has no browser document or preload bridge. The same `tests/electron-runner.cjs` now prepares the fixtures and starts the release executable. The preparation command verifies the executable and fixtures without running any cases. The full command opens the native application with an isolated profile. It runs 11 cases three times each.

1. Load a 12-tile grid from 1,000 images. Check the Smart and Crop defaults and full tile coverage. Allow 500 ms for the first grid, including Smart layout and two frame updates.
2. Check that up to four workers measure 100 files.
3. Check that the interface continues to update during Smart layout.
4. Cancel obsolete layout work and switch to Uniform.
5. Decode the 48 by 32 video, check two loops, replace the file and remove the grid.
6. Reuse the dimension cache. Invalidate a changed file and exclude failed measurements.
7. Send right-click, Shift-drag and file-drop events through egui. Check Undo, missing pins, ignored files and saved geometry.
8. Send Ctrl-click events. Check partial merges, nested merges, persistence and restoration.
9. Check crop improvement, file identity, locks, Undo, Redo and saved optimization.
10. Check deletion, folder isolation, empty lists and preservation of clean and dirty grids.
11. Open a native fullscreen output with a simulated receiver. Change the grid and disconnect the display.

The editing checks also cover split, crop history, template scope, playback settings, sound focus, favourites, ignored files, PNG and WebM. Results go to `out/benchmark-results.json`. The launcher allows 32 MiB for fixtures and requires a further 10 GiB of free space. It uses deterministic checks and performance limits. There are no model calls.

The native checks cover a different interface. They do not reproduce every assertion from the archived [Electron tests](../tests/electron-reference/). Some checks call the Rust model directly. Use a real Windows desktop to verify file dialogs, Explorer gestures, audible playback, mixed display scaling and wireless pairing. A simulated receiver cannot verify the physical connection.

The optional Windows playback test with `MULTI_DISPLAY_TEST_MIRROR=1` also loads an independent image grid on an extended display. It checks the physical bounds of the output windows before and after switching to a span. On two screens it switches the running span back to independent grids. It checks the selected grid, Crop and Fit settings, secondary image and video progress. It then verifies that the first press of Esc hides Settings and the second stops all outputs. It briefly covers all screens.

The offline tests simulate additional monitors, negative coordinates, cloned screens and display changes. They also click **Stop outputs** from each Settings tab and from a different screen while Settings is open.
