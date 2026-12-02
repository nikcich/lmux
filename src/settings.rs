use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    gdk, gio, Align, Box as GBox, Button, DrawingArea, DropDown, Entry, Label, Orientation, Scale, ScrolledWindow,
    Separator, SpinButton, Switch, Window,
};

use crate::config::{self, Config};
use crate::keymap;

thread_local! {
    static OPEN: RefCell<Option<Window>> = const { RefCell::new(None) };
}

fn row(title: &str, desc: &str, control: &impl IsA<gtk4::Widget>) -> GBox {
    let r = GBox::new(Orientation::Horizontal, 16);
    r.add_css_class("srow");
    let left = GBox::new(Orientation::Vertical, 2);
    left.set_hexpand(true);
    left.set_valign(Align::Center);
    let t = Label::new(Some(title));
    t.add_css_class("srow-title");
    t.set_xalign(0.0);
    left.append(&t);
    if !desc.is_empty() {
        let d = Label::new(Some(desc));
        d.add_css_class("srow-desc");
        d.set_xalign(0.0);
        d.set_wrap(true);
        left.append(&d);
    }
    control.set_valign(Align::Center);
    r.append(&left);
    r.append(control);
    r
}

fn group(title: &str, rows: Vec<GBox>) -> GBox {
    let g = GBox::new(Orientation::Vertical, 0);
    let h = Label::new(Some(title));
    h.add_css_class("stitle");
    h.set_xalign(0.0);
    g.append(&h);
    let card = GBox::new(Orientation::Vertical, 0);
    card.add_css_class("sgroup");
    let n = rows.len();
    for (i, r) in rows.into_iter().enumerate() {
        card.append(&r);
        if i + 1 < n {
            let sep = Separator::new(Orientation::Horizontal);
            sep.add_css_class("ssep");
            card.append(&sep);
        }
    }
    g.append(&card);
    g
}

fn index_of(list: &[&str], v: &str) -> u32 {
    list.iter().position(|x| *x == v).unwrap_or(0) as u32
}

