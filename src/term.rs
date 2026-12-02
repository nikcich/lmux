use std::os::raw::c_int;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LCell {
    pub cp: u32,
    pub extra: [u32; 7],
    pub fg: [u8; 3],
    pub bg: [u8; 3],
    pub ul: [u8; 3],
    pub ul_has: u8,
    pub flags: u16,
    pub has_bg: u8,
    pub selected: u8,
    pub wide: u8,
    pub pad: u8,
}

pub const BOLD: u16 = 1 << 0;
pub const ITALIC: u16 = 1 << 1;
pub const FAINT: u16 = 1 << 2;
pub const BLINK: u16 = 1 << 3;
pub const INVERSE: u16 = 1 << 4;
pub const INVISIBLE: u16 = 1 << 5;
pub const STRIKE: u16 = 1 << 6;
pub const OVERLINE: u16 = 1 << 7;

pub const WIDE: u8 = 1;
pub const SPACER_TAIL: u8 = 2;
pub const SPACER_HEAD: u8 = 3;

impl LCell {
    pub fn underline(&self) -> u8 {
        ((self.flags >> 8) & 7) as u8
    }

    pub fn text(&self) -> Option<String> {
        if self.cp == 0 {
            return None;
        }
        let mut s = String::new();
        s.push(char::from_u32(self.cp)?);
        for e in self.extra {
            if e == 0 {
                break;
            }
            if let Some(c) = char::from_u32(e) {
                s.push(c);
            }
        }
        Some(s)
    }
}

#[repr(C)]
pub struct LTermRaw {
    _private: [u8; 0],
}

