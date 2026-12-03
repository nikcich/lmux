/// Tests that spawn child processes take this while spawning, and tests that create-then-drop sockets take it too:
/// on macOS a socket's close-on-exec flag is set a moment after creation, so a concurrently spawned child could
/// inherit the fd and keep a "dropped" listener alive.
#[cfg(test)]
pub(crate) static SPAWN_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

mod config;
mod icons;
mod ipc;
mod keymap;
mod keys;
mod procinfo;
mod notes;
mod pane;
mod session;
mod setup;
mod sound;
mod settings;
mod term;
mod terminal;
mod update;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk4::glib::{self, Propagation};
use gtk4::prelude::*;
use gtk4::{
    gdk, gio, Application, Entry, GestureClick, ApplicationWindow, Box as GBox, EventControllerKey, HeaderBar,
    Label, ListBox, ListBoxRow, Orientation, Paned, PropagationPhase, ScrolledWindow, Stack,
    Widget,
};

use icons::{icon_button, icon_widget, Icon};
use keymap::Action;
use pane::{menu_item, new_menu_popover, show_menu, Callbacks, Edge, Pane};

const PALETTE: [(&str, &str); 8] = [
    ("Blue", "#4aa3ff"),
    ("Green", "#3ddc84"),
    ("Orange", "#ff9f43"),
    ("Purple", "#a78bfa"),
    ("Pink", "#f472b6"),
    ("Teal", "#2dd4bf"),
    ("Yellow", "#f7c948"),
    ("Red", "#ff6b6b"),
];

