const { app, BrowserWindow, ipcMain, dialog, screen, shell } = require('electron');
const path = require('path');
const fs = require('fs');
const crypto = require('crypto');
const { pathToFileURL } = require('url');

const presetWrites = new Map();
const windows = new Map();

function createWindow(display, seed) {
  const { setupDisplayWindow } = require('./src/display-window.cjs');
  let closeRequestPending = false;
  let allowWindowClose = false;
  let rendererReady = false;
  const mainWindow = new BrowserWindow({
    ...(display ? { x: display.bounds.x, y: display.bounds.y } : {}),
    autoHideMenuBar: true,
    width: 1280,
    height: 800,
    minWidth: 640,
    minHeight: 480,
    backgroundColor: '#000000',
    webPreferences: {
      preload: path.join(__dirname, 'preload.js'),
      contextIsolation: true,
      nodeIntegration: false,
      allowFileAccessFromFileUrls: true,
      navigateOnDragDrop: false,
    },
  });

  const id = mainWindow.webContents.id;
  // Dropping files must never navigate the window away from the trusted UI.
  mainWindow.webContents.on('will-navigate', event => event.preventDefault());
  mainWindow.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
  const state = { mainWindow, seed, watchers: [], knownMedia: new Set() };
  windows.set(id, state);
  mainWindow.once('closed', () => {
    stopWatching(state);
    windows.delete(id);
  });
  if (display) mainWindow.setBounds(display.bounds);
  state.resolveClose = action => {
    if (!closeRequestPending || !['discard','saved','cancel'].includes(action)) return false;
    closeRequestPending = false;
    if (action !== 'cancel') {
      allowWindowClose = true;
      mainWindow.close();
    }
    return true;
  };
  mainWindow.loadFile(path.join(__dirname, 'src', 'index.html'));
  setupDisplayWindow(mainWindow);
  mainWindow.webContents.once('did-finish-load', () => { rendererReady = true; });
  mainWindow.on('close', (event) => {
    if (allowWindowClose) {
      allowWindowClose = false;
      return;
    }
    event.preventDefault();
    if (closeRequestPending) return;
    if (!rendererReady) {
      closeRequestPending = false;
      allowWindowClose = true;
      mainWindow.close();
      return;
    }
    closeRequestPending = true;
    mainWindow.webContents.send('app-close-request');
  });
}

app.whenReady().then(() => {
  createWindow();

  app.on('activate', () => {
    if (BrowserWindow.getAllWindows().length === 0) createWindow();
  });
});

app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') app.quit();
});

// ── IPC: open folder dialog ──────────────────────────────────────────────────

ipcMain.handle('select-folder', async ({sender}, recursive = false) => {
  const mainWindow = BrowserWindow.fromWebContents(sender);
  const result = await dialog.showOpenDialog(mainWindow, {
    properties: ['openDirectory'],
    title: 'Select Media Folder',
  });
  if (result.canceled || result.filePaths.length === 0) return null;
  const folderPath = result.filePaths[0];
  return { folderPath, files: await getMediaFiles(folderPath, recursive, windows.get(sender.id)) };
});

// ── IPC: re-scan a folder ────────────────────────────────────────────────────

ipcMain.handle('get-media-files', ({sender}, folderPath, recursive = false) => {
  return getMediaFiles(folderPath, recursive, windows.get(sender.id));
});

ipcMain.handle('get-loose-files', ({sender}, paths) => {
  if (!Array.isArray(paths)) return [];
  const files = new Set();
  for (const file of paths) {
    if (validPath(file) && mediaType(file)) files.add(path.normalize(file));
  }
  return describeFiles([...files], null, windows.get(sender.id));
});

ipcMain.handle('show-in-folder', async ({sender}, file) => {
  if (!windows.get(sender.id)?.knownMedia.has(file)) return false;
  try {
    // The item may have disappeared or become a link since the last scan.
    if (!(await fs.promises.lstat(file)).isFile()) return false;
    shell.showItemInFolder(file);
    return true;
  } catch {
    return false;
  }
});

ipcMain.handle('list-presets', async (_event, folderPath) => {
  const file = presetFile(folderPath);
  try {
    const data = JSON.parse(await fs.promises.readFile(file, 'utf8'));
    return validatePresetFile(data).presets;
  } catch (error) {
    if (error.code === 'ENOENT') return [];
    throw new Error('Saved layouts could not be read.');
  }
});

