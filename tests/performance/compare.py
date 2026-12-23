"""Windows resource comparison. Keep npm run benchmark for regression scoring."""
import argparse
import ctypes
import hashlib
import json
import math
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import tempfile
import time
import zlib
from collections import defaultdict

import psutil
import win32api
import win32gui
import win32pdh as pdh
import win32process
import win32ui

from mirror import check_output

ROOT = Path(__file__).resolve().parents[2]
RUST = ROOT / 'target/release/multi-display.exe'
SIZES = (4, 9, 16, 25, 36)
CASES = [('photos', 12, 0), ('mixed', 12, 720)]
CASES += [('video', n, h) for h in (720, 1080, 2160) for n in SIZES]
CASES += [('gif', n, 0) for n in SIZES]
CASES += [('mirror', 4, 720), ('sustained', 4, 1080)]
MIB = 1024**2
CLOCK = time.monotonic


def grid(folder, n):
    cols = 4 if n == 12 else math.isqrt(n)
    rows = math.ceil(n / cols)
    tiles = []
    for i, path in enumerate(sorted(folder.iterdir())):
        x, y = i % cols, i // cols
        tiles.append(dict(file=str(path), locked=True,
            area=dict(left=x/cols, right=(x+1)/cols, top=y/rows, bottom=(y+1)/rows),
            crop=dict(zoom=1, x=.5, y=.5, fit=None),
            video=dict(time=0, speed=1, muted=True, paused=False, start=0, end=0),
            rules=dict(source=None, kind='Mixed', inherit=True, shape='Any',
                       favourites=False, seconds=0, remember=False), frames=[], children=[]))
    assert len(tiles) == n
    settings = dict(layout='Uniform', play='Static', filter='Mixed', gap=2, seconds=120,
        fit=False, redraw=False, snap=False, watch=False, recursive=False, hover=True,
        audio_focus=True, favourites=False, random_start=False, video_loop=True,
        limit=48, target=None, match_shape=True)
    return dict(folders=[str(folder)], loose=[], ignored=[], tiles=tiles,
                settings=settings, paused=False, manual=True)


def fixtures(folder, media, kind, n, height):
    folder.mkdir()
    for i in range(n):
        if kind == 'photos' or (kind == 'mixed' and i < 8):
            src = media / f'{i+1:02}.jpg'
        elif kind == 'gif':
            src = media / 'test.gif'
        else:
            src = media / f'{height}.mp4'
        # Distinct filenames for independent players. One copy of the input bytes.
        os.link(src, folder / f'{i+1:02}{src.suffix}')


def check_memory():
    status = win32api.GlobalMemoryStatusEx()
    if status['AvailPhys'] < 768*MIB or status['AvailPageFile'] < 3*1024*MIB:
        raise RuntimeError('Low physical memory or Windows commit headroom')
    if shutil.disk_usage(ROOT).free < 10*1024*MIB:
        raise RuntimeError('Disk reserve reached')


def group(proc):
    return [proc, *proc.children(recursive=True)]


class Meter:
    def __init__(self):
        self.query = pdh.OpenQuery()
        self.gpu = pdh.AddEnglishCounter(self.query, r'\GPU Engine(*)\Utilization Percentage')
        self.power = []
        for meter in ['Power Meter', 'Energy Meter']:
            try:
                self.power.append(pdh.AddEnglishCounter(self.query, fr'\{meter}(*)\Power'))
            except pdh.error:
                pass

    def close(self):
        pdh.CloseQuery(self.query)

    @staticmethod
    def values(counter):
        try:
            return pdh.GetFormattedCounterArray(counter, pdh.PDH_FMT_DOUBLE)
        except pdh.error:
            return {}

    def sample(self, proc):
        cpus = {}
        private = 0
        for p in group(proc):
            try:
                with p.oneshot():
                    times = p.cpu_times()
                    private += p.memory_info().private
                    cpus[p.pid] = times.user + times.system
            except (psutil.NoSuchProcess, psutil.AccessDenied):
                if p.pid == proc.pid:
                    raise
        ts = CLOCK()
        pdh.CollectQueryData(self.query)
        engines = defaultdict(float)
        for key, value in self.values(self.gpu).items():
            parts = key.split('_', 2)
            if len(parts) == 3 and parts[0] == 'pid' and int(parts[1]) in cpus:
                engines[parts[2]] += value
        power = [self.values(h).get('_Total', 0) for h in self.power]
        # Never turn missing or invalid readings into a zero-watt measurement.
        return ts, cpus, dict(privateMiB=round(private/MIB, 2), processes=len(cpus),
            gpu=round(min(100., max(engines.values())), 2) if engines else None,
            powerRaw=next((x for x in power if x > 0), None))


def windows(pid):
    found = []
    def visit(h, _):
        if win32gui.IsWindowVisible(h) and win32process.GetWindowThreadProcessId(h)[1] == pid:
            _, _, w, height = win32gui.GetClientRect(h)
            if w > 300 and height > 200:
                found.append(h)
        return True
    win32gui.EnumWindows(visit, None)
    return found


