use std::cell::{Cell, RefCell};
use std::io::{Read, Write};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use gtk4::gdk::{self, ModifierType};
use gtk4::glib::{self, Propagation};
use gtk4::pango;
use gtk4::prelude::*;
use gtk4::{
    gio, DrawingArea, EventControllerKey, EventControllerMotion, EventControllerScroll,
    EventControllerScrollFlags, GestureClick, IMMulticontext,
};
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};

use crate::config::{self, Config, Theme};
use crate::keys;
use crate::term::{
    Autoscroll, CursorStyle, LCell, Term, BLINK, BOLD, FAINT, INVERSE, INVISIBLE, ITALIC, OVERLINE,
    SPACER_HEAD, SPACER_TAIL, STRIKE, WIDE,
};

const PAD: f64 = 14.0;
const LINK_FG: [u8; 3] = [0x6c, 0xb6, 0xff];
const SB_ZONE: f64 = 14.0;

#[derive(Clone)]
struct Behavior {
    bell: String,
    copy_on_select: bool,
}

thread_local! {
    static TERMS: RefCell<Vec<Weak<RefCell<State>>>> = const { RefCell::new(Vec::new()) };
    static ZOOM: Cell<f64> = const { Cell::new(0.0) };
    static CHILD_ENV: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
    static FAMILIES: RefCell<std::collections::HashMap<String, String>> = RefCell::new(std::collections::HashMap::new());
    static BEHAVIOR: RefCell<Behavior> = RefCell::new(Behavior { bell: "both".into(), copy_on_select: false });
}

fn family_installed(name: &str) -> bool {
    use gtk4::pango::prelude::FontMapExt;
    pangocairo::FontMap::default().list_families().iter().any(|f| f.name().eq_ignore_ascii_case(name))
}

fn auto_family() -> String {
    for f in ["JetBrains Mono", "Hack", "Fira Code", "DejaVu Sans Mono"] {
        if family_installed(f) {
            return f.to_string();
        }
    }
    "monospace".to_string()
}

fn resolve_family(want: &str) -> String {
    let want = want.trim().to_string();
    FAMILIES.with(|m| {
        if let Some(v) = m.borrow().get(&want) {
            return v.clone();
        }
        let v = if want.is_empty() || !family_installed(&want) { auto_family() } else { want.clone() };
        m.borrow_mut().insert(want, v.clone());
        v
    })
}

/// "en_US" (macOS AppleLocale, possibly with an @region suffix) -> "en_US.UTF-8".
fn utf8_locale_for(apple_locale: &str) -> String {
    let base = apple_locale.trim().split('@').next().unwrap_or("").replace('-', "_");
    let ok = !base.is_empty() && base.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    format!("{}.UTF-8", if ok { base.as_str() } else { "en_US" })
}

fn default_utf8_locale() -> String {
    static LOCALE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    LOCALE
        .get_or_init(|| {
            let apple = std::process::Command::new("defaults")
                .args(["read", "-g", "AppleLocale"])
                .output()
                .ok()
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .unwrap_or_default();
            utf8_locale_for(&apple)
        })
        .clone()
}

fn current_px(cfg: &Config) -> f64 {
    (cfg.terminal.font_size.clamp(5.0, 48.0) * 96.0 / 72.0 + ZOOM.with(|z| z.get())).clamp(7.0, 64.0)
}

/// Symbol fonts tried, in order, for glyphs the main font lacks (Powerlevel10k / Nerd Font icons live in the
/// private-use area). Pango uses a comma-separated family list as a fallback chain, so any of these that is
/// installed fills the gaps, which is what Ghostty does with its bundled symbols font.
const SYMBOL_FALLBACKS: &[&str] = &["Symbols Nerd Font Mono", "Symbols Nerd Font", "MesloLGS NF", "JetBrainsMono Nerd Font Mono", "Hack Nerd Font Mono"];

fn family_chain(primary: &str) -> String {
    let mut v = vec![primary.to_string()];
    v.extend(SYMBOL_FALLBACKS.iter().filter(|f| !f.eq_ignore_ascii_case(primary)).map(|f| f.to_string()));
    v.join(", ")
}

fn font_desc(family: &str, px: f64, bold: bool, italic: bool) -> pango::FontDescription {
    let mut fd = pango::FontDescription::new();
    fd.set_family(&family_chain(family));
    fd.set_absolute_size(px * pango::SCALE as f64);
    fd.set_weight(if bold { pango::Weight::Bold } else { pango::Weight::Normal });
    fd.set_style(if italic { pango::Style::Italic } else { pango::Style::Normal });
    fd
}

fn font_set(family: &str, px: f64) -> [pango::FontDescription; 4] {
    [
        font_desc(family, px, false, false),
        font_desc(family, px, true, false),
        font_desc(family, px, false, true),
        font_desc(family, px, true, true),
    ]
}

#[derive(Clone, Copy)]
struct Metrics {
    cw: f64,
    ch: f64,
    text_h: f64,
}

fn compute_metrics(area: &DrawingArea, family: &str, px: f64) -> Metrics {
    let layout = area.create_pango_layout(Some("M"));
    layout.set_font_description(Some(&font_desc(family, px, false, false)));
    let (w, h) = layout.size();
    let scale = pango::SCALE as f64;
    let text_h = h as f64 / scale;
    Metrics { cw: (w as f64 / scale).round().max(1.0), ch: text_h.ceil().max(1.0), text_h }
}

#[derive(Clone)]
struct Link {
    row: i32,
    x0: i32,
    x1: i32,
    uri: String,
}

struct State {
    term: Term,
    cells: Vec<LCell>,
    cols: i32,
    rows: i32,
    m: Metrics,
    px: f64,
    family: String,
    theme: Theme,
    fonts: [pango::FontDescription; 4],
    writer: Box<dyn Write + Send>,
    master: Box<dyn MasterPty + Send>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    area: glib::WeakRef<DrawingArea>,
    exited: bool,
    on_exit: Option<Rc<dyn Fn()>>,
    on_search: Option<Rc<dyn Fn()>>,
    on_notify: Option<Rc<dyn Fn(String, String)>>,
    on_bell: Option<Rc<dyn Fn()>>,
    pressed: Option<u32>,
    pointer: (f64, f64),
    autoscroll_running: bool,
    sb_show_until: Option<Instant>,
    sb_drag: bool,
    link: Option<Link>,
    cursor_phase: bool,
    needs_blink: bool,
    bell_until: Option<Instant>,
    preedit: String,
    scroll_acc: f64,
    ctrl_down: bool,
    search_needle: Option<String>,
}

impl State {
    fn send(&mut self, data: &[u8]) {
        let _ = self.writer.write_all(data);
        let _ = self.writer.flush();
    }

    fn size_px(&self) -> (u32, u32) {
        match self.area.upgrade() {
            Some(a) => (a.width().max(1) as u32, a.height().max(1) as u32),
            None => (1, 1),
        }
    }

    fn cell_at(&self, x: f64, y: f64) -> (i32, i32) {
        let cx = (((x - PAD) / self.m.cw).floor() as i32).clamp(0, self.cols - 1);
        let cy = (((y - PAD) / self.m.ch).floor() as i32).clamp(0, self.rows - 1);
        (cx, cy)
    }

    fn report_mouse(&mut self, action: i32, button: i32, mods: ModifierType, x: f64, y: f64) {
        let (sw, sh) = self.size_px();
        let bytes = self.term.mouse_encode(
            action,
            button,
            ghostty_mods(mods),
            x as f32,
            y as f32,
            (sw, sh),
            (self.m.cw as u32, self.m.ch as u32),
            PAD as u32,
            self.pressed.is_some(),
        );
        if !bytes.is_empty() {
            self.send(&bytes);
        }
    }

    fn row_chars(&self, y: i32) -> Vec<char> {
        (0..self.cols)
            .map(|x| {
                let c = self.cells[(y * self.cols + x) as usize];
                char::from_u32(c.cp).filter(|_| c.cp != 0).unwrap_or(' ')
            })
            .collect()
    }

