# Development and testing

## Build on Windows

Install Git and a current Node.js LTS release with npm. In PowerShell, run the following commands.

```powershell
git clone https://github.com/LouisVA/Multi-Display.git
Set-Location Multi-Display
npm ci
npm run dist
```

Open the `dist` folder and run the Windows setup executable. For development, run `npm start` after `npm ci` to launch the app directly.

## Layout and media loading

The smart masonry mode aims to minimize cropping by matching the visible media set to a full-frame masonry partition.
It calculates the layout in a background worker so the controls can remain responsive.

The app loads visible media first. It does not wait for dimensions from the whole folder.
It runs at most four metadata probes at once and releases video resources when a tile changes.
It caches up to 2,000 media dimensions between sessions. The saved cache has a text size limit.
File size or modification time changes invalidate cached dimensions. Failed probes are not saved.

## Tests

Run `npm test` to check layout scoring and grid coverage against cases from the original app.
Run `npm run benchmark` for the complete app benchmark. It runs eleven cases three times each:

- Show the first grid in a folder with 1,000 images.
- Limit concurrent metadata probes.
- Calculate a Smart layout while the interface event loop continues.
- Cancel old layout work after a grid change.
- Release video sources after rotation and grid removal.
- Reuse cached dimensions, invalidate changed files, and handle failed or stalled probes.
- Check tile locking and swapping, ignored media, saved layout geometry, missing locked media, UI prompts, and preset storage.
- Check Ctrl-click tile merging, partial selections, valid and invalid shapes, released media, locks, and saved merged layouts.
- Check Smart Grid optimization quality, identity preservation, Undo, and optimized preset save/load.
- Check saved-layout deletion, confirmation and cancel behavior, clean and dirty draft handling, folder isolation, and the empty-list state.
- Show a grid on a second display. Check playback, merged tiles, media rotation, and cleanup when the display disconnects. On Windows, check that the Cast button starts and stops the grid after a receiver is selected.

The benchmark also checks swaps, Explorer file drops, nested merge restoration, rotation rules, favourites and audio focus. It runs a separate editing check in a fresh renderer. It covers gap and resize stability, pausing during transitions, file choice, crop history, splitting, undo and redo, resized composition persistence, template scope, canvas export, video settings and restoring the last ignored file.

The display test can simulate a second screen and mocks the wireless connection. Test with a real Miracast receiver to verify pairing.

The benchmark uses the installed Electron runtime and a small local video fixture.
It has no paid model calls or AI scoring tiers. It allows 32 MiB for temporary files.
It requires 10 GiB of free disk space after that allowance. An explicitly agreed exception can be set with
`MULTI_DISPLAY_BENCHMARK_MIN_FREE_GIB`. Results are saved in `out/benchmark-results.json`.
