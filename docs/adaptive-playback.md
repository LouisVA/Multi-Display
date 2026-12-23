# Adaptive video and GIF playback on Windows

The new Rust build kept more videos playing on a Ryzen 5 5500U. With 36 videos at 720p it averaged 25.43 frames per second across all tiles. The [earlier Rust build](performance.md) averaged 2.74. Electron averaged 26.82 in this comparison. Rust spent 14.72% of total CPU capacity. Electron used 6.18%.

The Rust grid contained 25 Windows players and 11 FFmpeg players with a 15 FPS limit. The typical tile ran at 29.94 FPS but the slowest tile ran at 15.09 FPS. The mean across all tiles captures both groups.

At 25 videos at 1080p, Rust averaged 21.93 FPS. Electron averaged 19.16. Rust reduced the target width and height of the Windows video frames to 75% and used nine rate-limited players. With 36 videos at 4K, Rust averaged only 6.68 FPS at 79.89% CPU. Completing the check does not imply smooth playback.

All GIF trials showed motion. With 36 GIFs, Rust used 5.57% CPU and 239 MiB of private memory. The earlier Rust session used 10.63% CPU. Electron used 4.35% and 641 MiB in this session. Rust transferred about 11.81 frames per GIF per second for 12 FPS sources. Electron did not provide an equivalent counter.

## Test conditions

The [full comparison](../tests/performance/README.md) ran 24 workloads three times per app, for 144 trials. It used the original Electron app at `62998b7` and Rust at `8c466dd`. The Rust executable had SHA-256 `9794b0b0b5a929aaf173366fa5cb15576ec318bdf15a4789340cdd7d078837e4`. Its separate regression benchmark passed 33 trials and the editing checks.

The PC entered sleep during the 16-video 4K case. Windows reported two active displays before this interruption and four later in the session. Background load and display configuration varied. The third Rust trial at this size had a median tile rate of 4.33 FPS. The first two reached 15.06 and 14.94. Treat differences between sessions as observations on this PC. These measurements do not isolate the effect of any single change.

## Full study

Each pair shows **Rust / Electron**. Values are medians of three complete trials. A dash means the metric does not apply or fewer than three valid readings exist. Mean FPS gives equal weight to all videos. Slowest FPS uses the lowest tile rate from each trial. The two apps count frames at different stages. FFmpeg output can contain repeated frames.

CPU and GPU values are percentages. GPU measures the busiest engine. Private memory is in mebibytes. The last two columns give Rust's rate-limited video count and target scale at the end of each run. Both are medians. Scale applies to eligible Windows video surfaces.

