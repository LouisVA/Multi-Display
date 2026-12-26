# Multi-Display

Arrange photos, animated GIFs and videos from local folders in one window. Lock a favourite file, rotate the other tiles, or mirror the live grid on a second Windows display.

The desktop application and interface use Rust and egui. Both Windows x64 packages include FFmpeg for video, sound and recording. The app reads JPEG, PNG, BMP, GIF and WebP images directly. You do not need to install codecs or change your Windows settings.

## Start on Windows

1. Run `Multi-Display-Rust-Setup.exe` and open **Multi-Display Rust** from Start. For portable use, extract all of `Multi-Display-Rust-Portable.zip`. Keep the `ffmpeg` folder next to `multi-display.exe` when you move the app.
2. Select **Open media folder**, drop local files on the window or select **Open Electron layout**.
3. Move the pointer to see the tile controls. Select **•••** to edit a tile.
4. Press **S** to open Settings.

## Edit the grid

| Action | Control |
| --- | --- |
| Lock or unlock a file | Right-click the tile. You can also select a tile with Tab and press Enter. |
| Browse | Use the hover arrows, arrow keys or Shift + scroll. Each tile remembers up to 50 earlier files. |
| Display history | Point to a tile and press **H**. Select a recent file to show it in that tile and lock it. |
| Open tile options | Select **•••** or press **M**. |
| Choose a file | Open **Choose media**. Search, filter or sort. Click a thumbnail to lock it in place. Drag it to assign it to another tile. Right-click a thumbnail to mark a favourite. |
| Zoom and pan | Scroll to zoom at the pointer. Drag the image to move it. Middle-click to reset the framing. |
| Spotlight | Double-click a tile. Press Esc to return. Hidden videos pause unless another display or a recording needs them. |
| Performance | Press F3 to show or hide performance readings. You can also use **Settings → Playback → Performance overlay**. |
| Swap | Shift-drag to another tile or select **Swap with…** and click the destination. |
| Resize | Drag a highlighted divider. Enable snapping in **Layout**. Hold Alt to bypass it. |
| Merge | Ctrl-click the tile to keep. Click adjoining tiles until the selection forms a rectangle. Press Esc to cancel. |
| Restore a merge | Select **Restore original tiles** in the tile menu. |
| Split | Select **Side by side** or **Top and bottom**. |
| Undo and redo | Press Ctrl+Z or Ctrl+Y. History keeps 40 edits. |
| Pause or resume | Press Space. |
| Fullscreen | Press F. |
| Help | Press **?**. |

New folders and files dropped into an empty window start with **Smart** and **Crop**. Smart Grid adjusts the tile shapes when the app reads the media dimensions. Opening a saved layout, session or workspace restores its own grid mode and framing.

**Layout** supports up to 48 tiles. **Uniform** uses equal slots. **Masonry** varies tile sizes. **Smart** uses file dimensions to reduce cropping. **Optimize current grid** keeps the files and locks. Use Undo to restore the previous arrangement.

Automatic Smart Grid checks the layout after you finish resizing the window or changing the gap. It keeps the current layout when moving tiles would show very little extra content. It can also adjust a divider without moving the files to different parts of the grid. Manual layouts keep their divider positions.

Add up to 16 source folders. Select **Include subfolders** to scan nested folders. Folder watching starts on. Missing locked files keep their places. Drop files from Explorer onto a tile to assign them in order. Additional files use unlocked tiles.

Use **Crop and position** to select Crop or Fit and adjust the framing. Enable **Remember crops in this tile** to store up to 50 framings for that tile. Use **Rotation** to set a source folder, media type, shape, favourites filter or time interval. Use **Ignore media** to exclude a file. Restore it in **Saved**.

## Mix folders and find recent files

1. Open **Settings → Layout**.
2. Select **Add folder** to add a second folder.
3. Select **Mix folders by weight**.
4. Set a weight from 1 to 10 for each folder. Equal weights give each folder the same number of turns over time. For example, give photos a weight of 3 and videos a weight of 1 for about three photo selections per video selection.
5. Select **Shuffle unlocked tiles now** to apply the mix immediately. You can also wait for the next rotation.

The app avoids visible files when other files qualify. Tile rules, the video limit and the video target take priority over the mix. A tile with its own source folder uses that folder. If folders overlap, the most specific folder gets the turn. Dropped files outside all folders share a weight of 1. Layouts and exact saves keep the weights. Templates start with equal weights.

**Smart shuffle** is on by default in **Settings → Playback**. It prefers unseen files, then files shown least recently. It remembers the order when a folder refreshes. Turn it off to use the previous shuffle cycle.

**Settings → History** shows up to 100 distinct files from this grid, most recent first. Select a destination tile before you select a file. Use **Ctrl+Z** to undo the assignment. **Clear** empties the list and keeps the grid unchanged. Each window keeps its own list in memory. Opening another grid or closing the window clears the list.

## Set up multiple screens

1. Select **Extend** in Windows display settings.
2. Open a media folder in Multi-Display.
3. Press **S** and select **Screens**.
4. Choose **Different grids** for independent layouts. Use **Mirror both** to repeat one grid or **Span both** for one wide grid.
5. Select **Start outputs**.

