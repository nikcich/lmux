# lmux demo video

Records a scripted tour of lmux and turns it into `out/lmux-demo.mp4` (1920x1080, 60 fps, ~145 s).

No screen-recording of your real desktop: lmux runs in a nested X server (Xephyr) with a throwaway `$HOME`
(`/tmp/lmux-demo-home`, a fake `acme-api` project with a real git history), real mouse and keyboard events are
injected with XTEST, and ffmpeg captures the nested display, cursor included.

```sh
cargo build --release                      # from the repo root
cd demo-video/capture
python3 -m venv .venv && .venv/bin/pip install python-xlib   # once
.venv/bin/python record.py                 # -> ../out/raw.mp4 + marks.json
.venv/bin/python compose.py                # -> ../out/lmux-demo.mp4 (title, captions, outro)
```

Needs `Xephyr`, `ffmpeg` (with `drawtext`), and the Inter fonts in `~/.local/share/fonts/lmux` for the captions.
lmux runs with its own `LMUX_APP_ID` and `XDG_RUNTIME_DIR`, so it never talks to an lmux you already have open.
A Xephyr window briefly appears on your desktop while recording; leave the mouse alone.

- `record.py` holds the story (`story()`): `d.click`, `d.cmd`, `d.drag`, `d.type`, and `mark("name")` for captions.
  Coordinates are relative to the 1600x900 lmux window.
- `compose.py` maps marks to captions (`CAPTIONS`) and adds the intro/outro cards.
- `setup_demo_home.sh` rebuilds the sandbox project, prompt and sample scripts.
- lmux runs with `GSK_RENDERER=cairo` (Xephyr has no GL) and the hidden `LMUX_WINDOW_SIZE=WxH` option.