| Workload | Complete | Mean FPS | Slowest FPS | CPU | Private MiB | GPU | Limited | Scale % |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 12 photos | 3 / 3 | — / — | — / — | 0.00 / 0.06 | 149.48 / 295.44 | 0.51 / 0.10 | — | — |
| 8 photos + 4 videos at 720p | 3 / 2 | 30.00 / — | 29.90 / — | 2.28 / — | 354.59 / — | 23.43 / — | 0 | 100 |
| 4 videos at 720p | 3 / 3 | 29.95 / 29.98 | 29.80 / 29.98 | 2.60 / 1.41 | 334.19 / 581.16 | 26.77 / 21.15 | 0 | 100 |
| 9 videos at 720p | 3 / 3 | 30.04 / 29.99 | 29.97 / 29.99 | 3.22 / 2.13 | 494.25 / 933.12 | 29.51 / 28.78 | 0 | 100 |
| 16 videos at 720p | 3 / 3 | 29.97 / 29.97 | 29.93 / 29.97 | 4.72 / 3.16 | 727.03 / 1363.38 | 50.32 / 49.57 | 0 | 100 |
| 25 videos at 720p | 3 / 3 | 30.00 / 30.02 | 29.93 / 30.02 | 6.11 / 4.48 | 1020.49 / 1893.08 | 78.11 / 76.58 | 0 | 100 |
| 36 videos at 720p | 3 / 3 | 25.43 / 26.82 | 15.09 / 25.25 | 14.72 / 6.18 | 1454.38 / 1703.11 | 78.42 / 99.42 | 11 | 100 |
| 4 videos at 1080p | 3 / 3 | 30.03 / 29.90 | 29.97 / 29.90 | 2.68 / 1.29 | 481.98 / 810.93 | 30.47 / 29.90 | 0 | 100 |
| 9 videos at 1080p | 3 / 3 | 29.98 / 29.92 | 29.90 / 29.92 | 3.51 / 2.29 | 722.61 / 1522.58 | 51.43 / 49.82 | 0 | 100 |
| 16 videos at 1080p | 3 / 3 | 29.94 / 29.94 | 29.91 / 29.94 | 4.23 / 3.83 | 1074.58 / 2191.49 | 89.73 / 88.95 | 0 | 100 |
| 25 videos at 1080p | 3 / 3 | 21.93 / 19.16 | 14.13 / 11.85 | 18.27 / 4.90 | 1663.44 / 3342.87 | 92.58 / 99.30 | 9 | 75 |
| 36 videos at 1080p | 3 / 1 | 18.34 / — | 13.87 / — | 34.44 / — | 2199.62 / — | 92.60 / — | 20 | 75 |
| 4 videos at 4K | 3 / 3 | 30.00 / 30.15 | 29.88 / 30.15 | 2.30 / 1.64 | 919.22 / 1370.84 | 78.69 / 77.37 | 0 | 100 |
| 9 videos at 4K | 3 / 3 | 21.71 / 7.10 | 15.06 / 5.93 | 29.97 / 1.35 | 1753.62 / 2749.51 | 80.89 / 88.26 | 5 | 100 |
| 16 videos at 4K | 3 / 0 | 18.45 / — | 12.84 / — | 76.73 / — | 2725.17 / — | 82.84 / — | 12 | 100 |
| 25 videos at 4K | 3 / 0 | 10.60 / — | 4.75 / — | 74.41 / — | 3657.94 / — | 81.70 / — | 21 | 100 |
| 36 videos at 4K | 3 / 0 | 6.68 / — | 3.46 / — | 79.89 / — | 4900.82 / — | 63.12 / — | 32 | 100 |
| 4 GIFs | 3 / 3 | — / — | — / — | 0.77 / 0.55 | 120.92 / 340.15 | 7.93 / 3.46 | — | — |
| 9 GIFs | 3 / 3 | — / — | — / — | 2.13 / 0.58 | 140.99 / 473.91 | 8.52 / 3.68 | — | — |
| 16 GIFs | 3 / 3 | — / — | — / — | 2.90 / 2.08 | 163.11 / 600.89 | 9.67 / 5.86 | — | — |
| 25 GIFs | 3 / 3 | — / — | — / — | 4.44 / 2.77 | 200.49 / 621.50 | 10.56 / 6.30 | — | — |
| 36 GIFs | 3 / 3 | — / — | — / — | 5.57 / 4.35 | 239.28 / 640.76 | 11.93 / 10.49 | — | — |
| Two displays, 4 videos at 720p | 0 / 3 | — / 29.89 | — / 29.89 | — / 2.16 | — / 754.85 | — / 26.88 | — | — |
| 5 minutes, 4 videos at 1080p | 3 / 3 | 29.35 / 30.00 | 29.34 / 30.00 | 2.06 / 1.28 | 498.28 / 824.93 | 34.63 / 30.30 | 0 | 100 |

### Incomplete trials and sustained playback

Rust completed 69 of 72 trials. Its three mirror trials failed because the output used the primary window's 125% scaling on a 100% display. A 1536 × 864 window did not cover the 1920 × 1080 monitor. The separate verification below covers the fix.

Electron completed 60 of 72 trials. One mixed grid exited while loading. Seven video trials had incomplete playback traces. One grid timed out. Memory safeguards stopped two trials and the disk reserve stopped one. The table excludes medians for incomplete sets.

During five minutes with four 1080p videos, Rust averaged 29.35 FPS and Electron averaged 30.00 FPS. Rust used 2.06% CPU and 498 MiB. Electron used 1.28% CPU and 825 MiB. The median change in private memory was +11.06 MiB for Rust and +9.29 MiB for Electron. This test cannot establish a memory leak. Windows provided no usable power readings.

## Mixed scaling fix and follow-up

The corrected build uses the output window's display scale for both position and size. It also checks the actual window bounds after the display scale changes. Its executable had SHA-256 `600023fca4829323e0288c86a01e6f82d7783bdc0283801bf07a230d2cd0089b`. All 18 Rust tests passed. The desktop test verified five consecutive position and size readings on each external display in turn. Each output filled 1920 × 1080 pixels. The three top left coordinates were (−1920, 3), (1920, 13) and (0, 1080). The main display used 125% scaling and each external display used 100%.

The corrected build passed all 33 regression trials and the editing checks. The user approved a separate check of the mirror case with three repetitions per app. This follow-up did not repeat the other 23 workloads.

| Four 720p videos on two screens | Trials | Median FPS per video | CPU | GPU | Private memory |
| --- | ---: | ---: | ---: | ---: | ---: |
| Rust | 3/3 | 29.59 | 7.33% | 55.01% | 405.57 MiB |
| Electron | 3/3 | 29.99 | 2.58% | 27.55% | 729.95 MiB |

Desktop Duplication detected motion in all four output tiles across all five frame comparisons in each trial. The main window also changed. The older window capture method still reported no motion for all three Rust outputs. The placement check covers the three external screens individually. The timed mirror case uses one external screen at a time.