    fn link_at(&self, col: i32, row: i32) -> Option<Link> {
        if let Some(uri) = self.term.hyperlink_at(col, row) {
            let same = |x: i32| self.term.hyperlink_at(x, row).as_deref() == Some(uri.as_str());
            let (mut a, mut b) = (col, col);
            while a > 0 && same(a - 1) {
                a -= 1;
            }
            while b < self.cols - 1 && same(b + 1) {
                b += 1;
            }
            return Some(Link { row, x0: a, x1: b, uri });
        }
        let chars = self.row_chars(row);
        find_url_at(&chars, col as usize).map(|(a, b, uri)| Link { row, x0: a as i32, x1: b as i32, uri })
    }

}

fn ghostty_mods(m: ModifierType) -> u32 {
    let mut r = 0;
    if m.contains(ModifierType::SHIFT_MASK) {
        r |= 1;
    }
    if m.contains(ModifierType::CONTROL_MASK) {
        r |= 2;
    }
    if m.contains(ModifierType::ALT_MASK) {
        r |= 4;
    }
    if m.contains(ModifierType::SUPER_MASK) {
        r |= 8;
    }
    r
}

const URL_SCHEMES: [&str; 5] = ["https://", "http://", "ftp://", "file://", "mailto:"];

pub fn find_url_at(row: &[char], x: usize) -> Option<(usize, usize, String)> {
    let n = row.len();
    let is_end = |c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '`' | '\0');
    let mut i = 0;
    while i < n {
        let matched = URL_SCHEMES.iter().find(|s| {
            let sc: Vec<char> = s.chars().collect();
            i + sc.len() <= n && row[i..i + sc.len()] == sc[..]
        });
        let Some(scheme) = matched else {
            i += 1;
            continue;
        };
        let mut j = i + scheme.len();
        while j < n && !is_end(row[j]) {
            j += 1;
        }
        let mut end = j;
        while end > i + scheme.len() {
            let last = row[end - 1];
            let opens = row[i..end].iter().filter(|&&c| c == '(').count();
            let closes = row[i..end].iter().filter(|&&c| c == ')').count();
            let strip = matches!(last, '.' | ',' | ';' | ':' | '!' | '?' | '\'' | ']' | '}' | '>')
                || (last == ')' && closes > opens);
            if strip {
                end -= 1;
            } else {
                break;
            }
        }
        if end > i + scheme.len() && x >= i && x < end {
            return Some((i, end - 1, row[i..end].iter().collect()));
        }
        i = j.max(i + 1);
    }
    None
}

fn box_weights(cp: u32) -> Option<(u8, u8, u8, u8)> {
    let t: &[(u8, u8, u8, u8)] = &[
        (1, 1, 0, 0), (2, 2, 0, 0), (0, 0, 1, 1), (0, 0, 2, 2),
        (1, 1, 0, 0), (2, 2, 0, 0), (0, 0, 1, 1), (0, 0, 2, 2),
        (1, 1, 0, 0), (2, 2, 0, 0), (0, 0, 1, 1), (0, 0, 2, 2),
        (0, 1, 0, 1), (0, 2, 0, 1), (0, 1, 0, 2), (0, 2, 0, 2),
        (1, 0, 0, 1), (2, 0, 0, 1), (1, 0, 0, 2), (2, 0, 0, 2),
        (0, 1, 1, 0), (0, 2, 1, 0), (0, 1, 2, 0), (0, 2, 2, 0),
        (1, 0, 1, 0), (2, 0, 1, 0), (1, 0, 2, 0), (2, 0, 2, 0),
        (0, 1, 1, 1), (0, 2, 1, 1), (0, 1, 2, 1), (0, 1, 1, 2),
        (0, 1, 2, 2), (0, 2, 2, 1), (0, 2, 1, 2), (0, 2, 2, 2),
        (1, 0, 1, 1), (2, 0, 1, 1), (1, 0, 2, 1), (1, 0, 1, 2),
        (1, 0, 2, 2), (2, 0, 2, 1), (2, 0, 1, 2), (2, 0, 2, 2),
        (1, 1, 0, 1), (2, 1, 0, 1), (1, 2, 0, 1), (2, 2, 0, 1),
        (1, 1, 0, 2), (2, 1, 0, 2), (1, 2, 0, 2), (2, 2, 0, 2),
        (1, 1, 1, 0), (2, 1, 1, 0), (1, 2, 1, 0), (2, 2, 1, 0),
        (1, 1, 2, 0), (2, 1, 2, 0), (1, 2, 2, 0), (2, 2, 2, 0),
        (1, 1, 1, 1), (2, 1, 1, 1), (1, 2, 1, 1), (2, 2, 1, 1),
        (1, 1, 2, 1), (1, 1, 1, 2), (1, 1, 2, 2), (2, 1, 2, 1),
        (1, 2, 2, 1), (2, 1, 1, 2), (1, 2, 1, 2), (2, 2, 2, 1),
        (2, 2, 1, 2), (2, 1, 2, 2), (1, 2, 2, 2), (2, 2, 2, 2),
        (1, 1, 0, 0), (2, 2, 0, 0), (0, 0, 1, 1), (0, 0, 2, 2),
    ];
    match cp {
        0x2500..=0x254F => Some(t[(cp - 0x2500) as usize]),
        0x2574 => Some((1, 0, 0, 0)),
        0x2575 => Some((0, 0, 1, 0)),
        0x2576 => Some((0, 1, 0, 0)),
        0x2577 => Some((0, 0, 0, 1)),
        0x2578 => Some((2, 0, 0, 0)),
        0x2579 => Some((0, 0, 2, 0)),
        0x257A => Some((0, 2, 0, 0)),
        0x257B => Some((0, 0, 0, 2)),
        0x257C => Some((1, 2, 0, 0)),
        0x257D => Some((0, 0, 1, 2)),
        0x257E => Some((2, 1, 0, 0)),
        0x257F => Some((0, 0, 2, 1)),
        _ => None,
    }
}

pub fn is_custom_glyph(cp: u32) -> bool {
    matches!(cp, 0x2500..=0x254F | 0x2571..=0x259F)
}