extern "C" {
    fn lt_new(cols: u16, rows: u16) -> *mut LTermRaw;
    fn lt_free(t: *mut LTermRaw);
    fn lt_write(t: *mut LTermRaw, data: *const u8, len: usize);
    fn lt_resize(t: *mut LTermRaw, cols: u16, rows: u16, cw: u32, ch: u32);
    fn lt_take_response(t: *mut LTermRaw, out: *mut u8, cap: usize) -> usize;
    fn lt_take_bell(t: *mut LTermRaw) -> c_int;
    fn lt_scroll(t: *mut LTermRaw, delta: isize);
    fn lt_scroll_bottom(t: *mut LTermRaw);
    fn lt_scroll_top(t: *mut LTermRaw);
    fn lt_scroll_row(t: *mut LTermRaw, row: usize);
    fn lt_scrollbar(t: *mut LTermRaw, total: *mut u64, offset: *mut u64, len: *mut u64) -> c_int;
    fn lt_alt_screen(t: *mut LTermRaw) -> c_int;
    fn lt_mode(t: *mut LTermRaw, value: u16, ansi: c_int) -> c_int;
    fn lt_mouse_tracking(t: *mut LTermRaw) -> c_int;
    fn lt_mouse_encode(
        t: *mut LTermRaw,
        action: c_int,
        button: c_int,
        mods: u32,
        x: f32,
        y: f32,
        sw: u32,
        sh: u32,
        cw: u32,
        ch: u32,
        pad: u32,
        any_pressed: c_int,
        out: *mut u8,
        cap: usize,
    ) -> usize;
    fn lt_select_clear(t: *mut LTermRaw);
    fn lt_has_selection(t: *mut LTermRaw) -> c_int;
    fn lt_select_all(t: *mut LTermRaw);
    fn lt_sel_press(t: *mut LTermRaw, col: c_int, row: c_int, px: f64, py: f64, time_ns: u64);
    fn lt_sel_drag(
        t: *mut LTermRaw,
        col: c_int,
        row: c_int,
        px: f64,
        py: f64,
        cols: u32,
        cw: u32,
        pad: u32,
        sh: u32,
        rect: c_int,
    ) -> c_int;
    fn lt_sel_tick(
        t: *mut LTermRaw,
        col: c_int,
        row: c_int,
        px: f64,
        py: f64,
        cols: u32,
        cw: u32,
        pad: u32,
        sh: u32,
        rect: c_int,
    ) -> c_int;
    fn lt_sel_release(t: *mut LTermRaw, col: c_int, row: c_int, valid: c_int);
    fn lt_sel_extend(t: *mut LTermRaw, col: c_int, row: c_int);
    fn lt_selection_text(t: *mut LTermRaw, out: *mut u8, cap: usize) -> usize;
    fn lt_hyperlink_at(t: *mut LTermRaw, col: c_int, row: c_int, out: *mut u8, cap: usize) -> usize;
    fn lt_search_set(t: *mut LTermRaw, needle: *const u8, n: usize) -> usize;
    fn lt_search_step(t: *mut LTermRaw, dir: c_int, index: *mut usize, total: *mut usize) -> c_int;
    fn lt_search_end(t: *mut LTermRaw);
    fn lt_search_matches(t: *mut LTermRaw, out: *mut c_int, max: usize) -> usize;
    fn lt_set_theme(t: *mut LTermRaw, fg: *const u8, bg: *const u8, cursor: *const u8, palette: *const u8);
    fn lt_set_scrollback(t: *mut LTermRaw, lines: usize);
    fn lt_set_cursor_default(t: *mut LTermRaw, style: c_int, blink: c_int);
    fn lt_take_notification(t: *mut LTermRaw, title: *mut u8, tcap: usize, tlen: *mut usize, body: *mut u8, bcap: usize, blen: *mut usize) -> c_int;
    fn lt_title(t: *mut LTermRaw, out: *mut u8, cap: usize) -> usize;
    fn lt_snapshot(
        t: *mut LTermRaw,
        out: *mut LCell,
        cols: c_int,
        rows: c_int,
        cx: *mut c_int,
        cy: *mut c_int,
        cvis: *mut c_int,
        cstyle: *mut c_int,
        cblink: *mut c_int,
        dfg: *mut u8,
        dbg: *mut u8,
    ) -> c_int;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CursorStyle {
    Bar,
    Block,
    Underline,
    Hollow,
}

pub struct Snapshot {
    pub cursor: (i32, i32),
    pub cursor_visible: bool,
    pub cursor_style: CursorStyle,
    pub cursor_blinking: bool,
    pub default_fg: [u8; 3],
    #[allow(dead_code)]
    pub default_bg: [u8; 3],
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Autoscroll {
    None,
    Up,
    Down,
}

pub struct Scrollbar {
    pub total: u64,
    pub offset: u64,
    pub len: u64,
}

pub struct Term {
    raw: *mut LTermRaw,
}

fn autoscroll(v: c_int) -> Autoscroll {
    match v {
        1 => Autoscroll::Up,
        2 => Autoscroll::Down,
        _ => Autoscroll::None,
    }
}

impl Term {
    pub fn new(cols: u16, rows: u16) -> Term {
        let raw = unsafe { lt_new(cols, rows) };
        assert!(!raw.is_null(), "failed to create ghostty terminal");
        let mut t = Term { raw };
        // libghostty-vt disables clearing the old prompt on resize until a shell opts in with
        // `OSC 133;A;redraw=1`, but most shells (zsh, Powerlevel10k, ...) only send plain `133;A`. Opt in
        // up front, then return to "command output" so no prompt state leaks into the first real line.
        t.write(b"\x1b]133;A;redraw=1\x07\x1b]133;C\x07");
        t
    }

    pub fn write(&mut self, data: &[u8]) {
        unsafe { lt_write(self.raw, data.as_ptr(), data.len()) }
    }

    pub fn resize(&mut self, cols: u16, rows: u16, cw: u32, ch: u32) {
        unsafe { lt_resize(self.raw, cols, rows, cw, ch) }
    }

    pub fn take_response(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            let n = unsafe { lt_take_response(self.raw, buf.as_mut_ptr(), buf.len()) };
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n]);
        }
        out
    }

    pub fn take_bell(&mut self) -> bool {
        unsafe { lt_take_bell(self.raw) != 0 }
    }

    pub fn scroll(&mut self, delta: isize) {
        unsafe { lt_scroll(self.raw, delta) }
    }

    pub fn scroll_bottom(&mut self) {
        unsafe { lt_scroll_bottom(self.raw) }
    }

    pub fn scroll_top(&mut self) {
        unsafe { lt_scroll_top(self.raw) }
    }

    pub fn scroll_row(&mut self, row: u64) {
        unsafe { lt_scroll_row(self.raw, row as usize) }
    }

    pub fn scrollbar(&self) -> Option<Scrollbar> {
        let (mut total, mut offset, mut len) = (0u64, 0u64, 0u64);
        let ok = unsafe { lt_scrollbar(self.raw, &mut total, &mut offset, &mut len) };
        (ok != 0).then_some(Scrollbar { total, offset, len })
    }

    pub fn alt_screen(&self) -> bool {
        unsafe { lt_alt_screen(self.raw) != 0 }
    }

    pub fn mode(&self, value: u16, ansi: bool) -> bool {
        unsafe { lt_mode(self.raw, value, ansi as c_int) != 0 }
    }

    pub fn mouse_tracking(&self) -> bool {
        unsafe { lt_mouse_tracking(self.raw) != 0 }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn mouse_encode(
        &mut self,
        action: i32,
        button: i32,
        mods: u32,
        x: f32,
        y: f32,
        size: (u32, u32),
        cell: (u32, u32),
        pad: u32,
        any_pressed: bool,
    ) -> Vec<u8> {
        let mut buf = [0u8; 64];
        let n = unsafe {
            lt_mouse_encode(
                self.raw,
                action,
                button,
                mods,
                x,
                y,
                size.0,
                size.1,
                cell.0,
                cell.1,
                pad,
                any_pressed as c_int,
                buf.as_mut_ptr(),
                buf.len(),
            )
        };
        buf[..n].to_vec()
    }

    pub fn select_clear(&mut self) {
        unsafe { lt_select_clear(self.raw) }
    }

    pub fn has_selection(&self) -> bool {
        unsafe { lt_has_selection(self.raw) != 0 }
    }

    pub fn select_all(&mut self) {
        unsafe { lt_select_all(self.raw) }
    }

    pub fn sel_press(&mut self, col: i32, row: i32, px: f64, py: f64, time_ns: u64) {
        unsafe { lt_sel_press(self.raw, col, row, px, py, time_ns) }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn sel_drag(&mut self, col: i32, row: i32, px: f64, py: f64, cols: u32, cw: u32, pad: u32, sh: u32, rect: bool) -> Autoscroll {
        autoscroll(unsafe { lt_sel_drag(self.raw, col, row, px, py, cols, cw, pad, sh, rect as c_int) })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn sel_tick(&mut self, col: i32, row: i32, px: f64, py: f64, cols: u32, cw: u32, pad: u32, sh: u32, rect: bool) -> Autoscroll {
        autoscroll(unsafe { lt_sel_tick(self.raw, col, row, px, py, cols, cw, pad, sh, rect as c_int) })
    }

    pub fn sel_release(&mut self, col: i32, row: i32, valid: bool) {
        unsafe { lt_sel_release(self.raw, col, row, valid as c_int) }
    }

    pub fn sel_extend(&mut self, col: i32, row: i32) {
        unsafe { lt_sel_extend(self.raw, col, row) }
    }

    pub fn selection_text(&self) -> Option<String> {
        let mut buf = vec![0u8; 4 << 20];
        let n = unsafe { lt_selection_text(self.raw, buf.as_mut_ptr(), buf.len()) };
        (n > 0).then(|| String::from_utf8_lossy(&buf[..n]).into_owned())
    }

    pub fn hyperlink_at(&self, col: i32, row: i32) -> Option<String> {
        let mut buf = [0u8; 2048];
        let n = unsafe { lt_hyperlink_at(self.raw, col, row, buf.as_mut_ptr(), buf.len()) };
        (n > 0).then(|| String::from_utf8_lossy(&buf[..n]).into_owned())
    }

    pub fn search_set(&mut self, needle: &str) -> usize {
        unsafe { lt_search_set(self.raw, needle.as_ptr(), needle.len()) }
    }

    pub fn search_step(&mut self, dir: i32) -> Option<(usize, usize)> {
        let (mut idx, mut total) = (0usize, 0usize);
        let ok = unsafe { lt_search_step(self.raw, dir, &mut idx, &mut total) };
        (ok != 0).then_some((idx, total))
    }

    pub fn search_end(&mut self) {
        unsafe { lt_search_end(self.raw) }
    }

    pub fn search_matches(&self) -> Vec<(i32, i32, i32, i32)> {
        let mut buf = vec![0i32; 4 * 256];
        let n = unsafe { lt_search_matches(self.raw, buf.as_mut_ptr(), 256) };
        (0..n).map(|i| (buf[i * 4], buf[i * 4 + 1], buf[i * 4 + 2], buf[i * 4 + 3])).collect()
    }

    pub fn set_theme(&mut self, fg: [u8; 3], bg: [u8; 3], cursor: Option<[u8; 3]>, palette: Option<&[[u8; 3]; 256]>) {
        let flat: Option<Vec<u8>> = palette.map(|p| p.iter().flat_map(|c| c.iter().copied()).collect());
        unsafe {
            lt_set_theme(
                self.raw,
                fg.as_ptr(),
                bg.as_ptr(),
                cursor.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()),
                flat.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()),
            )
        }
    }

    pub fn set_scrollback(&mut self, lines: usize) {
        unsafe { lt_set_scrollback(self.raw, lines) }
    }

    pub fn set_cursor_default(&mut self, style: Option<CursorStyle>, blink: Option<bool>) {
        let s = match style {
            None => -1,
            Some(CursorStyle::Bar) => 0,
            Some(CursorStyle::Block) => 1,
            Some(CursorStyle::Underline) => 2,
            Some(CursorStyle::Hollow) => 3,
        };
        unsafe { lt_set_cursor_default(self.raw, s, blink.map_or(-1, |b| b as c_int)) }
    }

    pub fn take_notification(&mut self) -> Option<(String, String)> {
        let (mut t, mut b) = ([0u8; 512], [0u8; 2048]);
        let (mut tl, mut bl) = (0usize, 0usize);
        let ok = unsafe { lt_take_notification(self.raw, t.as_mut_ptr(), t.len(), &mut tl, b.as_mut_ptr(), b.len(), &mut bl) };
        (ok != 0).then(|| (String::from_utf8_lossy(&t[..tl]).into_owned(), String::from_utf8_lossy(&b[..bl]).into_owned()))
    }

    pub fn title(&self) -> String {
        let mut buf = [0u8; 256];
        let n = unsafe { lt_title(self.raw, buf.as_mut_ptr(), buf.len()) };
        String::from_utf8_lossy(&buf[..n]).into_owned()
    }

    pub fn snapshot(&mut self, cells: &mut [LCell], cols: i32, rows: i32) -> Option<Snapshot> {
        if cells.len() < (cols * rows) as usize {
            return None;
        }
        let (mut cx, mut cy, mut vis, mut style, mut blink) = (0, 0, 0, 0, 0);
        let (mut fg, mut bg) = ([0u8; 3], [0u8; 3]);
        let r = unsafe {
            lt_snapshot(
                self.raw,
                cells.as_mut_ptr(),
                cols,
                rows,
                &mut cx,
                &mut cy,
                &mut vis,
                &mut style,
                &mut blink,
                fg.as_mut_ptr(),
                bg.as_mut_ptr(),
            )
        };
        if r != 0 {
            return None;
        }
        Some(Snapshot {
            cursor: (cx, cy),
            cursor_visible: vis != 0,
            cursor_style: match style {
                0 => CursorStyle::Bar,
                2 => CursorStyle::Underline,
                3 => CursorStyle::Hollow,
                _ => CursorStyle::Block,
            },
            cursor_blinking: blink != 0,
            default_fg: fg,
            default_bg: bg,
        })
    }
}