const CSS: &str = "
* { outline: none; }
window, .background { background: #1e1e20; font-family: 'Inter', 'Noto Sans', sans-serif; font-size: 13px; }

headerbar { background: #161618; background-image: none; border: none; border-bottom: 1px solid #101012; box-shadow: none; min-height: 44px; padding: 0 12px; color: #8d8d83; }
headerbar button { color: #8d8d83; background: transparent; box-shadow: none; border: none; min-height: 28px; min-width: 28px; padding: 0; margin: 0 2px; border-radius: 8px; transition: background-color 120ms ease-out, color 120ms ease-out; }
headerbar button:hover { background: #222224; color: #f0f0f0; }
headerbar button:active { background: #29292b; }
headerbar button.winclose:hover { background: #e5484d; color: #ffffff; }
.headtitle { color: #ececec; font-weight: 600; font-size: 13px; }
.headsub { color: #6f6f66; font-size: 12px; }
.headicon { color: #6f6f66; }

.sidebar { background: #161618; min-width: 236px; border-right: 1px solid #101012; }
.sidebar list, .sidebar scrolledwindow { background: transparent; }
.sidebar list { padding: 2px 0 8px 0; }
.sidehead { padding: 12px 18px 6px 18px; }
.sidetitle { font-size: 11px; font-weight: 600; letter-spacing: 0.6px; color: #6f6f66; }
.sidecount { font-size: 11px; font-weight: 600; color: #4c4c4e; background: #1d1d1f; border-radius: 8px; padding: 1px 7px; }
.sidebar row { padding: 0; margin: 1px 8px; border-radius: 8px; background: transparent; transition: background-color 120ms ease-out; }
.sidebar row:hover { background: #1d1d1f; }
.sidebar row:selected { background: #0a84ff; }
.ws { padding: 9px 10px 9px 14px; }
.ribbon { background: transparent; border-radius: 1px; min-width: 2px; }
row:selected .ws .wstitle { font-weight: 600; font-size: 13px; color: #ececec; }
.ws .wsmeta { font-size: 11.5px; color: #858579; }
.ws .wsbranch { color: #858579; }
row:selected .ws .wstitle { color: #ffffff; }
row:selected .ws .wsmeta, row:selected .ws .wsbranch { color: rgba(255, 255, 255, 0.7); }
.wshint { font-size: 11px; font-weight: 500; color: #4c4c4e; transition: opacity 120ms ease-out; }
row:selected .wshint { color: rgba(255, 255, 255, 0.6); }
.wsclose { min-height: 22px; min-width: 22px; padding: 0; margin: 0; border-radius: 7px; background: transparent; border: none; box-shadow: none; color: #8d8d83; opacity: 0; transition: opacity 120ms ease-out, background-color 120ms ease-out; }
row:hover .wsclose { opacity: 0.8; }
row:hover .wshint { opacity: 0; }
row:selected .wsclose { color: #ffffff; }
.wsclose:hover { opacity: 1; background: rgba(255, 255, 255, 0.16); }
.newws { margin: 4px 8px 10px 8px; padding: 8px 12px; border-radius: 10px; background: transparent; color: #8d8d83; border: 1px dashed #2a2a2c; box-shadow: none; font-weight: 500; transition: background-color 120ms ease-out, color 120ms ease-out, border-color 120ms ease-out; }
.updatebtn { margin: 0 8px 4px 8px; padding: 6px 12px; border-radius: 10px; background: #0a84ff; color: #fff; border: none; box-shadow: none; font-weight: 500; }
.updatebtn:hover { background: #3d8bf0; }
.newws:hover { background: #1d1d1f; color: #ececec; border-color: #3b3b3d; }

.ribbon.c0 { background: #4aa3ff; }
.tabmenu button.swatch.c0, .tabmenu button.swatch.c0:hover { background: #4aa3ff; }
.ribbon.c1 { background: #3ddc84; }
.tabmenu button.swatch.c1, .tabmenu button.swatch.c1:hover { background: #3ddc84; }
.ribbon.c2 { background: #ff9f43; }
.tabmenu button.swatch.c2, .tabmenu button.swatch.c2:hover { background: #ff9f43; }
.ribbon.c3 { background: #a78bfa; }
.tabmenu button.swatch.c3, .tabmenu button.swatch.c3:hover { background: #a78bfa; }
.ribbon.c4 { background: #f472b6; }
.tabmenu button.swatch.c4, .tabmenu button.swatch.c4:hover { background: #f472b6; }
.ribbon.c5 { background: #2dd4bf; }
.tabmenu button.swatch.c5, .tabmenu button.swatch.c5:hover { background: #2dd4bf; }
.ribbon.c6 { background: #f7c948; }
.tabmenu button.swatch.c6, .tabmenu button.swatch.c6:hover { background: #f7c948; }
.ribbon.c7 { background: #ff6b6b; }
.tabmenu button.swatch.c7, .tabmenu button.swatch.c7:hover { background: #ff6b6b; }

.menulabel { font-size: 11px; font-weight: 600; letter-spacing: 0.4px; color: #7a7a70; padding: 8px 12px 4px 12px; }
.swatches { padding: 2px 12px 8px 12px; }
.tabmenu button.swatch { min-width: 18px; min-height: 18px; padding: 0; margin: 0; border-radius: 9px; border: none; box-shadow: none; background-image: none; transition: box-shadow 100ms ease-out; }
.tabmenu button.swatch:hover { box-shadow: 0 0 0 2px #2e2e30; }
.tabmenu button.swatch.sel { box-shadow: 0 0 0 2px #222224, 0 0 0 3.5px #ececec; }
.tabmenu button.swatch.cnone, .tabmenu button.swatch.cnone:hover { background: transparent; border: 1.5px dashed #48484a; }

.settings { background: #1e1e20; }
.stitle { font-size: 12px; font-weight: 600; letter-spacing: 0.3px; color: #8d8d83; padding: 0 4px 8px 4px; }
.sgroup { background: #19191b; border: 1px solid #131315; border-radius: 12px; }
.srow { padding: 14px 16px; }
.srow-title { font-weight: 500; font-size: 13px; color: #ececec; }
.srow-desc { font-size: 12px; color: #858579; }
.ssep { background: #131315; min-height: 1px; }
.sbanner { background: rgba(229, 72, 77, 0.16); color: #ff9b9e; border-radius: 10px; padding: 10px 12px; }
.sbutton { padding: 7px 14px; border-radius: 8px; background: #222224; border: none; box-shadow: none; color: #dcdcd2; }
.sbutton:hover { background: #29292b; }
.settings dropdown > button, .settings spinbutton, .settings entry { min-height: 32px; border-radius: 8px; background: #222224; border: none; box-shadow: none; color: #ececec; }
.swatchstrip { border-radius: 8px; }

.sidebar row.drop-before { box-shadow: inset 0 3px 0 #0a84ff; }
.sidebar row.drop-after { box-shadow: inset 0 -3px 0 #0a84ff; }
.zoombadge { font-size: 10px; font-weight: 700; letter-spacing: 0.6px; color: #0a84ff; background: rgba(10, 132, 255, 0.14); border-radius: 6px; padding: 2px 7px; margin: 0 6px; }
.pane.zoomed .panebar { box-shadow: inset 0 -2px 0 rgba(10, 132, 255, 0.55); }
.kbd { font-family: monospace; font-size: 12px; color: #c8c8be; background: #222224; border-radius: 6px; padding: 3px 9px; }
.wsstate { font-size: 12px; font-weight: 500; }
.wsstate.working { color: #ffd60a; }
.wsstate.waiting { color: #ff9f0a; }
.wsstate.resume { color: #8e8e93; }
.wsstate.resume-waiting { color: #ff9f0a; }
row:selected .ws .wsstate { color: rgba(255, 255, 255, 0.95); }
.wsnote { font-size: 12px; font-weight: 500; color: #c8c8be; }
row:selected .ws .wsnote { color: rgba(255, 255, 255, 0.9); }
.wsbadge { background: #0a84ff; color: #ffffff; border-radius: 9px; min-width: 18px; padding: 1px 6px; font-size: 11px; font-weight: 700; }
row:hover .wsbadge { opacity: 0; }
.tabdot { min-width: 8px; min-height: 8px; border-radius: 4px; background: #0a84ff; margin-left: 2px; }
.bellbadge { background: #0a84ff; color: #ffffff; border-radius: 8px; min-width: 14px; padding: 0 4px; font-size: 10px; font-weight: 700; margin: 1px 1px 0 0; }
.notifs .notifhead { padding: 8px 6px 6px 12px; }
.notiftitle { font-weight: 600; font-size: 13px; color: #ececec; }
.notifs button.notifitem { padding: 9px 12px; border-radius: 8px; }
.notifitem .nt { font-weight: 600; color: #a8a89e; }
.notifitem .nt-unread { font-weight: 600; color: #ffffff; }
.notifitem .nb { color: #a8a89e; font-size: 12px; }
.notifitem .nm { color: #6f6f66; font-size: 11px; }
.tabmenu button.notifitem:hover .nb, .tabmenu button.notifitem:hover .nm { color: rgba(255, 255, 255, 0.82); }
.notifempty { color: #858579; padding: 18px 16px; }
.panebar { background: #161618; min-height: 40px; padding: 0 8px 0 6px; border-bottom: none; }
.panetab { padding: 0 8px 0 12px; margin: 6px 2px 0 2px; background: transparent; color: #8d8d83; border-radius: 9px 9px 0 0; min-height: 34px; font-size: 13px; font-weight: 500; transition: background-color 120ms ease-out, color 120ms ease-out; }
.panetab:hover { background: #1c1c1e; color: #c8c8be; }
.panetab.active { background: #1e1e20; color: #ececec; }
.panetab.drop-before { box-shadow: inset 3px 0 0 #0a84ff; }
.panetab.drop-after { box-shadow: inset -3px 0 0 #0a84ff; }
.tabclose { min-height: 20px; min-width: 20px; padding: 0; margin: 0 0 0 2px; border-radius: 6px; background: transparent; border: none; box-shadow: none; color: #8d8d83; opacity: 0; transition: opacity 120ms ease-out, background-color 120ms ease-out; }
.panetab:hover .tabclose, .panetab.active .tabclose { opacity: 0.7; }
.panetab .tabclose:hover { opacity: 1; background: #2a2a2c; color: #ffffff; }
.barbtn { min-height: 28px; min-width: 28px; padding: 0; margin: 6px 1px; color: #8d8d83; border-radius: 8px; background: transparent; border: none; box-shadow: none; transition: background-color 120ms ease-out, color 120ms ease-out; }
.barbtn:hover { background: #222224; color: #f0f0f0; }
.barbtn:active { background: #29292b; }

paned > separator { background-color: #161618; background-image: none; min-width: 6px; min-height: 6px; border: none; box-shadow: none; }
paned > separator.wide { background-color: #161618; background-image: none; box-shadow: none; }

popover.background { background: transparent; box-shadow: none; border: none; padding: 0; margin: 0; }
popover.background > contents { background: #222224; border: 1px solid #2e2e30; border-radius: 12px; box-shadow: none; padding: 6px; margin: 0; }
popover.background > arrow { background: transparent; border: none; min-width: 0; min-height: 0; }
.tabmenu button { padding: 7px 12px; border-radius: 6px; min-height: 0; color: #dcdcd2; font-size: 13px; font-weight: 500; transition: none; }
.tabmenu button:hover { background: rgba(10, 132, 255, 0.45); color: #ffffff; }
.tabmenu button:disabled { color: #6a6a6a; background: transparent; }
.searchbar { background: #222224; border: 1px solid #2e2e30; border-radius: 12px; padding: 5px 6px 5px 6px; box-shadow: 0 6px 20px rgba(0, 0, 0, 0.35); }
.searchbar entry { min-height: 28px; padding: 0 10px; border-radius: 8px; background: #19191b; border: none; box-shadow: none; color: #ececec; }
.searchcount { font-size: 12px; color: #858579; padding: 0 6px; }
.menuhint { font-size: 11px; font-weight: 500; color: #7a7a70; }
.tabmenu button:hover .menuhint { color: rgba(255, 255, 255, 0.72); }
.tabmenu button:disabled .menuhint { color: #444446; }
.tabmenu separator { background: #2e2e30; min-height: 1px; margin: 6px 8px; }
.tabmenu entry { margin: 4px; min-height: 32px; padding: 0 10px; border-radius: 8px; }

.tl { min-width: 12px; min-height: 12px; padding: 0; margin: 0 4px 0 0; border-radius: 6px; border: none; box-shadow: inset 0 0 0 1px rgba(0, 0, 0, 0.18); background-image: none; }
headerbar button.tl { min-width: 12px; min-height: 12px; margin: 0 4px 0 0; border-radius: 6px; }
headerbar button.tl-close, headerbar button.tl-close:hover { background: #ff5f57; }
headerbar button.tl-min, headerbar button.tl-min:hover { background: #febc2e; }
headerbar button.tl-max, headerbar button.tl-max:hover { background: #28c840; }
headerbar button.tl:active { filter: brightness(0.8); }

/* cmux-style geometry (measured) */
headerbar { border-bottom: none; min-height: 40px; padding: 0 10px; }
.sidebar { border-right: none; }
.sidebar list { padding: 4px 0 8px 0; }
.sidebar row { margin: 2px 5px; border-radius: 8px; }
.sidebar row:selected { background: #3d8bf0; }
.ws { padding: 8px 10px 8px 12px; }
.ws .wstitle, row:selected .ws .wstitle { font-size: 14px; font-weight: 600; }
.ws .wsbranchline { font-family: monospace; font-size: 11px; color: #8e8e92; }
row:selected .ws .wsbranchline { color: rgba(255, 255, 255, 0.85); }
.ws .wsmeta { font-size: 11px; color: #8e8e92; }
row:selected .ws .wsmeta { color: rgba(255, 255, 255, 0.85); }
.wshint { font-size: 11px; font-weight: 400; }
row:selected .ribbon { opacity: 0; }
.ribbon { border-radius: 2px; min-width: 3px; }
.newws { margin: 4px 5px 8px 5px; padding: 7px 12px; border-radius: 8px; border: none; }
.panebar { min-height: 30px; padding: 0 6px 0 0; background: #161618; border-bottom: none; }
.panetab { margin: 0; min-height: 30px; padding: 0 8px 0 10px; border-radius: 0; font-weight: 400; font-size: 12px; background: transparent; color: #8e8e92; box-shadow: inset -1px 0 0 transparent; }
.panetab:hover { background: #1b1b1d; color: #d0d0d2; }
.panetab.active { background: #1e1e20; color: #ffffff; box-shadow: inset -1px 0 0 #101012; }
.panetab.drop-before { box-shadow: inset 3px 0 0 #3d8bf0; }
.panetab.drop-after { box-shadow: inset -3px 0 0 #3d8bf0; }
.barbtn { min-height: 24px; min-width: 24px; margin: 3px 1px; border-radius: 6px; }
headerbar button { border-radius: 6px; }
.tabclose { min-height: 16px; min-width: 16px; border-radius: 4px; }
popover.background > contents { border-radius: 10px; }
.tabmenu button { border-radius: 6px; }
.searchbar { border-radius: 10px; }
.sgroup { border-radius: 10px; }
";

thread_local! {
    static DRAG_WS: RefCell<Option<String>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dir {
    Left,
    Right,
    Up,
    Down,
}

struct Ws {
    id: String,
    holder: GBox,
    row: ListBoxRow,
    title: Label,
    meta: Label,
    path: Label,
    hint: Label,
    badge: Label,
    note_line: Label,
    state: Label,
    ribbon: GBox,
    custom_title: RefCell<Option<String>>,
    color: Cell<Option<usize>>,
    panes: RefCell<Vec<Rc<Pane>>>,
    zoomed: RefCell<Vec<Widget>>,
    fallback: String,
}

struct App {
    window: ApplicationWindow,
    stack: Stack,
    list: ListBox,
    sidebar: GBox,
    head_title: Label,
    head_sub: Label,
    count: Label,
    wss: RefCell<Vec<Rc<Ws>>>,
    next: Cell<u32>,
    quit_ok: Cell<bool>,
    last_saved: RefCell<String>,
    notes: RefCell<notes::Store>,
    /// Agent activity per tab id: (state, agent name), set by `lmux status`.
    statuses: RefCell<std::collections::HashMap<u64, (String, String)>>,
    /// Agent conversation id per tab, reported by hooks; saved with the session so it can be resumed.
    sessions: RefCell<std::collections::HashMap<u64, String>>,
    gapp: Application,
    bell_badge: Label,
}

fn replace_widget(old: &Widget, new: &Widget) {
    let Some(parent) = old.parent() else { return };
    if let Some(p) = parent.downcast_ref::<Paned>() {
        if p.start_child().as_ref() == Some(old) {
            p.set_start_child(None::<&Widget>);
            p.set_start_child(Some(new));
        } else {
            p.set_end_child(None::<&Widget>);
            p.set_end_child(Some(new));
        }
    } else if let Some(b) = parent.downcast_ref::<GBox>() {
        b.remove(old);
        b.append(new);
    }
}

fn nice_path(p: &str) -> String {
    match std::env::var("HOME") {
        Ok(h) if p == h => "~".into(),
        Ok(h) if p.starts_with(&format!("{h}/")) => format!("~{}", &p[h.len()..]),
        _ => p.into(),
    }
}

fn git_info(cwd: &str) -> Option<String> {
    let run = |args: &[&str]| {
        std::process::Command::new("git").arg("-C").arg(cwd).args(args).output().ok()
    };
    let out = run(&["rev-parse", "--abbrev-ref", "HEAD"])?;
    if !out.status.success() {
        return None;
    }
    let branch = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let dirty = run(&["status", "--porcelain", "-uno"]).map(|o| !o.stdout.is_empty()).unwrap_or(false);
    Some(if dirty { format!("{branch}*") } else { branch })
}

impl App {
    fn selected(&self) -> Option<Rc<Ws>> {
        let row = self.list.selected_row()?;
        let id = row.widget_name();
        self.wss.borrow().iter().find(|w| w.id == id.as_str()).cloned()
    }

    fn new_pane(self: &Rc<Self>, ws: &Rc<Ws>) -> Rc<Pane> {
        let (a1, w1) = (self.clone(), ws.clone());
        let (a2, w2) = (self.clone(), ws.clone());
        let (a3, w3) = (self.clone(), ws.clone());
        let (a4, w4) = (self.clone(), ws.clone());
        let (a5, a6, a7) = (self.clone(), self.clone(), self.clone());
        let cb = Rc::new(Callbacks {
            on_empty: Box::new(move |p| a1.close_pane(&w1, p)),
            on_split: Box::new(move |p, o| a2.split(&w2, p, o)),
            on_drop_edge: Box::new(move |p, e, id| a3.drop_edge(&w3, p, e, id)),
            on_close_tab: Box::new(move |p, id| a4.request_close_tab(&w4, p, id)),
            on_focus: Box::new(move |_, id| a5.on_tab_focus(id)),
            on_notify: Box::new(move |_, id, t, b| a6.add_note(Some(id), &t, &b, true)),
            on_bell: Box::new(move |_, id| a7.on_bell(id)),
        });
        let pane = pane::Pane::new(cb);
        ws.panes.borrow_mut().push(pane.clone());
        pane
    }

    fn add_workspace(self: &Rc<Self>) {
        self.add_workspace_with(None);
    }

    fn add_workspace_with(self: &Rc<Self>, layout: Option<&session::Node>) -> Rc<Ws> {
        self.add_workspace_in(layout, None)
    }

    fn add_workspace_in(self: &Rc<Self>, layout: Option<&session::Node>, cwd: Option<String>) -> Rc<Ws> {
        let n = self.next.get();
        self.next.set(n + 1);
        let id = format!("ws{n}");

        let holder = GBox::new(Orientation::Vertical, 0);
        holder.set_hexpand(true);
        holder.set_vexpand(true);

        let fallback = format!("Terminal {}", n + 1);

        let title = Label::new(Some(&fallback));
        title.add_css_class("wstitle");
        title.set_xalign(0.0);
        title.set_ellipsize(gtk4::pango::EllipsizeMode::End);

        let meta = Label::new(None);
        meta.add_css_class("wsmeta");
        meta.set_xalign(0.0);
        meta.set_hexpand(true);
        meta.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
        meta.add_css_class("wsbranchline");
        meta.set_visible(false);
        let path = Label::new(None);
        path.add_css_class("wsmeta");
        path.set_xalign(0.0);
        path.set_hexpand(true);
        path.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);

        let text = GBox::new(Orientation::Vertical, 1);
        text.set_hexpand(true);
        text.set_halign(gtk4::Align::Fill);
        text.set_valign(gtk4::Align::Center);
        let note_line = Label::new(None);
        note_line.add_css_class("wsnote");
        note_line.set_xalign(0.0);
        note_line.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        note_line.set_visible(false);
        let state = Label::new(None);
        state.add_css_class("wsstate");
        state.set_xalign(0.0);
        state.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        state.set_visible(false);
        text.append(&title);
        text.append(&state);
        text.append(&note_line);
        text.append(&meta);
        text.append(&path);

        let hint = Label::new(None);
        hint.add_css_class("wshint");
        hint.set_width_chars(3);
        hint.set_xalign(1.0);
        let close = icon_button(Icon::Close, 12, Some("Close workspace"));
        close.add_css_class("wsclose");
        close.set_halign(gtk4::Align::End);
        {
            let (app, id) = (self.clone(), id.clone());
            close.connect_clicked(move |_| app.request_close_workspace(&id));
        }
        let badge = Label::new(None);
        badge.add_css_class("wsbadge");
        badge.set_halign(gtk4::Align::End);
        badge.set_valign(gtk4::Align::Center);
        badge.set_visible(false);
        badge.set_can_target(false);
        let trailing = gtk4::Overlay::new();
        trailing.set_child(Some(&hint));
        trailing.add_overlay(&badge);
        trailing.add_overlay(&close);
        trailing.set_valign(gtk4::Align::Start);

        let card = GBox::new(Orientation::Horizontal, 6);
        card.add_css_class("ws");
        card.append(&text);
        card.append(&trailing);

        let ribbon = GBox::new(Orientation::Vertical, 0);
        ribbon.add_css_class("ribbon");
        ribbon.set_halign(gtk4::Align::Start);
        ribbon.set_valign(gtk4::Align::Fill);
        ribbon.set_margin_start(0);
        ribbon.set_margin_top(10);
        ribbon.set_margin_bottom(10);
        ribbon.set_size_request(2, -1);
        ribbon.set_can_target(false);
        let overlay = gtk4::Overlay::new();
        overlay.set_child(Some(&card));
        overlay.add_overlay(&ribbon);

        let row = ListBoxRow::new();
        row.set_child(Some(&overlay));
        row.set_widget_name(&id);

        let ws = Rc::new(Ws {
            id: id.clone(),
            holder: holder.clone(),
            row: row.clone(),
            title,
            meta,
            path,
            hint,
            badge,
            note_line,
            state,
            ribbon,
            custom_title: RefCell::new(None),
            color: Cell::new(None),
            panes: RefCell::new(Vec::new()),
            zoomed: RefCell::new(Vec::new()),
            fallback,
        });
        self.wss.borrow_mut().push(ws.clone());
        self.set_color(&ws, Some((n as usize) % PALETTE.len()));
        {
            let g = GestureClick::new();
            g.set_button(3);
            let (app, wk) = (self.clone(), Rc::downgrade(&ws));
            g.connect_pressed(move |g, _, x, y| {
                g.set_state(gtk4::EventSequenceState::Claimed);
                if let Some(ws) = wk.upgrade() {
                    app.show_ws_menu(&ws, x, y);
                }
            });
            row.add_controller(g);
        }
        if cfg!(target_os = "macos") {
            let g = GestureClick::new();
            g.set_button(1);
            let (app, wk) = (self.clone(), Rc::downgrade(&ws));
            g.connect_pressed(move |g, _, x, y| {
                if !g.current_event_state().contains(gdk::ModifierType::CONTROL_MASK) {
                    return;
                }
                g.set_state(gtk4::EventSequenceState::Claimed);
                if let Some(ws) = wk.upgrade() {
                    app.show_ws_menu(&ws, x, y);
                }
            });
            row.add_controller(g);
        }
        {
            let src = gtk4::DragSource::new();
            src.set_actions(gdk::DragAction::MOVE);
            let wid = id.clone();
            src.connect_prepare(move |_, _, _| {
                DRAG_WS.with(|d| *d.borrow_mut() = Some(wid.clone()));
                Some(gdk::ContentProvider::for_value(&"lmux-workspace".to_value()))
            });
            let rw = row.clone();
            src.connect_drag_begin(move |s, _| {
                let paintable = gtk4::WidgetPaintable::new(Some(&rw));
                s.set_icon(Some(&paintable), 20, 20);
            });
            let app = self.clone();
            src.connect_drag_end(move |_, _, _| {
                DRAG_WS.with(|d| *d.borrow_mut() = None);
                app.clear_drop_marks();
            });
            row.add_controller(src);
        }

        self.stack.add_named(&holder, Some(&id));
        self.list.append(&row);
        match layout {
            Some(node) => {
                let w = self.build_node(&ws, node);
                holder.append(&w);
            }
            None => {
                let pane = self.new_pane(&ws);
                pane.add_tab_cwd(None, cwd);
                holder.append(&pane.root);
            }
        }
        self.list.select_row(Some(&row));
        if let Some(p) = self.active_pane(&ws) {
            p.focus_active();
        }
        self.renumber();
        ws
    }

    fn new_paned(orient: Orientation) -> Paned {
        let paned = Paned::new(orient);
        paned.set_hexpand(true);
        paned.set_vexpand(true);
        paned.set_resize_start_child(true);
        paned.set_resize_end_child(true);
        paned.set_shrink_start_child(false);
        paned.set_shrink_end_child(false);
        paned.set_wide_handle(true);
        paned
    }

    fn build_node(self: &Rc<Self>, ws: &Rc<Ws>, node: &session::Node) -> Widget {
        match node {
            session::Node::Pane { tabs, active } => {
                let pane = self.new_pane(ws);
                let mut ids = Vec::new();
                for t in tabs {
                    let tab = pane.add_tab_cwd(None, t.cwd.clone());
                    if let Some(title) = &t.title {
                        *tab.custom_title.borrow_mut() = Some(title.clone());
                        tab.label.set_text(title);
                    }
                    self.restore_running(&tab, t);
                    ids.push(tab.id);
                }
                if let Some(id) = ids.get(*active) {
                    pane.select_tab(*id);
                }
                pane.root.clone().upcast()
            }
            session::Node::Split { horizontal, ratio, a, b } => {
                let orient = if *horizontal { Orientation::Horizontal } else { Orientation::Vertical };
                let paned = Self::new_paned(orient);
                paned.set_start_child(Some(&self.build_node(ws, a)));
                paned.set_end_child(Some(&self.build_node(ws, b)));
                let (p, r) = (paned.clone(), *ratio);
                let tries = Cell::new(0);
                glib::timeout_add_local(Duration::from_millis(40), move || {
                    let size = if p.orientation() == Orientation::Horizontal { p.width() } else { p.height() };
                    if size > 100 {
                        p.set_position((size as f64 * r) as i32);
                        return glib::ControlFlow::Break;
                    }
                    tries.set(tries.get() + 1);
                    if tries.get() > 60 {
                        glib::ControlFlow::Break
                    } else {
                        glib::ControlFlow::Continue
                    }
                });
                paned.upcast()
            }
        }
    }

    /// Brings back what was running in a tab at the last quit: an agent conversation (typed at the prompt, or run
    /// when `resume_agents = "run"`) or, with `restore_commands`, the plain command line (always only typed).
    fn restore_running(&self, tab: &Rc<pane::Tab>, saved: &session::TabState) {
        let cfg = config::current().window;
        if let Some(agent) = saved.agent.as_ref().filter(|_| cfg.resume_agents != "off") {
            if !agent.session_exists() {
                return;
            }
            let Some(cmd) = agent.resume_command() else { return };
            if let Some(id) = agent.session.as_ref().filter(|s| session::safe_token(s)) {
                self.sessions.borrow_mut().insert(tab.id, id.clone());
            }
            let state = if agent.state == "waiting" { "resume-waiting" } else { "resume" };
            self.statuses.borrow_mut().insert(tab.id, (state.to_string(), agent.name.clone()));
            tab.term.send_text(&cmd, cfg.resume_agents == "run");
        } else if cfg.restore_commands {
            if let Some(cmd) = saved.command.as_ref().filter(|c| !c.contains('\n')) {
                tab.term.send_text(cmd, false);
            }
        }
    }

    fn capture_tab(&self, t: &pane::Tab) -> session::TabState {
        let statuses = self.statuses.borrow();
        let status = statuses.get(&t.id);
        let argv = t.term.pid.and_then(procinfo::child_argv);
        let running = argv.is_some() || t.term.running_command().is_some();
        let sniffed = argv.as_ref().and_then(|a| {
            a.iter().take(2).find_map(|x| match x.rsplit('/').next().unwrap_or(x) {
                "claude" => Some("Claude"),
                "codex" => Some("Codex"),
                _ => None,
            })
        });
        let pending = status.filter(|(s, _)| s.starts_with("resume"));
        let live = status.filter(|(s, _)| !s.starts_with("resume")).filter(|_| running);
        let name = pending.map(|(_, a)| a.as_str()).or(live.map(|(_, a)| a.as_str()).filter(|a| !a.is_empty())).or(sniffed);
        let agent = name.filter(|n| matches!(*n, "Claude" | "Codex")).map(|n| session::AgentState {
            name: n.to_string(),
            session: self.sessions.borrow().get(&t.id).cloned(),
            state: match status.map(|(s, _)| s.as_str()) {
                Some("waiting") | Some("resume-waiting") => "waiting".into(),
                Some("working") => "working".into(),
                _ => "idle".into(),
            },
        });
        let command = if agent.is_some() { None } else { argv.as_deref().and_then(session::command_line) };
        session::TabState { title: t.custom_title.borrow().clone(), cwd: t.term.cwd(), agent, command }
    }

    fn capture_node(&self, ws: &Ws, w: &Widget) -> Option<session::Node> {
        if let Some(p) = w.downcast_ref::<Paned>() {
            let a = self.capture_node(ws, &p.start_child()?)?;
            let b = self.capture_node(ws, &p.end_child()?)?;
            let horizontal = p.orientation() == Orientation::Horizontal;
            let total = if horizontal { p.width() } else { p.height() };
            let ratio = if total > 0 { p.position() as f64 / total as f64 } else { 0.5 };
            return Some(session::Node::Split { horizontal, ratio, a: Box::new(a), b: Box::new(b) });
        }
        let pane = ws.panes.borrow().iter().find(|p| p.root.upcast_ref::<Widget>() == w).cloned()?;
        let tabs: Vec<session::TabState> = pane
            .tabs
            .borrow()
            .iter()
            .map(|t| self.capture_tab(t))
            .collect();
        if tabs.is_empty() {
            return None;
        }
        Some(session::Node::Pane { tabs, active: pane.active_index() })
    }

    fn capture_session(&self) -> Option<session::Session> {
        let wss = self.wss.borrow();
        if wss.is_empty() {
            return None;
        }
        let mut out = Vec::new();
        for ws in wss.iter() {
            let root = ws.holder.first_child()?;
            let layout = self.capture_node(ws, &root)?;
            out.push(session::WsState { name: ws.custom_title.borrow().clone(), color: ws.color.get(), layout });
        }
        Some(session::Session {
            version: 1,
            selected: self.list.selected_row().map(|r| r.index() as usize).unwrap_or(0),
            sidebar: self.sidebar.is_visible(),
            window: Some((self.window.width(), self.window.height())),
            workspaces: out,
        })
    }

    fn save_session(&self, quitting: bool) {
        if !config::current().window.restore_session {
            return;
        }
        match self.capture_session() {
            Some(s) => {
                let json = session::to_json(&s);
                if *self.last_saved.borrow() != json {
                    session::write(&json);
                    *self.last_saved.borrow_mut() = json;
                }
            }
            None if quitting => {
                let _ = std::fs::remove_file(session::path());
            }
            None => {}
        }
    }

    fn set_color(&self, ws: &Ws, c: Option<usize>) {
        for i in 0..PALETTE.len() {
            ws.ribbon.remove_css_class(&format!("c{i}"));
        }
        if let Some(i) = c {
            ws.ribbon.add_css_class(&format!("c{i}"));
        }
        ws.color.set(c);
    }

    fn show_ws_menu(self: &Rc<Self>, ws: &Rc<Ws>, x: f64, y: f64) {
        let pop = new_menu_popover(ws.row.upcast_ref(), x, y);
        let menu = GBox::new(Orientation::Vertical, 0);
        menu.add_css_class("tabmenu");
        menu.set_width_request(220);

        let rename = gtk4::Button::with_label("Rename workspace…");
        rename.add_css_class("flat");
        if let Some(l) = rename.child().and_then(|c| c.downcast::<Label>().ok()) {
            l.set_xalign(0.0);
        }
        {
            let (menu, pop, ws, app) = (menu.clone(), pop.clone(), ws.clone(), self.clone());
            rename.connect_clicked(move |_| {
                while let Some(c) = menu.first_child() {
                    menu.remove(&c);
                }
                let entry = Entry::new();
                entry.set_text(&ws.title.text());
                entry.set_width_chars(24);
                entry.set_placeholder_text(Some("Workspace name (empty resets)"));
                menu.append(&entry);
                entry.grab_focus();
                entry.select_region(0, -1);
                let (pop, ws, app) = (pop.clone(), ws.clone(), app.clone());
                entry.connect_activate(move |e| {
                    let t = e.text().trim().to_string();
                    *ws.custom_title.borrow_mut() = if t.is_empty() { None } else { Some(t) };
                    app.refresh_meta();
                    pop.popdown();
                });
            });
        }
        menu.append(&rename);

        let color_label = Label::new(Some("Color"));
        color_label.add_css_class("menulabel");
        color_label.set_xalign(0.0);
        menu.append(&color_label);
        let swatches = GBox::new(Orientation::Horizontal, 7);
        swatches.add_css_class("swatches");
        let current = ws.color.get();
        let mut options: Vec<Option<usize>> = (0..PALETTE.len()).map(Some).collect();
        options.push(None);
        for opt in options {
            let b = gtk4::Button::new();
            b.add_css_class("swatch");
            b.set_focus_on_click(false);
            match opt {
                Some(i) => {
                    b.add_css_class(&format!("c{i}"));
                    b.set_tooltip_text(Some(PALETTE[i].0));
                }
                None => {
                    b.add_css_class("cnone");
                    b.set_tooltip_text(Some("No color"));
                }
            }
            if opt == current {
                b.add_css_class("sel");
            }
            let (app, ws, pop) = (self.clone(), ws.clone(), pop.clone());
            b.connect_clicked(move |_| {
                app.set_color(&ws, opt);
                pop.popdown();
            });
            swatches.append(&b);
        }
        menu.append(&swatches);
        menu.append(&gtk4::Separator::new(Orientation::Horizontal));

        let id = ws.id.clone();
        let (a1, id1) = (self.clone(), id.clone());
        menu.append(&menu_item("Close workspace", true, &pop, move || a1.request_close_workspace(&id1)));
        let others: Vec<String> = self.wss.borrow().iter().filter(|w| w.id != id).map(|w| w.id.clone()).collect();
        let a2 = self.clone();
        menu.append(&menu_item("Close other workspaces", !others.is_empty(), &pop, move || a2.request_close_others(others.clone())));

        show_menu(&pop, ws.row.upcast_ref(), x, y, &menu);
    }

    fn renumber(&self) {
        let wss = self.wss.borrow();
        self.count.set_text(&wss.len().to_string());
        for (i, w) in wss.iter().enumerate() {
            w.hint.set_text(&if i < 9 { format!("⌥{}", i + 1) } else { String::new() });
        }
    }

    fn place_beside(&self, target: &Rc<Pane>, newp: &Rc<Pane>, orient: Orientation, before: bool) {
        let paned = Paned::new(orient);
        paned.set_hexpand(true);
        paned.set_vexpand(true);
        paned.set_resize_start_child(true);
        paned.set_resize_end_child(true);
        paned.set_shrink_start_child(false);
        paned.set_shrink_end_child(false);
        paned.set_wide_handle(true);
        replace_widget(target.root.upcast_ref(), paned.upcast_ref());
        if before {
            paned.set_start_child(Some(&newp.root));
            paned.set_end_child(Some(&target.root));
        } else {
            paned.set_start_child(Some(&target.root));
            paned.set_end_child(Some(&newp.root));
        }
        let p = paned.clone();
        let tries = Cell::new(0);
        glib::timeout_add_local(Duration::from_millis(40), move || {
            let size = if p.orientation() == Orientation::Horizontal { p.width() } else { p.height() };
            if size > 100 {
                p.set_position(size / 2);
                return glib::ControlFlow::Break;
            }
            tries.set(tries.get() + 1);
            if tries.get() > 50 {
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }

    fn split(self: &Rc<Self>, ws: &Rc<Ws>, pane: &Rc<Pane>, orient: Orientation) {
        self.unzoom(ws);
        let newp = self.new_pane(ws);
        let cwd = pane.active_tab().and_then(|t| t.term.cwd());
        newp.add_tab_cwd(None, cwd);
        self.place_beside(pane, &newp, orient, false);
        newp.focus_active();
    }

    fn drop_edge(self: &Rc<Self>, ws: &Rc<Ws>, target: &Rc<Pane>, edge: Edge, id: u64) {
        self.unzoom(ws);
        let Some((_, src)) = pane::lookup(id) else { return };
        if Rc::ptr_eq(&src, target) && src.tabs.borrow().len() <= 1 {
            return;
        }
        let (orient, before) = match edge {
            Edge::Left => (Orientation::Horizontal, true),
            Edge::Right => (Orientation::Horizontal, false),
            Edge::Top => (Orientation::Vertical, true),
            _ => (Orientation::Vertical, false),
        };
        let Some(tab) = src.detach_tab(id) else { return };
        let newp = self.new_pane(ws);
        self.place_beside(target, &newp, orient, before);
        newp.adopt(tab);
    }

    fn close_pane(self: &Rc<Self>, ws: &Rc<Ws>, pane: &Rc<Pane>) {
        self.unzoom(ws);
        {
            let mut panes = ws.panes.borrow_mut();
            match panes.iter().position(|p| Rc::ptr_eq(p, pane)) {
                Some(i) => panes.remove(i),
                None => return,
            };
        }
        pane.kill_all();

        let root = pane.root.clone();
        let parent = root.parent();
        match parent.as_ref().and_then(|p| p.downcast_ref::<Paned>()) {
            Some(paned) => {
                let start = paned.start_child();
                let end = paned.end_child();
                let sibling = if start.as_ref() == Some(root.upcast_ref()) { end } else { start };
                paned.set_start_child(None::<&Widget>);
                paned.set_end_child(None::<&Widget>);
                if let Some(sib) = sibling {
                    replace_widget(paned.upcast_ref(), &sib);
                    let target = ws.panes.borrow().iter().find(|p| {
                        let r: &Widget = p.root.upcast_ref();
                        r == &sib || r.is_ancestor(&sib)
                    }).cloned();
                    if let Some(p) = target {
                        p.focus_active();
                    }
                }
            }
            None => self.remove_workspace(&ws.id),
        }
    }

    fn target_pane(&self) -> Option<(Rc<Ws>, Rc<Pane>)> {
        let ws = self.selected()?;
        let pane = self.focused_pane().or_else(|| self.active_pane(&ws))?;
        Some((ws, pane))
    }

    fn run_action(self: &Rc<Self>, action: Action) {
        let len = self.wss.borrow().len();
        let cur = self.list.selected_row().map(|r| r.index() as usize).unwrap_or(0);
        match action {
            Action::NewWorkspace => self.add_workspace(),
            Action::NewTab => {
                if let Some((_, p)) = self.target_pane() {
                    p.add_tab();
                }
            }
            Action::CloseTab => {
                if let Some((_, p)) = self.target_pane() {
                    p.close_active_tab();
                }
            }
            Action::SplitRight | Action::SplitDown => {
                let o = if action == Action::SplitRight { Orientation::Horizontal } else { Orientation::Vertical };
                if let Some((ws, p)) = self.target_pane() {
                    self.split(&ws, &p, o);
                }
            }
            Action::ToggleSidebar => self.sidebar.set_visible(!self.sidebar.is_visible()),
            Action::NextTab | Action::PrevTab => {
                if let Some((_, p)) = self.target_pane() {
                    p.cycle(if action == Action::NextTab { 1 } else { -1 });
                }
            }
            Action::NextWorkspace if len > 0 => self.select((cur + 1) % len),
            Action::PrevWorkspace if len > 0 => self.select((cur + len - 1) % len),
            Action::GoWorkspace(n) if (n as usize) >= 1 && (n as usize) <= len => self.select(n as usize - 1),
            Action::FocusLeft => self.focus_dir(Dir::Left),
            Action::FocusRight => self.focus_dir(Dir::Right),
            Action::FocusUp => self.focus_dir(Dir::Up),
            Action::FocusDown => self.focus_dir(Dir::Down),
            Action::ResizeLeft => self.resize_dir(Dir::Left),
            Action::ResizeRight => self.resize_dir(Dir::Right),
            Action::ResizeUp => self.resize_dir(Dir::Up),
            Action::ResizeDown => self.resize_dir(Dir::Down),
            Action::ZoomPane => self.toggle_zoom(),
            Action::MoveWorkspaceUp => self.move_workspace(-1),
            Action::MoveWorkspaceDown => self.move_workspace(1),
            Action::JumpUnread => self.jump_unread(),
            Action::Settings => settings::open(&self.window),
            _ => {}
        }
    }

    fn focus_dir(&self, dir: Dir) {
        let Some((ws, cur)) = self.target_pane() else { return };
        let root: Widget = ws.holder.clone().upcast();
        let Some(cr) = cur.root.compute_bounds(&root) else { return };
        let (cx0, cy0, cx1, cy1) = (cr.x(), cr.y(), cr.x() + cr.width(), cr.y() + cr.height());
        let overlap = |a0: f32, a1: f32, b0: f32, b1: f32| a1.min(b1) - a0.max(b0);
        let mut best: Option<(f32, f32, Rc<Pane>)> = None;
        for p in ws.panes.borrow().iter() {
            if Rc::ptr_eq(p, &cur) || !p.root.is_mapped() {
                continue;
            }
            let Some(r) = p.root.compute_bounds(&root) else { continue };
            let (x0, y0, x1, y1) = (r.x(), r.y(), r.x() + r.width(), r.y() + r.height());
            let (gap, ov) = match dir {
                Dir::Left => (cx0 - x1, overlap(y0, y1, cy0, cy1)),
                Dir::Right => (x0 - cx1, overlap(y0, y1, cy0, cy1)),
                Dir::Up => (cy0 - y1, overlap(x0, x1, cx0, cx1)),
                Dir::Down => (y0 - cy1, overlap(x0, x1, cx0, cx1)),
            };
            if gap < -4.0 || ov <= 0.0 {
                continue;
            }
            let better = match &best {
                None => true,
                Some((bg, bo, _)) => gap < *bg - 0.5 || ((gap - *bg).abs() <= 0.5 && ov > *bo),
            };
            if better {
                best = Some((gap, ov, p.clone()));
            }
        }
        if let Some((_, _, p)) = best {
            p.focus_active();
        }
    }

    fn resize_dir(&self, dir: Dir) {
        let Some((_, cur)) = self.target_pane() else { return };
        let want = if matches!(dir, Dir::Left | Dir::Right) { Orientation::Horizontal } else { Orientation::Vertical };
        let mut w: Option<Widget> = cur.root.parent();
        while let Some(node) = w {
            if let Some(p) = node.downcast_ref::<Paned>() {
                if p.orientation() == want {
                    let total = if want == Orientation::Horizontal { p.width() } else { p.height() };
                    let delta = if matches!(dir, Dir::Right | Dir::Down) { 48 } else { -48 };
                    p.set_position((p.position() + delta).clamp(60, (total - 60).max(60)));
                    return;
                }
            }
            w = node.parent();
        }
    }

    fn toggle_zoom(&self) {
        let Some((ws, cur)) = self.target_pane() else { return };
        if !ws.zoomed.borrow().is_empty() {
            self.unzoom(&ws);
            return;
        }
        let holder: Widget = ws.holder.clone().upcast();
        let mut hidden = Vec::new();
        let mut child: Widget = cur.root.clone().upcast();
        while let Some(parent) = child.parent() {
            if parent == holder {
                break;
            }
            if let Some(p) = parent.downcast_ref::<Paned>() {
                let other = if p.start_child().as_ref() == Some(&child) { p.end_child() } else { p.start_child() };
                if let Some(o) = other {
                    o.set_visible(false);
                    hidden.push(o);
                }
            }
            child = parent;
        }
        if hidden.is_empty() {
            return;
        }
        cur.set_zoomed(true);
        *ws.zoomed.borrow_mut() = hidden;
    }

    fn unzoom(&self, ws: &Ws) {
        let hidden: Vec<Widget> = ws.zoomed.borrow_mut().drain(..).collect();
        for w in hidden {
            w.set_visible(true);
        }
        for p in ws.panes.borrow().iter() {
            p.set_zoomed(false);
        }
    }

    fn reorder_to(self: &Rc<Self>, id: &str, to: usize) {
        let selected = self.selected().map(|w| w.id.clone());
        let ws = {
            let mut wss = self.wss.borrow_mut();
            let Some(from) = wss.iter().position(|w| w.id == id) else { return };
            let to = to.min(wss.len() - 1);
            if from == to {
                return;
            }
            let ws = wss.remove(from);
            wss.insert(to, ws.clone());
            ws
        };
        let to = self.wss.borrow().iter().position(|w| w.id == ws.id).unwrap_or(0);
        self.list.remove(&ws.row);
        self.list.insert(&ws.row, to as i32);
        if selected.as_deref() == Some(ws.id.as_str()) {
            self.list.select_row(Some(&ws.row));
        }
        self.renumber();
    }

    fn move_workspace(self: &Rc<Self>, delta: isize) {
        let Some(ws) = self.selected() else { return };
        let len = self.wss.borrow().len() as isize;
        let from = self.wss.borrow().iter().position(|w| w.id == ws.id).unwrap_or(0) as isize;
        let to = (from + delta).clamp(0, len - 1);
        self.reorder_to(&ws.id, to as usize);
    }

    fn drop_index(&self, y: f64) -> usize {
        let wss = self.wss.borrow();
        for (i, ws) in wss.iter().enumerate() {
            if let Some(r) = ws.row.compute_bounds(&self.list) {
                if y < (r.y() + r.height() / 2.0) as f64 {
                    return i;
                }
            }
        }
        wss.len()
    }

    fn clear_drop_marks(&self) {
        for ws in self.wss.borrow().iter() {
            ws.row.remove_css_class("drop-before");
            ws.row.remove_css_class("drop-after");
        }
    }

    fn show_drop_mark(&self, y: f64) {
        self.clear_drop_marks();
        let i = self.drop_index(y);
        let wss = self.wss.borrow();
        if i < wss.len() {
            wss[i].row.add_css_class("drop-before");
        } else if let Some(last) = wss.last() {
            last.row.add_css_class("drop-after");
        }
    }

    fn ws_for_tab(&self, tab_id: u64) -> Option<Rc<Ws>> {
        self.wss
            .borrow()
            .iter()
            .find(|w| w.panes.borrow().iter().any(|p| p.tabs.borrow().iter().any(|t| t.id == tab_id)))
            .cloned()
    }

    fn tab_has_focus(&self, tab_id: u64) -> bool {
        self.window.is_active() && pane::lookup(tab_id).map(|(t, _)| t.term.area.has_focus()).unwrap_or(false)
    }

    fn add_note(self: &Rc<Self>, tab: Option<u64>, title: &str, body: &str, desktop: bool) {
        let fallback = || self.target_pane().and_then(|(_, p)| p.active_tab()).map(|t| t.id);
        let Some(tab_id) = tab.or_else(fallback) else { return };
        let Some(ws) = self.ws_for_tab(tab_id) else { return };
        let seen = self.tab_has_focus(tab_id);
        let id = self.notes.borrow_mut().add(tab_id, &ws.id, title, body, seen);
        let Some(id) = id else { return };
        if !seen && desktop {
            if config::current().notifications.sound {
                sound::play();
            }
            self.desktop_notify(id);
        }
        self.refresh_notifications();
    }

    fn desktop_notify(&self, id: u64) {
        if !config::current().notifications.desktop || self.window.is_active() {
            return;
        }
        let Some(note) = self.notes.borrow().get(id).cloned() else { return };
        let n = gio::Notification::new(&note.title);
        n.set_body(Some(&note.body));
        n.set_default_action_and_target_value("app.focus-note", Some(&id.to_variant()));
        self.gapp.send_notification(Some(&format!("lmux-{id}")), &n);
    }

    fn on_bell(self: &Rc<Self>, tab_id: u64) {
        if !config::current().notifications.bell_marks_unread {
            return;
        }
        let name = pane::lookup(tab_id).map(|(t, _)| t.display_title()).unwrap_or_default();
        self.add_note(Some(tab_id), "Terminal bell", &name, false);
    }

    fn on_tab_focus(self: &Rc<Self>, tab_id: u64) {
        if self.window.is_active() {
            self.mark_tab_read(tab_id);
        }
    }

    fn mark_tab_read(self: &Rc<Self>, tab_id: u64) {
        if self.notes.borrow_mut().mark_tab_read(tab_id) {
            self.refresh_notifications();
        }
    }

    /// Re-derives each workspace card's agent line from the per-tab statuses. A workspace shows its most urgent
    /// one: waiting on you beats working; idle shows nothing.
    fn refresh_status(self: &Rc<Self>) {
        let live: std::collections::HashSet<u64> = self
            .wss
            .borrow()
            .iter()
            .flat_map(|w| w.panes.borrow().iter().flat_map(|p| p.tabs.borrow().iter().map(|t| t.id).collect::<Vec<_>>()).collect::<Vec<_>>())
            .collect();
        self.statuses.borrow_mut().retain(|id, _| live.contains(id));
        self.sessions.borrow_mut().retain(|id, _| live.contains(id));
        let statuses = self.statuses.borrow();
        for ws in self.wss.borrow().iter() {
            let mut best: Option<(u8, String, String)> = None;
            for p in ws.panes.borrow().iter() {
                for t in p.tabs.borrow().iter() {
                    let Some((state, agent)) = statuses.get(&t.id) else { continue };
                    let rank = match state.as_str() {
                        "waiting" => 4,
                        "working" => 3,
                        "resume-waiting" => 2,
                        "resume" => 1,
                        _ => continue,
                    };
                    if best.as_ref().map_or(true, |b| rank > b.0) {
                        best = Some((rank, state.clone(), agent.clone()));
                    }
                }
            }
            ws.state.remove_css_class("working");
            ws.state.remove_css_class("waiting");
            ws.state.remove_css_class("resume");
            ws.state.remove_css_class("resume-waiting");
            match best {
                Some((_, state, agent)) => {
                    let who = if agent.is_empty() { "Agent" } else { agent.as_str() };
                    let line = match state.as_str() {
                        "waiting" => format!("● {who} needs you"),
                        "resume-waiting" => format!("↺ {who} was waiting on you"),
                        "resume" => format!("↺ {who} ready to resume"),
                        _ => format!("● {who} working"),
                    };
                    ws.state.set_text(&line);
                    ws.state.add_css_class(&state);
                    ws.state.set_visible(true);
                }
                None => ws.state.set_visible(false),
            }
        }
    }

    fn resolve(&self, tab: Option<u64>) -> Result<(Rc<Ws>, Rc<Pane>, Rc<pane::Tab>), String> {
        match tab {
            Some(id) => {
                let (t, p) = pane::lookup(id).ok_or_else(|| format!("no tab {id} (see `lmux list`)"))?;
                let ws = self.ws_for_tab(id).ok_or_else(|| format!("tab {id} is not in a workspace"))?;
                Ok((ws, p, t))
            }
            None => {
                let (ws, p) = self.target_pane().ok_or("no active terminal")?;
                let t = p.active_tab().ok_or("no active terminal")?;
                Ok((ws, p, t))
            }
        }
    }

    fn list_json(&self) -> serde_json::Value {
        let selected = self.selected().map(|w| w.id.clone());
        let statuses = self.statuses.borrow();
        let mut out = Vec::new();
        for ws in self.wss.borrow().iter() {
            let mut tabs = Vec::new();
            for p in ws.panes.borrow().iter() {
                let active = p.active_tab().map(|t| t.id);
                for t in p.tabs.borrow().iter() {
                    tabs.push(serde_json::json!({
                        "id": t.id,
                        "title": t.display_title(),
                        "cwd": t.term.cwd().unwrap_or_default(),
                        "active": active == Some(t.id),
                        "status": statuses.get(&t.id).map(|s| s.0.clone()).unwrap_or_default(),
                    }));
                }
            }
            out.push(serde_json::json!({
                "id": ws.id,
                "name": ws.title.text().to_string(),
                "selected": selected.as_deref() == Some(ws.id.as_str()),
                "tabs": tabs,
            }));
        }
        serde_json::Value::Array(out)
    }

    /// Runs one request from the socket on the UI thread.
    fn handle_request(self: &Rc<Self>, req: ipc::Request) -> Result<serde_json::Value, String> {
        use ipc::Request::*;
        let tab_json = |t: &pane::Tab| serde_json::json!({ "tab": t.id });
        match req {
            Ping => Ok(serde_json::Value::Null),
            Notify { tab, title, body } => {
                self.add_note(tab, &title, &body, true);
                Ok(serde_json::Value::Null)
            }
            Status { tab, state, agent, session } => {
                let (_, _, t) = self.resolve(tab)?;
                if let Some(id) = session.filter(|s| session::safe_token(s)) {
                    self.sessions.borrow_mut().insert(t.id, id);
                }
                if state == "clear" {
                    self.statuses.borrow_mut().remove(&t.id);
                } else if !state.starts_with("resume") {
                    self.statuses.borrow_mut().insert(t.id, (state, agent));
                }
                self.refresh_status();
                Ok(serde_json::Value::Null)
            }
            List => Ok(self.list_json()),
            NewWorkspace { name, cwd } => {
                let ws = self.add_workspace_in(None, cwd.filter(|c| !c.is_empty()));
                if let Some(n) = name.filter(|n| !n.is_empty()) {
                    *ws.custom_title.borrow_mut() = Some(n);
                }
                self.refresh_meta();
                let t = self.active_pane(&ws).and_then(|p| p.active_tab()).ok_or("workspace has no terminal")?;
                Ok(tab_json(&t))
            }
            NewTab { tab } => {
                let (_, p, _) = self.resolve(tab)?;
                Ok(tab_json(&p.add_tab()))
            }
            Split { tab, dir } => {
                let orient = match dir.as_str() {
                    "right" => Orientation::Horizontal,
                    "down" => Orientation::Vertical,
                    _ => return Err("direction must be right or down".into()),
                };
                let (ws, p, _) = self.resolve(tab)?;
                self.split(&ws, &p, orient);
                let t = ws.panes.borrow().last().and_then(|p| p.active_tab()).ok_or("split failed")?;
                Ok(tab_json(&t))
            }
            Send { tab, text, enter } => {
                let (_, _, t) = self.resolve(tab)?;
                t.term.send_text(&text, enter);
                Ok(serde_json::Value::Null)
            }
            Focus { tab } => {
                self.resolve(Some(tab))?;
                self.jump_to_tab(tab);
                self.window.present();
                Ok(serde_json::Value::Null)
            }
            Close { tab } => {
                let (_, p, _) = self.resolve(Some(tab))?;
                p.remove_tab(tab);
                self.refresh_notifications();
                self.refresh_status();
                Ok(serde_json::Value::Null)
            }
        }
    }

    fn refresh_notifications(self: &Rc<Self>) {
        let live: std::collections::HashSet<u64> = self
            .wss
            .borrow()
            .iter()
            .flat_map(|w| w.panes.borrow().iter().flat_map(|p| p.tabs.borrow().iter().map(|t| t.id).collect::<Vec<_>>()).collect::<Vec<_>>())
            .collect();
        self.notes.borrow_mut().retain_tabs(&live);
        let ring = config::current().notifications.ring;
        let store = self.notes.borrow();
        for ws in self.wss.borrow().iter() {
            let n = store.unread_ws(&ws.id);
            ws.badge.set_text(&n.to_string());
            ws.badge.set_visible(n > 0);
            ws.hint.set_opacity(if n > 0 { 0.0 } else { 1.0 });
            match store.latest_unread_ws(&ws.id) {
                Some(note) => {
                    let line = if note.body.is_empty() { note.title.clone() } else { format!("{}: {}", note.title, note.body) };
                    ws.note_line.set_text(&line);
                    ws.note_line.set_visible(true);
                }
                None => ws.note_line.set_visible(false),
            }
            for p in ws.panes.borrow().iter() {
                let mut any = false;
                for t in p.tabs.borrow().iter() {
                    let unread = store.unread_tab(t.id) > 0;
                    t.set_unread(unread);
                    any |= unread;
                }
                p.set_attention(any && ring);
            }
        }
        let total = store.total_unread();
        self.bell_badge.set_text(&total.to_string());
        self.bell_badge.set_visible(total > 0);
    }

    fn jump_to_tab(self: &Rc<Self>, tab_id: u64) {
        let Some((tab, pane)) = pane::lookup(tab_id) else { return };
        let Some(ws) = self.ws_for_tab(tab_id) else { return };
        let idx = self.wss.borrow().iter().position(|w| w.id == ws.id).unwrap_or(0);
        self.select(idx);
        pane.select_tab(tab.id);
        self.mark_tab_read(tab_id);
    }

    fn jump_unread(self: &Rc<Self>) {
        let tab = self.notes.borrow().latest_unread().map(|n| n.tab);
        if let Some(t) = tab {
            self.jump_to_tab(t);
        }
    }

    fn jump_to_note(self: &Rc<Self>, id: u64) {
        let tab = self.notes.borrow().get(id).map(|n| n.tab);
        if let Some(t) = tab {
            self.window.present();
            self.jump_to_tab(t);
        }
    }

    fn show_notes(self: &Rc<Self>, anchor: &Widget) {
        let pop = new_menu_popover(anchor, anchor.width() as f64 / 2.0, anchor.height() as f64);
        let menu = GBox::new(Orientation::Vertical, 0);
        menu.add_css_class("tabmenu");
        menu.add_css_class("notifs");
        menu.set_width_request(340);

        let head = GBox::new(Orientation::Horizontal, 8);
        head.add_css_class("notifhead");
        let title = Label::new(Some("Notifications"));
        title.add_css_class("notiftitle");
        title.set_xalign(0.0);
        title.set_hexpand(true);
        let all = gtk4::Button::with_label("Mark all as read");
        all.add_css_class("flat");
        {
            let (app, pop) = (self.clone(), pop.clone());
            all.connect_clicked(move |_| {
                app.notes.borrow_mut().mark_all_read();
                app.refresh_notifications();
                pop.popdown();
            });
        }
        head.append(&title);
        head.append(&all);
        menu.append(&head);

        let items: Vec<notes::Note> = self.notes.borrow().all().take(12).cloned().collect();
        if items.is_empty() {
            let empty = Label::new(Some("Nothing needs your attention."));
            empty.add_css_class("notifempty");
            empty.set_xalign(0.0);
            menu.append(&empty);
        }
        for note in items {
            let b = gtk4::Button::new();
            b.add_css_class("flat");
            b.add_css_class("notifitem");
            let v = GBox::new(Orientation::Vertical, 2);
            let t = Label::new(Some(&note.title));
            t.add_css_class(if note.read { "nt" } else { "nt-unread" });
            t.set_xalign(0.0);
            v.append(&t);
            if !note.body.is_empty() {
                let body = Label::new(Some(&note.body));
                body.add_css_class("nb");
                body.set_xalign(0.0);
                body.set_wrap(true);
                v.append(&body);
            }
            let ws_name = self.wss.borrow().iter().find(|w| w.id == note.ws).map(|w| w.title.text().to_string()).unwrap_or_default();
            let meta = Label::new(Some(&format!("{} \u{b7} {}", ws_name, notes::ago(note.at.elapsed()))));
            meta.add_css_class("nm");
            meta.set_xalign(0.0);
            v.append(&meta);
            b.set_child(Some(&v));
            let (app, pop, tab) = (self.clone(), pop.clone(), note.tab);
            b.connect_clicked(move |_| {
                pop.popdown();
                app.jump_to_tab(tab);
            });
            menu.append(&b);
        }
        show_menu(&pop, anchor, anchor.width() as f64 / 2.0, anchor.height() as f64, &menu);
    }

    fn confirm(&self, title: &str, detail: &str, action: &str, then: impl FnOnce() + 'static) {
        let dialog = gtk4::AlertDialog::builder()
            .modal(true)
            .message(title)
            .detail(detail)
            .buttons(["Cancel", action])
            .cancel_button(0)
            .default_button(0)
            .build();
        dialog.choose(Some(&self.window), None::<&gio::Cancellable>, move |res| {
            if matches!(res, Ok(1)) {
                then();
            }
        });
    }

    fn running_in(ws: &Ws) -> Vec<String> {
        ws.panes
            .borrow()
            .iter()
            .flat_map(|p| p.tabs.borrow().iter().filter_map(|t| t.term.running_command()).collect::<Vec<_>>())
            .collect()
    }

    fn describe(cmds: &[String]) -> String {
        let mut names: Vec<String> = Vec::new();
        for c in cmds {
            if !names.contains(c) {
                names.push(c.clone());
            }
        }
        match names.len() {
            0 => String::new(),
            1 => format!("\u{201c}{}\u{201d} is", names[0]),
            2 => format!("\u{201c}{}\u{201d} and \u{201c}{}\u{201d} are", names[0], names[1]),
            n => format!("\u{201c}{}\u{201d} and {} other programs are", names[0], n - 1),
        }
    }

    fn request_close_workspace(self: &Rc<Self>, id: &str) {
        let Some(ws) = self.wss.borrow().iter().find(|w| w.id == id).cloned() else { return };
        let running = Self::running_in(&ws);
        let last = self.wss.borrow().len() == 1;
        let (app, wid) = (self.clone(), id.to_string());
        let then = move || app.remove_workspace(&wid);
        if last {
            let detail = if running.is_empty() {
                "This is the last workspace, so closing it quits lmux.".to_string()
            } else {
                format!("{} still running. Quitting will end it.", Self::describe(&running))
            };
            self.confirm("Quit lmux?", &detail, "Quit", then);
        } else if !running.is_empty() {
            let detail = format!("{} still running in this workspace. Closing it will end it.", Self::describe(&running));
            self.confirm("Close workspace?", &detail, "Close", then);
        } else {
            then();
        }
    }

    fn request_close_others(self: &Rc<Self>, ids: Vec<String>) {
        let running: Vec<String> = self
            .wss
            .borrow()
            .iter()
            .filter(|w| ids.contains(&w.id))
            .flat_map(|w| Self::running_in(w))
            .collect();
        let app = self.clone();
        let then = move || {
            for id in &ids {
                app.remove_workspace(id);
            }
        };
        if running.is_empty() {
            then();
        } else {
            let detail = format!("{} still running in the other workspaces. Closing them will end it.", Self::describe(&running));
            self.confirm("Close other workspaces?", &detail, "Close all", then);
        }
    }

    fn request_close_tab(self: &Rc<Self>, ws: &Rc<Ws>, pane: &Rc<Pane>, tab_id: u64) {
        if pane.tabs.borrow().len() <= 1 && ws.panes.borrow().len() <= 1 {
            self.request_close_workspace(&ws.id);
            return;
        }
        let running = pane.tabs.borrow().iter().find(|t| t.id == tab_id).and_then(|t| t.term.running_command());
        match running {
            Some(cmd) => {
                let pane = pane.clone();
                let detail = format!("\u{201c}{cmd}\u{201d} is still running in this tab. Closing it will end it.");
                self.confirm("Close tab?", &detail, "Close", move || pane.remove_tab(tab_id));
            }
            None => pane.remove_tab(tab_id),
        }
    }

    fn remove_workspace(self: &Rc<Self>, id: &str) {
        let idx = match self.wss.borrow().iter().position(|w| w.id == id) {
            Some(i) => i,
            None => return,
        };
        let ws = self.wss.borrow_mut().remove(idx);
        for p in ws.panes.borrow().iter() {
            p.kill_all();
        }
        self.notes.borrow_mut().drop_ws(&ws.id);
        let was_selected = self.list.selected_row().map(|r| r.widget_name() == id).unwrap_or(false);
        self.list.remove(&ws.row);
        self.stack.remove(&ws.holder);
        let len = self.wss.borrow().len();
        self.renumber();
        if len == 0 {
            self.quit_ok.set(true);
            self.window.close();
        } else if was_selected {
            self.select(idx.saturating_sub(1).min(len - 1));
        }
    }

    fn select(&self, idx: usize) {
        if let Some(row) = self.list.row_at_index(idx as i32) {
            self.list.select_row(Some(&row));
        }
    }

    fn focus_current(&self) {
        if let Some(ws) = self.selected() {
            if let Some(p) = self.active_pane(&ws) {
                p.focus_active();
            }
        }
    }

    fn focused_pane(&self) -> Option<Rc<Pane>> {
        let ws = self.selected()?;
        let mut w = gtk4::prelude::GtkWindowExt::focus(&self.window);
        while let Some(cur) = w {
            if cur.has_css_class("pane") {
                return ws.panes.borrow().iter().find(|p| p.root.upcast_ref::<Widget>() == &cur).cloned();
            }
            w = cur.parent();
        }
        None
    }

    fn active_pane(&self, ws: &Ws) -> Option<Rc<Pane>> {
        let panes = ws.panes.borrow();
        panes.iter().find(|p| p.has_focus()).or(panes.first()).cloned()
    }

    fn refresh_meta(self: &Rc<Self>) {
        let selected = self.selected().map(|w| w.id.clone());
        for ws in self.wss.borrow().clone() {
            let Some(pane) = self.active_pane(&ws) else { continue };
            let Some(tab) = pane.active_tab() else { continue };
            let title = tab.custom_title.borrow().clone().unwrap_or_else(|| tab.term.title());
            let shown = ws.custom_title.borrow().clone().unwrap_or_else(|| if title.is_empty() { ws.fallback.clone() } else { title.clone() });
            ws.title.set_text(&shown);
            let Some(pid) = tab.term.pid else { continue };
            let is_sel = selected.as_deref() == Some(ws.id.as_str());
            let app = self.clone();
            glib::spawn_future_local(async move {
                let info = gio::spawn_blocking(move || {
                    let cwd = crate::procinfo::cwd(pid)?;
                    let branch = git_info(&cwd);
                    Some((cwd, branch))
                })
                .await
                .ok()
                .flatten();
                if let Some((cwd, branch)) = info {
                    let path = nice_path(&cwd);
                    ws.meta.set_text(branch.as_deref().unwrap_or(""));
                    ws.meta.set_visible(branch.is_some());
                    ws.path.set_text(&path);
                    if is_sel {
                        app.head_title.set_text(&ws.title.text());
                        app.head_sub.set_text(&path);
                    }
                }
            });
        }
    }
}

fn build_ui(app: &Application) {
    gtk4::Window::set_default_icon_name("dev.lmux.app");
    if let Some(settings) = gtk4::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(true);
    }
    config::init();
    let provider = gtk4::CssProvider::new();
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(&display, &provider, gtk4::STYLE_PROVIDER_PRIORITY_USER);
    }
    {
        let apply = move |cfg: &config::Config| {
            let th = config::resolve_theme(cfg);
            let css = config::apply_ui_font(&config::remap_css(CSS, th.bg, th.fg), &cfg.ui.font_family, cfg.ui.font_scale);
            provider.load_from_data(&css);
            terminal::apply_config(cfg);
            keymap::rebuild(&cfg.keys);
        };
        apply(&config::current());
        config::subscribe(apply);
    }

    let restore = config::current().window.restore_session && std::env::var_os("LMUX_NO_RESTORE").is_none();
    let saved = if restore { session::load() } else { None };
    let (win_w, win_h) = std::env::var("LMUX_WINDOW_SIZE")
        .ok()
        .and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some((w.parse().ok()?, h.parse().ok()?))
        })
        .or_else(|| saved.as_ref().and_then(|s| s.window).filter(|(w, h)| *w >= 600 && *h >= 400 && *w <= 8000 && *h <= 6000))
        .unwrap_or((1300, 800));
    let window = ApplicationWindow::builder().application(app).title("lmux").default_width(win_w).default_height(win_h).build();

    let header = HeaderBar::new();
    header.set_show_title_buttons(false);
    let toggle = icon_button(Icon::Sidebar, 18, Some("Toggle sidebar (Ctrl+Shift+B)"));
    let bell = icon_button(Icon::Bell, 18, Some("Notifications"));
    let plus = icon_button(Icon::Plus, 18, Some("New workspace (Ctrl+Shift+N)"));
    if cfg!(target_os = "macos") {
        for (cls, tip) in [("tl-close", "Close"), ("tl-min", "Minimize"), ("tl-max", "Maximize")] {
            let b = gtk4::Button::new();
            b.add_css_class("tl");
            b.add_css_class(cls);
            b.set_tooltip_text(Some(tip));
            b.set_valign(gtk4::Align::Center);
            b.set_focusable(false);
            header.pack_start(&b);
            match cls {
                "tl-close" => {
                    let w = window.clone();
                    b.connect_clicked(move |_| w.close());
                }
                "tl-min" => {
                    let w = window.clone();
                    b.connect_clicked(move |_| w.minimize());
                }
                _ => {
                    let w = window.clone();
                    b.connect_clicked(move |_| if w.is_maximized() { w.unmaximize() } else { w.maximize() });
                }
            }
        }
    }
    header.pack_start(&toggle);
    let bell_badge = Label::new(None);
    bell_badge.add_css_class("bellbadge");
    bell_badge.set_halign(gtk4::Align::End);
    bell_badge.set_valign(gtk4::Align::Start);
    bell_badge.set_visible(false);
    bell_badge.set_can_target(false);
    let bell_wrap = gtk4::Overlay::new();
    bell_wrap.set_child(Some(&bell));
    bell_wrap.add_overlay(&bell_badge);
    header.pack_start(&bell_wrap);
    header.pack_start(&plus);
    let head_title = Label::new(Some("lmux"));
    head_title.add_css_class("headtitle");
    let head_sub = Label::new(None);
    head_sub.add_css_class("headsub");
    let tbox = GBox::new(Orientation::Horizontal, 8);
    let folder = icon_widget(Icon::Folder, 16);
    folder.add_css_class("headicon");
    tbox.append(&folder);
    tbox.append(&head_title);
    tbox.append(&head_sub);
    header.set_title_widget(Some(&tbox));
    let win_close = icon_button(Icon::Close, 16, Some("Close"));
    win_close.add_css_class("winclose");
    let win_max = icon_button(Icon::Maximize, 16, Some("Maximize"));
    let win_min = icon_button(Icon::Minimize, 16, Some("Minimize"));
    let settings_btn = icon_button(Icon::Settings, 18, Some("Settings (Ctrl+,)"));
    if !cfg!(target_os = "macos") {
        header.pack_end(&win_close);
        header.pack_end(&win_max);
        header.pack_end(&win_min);
    }
    header.pack_end(&settings_btn);
    {
        let w = window.clone();
        settings_btn.connect_clicked(move |_| settings::open(&w));
    }
    {
        let w = window.clone();
        win_close.connect_clicked(move |_| w.close());
        let w = window.clone();
        win_min.connect_clicked(move |_| w.minimize());
        let w = window.clone();
        win_max.connect_clicked(move |_| {
            if w.is_maximized() {
                w.unmaximize();
            } else {
                w.maximize();
            }
        });
    }
    window.set_titlebar(Some(&header));

    let root = GBox::new(Orientation::Horizontal, 0);
    let sidebar = GBox::new(Orientation::Vertical, 0);
    sidebar.add_css_class("sidebar");
    sidebar.set_hexpand(false);
    sidebar.set_halign(gtk4::Align::Start);
    sidebar.set_width_request(236);
    let list = ListBox::new();
    list.set_selection_mode(gtk4::SelectionMode::Single);
    let scroller = ScrolledWindow::new();
    scroller.set_vexpand(true);
    scroller.set_hscrollbar_policy(gtk4::PolicyType::Never);
    scroller.set_child(Some(&list));

    let side_head = GBox::new(Orientation::Horizontal, 8);
    side_head.add_css_class("sidehead");
    let side_title = Label::new(Some("Workspaces"));
    side_title.add_css_class("sidetitle");
    side_title.set_xalign(0.0);
    side_title.set_hexpand(true);
    let count = Label::new(Some("0"));
    count.add_css_class("sidecount");
    side_head.append(&side_title);
    side_head.append(&count);

    let new_ws = gtk4::Button::new();
    new_ws.add_css_class("newws");
    new_ws.set_focus_on_click(false);
    new_ws.set_tooltip_text(Some("New workspace (Ctrl+Shift+N)"));
    let new_inner = GBox::new(Orientation::Horizontal, 8);
    new_inner.append(&icon_widget(Icon::Plus, 14));
    let new_label = Label::new(Some("New workspace"));
    new_label.set_xalign(0.0);
    new_inner.append(&new_label);
    new_ws.set_child(Some(&new_inner));

    let update_btn = gtk4::Button::with_label("Update available");
    update_btn.add_css_class("updatebtn");
    update_btn.set_focus_on_click(false);
    update_btn.set_visible(false);

    sidebar.append(&side_head);
    sidebar.append(&scroller);
    sidebar.append(&update_btn);
    sidebar.append(&new_ws);

    let stack = Stack::new();
    stack.set_hexpand(true);
    stack.set_vexpand(true);
    root.append(&sidebar);
    root.append(&stack);
    window.set_child(Some(&root));

    let state = Rc::new(App {
        window: window.clone(),
        stack: stack.clone(),
        list: list.clone(),
        sidebar: sidebar.clone(),
        head_title,
        head_sub,
        count,
        wss: RefCell::new(Vec::new()),
        next: Cell::new(0),
        quit_ok: Cell::new(false),
        last_saved: RefCell::new(String::new()),
        notes: RefCell::new(notes::Store::default()),
        statuses: RefCell::new(std::collections::HashMap::new()),
        sessions: RefCell::new(std::collections::HashMap::new()),
        gapp: app.clone(),
        bell_badge: bell_badge.clone(),
    });

    {
        let dt = gtk4::DropTarget::new(String::static_type(), gdk::DragAction::MOVE);
        let st = state.clone();
        dt.connect_motion(move |_, _, y| {
            st.show_drop_mark(y);
            gdk::DragAction::MOVE
        });
        let st = state.clone();
        dt.connect_leave(move |_| st.clear_drop_marks());
        let st = state.clone();
        dt.connect_drop(move |_, _, _, y| {
            st.clear_drop_marks();
            let Some(id) = DRAG_WS.with(|d| d.borrow().clone()) else { return false };
            let Some(from) = st.wss.borrow().iter().position(|w| w.id == id) else { return false };
            let mut to = st.drop_index(y);
            if to > from {
                to -= 1;
            }
            st.reorder_to(&id, to);
            true
        });
        list.add_controller(dt);
    }
    {
        let st = state.clone();
        list.connect_row_selected(move |_, row| {
            if let Some(row) = row {
                st.stack.set_visible_child_name(&row.widget_name());
                st.focus_current();
                st.refresh_meta();
            }
        });
    }
    {
        let st = state.clone();
        plus.connect_clicked(move |_| st.add_workspace());
        let st = state.clone();
        new_ws.connect_clicked(move |_| st.add_workspace());
    }
    {
        let st = state.clone();
        toggle.connect_clicked(move |_| st.sidebar.set_visible(!st.sidebar.is_visible()));
    }

    {
        let st = state.clone();
        glib::timeout_add_local(Duration::from_millis(1500), move || {
            st.refresh_meta();
            st.refresh_notifications();
            glib::ControlFlow::Continue
        });
    }

    {
        let st = state.clone();
        let keys = EventControllerKey::new();
        keys.set_propagation_phase(PropagationPhase::Capture);
        keys.connect_key_pressed(move |_, key, _, mods| match keymap::lookup(key, mods) {
            Some(action) => {
                st.run_action(action);
                Propagation::Stop
            }
            None => Propagation::Proceed,
        });
        window.add_controller(keys);
    }

    {
        let st = state.clone();
        window.connect_close_request(move |_| {
            if st.quit_ok.get() {
                st.save_session(true);
                let _ = std::fs::remove_file(ipc::socket_path());
                return Propagation::Proceed;
            }
            let running: Vec<String> = st.wss.borrow().iter().flat_map(|w| App::running_in(w)).collect();
            if running.is_empty() || !config::current().window.confirm_close {
                st.save_session(true);
                let _ = std::fs::remove_file(ipc::socket_path());
                return Propagation::Proceed;
            }
            let (st2, detail) = (st.clone(), format!("{} still running. Quitting will end it.", App::describe(&running)));
            st.confirm("Quit lmux?", &detail, "Quit", move || {
                st2.quit_ok.set(true);
                st2.window.close();
            });
            Propagation::Stop
        });
    }

    {
        let st = state.clone();
        bell.connect_clicked(move |b| st.show_notes(b.upcast_ref()));
    }
    {
        let st = state.clone();
        window.connect_is_active_notify(move |w| {
            if w.is_active() {
                if let Some(id) = st.target_pane().and_then(|(_, p)| p.active_tab()).map(|t| t.id) {
                    st.mark_tab_read(id);
                }
            }
        });
    }
    {
        let act = gio::SimpleAction::new("focus-note", Some(gtk4::glib::VariantTy::UINT64));
        let st = state.clone();
        act.connect_activate(move |_, p| {
            if let Some(id) = p.and_then(|v| v.get::<u64>()) {
                st.jump_to_note(id);
            }
        });
        app.add_action(&act);
    }
    {
        let (tx, rx) = async_channel::unbounded::<(ipc::Request, std::sync::mpsc::Sender<Result<serde_json::Value, String>>)>();
        let path = ipc::socket_path();
        match ipc::bind(&path) {
            Ok(listener) => {
                let mut env = vec![("LMUX_SOCKET".to_string(), path.to_string_lossy().into_owned())];
                let exe_dir = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.to_string_lossy().into_owned()));
                let mut child_path = std::env::var("PATH").unwrap_or_default();
                if let Some(p) = exe_dir.and_then(|d| ipc::child_path(&d, &child_path)) {
                    child_path = p;
                }
                // A `claude` wrapper first on PATH makes Claude Code report back to its pane with no setup.
                if config::current().notifications.agent_hooks {
                    if let Some(dir) = path.parent().and_then(|d| setup::install_shim(&d.join("shim"))) {
                        child_path = format!("{}:{child_path}", dir.display());
                    }
                }
                if child_path != std::env::var("PATH").unwrap_or_default() {
                    env.push(("PATH".to_string(), child_path));
                }
                terminal::set_child_env(env);
                ipc::serve_reply(listener, move |r| {
                    let (rtx, rrx) = std::sync::mpsc::channel();
                    tx.send_blocking((r, rtx)).map_err(|_| "lmux is shutting down".to_string())?;
                    rrx.recv_timeout(Duration::from_secs(5)).map_err(|_| "lmux did not answer in time".to_string())?
                });
                let st = state.clone();
                glib::spawn_future_local(async move {
                    while let Ok((req, reply)) = rx.recv().await {
                        let _ = reply.send(st.handle_request(req));
                    }
                });
            }
            Err(e) => eprintln!("lmux: notification socket unavailable: {e}"),
        }
    }

    if config::current().window.check_updates {
        let (tx, rx) = async_channel::bounded::<update::Release>(1);
        std::thread::spawn(move || {
            if let Some(r) = update::check() {
                let _ = tx.send_blocking(r);
            }
        });
        glib::spawn_future_local(async move {
            if let Ok(r) = rx.recv().await {
                update_btn.set_label(&format!("Update available: {}", r.tag));
                update_btn.set_tooltip_text(Some(&format!("Open the {} release page (current: {})", r.tag, update::CURRENT)));
                let url = r.url.clone();
                update_btn.connect_clicked(move |_| {
                    update::open(&url);
                });
                update_btn.set_visible(true);
            }
        });
    }

    match saved {
        Some(sess) => {
            for w in &sess.workspaces {
                let ws = state.add_workspace_with(Some(&w.layout));
                *ws.custom_title.borrow_mut() = w.name.clone();
                state.set_color(&ws, w.color.filter(|c| *c < PALETTE.len()));
            }
            state.select(sess.selected);
            if !sess.sidebar {
                state.sidebar.set_visible(false);
            }
            state.refresh_meta();
        }
        None => state.add_workspace(),
    }
    {
        let st = state.clone();
        glib::timeout_add_local(Duration::from_secs(3), move || {
            st.save_session(false);
            glib::ControlFlow::Continue
        });
    }
    window.present();
}

fn main() -> glib::ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if let Some(code) = ipc::try_run_cli(&args) {
        return glib::ExitCode::from(code);
    }
    // LMUX_APP_ID lets a second copy (e.g. a dev build) run beside an installed one instead of handing off to it.
    let id = std::env::var("LMUX_APP_ID").ok().filter(|v| gtk4::gio::Application::id_is_valid(v));
    let app = Application::builder().application_id(id.as_deref().unwrap_or("dev.lmux.app")).build();
    app.connect_activate(build_ui);
    app.run()
}