### Stop outputs

1. Move the pointer on any output screen.
2. Select the red **Stop outputs** button at the top right.

The button also stays at the top of every Settings tab while outputs run. It stops all outputs and returns you to **Settings → Screens**. Your grids stay loaded. **Hide settings** keeps the outputs running.

If Settings is open, press **Esc** to hide it. With Settings closed, press **Esc** or double-click an output to stop all outputs.

[View the exit controls](docs/stop-outputs.png)

### Choose a layout for each screen

1. Press **S** on the screen you want to change. You can also move the pointer and click **Settings** at the top right.
2. Check the highlighted screen at the top of the panel. Select another screen to edit it from the same window.
3. In **Saved**, select a layout from **This folder** or **Electron layouts**.
4. In **Layout**, select **Crop** or **Fit**. You can also change the grid mode, tile count and spacing.
5. Repeat for the other screen. **Playback**, **History**, **Open folder…**, **Undo** and **Redo** also use the selected grid.
6. To keep the complete setup, return to **Screens**. Enter a workspace name and select **Save workspace**.

[View the screen options](docs/settings-screens.png) · [View the grid selector](docs/settings-grids.png)

For example, the primary screen can have eight tiles with **Smart** and **Crop**. The right screen can have four tiles with **Uniform** and **Fit**. If the panel says **Both · Span** or **Both · Mirror**, select **Different grids** to edit each screen independently. You can switch these modes while both outputs are running.

**Pause this grid** affects the selected grid. Use **Pause all**, **Resume all** and **Shuffle all** in **Screens** for all grids. Press **S** to hide Settings.

### Display assignments and workspaces

For a custom setup, stop the outputs. Open **Display assignments** on a two-screen setup. With three or more displays, the roles appear directly in **Screens**.

| Role | What appears on the screen |
| --- | --- |
| Off | No output window. Use this screen for the controls. |
| Mirror | The main grid. |
| Separate | An independent grid. It starts as a muted copy of the main grid. |
| Span | One part of the main grid. Select at least two screens. Windows display positions determine the visible areas. |

Select **Open a workspace** on the welcome screen or in **Screens** to restore your saved grids. If a display disconnects or moves, the app stops the outputs. Reconnect the display or move its assignment to a free screen. Select **Update workspace** to save changes.

You can change timing and frame compensation during playback.

- **Rotate grids together** changes unlocked tiles on a shared timer of 3 to 120 seconds. It overrides individual rotation times in Slideshow and Dynamic modes. **Pause all** stops the timer. Static grids, locked tiles and video sections keep their content. Independent videos keep their own playback speeds. Mirror and Span share the main grid's video frames.
- **Monitor frame compensation** hides part of the picture behind the borders between displays in a span. Enter the combined width of two adjoining borders in physical pixels under **Column gap (px)**. Use **Row gap (px)** for stacked screens. Leave both at zero for continuous output.
- **Start this saved workspace when the app opens** uses the saved copy on the next normal launch. It does not change Windows startup settings. Press **Esc** to stop the outputs. Select **Turn off automatic start** in **Screens** to clear this setting.

To open one workspace from a Windows shortcut, append `--workspace "Desk"` to the executable path. Replace `Desk` with the workspace name. A folder argument or a named workspace takes priority over automatic start. If a display is missing, the app leaves the outputs off.

## Playback and output

Use **Settings → Playback → Crossfade** to blend photos, GIFs and videos during rotation, shuffle and browsing. The default is 400 milliseconds. Set it to 0 for an immediate change or increase it to 1,500 milliseconds for a slower fade.

The last frame stays visible while the next file loads, for up to five seconds. Press **Space** to pause a fade. Browsing while paused shows the selected file directly. The mirror, PNG captures and WebM recordings use the same fade timing. The fade affects the picture only.

On Windows, the app uses the graphics processor for compatible videos when the driver supports sharing Direct3D 11 textures with OpenGL. If Windows cannot play a file this way, the app automatically uses the bundled FFmpeg tools. The grid slows its refresh rate when the tiles are still or paused.

The app sizes video frames for each tile. It accounts for zoom, display scaling and larger mirrored or recorded output. Some codecs still decode the full source frame before scaling it. After you resize a tile, the app waits briefly for the new size to settle.

### Playback on large grids

The app reserves Windows video players for up to 25 tiles per window. It also limits the combined source size to the equivalent of sixteen 1080p videos. This allows four 4K videos. Additional videos use FFmpeg at up to 15 frames per second. Their longest edge normally stays at or below 480 pixels. These tiles can use more CPU. When a slot opens, the app can return a video to Windows playback.

If the graphics processor stays busy, the app reduces the size of the Windows video frames in steps. It restores detail after the load falls. Spotlight, zoomed tiles and recording keep their requested dimensions. Press F3 to check the scale and the number of rate-limited videos.

### Preload the next tile and cache smaller videos

Both options are on by default in **Settings → Playback**. You can turn them off separately.

