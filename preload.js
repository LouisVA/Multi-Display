const { contextBridge, ipcRenderer, webUtils } = require('electron');

async function getDroppedFiles(files) {
  if (!Array.isArray(files)) return [];
  const paths = [];
  for (const file of files) {
    try {
      const filePath = webUtils.getPathForFile(file);
      if (filePath) paths.push(filePath);
    } catch {
      // Only native file drops have a path. Skip other drag items.
    }
  }
  return paths.length ? ipcRenderer.invoke('get-loose-files', paths) : [];
}

contextBridge.exposeInMainWorld('mediaAPI', {
  watchSources: (folders, recursive = false) => ipcRenderer.invoke('watch-sources', folders, recursive),
  onSourcesChanged: callback => ipcRenderer.on('sources-changed', () => callback()),
  listScreens: () => ipcRenderer.invoke('list-screens'),
  displaySeed: () => ipcRenderer.invoke('display-seed'),
  showOnScreen: (id, copy, snapshot) => ipcRenderer.invoke('show-on-screen', id, copy, snapshot),
  saveRender: (extension, data) => ipcRenderer.invoke('save-render', extension, data),
  selectFolder: (recursive = false) => ipcRenderer.invoke('select-folder', recursive),
  getMediaFiles: (folderPath, recursive = false) => ipcRenderer.invoke('get-media-files', folderPath, recursive),
  getDroppedFiles,
  getLooseFiles: paths => ipcRenderer.invoke('get-loose-files', paths),
  showInFolder: filePath => ipcRenderer.invoke('show-in-folder', filePath),
  listPresets: (folderPath) => ipcRenderer.invoke('list-presets', folderPath),
  savePreset: (folderPath, title, snapshot, presetId) =>
    ipcRenderer.invoke('save-preset', folderPath, title, snapshot, presetId),
  deletePreset: (folderPath, presetId) => ipcRenderer.invoke('delete-preset', folderPath, presetId),
  getDisplayState: () => ipcRenderer.invoke('grid-display-state'),
  openGridDisplay: (id) => ipcRenderer.invoke('grid-display-open', id),
  startGridCast: () => ipcRenderer.invoke('grid-cast-start'),
  closeGridDisplay: () => ipcRenderer.invoke('grid-display-close'),
  sendGridFrame: (frame) => ipcRenderer.send('grid-display-frame', frame),
  onDisplayState: (callback) => {
    ipcRenderer.on('grid-display-state', (_event, state) => callback(state));
  },
  onCloseRequest: (callback) => {
    const listener = () => callback();
    ipcRenderer.on('app-close-request', listener);
    return () => ipcRenderer.removeListener('app-close-request', listener);
  },
  resolveClose: (action) => ipcRenderer.invoke('resolve-close', action),
});
