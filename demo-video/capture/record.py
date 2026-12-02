#!/usr/bin/env python3
"""Records a scripted lmux demo: nested X server + injected input + ffmpeg screen capture."""
import json
import os
import signal
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from xinput import Input  # noqa: E402

DISPLAY = ":99"
SCREEN_W, SCREEN_H = 1920, 1080
WIN_W, WIN_H = 1600, 900
WIN_X, WIN_Y = (SCREEN_W - WIN_W) // 2, (SCREEN_H - WIN_H) // 2
FPS = 60
OUT = HERE.parent / "out"
LMUX = HERE.parent.parent / "target" / "release" / "lmux"
ROOT_BG = 0x0E0E11

procs = []
marks = {}
T0 = None


def now():
    return time.monotonic() - T0


def mark(name):
    marks[name] = round(now(), 3)
    print(f"[{now():6.1f}s] {name}", flush=True)


def sh(cmd, **kw):
    p = subprocess.Popen(cmd, **kw)
    procs.append(p)
    return p


def cleanup(*_):
    for p in reversed(procs):
        try:
            p.terminate()
        except Exception:
            pass
    for p in procs:
        try:
            p.wait(timeout=4)
        except Exception:
            try:
                p.kill()
            except Exception:
                pass


def start_display():
    subprocess.run(["pkill", "-x", "Xephyr"], check=False)
    time.sleep(0.4)
    sh(["Xephyr", DISPLAY, "-screen", f"{SCREEN_W}x{SCREEN_H}", "-br", "-ac", "-noreset", "-no-host-grab"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for _ in range(50):
        if os.path.exists(f"/tmp/.X11-unix/X{DISPLAY[1:]}"):
            break
        time.sleep(0.1)
    time.sleep(0.5)


_xdpy = None


def set_root_cursor():
    import ctypes

    global _xdpy
    x11 = ctypes.CDLL("libX11.so.6")
    xcur = ctypes.CDLL("libXcursor.so.1")
    x11.XOpenDisplay.restype = ctypes.c_void_p
    x11.XOpenDisplay.argtypes = [ctypes.c_char_p]
    x11.XDefaultRootWindow.restype = ctypes.c_ulong
    x11.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
    x11.XDefineCursor.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_ulong]
    x11.XFlush.argtypes = [ctypes.c_void_p]
    xcur.XcursorLibraryLoadCursor.restype = ctypes.c_ulong
    xcur.XcursorLibraryLoadCursor.argtypes = [ctypes.c_void_p, ctypes.c_char_p]
    os.environ["XCURSOR_THEME"] = "Adwaita"
    os.environ["XCURSOR_SIZE"] = "32"
    _xdpy = x11.XOpenDisplay(DISPLAY.encode())
    cur = xcur.XcursorLibraryLoadCursor(_xdpy, b"left_ptr")
    x11.XDefineCursor(_xdpy, x11.XDefaultRootWindow(_xdpy), cur)
    x11.XFlush(_xdpy)


def paint_root(inp):
    root = inp.root
    root.change_attributes(background_pixel=ROOT_BG)
    root.clear_area(0, 0, SCREEN_W, SCREEN_H)
    inp.d.sync()


def launch_lmux(inp):
    env = dict(os.environ)
    home = Path(os.environ.get("LMUX_DEMO_HOME", "/tmp/lmux-demo-home"))
    env.update(
        DISPLAY=DISPLAY,
        GDK_BACKEND="x11",
        GSK_RENDERER="cairo",
        HOME=str(home),
        SHELL=str(home / "demo-shell"),
        LMUX_WINDOW_SIZE=f"{WIN_W}x{WIN_H}",
        XDG_CONFIG_HOME=str(home / ".config"),
        NO_AT_BRIDGE="1",
        XCURSOR_THEME="Adwaita",
        XCURSOR_SIZE="32",
    )
    sh([str(LMUX)], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    win = None
    for _ in range(100):
        time.sleep(0.1)
        for w in inp.root.query_tree().children:
            try:
                geo = w.get_geometry()
                name = w.get_wm_name()
            except Exception:
                continue
            if name == "lmux" and geo.width >= 800:
                win = w
                break
        if win:
            break
    if not win:
        raise RuntimeError("lmux window not found")
    win.configure(x=WIN_X, y=WIN_Y)
    inp.d.sync()
    time.sleep(1.2)


def start_ffmpeg(path):
    global T0
    OUT.mkdir(exist_ok=True)
    p = sh(
        [
            "ffmpeg", "-y", "-loglevel", "error", "-f", "x11grab", "-draw_mouse", "1", "-framerate", str(FPS),
            "-video_size", f"{SCREEN_W}x{SCREEN_H}", "-i", f"{DISPLAY}.0",
            "-c:v", "libx264", "-preset", "veryfast", "-crf", "15", "-pix_fmt", "yuv420p", str(path),
        ],
        stdin=subprocess.PIPE,
    )
    time.sleep(0.6)
    T0 = time.monotonic()
    return p


class Demo:
    def __init__(self, inp):
        self.i = inp

    def at(self, x, y):
        return WIN_X + x, WIN_Y + y

    def wait(self, s):
        time.sleep(s)

    def go(self, x, y, dur=0.8):
        ax, ay = self.at(x, y)
        self.i.move(ax, ay, dur)

    def click(self, x, y, dur=0.8, n=1, button=1):
        self.go(x, y, dur)
        time.sleep(0.12)
        for k in range(n):
            self.i.click(button)
            if k < n - 1:
                time.sleep(0.09)
        time.sleep(0.15)

    def type(self, text, delay=0.055):
        self.i.type(text, delay=delay)

    def cmd(self, text, settle=1.0):
        self.type(text)
        time.sleep(0.25)
        self.i.press("Return")
        time.sleep(settle)

    def drag(self, x0, y0, x1, y1, dur=1.0, hold=0.5):
        self.go(x0, y0, 0.7)
        time.sleep(0.15)
        self.i.button(1, True)
        time.sleep(0.12)
        ax0, ay0 = self.at(x0, y0)
        self.i.move(ax0 + 14, ay0 + 4, 0.18)
        self.go(x1, y1, dur)
        time.sleep(hold)
        self.i.button(1, False)
        time.sleep(0.3)


def story(d):
    mark("start")
    d.go(WIN_W * 0.6, WIN_H * 0.55, 0.01)
    d.wait(1.6)

    mark("act1-log")
    d.click(WIN_W * 0.5, WIN_H * 0.45, 0.9)
    d.cmd("gl", 2.0)

    mark("act2-split-right")
    d.click(WIN_W - 56, 70, 1.0)
    d.wait(0.7)
    d.click(WIN_W * 0.75, WIN_H * 0.5, 0.7)
    d.cmd("serve.sh", 2.6)

    mark("act3-split-down")
    d.click(WIN_W - 26, 70, 0.9)
    d.wait(0.7)
    d.click(WIN_W * 0.75, WIN_H * 0.8, 0.7)
    d.cmd("tests.sh", 3.0)

    mark("act4-new-tab")
    d.click(700, 70, 1.0, n=2)
    d.wait(0.6)
    d.cmd("build.sh", 2.4)

    mark("act5-drag-split")
    d.drag(T2_X, 70, 580, 862, dur=1.3, hold=0.9)
    d.wait(1.2)

    mark("act6-rename-tab")
    d.click(340, 70, 1.0, button=3)
    d.wait(0.8)
    d.click(340 + 70, 70 + 26, 0.6)
    d.wait(0.5)
    d.type("api logs", delay=0.07)
    d.i.press("Return")
    d.wait(1.4)

    mark("act7-search")
    d.click(1260, 250, 1.0)
    d.i.combo("Control_L", "Shift_L", "f")
    d.wait(0.5)
    d.type("401", delay=0.12)
    d.wait(1.6)
    d.i.press("Return")
    d.wait(0.8)
    d.i.press("Return")
    d.wait(1.0)
    d.i.press("Escape")
    d.wait(0.8)

    mark("act8-zoom")
    d.click(560, 300, 0.9)
    for _ in range(3):
        d.i.combo("Control_L", "equal")
        d.wait(0.5)
    d.wait(1.2)
    for _ in range(3):
        d.i.combo("Control_L", "minus")
        d.wait(0.4)
    d.wait(0.9)

    mark("act9-select")
    d.click(*cell(40, 1), 0.9, n=2)
    d.wait(1.1)
    d.click(*cell(12, 3), 0.7, n=3)
    d.wait(1.0)
    d.click(*cell(30, 3), 0.5, button=3)
    d.wait(1.8)
    d.i.press("Escape")
    d.wait(0.8)

    mark("act10-workspaces")
    d.click(120, WIN_H - 36, 1.2)
    d.wait(0.8)
    d.cmd("cd ../web-app && ls -a", 1.4)
    d.click(120, ROW2_Y, 1.0, button=3)
    d.wait(0.9)
    d.click(120 + 60, ROW2_Y + 24, 0.6)
    d.wait(0.4)
    d.type("web-app", delay=0.07)
    d.i.press("Return")
    d.wait(1.2)
    d.click(120, ROW2_Y, 0.6, button=3)
    d.wait(0.8)
    d.click(120 + SWATCH_X[3], ROW2_Y + SWATCH_DY, 0.7)
    d.wait(1.3)
    d.i.combo("Alt_L", "1")
    d.wait(1.6)
    d.i.combo("Alt_L", "2")
    d.wait(1.4)
    d.i.combo("Alt_L", "1")
    d.wait(1.6)

    mark("end")
    d.wait(1.2)


T2_X = 530
CELL_W, CELL_H = 9, 21
ROW2_Y = 171
SWATCH_X = [27 + 25 * i for i in range(9)]
SWATCH_DY = 78


def cell(col, row, pane_x=246):
    return pane_x + 14 + col * CELL_W + CELL_W / 2, 88 + 14 + row * CELL_H + CELL_H / 2


def main():
    signal.signal(signal.SIGINT, lambda *a: (cleanup(), sys.exit(1)))
    subprocess.run([str(HERE / "setup_demo_home.sh")], check=True, stdout=subprocess.DEVNULL)
    start_display()
    inp = Input(DISPLAY)
    paint_root(inp)
    set_root_cursor()
    inp.warp(SCREEN_W // 2, SCREEN_H // 2)
    launch_lmux(inp)
    for _ in range(2):
        inp.combo("Control_L", "equal")
        time.sleep(0.35)
    time.sleep(0.8)
    raw = OUT / "raw.mp4"
    ff = start_ffmpeg(raw)
    try:
        story(Demo(inp))
    finally:
        try:
            ff.stdin.write(b"q")
            ff.stdin.flush()
            ff.wait(timeout=20)
        except Exception:
            pass
        cleanup()
    (OUT / "marks.json").write_text(json.dumps(marks, indent=2))
    print("wrote", raw)


if __name__ == "__main__":
    main()