- **Preload upcoming tiles** prepares one file up to two seconds before the next tile changes. It loads a photo, the first GIF frame or a video preview. If you use random video starts, it only reads the video details. Preloading does not add a file to the tile history.
- **Cache smaller videos for large grids** creates a smaller video copy, called a proxy. The app uses it for a rate-limited tile if the source is larger than 1,280 pixels on its longest edge. The first conversion uses extra CPU. The app continues to play the original while it creates the copy. Spotlight, zoom and recording use the original. Audio always comes from the original.

The app creates one copy at a time. It skips videos longer than 30 minutes. The cache holds up to 1 GiB of silent video copies. They stay on this PC when you close the app or turn off the setting. To remove them, close all Multi-Display windows and delete the `proxies` folder in `%LOCALAPPDATA%\Multi-Display-Rust`. This leaves your source files and saved grids intact.

If an FFmpeg reader stops unexpectedly, the app keeps the last frame on screen and tries to resume from the original file. After two restarts in quick succession, it reports the error if playback fails again.

### Read the performance overlay

For a workspace, the tile counts describe the main grid. Separate grids have their own players. Their work also uses processor time and memory in the same app.

The overlay appears only in the control window. It updates about once a second. Use **F3** to hide it. Automatic scaling can still use the counters when two or more Windows players are active.

- **CPU** gives the percentage of total processor capacity used by this window and its video helpers. **GPU** shows their busiest graphics engine. The memory reading is private memory in mebibytes (MiB).
- **Hz** is the display refresh target. **FPS** shows interface updates per second and average video frames transferred per second. Paused tiles can lower the average. Suspended tiles do not count.
- **D3D11** counts Windows playback sessions that use Direct3D 11 textures. **FFmpeg** counts software players. **Suspended** counts players that Spotlight has paused.
- **Video copies** counts tiles that play a proxy. **Creating…** means the app is converting a video. The CPU and memory readings include that encoder.
- **Grid scale** gives the target size of each eligible video frame as a percentage of its usual width and height. The count beside it shows how many videos have a 15 FPS limit.
- **Drops / sample** counts dropped frames reported by Windows during the latest interval. A dash means no reading is available. The counters cannot verify that the monitor displayed every transferred frame.

### Playback controls

GIFs play in the grid and on the mirrored display. Press Space to pause or resume the grid. Gallery thumbnails stay still. PNG captures the current frame. WebM records the animation.

**Static** keeps the current files. **Slideshow** changes unlocked files. **Dynamic** also rearranges automatic grids. **Shuffle unlocked** works while paused.

Videos start muted. Open **Video controls** and clear **Muted** for sound. You can pause, seek, set the speed or set a loop start and end. The default audio setting allows one audible video.

Go to **Screens → Cast and single-screen controls** to select **Move here**, **New window**, or **Show grid** for a Windows display. The mirror shares the decoded frames and excludes controls. An independent window starts with a copy of the current grid.

To connect a wireless display, select **Cast** and choose a receiver in the Windows picker. Windows may switch to an extended desktop. Select **Stop showing grid** to disconnect the receiver that the app connected.

Choose an export width of 1920, 2560 or 3840 pixels. **Save PNG** captures the grid. **Record WebM** records silent video for up to 60 seconds. Exports use the frames available to the viewer. Source resolution, tile count and computer speed can affect output quality.

## Save and resume

[View the saved layouts panel](docs/settings-saved.png)

In **Saved**, select a layout to load it. Hover over it for a preview. The newest saves appear first. Each row shows the local save time, tile count and framing. An unnamed layout uses its timestamp as the title. Older Rust saves without a timestamp show **Date unavailable** when the original date cannot be recovered.

Choose **Open Electron layout** on the welcome screen or **Saved → Electron layouts** while a grid is open. Search by date, name or folder. You can open a layout from another folder without first opening the folder. Select **Save new** to make a Rust copy. Electron files stay unchanged.

In **Layout → Framing**, **Crop** fills each tile and **Fit** shows the entire picture at normal zoom. A saved tile can override this setting. Select **Use grid framing** to remove individual Fit and Crop choices while keeping each tile's zoom and position. Use **Reset framing** in the tile menu to clear those adjustments too. A wider screen or a span changes the shape of the tiles.

Choose a save mode before you select **Save new** or **Overwrite**.

- **Layout** keeps settings, sources, geometry and locked files.
- **Exact** also keeps unlocked files, crops, video positions and playback settings.
- **Template** shares the arrangement across folders without file choices.

The first folder owns the saved layouts. Two grids that use the same folder can open the same layouts. Use **Save new** with separate names to keep two versions. The app stores file references. It does not copy your media. Deleting a saved layout leaves the current grid open.

Closing the main window saves its grid for **Resume last session**. Use **Save workspace** to restore independent grids together.

On Windows, Rust data lives in `%LOCALAPPDATA%\Multi-Display-Rust`. If a folder or template list has no Rust save file, the app looks for version 1 layouts under `%APPDATA%\Multi-Display`. The first edit saves the converted list separately. **Electron layouts** still shows the originals. The app does not read the Electron browser database or sync session changes.

See [Development and testing](docs/development.md) for build and benchmark instructions.