fn draw_custom_glyph(cr: &gtk4::cairo::Context, cp: u32, x: f64, y: f64, w: f64, h: f64) {
    let rect = |rx: f64, ry: f64, rw: f64, rh: f64| {
        cr.rectangle(x + rx, y + ry, rw, rh);
        let _ = cr.fill();
    };
    if let Some((l, r, u, d)) = box_weights(cp) {
        let t1 = (h / 16.0).round().max(1.0);
        let th = |wt: u8| if wt == 2 { (t1 * 2.0 + 1.0).max(2.0) } else { t1 };
        let cx = (w / 2.0).floor();
        let cy = (h / 2.0).floor();
        let tvert = if u == 0 && d == 0 { 0.0 } else { th(u.max(d)) };
        let thor = if l == 0 && r == 0 { 0.0 } else { th(l.max(r)) };
        let vx0 = cx - (tvert / 2.0).floor();
        let vx1 = vx0 + tvert;
        let hy0 = cy - (thor / 2.0).floor();
        let hy1 = hy0 + thor;
        if l > 0 {
            let t = th(l);
            let end = if tvert > 0.0 { vx1 } else { cx + 1.0 };
            rect(0.0, cy - (t / 2.0).floor(), end, t);
        }
        if r > 0 {
            let t = th(r);
            let start = if tvert > 0.0 { vx0 } else { cx };
            rect(start, cy - (t / 2.0).floor(), w - start, t);
        }
        if u > 0 {
            let t = th(u);
            let end = if thor > 0.0 { hy1 } else { cy + 1.0 };
            rect(cx - (t / 2.0).floor(), 0.0, t, end);
        }
        if d > 0 {
            let t = th(d);
            let start = if thor > 0.0 { hy0 } else { cy };
            rect(cx - (t / 2.0).floor(), start, t, h - start);
        }
        return;
    }
    let (hw, hh) = (w / 2.0, h / 2.0);
    match cp {
        0x256D..=0x2570 => {
            let t = (h / 16.0).round().max(1.0);
            let cx = (w / 2.0).floor() + t / 2.0;
            let cy = (h / 2.0).floor() + t / 2.0;
            let rad = hw.min(hh);
            cr.set_line_width(t);
            match cp {
                0x256D => {
                    cr.move_to(x + cx, y + h);
                    cr.line_to(x + cx, y + cy + rad);
                    cr.arc(x + cx + rad, y + cy + rad, rad, std::f64::consts::PI, 1.5 * std::f64::consts::PI);
                    cr.line_to(x + w, y + cy);
                }
                0x256E => {
                    cr.move_to(x, y + cy);
                    cr.line_to(x + cx - rad, y + cy);
                    cr.arc(x + cx - rad, y + cy + rad, rad, 1.5 * std::f64::consts::PI, 2.0 * std::f64::consts::PI);
                    cr.line_to(x + cx, y + h);
                }
                0x256F => {
                    cr.move_to(x + cx, y);
                    cr.line_to(x + cx, y + cy - rad);
                    cr.arc(x + cx - rad, y + cy - rad, rad, 0.0, 0.5 * std::f64::consts::PI);
                    cr.line_to(x, y + cy);
                }
                _ => {
                    cr.move_to(x + cx, y);
                    cr.line_to(x + cx, y + cy - rad);
                    cr.arc_negative(x + cx + rad, y + cy - rad, rad, std::f64::consts::PI, 0.5 * std::f64::consts::PI);
                    cr.line_to(x + w, y + cy);
                }
            }
            let _ = cr.stroke();
        }
        0x2571..=0x2573 => {
            cr.set_line_width(1.0);
            if cp != 0x2572 {
                cr.move_to(x + w, y);
                cr.line_to(x, y + h);
            }
            if cp != 0x2571 {
                cr.move_to(x, y);
                cr.line_to(x + w, y + h);
            }
            let _ = cr.stroke();
        }
        0x2580 => rect(0.0, 0.0, w, hh.round()),
        0x2581..=0x2587 => {
            let n = (cp - 0x2580) as f64;
            let bh = (h * n / 8.0).round();
            rect(0.0, h - bh, w, bh);
        }
        0x2588 => rect(0.0, 0.0, w, h),
        0x2589..=0x258F => {
            let n = (0x2590 - cp) as f64;
            rect(0.0, 0.0, (w * n / 8.0).round(), h);
        }
        0x2590 => rect(hw.round(), 0.0, w - hw.round(), h),
        0x2591..=0x2593 => {
            let a = match cp {
                0x2591 => 0.25,
                0x2592 => 0.5,
                _ => 0.75,
            };
            cr.save().ok();
            cr.rectangle(x, y, w, h);
            cr.clip();
            cr.paint_with_alpha(a).ok();
            cr.restore().ok();
        }
        0x2594 => rect(0.0, 0.0, w, (h / 8.0).round().max(1.0)),
        0x2595 => {
            let bw = (w / 8.0).round().max(1.0);
            rect(w - bw, 0.0, bw, h)
        }
        0x2596..=0x259F => {
            let (qw, qh) = (hw.round(), hh.round());
            let q = |ul: bool, ur: bool, ll: bool, lr: bool| {
                if ul {
                    rect(0.0, 0.0, qw, qh);
                }
                if ur {
                    rect(qw, 0.0, w - qw, qh);
                }
                if ll {
                    rect(0.0, qh, qw, h - qh);
                }
                if lr {
                    rect(qw, qh, w - qw, h - qh);
                }
            };
            match cp {
                0x2596 => q(false, false, true, false),
                0x2597 => q(false, false, false, true),
                0x2598 => q(true, false, false, false),
                0x2599 => q(true, false, true, true),
                0x259A => q(true, false, false, true),
                0x259B => q(true, true, true, false),
                0x259C => q(true, true, false, true),
                0x259D => q(false, true, false, false),
                0x259E => q(false, true, true, false),
                _ => q(false, true, true, true),
            }
        }
        _ => {}
    }
}

fn copy_selection(state: &Rc<RefCell<State>>, primary: bool) {
    let text = state.borrow().term.selection_text();
    if let (Some(text), Some(d)) = (text, gdk::Display::default()) {
        if primary {
            d.primary_clipboard().set_text(&text);
        } else {
            d.clipboard().set_text(&text);
        }
    }
}

fn paste_text(state: &Rc<RefCell<State>>, text: &str) {
    let mut s = state.borrow_mut();
    let bracketed = s.term.mode(2004, false);
    s.term.scroll_bottom();
    if bracketed {
        s.send(b"\x1b[200~");
        s.send(text.as_bytes());
        s.send(b"\x1b[201~");
    } else {
        s.send(text.as_bytes());
    }
}

fn paste_clipboard(state: &Rc<RefCell<State>>, primary: bool) {
    let Some(d) = gdk::Display::default() else { return };
    let cb = if primary { d.primary_clipboard() } else { d.clipboard() };
    let state = state.clone();
    cb.read_text_async(None::<&gio::Cancellable>, move |res| {
        if let Ok(Some(text)) = res {
            paste_text(&state, &text);
        }
    });
}

fn relayout(st: &Rc<RefCell<State>>, w: i32, h: i32, force: bool) {
    let mut s = st.borrow_mut();
    let cols = (((w as f64 - 2.0 * PAD) / s.m.cw).floor() as i32).max(2);
    let rows = (((h as f64 - 2.0 * PAD) / s.m.ch).floor() as i32).max(1);
    if !force && cols == s.cols && rows == s.rows {
        return;
    }
    s.cols = cols;
    s.rows = rows;
    s.cells = vec![LCell::default(); (cols * rows) as usize];
    let (cw, ch) = (s.m.cw as u32, s.m.ch as u32);
    s.term.resize(cols as u16, rows as u16, cw, ch);
    let _ = s.master.resize(PtySize { rows: rows as u16, cols: cols as u16, pixel_width: 0, pixel_height: 0 });
    s.term.select_clear();
    s.link = None;
    let area = s.area.upgrade();
    drop(s);
    if let Some(a) = area {
        a.queue_draw();
    }
}

fn apply_font(st: &Rc<RefCell<State>>, family: &str, px: f64) {
    let area = st.borrow().area.upgrade();
    let Some(area) = area else { return };
    {
        let mut s = st.borrow_mut();
        s.px = px;
        s.family = family.to_string();
        s.fonts = font_set(family, px);
        s.m = compute_metrics(&area, family, px);
    }
    relayout(st, area.width(), area.height(), true);
}

fn apply_state_cfg(s: &mut State, cfg: &Config) {
    let th = config::resolve_theme(cfg);
    let pal = config::palette256(&th);
    s.term.set_theme(th.fg, th.bg, th.cursor, pal.as_ref());
    s.theme = th;
    s.term.set_scrollback(cfg.terminal.scrollback_lines as usize);
    let style = match cfg.terminal.cursor_style.as_str() {
        "block" => Some(CursorStyle::Block),
        "bar" => Some(CursorStyle::Bar),
        "underline" => Some(CursorStyle::Underline),
        _ => None,
    };
    let blink = match cfg.terminal.cursor_blink.as_str() {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    };
    s.term.set_cursor_default(style, blink);
}

pub fn apply_config(cfg: &Config) {
    BEHAVIOR.with(|b| {
        *b.borrow_mut() = Behavior { bell: cfg.terminal.bell.clone(), copy_on_select: cfg.terminal.copy_on_select };
    });
    let family = resolve_family(&cfg.terminal.font_family);
    let px = current_px(cfg);
    let all: Vec<_> = TERMS.with(|t| t.borrow().iter().filter_map(|w| w.upgrade()).collect());
    for st in all {
        let (font_changed, area) = {
            let mut s = st.borrow_mut();
            apply_state_cfg(&mut s, cfg);
            ((s.family != family) || (s.px - px).abs() > 0.01, s.area.upgrade())
        };
        if font_changed {
            apply_font(&st, &family, px);
        } else if let Some(a) = area {
            a.queue_draw();
        }
    }
}

pub fn zoom(delta: f64) {
    ZOOM.with(|z| z.set(if delta == 0.0 { 0.0 } else { z.get() + delta }));
    apply_config(&config::current());
}

