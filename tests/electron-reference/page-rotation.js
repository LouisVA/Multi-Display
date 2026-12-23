async function checkPreferences(folder, longFolder) {
    const $ = id => document.getElementById(id);
    const assert = (ok, message) => {if (!ok) throw Error(message);};
    const until = async (test, message) => {
        for (let i=0;i<200;i++) {
            if (test()) return;
            await new Promise(resolve=>setTimeout(resolve,25));
        }
        throw Error(message);
    };
    const open = (tile, label) => {
        tile.cell.dispatchEvent(new KeyboardEvent("keydown",{key:"m",bubbles:true}));
        const control = [...$("popover").querySelectorAll('button')].find(b=>b.textContent.startsWith(label));
        assert(control, "Missing " + label);
        control.click();
    };
    const change = (id,value,event="change") => {
        $(id).value = value;
        $(id).dispatchEvent(new Event(event,{bubbles:true}));
    };
    const files = await window.mediaAPI.getMediaFiles(folder);
    const photos = files.filter(f=>f.type==="image").slice(0,40);
    const video = files.find(f=>f.type==="video");
    grid.stop();
    closeSettings();
    emptyState.style.display = "none";
    gridEl.style.display = "grid";
    grid.sources = [folder];
    grid.loose = [];
    grid.favourites.clear();
    Object.assign(grid.options,{videoTarget:null,videoLimit:4,watch:false,mode:"slideshow",hoverHold:true,
        audioFocus:true,randomStart:false,favouritesOnly:false,recursive:false});
    grid.setMedia([...photos,video]);
    grid.updateSettings({slotCount:4,gridMode:"uniform",mediaFilter:"image",imageTime:120});
    persistence.folderPath = folder;
    persistence.files = grid.mediaFiles;
    grid.start();
    studio.loaded("exact");
    const first = () => grid.displayedItems[0];
    const other = () => grid.displayedItems[1];
    await until(()=>first().mediaEl?.naturalWidth,"Missing photo");
    const original = first().media;
    const replacement = photos.find(p=>!grid.displayedItems.some(i=>i.media===p));
    open(first(),"Crop");
    assert(!$("remember-crop").checked,"Framing memory starts off");
    $("remember-crop").click();
    change("tile-zoom","2","input");
    change("tile-zoom","2");
    $("done").click();
    grid.assign(first(),replacement);
    grid.assign(first(),original);
    grid.assign(other(),original);
    assert(first().crop?.zoom===2 && !other().crop,"Saved crop is local to one file and one tile");
    open(first(),"Crop");
    $("remember-crop").click();
    $("done").click();
    grid.assign(first(),replacement);
    grid.assign(first(),original);
    assert(!first().crop,"Disabling memory prevents reuse");
    open(first(),"Crop");
    $("remember-crop").click();
    $("done").click();
    assert(first().crop?.zoom===2,"Enabling memory restores the stored crop");
    first().cell.dispatchEvent(new PointerEvent("pointerdown",{button:1,bubbles:true,cancelable:true}));
    assert(!first().crop && !first().frames.length,"Middle-click clears this saved crop");
    $("undo").click();
    await until(()=>!persistence.busy && first()?.crop?.zoom===2,"Undo should restore the saved crop");
    assert(first().frames.length===1,"Undo retained memory");
    open(first(),"Crop");
    $("fields").querySelector(".clear-memory").click();
    $("done").click();
    assert(!first().frames.length && first().crop.zoom===2,"Clear memory leaves the current composition intact");

    const pinned = first().media;
    const previous = grid.displayedItems.map(i=>i.media);
    $("shuffle").click();
    assert(first().media===pinned && first().locked && grid.displayedItems.slice(1).every((i,n)=>i.media!==previous[n+1]),
        "Only unlocked tiles shuffle");
    assert(new Set(grid.displayedItems.map(i=>i.media)).size===4, "Shuffle should avoid duplicate files");
    open(other(),"Rotation");
    change("tile-type","video");
    change("tile-interval","31");
    $("done").click();
    assert(other().media.type==="video" && other().timer && other().mediaEl.loop,
        "An independent video filter and timer override the global photo preference");
    open(other(),"Rotation");
    change("tile-type","image");
    change("tile-shape","portrait");
    $("done").click();
    await until(()=>other().mediaEl?.naturalWidth > 0 && other().mediaEl.naturalHeight > other().mediaEl.naturalWidth,
        "Portrait rotation must wait for matching files");
    const saved = await window.mediaAPI.savePreset(folder,"Preferences",grid.exportState("layout"));
    try {
        await grid.restoreState(saved.snapshot,grid.mediaFiles);
        assert(other().rules.interval===31 && other().rules.orientation==="portrait" && first().rules.rememberCrop,
            "The layout must preserve rotation and crop options for locked and unlocked tiles");
    } finally { await window.mediaAPI.deletePreset(folder,saved.id); }
    const star = photos.find(p=>!grid.displayedItems.some(i=>i.media===p));
    grid.toggleFavourite(star);
    assert(grid.isFavourite(star),"Favourite toggled");
    $("undo").click();
    await until(()=>!persistence.busy && !grid.isFavourite(star),"Undo star");
    $("redo").click();
    await until(()=>!persistence.busy && grid.isFavourite(star),"Redo star");
    $("favourites-only").click();
    assert(grid.displayedItems.every(i=>i.locked || !i.media || i.media===star),"Only favourites rotate");
    $("favourites-only").click();
    grid.toggleFavourite(star);
    grid.togglePause();
    grid.assign(first(),video,false,{playback:{muted:false,paused:true}});
    grid.assign(other(),video,false,{playback:{muted:false,paused:true}});
    assert(first().mediaEl.muted && !other().mediaEl.muted,"Unmuting another player takes audio focus");
    $("audio-focus").click();
    first().playback.muted = false;
    grid.applyTile(first(),false);
    assert(!other().mediaEl.muted && !first().mediaEl.muted,"Optional simultaneous sound");
    $("audio-focus").click();
    assert(!first().mediaEl.muted && other().mediaEl.muted,"Turning focus on keeps only one audible video");
    $("random-start").click();
    if (longFolder) {
        const [long] = await window.mediaAPI.getMediaFiles(longFolder);
        grid.assign(first(),long,false);
        await until(()=>first().mediaEl.currentTime>0 && !first().mediaEl.seeking,"Random start on a long clip");
        assert(first().mediaEl.currentTime<first().mediaEl.duration-4.9,"Random seek leaves time to play");
        grid.assign(first(),long,false,{playback:{time:0}});
        await until(()=>first().mediaEl.readyState>=2,"Video frame at time zero");
        assert(first().mediaEl.currentTime===0,"Saved zero position overrides random start");
    }
    grid.stop();
    return "PASS - Per-tile crops, clear and undo, filters, timing, favourites, shuffle and audio focus";
}
