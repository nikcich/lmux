import math
import time

from Xlib import X, XK, display
from Xlib.ext import xtest


def ease(p):
    return p * p * (3 - 2 * p)


class Input:
    def __init__(self, disp=None):
        self.d = display.Display(disp)
        self.root = self.d.screen().root
        self.x, self.y = 0, 0
        self.listeners = []

    def _flush(self):
        self.d.sync()

    def warp(self, x, y):
        self.x, self.y = int(x), int(y)
        xtest.fake_input(self.d, X.MotionNotify, x=self.x, y=self.y)
        self._flush()

    def move(self, x, y, duration=0.6, fps=60, on_step=None):
        sx, sy = self.x, self.y
        dist = math.hypot(x - sx, y - sy)
        duration = max(0.12, duration if duration else dist / 1800)
        steps = max(2, int(duration * fps))
        t0 = time.monotonic()
        for i in range(1, steps + 1):
            p = ease(i / steps)
            self.warp(sx + (x - sx) * p, sy + (y - sy) * p)
            if on_step:
                on_step(self.x, self.y)
            target = t0 + duration * i / steps
            delay = target - time.monotonic()
            if delay > 0:
                time.sleep(delay)

    def button(self, n, down):
        xtest.fake_input(self.d, X.ButtonPress if down else X.ButtonRelease, n)
        self._flush()

    def click(self, n=1, hold=0.06):
        self.button(n, True)
        time.sleep(hold)
        self.button(n, False)

    def scroll(self, clicks, delay=0.05):
        b = 4 if clicks > 0 else 5
        for _ in range(abs(clicks)):
            self.button(b, True)
            self.button(b, False)
            time.sleep(delay)

    def _keycode(self, keysym_name):
        ks = XK.string_to_keysym(keysym_name)
        code = self.d.keysym_to_keycode(ks)
        if code == 0:
            raise ValueError(f"no keycode for {keysym_name}")
        return code

    def key_down(self, name):
        xtest.fake_input(self.d, X.KeyPress, self._keycode(name))
        self._flush()

    def key_up(self, name):
        xtest.fake_input(self.d, X.KeyRelease, self._keycode(name))
        self._flush()

    def combo(self, *names, hold=0.05):
        for n in names:
            self.key_down(n)
            time.sleep(0.015)
        time.sleep(hold)
        for n in reversed(names):
            self.key_up(n)
            time.sleep(0.015)

    def press(self, name):
        self.combo(name, hold=0.03)

    CHAR_SYMS = {
        " ": "space", "\n": "Return", "\t": "Tab", "-": "minus", "_": "underscore", ".": "period", ",": "comma",
        "/": "slash", "\\": "backslash", ":": "colon", ";": "semicolon", "'": "apostrophe", '"': "quotedbl",
        "=": "equal", "+": "plus", "*": "asterisk", "(": "parenleft", ")": "parenright", "[": "bracketleft",
        "]": "bracketright", "{": "braceleft", "}": "braceright", "<": "less", ">": "greater", "|": "bar",
        "&": "ampersand", "$": "dollar", "#": "numbersign", "@": "at", "!": "exclam", "?": "question",
        "%": "percent", "^": "asciicircum", "~": "asciitilde", "`": "grave",
    }

    def type(self, text, delay=0.045, jitter=0.03):
        import random

        for ch in text:
            name = self.CHAR_SYMS.get(ch, ch)
            ks = XK.string_to_keysym(name)
            code = self.d.keysym_to_keycode(ks)
            if code == 0:
                continue
            index = 0
            for i in range(4):
                if self.d.keycode_to_keysym(code, i) == ks:
                    index = i
                    break
            shift = index in (1, 3)
            if shift:
                self.key_down("Shift_L")
            xtest.fake_input(self.d, X.KeyPress, code)
            xtest.fake_input(self.d, X.KeyRelease, code)
            if shift:
                self.key_up("Shift_L")
            self._flush()
            time.sleep(delay + random.random() * jitter)
