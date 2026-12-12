// Resize preferences belong to the editor, independent of the current wall.
(() => {
    const key = "multi-display:snap-edges";
    const row = document.createElement("label");
    row.className = "snap-setting";
    row.innerHTML = '<input type="checkbox" id="snap-edges"> Snap dividers into alignment';
    const hint = document.createElement("p");
    hint.className = "setting-note";
    hint.textContent = "Align with nearby edges, halves, thirds and quarters. Hold Alt to resize freely.";
    document.getElementById("slots-section").append(row, hint);
    const checkbox = row.querySelector("input");
    checkbox.checked = localStorage.getItem(key) === "1";
    checkbox.onchange = () => localStorage.setItem(key, checkbox.checked ? "1" : "0");

    // Keep the preview outside the grid so it never participates in layout,
    // pointer hit testing, saved geometry, or exported images.
    const preview = document.createElement("div");
    preview.id = "merge-preview";
    preview.hidden = true;
    preview.setAttribute("aria-hidden", "true");
    document.body.append(preview);
    const seam = document.getElementById("seam");
    let active, lastPoint;

    function clear() {
        if (!active) return;
        preview.hidden = true;
        delete gridEl.dataset.intent;
        for (const cell of active.cells) {
            cell.classList.remove("merge-option", "merge-anchor", "merge-extra", "merge-unavailable");
        }
        active = null;
    }

    function previewAt(node, event) {
        const intent = grid.mergeSelection || event.ctrlKey ? "merge" : event.shiftKey ? "swap" : null;
        if (!intent || !grid.running || event.buttons || settingsPanel.classList.contains("open")) return clear();
        if (node === seam) {
            seam.hidden = true;
            node = document.elementFromPoint(lastPoint.x, lastPoint.y);
        }
        const tile = node && itemForCell(node.closest(".grid-cell"));
        if (!tile || gridEl.querySelector(".editing,.swap-source,.spotlight,.moving")) return clear();
        if (active?.tile === tile && active.intent === intent && active.count === grid.mergeGroup.length) return;
        clear();
        active = {tile, intent, count:grid.mergeGroup.length, cells:[]};
        gridEl.dataset.intent = intent;
        if (intent === "swap") return;

        const items = grid.displayedItems;
        const geometry = grid._readCurrentGeometry();
        const chosen = grid.mergeGroup.map(item => items.indexOf(item));
        const hovered = items.indexOf(tile);
        function mark(index, name) {
            const cell = items[index].cell;
            cell.classList.add(name);
            active.cells.push(cell);
        }

        // Holding Ctrl before the first click shows which neighbors can join.
        // Once the first tile is chosen, use the same plan as the actual click.
        if (!chosen.length || chosen.includes(hovered)) {
            if (!chosen.length) {
                mark(hovered, "merge-anchor");
                chosen.push(hovered);
            }
            items.forEach((_, i) => {
                if (WallModel.mergePlan(geometry,[...chosen,i])) mark(i, "merge-option");
            });
            return;
        }
        const group = [...chosen, hovered];
        const plan = WallModel.mergePlan(geometry, group);
        if (!plan || (!plan.complete && !plan.missing.length)) {
            mark(hovered, "merge-unavailable");
            return;
        }
        const rects = group.map(i => items[i].cell.getBoundingClientRect());
        const left = Math.min(...rects.map(r => r.left));
        const top = Math.min(...rects.map(r => r.top));
        const width = Math.max(...rects.map(r => r.right)) - left;
        const height = Math.max(...rects.map(r => r.bottom)) - top;
        Object.assign(preview.style, {
            left:left+"px", top:top+"px", width:width+"px", height:height+"px",
        });
        for (const index of plan.missing) mark(index, "merge-extra");
        preview.classList.toggle("incomplete", !plan.complete);
        const count = plan.missing.length;
        preview.dataset.label = plan.complete
            ? "Merge " + group.length + " tiles"
            : count + (count === 1 ? " more tile needed" : " more tiles needed");
        preview.hidden = false;
    }

    document.addEventListener("pointermove", e => {
        lastPoint = {x:e.clientX, y:e.clientY, buttons:e.buttons};
        previewAt(e.target, e);
    });
    document.addEventListener("pointerdown", clear, true);
    document.addEventListener("pointerup", e => {
        lastPoint = {x:e.clientX, y:e.clientY, buttons:e.buttons};
    });
    for (const type of ["keydown","keyup"]) document.addEventListener(type, e => {
        if (e.key === "Escape") return clear();
        if (!lastPoint || e.repeat || !["Control","Shift"].includes(e.key)) return;
        if (!lastPoint.buttons) previewAt(document.elementFromPoint(lastPoint.x,lastPoint.y), e);
    });
    function reset() {
        lastPoint = null;
        clear();
    }
    document.addEventListener("pointerleave", reset);
    document.addEventListener("pointercancel", reset);
    window.addEventListener("blur", reset);
    window.addEventListener("resize", reset);
    new MutationObserver(clear).observe(gridEl, {childList:true});
})();
