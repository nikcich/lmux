use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gtk4::gio;
use gtk4::prelude::*;
use serde::{Deserialize, Serialize};
use toml_edit::{value, DocumentMut};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TerminalCfg {
    pub font_family: String,
    pub font_size: f64,
    pub cursor_style: String,
    pub cursor_blink: String,
    pub scrollback_lines: u64,
    pub copy_on_select: bool,
    pub shell: String,
    pub bell: String,
}

impl Default for TerminalCfg {
    fn default() -> Self {
        Self {
            font_family: String::new(),
            font_size: 10.0,
            cursor_style: "auto".into(),
            cursor_blink: "auto".into(),
            scrollback_lines: 10000,
            copy_on_select: false,
            shell: String::new(),
            bell: "both".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeCfg {
    pub name: String,
    pub background: String,
    pub foreground: String,
    pub cursor: String,
    pub selection: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiCfg {
    pub font_family: String,
    pub font_scale: u32,
}

impl Default for UiCfg {
    fn default() -> Self {
        Self { font_family: String::new(), font_scale: 100 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowCfg {
    pub restore_session: bool,
    pub confirm_close: bool,
    pub check_updates: bool,
    /// What to do with an agent (Claude Code, Codex) that was running at the last quit: `prefill` types the resume
    /// command at the prompt without running it, `run` runs it, `off` does nothing.
    pub resume_agents: String,
    /// Also type back (never run) the foreground command that was running in each tab.
    pub restore_commands: bool,
}

impl Default for WindowCfg {
    fn default() -> Self {
        Self { restore_session: true, confirm_close: true, check_updates: true, resume_agents: "prefill".into(), restore_commands: false }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NotifyCfg {
    pub desktop: bool,
    pub ring: bool,
    pub sound: bool,
    pub sound_volume: u32,
    pub bell_marks_unread: bool,
    pub agent_hooks: bool,
}

impl Default for NotifyCfg {
    fn default() -> Self {
        Self { desktop: true, ring: true, sound: true, sound_volume: 100, bell_marks_unread: true, agent_hooks: true }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub terminal: TerminalCfg,
    pub theme: ThemeCfg,
    pub ui: UiCfg,
    pub window: WindowCfg,
    pub notifications: NotifyCfg,
    pub keys: std::collections::BTreeMap<String, String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            terminal: TerminalCfg::default(),
            theme: ThemeCfg { name: "lmux-dark".into(), ..Default::default() },
            ui: UiCfg::default(),
            window: WindowCfg::default(),
            notifications: NotifyCfg::default(),
            keys: Default::default(),
        }
    }
}

pub const TEMPLATE: &str = r##"# lmux configuration. Edit here or in Settings (Ctrl+,); changes apply as soon as you save.

[terminal]
# Leave font_family empty to pick the best installed monospace font.
font_family = ""
font_size = 10.0              # points
cursor_style = "auto"         # auto | block | bar | underline
cursor_blink = "auto"         # auto | on | off
scrollback_lines = 10000      # 0 = unlimited
copy_on_select = false        # also copy selections to the clipboard
shell = ""                    # empty = $SHELL
bell = "both"                 # both | visual | sound | none

[theme]
# Built in: lmux-dark, tokyo-night, dracula, nord, gruvbox-dark, solarized-dark, catppuccin-mocha, one-dark
name = "lmux-dark"
# Optional overrides, e.g. background = "#101014"
background = ""
foreground = ""
cursor = ""
selection = ""

[ui]
# The font for the sidebar, tabs, menus and dialogs. Empty = Inter (falls back to your system font).
font_family = ""
font_scale = 100              # percent, 70-160

[window]
restore_session = true        # reopen your workspaces, tabs and splits
confirm_close = true          # ask before closing busy workspaces or the last terminal
resume_agents = "prefill"     # prefill | run | off: bring back Claude Code / Codex conversations that were running at quit
restore_commands = false      # also type back (never run) the command that was running in each tab
check_updates = true          # look for a newer release on GitHub at startup (only shows a link; never installs)

[notifications]
desktop = true                # desktop notifications for terminal/agent alerts
ring = true                   # highlight panes that need attention
sound = true                  # play a sound when a notification arrives unseen
sound_volume = 100            # 0-100, relative to your system volume
bell_marks_unread = true      # a terminal bell in an unfocused pane counts as unread
agent_hooks = true            # `claude` and `codex` run in an lmux terminal report their status (working, needs you, done)

[keys]
# Override shortcuts, e.g. split_right = "ctrl+shift+d"
"##;

pub type Rgb = [u8; 3];

#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub bg: Rgb,
    pub fg: Rgb,
    pub cursor: Option<Rgb>,
    pub selection: Rgb,
    pub palette16: Option<[Rgb; 16]>,
}

pub const THEME_NAMES: &[&str] = &["lmux-dark", "tokyo-night", "dracula", "nord", "gruvbox-dark", "solarized-dark", "catppuccin-mocha", "one-dark"];

pub fn hex(s: &str) -> Option<Rgb> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

fn pal(list: [&str; 16]) -> Option<[Rgb; 16]> {
    let mut out = [[0u8; 3]; 16];
    for (i, h) in list.iter().enumerate() {
        out[i] = hex(h)?;
    }
    Some(out)
}

pub fn builtin_theme(name: &str) -> Theme {
    let t = |bg: &str, fg: &str, sel: &str, cur: Option<&str>, p: Option<[&str; 16]>| Theme {
        bg: hex(bg).unwrap(),
        fg: hex(fg).unwrap(),
        selection: hex(sel).unwrap(),
        cursor: cur.and_then(hex),
        palette16: p.and_then(pal),
    };
    match name {
        "tokyo-night" => t("#1a1b26", "#c0caf5", "#33467c", Some("#c0caf5"), Some(["#15161e", "#f7768e", "#9ece6a", "#e0af68", "#7aa2f7", "#bb9af7", "#7dcfff", "#a9b1d6", "#414868", "#f7768e", "#9ece6a", "#e0af68", "#7aa2f7", "#bb9af7", "#7dcfff", "#c0caf5"])),
        "dracula" => t("#282a36", "#f8f8f2", "#44475a", Some("#f8f8f2"), Some(["#21222c", "#ff5555", "#50fa7b", "#f1fa8c", "#bd93f9", "#ff79c6", "#8be9fd", "#f8f8f2", "#6272a4", "#ff6e6e", "#69ff94", "#ffffa5", "#d6acff", "#ff92df", "#a4ffff", "#ffffff"])),
        "nord" => t("#2e3440", "#d8dee9", "#434c5e", Some("#d8dee9"), Some(["#3b4252", "#bf616a", "#a3be8c", "#ebcb8b", "#81a1c1", "#b48ead", "#88c0d0", "#e5e9f0", "#4c566a", "#bf616a", "#a3be8c", "#ebcb8b", "#81a1c1", "#b48ead", "#8fbcbb", "#eceff4"])),
        "gruvbox-dark" => t("#282828", "#ebdbb2", "#504945", Some("#ebdbb2"), Some(["#282828", "#cc241d", "#98971a", "#d79921", "#458588", "#b16286", "#689d6a", "#a89984", "#928374", "#fb4934", "#b8bb26", "#fabd2f", "#83a598", "#d3869b", "#8ec07c", "#ebdbb2"])),
        "solarized-dark" => t("#002b36", "#839496", "#073642", Some("#93a1a1"), Some(["#073642", "#dc322f", "#859900", "#b58900", "#268bd2", "#d33682", "#2aa198", "#eee8d5", "#002b36", "#cb4b16", "#586e75", "#657b83", "#839496", "#6c71c4", "#93a1a1", "#fdf6e3"])),
        "catppuccin-mocha" => t("#1e1e2e", "#cdd6f4", "#45475a", Some("#f5e0dc"), Some(["#45475a", "#f38ba8", "#a6e3a1", "#f9e2af", "#89b4fa", "#f5c2e7", "#94e2d5", "#bac2de", "#585b70", "#f38ba8", "#a6e3a1", "#f9e2af", "#89b4fa", "#f5c2e7", "#94e2d5", "#a6adc8"])),
        "one-dark" => t("#282c34", "#abb2bf", "#3e4451", Some("#528bff"), Some(["#282c34", "#e06c75", "#98c379", "#e5c07b", "#61afef", "#c678dd", "#56b6c2", "#abb2bf", "#5c6370", "#e06c75", "#98c379", "#e5c07b", "#61afef", "#c678dd", "#56b6c2", "#ffffff"])),
        _ => t("#1e1e20", "#dcdcdc", "#3d4a6b", None, None),
    }
}

pub fn resolve_theme(cfg: &Config) -> Theme {
    let mut th = builtin_theme(&cfg.theme.name);
    if let Some(c) = hex(&cfg.theme.background) {
        th.bg = c;
    }
    if let Some(c) = hex(&cfg.theme.foreground) {
        th.fg = c;
    }
    if let Some(c) = hex(&cfg.theme.cursor) {
        th.cursor = Some(c);
    }
    if let Some(c) = hex(&cfg.theme.selection) {
        th.selection = c;
    }
    th
}

pub fn palette256(th: &Theme) -> Option<[Rgb; 256]> {
    let base = th.palette16?;
    let mut out = [[0u8; 3]; 256];
    out[..16].copy_from_slice(&base);
    let steps = [0u8, 95, 135, 175, 215, 255];
    for i in 0..216usize {
        out[16 + i] = [steps[i / 36], steps[(i / 6) % 6], steps[i % 6]];
    }
    for i in 0..24usize {
        let v = 8 + 10 * i as u8;
        out[232 + i] = [v, v, v];
    }
    Some(out)
}

const BASE_BG: Rgb = [0x1e, 0x1e, 0x20];
const BASE_FG: Rgb = [0xdc, 0xdc, 0xdc];

fn lum(c: Rgb) -> f64 {
    (c[0] as f64 + c[1] as f64 + c[2] as f64) / 3.0
}

fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let f = |x: u8, y: u8| (x as f64 + (y as f64 - x as f64) * t).round().clamp(0.0, 255.0) as u8;
    [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2])]
}

/// Retints every grey in the stylesheet relative to the theme: darker-than-background greys keep their offset from
/// the background, lighter ones are interpolated between the theme's background and foreground. Colored values
/// (accent blue, red close button, ribbons) are left alone.
pub fn remap_css(css: &str, bg: Rgb, fg: Rgb) -> String {
    if bg == BASE_BG && fg == BASE_FG {
        return css.to_string();
    }
    let bytes = css.as_bytes();
    let mut out = String::with_capacity(css.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'#' && i + 7 <= bytes.len() && css[i + 1..i + 7].chars().all(|c| c.is_ascii_hexdigit()) {
            let after_hex = bytes.get(i + 7).map_or(true, |b| !b.is_ascii_hexdigit());
            if after_hex {
                if let Some(c) = hex(&css[i + 1..i + 7]) {
                    let sat = c.iter().max().unwrap() - c.iter().min().unwrap();
                    if sat <= 14 {
                        let l = lum(c);
                        let base_l = lum(BASE_BG);
                        let n = if l <= base_l + 6.0 {
                            let d = |k: usize| (bg[k] as i32 + c[k] as i32 - BASE_BG[k] as i32).clamp(0, 255) as u8;
                            [d(0), d(1), d(2)]
                        } else {
                            let t = ((l - base_l) / (lum(BASE_FG) - base_l)).clamp(0.0, 1.15);
                            mix(bg, fg, t)
                        };
                        out.push_str(&format!("#{:02x}{:02x}{:02x}", n[0], n[1], n[2]));
                        i += 7;
                        continue;
                    }
                }
            }
        }
        let ch = css[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Applies the interface font settings to the stylesheet: swaps in the chosen family ahead of the default stack and
/// scales every pixel font size.
pub fn apply_ui_font(css: &str, family: &str, scale_pct: u32) -> String {
    let mut out = css.to_string();
    let family: String = family.chars().filter(|c| !matches!(c, '"' | '\'' | ';' | '{' | '}' | '\\')).collect();
    let family = family.trim();
    if !family.is_empty() {
        out = out.replacen("font-family: 'Inter', 'Noto Sans', sans-serif;", &format!("font-family: \"{family}\", 'Inter', 'Noto Sans', sans-serif;"), 1);
    }
    let scale = scale_pct.clamp(70, 160);
    if scale == 100 {
        return out;
    }
    let factor = scale as f64 / 100.0;
    let mut res = String::with_capacity(out.len() + 64);
    let mut rest = out.as_str();
    while let Some(i) = rest.find("font-size:") {
        let after = &rest[i + "font-size:".len()..];
        let trimmed = after.trim_start();
        let ws = after.len() - trimmed.len();
        let num_len = trimmed.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(0);
        if num_len > 0 && trimmed[num_len..].starts_with("px") {
            let n: f64 = trimmed[..num_len].parse().unwrap_or(13.0);
            res.push_str(&rest[..i + "font-size:".len() + ws]);
            res.push_str(&format!("{:.1}", n * factor));
            rest = &trimmed[num_len..];
        } else {
            res.push_str(&rest[..i + "font-size:".len()]);
            rest = after;
        }
    }
    res.push_str(rest);
    res
}

pub fn path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("lmux").join("config.toml")
}

pub fn parse(text: &str) -> Result<Config, String> {
    toml_edit::de::from_str::<Config>(text).map_err(|e| e.to_string())
}

type Sub = Rc<dyn Fn(&Config)>;

struct State {
    cfg: Config,
    error: Option<String>,
    subs: Vec<Sub>,
    monitor: Option<gio::FileMonitor>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State { cfg: Config::default(), error: None, subs: Vec::new(), monitor: None });
}

pub fn current() -> Config {
    STATE.with(|s| s.borrow().cfg.clone())
}

pub fn last_error() -> Option<String> {
    STATE.with(|s| s.borrow().error.clone())
}

pub fn subscribe(f: impl Fn(&Config) + 'static) {
    STATE.with(|s| s.borrow_mut().subs.push(Rc::new(f)));
}

fn notify_all() {
    let (cfg, subs) = STATE.with(|s| {
        let s = s.borrow();
        (s.cfg.clone(), s.subs.clone())
    });
    for f in subs {
        f(&cfg);
    }
}

pub fn reload() {
    let p = path();
    let Ok(text) = std::fs::read_to_string(&p) else { return };
    match parse(&text) {
        Ok(cfg) => {
            let changed = STATE.with(|s| {
                let mut s = s.borrow_mut();
                let changed = s.cfg != cfg;
                s.cfg = cfg;
                s.error = None;
                changed
            });
            if changed {
                notify_all();
            }
        }
        Err(e) => {
            STATE.with(|s| s.borrow_mut().error = Some(e));
            notify_all();
        }
    }
}

pub fn init() {
    let p = path();
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if !p.exists() {
        let _ = std::fs::write(&p, TEMPLATE);
    }
    reload();
    let file = gio::File::for_path(&p);
    if let Ok(mon) = file.monitor_file(gio::FileMonitorFlags::NONE, None::<&gio::Cancellable>) {
        mon.connect_changed(|_, _, _, _| reload());
        STATE.with(|s| s.borrow_mut().monitor = Some(mon));
    }
}

/// Writes one value into config.toml (keeping comments and unrelated keys) and applies it immediately.
pub fn set(section: &str, key: &str, v: toml_edit::Value) {
    let p = path();
    let text = std::fs::read_to_string(&p).unwrap_or_else(|_| TEMPLATE.to_string());
    let mut doc: DocumentMut = text.parse().unwrap_or_else(|_| TEMPLATE.parse().unwrap());
    if doc.get(section).and_then(|t| t.as_table()).is_none() {
        doc[section] = toml_edit::table();
    }
    doc[section][key] = value(v);
    let tmp = p.with_extension("toml.tmp");
    if std::fs::write(&tmp, doc.to_string()).is_ok() {
        let _ = std::fs::rename(&tmp, &p);
    }
    reload();
}

pub fn set_str(section: &str, key: &str, v: &str) {
    set(section, key, toml_edit::Value::from(v));
}

pub fn set_bool(section: &str, key: &str, v: bool) {
    set(section, key, toml_edit::Value::from(v));
}

pub fn set_f64(section: &str, key: &str, v: f64) {
    set(section, key, toml_edit::Value::from(v));
}

pub fn set_int(section: &str, key: &str, v: i64) {
    set(section, key, toml_edit::Value::from(v));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_parses_to_defaults() {
        assert_eq!(parse(TEMPLATE).unwrap(), Config::default());
    }

    #[test]
    fn ui_font_swaps_the_family_and_scales_sizes() {
        let css = "window { font-family: 'Inter', 'Noto Sans', sans-serif; font-size: 13px; } .a { font-size: 11px; } .b { font-family: monospace; font-size: 1em; }";
        assert_eq!(apply_ui_font(css, "", 100), css);
        let f = apply_ui_font(css, "Cantarell", 100);
        assert!(f.contains("font-family: \"Cantarell\", 'Inter'"), "{f}");
        assert!(f.contains("font-size: 13px"));
        let s = apply_ui_font(css, "", 120);
        assert!(s.contains("font-size: 15.6px") && s.contains("font-size: 13.2px"), "{s}");
        assert!(s.contains("font-size: 1em"), "non-px sizes are left alone");
        assert!(apply_ui_font(css, "", 5000).contains("font-size: 20.8px"), "scale is clamped to 160%");
        let evil = apply_ui_font(css, "Evil\"; } * { x: y", 100);
        assert!(!evil.contains("* {"), "{evil}");
    }

    #[test]
    fn partial_files_fall_back_to_defaults_and_bad_files_error() {
        let c = parse("[terminal]\nfont_size = 12.5\n").unwrap();
        assert_eq!(c.terminal.font_size, 12.5);
        assert_eq!(c.terminal.scrollback_lines, 10000);
        assert!(parse("[terminal\nfont_size = ").is_err());
    }

    #[test]
    fn theme_overrides_and_palette() {
        let mut c = Config::default();
        c.theme.name = "dracula".into();
        c.theme.background = "#101010".into();
        let th = resolve_theme(&c);
        assert_eq!(th.bg, [16, 16, 16]);
        assert_eq!(th.fg, hex("#f8f8f2").unwrap());
        let p = palette256(&th).unwrap();
        assert_eq!(p[1], hex("#ff5555").unwrap());
        assert_eq!(p[16], [0, 0, 0]);
        assert_eq!(p[231], [255, 255, 255]);
        assert_eq!(p[232], [8, 8, 8]);
        assert!(palette256(&builtin_theme("lmux-dark")).is_none());
        assert_eq!(builtin_theme("nonsense"), builtin_theme("lmux-dark"));
        for n in THEME_NAMES {
            builtin_theme(n);
        }
    }

    #[test]
    fn css_remap_is_identity_for_the_base_theme_and_keeps_colors() {
        let css = ".a { background: #1b1b19; color: #ececE4; border: 1px solid #3a3a36; } .b { background: #0a84ff; } .c { color: rgba(255,255,255,0.7); }";
        assert_eq!(remap_css(css, BASE_BG, BASE_FG), css);
        let out = remap_css(css, hex("#002b36").unwrap(), hex("#839496").unwrap());
        assert!(out.contains("#0a84ff"));
        assert!(out.contains("rgba(255,255,255,0.7)"));
        assert!(!out.contains("#1b1b19"));
        let dark = remap_css("x { color: #1b1b19; }", hex("#002b36").unwrap(), hex("#839496").unwrap());
        let c = hex(&dark[dark.find('#').unwrap() + 1..dark.find('#').unwrap() + 7]).unwrap();
        assert!(c[2] < 0x36, "chrome should be darker than the theme background, got {c:?}");
    }

    #[test]
    fn set_edits_one_value_and_preserves_comments_and_unknown_keys() {
        let dir = std::env::temp_dir().join(format!("lmux-cfg-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let p = path();
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "# my notes\n[terminal]\nfont_size = 11.0  # bigger\n\n[custom]\nkeep = 1\n").unwrap();
        set_str("theme", "name", "nord");
        set_bool("terminal", "copy_on_select", true);
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.contains("# my notes"), "{text}");
        assert!(text.contains("# bigger"), "{text}");
        assert!(text.contains("keep = 1"), "{text}");
        let cfg = parse(&text).unwrap();
        assert_eq!(cfg.theme.name, "nord");
        assert!(cfg.terminal.copy_on_select);
        assert_eq!(cfg.terminal.font_size, 11.0);
        assert_eq!(current().theme.name, "nord");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
