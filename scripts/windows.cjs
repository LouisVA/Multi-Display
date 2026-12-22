// Build both packages from one verified, disposable staging directory.
// The installed app needs no downloads, Node.js or system FFmpeg installation.
const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { createHash, randomUUID } = require('node:crypto');

if (process.platform !== 'win32' || process.arch !== 'x64') {
    throw new Error('This package targets Windows x64.');
}

const release = 'autobuild-2026-11-30-12-45';
const build = 'ffmpeg-n9.1-7-gb19b76de55-win64-lgpl-shared-9.1';
const url = 'https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/' + release + '/' + build + '.zip';
const source = 'b19b76de5528db185d0887a931957afbb16d3194';
const cache = path.join(process.env.LOCALAPPDATA, 'Multi-Display-Build', 'cache');
const dist = path.resolve('dist');
fs.mkdirSync(cache, {recursive: true});
fs.mkdirSync(dist, {recursive: true});

function verified(name, address, digest) {
    const file = path.join(cache, name);
    const check = candidate => {
        if (createHash('sha256').update(fs.readFileSync(candidate)).digest('hex') !== digest) {
            throw new Error('Checksum mismatch for ' + candidate);
        }
    };
    if (fs.existsSync(file)) {
        check(file);
    } else {
        const part = file + '.' + randomUUID();
        try {
            execFileSync('curl.exe', ['--proto', '=https', '-fsSL', '--retry', '2', '-o', part, address], {stdio: 'inherit'});
            check(part);
            fs.renameSync(part, file);
        } finally {
            fs.rmSync(part, {force: true});
        }
    }
    return file;
}

const archive = verified(build + '.zip', url,
    '6a8af335105d39a89a4314b03d913e5e2d37a54301ba3c88e9d4a02b04fdced7');
const gpl = verified('COPYING.GPLv3', 'https://raw.githubusercontent.com/FFmpeg/FFmpeg/' + source + '/COPYING.GPLv3',
    '8ceb4b9ee5adedde47b31e975c1d90c73ad27b6b165a1dcd80c7c545eb65b903');
const stage = fs.mkdtempSync(path.join(dist, 'package-'));
try {
    const tools = path.join(stage, 'ffmpeg');
    fs.mkdirSync(tools);
    fs.copyFileSync('target/release/multi-display.exe', path.join(stage, 'multi-display.exe'));
    execFileSync('tar.exe', ['-xf', archive, '-C', tools, '--strip-components', '1', build + '/bin/', build + '/LICENSE.txt']);
    fs.copyFileSync(gpl, path.join(tools, 'COPYING.GPLv3'));
    const versions = ['ffmpeg', 'ffprobe', 'ffplay'].map(name =>
        execFileSync(path.join(tools, 'bin', name + '.exe'), ['-version'], {encoding: 'utf8', env: {...process.env, Path: process.env.SystemRoot + '\\System32'}}));
    fs.writeFileSync(path.join(tools, 'NOTICE.txt'), [
        'Multi-Display invokes the unmodified FFmpeg command-line programs as separate processes.',
        'FFmpeg is copyright the FFmpeg developers. See LICENSE.txt and COPYING.GPLv3.',
        'Windows build: ' + url,
        'FFmpeg source: https://github.com/FFmpeg/FFmpeg/archive/' + source + '.tar.gz',
        'Build scripts, patches and dependency recipes: https://github.com/FFmpeg-Builds/FFmpeg-Builds/tree/' + release,
        ...versions,
    ].join('\r\n'));
    const zip = path.join(dist, 'Multi-Display-Rust-Portable.zip');
    execFileSync('tar.exe', ['-a', '-cf', zip, '-C', stage, 'multi-display.exe', 'ffmpeg'], {stdio: 'inherit'});
    execFileSync('makensis.exe', ['/DSTAGE=' + stage, 'installer.nsi'], {stdio: 'inherit'});
} finally {
    fs.rmSync(stage, {recursive: true, force: true});
}
