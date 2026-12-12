// A single toolbar follows the active tile. More involved tasks share a panel.
window.studio = (() => {
    const $ = id => document.getElementById(id);
    const tools = $("tools"), menu = $("popover"), panel = $("inspector"), fields = $("fields");
    const seam = $("seam"), guide = $("guide");
    const past = [], future = [];
    const starChanges = new WeakMap();
    let active, editing, focus, splitEdge, dragging, cropControls, noticeTimer, idleTimer, cleanup, pan, swap;
    let secondary = false;
    const valid = item => item && grid.displayedItems.includes(item);
    const target = e => itemForCell(e.target.closest?.(".grid-cell"));
    const snapshot = () => grid.exportState("exact", false);
    const clamp = (n, min, max) => Math.min(max, Math.max(min, n));
    const name = path => path.split(/[\\/]/).pop() || path;
    const button = (label, action, className = "secondary-btn") => {
        const node = document.createElement("button");
        node.className = className;
        node.textContent = label;
        node.onclick = action;
        return node;
    };

    function notify(message, ms = 3000) {
        clearTimeout(noticeTimer);
        $("notice").textContent = message;
        $("notice").hidden = false;
        noticeTimer = setTimeout(() => $("notice").hidden = true, ms);
    }

    function historyButtons() {
        $("undo").disabled = !past.length;
        $("redo").disabled = !future.length;
    }

    function record(before) {
        if (!before || !before.geometry.length) return;
        past.push(before);
        if (past.length > 40) past.shift();
        future.length = 0;
        historyButtons();
        setDirty();
    }

    // Snapshot only intentional edits, never timer-driven rotations or hover.
    for (const method of ["toggleLock","swapItems","mergeItems","split","unmerge","shuffleUnlocked","toggleFavourite","ignoreMedia","restoreIgnored","navigate","undoOptimization","updateSettings"]) {
        const original = grid[method].bind(grid);
        grid[method] = (...args) => {
            const slider = method === "updateSettings" && ("gap" in args[0] || "imageTime" in args[0]);
            const before = !slider && grid.running && snapshot();
            if (method === "toggleFavourite" && before) starChanges.set(before,{file:args[0],value:grid.isFavourite(args[0])});
            const result = original(...args);
            if (method === "toggleLock" || result !== false) record(before);
            return result;
        };
    }
    const optimize = grid.optimizeCurrentGrid.bind(grid);
    grid.optimizeCurrentGrid = async () => {
        const before = snapshot();
        const result = await optimize();
        if (result) record(before);
        return result;
    };
    function trackSlider(input, update) {
        let start;
        input.addEventListener("input", () => {
            start ||= snapshot();
            update?.();
        }, true);
        input.addEventListener("change", () => { if (start) record(start); start = null; });
    }
    [gapSlider,imageTimeSlider].forEach(input => trackSlider(input));

    async function travel(from, to) {
        if (!from.length || persistence.busy) return;
        endFocus();
        dismiss();
        const next = from.at(-1);
        persistence.busy = true;
        try {
            const sameSources = next.sources.join("\n") === grid.sources.join("\n") &&
                next.loose.join("\n") === grid.loose.join("\n") && next.options.recursive === grid.options.recursive;
            const files = sameSources ? grid.mediaFiles : await filesFor(next);
            const now = snapshot(), star = starChanges.get(next);
            if (star) {
                starChanges.set(now,{file:star.file,value:grid.isFavourite(star.file)});
                grid.setFavourite(star.file,star.value);
            }
            to.push(now);
            from.pop();
            await grid.restoreState(next, files);
            persistence.files = files;
            syncSettingsControls();
            renderIgnoredGallery();
            watch();
            historyButtons();
            setDirty();
            notify(from === past ? "Undone" : "Redone", 1100);
        } finally { persistence.busy = false; }
    }
    $("undo").onclick = () => travel(past, future);
    $("redo").onclick = () => travel(future, past);

    // Holding rotation does not pause a playing video or change its lock.
    let hovered;
    function holdWhilePointing(item) {
        if (!grid.options.hoverHold || editing || swap || dragging || pan || focus || grid.mergeSelection ||
            settingsPanel.classList.contains("open")) item = null;
        if (item === hovered) return;
        if (valid(hovered)) {
            hovered.hovered = false;
            grid._scheduleRotation(hovered);
        }
        hovered = valid(item) ? item : null;
        if (hovered) {
            hovered.hovered = true;
            grid.cancelRotation(hovered);
        }
    }
    window.addEventListener("blur",()=>holdWhilePointing(null));
    document.addEventListener("pointerout",e=>{ if (!e.relatedTarget) holdWhilePointing(null); });
    document.addEventListener("pointermove", e => {
        if (e.pointerType === "mouse") holdWhilePointing(tools.contains(e.target) ? active : target(e));
    });

    function wake() {
        document.body.classList.remove("idle");
        clearTimeout(idleTimer);
        if (grid.running && !editing && !dragging && !swap && !settingsPanel.classList.contains("open")) {
            idleTimer = setTimeout(() => {document.body.classList.add("idle"); holdWhilePointing(null);}, 2600);
        }
    }

    function toolbar(item) {
        if (!valid(item) || editing || dragging || swap || settingsPanel.classList.contains("open")) return;
        active = item;
        const r = item.cell.getBoundingClientRect();
        tools.hidden = false;
        tools.querySelector('[data-action="prev"]').disabled = !item.back.length;
        tools.style.left = clamp(r.left + (r.width-tools.offsetWidth)/2, 4, innerWidth-tools.offsetWidth-4) + "px";
        tools.style.top = clamp(r.bottom-tools.offsetHeight-10, 4, innerHeight-tools.offsetHeight-4) + "px";
    }

    function hold(item) {
        if (!valid(item)) return;
        grid.cancelRotation(item);
        item.held = true;
    }
    function release(item) {
        if (!valid(item) || item === focus || item === editing) return;
        item.held = false;
        grid._scheduleRotation(item);
    }
    function dismiss() {
        holdWhilePointing(null);
        finishSwap();
        cleanup?.();
        cleanup = null;
        const old = editing;
        if (old) old.cell.classList.remove("editing","panning");
        editing = null;
        release(old);
        fields.replaceChildren();
        menu.hidden = panel.hidden = tools.hidden = seam.hidden = true;
        tools.lastElementChild.setAttribute("aria-expanded", "false");
        wake();
    }
    function endFocus() {
        if (!focus) return;
        const old = focus;
        focus.cell.classList.remove("spotlight");
        focus = null;
        $("exit-focus").hidden = true;
        tools.hidden = true;
        release(old);
    }
    function spotlight(item) {
        dismiss();
        if (focus) return endFocus();
        if (!item.media) return;
        focus = item;
        hold(item);
        item.cell.classList.add("spotlight");
        $("exit-focus").hidden = false;
    }
    $("exit-focus").onclick = endFocus;
    function click(item, detail) {
        if (editing || !valid(item)) return;
        if (detail === 2) return spotlight(item);
        if (!item.media) inspect(item, "Choose media");
    }

    function browse(item, step) {
        if (!valid(item)) return;
        if (!grid.navigate(item, step)) notify(step < 0 ? "No earlier file on this tile" : "No other file available");
        toolbar(item);
    }
    tools.onclick = e => {
        const action = e.target.dataset.action;
        if (!valid(active)) return;
        if (action === "more") options(active);
        else if (action) browse(active, action === "prev" ? -1 : 1);
    };
    const framing = item => ({fit:grid.settings.fitMode,zoom:1,x:50,y:50,...item.crop});
    function frameOf(item) {
        const r = item.cell.getBoundingClientRect(), el = item.mediaEl;
        const width = el?.naturalWidth || el?.videoWidth, height = el?.naturalHeight || el?.videoHeight;
        if (!width || !height || !r.width || !r.height) return null;
        const values = framing(item);
        return {r,values,box:WallModel.cropBox(r.width,r.height,width,height,values.fit,values)};
    }

    function reframe(item, values) {
        if (!item.locked) {
            grid.cancelRotation(item);
            item.locked = true;
            item.cell.classList.add("is-locked");
            item.cell.setAttribute("aria-label",item.media.name + ", locked");
            if (item.media.type === "video") item.mediaEl.loop = true;
            notify("Framing locked · Right-click to unlock",1600);
        }
        item.crop = values;
        grid.rememberCrop(item);
        grid.applyFraming(item);
        if (editing === item) cropControls?.(values);
    }

    let wheelAt = -Infinity, zoomGesture;
    gridEl.addEventListener("wheel", e => {
        const item = target(e);
        if (!item || grid.mergeSelection || focus || pan || dragging || swap ||
            (editing && (editing !== item || !cropControls))) return;
        const delta = e.deltaY || e.deltaX;
        if (!delta) return;
        e.preventDefault();
        if (e.shiftKey) {
            if (editing || performance.now() - wheelAt < 280) return;
            wheelAt = performance.now();
            browse(item, Math.sign(delta));
            return;
        }
        const frame = frameOf(item);
        if (!frame) return;
        const {r,values,box} = frame;
        const step = e.deltaMode === 0 && Math.abs(delta) < 40 ? .05 : .15;
        const zoom = clamp(Math.round((values.zoom - Math.sign(delta)*step)*100)/100,1,6);
        if (zoom === values.zoom) return;
        const now = performance.now();
        if (zoomGesture?.item !== item || now - zoomGesture.at > 400 || past.at(-1) !== zoomGesture.before) {
            const before = snapshot();
            record(before);
            zoomGesture = {item, before};
        }
        zoomGesture.at = now;
        reframe(item,WallModel.zoomAt(box,r,zoom,e.clientX-r.left,e.clientY-r.top,values));
    }, {passive:false});

    function options(item) {
        const anchor = item.cell.getBoundingClientRect();
        dismiss();
        if (!valid(item)) return;
        editing = item;
        hold(item);
        item.cell.classList.add("editing");
        tools.lastElementChild.setAttribute("aria-expanded","true");
        menu.hidden = false;
        const title = document.createElement("p");
        title.textContent = item.media?.name || "Empty tile";
        menu.replaceChildren(title);
        function fileActions(file) {
            divider();
            const actions = document.createElement("div");
            actions.className = "file-actions";
            const star = button(grid.isFavourite(file) ? "★ Starred" : "☆ Favourite", () => {
                dismiss();
                grid.toggleFavourite(file);
                notify(grid.isFavourite(file) ? "Added to favourites" : "Removed from favourites",1400);
            },grid.isFavourite(file) ? "starred" : "");
            star.setAttribute("aria-pressed", String(grid.isFavourite(file)));
            const show = button("Show in Explorer",async () => {
                dismiss();
                if (!await window.mediaAPI.showInFolder(file.path).catch(()=>false)) notify("The file is unavailable");
            },"");
            actions.append(star,show);
            menu.append(actions);
        }
        function option(text, fn, hint = "") {
            const control = button(text, () => {dismiss(); fn();}, "");
            const extra = document.createElement("small");
            extra.textContent = hint;
            control.append(extra);
            menu.append(control);
        }
        const divider = () => menu.append(document.createElement("hr"));
        option("Choose media", () => inspect(item, "Choose media"), "›");
        if (item.media) {
            option("Crop & position", () => inspect(item,"Crop & position"), "›");
            if (item.media.type === "video") option("Video controls", () => inspect(item,"Video controls"), "›");
            option(item.locked ? "Unlock" : "Lock", () => grid.toggleLock(item), "Right-click");
            option(focus ? "Exit spotlight" : "Spotlight", () => spotlight(item), "Double-click");
        }
        option("Rotation", () => inspect(item,"Rotation"), "›");
        if (!focus) {
            divider();
            if (item.media && grid.displayedItems.length > 1 && !grid.mergeSelection) {
                option("Swap with…", () => startSwap(item), "Shift-drag");
            }
            if (grid.canUnmerge(item)) option("Restore original tiles", () => grid.unmerge(item));
            option("Arrange tile", () => inspect(item,"Arrange tile"), "›");
        }
        if (item.media) {
            fileActions(item.media);
            option("Ignore media", () => {endFocus(); grid.ignoreMedia(item.media); notify("Media ignored · Ctrl+Z to undo");});
        }
        menu.style.left = clamp(anchor.left + anchor.width/2-menu.offsetWidth/2,8,innerWidth-menu.offsetWidth-8)+"px";
        menu.style.top = clamp(anchor.bottom-menu.offsetHeight-8,8,innerHeight-menu.offsetHeight-8)+"px";
        menu.querySelector("button").focus({preventScroll:true});
    }

    function inspect(item, title) {
        endFocus();
        dismiss();
        editing = item;
        hold(item);
        item.cell.classList.add("editing");
        panel.hidden = false;
        const r = item.cell.getBoundingClientRect();
        panel.style.right = r.left + r.width/2 > innerWidth/2 ? "auto" : "14px";
        panel.style.left = panel.style.right === "auto" ? "14px" : "auto";
        panel.querySelector("h2").textContent = title;
        $("filename").textContent = item.media?.name || "Empty tile";
        $("back").onclick = () => options(item);
        if (title === "Choose media") gallery(item);
        if (title === "Crop & position") crop(item);
        if (title === "Video controls") video(item);
        if (title === "Arrange tile") arrange(item);
        if (title === "Rotation") rotation(item);
        panel.scrollTop = 0;
    }
    $("done").onclick = dismiss;
    $("help").onclick = () => guide.showModal();
    $("close-guide").onclick = () => guide.close();

    function edit(fn) {
        const before = snapshot();
        fn();
        record(before);
    }
    function rotation(item) {
        fields.innerHTML = `
            <label class="rule-select">Media
                <select id="tile-type"><option value="inherit">Use grid setting</option>
                <option value="mixed">Photos &amp; videos</option><option value="image">Photos only</option>
                <option value="video">Videos only</option></select></label>
            <label class="rule-select">Shape
                <select id="tile-shape"><option value="any">Any shape</option><option value="landscape">Landscape</option>
                <option value="portrait">Portrait</option><option value="square">Square</option></select></label>
            <label class="rule-check"><input id="tile-stars" type="checkbox"> Favourites only</label>
            <label>Change every (seconds)<input id="tile-interval" type="number" min="1" max="86400" step="1"></label>
            <p class="rule-note">Leave blank to follow the grid. With a timer, shorter videos repeat until the next change.</p>
            <p id="rotation-note" role="status"></p>`;
        const type = $("tile-type"), shape = $("tile-shape"), stars = $("tile-stars"), interval = $("tile-interval");
        type.value = item.rules.type || "inherit";
        shape.value = item.rules.orientation || "any";
        stars.checked = grid.options.favouritesOnly || !!item.rules.favouritesOnly;
        stars.disabled = !!grid.options.favouritesOnly;
        interval.placeholder = "Auto";
        interval.value = item.rules.interval || "";
        const status = () => {
            $("filename").textContent = item.media?.name || "No matching files";
            $("rotation-note").textContent = item.locked ? "Right-click to unlock this tile and apply rotation." :
                !item.media ? "No match yet. Try a different filter or folder." :
                grid.options.mode === "static" ? "Switch from Static to Slideshow or Dynamic for automatic changes." :
                stars.disabled ? "Favourites only is on for the entire grid." : "These settings apply to this tile only.";
        };
        status();
        function change() {
            if (!interval.reportValidity()) return;
            edit(() => {
                item.rules = {...item.rules, type:type.value, orientation:shape.value,
                    favouritesOnly:stars.disabled ? !!item.rules.favouritesOnly : stars.checked,
                    interval:Number(interval.value)};
                grid.recheckRules([item]);
            });
            status();
        }
        for (const el of [type, shape, stars, interval]) el.onchange = change;
        const observer = new MutationObserver(status);
        observer.observe(item.cell, {childList:true});
        cleanup = () => observer.disconnect();
        fields.append(button("Use grid settings", () => {
            edit(() => {
                item.rules = {rememberCrop:item.rules.rememberCrop};
                grid.recheckRules([item]);
            });
            inspect(item,"Rotation");
        }, "secondary-btn full-width"));
    }

    function arrange(item) {
        fields.innerHTML = '<p>Drag a shared edge to resize. Split this tile into two, or merge it with a neighbor.</p>';
        for (const [label,horizontal] of [["Split side by side",false],["Split top and bottom",true]]) {
            const control = button(label, () => {dismiss(); grid.split(item,horizontal);}, "secondary-btn full-width");
            control.disabled = grid.displayedItems.length >= 48;
            fields.append(control);
        }
        if (grid.displayedItems.length >= 48) fields.insertAdjacentHTML("beforeend","<p>48 tiles is the maximum. Merge two before splitting.</p>");
        if (grid.canUnmerge(item)) fields.append(button("Restore original tiles", () => {dismiss(); grid.unmerge(item);}, "secondary-btn full-width"));
        fields.append(button("Merge with neighbor", () => {dismiss(); grid.selectMergeItem(item);}, "secondary-btn full-width"));
    }

    function pick(item, file) {
        if (!valid(item)) return;
        dismiss();
        edit(() => {
            item.locked = true;
            if (item.source && file.folder !== item.source) item.source = null;
            grid.freezeLayout();
            grid.assign(item,file);
        });
        notify("File locked to tile · Right-click to unlock", 1900);
    }
    function gallery(item) {
        fields.innerHTML = `<label class="stack">Rotate this tile from<select id="source-choice"></select></label>
            <p>Click a file to lock it here or drag it to another tile.</p>
            <div class="gallery-search">
                <input id="query" type="search" placeholder="Search files" aria-label="Search files">
                <select id="gallery-sort" aria-label="Sort files">
                    <option value="name">Name</option><option value="new">Newest first</option>
                    <option value="old">Oldest first</option><option value="size">Largest first</option>
                </select>
                <button id="gallery-toggle" aria-expanded="false" aria-controls="gallery-filters">Filters</button>
            </div>
            <div id="gallery-filters" hidden>
                <div class="pair">
                    <select id="gallery-type" aria-label="Media type">
                        <option value="">All media</option><option value="image">Photos</option><option value="video">Videos</option>
                    </select>
                    <select id="gallery-shape" aria-label="Orientation">
                        <option value="">Any shape</option><option value="wide">Landscape</option>
                        <option value="tall">Portrait</option><option value="square">Square</option>
                    </select>
                </div>
                <label><input id="gallery-favourites" type="checkbox"> Favourites only</label>
            </div>
            <div class="gallery-bar">
                <span id="gallery-count"></span>
                <label>Size <input id="gallery-size" aria-label="Thumbnail size" type="range" min="1" max="3" value="2"></label>
            </div>
            <div id="gallery"></div>
            <div class="pair" id="pages"><button class="secondary-btn">Previous</button><button class="secondary-btn">Next</button></div>`;
        const select = $("source-choice"), query = $("query"), sort = $("gallery-sort");
        const type = $("gallery-type"), shape = $("gallery-shape"), favourites = $("gallery-favourites");
        const list = $("gallery"), count = $("gallery-count"), pages = $("pages");
        const [prev, next] = pages.children;
        const collator = new Intl.Collator(undefined, {numeric:true, sensitivity:"base"});
        const pageSize = 12;
        let page, candidates, matches, cursor, revision = 0;
        select.add(new Option("All folders",""));
        for (const folder of grid.sources) select.add(new Option(name(folder),folder));
        select.value = item.source || "";
        select.onchange = () => {
            edit(() => {
                item.source = select.value || null;
                item.locked = false;
                grid.assign(item,grid.getNextMedia(item.targetAspect,item));
                void grid.findShapes(item);
            });
            $("filename").textContent = item.media?.name || "No matching files";
            reset();
        };

        function clear() {
            panel.classList.remove("dragging-media");
            list.querySelectorAll("video").forEach(el => grid._releaseMediaEl(el));
            list.replaceChildren();
        }
        cleanup = () => { revision++; clear(); };

        function cardFor(file) {
            const tile = document.createElement("div");
            const card = button("", () => pick(item,file), "");
            const video = file.type === "video";
            const thumb = document.createElement(video ? "video" : "img");
            if (video) {
                thumb.preload = "metadata";
                thumb.muted = thumb.loop = thumb.playsInline = true;
                card.onpointerenter = () => thumb.play().catch(() => {});
                card.onpointerleave = () => thumb.pause();
            } else {
                thumb.alt = "";
                thumb.loading = "lazy";
            }
            thumb.src = file.url;
            thumb.draggable = false;
            const label = document.createElement("span");
            label.className = "card-name";
            label.textContent = (video ? "▶ " : "") + file.name;
            card.append(thumb,label);
            card.title = file.path;
            card.draggable = true;
            card.ondragstart = e => {
                e.dataTransfer.setData("application/x-wall-file",file.path);
                panel.classList.add("dragging-media");
            };
            card.ondragend = () => panel.classList.remove("dragging-media");

            const star = document.createElement("input");
            star.type = "checkbox";
            star.className = "gallery-star";
            star.checked = grid.isFavourite(file);
            star.setAttribute("aria-label","Favourite " + file.name);
            star.title = "Favourite";
            star.onchange = () => {
                grid.toggleFavourite(file);
                star.checked = grid.isFavourite(file);
                if (favourites.checked) reset();
            };
            tile.append(card,star);
            return tile;
        }

        function reset() {
            const search = query.value.trim().toLowerCase();
            const n = [type.value, shape.value, favourites.checked].filter(Boolean).length;
            $("gallery-toggle").textContent = n ? "Filters (" + n + ")" : "Filters";
            candidates = grid._filteredMediaFiles("mixed").filter(file =>
                (!item.source || item.source === file.folder) && (!type.value || file.type === type.value) &&
                (!favourites.checked || grid.isFavourite(file)) && file.name.toLowerCase().includes(search));
            const compare = {
                name: (a,b) => collator.compare(a.name,b.name),
                new: (a,b) => b.modified-a.modified,
                old: (a,b) => a.modified-b.modified,
                size: (a,b) => b.size-a.size,
            };
            candidates.sort(compare[sort.value]);
            page = 0;
            matches = shape.value ? [] : candidates;
            cursor = shape.value ? 0 : candidates.length;
            render();
        }

        async function render() {
            const request = ++revision;
            clear();
            const start = page * pageSize, end = start + pageSize;
            let shown = start;
            const append = () => {
                while (shown < matches.length && shown < end) list.append(cardFor(matches[shown++]));
            };
            append();
            prev.disabled = page === 0;
            next.disabled = true;
            pages.hidden = page === 0;
            // Decode only enough to fill this page and discover whether Next is available.
            while (matches.length <= end && cursor < candidates.length) {
                count.textContent = "Checking sizes… " + cursor + " of " + candidates.length;
                const batch = candidates.slice(cursor, cursor + 4);
                const dimensions = await Promise.all(batch.map(file => grid._measureMedia(file)));
                if (request !== revision) return;
                dimensions.forEach(({width,height,measured},i) => {
                    const orientation = width === height ? "square" : width > height ? "wide" : "tall";
                    if (measured !== false && orientation === shape.value) matches.push(batch[i]);
                });
                cursor += batch.length;
                append();
            }
            count.textContent = matches.length
                ? (start+1) + "–" + shown + (cursor === candidates.length ? " of " + matches.length : " matches")
                : "No matching files";
            next.disabled = matches.length <= end;
            pages.hidden = prev.disabled && next.disabled;
        }

        prev.onclick = () => {page--; render(); panel.scrollTop = 0;};
        next.onclick = () => {page++; render(); panel.scrollTop = 0;};
        $("gallery-toggle").onclick = e => {
            const filters = $("gallery-filters");
            filters.hidden = !filters.hidden;
            e.currentTarget.setAttribute("aria-expanded", String(!filters.hidden));
        };
        $("gallery-size").oninput = e => list.style.setProperty("--columns",4-Number(e.target.value));
        query.oninput = reset;
        sort.onchange = type.onchange = shape.onchange = favourites.onchange = reset;
        reset();
        query.focus();
    }
    // Explorer drops import only the chosen files. Never add their whole folder.
    let dropTarget;
    function highlightDrop(item) {
        if (dropTarget === item) return;
        dropTarget?.cell.classList.remove("file-drop");
        dropTarget = item;
        item?.cell.classList.add("file-drop");
    }
    document.addEventListener("dragover", e => {
        if (!e.dataTransfer.types.includes("Files")) return;
        e.preventDefault();
        const item = target(e);
        highlightDrop(item);
        e.dataTransfer.dropEffect = item ? "copy" : "none";
        tools.hidden = seam.hidden = true;
    });
    document.addEventListener("dragleave", e => {
        if (!e.relatedTarget || !gridEl.contains(e.relatedTarget)) highlightDrop(null);
    });
    document.addEventListener("drop", async e => {
        if (!e.dataTransfer.types.includes("Files")) return;
        e.preventDefault();
        highlightDrop(null);
        const first = target(e);
        if (!first) return;
        const generation = grid.mediaGeneration;
        try {
            const files = await window.mediaAPI.getDroppedFiles(Array.from(e.dataTransfer.files));
            if (!valid(first) || generation !== grid.mediaGeneration) return;
            if (!files.length) return notify("Drop a supported photo or video");
            dismiss();
            grid.cancelMergeSelection();
            const start = grid.displayedItems.indexOf(first);
            const others = [...grid.displayedItems.slice(start+1),...grid.displayedItems.slice(0,start)];
            const destinations = [first, ...others.filter(tile=>!tile.locked)];
            const chosen = files.slice(0,destinations.length);
            const known = new Map(grid.mediaFiles.map(f=>[f.path,f]));
            const extra = chosen.filter(f=>!known.has(f.path));
            const loose = [...new Set([...grid.loose,...extra.map(f=>f.path)])];
            if (loose.length > 256) return notify("For more than 256 extra files, add their folder in Settings");
            edit(() => {
                grid.freezeLayout();
                grid.loose = loose;
                grid.mediaFiles = persistence.files = [...grid.mediaFiles, ...extra];
                grid.filteredMedia.clear();
                chosen.forEach((f,i)=>{
                    const tile = destinations[i], file = known.get(f.path) || f;
                    grid.ignoredMedia.delete(file.path);
                    grid.failed.delete(file.path);
                    tile.locked = true;
                    if (tile.source && file.folder !== tile.source) tile.source = null;
                    grid.assign(tile,file);
                });
            });
            renderIgnoredGallery();
            if (chosen.length < files.length) notify(`Placed ${chosen.length} of ${files.length} files. Other tiles are locked or full.`);
            else notify(chosen.length === 1 ? "File placed and locked" : chosen.length + " files placed and locked");
        } catch { notify("Could not read the dropped files"); }
    });

    gridEl.addEventListener("dragover",e => {
        if (e.dataTransfer.types.includes("application/x-wall-file")) e.preventDefault();
    });
    gridEl.addEventListener("drop",e => {
        const path = e.dataTransfer.getData("application/x-wall-file");
        const file = path && grid.mediaFiles.find(f => f.path === path);
        if (file && target(e)) {e.preventDefault(); pick(target(e),file);}
    });

    function range(label, lo, hi, step, value, fn, unit = "") {
        const id = "tile-" + label.toLowerCase();
        const text = document.createElement("label");
        text.htmlFor = id;
        text.textContent = label;
        const output = document.createElement("output");
        text.append(output);
        const input = document.createElement("input");
        Object.assign(input,{type:"range",id,min:lo,max:hi,step,value});
        const display = v => {input.value = v; output.value = Number(input.value).toFixed(step < 1 ? 2 : 0) + unit;};
        display(value);
        trackSlider(input, () => {display(input.value); fn(+input.value);});
        fields.append(text,input);
        return display;
    }

    function resetFraming(item) {
        edit(() => {
            item.crop = null;
            grid.rememberCrop(item);
            grid.applyFraming(item);
        });
        if (item === editing) inspect(item,"Crop & position");
    }
    gridEl.addEventListener("pointerdown", e => {
        const item = target(e);
        if (e.button !== 1 || !item?.media || swap || pan || dragging || focus || grid.mergeSelection ||
            (editing && (editing !== item || !cropControls))) return;
        e.preventDefault();
        resetFraming(item);
        notify("Framing reset · Ctrl+Z to undo",1400);
    });
    gridEl.addEventListener("auxclick",e=>{if(e.button===1) e.preventDefault();});

    function crop(item) {
        item.cell.classList.add("panning");
        const values = framing(item);
        const apply = (key,value) => reframe(item,{...framing(item),[key]:value});
        fields.innerHTML = '<div class="pair" id="fit-actions"></div><p>Scroll to zoom and drag to reposition. Changes lock the file. Right-click to unlock.</p>';
        for (const mode of ["crop","fit"]) {
            const control = button(mode === "crop" ? "Fill" : "Fit",()=>edit(() => {apply("fit",mode); highlight();}));
            control.dataset.fit = mode;
            $("fit-actions").append(control);
        }
        function highlight() {
            for (const b of $("fit-actions").children) b.className = b.dataset.fit === framing(item).fit ? "primary-btn" : "secondary-btn";
        }
        highlight();
        const zoom = range("Zoom",1,6,.05,values.zoom,v=>apply("zoom",v),"×");
        const x = range("Horizontal",0,100,1,values.x,v=>apply("x",v),"%");
        const y = range("Vertical",0,100,1,values.y,v=>apply("y",v),"%");
        fields.insertAdjacentHTML("beforeend", `<label class="rule-check"><input id="remember-crop" type="checkbox"> Remember crops in this tile</label>
            <p class="rule-note">Reapply each file’s framing when it returns here. Other tiles stay independent.</p>`);
        const memory = $("remember-crop");
        memory.checked = !!item.rules.rememberCrop;
        memory.onchange = () => edit(() => {
            item.rules = {...item.rules, rememberCrop:memory.checked};
            if (memory.checked) {
                if (item.crop) grid.rememberCrop(item);
                else {
                    item.crop = grid.rememberedCrop(item,item.media);
                    grid.applyFraming(item);
                }
            }
            inspect(item,"Crop & position");
        });
        fields.append(button("Reset framing",()=>resetFraming(item),"secondary-btn full-width"));
        const forget = button("Forget saved crops in this tile",()=>{
            edit(()=>{item.frames = [];});
            inspect(item,"Crop & position");
        },"clear-memory");
        forget.hidden = !item.frames.length;
        fields.append(forget);
        cropControls = value => {
            zoom(value.zoom); x(value.x); y(value.y);
            forget.hidden = !item.frames.length;
        };
        cleanup = () => {cropControls = null;};
    }

    // A drag captures its pointer on the source, so event.target is never the drop tile.
    function tileAt(e) {
        const node = document.elementFromPoint(e.clientX, e.clientY);
        return node && itemForCell(node.closest(".grid-cell"));
    }
    function startSwap(item, pointerId = null) {
        if (!valid(item) || !item.media || focus || editing || grid.mergeSelection) return;
        if (pointerId !== null) item.cell.setPointerCapture(pointerId);
        swap = {source:item, pointerId, destination:null};
        hold(item);
        item.cell.classList.add("swap-source");
        tools.hidden = seam.hidden = true;
        $("swap-status").hidden = pointerId !== null;
        wake();
    }
    function previewSwap(item) {
        if (!valid(swap.source)) return finishSwap();
        if (item === swap.source) item = null;
        if (item === swap.destination) return;
        swap.destination?.cell.classList.remove("swap-target");
        release(swap.destination);
        swap.destination = item;
        if (item) {
            hold(item);
            item.cell.classList.add("swap-target");
        }
    }
    function finishSwap(item = null) {
        if (!swap) return;
        const {source, destination, pointerId} = swap;
        swap = null;
        if (pointerId !== null) {
            suppressClickUntil = Date.now()+250;
            if (source.cell.hasPointerCapture(pointerId)) source.cell.releasePointerCapture(pointerId);
        }
        source.cell.classList.remove("swap-source");
        destination?.cell.classList.remove("swap-target");
        $("swap-status").hidden = true;
        release(source);
        release(destination);
        if (valid(source) && valid(item) && item !== source) grid.swapItems(source, item);
        wake();
    }
    gridEl.addEventListener("click", e => {
        if (swap?.pointerId !== null) return;
        e.stopImmediatePropagation();
        finishSwap(target(e));
    }, true);
    window.addEventListener("blur", () => finishSwap());

    gridEl.addEventListener("pointerdown", e => {
        const item = target(e);
        if (!item || e.button !== 0 || !e.isPrimary || pan || dragging || swap || !item.media ||
            e.ctrlKey || grid.mergeSelection || focus || (editing && (editing !== item || !cropControls))) return;
        if (e.shiftKey && !editing) {
            e.preventDefault();
            return startSwap(item, e.pointerId);
        }
        const frame = frameOf(item);
        if (!frame) return;
        const {r,box,values} = frame;
        const media = item.mediaEl;
        e.preventDefault();
        item.cell.setPointerCapture(e.pointerId);
        pan = {item,id:e.pointerId,move(ev) {
            if (ev.pointerId !== this.id || !valid(item) || media !== item.mediaEl) return;
            const dx = ev.clientX-e.clientX, dy = ev.clientY-e.clientY;
            if (!this.moved && Math.hypot(dx,dy) < 4) return;
            // Allow Shift just after mouse-down, before any panning has started.
            if (!this.moved && ev.shiftKey && !editing) {
                pan = null;
                startSwap(item, ev.pointerId);
                return previewSwap(tileAt(ev));
            }
            this.moved = true;
            tools.hidden = seam.hidden = true;
            const next = {...values};
            if (Math.abs(box.w-r.width)>1) next.x = clamp((box.x+dx)*100/(r.width-box.w),0,100);
            if (Math.abs(box.h-r.height)>1) next.y = clamp((box.y+dy)*100/(r.height-box.h),0,100);
            if (!this.start && Math.abs(next.x-values.x)+Math.abs(next.y-values.y)<.001) return;
            this.start ||= snapshot();
            item.cell.classList.add("moving");
            reframe(item,next);
        }};
    });

    function video(item) {
        const el = item.mediaEl;
        const p = {rate:el.playbackRate, muted:el.muted, paused:false, start:0,end:0,...item.playback};
        const apply = () => {item.playback = {...p}; grid.applyTile(item,false);};
        const pair = document.createElement("div");
        pair.className = "pair";
        const play = button("",()=>edit(() => {p.paused = !p.paused; apply(); labels();}));
        const mute = button("",()=>edit(() => {p.muted = !p.muted; apply(); labels();}));
        function labels() {
            play.textContent = p.paused ? "Play" : "Pause";
            mute.textContent = p.muted ? "Unmute" : "Mute";
        }
        labels();
        pair.append(play,mute);
        fields.append(pair);
        if (grid.paused) fields.insertAdjacentHTML("beforeend","<p>All playback is paused. Press Space to resume.</p>");
        if (!Number.isFinite(el.duration)) {
            fields.insertAdjacentHTML("beforeend","<p>Waiting for video duration…</p>");
            const ready = () => inspect(item,"Video controls");
            el.addEventListener("loadedmetadata",ready,{once:true});
            cleanup = () => el.removeEventListener("loadedmetadata",ready);
            return;
        }
        const update = range("Seek",0,el.duration,.01,el.currentTime,t=>el.currentTime=t," s");
        const tick = () => { if (!$("tile-seek").matches(":active")) update(el.currentTime); };
        el.addEventListener("timeupdate",tick);
        cleanup = () => el.removeEventListener("timeupdate",tick);
        range("Speed",.25,4,.25,p.rate,v=>{p.rate=v; apply();},"×");
        fields.insertAdjacentHTML("beforeend",`<hr><p>Loop a section in seconds</p>
            <label>From <input id="in-point" type="number" step=".01" min="0"></label>
            <label>To <input id="out-point" type="number" step=".01" min="0"></label>`);
        const a = $("in-point"), b = $("out-point");
        a.value = p.start; b.value = p.end || el.duration;
        fields.append(button("Loop section",() => {
            const start = a.valueAsNumber, end = b.valueAsNumber;
            if (!(start >= 0 && end > start && end <= el.duration)) return notify("Choose a start and end within this video");
            edit(() => {p.start=start; p.end=end; apply(); el.currentTime=start;});
            notify("Looping selected section");
        },"secondary-btn full-width"),button("Clear loop",()=>edit(()=>{
            p.start = p.end = 0; a.value = 0; b.value = el.duration; apply();
        }),"secondary-btn full-width"));
    }

    function showEdge(e) {
        if (editing || focus || swap || e.ctrlKey || e.shiftKey || grid.mergeSelection || !grid.running || settingsPanel.classList.contains("open")) {
            seam.hidden = true;
            return;
        }
        const item = target(e);
        if (!item && e.target !== gridEl) { seam.hidden = true; return; }
        const gap = grid.settings.gap;
        const w = gridEl.clientWidth+gap, h = gridEl.clientHeight+gap;
        const x = e.clientX+gap/2, y = e.clientY+gap/2;
        const rects = grid.rectangles();
        for (let i=0;i<rects.length;i++) {
            const r = rects[i];
            const edge = y>=r.top*h && y<=r.bottom*h && Math.abs(x-r.right*w)<=Math.max(5,gap/2) ? "right" :
                x>=r.left*w && x<=r.right*w && Math.abs(y-r.bottom*h)<=Math.max(5,gap/2) ? "bottom" : null;
            if (!edge) continue;
            const match = WallModel.seam(rects,i,edge);
            if (!match) continue;
            splitEdge = match;
            const {horizontal,line,lo,hi} = match;
            delete seam.dataset.snapped;
            seam.hidden = false;
            seam.classList.toggle("horizontal",horizontal);
            const box = horizontal ? [lo*w,line*h-gap/2-6,(hi-lo)*w-gap,12] : [line*w-gap/2-6,lo*h,12,(hi-lo)*h-gap];
            ["left","top","width","height"].forEach((key,i) => seam.style[key]=box[i]+"px");
            seam.style.cursor = horizontal ? "row-resize" : "col-resize";
            return;
        }
        seam.hidden = true;
    }
    seam.onpointerdown = e => {
        if (e.button !== 0) return;
        e.preventDefault();
        seam.setPointerCapture(e.pointerId);
        tools.hidden = true;
        dragging = {edge:splitEdge, start:snapshot(), moved:false};
    };
    function resizeSeam(altKey) {
        const {edge, coordinate} = dragging;
        const gap = grid.settings.gap;
        const length = (edge.horizontal ? gridEl.clientHeight : gridEl.clientWidth) + gap;
        const tolerance = !altKey && $("snap-edges")?.checked ? 7 / length : 0;
        const result = edge.drag((coordinate+gap/2)/length,(44+gap)/length,tolerance);
        if (result.snapped) seam.dataset.snapped = Math.round(result.position*1000)/10 + "%";
        else delete seam.dataset.snapped;
        seam.style[edge.horizontal ? "top" : "left"] = (result.position*length-gap/2-6)+"px";
        if (result.position === (dragging.position ?? edge.line)) return;
        grid.setRectangles(result.rects);
        dragging.position = result.position;
        dragging.moved = true;
    }
    // Let Alt release the snap without requiring a second mouse movement.
    for (const type of ["keydown","keyup"]) document.addEventListener(type, e => {
        if (e.key !== "Alt" || e.repeat || dragging?.coordinate == null || !$("snap-edges")?.checked) return;
        e.preventDefault();
        resizeSeam(type === "keydown");
    });
    document.addEventListener("pointermove", e => {
        wake();
        if (swap) {
            if (swap.pointerId === null || swap.pointerId === e.pointerId) previewSwap(tileAt(e));
            return;
        }
        if (pan) return pan.move(e);
        if (dragging) {
            dragging.coordinate = dragging.edge.horizontal ? e.clientY : e.clientX;
            resizeSeam(e.altKey);
            return;
        }
        if (e.target === seam || tools.contains(e.target)) return;
        showEdge(e);
        const item = target(e);
        if (item && !grid.mergeSelection) toolbar(item);
        else if (e.target !== gridEl) tools.hidden = true;
    });
    function finishDrag(e) {
        if (swap?.pointerId === e.pointerId) {
            return finishSwap(e.type === "pointerup" ? tileAt(e) : null);
        }
        if (pan && e.pointerId !== pan.id) return;
        if (dragging?.moved) record(dragging.start);
        if (pan) {
            pan.item.cell.classList.remove("moving");
            if (pan.start) record(pan.start);
            else if (pan.moved) notify("Scroll up to zoom in, then drag to reposition",2000);
        }
        if (pan?.moved || dragging) suppressClickUntil = Date.now()+250;
        dragging = pan = null;
        seam.hidden = true;
    }
    document.addEventListener("pointerup",finishDrag);
    document.addEventListener("pointercancel",finishDrag);
    document.addEventListener("pointerdown",e => {
        suppressClickUntil = 0;
        if (swap && (!target(e) || e.button !== 0)) finishSwap();
        if (!editing || menu.contains(e.target) || panel.contains(e.target) || (editing.cell.contains(e.target) && editing.cell.classList.contains("panning"))) return;
        dismiss();
        if (target(e)) suppressClickUntil = Date.now()+350;
    },true);
    gridEl.addEventListener("lostpointercapture", e => { if (pan || swap) finishDrag(e); });
    gridEl.addEventListener("focusin",e => toolbar(target(e)));
    window.addEventListener("resize",()=>{tools.hidden=seam.hidden=true;});
    document.addEventListener("keydown",e => {
        wake();
        if (!decisionDialog.hidden || guide.open) return;
        const key = e.key.toLowerCase();
        const item = target(e) || active;
        if (swap && (key === "escape" || (key === "enter" && swap.pointerId === null && target(e)))) {
            finishSwap(key === "enter" ? target(e) : null);
            e.preventDefault();
            e.stopImmediatePropagation();
            return;
        }
        if (swap && (key === "?" || key === "m")) finishSwap();
        if (swap && ["arrowleft","arrowright","enter"].includes(key)) {
            e.preventDefault();
            e.stopImmediatePropagation();
            return;
        }
        if (key === "escape" && settingsPanel.classList.contains("open") && !editing && !grid.mergeSelection) {
            closeSettings();
            e.preventDefault();
            e.stopImmediatePropagation();
            return;
        }
        if (key === "escape" && editing) dismiss();
        else if (key === "escape" && focus) endFocus();
        else if (e.target.matches?.("input,textarea,select,[contenteditable=true]")) return;
        else if ((e.ctrlKey || e.metaKey) && (key === "z" || key === "y")) {
            if (key === "y" || e.shiftKey) travel(future,past); else travel(past,future);
        } else if (key === "?") guide.showModal();
        else if (key === "s" && editing) {dismiss(); openSettings();}
        else if (editing || e.ctrlKey || e.metaKey) return;
        else if (key === "m" && valid(item)) options(item);
        else if (valid(item) && ["arrowleft","arrowright"].includes(key) && !settingsPanel.classList.contains("open")) browse(item,key === "arrowleft" ? -1 : 1);
        else return;
        e.preventDefault();
        e.stopImmediatePropagation();
    },true);


    let sourceVersion = 0;
    async function filesFor(state) {
        const folders = state.kind === "template" ? grid.sources :
            state.sources?.length ? state.sources : [persistence.folderPath];
        const recursive = !!(state.options || grid.options).recursive;
        const loose = state.kind === "template" ? grid.loose : state.loose || [];
        const lists = await Promise.all(folders.map(path => window.mediaAPI.getMediaFiles(path,recursive)));
        if (loose.length) lists.push(await window.mediaAPI.getLooseFiles(loose));
        const byPath = new Map();
        for (const file of lists.flat()) if (!byPath.has(file.path)) byPath.set(file.path,file);
        return [...byPath.values()];
    }

    async function refreshFiles() {
        const version = ++sourceVersion;
        const generation = grid.mediaGeneration;
        const files = await filesFor({sources:grid.sources,loose:grid.loose});
        if (version !== sourceVersion || generation !== grid.mediaGeneration || !grid.running) return;
        const byPath = new Map(files.map(m=>[m.path,m]));
        const previous = new Map(grid.mediaFiles.map(m=>[m.path,m]));
        const same = (a,b) => a && b && a.modified === b.modified && a.size === b.size;
        for (const file of files) {
            if (!same(previous.get(file.path),file)) {
                grid.failed.delete(file.path);
                grid.mediaMetrics.delete(file.path);
            }
        }
        grid.mediaFiles = persistence.files = files;
        grid.filteredMedia.clear();
        grid.pool = grid.pool.map(f => byPath.get(f.path)).filter(Boolean);
        const shown = new Set(grid.displayedItems.map(item => item.media?.path));
        for (const file of grid._filteredMediaFiles()) {
            if (!previous.has(file.path) && !shown.has(file.path)) grid.pool.push(file);
        }
        for (const tile of grid.displayedItems) {
            if (tile.incoming && !same(byPath.get(tile.incoming.path),tile.incoming)) {
                grid.cancelRotation(tile);
                grid._scheduleRotation(tile);
            }
            const path = tile.media?.path || tile.missingMediaKey;
            if (!path) continue;
            const current = byPath.get(path);
            if (same(current,tile.media)) { tile.media = current; continue; }
            if (swap && (tile === swap.source || tile === swap.destination)) finishSwap();
            if (tile === editing) dismiss();
            if (tile === focus) endFocus();
            const state = grid.tileState(tile);
            if (current) grid.assign(tile,current,false,state);
            else {
                grid.assign(tile,null,false);
                if (tile.locked) {
                    tile.missingMediaKey = path;
                    tile.cell.classList.add("is-missing-pin");
                }
            }
        }
        grid.refill();
        for (const tile of grid.displayedItems) if (!tile.media) void grid.findShapes(tile);
        sync();
    }
    function watch() {
        sourceVersion++;
        window.mediaAPI.watchSources(grid.options.watch ? grid.sources : [],!!grid.options.recursive).then(unavailable => {
            if (unavailable.length) notify("Cannot watch " + unavailable.map(name).join(", "));
        });
    }
    window.mediaAPI.onSourcesChanged(refreshFiles);
    async function changeSources(folders) {
        const before = snapshot();
        grid.sources = folders;
        for (const tile of grid.displayedItems) if (!folders.includes(tile.source)) tile.source = null;
        watch();
        await refreshFiles();
        record(before);
    }
    $("add-source").onclick = async () => {
        if (!persistence.folderPath) return loadFolder();
        if (grid.sources.length >= 16) return notify("Up to 16 folders per window");
        const selected = await window.mediaAPI.selectFolder(!!grid.options.recursive);
        if (!selected) return;
        if (grid.sources.includes(selected.folderPath)) return notify("Folder already included");
        await changeSources([...grid.sources,selected.folderPath]);
    };

    function sync() {
        const {mode,videoTarget,videoLimit,match,watch} = grid.options;
        $("play-mode").value = mode;
        $("play-description").textContent = {
            static:"Keep every file in place. Videos loop.",
            slideshow:"Unlocked tiles change at staggered intervals.",
            dynamic:"Smart tiles rearrange on rotation. Manual geometry stays fixed.",
        }[mode];
        $("limit").value = videoLimit;
        $("target").value = videoTarget ?? "";
        $("match").checked = match;
        $("watch").checked = watch;
        $("recursive").checked = !!grid.options.recursive;
        $("hover-hold").checked = grid.options.hoverHold !== false;
        $("random-start").checked = !!grid.options.randomStart;
        $("audio-focus").checked = grid.options.audioFocus !== false;
        $("favourites-only").checked = !!grid.options.favouritesOnly;
        pauseBtn.textContent = grid.paused ? "Resume all" : "Pause all";
        $("folder-list").replaceChildren();
        grid.sources.forEach((folder,i)=>{
            const row = document.createElement("div");
            const label = document.createElement("span");
            label.title = folder;
            label.textContent = name(folder) + " · " + grid.mediaFiles.filter(f => f.folder === folder).length;
            row.append(label);
            if (i) row.append(button("Remove",()=>changeSources(grid.sources.filter(f=>f!==folder)),""));
            $("folder-list").append(row);
        });
    }

    $("recursive").onchange = async () => {
        const before = snapshot();
        const enabled = $("recursive").checked;
        grid.options.recursive = enabled;
        watch();
        try {
            await refreshFiles();
            record(before);
        } catch {
            grid.options.recursive = !enabled;
            watch();
            sync();
            notify("Unable to read subfolders");
        }
    };
    $("hover-hold").onchange = () => edit(() => {
        grid.options.hoverHold = $("hover-hold").checked;
        holdWhilePointing(null);
    });
    $("random-start").onchange = () => edit(() => grid.options.randomStart = $("random-start").checked);
    $("audio-focus").onchange = () => edit(() => {
        grid.options.audioFocus = $("audio-focus").checked;
        const playing = grid.displayedItems.find(item => item.media?.type === "video" && !item.mediaEl.muted);
        if (playing) grid.focusAudio(playing);
    });
    $("favourites-only").onchange = () => {
        const enabled = $("favourites-only").checked;
        if (enabled && !grid.mediaFiles.some(file=>grid.isFavourite(file))) {
            $("favourites-only").checked = false;
            return notify("Star a file first in Choose media");
        }
        edit(() => {
            grid.options.favouritesOnly = enabled;
            grid.recheckRules();
        });
    };
    $("shuffle").onclick = () => {
        if (!grid.shuffleUnlocked()) notify("Unlock a tile to shuffle it");
        else notify("Unlocked tiles shuffled · Ctrl+Z to undo",1600);
    };

    $("watch").onchange = () => {
        edit(()=>grid.options.watch = $("watch").checked);
        watch();
        if (grid.options.watch) refreshFiles();
    };
    $("match").onchange = () => edit(()=>grid.options.match = $("match").checked);
    $("play-mode").onchange = async () => {
        const mode = $("play-mode").value;
        const before = snapshot();
        if (mode === "dynamic" && grid.frozenGeometry) {
            const answer = await showDecision({title:"Allow tiles to move?",message:"Dynamic playback replaces manual sizing with a Smart grid. Your files and locks stay in place.",saveLabel:"Use dynamic",showDiscard:false});
            if (answer !== "save") {sync();return;}
        }
        if (mode === "dynamic" && grid.displayedItems.length) {
            grid.frozenGeometry = grid.frozenGrid = null;
            grid.settings.gridMode = gridEl.dataset.layout = "smart-masonry";
            gridEl.style.gap = grid.settings.gap+"px";
            grid.displayedItems.forEach(item=>item.cell.style.margin="");
            if (grid.running) void grid._refreshMasonryLayout(grid.layoutVersion,{reason:"refresh"});
        }
        grid.options.mode = mode;
        if (mode !== "static") grid.settings.videoBehavior = "rotate";
        for (const item of grid.displayedItems) {grid.cancelRotation(item); grid._scheduleRotation(item,true);}
        record(before);
        syncSettingsControls();
    };
    function balance() {
        edit(() => {
            const count = el => clamp(Math.floor(+el.value),0,48);
            grid.options.videoLimit = $("limit").value === "" ? 48 : count($("limit"));
            grid.options.videoTarget = $("target").value === "" ? null : Math.min(grid.options.videoLimit,count($("target")));
            const goal = grid.options.videoTarget ?? grid.options.videoLimit;
            let n = grid.displayedItems.filter(i=>i.media?.type === "video").length;
            for (const item of grid.displayedItems) {
                if (item.locked) continue;
                grid.cancelRotation(item);
                const isVideo = item.media?.type === "video";
                if (isVideo && n > goal || !isVideo && grid.options.videoTarget != null && n < goal) {
                    const chosen = grid.getNextMedia(item.targetAspect,item);
                    if (chosen?.type !== item.media?.type || isVideo && n > grid.options.videoLimit) {
                        grid.assign(item,chosen);
                        n += Number(chosen?.type === "video") - Number(isVideo);
                    }
                }
                grid._scheduleRotation(item,true);
            }
            grid.refill();
        });
        sync();
    }
    $("limit").onchange = $("target").onchange = balance;

    function previews() {
        const area = $("previews");
        area.replaceChildren();
        if (!area.parentElement.open) return;
        const files = new Map(grid.mediaFiles.map(file=>[file.path,file]));
        const render = preset => {
            const node = button("",()=>persistence.loadPreset(preset.id),"");
            const canvas = document.createElement("canvas");
            canvas.width = 264; canvas.height = 160;
            const ctx = canvas.getContext("2d");
            const state = preset.snapshot;
            const rects = WallModel.rectangles(state.geometry,state.grid);
            rects.forEach((r,i)=>{
                const x=r.left*264,y=r.top*160,w=(r.right-r.left)*264-2,h=(r.bottom-r.top)*160-2;
                ctx.fillStyle = state.pins.some(pin=>pin.index===i) ? "#78d8cd" : ["#7974c3","#474770","#56548e"][i%3];
                ctx.fillRect(x+1,y+1,w,h);
                const key = state.tiles?.[i]?.key || state.pins.find(pin=>pin.index===i)?.mediaKey;
                const file = key && files.get(key);
                if (file?.type === "image") {
                    const img = new Image();
                    img.decoding = "async";
                    img.onload = () => {
                        const crop = state.tiles?.[i]?.crop;
                        const box = WallModel.cropBox(w,h,img.width,img.height,crop?.fit || state.settings.fitMode,crop);
                        ctx.save();ctx.beginPath();ctx.rect(x+1,y+1,w,h);ctx.clip();
                        ctx.drawImage(img,x+1+box.x,y+1+box.y,box.w,box.h);ctx.restore();
                    };
                    img.src=file.url;
                }
            });
            const label = document.createElement("span");
            label.className = "card-name";
            label.textContent = presetLabel(preset);
            node.append(canvas,label);
            area.append(node);
        };
        let shown = 0;
        const more = button("Show more", next);
        function next() {
            more.remove();
            const batch = persistence.presets.slice(shown,shown+6);
            batch.forEach(render);
            shown += batch.length;
            if (shown < persistence.presets.length) area.append(more);
        }
        next();
        if (!area.children.length) area.textContent = "No saved layouts yet";
    }
    $("previews").parentElement.ontoggle = previews;

    const sessionKey = "multi-display:resume-v1";
    function saveSession() {
        if (secondary || !grid.running || !grid.sources.length) return;
        try { localStorage.setItem(sessionKey,JSON.stringify(snapshot())); return true; }
        catch { notify("Last session could not be stored"); }
    }
    function loaded(kind, initial = false) {
        past.length = future.length = 0;
        historyButtons();
        $("save-kind").value = kind;
        $("remember-session").disabled = secondary;
        endFocus();
        dismiss();
        sync();
        watch();
        if (initial && !localStorage.getItem("multi-display:tips")) {
            notify("Scroll to zoom · Drag to pan · Right-click to lock · ? for shortcuts",6500);
            localStorage.setItem("multi-display:tips","1");
        }
    }
    async function resume(state) {
        if (!state?.sources?.length) return;
        persistence.folderPath = state.sources[0];
        folderPathEl.textContent = persistence.folderPath;
        persistence.files = await filesFor(state);
        emptyState.style.display = "none";
        gridEl.style.display = "grid";
        grid.running = true;
        await grid.restoreState(state,persistence.files);
        loaded("exact");
        syncSettingsControls();
        setDirty(false);
        await refreshPresets();
    }
    $("remember-session").onclick = () => {
        if (saveSession()) notify("Session saved · Choose Resume on the welcome screen");
    };
    $("resume").hidden = !localStorage.getItem(sessionKey);
    $("resume").onclick = () => resume(JSON.parse(localStorage.getItem(sessionKey))).catch(error=>notify(error.message));
    window.mediaAPI.displaySeed().then(seed => {
        if (seed) {secondary = true; return resume(seed);}
    }).catch(error=>notify(error.message));
    return {notify, loaded, filesFor, sync, saveSession, previews, click, dismiss, endFocus, snapshot};
})();