fn open_uri(uri: &str) {
    let _ = gio::AppInfo::launch_default_for_uri(uri, None::<&gio::AppLaunchContext>);
}

enum Msg {
    Data(Vec<u8>),
    Exit(bool),
}

pub struct TermHandle {
    pub area: DrawingArea,
    pub pid: Option<u32>,
    state: Rc<RefCell<State>>,
}

impl TermHandle {
    pub fn title(&self) -> String {
        self.state.borrow().term.title()
    }

    pub fn cwd(&self) -> Option<String> {
        crate::procinfo::cwd(self.pid?)
    }

    pub fn running_command(&self) -> Option<String> {
        crate::procinfo::child_command(self.pid?)
    }

    pub fn has_selection(&self) -> bool {
        self.state.borrow().term.has_selection()
    }

    pub fn copy(&self) {
        copy_selection(&self.state, false);
    }

    pub fn paste(&self) {
        paste_clipboard(&self.state, false);
    }

    pub fn select_all(&self) {
        self.state.borrow_mut().term.select_all();
        copy_selection(&self.state, true);
        self.area.queue_draw();
    }

    pub fn clear(&self) {
        let mut s = self.state.borrow_mut();
        s.term.write(b"\x1b[3J");
        s.term.select_clear();
        s.send(b"\x0c");
        drop(s);
        self.area.queue_draw();
    }

    pub fn link_at_point(&self, x: f64, y: f64) -> bool {
        let s = self.state.borrow();
        let (col, row) = s.cell_at(x, y);
        s.link_at(col, row).is_some()
    }

    pub fn mouse_tracking(&self) -> bool {
        self.state.borrow().term.mouse_tracking()
    }

    pub fn set_on_search(&self, f: impl Fn() + 'static) {
        self.state.borrow_mut().on_search = Some(Rc::new(f));
    }

    pub fn set_on_notify(&self, f: impl Fn(String, String) + 'static) {
        self.state.borrow_mut().on_notify = Some(Rc::new(f));
    }

    pub fn set_on_bell(&self, f: impl Fn() + 'static) {
        self.state.borrow_mut().on_bell = Some(Rc::new(f));
    }

    pub fn search(&self, needle: &str) -> usize {
        let mut s = self.state.borrow_mut();
        if needle.is_empty() {
            s.search_needle = None;
            s.term.search_end();
            drop(s);
            self.area.queue_draw();
            return 0;
        }
        s.search_needle = Some(needle.to_string());
        let n = s.term.search_set(needle);
        drop(s);
        self.area.queue_draw();
        n
    }

    pub fn search_step(&self, dir: i32) -> Option<(usize, usize)> {
        let r = self.state.borrow_mut().term.search_step(dir);
        self.area.queue_draw();
        r
    }

    pub fn search_end(&self) {
        let mut s = self.state.borrow_mut();
        s.search_needle = None;
        s.term.search_end();
        drop(s);
        self.area.queue_draw();
    }

    /// Types `text` into the terminal as if it were typed, then presses Enter if asked.
    pub fn send_text(&self, text: &str, enter: bool) {
        let mut s = self.state.borrow_mut();
        s.send(text.as_bytes());
        if enter {
            s.send(b"\r");
        }
    }

    pub fn kill(&self) {
        let _ = self.state.borrow_mut().killer.kill();
    }
}

fn show_scrollbar(st: &Rc<RefCell<State>>) {
    let area = {
        let mut s = st.borrow_mut();
        s.sb_show_until = Some(Instant::now() + Duration::from_millis(1400));
        s.area.upgrade()
    };
    if let Some(a) = area {
        a.queue_draw();
        glib::timeout_add_local_once(Duration::from_millis(1450), move || a.queue_draw());
    }
}

fn start_autoscroll(st: &Rc<RefCell<State>>) {
    {
        let mut s = st.borrow_mut();
        if s.autoscroll_running {
            return;
        }
        s.autoscroll_running = true;
    }
    let st = st.clone();
    glib::timeout_add_local(Duration::from_millis(45), move || {
        let mut s = st.borrow_mut();
        if s.pressed != Some(1) {
            s.autoscroll_running = false;
            return glib::ControlFlow::Break;
        }
        let (px, py) = s.pointer;
        let (col, row) = s.cell_at(px, py);
        let (_, sh) = s.size_px();
        let (cols, cw) = (s.cols as u32, s.m.cw as u32);
        let dir = s.term.sel_tick(col, row, px, py, cols, cw, PAD as u32, sh, false);
        let area = s.area.upgrade();
        if dir == Autoscroll::None {
            s.autoscroll_running = false;
            drop(s);
            if let Some(a) = area {
                a.queue_draw();
            }
            return glib::ControlFlow::Break;
        }
        drop(s);
        if let Some(a) = area {
            a.queue_draw();
        }
        glib::ControlFlow::Continue
    });
}

fn update_link(st: &Rc<RefCell<State>>) {
    let (area, changed) = {
        let mut s = st.borrow_mut();
        let new = if s.ctrl_down && s.pressed.is_none() && !s.term.mouse_tracking() {
            let (col, row) = s.cell_at(s.pointer.0, s.pointer.1);
            let inside = s.pointer.0 >= PAD && s.pointer.1 >= PAD;
            if inside { s.link_at(col, row) } else { None }
        } else {
            None
        };
        let changed = match (&s.link, &new) {
            (None, None) => false,
            (Some(a), Some(b)) => a.row != b.row || a.x0 != b.x0 || a.x1 != b.x1,
            _ => true,
        };
        s.link = new;
        (s.area.upgrade(), changed)
    };
    if let Some(a) = area {
        let has = st.borrow().link.is_some();
        a.set_cursor_from_name(Some(if has { "pointer" } else { "text" }));
        if changed {
            a.queue_draw();
        }
    }
}

pub fn set_child_env(vars: Vec<(String, String)>) {
    CHILD_ENV.with(|e| *e.borrow_mut() = vars);
}

