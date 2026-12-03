#!/usr/bin/env python3
"""Turns out/raw.mp4 + out/marks.json into out/lmux-demo.mp4: title card, captions, outro."""
import json
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
OUT = HERE.parent / "out"
FONTS = Path.home() / ".local/share/fonts/lmux"
BOLD = FONTS / "Inter-Bold.ttf"
SEMI = FONTS / "Inter-SemiBold.ttf"
REG = FONTS / "Inter-Regular.ttf"
FPS = 60
BG = "0x0e0e11"
ACCENT = "0x4aa3ff"

INTRO, OUTRO, XF = 3.4, 3.8, 0.6

CAPTIONS = [
    ("act1-log", "A real terminal, powered by libghostty"),
    ("act2-split-right", "Split panes right or down"),
    ("act4-new-tab", "Tabs: double-click the bar for a new one"),
    ("act5-drag-split", "Drag a tab to any edge to split"),
    ("act6-rename-tab", "Right-click to rename"),
    ("act7-search", "Search the scrollback   Ctrl+Shift+F"),
    ("act8-zoom", "Zoom   Ctrl +   /   Ctrl −"),
    ("act9-select", "Double-click a word, triple-click a line, right-click to copy"),
    ("act10-panes", "Move focus   Ctrl+Alt+Arrows    Zoom a pane   Ctrl+Shift+Enter"),
    ("act11-workspaces", "Color-coded workspaces   Alt+1…9 to jump"),
    ("act12-scripting", "Script it from any terminal: lmux list, new-workspace, send"),
    ("act13-agent", "Claude Code and Codex report status, with no setup"),
    ("act14-themes", "Settings apply live, with eight themes"),
]


def esc(t):
    return t.replace("\\", "\\\\").replace(":", "\\:").replace("'", "’").replace("%", "\\%")


def fade_alpha(a, b, f=0.35):
    return f"if(lt(t,{a}),0,if(lt(t,{a + f}),(t-{a})/{f},if(lt(t,{b - f}),1,if(lt(t,{b}),({b}-t)/{f},0))))"


def main():
    marks = json.loads((OUT / "marks.json").read_text())
    start = max(0.0, marks["start"] - 0.4)
    end = marks["end"] + 1.0
    main_len = end - start

    names = list(marks)
    caps = []
    for key, text in CAPTIONS:
        a = marks[key] - start + 0.3
        nxt = names[names.index(key) + 1]
        b = min(marks[nxt] - start - 0.1, a + (12.0 if key in ("act12-scripting", "act13-agent", "act14-themes") else 4.6))
        caps.append((a, b, text))

    draws = []
    for a, b, text in caps:
        draws.append(
            f"drawtext=fontfile='{SEMI}':text='{esc(text)}':fontsize=36:fontcolor=white:"
            f"x=(w-text_w)/2:y=1038-text_h/2:alpha='{fade_alpha(round(a, 2), round(b, 2))}'"
        )
    main_chain = f"[0:v]trim=start={start}:end={end},setpts=PTS-STARTPTS,fps={FPS}," + ",".join(draws) + ",format=yuv420p[main]"

    def card(label, title, sub, dur, title_size=132):
        f = fade_alpha(0.0, dur, 0.5)
        return (
            f"color=c={BG}:s=1920x1080:d={dur}:r={FPS},format=yuv420p,"
            f"drawtext=fontfile='{BOLD}':text='{esc(title)}':fontsize={title_size}:fontcolor=white:x=(w-text_w)/2:y=h/2-120:alpha='{f}',"
            f"drawbox=x=(iw-120)/2:y=ih/2+30:w=120:h=5:color={ACCENT}@0.95:t=fill,"
            f"drawtext=fontfile='{REG}':text='{esc(sub)}':fontsize=40:fontcolor=0xa8a8a0:x=(w-text_w)/2:y=h/2+80:alpha='{f}'[{label}]"
        )

    intro = card("intro", "lmux", "Workspaces, tabs, splits and agent status for your terminal", INTRO)
    outro = (
        card("outro", "lmux", "github.com/nikcich/lmux", OUTRO).replace(
            "[outro]", ",drawtext=fontfile='" + str(REG) + "':text='Rust · GTK4 · libghostty':fontsize=30:fontcolor=0x6f6f66:x=(w-text_w)/2:y=h/2+150:alpha='" + fade_alpha(0.0, OUTRO, 0.5) + "'[outro]"
        )
    )

    off1 = INTRO - XF
    off2 = INTRO + main_len - XF - XF
    graph = ";".join(
        [
            main_chain,
            intro,
            outro,
            f"[intro][main]xfade=transition=fade:duration={XF}:offset={off1:.3f}[a]",
            f"[a][outro]xfade=transition=fade:duration={XF}:offset={off2:.3f},format=yuv420p[v]",
        ]
    )
    out = OUT / "lmux-demo.mp4"
    cmd = [
        "ffmpeg", "-y", "-loglevel", "error", "-stats", "-i", str(OUT / "raw.mp4"), "-filter_complex", graph,
        "-map", "[v]", "-c:v", "libx264", "-preset", "slow", "-crf", "17", "-pix_fmt", "yuv420p", "-movflags", "+faststart", str(out),
    ]
    subprocess.run(cmd, check=True)
    total = INTRO + main_len + OUTRO - 2 * XF
    print(f"wrote {out} (~{total:.1f}s)")


if __name__ == "__main__":
    sys.exit(main())