ipcMain.handle('save-preset', async (_event, folderPath, title, snapshot, presetId = null) => {
  const validSnapshot = validateSnapshot(snapshot);
  const cleanTitle = typeof title === 'string' ? title.trim().slice(0, 80) : '';
  return updatePresets(folderPath, (data) => {
    const now = new Date().toISOString();
    let preset = presetId ? data.presets.find((item) => item.id === presetId) : null;
    if (presetId && !preset) throw new Error('The selected saved layout no longer exists.');
    if (preset) {
      preset.title = cleanTitle || preset.title;
      preset.updatedAt = now;
      preset.snapshot = validSnapshot;
    } else {
      if (data.presets.length >= 200) throw new Error('This folder already has 200 saved layouts.');
      preset = {
        id: crypto.randomUUID(),
        title: cleanTitle,
        createdAt: now,
        updatedAt: now,
        snapshot: validSnapshot,
      };
      data.presets.push(preset);
    }
    return preset;
  });
});

ipcMain.handle('delete-preset', async (_event, folderPath, presetId) => {
  if (typeof presetId !== 'string' || !presetId.trim() || presetId.length > 80) {
    throw new Error('A valid saved layout is required.');
  }
  return updatePresets(folderPath, (data) => {
    const index = data.presets.findIndex((preset) => preset.id === presetId);
    if (index < 0) throw new Error('The selected saved layout no longer exists.');
    data.presets.splice(index, 1);
    return presetId;
  });
});

ipcMain.handle('resolve-close', async ({sender}, action) => {
  return windows.get(sender.id)?.resolveClose(action) ?? false;
});

function stopWatching(state) {
  clearTimeout(state.timer);
  for (const watcher of state.watchers) watcher.close();
  state.watchers = [];
}

ipcMain.handle('watch-sources', ({sender}, folders, recursive = false) => {
  const state = windows.get(sender.id);
  if (!state || !Array.isArray(folders) || folders.length > 16) return [];
  stopWatching(state);
  const unavailable = [];
  for (const folder of new Set(folders)) {
    const changed = () => {
      clearTimeout(state.timer);
      state.timer = setTimeout(() => {
        if (!sender.isDestroyed()) sender.send('sources-changed');
      }, 700);
    };
    try {
      if (!validPath(folder)) throw new Error();
      const watcher = fs.watch(folder, { recursive: recursive === true }, changed);
      watcher.on('error', () => { watcher.close(); changed(); });
      state.watchers.push(watcher);
    } catch { unavailable.push(folder); }
  }
  return unavailable;
});

function availableDisplays(sender) {
  const displays = screen.getAllDisplays();
  // During hot-plug or remote desktop initialization Electron can report no screens.
  if (displays.length) return displays;
  return [{id:-1,label:'Current window',bounds:BrowserWindow.fromWebContents(sender).getBounds()}];
}
ipcMain.handle('list-screens', ({sender}) => availableDisplays(sender).map(({id,label,bounds}) =>
  ({id,label,width:bounds.width,height:bounds.height})));
ipcMain.handle('display-seed', ({sender}) => {
  const state = windows.get(sender.id);
  const seed = state.seed;
  state.seed = null;
  return seed || null;
});
ipcMain.handle('show-on-screen', ({sender}, id, copy, snapshot) => {
  const display = availableDisplays(sender).find(item => item.id === id);
  if (!display) throw new Error('Display is no longer connected.');
  if (copy) createWindow(display, validateSnapshot(snapshot));
  else {
    const win = BrowserWindow.fromWebContents(sender);
    if (win.isFullScreen()) win.setFullScreen(false);
    if (win.isMaximized()) win.unmaximize();
    win.setBounds(display.bounds);
  }
});
ipcMain.handle('save-render', async ({sender}, extension, data) => {
  if (!['png','webm'].includes(extension) || !(data instanceof Uint8Array) || data.length > 512 * 1024 ** 2)
    throw new Error('Invalid export or file larger than 512 MiB.');
  const result = await dialog.showSaveDialog(BrowserWindow.fromWebContents(sender), {
    defaultPath: 'Multi-Display.' + extension, filters: [{name: extension.toUpperCase(), extensions: [extension]}],
  });
  if (result.canceled) return false;
  const file = result.filePath;
  if (path.extname(file).toLowerCase() !== '.' + extension) throw new Error('Choose a .' + extension + ' file.');
  await fs.promises.writeFile(file, data);
  return true;
});


