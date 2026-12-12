const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { randomUUID } = require('node:crypto');
const { setTimeout: wait } = require('node:timers/promises');

// Use a disk-backed File so Electron resolves its real path across contextBridge.
module.exports = async function checkDrop(contents, folder) {
    const external = path.join(path.dirname(folder), `Outside # ${randomUUID()}.png`);
    const run = script => contents.executeJavaScript(script);
    const input = contents.debugger;
    const until = async (condition, message) => {
        const deadline = Date.now() + 8000;
        while (!await run(condition)) {
            if (Date.now() > deadline) throw new Error(message);
            await wait(20);
        }
    };
    fs.copyFileSync(path.join(folder, '0.png'), external, fs.constants.COPYFILE_EXCL);
    try {
        const original = await run(`(async () => {
            closeSettings();
            grid.stop();
            emptyState.style.display = 'none';
            gridEl.style.display = 'grid';
            persistence.folderPath = ${JSON.stringify(folder)};
            persistence.files = await window.mediaAPI.getMediaFiles(persistence.folderPath);
            grid.sources = [persistence.folderPath];
            grid.loose = [];
            grid.options.watch = false;
            grid.setMedia(persistence.files);
            grid.updateSettings({slotCount:4, gridMode:'uniform', mediaFilter:'image', imageTime:120});
            grid.start();
            studio.loaded('exact');
            const picker = document.createElement('input');
            picker.type = 'file';
            picker.id = 'external-drop-test';
            picker.hidden = true;
            document.body.append(picker);
            return grid.displayedItems.map(item => item.media.path);
        })()`);
        input.attach('1.3');
        const {root} = await input.sendCommand('DOM.getDocument');
        const {nodeId} = await input.sendCommand('DOM.querySelector', {nodeId:root.nodeId, selector:'#external-drop-test'});
        await input.sendCommand('DOM.setFileInputFiles', {nodeId, files:[external]});
        const handled = await run(`(() => {
            const dt = new DataTransfer();
            dt.items.add(document.getElementById('external-drop-test').files[0]);
            const tile = grid.displayedItems[1].cell;
            const rect = tile.getBoundingClientRect();
            return ['dragover', 'drop'].map(type => {
                const event = new DragEvent(type, {
                    bubbles:true, cancelable:true, dataTransfer:dt,
                    clientX:rect.x + rect.width/2, clientY:rect.y + rect.height/2,
                });
                tile.dispatchEvent(event);
                return event.defaultPrevented;
            });
        })()`);
        assert.deepEqual(handled, [true, true], 'External file drops must prevent native browser handling');
        await until(`grid.displayedItems[1]?.media?.path === ${JSON.stringify(external)} &&
            grid.displayedItems[1].mediaEl?.naturalWidth`, 'Dropped file was not loaded on the target tile');
        assert(await run('grid.displayedItems[1].locked'), 'The dropped file should be locked');
        assert.deepEqual(await run('grid.loose'), [external], 'Only the dropped file is added');
        const key = {key:'z', code:'KeyZ', modifiers:2, windowsVirtualKeyCode:90};
        await input.sendCommand('Input.dispatchKeyEvent', {...key, type:'keyDown'});
        await input.sendCommand('Input.dispatchKeyEvent', {...key, type:'keyUp'});
        await until('!persistence.busy && !grid.loose.length && grid.displayedItems.length === 4',
            'Ctrl+Z did not remove the individually dropped file');
        assert.deepEqual(await run('grid.displayedItems.map(item => item.media.path)'), original);
        assert(await run('!grid.displayedItems[1].locked'), 'Undo must also restore the unlocked tile');
    } finally {
        if (input.isAttached()) input.detach();
        fs.rmSync(external, {force:true});
        await run("document.getElementById('external-drop-test')?.remove(); grid.stop()");
    }
    return 'PASS - Explorer file drop via Electron preload and Ctrl+Z';
};
