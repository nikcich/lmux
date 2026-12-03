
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
| Move workspace up / down | `Ctrl+Shift+PageUp/Down` (or drag it in the sidebar) |
| Focus neighboring pane | `Ctrl+Alt+Arrows` |
| Move the nearest divider | `Ctrl+Alt+Shift+Arrows` |
| Zoom a pane / restore | `Ctrl+Shift+Enter` |
| Jump to latest unread | `Ctrl+Shift+U` |
| Settings | `Ctrl+,` |
| Toggle sidebar | `Ctrl+Shift+B` |
| Copy / paste | `Ctrl+Shift+C` / `Ctrl+Shift+V` (middle-click pastes selection) |
| Find | `Ctrl+Shift+F` |
| Zoom | `Ctrl+=` / `Ctrl+-` / `Ctrl+0` |
| Scrollback | `Shift+PageUp/Down/Home/End` |
| Open link | `Ctrl+click` |

Right-click a tab, workspace, or the terminal for context menus. Double-click empty tab-bar space for a new tab.

Every shortcut can be changed or turned off under `[keys]` in the config file (see below).

## Configuration

Open **Settings** (`Ctrl+,` or the gear in the top bar) or edit `~/.config/lmux/config.toml`. Both change the same
file and apply live: terminal font and size, the interface font and text size (sidebar, tabs, menus, dialogs), one of eight
themes (that also retint the window), cursor shape and blinking,
scrollback, copy-on-select, bell, shell, and the options below. Hand edits keep your comments, and a file with a typo
is ignored (Settings shows why) until you fix it.

```toml
[theme]
name = "tokyo-night"      # lmux-dark, tokyo-night, dracula, nord, gruvbox-dark, solarized-dark, catppuccin-mocha, one-dark
background = "#101014"    # optional overrides

[keys]
split_right = "ctrl+alt+r"
zoom_pane = ""            # an empty string turns a shortcut off
```

## Sessions

lmux reopens where you left off: workspaces (order, names, colors), split layout and divider positions, tabs (with
custom names and working directories), the selected workspace, and window size. Shells start fresh in their saved
directories. Turn it off with `restore_session = false` in `[window]`, or start clean once with `LMUX_NO_RESTORE=1`.

**Agents come back too.** If Claude Code or Codex was running in a tab when you quit, lmux remembers its conversation
id (reported by the hooks) and, after the restart, types `claude --resume <id>` (or `codex resume <id>`) at that tab's
prompt without pressing Enter, so a restart never launches a pile of agents on its own. The workspace card shows
"↺ Claude ready to resume" (or "was waiting on you" if it needed you when you quit) until it is running again. Press
Enter to continue, or clear the line. Without an id it falls back to `claude --continue` / `codex resume --last`. If you
used `lmux setup claude`, run it again once to pick up the session-reporting hooks.

```toml
[window]
resume_agents = "prefill"   # prefill | run (press Enter for you) | off
restore_commands = false    # also type back (never run) the plain command that was running in each tab
```

## Agent notifications

Know which terminal needs you. A pane gets a blue ring, its tab a dot, its workspace card an unread badge and the
message, and the bell in the top bar a count (click it for the list). Looking at the pane clears it, and
`Ctrl+Shift+U` jumps to the latest one. When lmux is not focused you also get a desktop notification.

Notifications come from:

- the terminal escape sequences OSC 9 and OSC 777 (`printf '\e]9;Build finished\a'`),
- a terminal bell in a pane you are not looking at (configurable),
- the `lmux notify` command, which targets the terminal you run it in:

```sh
lmux notify --title "Deploy" "Finished in 41s"
```

**Claude Code and Codex** work with no setup: lmux puts small `claude` and `codex` wrappers first on `PATH` in its
terminals, and they start the real program with lmux's hooks injected (merged with your own settings; nothing on disk
changes, and outside lmux they do nothing). You get the notification when it finishes or needs you, and the workspace
card shows a live "● Claude working" / "● Claude needs you" line. Turn the wrappers off with `agent_hooks = false` in
`[notifications]` or `LMUX_AGENT_HOOKS_DISABLED=1`. Codex's `notify` setting is replaced for the session unless your
`~/.codex/config.toml` already sets one; Codex only reports when a turn finishes, so it has no "working" line. The
wrappers cannot help if your shell startup reorders `PATH` so a different binary wins, or if you launch by full path. In
that case write the Claude hooks into `~/.claude/settings.json` once (turn the wrappers off to avoid double alerts):

```sh
lmux setup claude
```

Or add a subset by hand:

```json
{
  "hooks": {
    "Notification": [{ "hooks": [{ "type": "command", "command": "lmux notify --title 'Claude Code' --body 'Needs your attention' || true" }] }],
    "Stop":         [{ "hooks": [{ "type": "command", "command": "lmux notify --title 'Claude Code' --body 'Finished' || true" }] }]
  }
}
```

Any other agent or script that can run a command works the same way. Each terminal gets `LMUX_TAB_ID` and
`LMUX_SOCKET` in its environment; the socket is private to your user.

## Status

Not yet implemented: inline images (kitty graphics/sixel), kitty keyboard protocol.

## Scripting

Everything above runs over a local socket, and `lmux` is its command line. Inside an lmux terminal each command acts on
that terminal; add `--tab ID` to target another (ids come from `lmux list`).

```sh
lmux list [--json]                      # workspaces, tabs, directories, agent status
lmux new-workspace --name api --cwd ~/code/api   # prints the new tab's id
lmux split right|down                   # prints the new tab's id
lmux new-tab
lmux send --tab 7 "cargo test"          # types it and presses Enter (--no-enter to just type)
lmux status working --agent MyAgent     # working | waiting | idle | clear: the workspace card line
lmux focus 7
lmux close 7
```

An agent can use these to spin up a workspace per task and drive it. `lmux status` is also how your own tools can show
progress on the card.
