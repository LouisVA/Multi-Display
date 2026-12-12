// Draw directly from the decoded frames so controls, locks and menus never
// appear in exports. Use the same fit, anchor and zoom as the tile editor.
function drawWall(canvas) {
    const ctx = canvas.getContext("2d", {alpha:false});
    const bounds = gridEl.getBoundingClientRect();
    const sx = canvas.width/bounds.width, sy = canvas.height/bounds.height;
    ctx.fillStyle = "#000";
    ctx.fillRect(0,0,canvas.width,canvas.height);
    for (const tile of grid.displayedItems) {
        const el = tile.mediaEl;
        if (!el) continue;
        const width = el.naturalWidth || el.videoWidth, height = el.naturalHeight || el.videoHeight;
        if (!width || !height || el.readyState < 2) continue;
        const rect = tile.cell.getBoundingClientRect();
        const x = (rect.x-bounds.x)*sx, y = (rect.y-bounds.y)*sy;
        const w = rect.width*sx, h = rect.height*sy;
        const box = WallModel.cropBox(w,h,width,height,tile.crop?.fit || grid.settings.fitMode,tile.crop);
        ctx.save();
        ctx.beginPath();
        ctx.rect(x,y,w,h);
        ctx.clip();
        ctx.globalAlpha = Number(getComputedStyle(el).opacity);
        ctx.drawImage(el,x+box.x,y+box.y,box.w,box.h);
        ctx.restore();
    }
}

(() => {
    const $ = id => document.getElementById(id);
    const screens = $("screens");
    $("display-options").ontoggle = async () => {
        if (!$("display-options").open) return;
        const displays = await window.mediaAPI.listScreens();
        screens.replaceChildren();
        displays.forEach(({id,label,width,height},i) => screens.add(
            new Option((label || "Display " + (i+1)) + " · " + width + " × " + height, id)));
    };
    async function show(copy) {
        if (!grid.running || !screens.value) return studio.notify("Open a folder and select a screen first");
        try {
            await window.mediaAPI.showOnScreen(Number(screens.value),copy,studio.snapshot());
            closeSettings();
        } catch (error) {studio.notify(error.message);}
    }
    $("move").onclick = () => show(false);
    $("copy").onclick = () => show(true);

    function createCanvas() {
        if (!grid.running || !grid.displayedItems.some(item=>item.media)) throw new Error("Open a folder with media first");
        studio.endFocus();
        const canvas = document.createElement("canvas");
        canvas.width = +$("resolution").value;
        canvas.height = Math.round(canvas.width * gridEl.clientHeight / gridEl.clientWidth / 2)*2;
        if (canvas.width*canvas.height > 24000000) throw new Error("Select a smaller width for this aspect ratio");
        drawWall(canvas);
        return canvas;
    }
    async function save(type,blob) {
        if (!blob?.size) throw new Error("No frames were captured");
        const saved = await window.mediaAPI.saveRender(type,new Uint8Array(await blob.arrayBuffer()));
        if (saved) studio.notify("Saved " + type.toUpperCase());
    }
    $("photo").onclick = async () => {
        try {
            const canvas = createCanvas();
            await save("png",await new Promise(resolve => canvas.toBlob(resolve,"image/png")));
        } catch (error) {studio.notify(error.message);}
    };

    let recording;
    $("record").onclick = async () => {
        if (recording) return;
        let stream, timer, deadline;
        try {
            const canvas = createCanvas();
            stream = canvas.captureStream(30);
            const recorder = new MediaRecorder(stream,{mimeType:"video/webm",videoBitsPerSecond:12000000});
            recording = recorder;
            const chunks = [];
            const done = new Promise((resolve,reject) => {
                recorder.ondataavailable = event => chunks.push(event.data);
                recorder.onerror = e => reject(e.error);
                recorder.onstop = resolve;
            });
            recorder.start(1000);
            closeSettings();
            $("stop-record").hidden = false;
            $("record").disabled = true;
            const start = performance.now();
            timer = setInterval(() => {
                drawWall(canvas);
                $("stop-record").textContent = "Stop recording · " + Math.floor((performance.now()-start)/1000) + "s";
            },1000/30);
            deadline = setTimeout(()=> $("stop-record").click(),60000);
            await done;
            clearInterval(timer);
            $("stop-record").hidden = true;
            await save("webm",new Blob(chunks,{type:"video/webm"}));
        } catch (error) {studio.notify(error.message);}
        finally {
            clearInterval(timer);
            clearTimeout(deadline);
            stream?.getTracks().forEach(track=>track.stop());
            recording = null;
            $("stop-record").hidden = true;
            $("record").disabled = false;
        }
    };
    $("stop-record").onclick = () => {
        if (recording?.state === "recording") recording.stop();
    };
})();
