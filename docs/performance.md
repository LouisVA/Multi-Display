# Windows playback comparison

The Rust app used less private memory in every workload with three complete trials for both apps. Electron used less CPU when both apps played near 30 frames per second. Electron also kept more videos moving when the graphics processing unit (GPU) reached its limit.

Both apps played near 30 frames per second per video with up to 25 videos at 720p, 16 at 1080p or four at 4K. These counts apply to the tested files and PC. The results compare two apps. They do not measure each Rust change separately.

## Test conditions

The PC used an AMD Ryzen 5 5500U with 12 logical processors and AMD Radeon graphics. The display driver version was 27.20.15002.6001. Background load varied. The tests used a 1280 × 800 window in logical pixels. Each video tile had a separate file path to the same silent H.264 clip at 30 frames per second. Short trials measured four seconds after a warm-up. See the [reproduction instructions](../tests/performance/README.md).

- Rust executable SHA-256 `360ae89f1fc362315e4b8d70a6e1625c1a5b99e2770ffbb20b341b07cf2ab193`.
- Electron 41.1.1 at `62998b7a75d1de1f83ab222797fc95fc1cc76a27`.
- Each app ran each of the 24 cases three times. Rust completed 54 of 72 trials. Electron completed 59 of 72.
- The separate Rust regression benchmark passed all 11 cases three times each. The additional editing checks also passed.

## Measurements

Each pair shows **Rust / Electron**. Each value is the median of three complete trials. A dash means the metric does not apply or the app has fewer than three valid readings. CPU is the percentage of total processor capacity. GPU is the mean load on the busiest engine. Private memory is in mebibytes (MiB). These measurements include child processes.

The frame rate is the median across video tiles in each trial. Rust counts transfers to textures. Electron counts total video frames minus dropped frames. Neither counter confirms every physical display refresh. Short samples can exceed 30 frames per second. Each GIF trial required a change in the window image.

| Workload | Complete trials | CPU (%) | GPU (%) | Private MiB | Frames/s per video |
| --- | ---: | ---: | ---: | ---: | ---: |
| 12 photos | 3 / 3 | 0.00 / 0.06 | 0.47 / 0.04 | 148.01 / 301.27 | — / — |
| 8 photos + 4 videos at 720p | 3 / 3 | 2.64 / 1.19 | 21.04 / 20.66 | 386.27 / 601.05 | 29.98 / 29.89 |
| 4 videos at 720p | 3 / 3 | 2.61 / 1.32 | 23.65 / 21.51 | 324.76 / 555.83 | 29.99 / 29.94 |
| 9 videos at 720p | 3 / 3 | 3.12 / 2.19 | 33.60 / 28.88 | 495.49 / 921.49 | 30.00 / 29.96 |
| 16 videos at 720p | 3 / 3 | 4.37 / 3.45 | 50.31 / 49.52 | 709.91 / 1385.58 | 29.90 / 30.24 |
| 25 videos at 720p | 3 / 3 | 6.20 / 4.41 | 77.39 / 76.61 | 1011.99 / 1970.99 | 30.05 / 29.93 |
| 36 videos at 720p | 3 / 3 | 4.71 / 5.96 | 97.10 / 99.04 | 1404.50 / 1921.94 | 2.74 / 26.36 |
| 4 videos at 1080p | 3 / 3 | 2.48 / 1.16 | 32.25 / 28.80 | 484.95 / 822.29 | 30.00 / 29.91 |
| 9 videos at 1080p | 3 / 3 | 2.96 / 2.38 | 51.06 / 49.89 | 722.28 / 1518.07 | 29.91 / 30.11 |
| 16 videos at 1080p | 3 / 3 | 4.75 / 3.94 | 89.94 / 90.56 | 1068.02 / 2036.06 | 29.90 / 29.88 |
| 25 videos at 1080p | 3 / 3 | 2.45 / 4.95 | 99.09 / 97.31 | 1590.85 / 3300.55 | 1.74 / 17.57 |
| 36 videos at 1080p | 0 / 1 | — / — | — / — | — / — | — / — |
| 4 videos at 4K | 3 / 3 | 1.96 / 1.61 | 78.87 / 77.22 | 924.90 / 1378.05 | 30.00 / 29.94 |
| 9 videos at 4K | 0 / 1 | — / — | — / — | — / — | — / — |
| 16 videos at 4K | 0 / 0 | — / — | — / — | — / — | — / — |
| 25 videos at 4K | 0 / 0 | — / — | — / — | — / — | — / — |
| 36 videos at 4K | 0 / 0 | — / — | — / — | — / — | — / — |
| 4 GIFs | 3 / 3 | 1.80 / 1.09 | 15.89 / 8.58 | 122.06 / 341.26 | — / — |
| 9 GIFs | 3 / 3 | 3.73 / 1.93 | 17.62 / 9.30 | 139.90 / 465.76 | — / — |
| 16 GIFs | 3 / 3 | 6.14 / 3.33 | 20.02 / 19.93 | 168.28 / 606.62 | — / — |
| 25 GIFs | 3 / 3 | 9.09 / 4.93 | 27.12 / 20.40 | 202.39 / 647.88 | — / — |
| 36 GIFs | 3 / 3 | 10.63 / 4.24 | 24.88 / 21.09 | 249.35 / 638.95 | — / — |
| Two displays, 4 videos at 720p | 0 / 3 | — / 2.42 | — / 28.31 | — / 730.19 | — / 30.12 |
| 5 minutes, 4 videos at 1080p | 3 / 3 | 2.57 / 1.47 | 44.39 / 29.92 | 493.54 / 818.58 | 29.64 / 29.96 |