impl Drop for Term {
    fn drop(&mut self) {
        unsafe { lt_free(self.raw) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn term(cols: u16, rows: u16) -> Term {
        let mut t = Term::new(cols, rows);
        t.resize(cols, rows, 8, 16);
        t
    }

    const NS: u64 = 1_000_000;

    #[test]
    fn double_click_selects_word_and_triple_click_selects_line() {
        let mut t = term(40, 5);
        t.write(b"hello world foo-bar\r\nsecond line here");
        t.sel_press(7, 0, 7.0 * 8.0, 4.0, 100 * NS);
        t.sel_release(7, 0, true);
        assert!(!t.has_selection());
        t.sel_press(7, 0, 7.0 * 8.0, 4.0, 200 * NS);
        assert_eq!(t.selection_text().as_deref(), Some("world"));
        t.sel_release(7, 0, true);
        t.sel_press(7, 0, 7.0 * 8.0, 4.0, 300 * NS);
        assert_eq!(t.selection_text().as_deref(), Some("hello world foo-bar"));
    }

    #[test]
    fn drag_selects_range_across_rows() {
        let mut t = term(40, 5);
        t.write(b"first row text\r\nsecond row text");
        t.sel_press(6, 0, 48.0, 4.0, 1_000 * NS);
        t.sel_drag(6, 1, 48.0, 20.0, 40, 8, 0, 80, false);
        t.sel_release(6, 1, true);
        assert_eq!(t.selection_text().as_deref(), Some("row text\nsecond"));
    }

    #[test]
    fn copy_joins_soft_wrapped_lines_and_select_all_covers_scrollback() {
        let mut t = term(20, 3);
        t.write(b"0123456789abcdefghijKLMNOPQRSTuvwxyz");
        t.write(b"\r\nline two\r\nline three\r\nline four\r\nline five");
        t.select_all();
        let text = t.selection_text().unwrap();
        assert!(text.starts_with("0123456789abcdefghijKLMNOPQRSTuvwxyz\n"), "{text:?}");
        assert!(text.ends_with("line five"), "{text:?}");
        assert!(text.contains("line two"));
    }

    #[test]
    fn mouse_reports_use_sgr_when_the_app_asks() {
        let mut t = term(80, 24);
        assert!(!t.mouse_tracking());
        t.write(b"\x1b[?1000h\x1b[?1006h");
        assert!(t.mouse_tracking());
        let press = t.mouse_encode(0, 1, 0, 8.0 * 4.0 + 1.0, 16.0 * 2.0 + 1.0, (640, 384), (8, 16), 0, false);
        assert_eq!(String::from_utf8_lossy(&press), "\x1b[<0;5;3M");
        let release = t.mouse_encode(1, 1, 0, 8.0 * 4.0 + 1.0, 16.0 * 2.0 + 1.0, (640, 384), (8, 16), 0, false);
        assert_eq!(String::from_utf8_lossy(&release), "\x1b[<0;5;3m");
    }

    #[test]
    fn alt_screen_scrollbar_and_modes() {
        let mut t = term(20, 3);
        assert!(!t.alt_screen());
        t.write(b"\x1b[?1049h");
        assert!(t.alt_screen());
        t.write(b"\x1b[?1049l");
        for i in 0..10 {
            t.write(format!("row {i}\r\n").as_bytes());
        }
        let sb = t.scrollbar().unwrap();
        assert!(sb.total > sb.len);
    }

    #[test]
    fn snapshot_reports_graphemes_wide_cells_and_cursor_style() {
        let mut t = term(20, 3);
        t.write("e\u{301} \u{65e5}\x1b[4:3mu\x1b[0m\x1b[2 q".as_bytes());
        let mut cells = vec![LCell::default(); 60];
        let snap = t.snapshot(&mut cells, 20, 3).unwrap();
        assert_eq!(cells[0].text().as_deref(), Some("e\u{301}"));
        assert_eq!(cells[2].text().as_deref(), Some("\u{65e5}"));
        assert_eq!(cells[2].wide, WIDE);
        assert_eq!(cells[3].wide, SPACER_TAIL);
        assert_eq!(cells[4].underline(), 3);
        assert_eq!(snap.cursor_style, CursorStyle::Block);
    }
}

#[cfg(test)]
mod search_tests {
    use super::*;

    #[test]
    fn search_finds_case_insensitively_across_scrollback_and_steps() {
        let mut t = Term::new(30, 3);
        t.resize(30, 3, 8, 16);
        for i in 0..12 {
            t.write(format!("line {i} Needle here\r\n").as_bytes());
        }
        assert_eq!(t.search_set("needle"), 12);
        let (idx, total) = t.search_step(1).unwrap();
        assert_eq!(total, 12);
        assert_eq!(idx, 0);
        let (idx2, _) = t.search_step(1).unwrap();
        assert_eq!(idx2, 1);
        assert!(t.has_selection());
        assert_eq!(t.selection_text().as_deref(), Some("Needle"));
        assert_eq!(t.search_set("zzz-not-there"), 0);
        t.search_end();
        assert!(!t.has_selection());
    }
}

#[cfg(test)]
mod theme_tests {
    use super::*;

    #[test]
    fn theme_colors_notifications_and_scrollback_apply() {
        let mut t = Term::new(40, 4);
        t.resize(40, 4, 8, 16);
        let mut pal = [[0u8; 3]; 256];
        pal[1] = [10, 20, 30];
        t.set_theme([200, 201, 202], [1, 2, 3], Some([9, 9, 9]), Some(&pal));
        t.set_scrollback(300);
        t.set_cursor_default(Some(CursorStyle::Bar), Some(true));
        t.write(b"\x1b[31mred\x1b[0m plain");
        let mut cells = vec![LCell::default(); 160];
        let snap = t.snapshot(&mut cells, 40, 4).unwrap();
        assert_eq!(snap.default_fg, [200, 201, 202]);
        assert_eq!(snap.default_bg, [1, 2, 3]);
        assert_eq!(cells[0].fg, [10, 20, 30]);
        assert_eq!(cells[5].fg, [200, 201, 202]);
        for i in 0..20000 {
            t.write(format!("line {i}\r\n").as_bytes());
        }
        let sb = t.scrollbar().unwrap();
        assert!(sb.total < 5000, "scrollback should be capped well below 20000 lines, got {}", sb.total);

        t.write(b"\x1b]9;Build finished\x07\x1b]777;notify;Claude Code;Waiting for input\x07");
        assert_eq!(t.take_notification(), Some(("".into(), "Build finished".into())));
        assert_eq!(t.take_notification(), Some(("Claude Code".into(), "Waiting for input".into())));
        assert_eq!(t.take_notification(), None);
    }
}

#[cfg(test)]
mod prompt_redraw_tests {
    use super::*;

    fn rows(t: &mut Term, cols: i32, n: i32) -> Vec<String> {
        let mut cells = vec![LCell::default(); (cols * n) as usize];
        t.snapshot(&mut cells, cols, n).unwrap();
        (0..n)
            .map(|y| {
                (0..cols)
                    .map(|x| char::from_u32(cells[(y * cols + x) as usize].cp).filter(|c| *c != '\0').unwrap_or(' '))
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect()
    }

    #[test]
    fn resize_clears_prompt_marked_with_plain_osc133() {
        let mut t = Term::new(40, 5);
        t.resize(40, 5, 8, 16);
        t.write(b"out\r\n\x1b]133;A\x07$ \x1b]133;B\x07");
        t.resize(30, 5, 8, 16);
        let r = rows(&mut t, 30, 5);
        assert_eq!(r[0], "out");
        assert_eq!(r[1], "", "prompt should be cleared for the shell to redraw: {r:?}");
    }

    #[test]
    fn resize_keeps_command_output() {
        let mut t = Term::new(40, 5);
        t.resize(40, 5, 8, 16);
        t.write(b"\x1b]133;A\x07$ \x1b]133;B\x07ls\r\n\x1b]133;C\x07file1\r\nfile2");
        t.resize(30, 5, 8, 16);
        let r = rows(&mut t, 30, 5);
        assert_eq!(&r[1..3], ["file1", "file2"], "{r:?}");
    }
}
