const assert = require("node:assert/strict");
const {test} = require("node:test");
const {rectangles,compact,seam,split,cropBox,mergePlan,zoomAt} = require("../src/wall-model");

const uniform = rectangles([
    {x:1,y:1,w:1,h:1}, {x:2,y:1,w:1,h:1},
    {x:1,y:2,w:1,h:1}, {x:2,y:2,w:1,h:1},
], {columns:2,rows:2});

test("Dragging a shared edge leaves corner neighbors alone and clamps at minimum width",()=>{
    const drag = seam(uniform,0,"right");
    const moved = drag.move(1,.08);
    assert.equal(moved[0].right,.92);
    assert.equal(moved[1].left,.92);
    assert.deepEqual(moved.slice(2),uniform.slice(2));
    assert.equal(seam(uniform,0,"top"),null);
});

test("T junctions move together and retain full coverage after compacting",()=>{
    const rects = split(uniform,1,true);
    const moved = seam(rects,4,"left").move(.32,.08);
    assert.equal(moved[0].right,.32);
    assert.equal(moved[1].left,.32);
    assert.equal(moved[4].left,.32);
    assert.equal(moved[2].right,.5);
    const {geometry,grid} = compact(moved);
    assert.deepEqual(rectangles(geometry,grid),moved);
    assert.equal(moved.reduce((n,r)=>n+(r.right-r.left)*(r.bottom-r.top),0),1);
});

test("Only a magnetic drag snaps within seven pixels of a fractional guide",()=>{
    for (const edge of ["bottom","right"]) {
        const divider = seam(uniform,0,edge);
        const pixels = edge === "bottom" ? 600 : 1200;
        for (const guide of [.25,1/3,.5,2/3,.75]) {
            const near = guide + 6/pixels;
            const far = guide - 8/pixels;
            const aligned = divider.drag(near,.08,7/pixels);
            assert(aligned.snapped);
            assert.equal(aligned.position,guide);
            assert.equal(aligned.rects[0][edge],guide);
            assert.equal(divider.drag(near,.08).position,near);
            assert.equal(divider.drag(far,.08,7/pixels).position,far);
        }
    }
});

test("A fixed neighboring edge can win over a nearby guide without moving that neighbor",()=>{
    const staggered = seam(uniform,2,"right").move(.505,.08);
    const divider = seam(staggered,0,"right");
    const result = divider.drag(.504,.08,.007);
    assert.equal(result.position,.505);
    assert.equal(result.rects[1].left,.505);
    assert.deepEqual(result.rects.slice(2),staggered.slice(2));
    const narrow = seam(uniform,2,"right").move(.075,.04);
    const clamped = seam(narrow,0,"right").drag(.074,.08,.007);
    assert.equal(clamped.position,.08);
    assert.equal(clamped.snapped,false);
    // The original location of a free, unaligned edge is not a guide.
    const free = seam(uniform,0,"right").move(.41,.08);
    assert.equal(seam(free,0,"right").drag(.412,.08,.007).position,.412);
});

test("Merge waits for both neighbors and works in either direction",()=>{
    for (const rects of [
        [{x:1,y:1,w:2,h:1},{x:1,y:2,w:1,h:1},{x:2,y:2,w:1,h:1}],
        [{x:1,y:1,w:1,h:2},{x:2,y:1,w:1,h:1},{x:2,y:2,w:1,h:1}],
    ]) {
        assert.deepEqual(mergePlan(rects,[0,1]).missing,[2]);
        assert.equal(mergePlan(rects,[0,2]).complete,false);
        const plan = mergePlan(rects,[0,2,1]);
        assert(plan.complete);
        assert.deepEqual(plan.rect,{x:1,y:1,w:2,h:2});
        assert.equal(mergePlan(rects,[0,1,1]),null);
    }
    const grid=compact(uniform);
    assert.equal(mergePlan(grid.geometry,[0,3]),null);
});

test("Zoom leaves the point under the pointer stationary",()=>{
    const bounds = {width:400,height:300};
    const crop = {x:50,y:50,zoom:1,fit:"crop"};
    const start = cropBox(400,300,800,400,"crop",crop);
    const zoomed = zoomAt(start,bounds,2,90,110,crop);
    const end = cropBox(400,300,800,400,"crop",zoomed);
    assert(Math.abs((90-start.x)/start.w - (90-end.x)/end.w)<1e-8);
    assert(Math.abs((110-start.y)/start.h - (110-end.y)/end.h)<1e-8);
    assert(Number.isFinite(zoomAt(end,bounds,1,90,110,zoomed).y));
});

test("Crop anchors and fit scaling match the exported image",()=>{
    assert.deepEqual(cropBox(200,100,100,100,"crop",{x:25,y:100,zoom:2}),{x:-50,y:-300,w:400,h:400});
    assert.deepEqual(cropBox(200,100,100,100,"fit"),{x:50,y:0,w:100,h:100});
});