## Limits and failures

- At 36 videos at 720p and 25 videos at 1080p, the busiest GPU engine exceeded 97% load for both apps. Rust reported 24.84 and 20.20 dropped frames per second per video. Electron reported 0.79 and 4.36. The apps count drops at different stages. Compare the playback rates as well.
- At 36 videos at 1080p and nine or more at 4K, neither app completed all three trials. Rust had eight loading timeouts and seven incomplete playback traces. Several logs showed graphics device errors, including `0x887A0005`. Electron had five incomplete traces and four trials with a stalled or restarted video. Its GPU process exited in several 4K trials. Memory limits stopped three Electron trials. The 10 GiB disk reserve stopped one.
- Both apps opened windows on two monitors in the mirror test. Electron showed motion in both windows in all three trials. Rust reported about 30 transfers per second per video. Windows captured changes in only one Rust window in each trial. These trials failed the motion check. The saved counters do not identify which window changed.
- During five minutes of looping playback, private memory rose by 14.57 MiB for Rust and 6.98 MiB for Electron. This compares the last 30 samples with the first 30. The results do not establish a memory leak. One Electron run started near 802 MiB and ended near 463 MiB. The three Electron run averages ranged from 470 to 827 MiB.
- Windows provided no usable power readings. These tests cannot compare energy consumption.

## Separate two-monitor check

The same Rust executable played four 720p videos on two 1920 × 1080 displays at 60 Hz. The original window capture returned a blank output even when the second monitor showed moving video. Desktop Duplication found motion in all four tiles in all nine comparisons between ten successive frames. This confirms playback on the second display on this PC. It does not measure synchronization between the displays.

The follow-up used three trials per app. In two Rust trials, all four output tiles changed in five of five comparisons. The main window also changed. In one of these trials, the original output window capture reported no change. The capture tool produced no frames in the third Rust trial. Electron's four output frame counters advanced in each trial, but the window visibility check rejected all three captures. There is no valid three-run performance comparison for this follow-up.

The test now accepts child windows of the output, limits capture threads and saves the first error from FFmpeg. Five offline tests passed. The original 144 trials above retain their original status.
