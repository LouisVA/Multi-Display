// Tile boundaries are fractions of the viewport. Keep integer grid coordinates
// for the existing merge, optimization and preset code, even after free resizing.
const WallModel = (() => {
    const lines = count => Array.from({length: count + 1}, (_, i) => i / count);
    function rectangles(geometry, grid) {
        const xs = grid.xLines || lines(grid.columns);
        const ys = grid.yLines || lines(grid.rows);
        return geometry.map(({x, y, w, h}) => ({
            left: xs[x - 1], right: xs[x + w - 1], top: ys[y - 1], bottom: ys[y + h - 1],
        }));
    }

    function compact(rects) {
        const endpoints = (a, b) => [...new Set([0, 1, ...rects.flatMap(r => [r[a], r[b]])])].sort((a,b) => a-b);
        const xLines = endpoints('left', 'right'), yLines = endpoints('top', 'bottom');
        const geometry = rects.map(r => ({
            x: xLines.indexOf(r.left) + 1, y: yLines.indexOf(r.top) + 1,
            w: xLines.indexOf(r.right) - xLines.indexOf(r.left),
            h: yLines.indexOf(r.bottom) - yLines.indexOf(r.top),
        }));
        return {geometry, grid: {columns: xLines.length-1, rows: yLines.length-1, xLines, yLines}};
    }

    // Only move the connected seam. At a T junction, all tiles meeting the
    // longer edge must move with it. Corner contact alone does not count.
    function seam(rects, index, edge) {
        const horizontal = edge === 'top' || edge === 'bottom';
        const [start, end, low, high] = horizontal ? ['top','bottom','left','right'] : ['left','right','top','bottom'];
        const line = rects[index][edge];
        if (line === 0 || line === 1) return null;
        let lo = rects[index][low], hi = rects[index][high];
        const members = new Map();
        let changed;
        do {
            changed = false;
            rects.forEach((r, i) => {
                if (members.has(i) || r[high] <= lo || r[low] >= hi) return;
                const side = r[start] === line ? start : r[end] === line ? end : null;
                if (!side) return;
                members.set(i, side);
                lo = Math.min(lo, r[low]);
                hi = Math.max(hi, r[high]);
                changed = true;
            });
        } while (changed);
        if (new Set(members.values()).size < 2) return null;
        const guides = new Set([1/4, 1/3, 1/2, 2/3, 3/4]);
        // Include only stationary edges. A free divider should not stick to
        // its original position unless it already lines up with a guide.
        rects.forEach((rect, i) => {
            if (members.has(i)) return;
            guides.add(rect[start]);
            guides.add(rect[end]);
        });
        function drag(position, min, tolerance = 0) {
            let from = 0, to = 1;
            for (const [i, side] of members) {
                if (side === end) from = Math.max(from, Math.min(line, rects[i][start] + min));
                else to = Math.min(to, Math.max(line, rects[i][end] - min));
            }
            let value = Math.max(from, Math.min(to, position));
            let snapped = false;
            if (tolerance > 0) {
                for (const guide of guides) {
                    if (guide < from || guide > to || guide === 0 || guide === 1) continue;
                    const distance = Math.abs(position - guide);
                    if (distance > tolerance) continue;
                    tolerance = distance;
                    value = guide;
                    snapped = true;
                }
            }
            const moved = rects.map((r,i) => members.has(i) ? {...r, [members.get(i)]: value} : r);
            return {position:value, snapped, rects:moved};
        }
        return {horizontal, line, lo, hi, drag, move:(position, min) => drag(position, min).rects};
    }

    function split(rects, index, horizontal) {
        const [a,b] = horizontal ? ['top','bottom'] : ['left','right'];
        const r = rects[index], mid = (r[a] + r[b]) / 2;
        const next = rects.slice();
        next[index] = {...r, [b]: mid};
        next.push({...r, [a]: mid});
        return next;
    }

    function cropBox(width, height, sourceWidth, sourceHeight, fit, crop = {}) {
        const scale = (fit === 'fit' ? Math.min : Math.max)(width / sourceWidth, height / sourceHeight) * (crop.zoom || 1);
        const w = sourceWidth * scale, h = sourceHeight * scale;
        return {w, h, x: (width - w) * ((crop.x ?? 50) / 100), y: (height - h) * ((crop.y ?? 50) / 100)};
    }

    // The grid already guarantees non-overlap. Integer track area also works
    // for unequal track widths because every track must be covered exactly once.
    function mergePlan(geometry, indices) {
        const tiles = indices.map(i => geometry[i]);
        if (tiles.length < 2 || new Set(indices).size !== indices.length || tiles.some(t => !t)) return null;
        const right = t => t.x + t.w, bottom = t => t.y + t.h;
        const next = tiles.at(-1);
        const adjacent = tiles.slice(0,-1).some(t =>
            ((right(t) === next.x || right(next) === t.x) && t.y < bottom(next) && next.y < bottom(t)) ||
            ((bottom(t) === next.y || bottom(next) === t.y) && t.x < right(next) && next.x < right(t)));
        if (!adjacent) return null;
        const x = Math.min(...tiles.map(t => t.x)), y = Math.min(...tiles.map(t => t.y));
        const w = Math.max(...tiles.map(right)) - x, h = Math.max(...tiles.map(bottom)) - y;
        const area = tiles.reduce((total,t) => total + t.w*t.h,0);
        const missing = [];
        geometry.forEach((t,i) => {
            if (!indices.includes(i) && t.x < x+w && right(t) > x && t.y < y+h && bottom(t) > y) missing.push(i);
        });
        return {rect:{x,y,w,h}, complete:area === w*h && !missing.length, missing};
    }

    function zoomAt(box, frame, zoom, x, y, crop) {
        const ratio = zoom / crop.zoom;
        const anchor = (size, origin, length, point, fallback) => {
            const remaining = size - length * ratio;
            if (Math.abs(remaining) < 0.01) return fallback;
            const desired = point - (point - origin) * ratio;
            return Math.max(0, Math.min(100, 100 * desired / remaining));
        };
        return {...crop,zoom,
            x: anchor(frame.width,box.x,box.w,x,crop.x),
            y: anchor(frame.height,box.y,box.h,y,crop.y)};
    }

    return { rectangles, compact, seam, split, cropBox, mergePlan, zoomAt };
})();
if (typeof module !== 'undefined') module.exports = WallModel;
