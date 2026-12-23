"""Check the four video tiles on the physical fullscreen output after sampling."""
from contextlib import ExitStack
import ctypes as ct
import subprocess
import uuid

import win32api
import win32con
import win32gui


class OutputDesc(ct.Structure):
    _fields_ = [('name', ct.c_wchar * 32), ('rect', ct.c_int * 4),
                ('attached', ct.c_int), ('rotation', ct.c_int), ('monitor', ct.c_void_p)]


def output_index(device, bounds):
    # ddagrab uses the first DXGI adapter. Its output order can differ from
    # Windows display numbers. Never guess which monitor to capture.
    ptr = ct.c_void_p

    def method(obj, index, *args):
        table = ct.cast(obj, ct.POINTER(ct.POINTER(ptr)))[0]
        return ct.WINFUNCTYPE(ct.c_long, ptr, *args)(table[index])

    # EnumAdapters, EnumOutputs and GetDesc are each the first method
    # after the seven inherited IDXGIObject entries. Release is slot 2.
    with ExitStack() as stack:
        factory, adapter = ptr(), ptr()
        iid = uuid.UUID('7b7166ec-21c7-44ae-b21a-c9ae321ae369').bytes_le
        if ct.windll.dxgi.CreateDXGIFactory(iid, ct.byref(factory)):
            raise RuntimeError('Cannot open DXGI')
        stack.callback(method(factory, 2), factory)
        if method(factory, 7, ct.c_uint, ct.POINTER(ptr))(factory, 0, ct.byref(adapter)):
            raise RuntimeError('Cannot open default graphics adapter')
        stack.callback(method(adapter, 2), adapter)
        enum_output = method(adapter, 7, ct.c_uint, ct.POINTER(ptr))
        index = 0
        while True:
            output, desc = ptr(), OutputDesc()
            if enum_output(adapter, index, ct.byref(output)):
                break
            stack.callback(method(output, 2), output)
            if method(output, 7, ct.POINTER(OutputDesc))(output, ct.byref(desc)):
                raise RuntimeError('Cannot read DXGI output')
            if desc.attached and desc.name == device and tuple(desc.rect) == bounds:
                return index
            index += 1
    raise RuntimeError('Fullscreen output not found on the default graphics adapter')


def moving_samples(data):
    # Six 160 x 90 RGB frames. Exclude tile edges. Require repeated changes
    # in each tile so one transition cannot pass the test.
    stride = 160 * 90 * 3
    if len(data) != 6 * stride:
        raise RuntimeError('Incomplete fullscreen capture')
    counts = []
    for y in (5, 50):
        for x in (5, 85):
            pixels = [(row * 160 + col) * 3 for row in range(y, y+35)
                      for col in range(x, x+70)]
            changes = 0
            for start in range(0, 5 * stride, stride):
                changed = sum(any(abs(data[i+k] - data[i+k+stride]) > 35 for k in range(3))
                              for i in (start + p for p in pixels))
                changes += changed > len(pixels) * .005
            counts.append(changes)
    return counts


def verify_window(handle, bounds):
    if win32gui.GetWindowRect(handle) != bounds:
        raise RuntimeError('Fullscreen output moved')
    left, top, right, bottom = bounds
    for i in range(1, 10):
        for j in range(1, 8):
            point = (left + (right-left)*i//10, top + (bottom-top)*j//8)
            hit = win32gui.WindowFromPoint(point)
            # A browser can draw into a child of its fullscreen window.
            if not hit or win32gui.GetAncestor(hit, win32con.GA_ROOT) != handle:
                raise RuntimeError(f'Fullscreen output is covered at {point}')


def check_output(handles, ffmpeg):
    # PrintWindow can return the same blank image for every full-screen
    # OpenGL frame. Capture the monitor only while the test window fills it.
    set_dpi = ct.windll.user32.SetThreadDpiAwarenessContext
    set_dpi.restype = ct.c_void_p
    previous = set_dpi(ct.c_void_p(-4))  # DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2
    if not previous:
        raise RuntimeError('Cannot read physical monitor coordinates')
    try:
        targets = []
        for handle in handles:
            info = win32api.GetMonitorInfo(win32api.MonitorFromWindow(handle, 2))
            if win32gui.GetWindowRect(handle) == info['Monitor']:
                targets.append((handle, info))
        if len(targets) != 1:
            raise RuntimeError('Expected one fullscreen output')
        handle, info = targets[0]
        bounds = info['Monitor']
        index = output_index(info['Device'], bounds)

        verify_window(handle, bounds)
        source = f'ddagrab=output_idx={index}:draw_mouse=0:framerate=5'
        capture = subprocess.run([
            ffmpeg, '-nostdin', '-v', 'error', '-filter_complex_threads', '1',
            '-filter_complex',
            source + ',hwdownload,format=bgra,scale=160:90:flags=area,format=rgb24',
            '-frames:v', '6', '-threads:v', '1', '-f', 'rawvideo', '-'
        ], capture_output=True, timeout=8, creationflags=subprocess.CREATE_NO_WINDOW)
        verify_window(handle, bounds)
        if capture.returncode:
            raise RuntimeError('Desktop Duplication failed: ' +
                               capture.stderr.decode(errors='replace')[:600])
        return handle, moving_samples(capture.stdout)
    finally:
        set_dpi(ct.c_void_p(previous))
