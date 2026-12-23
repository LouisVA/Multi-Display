// Keep the fixture generator, disk reserve and scoring contract for the native app.
const fs = require('node:fs');
const path = require('node:path');
const zlib = require('node:zlib');
const { spawnSync } = require('node:child_process');


const session = path.resolve(__dirname, '../out/benchmark-session');
const fixtures = path.join(session, 'media');
const emptyFolder = path.join(session, 'empty-media');
const resultsPath = path.resolve(__dirname, '../out/benchmark-results.json');
const expectedGrowthBytes = 32 * 1024 * 1024;
const benchmarkCaseCount = 11;
const minimumFreeGiB = Number(process.env.MULTI_DISPLAY_BENCHMARK_MIN_FREE_GIB || 10);
if (!Number.isFinite(minimumFreeGiB) || minimumFreeGiB < 0) throw new Error('Invalid minimum disk reserve');
const disk = fs.statfsSync(__dirname);
const freeBytes = disk.bavail * disk.bsize;
fs.mkdirSync(path.dirname(session), { recursive: true });
if (freeBytes - expectedGrowthBytes < minimumFreeGiB * 1024 ** 3) {
    const blocked = { passed: false, started: false, reason: 'disk reserve unavailable', freeBytes, expectedGrowthBytes, minimumFreeGiB };
    fs.writeFileSync(path.resolve(__dirname, '../out/benchmark-blocked.json'), JSON.stringify(blocked, null, 2));
    console.error(`Benchmark blocked: the required ${minimumFreeGiB} GiB disk reserve is unavailable (${(freeBytes / 1024 ** 3).toFixed(3)} GiB free).`);
    process.exit(1);
} else {
    fs.mkdirSync(fixtures, { recursive: true });
    fs.mkdirSync(emptyFolder, { recursive: true });
    fs.mkdirSync(path.join(session, 'profile'), { recursive: true });
    fs.writeFileSync(path.resolve(__dirname, '../out/benchmark-resource-plan.json'), JSON.stringify({
        freeBytes, expectedGrowthBytes, minimumFreeGiB, modelSpendCeilingUSD: 0, paidModelCalls: 0,
        cases: benchmarkCaseCount, repetitions: 3, scoring: 'deterministic assertions and performance limits',
    }, null, 2));
}
function crc32(buffer) {
    let crc = -1;
    for (const byte of buffer) {
        crc ^= byte;
        for (let bit = 0; bit < 8; bit++) crc = (crc >>> 1) ^ ((crc & 1) ? 0xedb88320 : 0);
    }
    return (crc ^ -1) >>> 0;
}

function png(width, height) {
    const chunk = (name, bytes) => {
        const type = Buffer.from(name);
        const header = Buffer.alloc(4);
        header.writeUInt32BE(bytes.length);
        const checksum = Buffer.alloc(4);
        checksum.writeUInt32BE(crc32(Buffer.concat([type, bytes])));
        return Buffer.concat([header, type, bytes, checksum]);
    };
    const header = Buffer.alloc(13);
    header.writeUInt32BE(width);
    header.writeUInt32BE(height, 4);
    header[8] = 8;
    header[9] = 6;
    const pixels = Buffer.alloc((width * 4 + 1) * height, 0x80);
    for (let y = 0; y < height; y++) pixels[y * (width * 4 + 1)] = 0;
    return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
        chunk('IHDR', header), chunk('IDAT', zlib.deflateSync(pixels)), chunk('IEND', Buffer.alloc(0))]);
}

function run() {
    for (let index = 0; index < 1000; index++) {
        fs.writeFileSync(path.join(fixtures, `${index}.png`), png(16 + index % 6 * 8, 16 + Math.floor(index / 6) % 6 * 8));
    }
    fs.copyFileSync(path.join(__dirname, 'fixtures/clip.webm'), path.join(fixtures, 'clip.webm'));
    const exe = path.resolve(__dirname, '../target/release', process.platform === 'win32' ? 'multi-display.exe' : 'multi-display');
    if (!fs.existsSync(exe)) throw new Error('Build the release executable first.');
    const prepare = process.argv.includes('--prepare-only');
    const report = path.join(session, 'native-results.json');
    if (fs.existsSync(report)) fs.renameSync(report, report + '.' + Date.now());
    const child = spawnSync(exe, [prepare ? '--check-fixtures' : '--benchmark'], {
        cwd: path.resolve(__dirname, '..'), stdio: 'inherit', timeout: 180000,
    });
    if (child.error || child.status !== 0) throw child.error || new Error('Native app exited with ' + child.status);
    if (prepare) return console.log('Native executable validated the fixtures.');
    const data = JSON.parse(fs.readFileSync(report, 'utf8'));
    if (!data.passed || data.results.length !== benchmarkCaseCount * 3 || !data.editing) {
        throw new Error(data.error || 'Incomplete native benchmark');
    }
    fs.copyFileSync(report, resultsPath);
    console.log('PASS: 11 cases, 3 repetitions each, plus editing checks.');
}

try {
    run();
} catch (error) {
    fs.writeFileSync(resultsPath, JSON.stringify({ passed: false, error: error.stack }, null, 2));
    throw error;
}