// ── Helpers ──────────────────────────────────────────────────────────────────

const IMAGE_EXTENSIONS = new Set([
  '.jpg', '.jpeg', '.png', '.gif', '.webp', '.bmp', '.avif',
]);
const VIDEO_EXTENSIONS = new Set([
  '.mp4', '.webm', '.mov', '.avi', '.mkv', '.m4v', '.ogv',
]);

function updatePresets(folderPath, update) {
  const file = presetFile(folderPath);
  const previous = presetWrites.get(file) || Promise.resolve();
  const pending = previous.catch(() => {}).then(async () => {
    let data = { version: 1, presets: [] };
    try {
      data = validatePresetFile(JSON.parse(await fs.promises.readFile(file, 'utf8')));
    } catch (error) {
      if (error.code !== 'ENOENT') throw new Error('Saved layouts could not be read.');
    }
    const result = update(data);
    await writeJsonAtomically(file, data);
    return result;
  });
  presetWrites.set(file, pending);
  const release = () => {
    if (presetWrites.get(file) === pending) presetWrites.delete(file);
  };
  pending.then(release, release);
  return pending;
}

function presetFile(folderPath) {
  if (folderPath === '@templates') return path.join(app.getPath('userData'), 'templates.json');
  if (typeof folderPath !== 'string' || !path.isAbsolute(folderPath)) {
    throw new Error('A valid folder is required.');
  }
  const normalized = process.platform === 'win32'
    ? path.normalize(folderPath).toLowerCase()
    : path.normalize(folderPath);
  const key = crypto.createHash('sha256').update(normalized).digest('hex');
  return path.join(app.getPath('userData'), 'presets', `${key}.json`);
}

function validatePresetFile(value) {
  if (!value || value.version !== 1 || !Array.isArray(value.presets) || value.presets.length > 200) {
    throw new Error('Invalid saved layout data.');
  }
  return { version: 1, presets: value.presets.map(validatePreset) };
}

function validatePreset(value) {
  if (!value || typeof value.id !== 'string' || value.id.length > 80 ||
      typeof value.title !== 'string' || value.title.length > 80 ||
      typeof value.createdAt !== 'string' || typeof value.updatedAt !== 'string') {
    throw new Error('Invalid saved layout data.');
  }
  return {
    id: value.id,
    title: value.title,
    createdAt: value.createdAt,
    updatedAt: value.updatedAt,
    snapshot: validateSnapshot(value.snapshot),
  };
}