def signature(h):
    # Read only the test app's client area, outside the performance sample.
    # Retain no desktop images. GIFs have no browser video frame counter.
    _, _, w, height = win32gui.GetClientRect(h)
    dc = win32gui.GetDC(h)
    src = win32ui.CreateDCFromHandle(dc)
    dest = src.CreateCompatibleDC()
    bmp = win32ui.CreateBitmap()
    bmp.CreateCompatibleBitmap(src, w, height)
    old = dest.SelectObject(bmp)
    try:
        if not ctypes.windll.user32.PrintWindow(h, dest.GetSafeHdc(), 3):
            raise RuntimeError('Cannot read test window')
        return zlib.crc32(bmp.GetBitmapBits(True))
    finally:
        dest.SelectObject(old)
        win32gui.DeleteObject(bmp.GetHandle())
        dest.DeleteDC()
        win32gui.ReleaseDC(h, dc)


def frames(trace):
    states = []
    if trace.exists():
        for line in trace.read_bytes().splitlines():
            if line.startswith(b'{') and line.endswith(b'}'):
                state = json.loads(line)
                if state.get('error'):
                    raise RuntimeError(state['error'])
                states.append(state)
    return states


def valid(state, n, count, mirror):
    return (state['visible'] == n and len(state['videos']) == count
        and all(v['frames'] >= 2 and not v.get('paused') for v in state['videos'])
        and (not mirror or state.get('mirror')))


def sample(proc, trace, case, seconds, result):
    kind, n, h = case
    video_count = 4 if kind == 'mixed' else n if h else 0
    start = CLOCK()
    while CLOCK()-start < 45:
        check_memory()
        if not proc.is_running():
            raise RuntimeError('Exited during loading')
        states = frames(trace)
        if states:
            state = states[-1]
            result['visible'] = state['visible']
            if valid(state, n, video_count, kind == 'mirror') and CLOCK()-start >= 3:
                break
        time.sleep(.2)
    else:
        raise RuntimeError('Incomplete grid or output after 45 seconds')
    result['startup'] = round(CLOCK()-start, 2)
    meter = Meter()
    data = result['samples'] = []
    try:
        before = states[-1]
        begin, times, _ = meter.sample(proc)
        then = begin
        while then-begin < seconds:
            time.sleep(max(.1, min(1., seconds-(then-begin))))
            check_memory()
            now, after, row = meter.sample(proc)
            elapsed = now-then
            cpu = sum(max(0., t-times.get(pid,t)) for pid,t in after.items())
            row.update(t=round(now-begin,3), cpu=round(100*cpu/elapsed/os.cpu_count(),3))
            data.append(row)
            times, then = after, now
        history = frames(trace)
        end = history[-1]
    finally:
        meter.close()
    duration = (end['ms']-before['ms'])/1000
    if duration < seconds*.5 or not valid(end,n,video_count,kind=='mirror'):
        raise RuntimeError('Incomplete playback trace')
    result['cpu'] = round(sum(s['cpu']*(s['t']-(data[i-1]['t'] if i else 0))
                              for i,s in enumerate(data))/data[-1]['t'], 2)
    for col in ['gpu','privateMiB','powerRaw']:
        values = [s[col] for s in data if s[col] is not None]
        if values:
            result[col] = round(statistics.mean(values), 2)
    if kind == 'sustained':
        result['memoryChangeMiB'] = round(statistics.median(s['privateMiB'] for s in data[-30:])
            - statistics.median(s['privateMiB'] for s in data[:30]), 2)
    result['start'] = before
    result['end'] = end
    if video_count:
        old = {v['tile']: v for v in before['videos']}
        rates = []
        dropped = []
        for v in end['videos']:
            prior = old[v['tile']]
            rates.append(round((v['frames']-prior['frames'])/duration, 2))
            if v.get('dropped') is not None and prior.get('dropped') is not None:
                dropped.append(v['dropped']-prior['dropped'])
        result['fps'] = round(statistics.median(rates), 2)
        result['minFPS'] = min(rates)
        if len(dropped)==video_count and min(dropped)>=0:
            result['dropsPerSecPerVideo'] = round(sum(dropped)/duration/video_count, 3)
        if min(rates)<=0:
            raise RuntimeError('At least one video stopped or restarted')
    if kind in ('gif','mirror'):
        handles = windows(proc.pid)
        if kind=='mirror':
            monitors = {int(win32api.MonitorFromWindow(h, 2)) for h in handles}
            if len(handles) != 2 or len(monitors) != 2:
                raise RuntimeError('Two distinct monitors not detected')
        if not handles:
            raise RuntimeError('No test window')
        previous = [signature(h) for h in handles]
        time.sleep(.38)
        changed = {h: signature(h) != sig for h, sig in zip(handles, previous)}
        if kind == 'mirror':
            output, counts = check_output(handles, RUST.parent/'ffmpeg/bin/ffmpeg.exe')
            result['outputWindowChanged'] = changed[output]
            result['outputMotionSamples'] = counts
            changed[output] = all(count >= 3 for count in counts)
        result['changingWindows'] = sum(changed.values())
        if result['changingWindows'] < (2 if kind=='mirror' else 1):
            raise RuntimeError('Test window images did not change')
    result['completed'] = True


