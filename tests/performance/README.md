# Windows playback comparison

Use this study to compare the Rust release with the original Electron app. Run `npm run benchmark` separately for the 11 regression cases. That launcher uses a small WebM fixture. It cannot select these resolutions, measure Windows GPU activity or run the sustained playback case.

## Requirements

Use a Windows desktop with two extended displays. The study opens both app windows and shows generated colour bars. Leave them visible. It does not change the Windows display configuration. It uses Python 3 with `psutil` and `pywin32`. Fixture generation requires FFmpeg with the `libx264` encoder. The apps do not use the system encoder for playback.

1. Build the release using the [Windows instructions](../../docs/development.md). Copy the packaged `ffmpeg` folder next to `target\release\multi-display.exe`.
2. Check out Electron revision `62998b7` in a separate worktree. Use Electron 41.1.1 from the shared installation. Keep the fixture and result folders on the same volume for hard links.
3. Generate one set of test files. The following commands assume a new media directory.

```powershell
$media = 'out/expanded/media'
New-Item -ItemType Directory $media
foreach ($h in 720,1080,2160) {
    $w = $h / 9 * 16
    ffmpeg -f lavfi -i "testsrc2=s=${w}x${h}:r=30" -t 20 -c:v libx264 -threads 3 -preset veryfast -refs 1 -g 60 -pix_fmt yuv420p -crf 24 -an -movflags +faststart "$media/$h.mp4"
}
ffmpeg -f lavfi -i "testsrc2=s=480x270:r=12" -t 4 -loop 0 "$media/test.gif"
ffmpeg -f lavfi -i "testsrc2=s=1280x720:r=2" -frames:v 12 -q:v 3 "$media/%02d.jpg"
```

4. Set the paths for your checkout. The result directory must have no existing `trials.jsonl`. Verify the inputs first. Run the full study after verification.

```powershell
$study = @('tests/performance/compare.py',
    '--electron','node_modules/electron/dist/electron.exe',
    '--reference','out/electron-reference',
    '--media',$media,'--out','out/expanded/run')
python @study --prepare-only
python @study
```

## Scope

The 24 cases run three times per app for 144 trials. The second repetition reverses the app order. Each trial uses a new process and an isolated profile. No model calls are involved.

- 12 JPEG files and a mixed grid of eight JPEG files plus four 720p videos.
- 4, 9, 16, 25 and 36 silent H.264 videos at each of 720p, 1080p and 2160p. Each tile gets a separate filename for the same clip.
- The same five grid sizes with animated GIFs at 480 × 270.
- Four 720p videos with a live mirror on the second display. The app must create windows on two monitors. Both windows must change. The fullscreen output must stay visible on a monitor connected to the default graphics adapter.
- Four looping 1080p videos for five minutes. The memory change compares the median private bytes in the last 30 samples with the first 30. A rise during this period alone does not establish a memory leak.

## Measurement

Both apps use a 1280 × 800 window in logical pixels. The study waits at least three seconds for all tiles to load and all requested videos to advance. It records an incomplete load after 45 seconds. Each short trial samples four seconds of playback. The study checks the 10 GiB disk reserve, available physical memory and Windows commit headroom. It stops a trial if less than 768 MiB of physical memory or 3 GiB of commit headroom remains.

CPU is the percentage of total logical processor capacity. Private memory excludes shared memory. GPU is the mean utilization of the busiest engine for the app and its child processes at each sample. Power meter values are raw system readings. Zero or missing meter readings do not establish power use.

The study records each video counter before and after the sample. Rust counts transfers to a texture. Electron uses total video frames minus dropped frames. The rates describe different steps in each pipeline. Neither counter verifies every physical screen refresh. The two apps also have different definitions of dropped frames. The study keeps missing counters separate from zero drops. For GIFs and mirrors it checks for changing window pixels after measurement. It discards the captured pixels.

The mirror check uses the bundled FFmpeg `ddagrab` filter after the resource measurements. A Windows window capture can return a blank image for a moving fullscreen video. The check matches the fullscreen window to the physical monitor and samples that monitor with Desktop Duplication. Keep the output clear of other windows. The check discards the pixels and saves only counts. The main window still needs a change in its window capture.

The monitor check compares six frames at five frames per second. It ignores tile edges. A tile changes if more than 0.5% of its interior pixels change by over 35 levels in a color channel. Each of the four tiles must change in at least three of five comparisons. `outputMotionSamples` gives the four counts. `outputWindowChanged` records the original window capture result for diagnosis. Run `python tests/performance/test_mirror.py` for the offline checks.

`plan.json` records the release hash, reference revision and planned workload. Each line in `trials.jsonl` contains one trial. Check `completed` and `error` before using its readings. Invalid trials must remain visible in reports. The launcher will not overwrite an existing study.
