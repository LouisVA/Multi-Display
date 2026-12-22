# Multi-Display

Arrange local photos and videos in a single window. Keep a favourite file in place, let the other tiles rotate, or show the live grid on a second screen.

![A tall tile on the left and two smaller tiles on the right, with the hover toolbar visible](docs/grid.png)

## Get started on Windows

If you have the Windows installer, double-click the setup executable and launch **Multi-Display** from Start. The installer includes Electron. To build an installer from this repository, follow the [Windows build instructions](docs/development.md#build-on-windows).

1. Select **Open media folder** and choose a folder containing photos or videos.
2. Hover over a tile to reveal **Previous**, **Next** and **•••**. Open **•••** to choose a specific file, change the crop or adjust rotation.
3. Press **S** for Settings. Choose **Layout** to change the grid, **Playback** to control rotation and sound, or **Saved** to keep a composition.

**Want sound?** New videos start muted. Hover over a playing video and choose **••• → Video controls → Unmute**. If the video has an audio track, you should now hear it. By default, unmuting one video mutes the others. When a new file rotates in, it starts muted again. To allow several videos to play sound together, turn off **Playback → Rotation & sound → One audible video at a time**.

## Mouse and keyboard controls

| Action | How |
| --- | --- |
| Open tile options | Hover and click **•••**, or focus a tile with **Tab** and press **M**. |
| Lock or unlock | Right-click a tile or press **Enter** on a focused tile. Locked files stay put and locked videos loop. |
| Browse | Use the hover arrows, **← / →** or **Shift + scroll**. Each tile remembers up to 50 earlier files. |
| Zoom and pan | Scroll to zoom at the pointer. Left-drag the picture to reposition it. Changing the framing locks the file. |
| Reset framing | Middle-click the picture or select **Crop & position → Reset framing**. |
| Spotlight | Double-click to see the full file. Double-click again or press **Esc** to return. |
| Swap two files | Hold **Shift** and left-drag onto another tile. Release when the destination lights up. Alternatively, select **••• → Swap with…** and click the destination. |
| Resize tiles | Hover over the line between tiles until it highlights, then left-drag the line. Hold **Alt** to bypass snapping. |
| Merge tiles | **Ctrl-click** the tile to keep, then click adjoining tiles until they form a rectangle. |
| Restore a merge | Select **••• → Restore original tiles** to undo one level of merging. |
| Split a tile | Select **••• → Arrange tile** and choose side by side or top and bottom. The first tile keeps its file. |
| Cancel | Press **Esc** to cancel a pending swap or merge. |
| Undo or redo | **Ctrl+Z / Ctrl+Y** or the Settings buttons. The last 40 edits are kept. Automatic rotations do not count as edits. |
| Control the window | **S** opens Settings, **Space** pauses or resumes all playback, **F** toggles fullscreen and **?** opens the gesture guide. |

## Arrange the grid

**Drag the picture to move its contents. Drag its edge to change the tile size.** In the example above, dragging the vertical line to the right widens the sunset and narrows both pictures on the right. Dragging the horizontal line changes only the two pictures on the right.

- **Layout → Snap dividers into alignment** is optional. When resizing, a divider snaps into place within 7 pixels of another edge or a half, third or quarter of the grid. Hold Alt to bypass snapping.
- Hold Ctrl to see merge options. After choosing the first tile, hovering a neighbour previews the combined area. **… → Restore original tiles** restores the original files, crops, locks and internal divisions inside the current bounds, one merge at a time. Other edits stay in place. The command appears when the restored group fits the 48-tile limit.

To merge a wide tile above two smaller ones, Ctrl-click the wide tile and then click each lower tile. Dashed outlines show which tiles are still needed. After merging, you can restore the group from the tile menu, even after resizing it.

![Tile menu showing Swap with, Restore original tiles and Arrange tile](docs/tile-menu.png)

Choose **Uniform** for equal slots, **Masonry** for varied sizes or **Smart masonry** to fit the grid to the shapes of the files. **Visible Slots** supports up to 48 tiles. Changing the slot count or grid mode starts a new layout. Changing the gap or resizing the window preserves merged spans.

**Optimize Current Grid** rearranges the visible files to reduce cropping. It keeps locks and supports merged layouts. Use Undo to return to the previous arrangement. For masonry layouts, choose **Keep Grid** or **Redraw Grid** to control how the layout changes during rotation.

## Choose files and folders

**Source folders** adds up to 16 folders to one window. The first folder owns the saved layouts. Watching is enabled by default. Added files enter the rotation pool, and missing locked files keep their places. Turn on **Source folders → Include subfolders** to scan and watch nested folders. It starts off. Links and junctions are skipped.

- **••• → Choose media** lets you search for a file and click its thumbnail or drag it to another tile. The chosen file locks in place. Changing **Rotate this tile from** assigns a source folder and unlocks that tile.
- Drop photos or videos from Explorer onto a tile. The first file goes to that tile, then any additional files fill unlocked tiles in order. Only the files you drop are added. Ctrl+Z reverses the drop. **Show in Explorer** locates the original.
- In **Choose media**, use the size slider, search, sort and filters to narrow the results. Hover a video for a muted preview. Star files here or in the tile menu. Favourites are stored locally by file path.
- **… → Rotation** controls what a tile shows automatically. Choose photos, videos or both, a shape, and whether to show only favourites. A type set on the tile overrides the grid type. Source, favourites and video limit restrictions still apply. Locked tiles retain their file until unlocked.
- Set **Change every** to a number of seconds to give a tile its own timer. Shorter videos repeat until the timer expires. Leave it blank for the usual photo timer and video end behaviour. Static mode, lock, pause and timed section loops take priority.
- Choose **••• → Ignore media** to remove a file from rotation. Restore it in **Saved** or press **Ctrl+Z**.

### Crop memory

Crops are independent by default. **Crop & position → Remember crops in this tile** saves up to 50 file framings for this tile. Turning it off leaves the current view alone and stops reapplying crops. Middle-click or choose **Reset framing** to clear the current file’s crop. **Forget saved crops in this tile** clears the list without changing the displayed frame. Ctrl+Z undoes these edits.

## Playback and output

**••• → Video controls** offers pause, mute, seek, speed and a timed loop. A section loop keeps the video on its tile until cleared.

**Shuffle unlocked** changes files without moving the tiles. It leaves locked tiles alone and works even when playback is paused. Ctrl+Z undoes the entire shuffle.

Under **Playback → Rotation & sound**, holding a tile during hover and limiting sound to one video are on by default. The hover hold ends when the pointer leaves or controls fade. Videos keep playing while held. Favourites-only rotation and random video starts are optional. Random starts apply to newly loaded clips longer than ten seconds, with at least five seconds remaining. Exact saved positions and section loops take priority.

- **Static** keeps each file in place and loops videos.
- **Slideshow** staggers photo changes. By default, unlocked videos rotate when they end. Choosing Loop can gradually fill a mixed grid with videos.
- **Dynamic** switches to Smart and animates changes on rotation. Manual layouts stay fixed. Reselect Dynamic after switching modes to allow the grid to rearrange again.
- **Balance photos and videos** sets the desired number of videos, the maximum and the preference for similar shapes. Locked and manually chosen files take precedence. Target counts depend on available files. The shuffled pool prefers unseen eligible files and avoids visible duplicates when possible.

In **Playback → Displays & export**, move this window to a display or open an independent copy. The copy starts with the same files, positions and playback settings. PNG export and live, silent WebM recording use the grid aspect ratio at widths of 1920, 2560 or 3840 pixels. Recording stops after 60 seconds or when you press Stop. Controls and lock badges stay out of the export.

### Mirror the live grid

Use **Settings → Playback → Show Grid on Display** for a connected display. The second screen follows your edits and stays muted. Use **New window** instead if you want to edit the two grids independently.

### Show the grid on a wireless display

1. Enable Miracast on the TV or projector.
2. Click **Cast** in Multi-Display.
3. Select your TV or projector in the Windows picker.

Multi-Display opens the live grid full-screen when Windows connects. The controls stay in the original window. Click **Stop Cast** to end the session.

## Saving and resuming

Open **Saved** to browse previews and choose what to keep.

- **Layout and locked files** keeps settings, geometry, sources, locked files, rotation rules, remembered crops, merge history and the ignored list. Unlocked tiles draw from the current pool.
- **Exact composition** also captures the unlocked files, framing, pause state, video positions, speed, mute and loop settings. Playback continues when a playing composition opens. Pause before saving to return to a specific frame.
- **Template for any folder** shares geometry and grid settings across folders without storing file choices or ignored files.

**Remember for next launch** stores the main window locally. A clean close or saving on exit also updates it. Use **Resume last session** on the welcome screen. Saved layouts reference the originals on disk. They do not copy the files.

Choose **Save New** for a separate layout or **Overwrite** to update the selected one. Deleting a saved layout leaves the current grid intact.

## Development

See [Development and testing](docs/development.md) for setup, packaging, layout internals and benchmarks.