def trial(args, case, rep, app, run):
    kind, n, height = case
    seconds = 300 if kind=='sustained' else 4
    result = dict(kind=kind,tiles=n,height=height,rep=rep,app=app,seconds=seconds,completed=False)
    # Allow Windows to release the previous process tree before allocating
    # another grid. Keep the disk and commit safeguards active during playback.
    for _ in range(30):
        try:
            check_memory()
            break
        except RuntimeError:
            time.sleep(1)
    else:
        check_memory()
    with tempfile.TemporaryDirectory(dir=run,ignore_cleanup_errors=True) as temp:
        temp = Path(temp)
        folder = temp/'input'
        fixtures(folder, args.media, *case)
        profile = temp/'profile'
        profile.mkdir()
        trace = temp/'trace.jsonl'
        env = dict(os.environ, TEMP=str(temp), TMP=str(temp))
        if app=='Rust':
            cmd = [RUST, '--copy', 'primary']
            if kind=='mirror':
                cmd.append('--mirror-secondary')
            env.update(MULTI_DISPLAY_TRACE_PLAYBACK='1',PATH=os.pathsep.join(
                [str(Path(env['WINDIR'])/'System32'),env['WINDIR']]))
        else:
            cmd = [args.electron, Path(__file__).with_name('electron.cjs')]
            env['MULTI_DISPLAY_STUDY'] = json.dumps(dict(folder=str(folder),profile=str(profile),
                reference=str(args.reference),trace=str(trace),seconds=seconds,mirror=kind=='mirror'))
        log = trace if app=='Rust' else temp/'electron.err'
        with log.open('wb') as stderr:
            child = subprocess.Popen(cmd,cwd=temp,stdin=subprocess.PIPE,stdout=subprocess.DEVNULL,
                                     stderr=stderr,env=env,creationflags=subprocess.CREATE_NO_WINDOW)
            proc = psutil.Process(child.pid)
            try:
                if app=='Rust':
                    child.stdin.write(json.dumps(grid(folder,n)).encode())
                child.stdin.close()
                sample(proc,trace,case,seconds,result)
            except Exception as error:
                result['error']=str(error)
                result['diagnostic']=log.read_text(errors='replace')[-700:]
            finally:
                kids=proc.children(recursive=True) if proc.is_running() else []
                if child.poll() is None:
                    child.kill()
                for p in kids:
                    try:
                        p.kill()
                    except psutil.NoSuchProcess:
                        pass
                child.wait(timeout=10)
                psutil.wait_procs(kids,timeout=3)
    return result


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument('--electron',type=Path,required=True)
    parser.add_argument('--reference',type=Path,required=True)
    parser.add_argument('--media',type=Path,required=True)
    parser.add_argument('--out',type=Path,required=True)
    parser.add_argument('--prepare-only',action='store_true')
    args=parser.parse_args()
    for key in ('electron','reference','media','out'):
        setattr(args,key,getattr(args,key).resolve())
    check_memory()
    args.out.mkdir(parents=True,exist_ok=True)
    revision=subprocess.check_output(['git','-C',args.reference,'rev-parse','HEAD'],text=True).strip()
    if not args.electron.is_file() or not (RUST.parent/'ffmpeg/bin/ffprobe.exe').is_file():
        raise RuntimeError('Missing Electron or bundled FFmpeg')
    plan=dict(executable=hashlib.sha256(RUST.read_bytes()).hexdigest(),reference=revision,
              cases=CASES,repetitions=3,logicalCPUs=os.cpu_count(),modelCalls=0)
    if args.prepare_only:
        if any(case[0] == 'mirror' for case in CASES):
            probe = subprocess.run([RUST.parent/'ffmpeg/bin/ffmpeg.exe', '-hide_banner',
                                    '-filters'], capture_output=True, check=True)
            if b'ddagrab' not in probe.stdout:
                raise RuntimeError('The mirror check needs FFmpeg with ddagrab')
        for case in CASES:
            with tempfile.TemporaryDirectory(dir=args.out) as temp:
                folder=Path(temp)/'input'
                fixtures(folder,args.media,*case)
                grid(folder,case[1])
        meter=Meter()
        meter.sample(psutil.Process())
        meter.close()
        print(json.dumps(plan))
        return
    results=args.out/'trials.jsonl'
    with results.open('x') as out:
        (args.out/'plan.json').write_text(json.dumps(plan,indent=2))
        for case in CASES:
            for rep in (1,2,3):
                for app in (['Rust','Electron'] if rep==2 else ['Electron','Rust']):
                    row=trial(args,case,rep,app,args.out)
                    print(json.dumps(row),file=out,flush=True)
                    print(time.strftime('%H:%M:%S'),app,case,rep,row.get('error','OK'),
                          row.get('cpu'),row.get('fps'),flush=True)


if __name__=='__main__':
    main()
