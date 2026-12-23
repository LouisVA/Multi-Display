const assert = require('node:assert/strict');

// Send actual Chromium input so hit testing, capture, and click suppression run together.
module.exports = async function checkSwap(contents, folder) {
    const run = script => contents.executeJavaScript(script);
    const input = contents.debugger;
    const mouse = (type, point, shift = false) => input.sendCommand('Input.dispatchMouseEvent', {
        type, ...point, modifiers: shift ? 8 : 0, button: 'left',
        buttons: type === 'mouseReleased' ? 0 : 1, clickCount: type === 'mouseMoved' ? 0 : 1,
    });
    const files = () => run('grid.displayedItems.map(item => item.media.name)');
    const cleared = () => run(`grid.displayedItems.every(i => !i.held && !i.cell.matches('.swap-source,.swap-target'))`);
    const [a, b] = await run(`(async () => {
        const media = await window.mediaAPI.getMediaFiles(${JSON.stringify(folder)});
        closeSettings();
        emptyState.style.display = 'none';
        gridEl.style.display = 'grid';
        grid.stop();
        grid.setMedia(media);
        grid.options.videoTarget = grid.options.videoLimit = 1;
        grid.updateSettings({slotCount:4, gridMode:'uniform', gap:6, mediaFilter:'mixed', imageTime:120});
        grid.start();
        const movie = grid.displayedItems[0];
        const player = movie.mediaEl;
        if (player.readyState < 2) await new Promise(resolve => player.addEventListener('loadeddata', resolve, {once:true}));
        movie.playback = {paused:true, rate:1.5, muted:true};
        movie.crop = {zoom:2,x:30,y:20,fit:'crop'};
        grid.toggleLock(movie);
        grid.applyTile(movie);
        const seek = new Promise(resolve => player.addEventListener('seeked', resolve, {once:true}));
        player.currentTime = player.duration / 2;
        await seek;
        return grid.displayedItems.map(item => {
            const r = item.cell.getBoundingClientRect();
            return {x:Math.round(r.x+r.width/2), y:Math.round(r.y+r.height/2)};
        });
    })()`);
    const original = await files();
    const swapped = [original[1], original[0], ...original.slice(2)];
    input.attach('1.3');
    try {
        await mouse('mousePressed', a, true);
        await mouse('mouseMoved', b);
        assert(await run(`grid.displayedItems[1].cell.classList.contains('swap-target') &&
            grid.displayedItems.slice(0,2).every(i => i.held)`), 'Preview holds the two files');
        await mouse('mouseReleased', b);
        assert.deepEqual(await files(), swapped, 'Shift may be released before the drop');
        assert(await cleared());
        assert(await run(`(() => {
            const {mediaEl:el,crop,locked} = grid.displayedItems[1];
            return locked && crop.x === 30 && crop.y === 20 && el.paused && el.muted && el.loop &&
                el.playbackRate === 1.5 && Math.abs(el.currentTime - el.duration/2) < .05;
        })()`), 'The paused video keeps its frame and settings');
        await mouse('mousePressed', b, true);
        await mouse('mouseMoved', a, true);
        await input.sendCommand('Input.dispatchKeyEvent', {type:'keyDown', key:'Escape', code:'Escape'});
        await input.sendCommand('Input.dispatchKeyEvent', {type:'keyUp', key:'Escape', code:'Escape'});
        await mouse('mouseReleased', a);
        assert.deepEqual(await files(), swapped, 'Escape cancels the drag');
        assert(await cleared());
        await mouse('mousePressed', b, true);
        await mouse('mouseMoved', a, true);
        await mouse('mouseReleased', {x:-10, y:-10});
        assert.deepEqual(await files(), swapped, 'Dropping outside cancels the drag');
        assert(await cleared());
        await run(`(async () => {
            const movie = grid.displayedItems[1];
            movie.playback.paused = false;
            await movie.mediaEl.play();
            movie.mediaEl.addEventListener('pause', e => e.target.dataset.interrupted = 'true', {once:true});
        })()`);
        await mouse('mousePressed', b);
        await mouse('mouseMoved', a, true);
        await mouse('mouseReleased', a, true);
        assert.deepEqual(await files(), original, 'Shift before the first movement swaps instead of panning');
        assert(await run(`!grid.displayedItems[0].mediaEl.paused && !grid.displayedItems[0].mediaEl.dataset.interrupted`),
            'Moving a playing video does not interrupt it');
        assert(await cleared());
    } finally {
        input.detach();
        await run('grid.stop()');
    }
    return 'PASS - Electron tile swapping, cancellation and playback';
};

