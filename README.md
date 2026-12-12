# Multi-Display

Build a wall of photos and videos from one or more local folders. Open a folder to start. Controls fade after a few seconds of inactivity. Move the pointer to bring them back.

## Editing a tile

Hover a tile to see **Previous**, **Next** and **•••**. Press **?** for the gesture guide. Keyboard users can focus a tile with Tab and open its menu with M.

| Action | How |
| --- | --- |
| Browse | Shift-scroll on the tile, use the arrows or press Left and Right. Each tile remembers up to 50 earlier files. |
| Choose a file | Open **••• → Choose media**. Search and click a thumbnail or drag it to another tile. The chosen file locks in place. |
| Assign a folder | In **Choose media**, change **Rotate this tile from**. Choosing a source unlocks that tile. |
| Reframe | Scroll over a tile to zoom toward the pointer. Left-drag to reposition. **Crop & position** also offers Fill, Fit, sliders and Reset. Changing framing locks the file. |
| Control a video | Open **Video controls** for pause, mute, seek, speed or a timed loop. A section loop keeps the video on its tile until cleared. |
| Spotlight | Double-click a tile to see the full file. Double-click again or press Escape to return. |
| Resize | Drag a highlighted shared edge. At a T junction, each tile touching the longer edge moves with it. |
| Split | Open **Arrange tile** and choose side by side or top and bottom. The first tile keeps its file. The grid supports up to 48 tiles. |
| Undo or redo | Press Ctrl+Z or Ctrl+Y, or use Settings. History keeps the last 40 edits for the current layout. Automatic rotation does not add edits. |

Press S for Settings, Space to pause playback and F for fullscreen. **Source folders** adds up to 16 folders to one window. The first folder owns the saved layouts. Watching is enabled by default. Added files enter the rotation pool, and missing locked files keep their places. Turn on **Source folders → Include subfolders** to scan and watch nested folders. It starts off. Links and junctions are skipped.

### Placing and organizing files

- Drop photos or videos from Explorer onto a tile. The first file goes to that tile, then any additional files fill unlocked tiles in order. Only the files you drop are added. Ctrl+Z reverses the drop. **Show in Explorer** locates the original.
- In **Choose media**, use the size slider, search, sort and filters to narrow the results. Hover a video for a muted preview. Star files here or in the tile menu. Favourites are stored locally by file path.
- **… → Rotation** controls what a tile shows automatically. Choose photos, videos or both, a shape, and whether to show only favourites. A type set on the tile overrides the grid type. Source, favourites and video limit restrictions still apply. Locked tiles retain their file until unlocked.
- Set **Change every** to a number of seconds to give a tile its own timer. Shorter videos repeat until the timer expires. Leave it blank for the usual photo timer and video end behaviour. Static mode, lock, pause and timed section loops take priority.

### Framing and arranging

- Crops are independent by default. **Crop & position → Remember crops in this tile** saves up to 50 file framings for this tile. Turning it off leaves the current view alone and stops reapplying crops. Middle-click or choose **Reset framing** to clear the current file’s crop. **Forget saved crops in this tile** clears the list without changing the displayed frame. Ctrl+Z undoes these edits.
- **Layout → Snap dividers into alignment** is optional. When resizing, a divider within 7 pixels of another edge, a half, third or quarter snaps into place. Hold Alt to bypass snapping.
- Hold Ctrl to see merge options. After choosing the first tile, hovering a neighbour previews the combined area. **… → Restore original tiles** restores the original files, crops, locks and internal divisions inside the current bounds, one merge at a time. Other edits stay in place. The command appears when the restored group fits the 48-tile limit.

## Playback and output

**Shuffle unlocked** changes files without moving the tiles. It leaves locked tiles alone and works even when playback is paused. Ctrl+Z undoes the entire shuffle.

Under **Playback → Rotation & sound**, holding a tile during hover and limiting sound to one video are on by default. The hover hold ends when the pointer leaves or controls fade. Videos keep playing while held. Favourites-only rotation and random video starts are optional. Random starts apply to newly loaded clips longer than ten seconds, with at least five seconds remaining. Exact saved positions and section loops take priority.

- **Static** keeps each file in place and loops videos.
- **Slideshow** staggers photo changes. By default, unlocked videos rotate when they end. Choosing Loop can gradually fill a mixed grid with videos.
- **Dynamic** switches to Smart and animates changes on rotation. Manual layouts stay fixed. Reselect Dynamic after switching modes to allow the grid to rearrange again.
- **Balance photos and videos** sets the desired number of videos, the maximum and the preference for similar shapes. Locked and manually chosen files take precedence. Target counts depend on available files. The shuffled pool prefers unseen eligible files and avoids visible duplicates when possible.

