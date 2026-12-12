const assert = require('node:assert/strict');
const { test } = require('node:test');
const { EventEmitter } = require('node:events');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const vm = require('node:vm');
const { fileURLToPath } = require('node:url');

// Exercise the real preload-to-main handlers with a temporary media tree.
function fixture(t) {
    const prefix = path.join(os.tmpdir(), 'multi-display-sources-');
    const root = fs.mkdtempSync(prefix);
    t.after(() => {
        assert(path.resolve(root).startsWith(path.resolve(prefix)));
        fs.rmSync(root, {recursive:true, force:true});
    });
    const nested = path.join(root, 'photos', '2025');
    const image = path.join(root, 'A #1.PNG');
    const video = path.join(nested, 'clip.webm');
    fs.mkdirSync(nested, {recursive:true});
    fs.writeFileSync(image, 'image');
    fs.writeFileSync(video, 'video');
    const handlers = new Map(), revealed = [], watches = [];
    const sender = Object.assign(new EventEmitter(), {id:1, setWindowOpenHandler() {}});
    let api;
    const electron = {
        app: {whenReady: () => ({then: fn => fn()}), on() {}},
        BrowserWindow: class extends EventEmitter {
            webContents = sender;
            loadFile() {}
            static fromWebContents() { return {}; }
        },
        dialog: {showOpenDialog: async () => ({filePaths:[root]})},
        ipcMain: {handle: (name, fn) => handlers.set(name, fn)},
        ipcRenderer: {invoke: async (name,...args) => handlers.get(name)({sender}, ...args)},
        shell: {showItemInFolder: file => revealed.push(file)},
        contextBridge: {exposeInMainWorld: (_, value) => { api = value; }},
        webUtils: {getPathForFile: file => file.nativePath},
    };
    const watch = (folder, options) => {
        const handle = Object.assign(new EventEmitter(), {folder, options, close() {this.closed = true;}});
        watches.push(handle);
        return handle;
    };
    for (const script of ['../main.js', '../preload.js']) {
        vm.runInNewContext(fs.readFileSync(require.resolve(script), 'utf8'), {
            require: name => name === './src/display-window.cjs' ? {setupDisplayWindow() {}} : name === 'electron' ? electron : name === 'fs' ? {...fs, watch} : require(name),
            process, console, clearTimeout, setTimeout, __dirname:path.dirname(require.resolve(script)),
        });
    }
    return {api, root, nested, image, video, revealed, watches, handlers};
}

test('Subfolders are optional and nested files retain their selected root', async t => {
    const {api, root, nested, image, video, watches} = fixture(t);
    const link = path.join(nested, 'back');
    try {
        fs.symlinkSync(root, link, process.platform === 'win32' ? 'junction' : 'dir');
    } catch (error) {
        if (error.code !== 'EPERM') throw error;
    }
    const shallow = await api.getMediaFiles(root);
    assert.equal(shallow.length, 1);
    assert.equal(shallow[0].path, image);
    assert.equal(fileURLToPath(shallow[0].url), image);
    const {files} = await api.selectFolder(true);
    assert.equal(files.length, 2);
    assert(files.every(file => file.folder === root && Number.isFinite(file.modified) && file.size === 5));
    assert.equal(files.find(file => file.type === 'video').path, video);
    assert.equal((await api.getMediaFiles(root, true)).length, 2);
    await api.watchSources([root, root]);
    await api.watchSources([root], true);
    assert.deepEqual(watches.map(w => w.options.recursive), [false, true]);
    assert(watches[0].closed);
    await api.watchSources([]);
    assert(watches[1].closed);
});

test('Only known, existing media can be revealed and Explorer drops validate each file', async t => {
    const {api, root, nested, image, video, revealed, handlers} = fixture(t);
    const unsupported = path.join(root, 'notes.txt');
    const directory = path.join(root, 'fake.mp4');
    fs.writeFileSync(unsupported, 'notes');
    fs.mkdirSync(directory);
    assert.equal(await api.showInFolder(image), false);
    const files = await api.getDroppedFiles([video, image, image, unsupported, directory, '', 'relative.png']
        .map(nativePath => ({nativePath})));
    assert.deepEqual(Array.from(files, file => file.path), [video, image]);
    assert.equal(files[0].folder, nested);
    assert.equal(await api.showInFolder(video), true);
    assert.equal(await handlers.get('show-in-folder')({sender:{id:99}}, video), false);
    assert.equal(await api.showInFolder(unsupported), false);
    fs.unlinkSync(video);
    assert.equal(await api.showInFolder(video), false);
    assert.deepEqual(revealed, [video]);
    const restored = await api.getLooseFiles([image,video,null]);
    assert.equal(restored.length, 1);
    assert.equal(restored[0].path, image);
});
