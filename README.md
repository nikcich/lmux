
https://github.com/user-attachments/assets/486e6c3a-f5b4-4f74-9e52-b12c6bf315b6

# lmux

A Linux terminal multiplexer in the spirit of [cmux](https://github.com/manaflow-ai/cmux): vertical workspaces,
tabbed split panes, drag-and-drop tabs. Rust + GTK4, with terminal emulation from
[libghostty-vt](https://github.com/ghostty-org/ghostty).

## Build

Requirements:

- Rust (stable) and GTK4 development files (`libgtk-4-dev`, Pango/Cairo)
- [Zig 0.17.0](https://ziglang.org/download/) on `PATH` (Ghostty's pinned minimum; builds libghostty-vt)
- `fontconfig`; optional fonts: Inter (UI) and JetBrains Mono (terminal), with sensible fallbacks

```sh
git clone --recurse-submodules git@github.com:nikcich/lmux.git
cd lmux
cargo build --release   # build.rs runs `zig build -Demit-lib-vt` on the vendored Ghostty
./target/release/lmux
```

## Shortcuts

| Action | Keys |
| --- | --- |
| New workspace / tab | `Ctrl+Shift+N` / `Ctrl+Shift+T` |
| Split right / down | `Ctrl+Shift+D` / `Ctrl+Shift+E` |
| Close tab | `Ctrl+Shift+W` |
| Next / previous tab | `Ctrl+Tab` / `Ctrl+Shift+Tab` |
| Workspaces | `Ctrl+PageUp/Down`, `Alt+1..9` |
| Toggle sidebar | `Ctrl+Shift+B` |
| Copy / paste | `Ctrl+Shift+C` / `Ctrl+Shift+V` (middle-click pastes selection) |
| Find | `Ctrl+Shift+F` |
| Zoom | `Ctrl+=` / `Ctrl+-` / `Ctrl+0` |
| Scrollback | `Shift+PageUp/Down/Home/End` |
| Open link | `Ctrl+click` |

Right-click a tab, workspace, or the terminal for context menus. Double-click empty tab-bar space for a new tab.

## Status

MVP. Not yet implemented: notifications and attention rings, inline images (kitty graphics/sixel), kitty keyboard
protocol, config file, session restore.