function validateExtras(value) {
  const {kind = 'layout', sources = [], tiles = [], options = {}, paused = false} = value;
  const valid = (n, min, max) => Number.isFinite(n) && n >= min && n <= max;
  const checked = condition => { if (!condition) throw new Error('Invalid composition data.'); };
  checked(['layout','exact','template'].includes(kind) && Array.isArray(sources) && sources.length <= 16 &&
    sources.every(s => typeof s === 'string' && s.length <= 4096 && path.isAbsolute(s)));
  const {mode = 'slideshow', videoLimit = 48, videoTarget = null, match = true, watch = true} = options;
  checked(['static','slideshow','dynamic'].includes(mode) && Number.isInteger(videoLimit) && valid(videoLimit,0,48) &&
    (videoTarget === null || (Number.isInteger(videoTarget) && valid(videoTarget,0,48))));
  checked(Array.isArray(tiles) && tiles.length <= 48);
  const loose = value.loose || [];
  const fileKey = key => typeof key === 'string' && key.length > 0 && key.length <= 4096;
  checked(Array.isArray(loose) && loose.length <= 256 && loose.every(key => fileKey(key) && path.isAbsolute(key)));
  const cleanCrop = crop => {
    checked(crop && valid(crop.zoom,1,6) && valid(crop.x,0,100) && valid(crop.y,0,100) && ['crop','fit'].includes(crop.fit));
    return {zoom:crop.zoom,x:crop.x,y:crop.y,fit:crop.fit};
  };
  let nodes = 0;
  function cleanTile({key, source, crop, playback, locked, mergeOrigin, rules = {}, frames = []}, depth = 0) {
    checked(++nodes <= 48 * 95 && depth < 48 && (key == null || fileKey(key)));
    checked(!source || sources.includes(source) || (depth > 0 && fileKey(source)));
    const tile = {key, source:sources.includes(source) ? source : null, locked:!!locked};
    const {type = 'inherit', orientation = 'any', favouritesOnly = false, interval = 0, rememberCrop = false} = rules;
    checked(['inherit','mixed','image','video'].includes(type) && ['any','landscape','portrait','square'].includes(orientation) &&
      Number.isInteger(interval) && (interval === 0 || valid(interval, 1, 86400)));
    tile.rules = {type,orientation,favouritesOnly:!!favouritesOnly,interval,rememberCrop:!!rememberCrop};
    checked(Array.isArray(frames) && frames.length <= 50);
    tile.frames = frames.map(entry => {
      checked(fileKey(entry.key));
      return {key:entry.key,crop:cleanCrop(entry.crop)};
    });
    if (mergeOrigin) {
      checked(Array.isArray(mergeOrigin) && mergeOrigin.length >= 2 && mergeOrigin.length <= 48);
      const rects = [];
      let area = 0;
      tile.mergeOrigin = mergeOrigin.map(entry => {
        const {left, top, right, bottom} = entry.rect;
        checked([left,top,right,bottom].every(n=>valid(n,0,1)) && right>left && bottom>top &&
          rects.every(other => left >= other.right || top >= other.bottom || right <= other.left || bottom <= other.top));
        const rect = {left,top,right,bottom};
        rects.push(rect);
        area += (right-left)*(bottom-top);
        return {rect,tile:cleanTile(entry.tile, depth+1)};
      });
      checked(Math.abs(1-area) < 1e-8);
    }
    if (crop) tile.crop = cleanCrop(crop);
    if (playback) {
      const {time = 0, rate = 1, muted = true, paused = false, start = 0, end = 0} = playback;
      checked(valid(time,0,1e9) && valid(rate,0.25,4) && valid(start,0,1e9) && valid(end,0,1e9) && (!end || end > start));
      tile.playback = {time,rate,muted:!!muted,paused:!!paused,start,end};
    }
    return tile;
  }
  const cleaned = tiles.map(tile => cleanTile(tile));
  return {kind,sources,loose,tiles:cleaned,paused:!!paused,automatic:!!value.automatic,
    options:{mode,videoTarget,videoLimit,match:!!match,watch:!!watch,recursive:!!options.recursive,
      favouritesOnly:!!options.favouritesOnly,audioFocus:options.audioFocus !== false,randomStart:!!options.randomStart,
      hoverHold:options.hoverHold !== false}};

}

function validateSnapshot(value) {
  const modes = new Set(['uniform', 'masonry', 'smart-masonry']);
  const filters = new Set(['mixed', 'image', 'video']);
  const fitModes = new Set(['crop', 'fit']);
  const behaviors = new Set(['loop', 'rotate']);
  const settings = value?.settings;
  if (!value || value.version !== 1 || !settings || !modes.has(settings.gridMode) ||
      !filters.has(settings.mediaFilter) || !fitModes.has(settings.fitMode) ||
      !behaviors.has(settings.videoBehavior) || !Number.isInteger(settings.slotCount) ||
      settings.slotCount < 1 || settings.slotCount > 48 || !Number.isFinite(settings.imageTime) ||
      settings.imageTime < 3 || settings.imageTime > 120 || !Number.isFinite(settings.gap) ||
      settings.gap < 0 || settings.gap > 24 || typeof settings.redrawOnRefresh !== 'boolean' ||
      !Array.isArray(value.geometry) || value.geometry.length > 48 ||
      !value.masonry || !Number.isInteger(value.masonry.columns) || value.masonry.columns < 1 || value.masonry.columns > 48 ||
      !Number.isInteger(value.masonry.rows) || value.masonry.rows < 1 || value.masonry.rows > 48 ||
      !value.grid || !Number.isInteger(value.grid.columns) || value.grid.columns < 1 || value.grid.columns > 48 ||
      !Number.isInteger(value.grid.rows) || value.grid.rows < 1 || value.grid.rows > 48 ||
      !Array.isArray(value.pins) || value.pins.length > 48 ||
      !Array.isArray(value.ignored) || value.ignored.length > 10000) {
    throw new Error('Invalid saved layout data.');
  }
  const geometry = value.geometry.map((item) => {
    if (!item || !['x', 'y', 'w', 'h'].every((key) => Number.isInteger(item[key])) ||
        item.x < 1 || item.x > 48 || item.y < 1 || item.y > 48 ||
        item.w < 1 || item.w > 48 || item.h < 1 || item.h > 48) {
      throw new Error('Invalid saved layout geometry.');
    }
    return { x: item.x, y: item.y, w: item.w, h: item.h };
  });
  const pins = value.pins.map((item) => {
    if (!item || !Number.isInteger(item.index) || item.index < 0 || item.index >= 48 ||
        typeof item.mediaKey !== 'string' || item.mediaKey.length > 4096) {
      throw new Error('Invalid saved layout pins.');
    }
    return { index: item.index, mediaKey: item.mediaKey };
  });
  if (value.ignored.some((item) => typeof item !== 'string' || item.length > 4096)) {
    throw new Error('Invalid saved ignored media.');
  }
  const {columns, rows, xLines, yLines} = value.grid;
  const validLines = (lines,n) => Array.isArray(lines) && lines.length === n+1 && lines[0] === 0 &&
    lines[n] === 1 && lines.every((v,i) => Number.isFinite(v) && (!i || v > lines[i-1]));
  if ((xLines || yLines) && (!validLines(xLines,columns) || !validLines(yLines,rows) ||
      geometry.some(r => r.x+r.w-1 > columns || r.y+r.h-1 > rows))) throw new Error('Invalid tile boundaries.');
  return {
    version: 1, ...validateExtras(value),
    settings: {
      gridMode: settings.gridMode,
      slotCount: settings.slotCount,
      imageTime: settings.imageTime,
      videoBehavior: settings.videoBehavior,
      gap: settings.gap,
      redrawOnRefresh: settings.redrawOnRefresh,
      mediaFilter: settings.mediaFilter,
      fitMode: settings.fitMode,
    },
    geometry,
    masonry: { columns: value.masonry.columns, rows: value.masonry.rows },
    grid: {columns, rows, ...(xLines ? {xLines,yLines} : {})},
    pins,
    ignored: [...new Set(value.ignored)],
  };
}

