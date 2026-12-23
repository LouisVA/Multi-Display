// Exercise the unmodified Electron app. Trace the same fields as the Rust
// playback diagnostics, including the number of loaded tiles and frame counts.
const {app, BrowserWindow, screen} = require('electron');
const path = require('node:path');
const fs = require('node:fs');
const spec = JSON.parse(process.env.MULTI_DISPLAY_STUDY);
app.setPath('userData', spec.profile);
require(path.join(spec.reference, 'main.js'));

app.whenReady().then(async () => {
    const window = BrowserWindow.getAllWindows()[0];
    const wc = window.webContents;
    window.setPosition(32, 32);
    window.setContentSize(1280, 800);
    wc.setBackgroundThrottling(false);
    window.showInactive();
    if (wc.isLoading()) await new Promise(resolve => wc.once('did-finish-load', resolve));
    await wc.executeJavaScript(`(async () => {
        document.getElementById('empty-state').style.display = 'none';
        gridEl.style.display = 'grid';
        const files = await window.mediaAPI.getMediaFiles(${JSON.stringify(spec.folder)});
        grid.updateSettings({gridMode:'uniform', slotCount:files.length, gap:2, mediaFilter:'mixed',
            fitMode:'cover',imageTime:120, videoBehavior:'loop'});
        grid.options.mode = 'static';
        await grid.setMedia(files);
        grid.start();
    })()`);
    if (spec.mirror) {
        const current = screen.getDisplayMatching(window.getBounds()).id;
        const other = screen.getAllDisplays().find(d => d.id !== current);
        if (!other || !await wc.executeJavaScript(`window.mediaAPI.openGridDisplay(${other.id})`)) {
            throw Error('Could not open the second display');
        }
    }
    const sample = `(() => {
        const elements = [...document.querySelectorAll('.grid-cell .media-element')];
        return {
            ms: performance.now(),
            visible: elements.filter(v => v.videoWidth || v.naturalWidth).length,
            videos: elements.flatMap((v,tile) => {
                if (!v.videoWidth) return [];
                const q = v.getVideoPlaybackQuality();
                return [{tile, position:v.currentTime, paused:v.paused,
                    frames:q.totalVideoFrames-q.droppedVideoFrames, dropped:q.droppedVideoFrames}];
            })
        };
    })()`;
    const poll = async () => {
        const state = await wc.executeJavaScript(sample);
        if (spec.mirror) {
            const output = BrowserWindow.getAllWindows().find(w => w !== window);
            if (output && !output.webContents.isLoading()) {
                const mirrored = await output.webContents.executeJavaScript(sample);
                state.mirror = output.isVisible() && output.isFullScreen() &&
                    mirrored.visible === 4 && mirrored.videos.length === 4 &&
                    mirrored.videos.every(v => v.frames > 0 && !v.paused);
                state.outputFrames = mirrored.videos.map(v => v.frames);
            }
        }
        fs.appendFileSync(spec.trace, JSON.stringify(state)+'\n');
        setTimeout(() => poll().catch(fail), 1000);
    };
    await poll();
}).catch(fail);

function fail(error) {
    fs.appendFileSync(spec.trace, JSON.stringify({error:String(error)})+'\n');
    app.exit(1);
}
setTimeout(() => app.exit(2), (spec.seconds + 120)*1000);