In **Playback → Displays & export**, move this window to a display or open an independent copy. The copy starts with the same files, positions and playback settings. PNG export and live, silent WebM recording use the grid aspect ratio at widths of 1920, 2560 or 3840 pixels. Recording stops after 60 seconds or when you press Stop. Controls and lock badges stay out of the export.

## Saving and resuming

Open **Saved** to browse previews and choose what to keep.

- **Layout and locked files** keeps settings, geometry, sources, locked files, rotation rules, remembered crops, merge history and the ignored list. Unlocked tiles draw from the current pool.
- **Exact composition** also captures the unlocked files, framing, pause state, video positions, speed, mute and loop settings. Playback continues when a playing composition opens. Pause before saving to return to a specific frame.
- **Template for any folder** shares geometry and grid settings across folders without storing file choices or ignored files.

**Remember for next launch** stores the main window locally. A clean close or saving on exit also updates it. Use **Resume last session** on the welcome screen. Saved layouts reference the originals on disk. They do not copy the files.

## Layout settings

The settings panel supports three layout modes:

- Uniform for evenly sized slots.
- Masonry for varied tile sizes.
- Smart masonry for tile spans chosen from each image or video aspect ratio.

Use the Visible Slots slider to control how many items are shown at once in any mode.

The smart masonry mode aims to minimize cropping by matching the visible media set to a full-frame masonry partition.
It calculates the layout in a background worker so the controls can remain responsive.

The app loads visible media first. It does not wait for dimensions from the whole folder.
It runs at most four metadata probes at once and releases video resources when a tile changes.
It caches up to 2,000 media dimensions between sessions. The saved cache has a text size limit.
File size or modification time changes invalidate cached dimensions. Failed probes are not saved.

The settings panel also includes:

- Keep Grid or Redraw Grid on refresh for masonry modes.
- Mixed, Images, or Videos filtering for the current folder.
- Crop or Fit rendering, depending on whether filling the tile or preserving the full media matters more.
- Right-click to lock or unlock a tile. Hold Shift and drag a tile onto another to swap files. The destination lights up before you drop. You can also choose **… → Swap with…** and click another tile. Esc cancels. A locked video loops until you unlock it.
- Ctrl-click the tile to keep. Click adjoining tiles until they form a rectangle. For a wide tile above two small tiles, select the wide tile and then each lower tile. Dashed outlines show what is missing. Esc cancels an unfinished selection. Undo restores the entire group.
- Choose **••• → Ignore media** to remove a file from rotation. Restore it from the gallery in Saved or press Ctrl+Z.
- Saved layouts keep their tile positions and merged spans when you save, pin, swap, filter, change the gap, or resize the window. A new grid mode or slot count starts a new layout.
- Save named layouts for the current folder. Each layout records its settings, tile positions, locked media, and ignored media. Choose Save New or Overwrite. The app asks whether to save, discard, or cancel when you leave unsaved changes. Deleting a saved layout does not change the current grid or create an unsaved edit.
- Optimize Current Grid arranges the visible tiles for less cropping, including frozen or merged layouts. It keeps the current media and locks. Undo restores the previous layout while the visible tiles stay unchanged.

### Show the grid on a wireless display

1. Enable Miracast on the TV or projector.
2. Click **Cast** in Multi-Display.
3. Select your TV or projector in the Windows picker.

Multi-Display opens the live grid full-screen when Windows connects. The controls stay in the original window. Click **Stop Cast** to end the session.

For a display that is already connected, use **Show Grid on Display** in **Settings → Playback**.
Install the development dependencies with `npm ci`. Start the app with `npm start`.

Build an installer with `npm run dist`. The installed app includes Electron and does not need Node.js.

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

The benchmark also runs a separate editing check in a fresh renderer. It covers gap and resize stability, pausing during transitions, file choice, crop history, splitting, undo and redo, resized composition persistence, template scope, canvas export, video settings and restoring the last ignored file.

The benchmark uses the installed Electron runtime and a small local video fixture.
It has no paid model calls or AI scoring tiers. It allows 32 MiB for temporary files.
It requires 10 GiB of free disk space after that allowance. An explicitly agreed exception can be set with
`MULTI_DISPLAY_BENCHMARK_MIN_FREE_GIB`. Results are saved in `out/benchmark-results.json`.