fn swatches(cfg: &Config) -> DrawingArea {
    let area = DrawingArea::new();
    area.set_content_width(236);
    area.set_content_height(22);
    let th = config::resolve_theme(cfg);
    area.set_draw_func(move |_, cr, w, h| {
        let rgb = |c: [u8; 3]| cr.set_source_rgb(c[0] as f64 / 255.0, c[1] as f64 / 255.0, c[2] as f64 / 255.0);
        rgb(th.bg);
        cr.rectangle(0.0, 0.0, w as f64, h as f64);
        let _ = cr.fill();
        let mut colors: Vec<[u8; 3]> = vec![th.fg, th.selection];
        if let Some(p) = th.palette16 {
            colors.extend(p[1..7].iter().copied());
        }
        for (i, c) in colors.iter().enumerate() {
            rgb(*c);
            cr.arc(14.0 + i as f64 * 26.0, h as f64 / 2.0, 6.0, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();
        }
    });
    area.add_css_class("swatchstrip");
    area
}

fn all_families(win: &Window) -> Vec<String> {
    let mut v: Vec<String> = win.pango_context().list_families().into_iter().map(|f| f.name().to_string()).collect();
    v.sort_by_key(|s| s.to_lowercase());
    v.dedup();
    v
}

fn searchable(dd: &DropDown) {
    dd.set_expression(Some(&gtk4::PropertyExpression::new(gtk4::StringObject::static_type(), None::<&gtk4::Expression>, "string")));
    dd.set_enable_search(true);
}

fn monospace_families(win: &Window) -> Vec<String> {
    let mut v: Vec<String> = win.pango_context().list_families().into_iter().filter(|f| f.is_monospace()).map(|f| f.name().to_string()).collect();
    v.sort_by_key(|s| s.to_lowercase());
    v.dedup();
    v
}

pub fn open(parent: &impl IsA<Window>) {
    let existing = OPEN.with(|o| o.borrow().clone());
    if let Some(w) = existing {
        w.present();
        return;
    }
    let win = Window::builder().title("Settings").transient_for(parent).modal(false).default_width(680).default_height(720).build();
    win.add_css_class("settings");
    let cfg = config::current();
    let busy = Rc::new(Cell::new(false));

    let theme_names: Vec<&str> = config::THEME_NAMES.to_vec();
    let theme_dd = DropDown::from_strings(&theme_names);
    theme_dd.set_width_request(200);
    let strip = Rc::new(RefCell::new(swatches(&cfg)));
    let theme_box = GBox::new(Orientation::Vertical, 8);
    theme_box.set_halign(Align::End);
    theme_box.append(&theme_dd);
    theme_box.append(&*strip.borrow());

    let mut fams = vec!["Automatic".to_string()];
    fams.extend(monospace_families(&win));
    let fam_refs: Vec<&str> = fams.iter().map(String::as_str).collect();
    let font_dd = DropDown::from_strings(&fam_refs);
    font_dd.set_width_request(220);
    searchable(&font_dd);
    let mut ui_fams = vec!["Automatic".to_string()];
    ui_fams.extend(all_families(&win));
    let ui_refs: Vec<&str> = ui_fams.iter().map(String::as_str).collect();
    let ui_font_dd = DropDown::from_strings(&ui_refs);
    ui_font_dd.set_width_request(220);
    searchable(&ui_font_dd);
    let ui_scale = SpinButton::with_range(70.0, 160.0, 5.0);

    let size = SpinButton::with_range(6.0, 32.0, 0.5);
    size.set_digits(1);
    let cursor_dd = DropDown::from_strings(&["Follow the program", "Block", "Bar", "Underline"]);
    let blink_dd = DropDown::from_strings(&["Follow the program", "Blinking", "Steady"]);
    let scroll = SpinButton::with_range(0.0, 1_000_000.0, 1000.0);
    let bell_dd = DropDown::from_strings(&["Sound and flash", "Flash only", "Sound only", "Off"]);
    let copy_sw = Switch::new();
    let shell_e = Entry::new();
    shell_e.set_placeholder_text(Some("Default ($SHELL)"));
    shell_e.set_width_request(220);
    let restore_sw = Switch::new();
    let confirm_sw = Switch::new();
    let desk_sw = Switch::new();
    let ring_sw = Switch::new();
    let bellmark_sw = Switch::new();
    let sound_sw = Switch::new();
    let sound_vol = SpinButton::with_range(0.0, 100.0, 5.0);
    let test_btn = Button::with_label("Play");
    test_btn.add_css_class("sbutton");
    test_btn.connect_clicked(|_| crate::sound::play());
    let vol_box = GBox::new(Orientation::Horizontal, 8);
    vol_box.append(&sound_vol);
    vol_box.append(&test_btn);
    let _ = Scale::NONE;

    let refresh = {
        let (busy, strip) = (busy.clone(), strip.clone());
        let (theme_dd, font_dd, size, cursor_dd, blink_dd, scroll, bell_dd, copy_sw, shell_e, restore_sw, confirm_sw, desk_sw, ring_sw, bellmark_sw, sound_sw, sound_vol, ui_font_dd, ui_scale) = (
            theme_dd.clone(), font_dd.clone(), size.clone(), cursor_dd.clone(), blink_dd.clone(), scroll.clone(), bell_dd.clone(), copy_sw.clone(),
            shell_e.clone(), restore_sw.clone(), confirm_sw.clone(), desk_sw.clone(), ring_sw.clone(), bellmark_sw.clone(), sound_sw.clone(), sound_vol.clone(), ui_font_dd.clone(), ui_scale.clone(),
        );
        let fams = fams.clone();
        let ui_fams = ui_fams.clone();
        let theme_box = theme_box.clone();
        move |c: &Config| {
            busy.set(true);
            theme_dd.set_selected(index_of(&config::THEME_NAMES.to_vec(), &c.theme.name));
            let fi = fams.iter().position(|f| f.eq_ignore_ascii_case(&c.terminal.font_family)).unwrap_or(0);
            font_dd.set_selected(fi as u32);
            size.set_value(c.terminal.font_size);
            let ui_i = ui_fams.iter().position(|f| f.eq_ignore_ascii_case(&c.ui.font_family)).unwrap_or(0);
            ui_font_dd.set_selected(ui_i as u32);
            ui_scale.set_value(c.ui.font_scale as f64);
            cursor_dd.set_selected(index_of(&["auto", "block", "bar", "underline"], &c.terminal.cursor_style));
            blink_dd.set_selected(index_of(&["auto", "on", "off"], &c.terminal.cursor_blink));
            scroll.set_value(c.terminal.scrollback_lines as f64);
            bell_dd.set_selected(index_of(&["both", "visual", "sound", "none"], &c.terminal.bell));
            copy_sw.set_active(c.terminal.copy_on_select);
            if shell_e.text() != c.terminal.shell {
                shell_e.set_text(&c.terminal.shell);
            }
            restore_sw.set_active(c.window.restore_session);
            confirm_sw.set_active(c.window.confirm_close);
            desk_sw.set_active(c.notifications.desktop);
            ring_sw.set_active(c.notifications.ring);
            bellmark_sw.set_active(c.notifications.bell_marks_unread);
            sound_sw.set_active(c.notifications.sound);
            sound_vol.set_value(c.notifications.sound_volume as f64);
            let old = strip.replace(swatches(c));
            theme_box.remove(&old);
            theme_box.append(&*strip.borrow());
            busy.set(false);
        }
    };
    refresh(&cfg);

    macro_rules! guarded {
        ($busy:expr, $body:expr) => {{
            let b = $busy.clone();
            move |w| {
                if !b.get() {
                    ($body)(w);
                }
            }
        }};
    }
    theme_dd.connect_selected_notify(guarded!(busy, |d: &DropDown| config::set_str("theme", "name", config::THEME_NAMES[d.selected() as usize])));
    {
        let fams_rc = Rc::new(fams.clone());
        font_dd.connect_selected_notify(guarded!(busy, {
            let f = fams_rc.clone();
            move |d: &DropDown| {
                let i = d.selected() as usize;
                config::set_str("terminal", "font_family", if i == 0 { "" } else { &f[i] });
            }
        }));
    }
    {
        let fams_rc = Rc::new(ui_fams.clone());
        ui_font_dd.connect_selected_notify(guarded!(busy, {
            let f = fams_rc.clone();
            move |d: &DropDown| {
                let i = d.selected() as usize;
                config::set_str("ui", "font_family", if i == 0 { "" } else { &f[i] });
            }
        }));
    }
    ui_scale.connect_value_changed(guarded!(busy, |s: &SpinButton| config::set_int("ui", "font_scale", s.value() as i64)));
    size.connect_value_changed(guarded!(busy, |s: &SpinButton| config::set_f64("terminal", "font_size", s.value())));
    cursor_dd.connect_selected_notify(guarded!(busy, |d: &DropDown| config::set_str("terminal", "cursor_style", ["auto", "block", "bar", "underline"][d.selected() as usize])));
    blink_dd.connect_selected_notify(guarded!(busy, |d: &DropDown| config::set_str("terminal", "cursor_blink", ["auto", "on", "off"][d.selected() as usize])));
    scroll.connect_value_changed(guarded!(busy, |s: &SpinButton| config::set_int("terminal", "scrollback_lines", s.value() as i64)));
    bell_dd.connect_selected_notify(guarded!(busy, |d: &DropDown| config::set_str("terminal", "bell", ["both", "visual", "sound", "none"][d.selected() as usize])));
    copy_sw.connect_active_notify(guarded!(busy, |s: &Switch| config::set_bool("terminal", "copy_on_select", s.is_active())));
    shell_e.connect_changed(guarded!(busy, |e: &Entry| config::set_str("terminal", "shell", e.text().as_str())));
    restore_sw.connect_active_notify(guarded!(busy, |s: &Switch| config::set_bool("window", "restore_session", s.is_active())));
    confirm_sw.connect_active_notify(guarded!(busy, |s: &Switch| config::set_bool("window", "confirm_close", s.is_active())));
    desk_sw.connect_active_notify(guarded!(busy, |s: &Switch| config::set_bool("notifications", "desktop", s.is_active())));
    ring_sw.connect_active_notify(guarded!(busy, |s: &Switch| config::set_bool("notifications", "ring", s.is_active())));
    sound_vol.connect_value_changed(guarded!(busy, |s: &SpinButton| config::set_int("notifications", "sound_volume", s.value() as i64)));
    sound_sw.connect_active_notify(guarded!(busy, |s: &Switch| config::set_bool("notifications", "sound", s.is_active())));
    bellmark_sw.connect_active_notify(guarded!(busy, |s: &Switch| config::set_bool("notifications", "bell_marks_unread", s.is_active())));

    let content = GBox::new(Orientation::Vertical, 22);
    content.set_margin_top(24);
    content.set_margin_bottom(28);
    content.set_margin_start(28);
    content.set_margin_end(28);

    let banner = Label::new(None);
    banner.add_css_class("sbanner");
    banner.set_xalign(0.0);
    banner.set_wrap(true);
    banner.set_visible(false);
    content.append(&banner);

    content.append(&group("Appearance", vec![
        row("Theme", "Colors for the terminal and the whole window.", &theme_box),
        row("Interface font", "Used for the sidebar, tabs, menus and dialogs. Type to search.", &ui_font_dd),
        row("Interface text size", "Percent. Scales the sidebar, tabs, menus and dialogs.", &ui_scale),
        row("Terminal font", "Monospace fonts installed on this system. Type to search.", &font_dd),
        row("Terminal font size", "In points. Ctrl+= and Ctrl+- zoom temporarily.", &size),
    ]));
    content.append(&group("Terminal", vec![
        row("Cursor shape", "", &cursor_dd),
        row("Cursor blinking", "", &blink_dd),
        row("Scrollback", "Lines kept per terminal. 0 keeps everything.", &scroll),
        row("Copy on select", "Also copy selected text to the clipboard.", &copy_sw),
        row("Bell", "What happens when a program rings the terminal bell.", &bell_dd),
        row("Shell", "Program started in new terminals.", &shell_e),
    ]));
    content.append(&group("Behavior", vec![
        row("Restore session", "Reopen your workspaces, tabs and splits when lmux starts.", &restore_sw),
        row("Confirm before closing", "Ask before closing the last terminal or one that is busy.", &confirm_sw),
    ]));
    content.append(&group("Notifications", vec![
        row("Desktop notifications", "Show a system notification for terminal and agent alerts.", &desk_sw),
        row("Notification sound", "Play a short sound when something needs you and you are not looking.", &sound_sw),
        row("Sound volume", "Percent of your system volume. Press Play to hear it.", &vol_box),
        row("Highlight panes", "Draw a ring around panes that need your attention.", &ring_sw),
        row("Bell counts as unread", "A bell in a pane you are not looking at marks it unread.", &bellmark_sw),
    ]));

    let key_rows: Vec<GBox> = keymap::bindings()
        .into_iter()
        .map(|(label, acc)| {
            let l = Label::new(Some(&acc));
            l.add_css_class("kbd");
            row(label, "", &l)
        })
        .collect();
    content.append(&group("Shortcuts", key_rows));
    let note = Label::new(Some("To change a shortcut, add it under [keys] in config.toml, for example split_right = \"ctrl+alt+r\". An empty string turns it off."));
    note.add_css_class("srow-desc");
    note.set_wrap(true);
    note.set_xalign(0.0);
    content.append(&note);

    let footer = GBox::new(Orientation::Horizontal, 10);
    footer.set_halign(Align::End);
    let open_btn = Button::with_label("Open config file");
    open_btn.add_css_class("sbutton");
    open_btn.connect_clicked(|_| {
        let uri = gio::File::for_path(config::path()).uri();
        let _ = gio::AppInfo::launch_default_for_uri(&uri, None::<&gio::AppLaunchContext>);
    });
    let reset_btn = Button::with_label("Reset to defaults");
    reset_btn.add_css_class("sbutton");
    reset_btn.connect_clicked(|_| {
        let _ = std::fs::write(config::path(), config::TEMPLATE);
        config::reload();
    });
    footer.append(&reset_btn);
    footer.append(&open_btn);
    content.append(&footer);

    let scroller = ScrolledWindow::new();
    scroller.set_child(Some(&content));
    scroller.set_hscrollbar_policy(gtk4::PolicyType::Never);
    win.set_child(Some(&scroller));

    let subscription_win = win.downgrade();
    let banner2 = banner.clone();
    config::subscribe(move |c| {
        if subscription_win.upgrade().is_none() {
            return;
        }
        refresh(c);
        match config::last_error() {
            Some(e) => {
                banner2.set_text(&format!("config.toml has an error and is being ignored until it is fixed: {e}"));
                banner2.set_visible(true);
            }
            None => banner2.set_visible(false),
        }
    });

    let keys = gtk4::EventControllerKey::new();
    {
        let w = win.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                w.close();
                gtk4::glib::Propagation::Stop
            } else {
                gtk4::glib::Propagation::Proceed
            }
        });
    }
    win.add_controller(keys);
    win.connect_close_request(|_| {
        OPEN.with(|o| *o.borrow_mut() = None);
        gtk4::glib::Propagation::Proceed
    });
    OPEN.with(|o| *o.borrow_mut() = Some(win.clone()));
    win.present();
}