pub fn new_terminal(on_exit: impl Fn() + 'static, cwd: Option<String>, tab_id: u64) -> TermHandle {
    let area = DrawingArea::new();
    area.set_hexpand(true);
    area.set_vexpand(true);
    area.set_focusable(true);
    area.set_can_focus(true);
    area.set_cursor_from_name(Some("text"));

    let cfg = config::current();
    let family = resolve_family(&cfg.terminal.font_family);
    let px = current_px(&cfg);
    let m = compute_metrics(&area, &family, px);
    let (cols, rows) = (80i32, 24i32);

    let pair = native_pty_system()
        .openpty(PtySize { rows: rows as u16, cols: cols as u16, pixel_width: 0, pixel_height: 0 })
        .expect("openpty failed");
    let shell = if !cfg.terminal.shell.trim().is_empty() {
        cfg.terminal.shell.trim().to_string()
    } else {
        std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".into())
    };
    let mut cmd = CommandBuilder::new(shell);
    if cfg!(target_os = "macos") {
        // Like Terminal.app and iTerm: a login shell, so /etc/zprofile and ~/.zprofile set up PATH (Homebrew etc.).
        // An app launched from Finder only inherits launchd's minimal environment.
        cmd.arg("-l");
    }
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    cmd.env("TERM_PROGRAM", "lmux");
    cmd.env("LMUX_TAB_ID", tab_id.to_string());
    if cfg!(target_os = "macos") {
        let unset = |k: &str| std::env::var(k).map(|v| v.is_empty()).unwrap_or(true);
        if unset("LANG") && unset("LC_ALL") {
            // Finder-launched apps have no locale; without UTF-8 the prompt (p10k etc.) renders as garbage.
            cmd.env("LANG", default_utf8_locale());
        }
    }
    // The macOS bundle's launcher points GTK at its own data; keep that out of the user's shell.
    if std::env::var_os("LMUX_BUNDLED").is_some() {
        cmd.env_remove("GSETTINGS_SCHEMA_DIR");
        cmd.env_remove("LMUX_BUNDLED");
        match std::env::var("LMUX_ORIG_XDG_DATA_DIRS") {
            Ok(v) if !v.is_empty() => cmd.env("XDG_DATA_DIRS", v),
            _ => cmd.env_remove("XDG_DATA_DIRS"),
        }
        cmd.env_remove("LMUX_ORIG_XDG_DATA_DIRS");
    }
    CHILD_ENV.with(|e| {
        for (k, v) in e.borrow().iter() {
            cmd.env(k, v);
        }
    });
    let dir = cwd.filter(|d| std::path::Path::new(d).is_dir()).or_else(|| std::env::var("HOME").ok());
    if let Some(d) = dir {
        cmd.cwd(d);
    }
    let mut child = pair.slave.spawn_command(cmd).expect("spawn shell failed");
    drop(pair.slave);
    let pid = child.process_id();
    let killer = child.clone_killer();
    let mut reader = pair.master.try_clone_reader().expect("pty reader");
    let writer = pair.master.take_writer().expect("pty writer");

    let (tx, rx) = async_channel::unbounded::<Msg>();
    std::thread::spawn(move || {
        let mut buf = vec![0u8; 65536];
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if tx.send_blocking(Msg::Data(buf[..n].to_vec())).is_err() {
                        return;
                    }
                }
            }
        }
        let ok = child.wait().map(|s| s.success()).unwrap_or(true);
        let _ = tx.send_blocking(Msg::Exit(ok));
    });

    let state = Rc::new(RefCell::new(State {
        term: Term::new(cols as u16, rows as u16),
        cells: vec![LCell::default(); (cols * rows) as usize],
        cols,
        rows,
        m,
        px,
        family: family.clone(),
        theme: config::resolve_theme(&cfg),
        fonts: font_set(&family, px),
        writer,
        master: pair.master,
        killer,
        area: area.downgrade(),
        exited: false,
        on_exit: Some(Rc::new(on_exit)),
        on_search: None,
        on_notify: None,
        on_bell: None,
        pressed: None,
        pointer: (0.0, 0.0),
        autoscroll_running: false,
        sb_show_until: None,
        sb_drag: false,
        link: None,
        cursor_phase: true,
        needs_blink: false,
        bell_until: None,
        preedit: String::new(),
        scroll_acc: 0.0,
        ctrl_down: false,
        search_needle: None,
    }));
    TERMS.with(|t| {
        let mut t = t.borrow_mut();
        t.retain(|w| w.strong_count() > 0);
        t.push(Rc::downgrade(&state));
    });
    apply_state_cfg(&mut state.borrow_mut(), &cfg);

    {
        let state = state.clone();
        let area = area.clone();
        glib::spawn_future_local(async move {
            while let Ok(msg) = rx.recv().await {
                match msg {
                    Msg::Data(data) => {
                        let (bell, notes) = {
                            let mut s = state.borrow_mut();
                            s.term.write(&data);
                            if let Some(n) = s.search_needle.clone() {
                                s.term.search_set(&n);
                            }
                            let resp = s.term.take_response();
                            if !resp.is_empty() {
                                s.send(&resp);
                            }
                            let bell = s.term.take_bell();
                            let mut notes = Vec::new();
                            while let Some(n) = s.term.take_notification() {
                                notes.push(n);
                            }
                            (bell, notes)
                        };
                        if bell {
                            let mode = BEHAVIOR.with(|b| b.borrow().bell.clone());
                            if matches!(mode.as_str(), "both" | "sound") {
                                if let Some(d) = gdk::Display::default() {
                                    d.beep();
                                }
                            }
                            if matches!(mode.as_str(), "both" | "visual") {
                                state.borrow_mut().bell_until = Some(Instant::now() + Duration::from_millis(140));
                                let a = area.clone();
                                glib::timeout_add_local_once(Duration::from_millis(170), move || a.queue_draw());
                            }
                        }
                        if bell {
                            let cb = state.borrow().on_bell.clone();
                            if let Some(cb) = cb {
                                cb();
                            }
                        }
                        for (t, b) in notes {
                            let cb = state.borrow().on_notify.clone();
                            if let Some(cb) = cb {
                                cb(t, b);
                            }
                        }
                        area.queue_draw();
                    }
                    Msg::Exit(ok) => {
                        let cb = {
                            let mut s = state.borrow_mut();
                            if ok {
                                s.on_exit.take()
                            } else {
                                s.exited = true;
                                s.term.write(b"\r\n\x1b[2m[process exited abnormally - press any key to close]\x1b[0m\r\n");
                                None
                            }
                        };
                        area.queue_draw();
                        if let Some(cb) = cb {
                            cb();
                        }
                        break;
                    }
                }
            }
        });
    }

    let im = IMMulticontext::new();
    im.set_client_widget(Some(&area));
    im.set_use_preedit(true);

    {
        let state = state.clone();
        let im = im.clone();
        {
            let state = state.clone();
            let area = area.clone();
            im.connect_commit(move |_, text| {
                let mut s = state.borrow_mut();
                s.term.scroll_bottom();
                s.term.select_clear();
                s.cursor_phase = true;
                s.send(text.as_bytes());
                drop(s);
                area.queue_draw();
            });
        }
        {
            let state = state.clone();
            let area = area.clone();
            im.connect_preedit_changed(move |im| {
                state.borrow_mut().preedit = im.preedit_string().0.to_string();
                area.queue_draw();
            });
        }

        let key = EventControllerKey::new();
        key.set_im_context(Some(&im));
        {
            let state = state.clone();
            let area = area.clone();
            key.connect_key_pressed(move |_, keyval, _, mods| {
                let ctrl = mods.contains(ModifierType::CONTROL_MASK);
                let shift = mods.contains(ModifierType::SHIFT_MASK);
                if matches!(keyval, gdk::Key::Control_L | gdk::Key::Control_R) {
                    state.borrow_mut().ctrl_down = true;
                    update_link(&state);
                    return Propagation::Proceed;
                }
                let exited = state.borrow().exited;
                if exited {
                    if matches!(keyval, gdk::Key::Shift_L | gdk::Key::Shift_R | gdk::Key::Alt_L | gdk::Key::Alt_R) {
                        return Propagation::Proceed;
                    }
                    let cb = state.borrow_mut().on_exit.take();
                    if let Some(cb) = cb {
                        cb();
                    }
                    return Propagation::Stop;
                }
                if ctrl && shift {
                    match keyval {
                        gdk::Key::C | gdk::Key::c => {
                            copy_selection(&state, false);
                            return Propagation::Stop;
                        }
                        gdk::Key::V | gdk::Key::v => {
                            paste_clipboard(&state, false);
                            return Propagation::Stop;
                        }
                        gdk::Key::F | gdk::Key::f => {
                            let cb = state.borrow().on_search.clone();
                            if let Some(cb) = cb {
                                cb();
                            }
                            return Propagation::Stop;
                        }
                        gdk::Key::plus | gdk::Key::equal => {
                            zoom(1.0);
                            return Propagation::Stop;
                        }
                        gdk::Key::K | gdk::Key::k => {
                            let mut s = state.borrow_mut();
                            s.term.write(b"\x1b[3J");
                            drop(s);
                            area.queue_draw();
                            return Propagation::Stop;
                        }
                        _ => return Propagation::Proceed,
                    }
                }
                if ctrl && !shift {
                    match keyval {
                        gdk::Key::equal | gdk::Key::plus | gdk::Key::KP_Add => {
                            zoom(1.0);
                            return Propagation::Stop;
                        }
                        gdk::Key::minus | gdk::Key::KP_Subtract => {
                            zoom(-1.0);
                            return Propagation::Stop;
                        }
                        gdk::Key::_0 | gdk::Key::KP_0 => {
                            zoom(0.0);
                            return Propagation::Stop;
                        }
                        _ => {}
                    }
                }
                if shift && !ctrl {
                    let page = (state.borrow().rows - 1).max(1) as isize;
                    let handled = match keyval {
                        gdk::Key::Page_Up => {
                            state.borrow_mut().term.scroll(-page);
                            true
                        }
                        gdk::Key::Page_Down => {
                            state.borrow_mut().term.scroll(page);
                            true
                        }
                        gdk::Key::Home => {
                            state.borrow_mut().term.scroll_top();
                            true
                        }
                        gdk::Key::End => {
                            state.borrow_mut().term.scroll_bottom();
                            true
                        }
                        _ => false,
                    };
                    if handled {
                        show_scrollbar(&state);
                        return Propagation::Stop;
                    }
                }
                let mut s = state.borrow_mut();
                let app_cursor = s.term.mode(1, false);
                if let Some(bytes) = keys::encode(keyval, mods, app_cursor) {
                    s.term.scroll_bottom();
                    s.term.select_clear();
                    s.cursor_phase = true;
                    s.send(&bytes);
                    drop(s);
                    area.queue_draw();
                    return Propagation::Stop;
                }
                Propagation::Proceed
            });
        }
        {
            let state = state.clone();
            key.connect_key_released(move |_, keyval, _, _| {
                if matches!(keyval, gdk::Key::Control_L | gdk::Key::Control_R) {
                    state.borrow_mut().ctrl_down = false;
                    update_link(&state);
                }
            });
        }
        area.add_controller(key);

        let (im1, state1) = (im.clone(), state.clone());
        area.connect_has_focus_notify(move |a| {
            if a.has_focus() {
                im1.focus_in();
            } else {
                im1.focus_out();
            }
            let mut s = state1.borrow_mut();
            s.cursor_phase = true;
            if s.term.mode(1004, false) {
                let seq: &[u8] = if a.has_focus() { b"\x1b[I" } else { b"\x1b[O" };
                s.send(seq);
            }
            drop(s);
            a.queue_draw();
        });
    }

    {
        let state = state.clone();
        let area2 = area.clone();
        let click = GestureClick::new();
        click.set_button(0);
        click.set_exclusive(false);
        {
            let state = state.clone();
            let area = area2.clone();
            click.connect_pressed(move |g, n, x, y| {
                area.grab_focus();
                let button = g.current_button();
                let mods = g.current_event_state();
                let shift = mods.contains(ModifierType::SHIFT_MASK);
                let ctrl = mods.contains(ModifierType::CONTROL_MASK);
                let mut s = state.borrow_mut();
                s.pointer = (x, y);
                let (w, h) = s.size_px();
                let _ = h;
                if s.term.mouse_tracking() && !shift {
                    let b = match button {
                        1 => 1,
                        2 => 3,
                        3 => 2,
                        _ => 0,
                    };
                    if b != 0 {
                        s.pressed = Some(button);
                        s.report_mouse(0, b, mods, x, y);
                    }
                    return;
                }
                match button {
                    1 => {
                        if let Some(sb) = s.term.scrollbar() {
                            if x > w as f64 - SB_ZONE && sb.total > sb.len {
                                s.sb_drag = true;
                                let (_, hh) = s.size_px();
                                let frac = (y / hh as f64).clamp(0.0, 1.0);
                                let row = (frac * (sb.total - sb.len) as f64) as u64;
                                s.term.scroll_row(row);
                                drop(s);
                                show_scrollbar(&state);
                                return;
                            }
                        }
                        let (col, row) = s.cell_at(x, y);
                        if ctrl {
                            if let Some(l) = s.link_at(col, row) {
                                drop(s);
                                open_uri(&l.uri);
                                return;
                            }
                        }
                        if shift && s.term.has_selection() {
                            s.term.sel_extend(col, row);
                        } else {
                            let t = glib::monotonic_time() as u64 * 1000;
                            s.term.sel_press(col, row, x, y, t);
                            let _ = n;
                        }
                        s.pressed = Some(1);
                        drop(s);
                        area.queue_draw();
                    }
                    2 => {
                        drop(s);
                        paste_clipboard(&state, true);
                    }
                    _ => {}
                }
            });
        }
        {
            let state = state.clone();
            let area = area2.clone();
            click.connect_released(move |g, _, x, y| {
                let button = g.current_button();
                let mods = g.current_event_state();
                let mut s = state.borrow_mut();
                s.pointer = (x, y);
                if s.sb_drag {
                    s.sb_drag = false;
                    s.pressed = None;
                    drop(s);
                    area.queue_draw();
                    return;
                }
                let pressed = s.pressed.take();
                if pressed.is_none() {
                    return;
                }
                if s.term.mouse_tracking() && !mods.contains(ModifierType::SHIFT_MASK) {
                    let b = match button {
                        1 => 1,
                        2 => 3,
                        3 => 2,
                        _ => 0,
                    };
                    if b != 0 {
                        s.report_mouse(1, b, mods, x, y);
                    }
                    return;
                }
                if button == 1 {
                    let (col, row) = s.cell_at(x, y);
                    s.term.sel_release(col, row, true);
                    let has = s.term.has_selection();
                    drop(s);
                    if has {
                        copy_selection(&state, true);
                        if BEHAVIOR.with(|b| b.borrow().copy_on_select) {
                            copy_selection(&state, false);
                        }
                    }
                    area.queue_draw();
                }
            });
        }
        area.add_controller(click);
    }

    {
        let (state_l, area_l) = (state.clone(), area.clone());
        let state = state.clone();
        let area2 = area.clone();
        let motion = EventControllerMotion::new();
        motion.connect_motion(move |c, x, y| {
            let mods = c.current_event_state();
            let shift = mods.contains(ModifierType::SHIFT_MASK);
            let alt = mods.contains(ModifierType::ALT_MASK);
            {
                let mut s = state.borrow_mut();
                s.pointer = (x, y);
                s.ctrl_down = mods.contains(ModifierType::CONTROL_MASK);
                let (w, h) = s.size_px();
                if s.sb_drag {
                    if let Some(sb) = s.term.scrollbar() {
                        let frac = (y / h as f64).clamp(0.0, 1.0);
                        let row = (frac * sb.total.saturating_sub(sb.len) as f64) as u64;
                        s.term.scroll_row(row);
                    }
                    drop(s);
                    show_scrollbar(&state);
                    return;
                }
                if s.term.mouse_tracking() && !shift {
                    let held = s.pressed;
                    let b = match held {
                        Some(1) => 1,
                        Some(2) => 3,
                        Some(3) => 2,
                        _ => 0,
                    };
                    s.report_mouse(2, b, mods, x, y);
                    return;
                }
                if s.pressed == Some(1) {
                    let (col, row) = s.cell_at(x, y);
                    let (cols, cw) = (s.cols as u32, s.m.cw as u32);
                    let dir = s.term.sel_drag(col, row, x, y, cols, cw, PAD as u32, h as u32, alt);
                    drop(s);
                    if dir != Autoscroll::None {
                        start_autoscroll(&state);
                    }
                    area2.queue_draw();
                    return;
                }
                if x > w as f64 - SB_ZONE {
                    drop(s);
                    show_scrollbar(&state);
                }
            }
            update_link(&state);
        });
        motion.connect_leave(move |_| {
            let mut s = state_l.borrow_mut();
            s.link = None;
            drop(s);
            area_l.set_cursor_from_name(Some("text"));
            area_l.queue_draw();
        });
        area.add_controller(motion);
    }

    {
        let state = state.clone();
        let area2 = area.clone();
        let scroll = EventControllerScroll::new(
            EventControllerScrollFlags::VERTICAL | EventControllerScrollFlags::HORIZONTAL,
        );
        scroll.connect_scroll(move |c, dx, dy| {
            let mods = c.current_event_state();
            let shift = mods.contains(ModifierType::SHIFT_MASK);
            let mut s = state.borrow_mut();
            let (x, y) = s.pointer;
            let vertical = dy.abs() >= dx.abs();
            s.scroll_acc += if vertical { dy } else { dx } * 3.0;
            let steps = s.scroll_acc.trunc() as i32;
            if steps == 0 {
                return Propagation::Stop;
            }
            s.scroll_acc -= steps as f64;
            if s.term.mouse_tracking() && !shift {
                let button = match (vertical, steps < 0) {
                    (true, true) => 4,
                    (true, false) => 5,
                    (false, true) => 6,
                    (false, false) => 7,
                };
                for _ in 0..steps.abs() {
                    s.report_mouse(0, button, mods, x, y);
                }
            } else if s.term.alt_screen() && !shift && vertical {
                let app = s.term.mode(1, false);
                let seq: &[u8] = match (steps < 0, app) {
                    (true, true) => b"\x1bOA",
                    (true, false) => b"\x1b[A",
                    (false, true) => b"\x1bOB",
                    (false, false) => b"\x1b[B",
                };
                for _ in 0..steps.abs() {
                    s.send(seq);
                }
            } else if vertical {
                s.term.scroll(steps as isize);
                drop(s);
                show_scrollbar(&state);
            }
            area2.queue_draw();
            Propagation::Stop
        });
        area.add_controller(scroll);
    }

    {
        let st = state.clone();
        area.connect_resize(move |_, w, h| relayout(&st, w, h, false));
    }

    {
        let (state, area) = (state.clone(), area.clone());
        glib::timeout_add_local(Duration::from_millis(530), move || {
            let (need, focused) = {
                let mut s = state.borrow_mut();
                s.cursor_phase = !s.cursor_phase;
                (s.needs_blink, area.has_focus())
            };
            if need && focused {
                area.queue_draw();
            }
            glib::ControlFlow::Continue
        });
    }

    {
        let state = state.clone();
        let im = im.clone();
        area.set_draw_func(move |area, cr, w, h| {
            let mut s = state.borrow_mut();
            let (cols, rows) = (s.cols, s.rows);
            let mut cells = std::mem::take(&mut s.cells);
            let snap = s.term.snapshot(&mut cells, cols, rows);
            let (m, fonts) = (s.m, s.fonts.clone());
            let focused = area.has_focus();
            let link = s.link.clone();
            let preedit = s.preedit.clone();
            let cursor_phase = s.cursor_phase;
            let sb = s.term.scrollbar();
            let sb_visible = s.sb_drag || s.sb_show_until.is_some_and(|t| Instant::now() < t);
            let bell = s.bell_until.is_some_and(|t| Instant::now() < t);
            let theme = s.theme.clone();
            let sb_drag = s.sb_drag;
            let matches = if s.search_needle.is_some() { s.term.search_matches() } else { Vec::new() };
            drop(s);

            let Some(snap) = snap else {
                state.borrow_mut().cells = cells;
                return;
            };
            let blink_cells = cells.iter().any(|c| c.flags & BLINK != 0);
            state.borrow_mut().needs_blink = blink_cells || snap.cursor_blinking;

            let rgb = |c: [u8; 3], a: f64| cr.set_source_rgba(c[0] as f64 / 255.0, c[1] as f64 / 255.0, c[2] as f64 / 255.0, a);

            rgb(theme.bg, 1.0);
            cr.rectangle(0.0, 0.0, w as f64, h as f64);
            let _ = cr.fill();
            cr.translate(PAD, PAD);

            let layout = area.create_pango_layout(None);
            let (cw, ch) = (m.cw, m.ch);
            let y_off = (ch - m.text_h) / 2.0;
            let text_phase = cursor_phase;

            let eff = |c: &LCell| -> ([u8; 3], Option<[u8; 3]>) {
                let mut fg = if c.fg == snap.default_fg { theme.fg } else { c.fg };
                let mut bg = if c.has_bg != 0 { Some(c.bg) } else { None };
                if c.flags & INVERSE != 0 {
                    let nb = fg;
                    fg = bg.unwrap_or(theme.bg);
                    bg = Some(nb);
                }
                if c.selected != 0 {
                    bg = Some(theme.selection);
                }
                (fg, bg)
            };

            for y in 0..rows {
                let py = y as f64 * ch;
                let mut x = 0;
                while x < cols {
                    let c = &cells[(y * cols + x) as usize];
                    let (_, bg) = eff(c);
                    let span_wide = c.wide == WIDE;
                    if let Some(bg) = bg {
                        let mut x2 = x + 1;
                        if !span_wide {
                            while x2 < cols {
                                let n = &cells[(y * cols + x2) as usize];
                                if n.wide == WIDE || eff(n).1 != Some(bg) {
                                    break;
                                }
                                x2 += 1;
                            }
                        } else {
                            x2 = (x + 2).min(cols);
                        }
                        rgb(bg, 1.0);
                        cr.rectangle(x as f64 * cw, py, (x2 - x) as f64 * cw, ch);
                        let _ = cr.fill();
                        x = x2;
                    } else {
                        x += 1;
                    }
                }
            }

            for (x0, y0, x1, y1) in &matches {
                if y0 != y1 {
                    continue;
                }
                rgb([0xf7, 0xc9, 0x48], 0.35);
                cr.rectangle(*x0 as f64 * cw, *y0 as f64 * ch, (x1 - x0 + 1) as f64 * cw, ch);
                let _ = cr.fill();
            }

            let draw_run = |text: &str, x: i32, py: f64, fg: [u8; 3], alpha: f64, style: usize| {
                if text.trim().is_empty() {
                    return;
                }
                layout.set_font_description(Some(&fonts[style]));
                layout.set_text(text);
                pangocairo::functions::update_layout(cr, &layout);
                rgb(fg, alpha);
                cr.move_to(x as f64 * cw, py + y_off);
                pangocairo::functions::show_layout(cr, &layout);
            };

            for y in 0..rows {
                let py = y as f64 * ch;
                let mut run = String::new();
                let mut run_x = 0;
                let mut run_key: Option<([u8; 3], bool, bool, bool)> = None;
                let flush = |run: &mut String, run_key: &Option<([u8; 3], bool, bool, bool)>, run_x: i32| {
                    if let Some((fg, bold, italic, faint)) = run_key {
                        draw_run(run, run_x, py, *fg, if *faint { 0.6 } else { 1.0 }, (*bold as usize) | ((*italic as usize) << 1));
                    }
                    run.clear();
                };
                for x in 0..cols {
                    let c = &cells[(y * cols + x) as usize];
                    if c.wide == SPACER_TAIL || c.wide == SPACER_HEAD {
                        continue;
                    }
                    let (fg, _) = eff(c);
                    let hidden = c.flags & INVISIBLE != 0 || (c.flags & BLINK != 0 && !text_phase && focused);
                    let text = if hidden { None } else { c.text() };
                    if is_custom_glyph(c.cp) && !hidden {
                        flush(&mut run, &run_key, run_x);
                        run_key = None;
                        rgb(fg, if c.flags & FAINT != 0 { 0.6 } else { 1.0 });
                        draw_custom_glyph(cr, c.cp, x as f64 * cw, py, cw, ch);
                        continue;
                    }
                    if c.wide == WIDE {
                        flush(&mut run, &run_key, run_x);
                        run_key = None;
                        if let Some(t) = text {
                            draw_run(&t, x, py, fg, if c.flags & FAINT != 0 { 0.6 } else { 1.0 }, ((c.flags & BOLD != 0) as usize) | (((c.flags & ITALIC != 0) as usize) << 1));
                        }
                        continue;
                    }
                    let key = (fg, c.flags & BOLD != 0, c.flags & ITALIC != 0, c.flags & FAINT != 0);
                    if run_key != Some(key) {
                        flush(&mut run, &run_key, run_x);
                        run_key = Some(key);
                        run_x = x;
                    }
                    match text {
                        Some(t) => run.push_str(&t),
                        None => run.push(' '),
                    }
                }
                flush(&mut run, &run_key, run_x);
            }

            cr.set_line_cap(gtk4::cairo::LineCap::Butt);
            for y in 0..rows {
                let py = y as f64 * ch;
                for x in 0..cols {
                    let c = &cells[(y * cols + x) as usize];
                    let ul = c.underline();
                    if ul == 0 && c.flags & (STRIKE | OVERLINE) == 0 {
                        continue;
                    }
                    let (fg, _) = eff(c);
                    let wcells = if c.wide == WIDE { 2.0 } else { 1.0 };
                    let x0 = x as f64 * cw;
                    let wpx = cw * wcells;
                    rgb(if c.ul_has != 0 { c.ul } else { fg }, 1.0);
                    cr.set_line_width(1.0);
                    let base = py + ch - 2.5;
                    match ul {
                        1 => {
                            cr.move_to(x0, base);
                            cr.line_to(x0 + wpx, base);
                            let _ = cr.stroke();
                        }
                        2 => {
                            cr.move_to(x0, base - 2.0);
                            cr.line_to(x0 + wpx, base - 2.0);
                            cr.move_to(x0, base + 0.5);
                            cr.line_to(x0 + wpx, base + 0.5);
                            let _ = cr.stroke();
                        }
                        3 => {
                            let steps = (wpx * 2.0) as i32;
                            for i in 0..=steps {
                                let t = i as f64 / steps as f64;
                                let yy = base - 0.5 + (t * wpx / 3.0 * std::f64::consts::TAU).sin() * 1.3;
                                if i == 0 {
                                    cr.move_to(x0, yy);
                                } else {
                                    cr.line_to(x0 + t * wpx, yy);
                                }
                            }
                            let _ = cr.stroke();
                        }
                        4 => {
                            let mut dx = 0.0;
                            while dx < wpx {
                                cr.rectangle(x0 + dx, base - 0.5, 1.0, 1.0);
                                dx += 2.0;
                            }
                            let _ = cr.fill();
                        }
                        5 => {
                            cr.set_dash(&[3.0, 2.0], 0.0);
                            cr.move_to(x0, base);
                            cr.line_to(x0 + wpx, base);
                            let _ = cr.stroke();
                            cr.set_dash(&[], 0.0);
                        }
                        _ => {}
                    }
                    rgb(fg, 1.0);
                    if c.flags & STRIKE != 0 {
                        cr.rectangle(x0, py + ch / 2.0, wpx, 1.0);
                        let _ = cr.fill();
                    }
                    if c.flags & OVERLINE != 0 {
                        cr.rectangle(x0, py + 1.0, wpx, 1.0);
                        let _ = cr.fill();
                    }
                }
            }

            if let Some(l) = &link {
                rgb(LINK_FG, 1.0);
                cr.rectangle(l.x0 as f64 * cw, l.row as f64 * ch + ch - 2.0, (l.x1 - l.x0 + 1) as f64 * cw, 1.0);
                let _ = cr.fill();
            }

            if snap.cursor_visible && preedit.is_empty() {
                let (cx, cy) = snap.cursor;
                let c = cells[(cy * cols + cx) as usize];
                let cwid = if c.wide == WIDE { 2.0 } else { 1.0 };
                let (px, py) = (cx as f64 * cw, cy as f64 * ch);
                let show = !snap.cursor_blinking || !focused || cursor_phase;
                if show {
                    rgb(theme.cursor.unwrap_or(theme.fg), 0.9);
                    if !focused || snap.cursor_style == CursorStyle::Hollow {
                        cr.set_line_width(1.0);
                        cr.rectangle(px + 0.5, py + 0.5, cw * cwid - 1.0, ch - 1.0);
                        let _ = cr.stroke();
                    } else {
                        match snap.cursor_style {
                            CursorStyle::Bar => {
                                cr.rectangle(px, py + 1.0, 2.0, ch - 2.0);
                                let _ = cr.fill();
                            }
                            CursorStyle::Underline => {
                                cr.rectangle(px, py + ch - 2.0, cw * cwid, 2.0);
                                let _ = cr.fill();
                            }
                            _ => {
                                cr.rectangle(px, py, cw * cwid, ch);
                                let _ = cr.fill();
                                if let Some(t) = c.text() {
                                    if c.flags & INVISIBLE == 0 {
                                        draw_run(&t, cx, py, theme.bg, 1.0, ((c.flags & BOLD != 0) as usize) | (((c.flags & ITALIC != 0) as usize) << 1));
                                    }
                                }
                            }
                        }
                    }
                }
            }

            if !preedit.is_empty() && snap.cursor_visible {
                let (cx, cy) = snap.cursor;
                let (px, py) = (cx as f64 * cw, cy as f64 * ch);
                layout.set_font_description(Some(&fonts[0]));
                layout.set_text(&preedit);
                pangocairo::functions::update_layout(cr, &layout);
                let (lw, _) = layout.pixel_size();
                rgb(theme.selection, 1.0);
                cr.rectangle(px, py, lw as f64, ch);
                let _ = cr.fill();
                rgb(theme.fg, 1.0);
                cr.move_to(px, py + y_off);
                pangocairo::functions::show_layout(cr, &layout);
                cr.rectangle(px, py + ch - 2.0, lw as f64, 1.0);
                let _ = cr.fill();
            }

            if snap.cursor_visible {
                let (cx, cy) = snap.cursor;
                let rect = gdk::Rectangle::new((PAD + cx as f64 * cw) as i32, (PAD + cy as f64 * ch) as i32, cw as i32, ch as i32);
                im.set_cursor_location(&rect);
            }

            cr.identity_matrix();
            if let Some(sb) = sb {
                if sb_visible && sb.total > sb.len {
                    let hh = h as f64;
                    let thumb_h = (hh * sb.len as f64 / sb.total as f64).max(28.0);
                    let denom = (sb.total - sb.len) as f64;
                    let ty = (hh - thumb_h) * (sb.offset as f64 / denom).clamp(0.0, 1.0);
                    let alpha = if sb_drag { 0.5 } else { 0.3 };
                    cr.set_source_rgba(1.0, 1.0, 1.0, alpha);
                    let (x0, wd, r) = (w as f64 - 9.0, 5.0, 2.5);
                    cr.new_sub_path();
                    cr.arc(x0 + r, ty + r, r, std::f64::consts::PI, 1.5 * std::f64::consts::PI);
                    cr.arc(x0 + wd - r, ty + r, r, 1.5 * std::f64::consts::PI, 0.0);
                    cr.arc(x0 + wd - r, ty + thumb_h - r, r, 0.0, 0.5 * std::f64::consts::PI);
                    cr.arc(x0 + r, ty + thumb_h - r, r, 0.5 * std::f64::consts::PI, std::f64::consts::PI);
                    cr.close_path();
                    let _ = cr.fill();
                }
            }
            if bell {
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.12);
                cr.rectangle(0.0, 0.0, w as f64, h as f64);
                let _ = cr.fill();
            }

            state.borrow_mut().cells = cells;
        });
    }

    TermHandle { area, pid, state }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    #[test]
    fn finds_plain_url() {
        let row = chars("see https://example.com/a?b=1 now");
        assert_eq!(find_url_at(&row, 10).map(|r| r.2), Some("https://example.com/a?b=1".into()));
        assert!(find_url_at(&row, 0).is_none());
    }

    #[test]
    fn strips_trailing_punctuation() {
        let row = chars("(visit http://a.io/x), ok.");
        assert_eq!(find_url_at(&row, 10).map(|r| r.2), Some("http://a.io/x".into()));
        let row = chars("http://a.io/p_(x)).");
        assert_eq!(find_url_at(&row, 3).map(|r| r.2), Some("http://a.io/p_(x)".into()));
    }

    #[test]
    fn hit_ranges_are_exact() {
        let row = chars("ab http://x.io cd");
        let (a, b, _) = find_url_at(&row, 5).unwrap();
        assert_eq!((a, b), (3, 13));
        assert!(find_url_at(&row, 14).is_none());
    }

    #[test]
    fn locale_and_font_chain_helpers() {
        assert_eq!(utf8_locale_for("en_US\n"), "en_US.UTF-8");
        assert_eq!(utf8_locale_for("de_DE@rg=atzzzz"), "de_DE.UTF-8");
        assert_eq!(utf8_locale_for("pt-BR"), "pt_BR.UTF-8");
        assert_eq!(utf8_locale_for(""), "en_US.UTF-8");
        assert_eq!(utf8_locale_for("../../x"), "en_US.UTF-8");
        let chain = family_chain("JetBrains Mono");
        assert!(chain.starts_with("JetBrains Mono, Symbols Nerd Font Mono"));
        assert_eq!(chain.matches("Symbols Nerd Font Mono").count(), 1);
        assert!(family_chain("Symbols Nerd Font Mono").starts_with("Symbols Nerd Font Mono, Symbols Nerd Font,"));
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn finds_installed_fonts_without_fc_match() {
        assert!(family_installed("Menlo"));
        assert!(family_installed("menlo"), "case-insensitive");
        assert!(!family_installed("Definitely Not A Font 123"));
    }
}
