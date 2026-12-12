// Runs against the real renderer and the isolated Electron benchmark media.
async function checkUnmerge(folder) {
    const assert = (ok, message) => { if (!ok) throw Error(message); };
    const files = await window.mediaAPI.getMediaFiles(folder);
    const images = files.filter(f => f.type === "image").slice(0, 12);
    const video = files.find(f => f.type === "video");
    const media = [...images, video];
    grid.stop();
    closeSettings();
    emptyState.style.display = "none";
    gridEl.style.display = "grid";
    grid.sources = [folder];
    grid.setMedia(media);
    grid.updateSettings({slotCount:4, gridMode:"uniform", mediaFilter:"mixed"});
    grid.start();
    grid.togglePause();
    persistence.folderPath = folder;
    persistence.files = media;
    studio.loaded("exact");
    grid.setRectangles([
        {left:0,top:0,right:.32,bottom:.5}, {left:.32,top:0,right:1,bottom:.5},
        {left:0,top:.5,right:.5,bottom:1}, {left:.5,top:.5,right:1,bottom:1},
    ]);
    const [a,b,c,d] = grid.displayedItems;
    grid.assign(a, video, false, {playback:{paused:true, muted:true, rate:1.5}});
    grid.assign(b, images[1], false, {crop:{zoom:2,x:23,y:75,fit:"crop"}});
    grid.assign(c, images[2], false);
    grid.assign(d, images[3], false);
    b.rules = {type:"image", interval:30, rememberCrop:true};
    grid.rememberCrop(b);
    grid.toggleLock(a);
    grid.toggleLock(b);
    assert(grid.mergeItems(b, a), "Right-to-left merge");
    grid.setRectangles(WallModel.seam(grid.rectangles(),0,"bottom").move(.61,.04));
    grid.assign(c, images[5], false);
    const untouched = c.mediaEl;
    grid.assign(b, images[6], false);
    assert(grid.unmerge(b), "Unmerge after editing other tiles");
    assert(c.mediaEl === untouched && c.media === images[5], "Keep unrelated edits and players");
    assert(b.media === images[1] && b.crop.zoom === 2 && b.crop.x === 23 && b.locked, "Restore original crop and lock");
    const movie = grid.displayedItems.find(item => item.media === video);
    assert(movie.locked && movie.playback.paused && movie.mediaEl.playbackRate === 1.5, "Restore video settings");
    const restored = grid.rectangles()[grid.displayedItems.indexOf(movie)];
    assert(restored.left === 0 && restored.right === .32 && restored.bottom === .61, "Keep resized outer edge and internal split");
    assert(!grid.canUnmerge(a) && !grid.unmerge(b), "Stale and simple tiles cannot be unmerged");

    grid.mergeItems(movie, b);
    grid.selectMergeItem(movie);
    grid.selectMergeItem(c);
    assert(grid.selectMergeItem(d) && grid.displayedItems.length === 1, "Nested three-tile merge");
    const saved = await window.mediaAPI.savePreset(folder, "Unmerge test", grid.exportState("exact"));
    try {
        await grid.restoreState(saved.snapshot, media);
    } finally {
        await window.mediaAPI.deletePreset(folder, saved.id);
    }
    assert(grid.unmerge(0) && grid.displayedItems.length === 3 && grid.canUnmerge(0), "Restore one level at a time after reload");
    assert(grid.unmerge(0) && grid.displayedItems.length === 4 && !grid.canUnmerge(0), "Restore innermost pair");
    const [topLeft,lowerLeft,lowerRight,topRight] = grid.displayedItems;
    assert(topLeft.media === video && topRight.media === images[1] && topRight.crop.x === 23, "Nested state includes original media");
    assert(topRight.rules.interval === 30 && grid.rememberedCrop(topRight,images[1])?.x === 23, "Keep tile filters and framing memory");
    grid.mergeItems(topLeft, topRight);
    grid.ignoreMedia(images[1]);
    assert(grid.unmerge(topLeft), "Restore when an original file is ignored");
    assert(grid.displayedItems.every(i => i.media !== images[1]), "Unmerge must respect the ignored list");
    grid.toggleLock(lowerRight);
    grid.mergeItems(lowerLeft, lowerRight);
    grid.mediaFiles = media.filter(file => file !== images[3]);
    grid.filteredMedia.clear();
    assert(grid.unmerge(lowerLeft), "Restore with a missing locked file");
    assert(grid.displayedItems.some(i => i.locked && !i.media && i.missingMediaKey === images[3].path), "Preserve missing pin");
    grid.stop();
    return "PASS - Restore merged tiles after resizing, editing, nested merges and reload";
}