async function writeJsonAtomically(file, value) {
  const dir = path.dirname(file);
  await fs.promises.mkdir(dir, { recursive: true });
  const temp = `${file}.${process.pid}.${crypto.randomUUID()}.tmp`;
  try {
    await fs.promises.writeFile(temp, JSON.stringify(value, null, 2), { encoding: 'utf8', flag: 'wx' });
    await fs.promises.rename(temp, file);
  } catch (error) {
    await fs.promises.rm(temp, { force: true }).catch(() => {});
    throw error;
  }
}

function validPath(value) {
  return typeof value === 'string' && !value.includes('\0') && path.isAbsolute(value);
}

function mediaType(file) {
  const ext = path.extname(file).toLowerCase();
  if (IMAGE_EXTENSIONS.has(ext)) return 'image';
  if (VIDEO_EXTENSIONS.has(ext)) return 'video';
  return null;
}

async function getMediaFiles(folderPath, recursive = false, state) {
  if (!validPath(folderPath)) return [];
  const pending = [folderPath];
  const files = [];
  while (pending.length) {
    const dir = pending.pop();
    let entries;
    try {
      entries = await fs.promises.readdir(dir, { withFileTypes: true });
    } catch {
      // Deleted or unreadable branches must not hide their readable siblings.
      continue;
    }
    for (const entry of entries) {
      // Dirent checks skip links and junctions so a subtree cannot loop back.
      if (entry.isFile() && mediaType(entry.name)) files.push(path.join(dir, entry.name));
      else if (recursive === true && entry.isDirectory()) pending.push(path.join(dir, entry.name));
    }
  }
  return describeFiles(files, folderPath, state);
}

async function describeFiles(paths, root, state) {
  // Bound I/O across the entire tree and preserve source order for multi-file drops.
  const files = new Array(paths.length);
  let next = 0;
  await Promise.all(Array.from({ length: Math.min(8, paths.length) }, async () => {
    while (next < paths.length) {
      const index = next++;
      const file = paths[index];
      try {
        const stat = await fs.promises.lstat(file);
        if (!stat.isFile()) continue;
        files[index] = {
          name: path.basename(file), folder: root || path.dirname(file),
          path: file, url: pathToFileURL(file).href, type: mediaType(file),
          size: stat.size, modified: stat.mtimeMs,
        };
        state?.knownMedia.add(file);
      } catch {
        // The file may have moved or been deleted after directory enumeration.
      }
    }
  }));
  return files.filter(Boolean);
}
