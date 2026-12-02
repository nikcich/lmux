use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::time::Duration;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    gdk, Box as GBox, Button, DragSource, DrawingArea, DropTarget, GestureClick,
    Entry, EventControllerKey, EventControllerScroll, EventControllerScrollFlags, Popover, Label, Orientation, Overlay, PolicyType,
    ScrolledWindow, Stack, Widget,
};

use crate::icons::{icon_button, icon_widget, Icon};
use crate::terminal::{new_terminal, TermHandle};

thread_local! {
    static REG: RefCell<HashMap<u64, (Weak<Tab>, Weak<Pane>)>> = RefCell::new(HashMap::new());
    static NEXT_ID: Cell<u64> = const { Cell::new(1) };
    static DRAG: Cell<Option<u64>> = const { Cell::new(None) };
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
    Center,
}

pub struct Tab {
    pub id: u64,
    pub widget: GBox,
    pub label: Label,
    pub term: TermHandle,
    pub custom_title: RefCell<Option<String>>,
    dot: GBox,
    focus_handler: RefCell<Option<glib::SignalHandlerId>>,
}

impl Tab {
    pub fn set_unread(&self, on: bool) {
        self.dot.set_visible(on);
    }

    pub fn display_title(&self) -> String {
        if let Some(t) = self.custom_title.borrow().as_ref() {
            return t.clone();
        }
        let t = self.term.title();
        if t.is_empty() { "Terminal".into() } else { t }
    }
}

pub fn choose_placement(
    px: i32,
    py: i32,
    mw: i32,
    mh: i32,
    ww: i32,
    wh: i32,
) -> (gtk4::PositionType, gtk4::Align) {
    use gtk4::{Align, PositionType};
    let fits_right = px + mw <= ww;
    let fits_left = px - mw >= 0;
    let fits_below = py + mh <= wh;
    let fits_above = py - mh >= 0;
    if fits_right && fits_below {
        (PositionType::Bottom, Align::Start)
    } else if fits_left && fits_below {
        (PositionType::Bottom, Align::End)
    } else if fits_right && fits_above {
        (PositionType::Top, Align::Start)
    } else if fits_left && fits_above {
        (PositionType::Top, Align::End)
    } else {
        (PositionType::Bottom, Align::Start)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gtk4::{Align, PositionType};

    #[test]
    fn prefers_top_left_corner() {
        assert_eq!(choose_placement(100, 100, 200, 220, 1000, 800), (PositionType::Bottom, Align::Start));
    }

    #[test]
    fn falls_back_to_top_right_then_bottom_left_then_bottom_right() {
        assert_eq!(choose_placement(900, 100, 200, 220, 1000, 800), (PositionType::Bottom, Align::End));
        assert_eq!(choose_placement(100, 700, 200, 220, 1000, 800), (PositionType::Top, Align::Start));
        assert_eq!(choose_placement(900, 700, 200, 220, 1000, 800), (PositionType::Top, Align::End));
    }
}

pub fn menu_item(label: &str, enabled: bool, pop: &Popover, f: impl Fn() + 'static) -> Button {
    let b = Button::with_label(label);
    b.add_css_class("flat");
    if let Some(l) = b.child().and_then(|c| c.downcast::<Label>().ok()) {
        l.set_xalign(0.0);
    }
    b.set_sensitive(enabled);
    let pop = pop.clone();
    b.connect_clicked(move |_| {
        pop.popdown();
        f();
    });
    b
}

pub fn new_menu_popover(anchor: &Widget, x: f64, y: f64) -> Popover {
    let pop = Popover::new();
    pop.set_parent(anchor);
    pop.set_has_arrow(false);
    pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    pop.connect_closed(|p| {
        let p = p.clone();
        glib::idle_add_local_once(move || p.unparent());
    });
    pop
}

pub fn show_menu(pop: &Popover, anchor: &Widget, x: f64, y: f64, menu: &GBox) {
    let (_, nat_w, _, _) = menu.measure(Orientation::Horizontal, -1);
    let (_, nat_h, _, _) = menu.measure(Orientation::Vertical, nat_w);
    let (mw, mh) = (nat_w + 12, nat_h + 12);
    let placement = anchor
        .root()
        .map(|r| r.upcast::<Widget>())
        .and_then(|root| {
            let pt = anchor.compute_point(&root, &gtk4::graphene::Point::new(x as f32, y as f32))?;
            Some((pt.x() as i32, pt.y() as i32, root.width(), root.height()))
        })
        .filter(|(_, _, ww, wh)| *ww > 0 && *wh > 0)
        .map(|(px, py, ww, wh)| choose_placement(px, py, mw, mh, ww, wh))
        .unwrap_or((gtk4::PositionType::Bottom, gtk4::Align::Start));
    pop.set_position(placement.0);
    pop.set_halign(placement.1);
    pop.set_child(Some(menu));
    menu.set_can_target(false);
    {
        let menu = menu.clone();
        glib::timeout_add_local_once(Duration::from_millis(150), move || menu.set_can_target(true));
    }
    pop.popup();
}

pub fn menu_item_hint(label: &str, hint: &str, enabled: bool, pop: &Popover, f: impl Fn() + 'static) -> Button {
    let b = Button::new();
    b.add_css_class("flat");
    let row = GBox::new(Orientation::Horizontal, 24);
    let l = Label::new(Some(label));
    l.set_xalign(0.0);
    l.set_hexpand(true);
    let h = Label::new(Some(hint));
    h.add_css_class("menuhint");
    row.append(&l);
    row.append(&h);
    b.set_child(Some(&row));
    b.set_sensitive(enabled);
    let pop = pop.clone();
    b.connect_clicked(move |_| {
        pop.popdown();
        f();
    });
    b
}

pub struct Callbacks {
    pub on_empty: Box<dyn Fn(&Rc<Pane>)>,
    pub on_split: Box<dyn Fn(&Rc<Pane>, Orientation)>,
    pub on_drop_edge: Box<dyn Fn(&Rc<Pane>, Edge, u64)>,
    pub on_close_tab: Box<dyn Fn(&Rc<Pane>, u64)>,
    pub on_focus: Box<dyn Fn(&Rc<Pane>, u64)>,
    pub on_notify: Box<dyn Fn(&Rc<Pane>, u64, String, String)>,
    pub on_bell: Box<dyn Fn(&Rc<Pane>, u64)>,
}

pub struct Pane {
    pub root: GBox,
    bar: GBox,
    scroller: ScrolledWindow,
    search: GBox,
    zoom_badge: Label,
    ring: DrawingArea,
    search_entry: Entry,
    search_label: Label,
    tabs_box: GBox,
    stack: Stack,
    pub tabs: RefCell<Vec<Rc<Tab>>>,
    active: Cell<u64>,
    reveal: Cell<bool>,
    cb: Rc<Callbacks>,
}

pub fn lookup(id: u64) -> Option<(Rc<Tab>, Rc<Pane>)> {
    REG.with(|r| {
        let r = r.borrow();
        let (t, p) = r.get(&id)?;
        Some((t.upgrade()?, p.upgrade()?))
    })
}

fn unregister(id: u64) {
    REG.with(|r| {
        r.borrow_mut().remove(&id);
    });
}

fn zone_for(x: f64, y: f64, w: f64, h: f64) -> Edge {
    if w <= 0.0 || h <= 0.0 {
        return Edge::Center;
    }
    let (fx, fy) = (x / w, y / h);
    if fx < 0.25 {
        Edge::Left
    } else if fx > 0.75 {
        Edge::Right
    } else if fy < 0.25 {
        Edge::Top
    } else if fy > 0.75 {
        Edge::Bottom
    } else {
        Edge::Center
    }
}

impl Pane {
    pub fn new(cb: Rc<Callbacks>) -> Rc<Pane> {
        let root = GBox::new(Orientation::Vertical, 0);
        root.add_css_class("pane");
        root.set_hexpand(true);
        root.set_vexpand(true);

        let bar = GBox::new(Orientation::Horizontal, 0);
        bar.add_css_class("panebar");
        let tabs_box = GBox::new(Orientation::Horizontal, 0);
        let spacer = GBox::new(Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        let plus = icon_button(Icon::Plus, 16, Some("New tab (Ctrl+Shift+T) · double-click the bar"));
        let right = icon_button(Icon::SplitRight, 16, Some("Split right (Ctrl+Shift+D)"));
        let down = icon_button(Icon::SplitDown, 16, Some("Split down (Ctrl+Shift+E)"));
        for b in [&plus, &right, &down] {
            b.add_css_class("barbtn");
        }
        tabs_box.set_halign(gtk4::Align::Start);
        let scroller = ScrolledWindow::new();
        scroller.set_policy(PolicyType::External, PolicyType::Never);
        scroller.set_propagate_natural_width(true);
        scroller.set_child(Some(&tabs_box));
        {
            let sc = scroller.clone();
            let wheel = EventControllerScroll::new(
                EventControllerScrollFlags::VERTICAL | EventControllerScrollFlags::HORIZONTAL,
            );
            wheel.connect_scroll(move |_, dx, dy| {
                let adj = sc.hadjustment();
                let d = if dx.abs() > dy.abs() { dx } else { dy };
                adj.set_value((adj.value() + d * 60.0).clamp(adj.lower(), (adj.upper() - adj.page_size()).max(0.0)));
                gtk4::glib::Propagation::Stop
            });
            scroller.add_controller(wheel);
        }
        bar.append(&scroller);
        bar.append(&spacer);
        let zoom_badge = Label::new(Some("ZOOMED"));
        zoom_badge.add_css_class("zoombadge");
        zoom_badge.set_valign(gtk4::Align::Center);
        zoom_badge.set_visible(false);
        bar.append(&zoom_badge);
        bar.append(&plus);
        bar.append(&right);
        bar.append(&down);

        let stack = Stack::new();
        stack.set_hexpand(true);
        stack.set_vexpand(true);
        let body = Overlay::new();
        body.set_child(Some(&stack));
        let zone: Rc<Cell<Option<Edge>>> = Rc::new(Cell::new(None));
        let zone_area = DrawingArea::new();
        zone_area.set_can_target(false);
        zone_area.set_hexpand(true);
        zone_area.set_vexpand(true);
        {
            let zone = zone.clone();
            zone_area.set_draw_func(move |_, cr, w, h| {
                let Some(edge) = zone.get() else { return };
                let (w, h) = (w as f64, h as f64);
                let (x, y, rw, rh) = match edge {
                    Edge::Left => (0.0, 0.0, w / 2.0, h),
                    Edge::Right => (w / 2.0, 0.0, w / 2.0, h),
                    Edge::Top => (0.0, 0.0, w, h / 2.0),
                    Edge::Bottom => (0.0, h / 2.0, w, h / 2.0),
                    Edge::Center => (0.0, 0.0, w, h),
                };
                cr.set_source_rgba(0.18, 0.44, 0.93, 0.22);
                cr.rectangle(x, y, rw, rh);
                let _ = cr.fill_preserve();
                cr.set_source_rgba(0.18, 0.44, 0.93, 0.9);
                cr.set_line_width(2.0);
                let _ = cr.stroke();
            });
        }
        body.add_overlay(&zone_area);
        let ring = DrawingArea::new();
        ring.set_can_target(false);
        ring.set_hexpand(true);
        ring.set_vexpand(true);
        ring.set_visible(false);
        ring.set_draw_func(|_, cr, w, h| {
            let (w, h) = (w as f64, h as f64);
            cr.set_source_rgba(0.04, 0.52, 1.0, 0.16);
            cr.set_line_width(8.0);
            cr.rectangle(4.0, 4.0, w - 8.0, h - 8.0);
            let _ = cr.stroke();
            cr.set_source_rgba(0.04, 0.52, 1.0, 0.95);
            cr.set_line_width(2.5);
            cr.rectangle(1.5, 1.5, w - 3.0, h - 3.0);
            let _ = cr.stroke();
        });
        body.add_overlay(&ring);

        let search = GBox::new(Orientation::Horizontal, 4);
        search.add_css_class("searchbar");
        search.set_halign(gtk4::Align::End);
        search.set_valign(gtk4::Align::Start);
        search.set_margin_top(10);
        search.set_margin_end(18);
        search.set_visible(false);
        let search_entry = Entry::new();
        search_entry.set_placeholder_text(Some("Find"));
        search_entry.set_width_chars(22);
        search_entry.set_hexpand(true);
        let search_label = Label::new(None);
        search_label.add_css_class("searchcount");
        search_label.set_width_chars(9);
        let s_up = icon_button(Icon::ChevronUp, 16, Some("Previous match (Shift+Enter)"));
        let s_down = icon_button(Icon::ChevronDown, 16, Some("Next match (Enter)"));
        let s_close = icon_button(Icon::Close, 14, Some("Close (Esc)"));
        for b in [&s_up, &s_down, &s_close] {
            b.add_css_class("barbtn");
        }
        search.append(&search_entry);
        search.append(&search_label);
        search.append(&s_up);
        search.append(&s_down);
        search.append(&s_close);
        body.add_overlay(&search);

        root.append(&bar);
        root.append(&body);

        let pane = Rc::new(Pane {
            root,
            bar: bar.clone(),
            scroller,
            search,
            zoom_badge,
            ring,
            search_entry,
            search_label,
            tabs_box,
            stack,
            tabs: RefCell::new(Vec::new()),
            active: Cell::new(0),
            reveal: Cell::new(false),
            cb,
        });

        {
            let w = Rc::downgrade(&pane);
            pane.search_entry.connect_changed(move |e| {
                if let Some(p) = w.upgrade() {
                    p.run_search(e.text().as_str());
                }
            });
            let w = Rc::downgrade(&pane);
            pane.search_entry.connect_activate(move |_| {
                if let Some(p) = w.upgrade() {
                    p.step_search(1);
                }
            });
            let w = Rc::downgrade(&pane);
            let keys = EventControllerKey::new();
            keys.connect_key_pressed(move |_, key, _, mods| {
                let Some(p) = w.upgrade() else { return gtk4::glib::Propagation::Proceed };
                match key {
                    gdk::Key::Escape => {
                        p.close_search();
                        gtk4::glib::Propagation::Stop
                    }
                    gdk::Key::Return | gdk::Key::KP_Enter if mods.contains(gdk::ModifierType::SHIFT_MASK) => {
                        p.step_search(-1);
                        gtk4::glib::Propagation::Stop
                    }
                    _ => gtk4::glib::Propagation::Proceed,
                }
            });
            pane.search_entry.add_controller(keys);
            let w = Rc::downgrade(&pane);
            s_up.connect_clicked(move |_| {
                if let Some(p) = w.upgrade() {
                    p.step_search(-1);
                }
            });
            let w = Rc::downgrade(&pane);
            s_down.connect_clicked(move |_| {
                if let Some(p) = w.upgrade() {
                    p.step_search(1);
                }
            });
            let w = Rc::downgrade(&pane);
            s_close.connect_clicked(move |_| {
                if let Some(p) = w.upgrade() {
                    p.close_search();
                }
            });
        }
        {
            let w = Rc::downgrade(&pane);
            pane.scroller.hadjustment().connect_changed(move |_| {
                if let Some(p) = w.upgrade() {
                    if p.reveal.get() {
                        p.reveal_active();
                    }
                }
            });
        }
        {
            let w = Rc::downgrade(&pane);
            plus.connect_clicked(move |_| {
                if let Some(p) = w.upgrade() {
                    p.add_tab();
                }
            });
        }
        {
            let w = Rc::downgrade(&pane);
            right.connect_clicked(move |_| {
                if let Some(p) = w.upgrade() {
                    (p.cb.on_split)(&p, Orientation::Horizontal);
                }
            });
        }
        {
            let w = Rc::downgrade(&pane);
            down.connect_clicked(move |_| {
                if let Some(p) = w.upgrade() {
                    (p.cb.on_split)(&p, Orientation::Vertical);
                }
            });
        }
        {
            let w = Rc::downgrade(&pane);
            let click = GestureClick::new();
            click.set_button(1);
            click.connect_pressed(move |g, n, _, _| {
                if n == 2 {
                    if let Some(p) = w.upgrade() {
                        p.add_tab();
                    }
                    g.set_state(gtk4::EventSequenceState::Claimed);
                }
            });
            spacer.add_controller(click);
        }

        {
            let bar_dt = DropTarget::new(String::static_type(), gdk::DragAction::MOVE);
            let w = Rc::downgrade(&pane);
            bar_dt.connect_motion(move |_, x, _| {
                if let Some(p) = w.upgrade() {
                    let idx = p.insert_index(x);
                    p.show_indicator(Some(idx));
                }
                gdk::DragAction::MOVE
            });
            let w = Rc::downgrade(&pane);
            bar_dt.connect_leave(move |_| {
                if let Some(p) = w.upgrade() {
                    p.show_indicator(None);
                }
            });
            let w = Rc::downgrade(&pane);
            bar_dt.connect_drop(move |_, _, x, _| {
                let Some(p) = w.upgrade() else { return false };
                p.show_indicator(None);
                let Some(id) = DRAG.with(|d| d.get()) else { return false };
                let idx = p.insert_index(x);
                p.accept_tab(id, Some(idx));
                true
            });
            bar.add_controller(bar_dt);
        }

        {
            let body_dt = DropTarget::new(String::static_type(), gdk::DragAction::MOVE);
            let (z, za, b) = (zone.clone(), zone_area.clone(), body.clone());
            body_dt.connect_motion(move |_, x, y| {
                z.set(Some(zone_for(x, y, b.width() as f64, b.height() as f64)));
                za.queue_draw();
                gdk::DragAction::MOVE
            });
            let (z, za) = (zone.clone(), zone_area.clone());
            body_dt.connect_leave(move |_| {
                z.set(None);
                za.queue_draw();
            });
            let w = Rc::downgrade(&pane);
            let (z, za, b) = (zone.clone(), zone_area.clone(), body.clone());
            body_dt.connect_drop(move |_, _, x, y| {
                let edge = zone_for(x, y, b.width() as f64, b.height() as f64);
                z.set(None);
                za.queue_draw();
                let Some(p) = w.upgrade() else { return false };
                let Some(id) = DRAG.with(|d| d.get()) else { return false };
                if edge == Edge::Center {
                    p.accept_tab(id, None);
                } else {
                    (p.cb.on_drop_edge)(&p, edge, id);
                }
                true
            });
            body.add_controller(body_dt);
        }

        {
            let w = Rc::downgrade(&pane);
            glib::timeout_add_local(Duration::from_millis(400), move || {
                let Some(p) = w.upgrade() else { return glib::ControlFlow::Break };
                for t in p.tabs.borrow().iter() {
                    t.label.set_text(&t.display_title());
                }
                glib::ControlFlow::Continue
            });
        }
        pane
    }

    fn insert_index(&self, x: f64) -> usize {
        let bar = self.bar.clone();
        let tabs = self.tabs.borrow();
        for (i, t) in tabs.iter().enumerate() {
            if let Some(r) = t.widget.compute_bounds(&bar) {
                if x < (r.x() + r.width() / 2.0) as f64 {
                    return i;
                }
            }
        }
        tabs.len()
    }

    fn show_indicator(&self, idx: Option<usize>) {
        let tabs = self.tabs.borrow();
        for t in tabs.iter() {
            t.widget.remove_css_class("drop-before");
            t.widget.remove_css_class("drop-after");
        }
        if let Some(i) = idx {
            if i < tabs.len() {
                tabs[i].widget.add_css_class("drop-before");
            } else if let Some(last) = tabs.last() {
                last.widget.add_css_class("drop-after");
            }
        }
    }

    pub fn add_tab(self: &Rc<Self>) -> Rc<Tab> {
        self.add_tab_at(None)
    }

    pub fn add_tab_at(self: &Rc<Self>, index: Option<usize>) -> Rc<Tab> {
        let cwd = self.active_tab().and_then(|t| t.term.cwd());
        self.add_tab_cwd(index, cwd)
    }

    pub fn add_tab_cwd(self: &Rc<Self>, index: Option<usize>, cwd: Option<String>) -> Rc<Tab> {
        let id = NEXT_ID.with(|n| {
            let v = n.get();
            n.set(v + 1);
            v
        });
        let term = new_terminal(
            move || {
                if let Some((_, p)) = lookup(id) {
                    p.remove_tab(id);
                }
            },
            cwd,
            id,
        );
        term.set_on_notify(move |t, b| {
            if let Some((_, p)) = lookup(id) {
                (p.cb.on_notify)(&p, id, t, b);
            }
        });
        term.set_on_bell(move || {
            if let Some((_, p)) = lookup(id) {
                (p.cb.on_bell)(&p, id);
            }
        });

        term.set_on_search(move || {
            if let Some((_, p)) = lookup(id) {
                p.open_search();
            }
        });

        {
            let click = GestureClick::new();
            click.set_button(3);
            click.connect_pressed(move |g, _, x, y| {
                let shift = g.current_event_state().contains(gdk::ModifierType::SHIFT_MASK);
                if let Some((t, p)) = lookup(id) {
                    if t.term.mouse_tracking() && !shift {
                        return;
                    }
                    g.set_state(gtk4::EventSequenceState::Claimed);
                    p.show_term_menu(id, x, y);
                }
            });
            term.area.add_controller(click);
        }
        if cfg!(target_os = "macos") {
            // Ctrl+click is the trackpad's secondary click on macOS (except over a link, where it opens the link).
            let click = GestureClick::new();
            click.set_button(1);
            click.connect_pressed(move |g, _, x, y| {
                let mods = g.current_event_state();
                if !mods.contains(gdk::ModifierType::CONTROL_MASK) {
                    return;
                }
                let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
                if let Some((t, p)) = lookup(id) {
                    if (t.term.mouse_tracking() && !shift) || t.term.link_at_point(x, y) {
                        return;
                    }
                    g.set_state(gtk4::EventSequenceState::Claimed);
                    p.show_term_menu(id, x, y);
                }
            });
            term.area.add_controller(click);
        }

        let widget = GBox::new(Orientation::Horizontal, 6);
        widget.add_css_class("panetab");
        let icon = icon_widget(Icon::Terminal, 12);
        let label = Label::new(Some("Terminal"));
        label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        label.set_width_chars(8);
        label.set_max_width_chars(24);
        label.set_xalign(0.0);
        widget.set_hexpand(false);
        widget.set_halign(gtk4::Align::Start);
        let close = icon_button(Icon::Close, 10, None);
        close.add_css_class("tabclose");
        let dot = GBox::new(Orientation::Horizontal, 0);
        dot.add_css_class("tabdot");
        dot.set_valign(gtk4::Align::Center);
        dot.set_visible(false);
        widget.append(&icon);
        widget.append(&label);
        widget.append(&dot);
        widget.append(&close);

        {
            let click = GestureClick::new();
            click.set_button(0);
            click.connect_pressed(move |g, _, x, y| match g.current_button() {
                1 if cfg!(target_os = "macos") && g.current_event_state().contains(gdk::ModifierType::CONTROL_MASK) => {
                    if let Some((_, p)) = lookup(id) {
                        p.show_tab_menu(id, x, y);
                    }
                }
                1 => {
                    if let Some((_, p)) = lookup(id) {
                        p.select_tab(id);
                    }
                }
                2 => {
                    if let Some((_, p)) = lookup(id) {
                        p.request_close_tab(id);
                    }
                }
                3 => {
                    if let Some((_, p)) = lookup(id) {
                        p.show_tab_menu(id, x, y);
                    }
                }
                _ => {}
            });
            widget.add_controller(click);
        }
        close.connect_clicked(move |_| {
            if let Some((_, p)) = lookup(id) {
                p.request_close_tab(id);
            }
        });
        {
            let src = DragSource::new();
            src.set_actions(gdk::DragAction::MOVE);
            src.connect_prepare(move |_, _, _| {
                DRAG.with(|d| d.set(Some(id)));
                Some(gdk::ContentProvider::for_value(&"lmux-tab".to_value()))
            });
            let wref = widget.clone();
            src.connect_drag_begin(move |s, _| {
                let paintable = gtk4::WidgetPaintable::new(Some(&wref));
                s.set_icon(Some(&paintable), 10, 10);
            });
            src.connect_drag_end(|_, _, _| DRAG.with(|d| d.set(None)));
            widget.add_controller(src);
        }

        let tab = Rc::new(Tab { id, widget, label, term, custom_title: RefCell::new(None), dot, focus_handler: RefCell::new(None) });
        self.insert_tab(tab.clone(), index);
        self.select_tab(id);
        tab
    }

    fn insert_tab(self: &Rc<Self>, tab: Rc<Tab>, index: Option<usize>) {
        {
            let mut tabs = self.tabs.borrow_mut();
            let idx = index.unwrap_or(tabs.len()).min(tabs.len());
            if idx == 0 {
                self.tabs_box.prepend(&tab.widget);
            } else {
                let prev = tabs[idx - 1].widget.clone();
                self.tabs_box.insert_child_after(&tab.widget, Some(&prev));
            }
            self.stack.add_named(&tab.term.area, Some(&tab.id.to_string()));
            tabs.insert(idx, tab.clone());
        }
        REG.with(|r| {
            r.borrow_mut().insert(tab.id, (Rc::downgrade(&tab), Rc::downgrade(self)));
        });
        let w = Rc::downgrade(self);
        let tab_id = tab.id;
        let h = tab.term.area.connect_has_focus_notify(move |a| {
            if let Some(p) = w.upgrade() {
                if a.has_focus() {
                    p.root.add_css_class("focused");
                    (p.cb.on_focus)(&p, tab_id);
                } else {
                    p.root.remove_css_class("focused");
                }
            }
        });
        *tab.focus_handler.borrow_mut() = Some(h);
    }

    pub fn detach_tab(self: &Rc<Self>, id: u64) -> Option<Rc<Tab>> {
        let (tab, next) = {
            let mut tabs = self.tabs.borrow_mut();
            let i = tabs.iter().position(|t| t.id == id)?;
            let tab = tabs.remove(i);
            let next = if tabs.is_empty() { None } else { Some(tabs[i.min(tabs.len() - 1)].id) };
            (tab, next)
        };
        if let Some(h) = tab.focus_handler.borrow_mut().take() {
            tab.term.area.disconnect(h);
        }
        self.tabs_box.remove(&tab.widget);
        self.stack.remove(&tab.term.area);
        match next {
            Some(n) => {
                if self.active.get() == id {
                    self.select_tab(n);
                }
            }
            None => (self.cb.on_empty)(self),
        }
        Some(tab)
    }

    pub fn request_close_tab(self: &Rc<Self>, id: u64) {
        (self.cb.on_close_tab)(self, id);
    }

    pub fn remove_tab(self: &Rc<Self>, id: u64) {
        if let Some(tab) = self.detach_tab(id) {
            tab.term.kill();
            unregister(id);
        }
    }

    pub fn select_tab(&self, id: u64) {
        if self.active.get() != id {
            self.close_search();
        }
        self.active.set(id);
        for t in self.tabs.borrow().iter() {
            if t.id == id {
                t.widget.add_css_class("active");
            } else {
                t.widget.remove_css_class("active");
            }
        }
        self.stack.set_visible_child_name(&id.to_string());
        if let Some(t) = self.tabs.borrow().iter().find(|t| t.id == id) {
            t.term.area.grab_focus();
        }
        self.reveal.set(true);
        self.reveal_active();
    }

    fn show_term_menu(self: &Rc<Self>, id: u64, x: f64, y: f64) {
        let Some(tab) = self.tabs.borrow().iter().find(|t| t.id == id).cloned() else { return };
        let area: Widget = tab.term.area.clone().upcast();
        let anchor: Widget = self.root.clone().upcast();
        let (x, y) = area
            .compute_point(&anchor, &gtk4::graphene::Point::new(x as f32, y as f32))
            .map(|p| (p.x() as f64, p.y() as f64))
            .unwrap_or((x, y));
        let pop = new_menu_popover(&anchor, x, y);
        let menu = GBox::new(Orientation::Vertical, 0);
        menu.add_css_class("tabmenu");
        menu.set_width_request(240);

        let has_sel = tab.term.has_selection();
        let focus = |tab: &Rc<Tab>| {
            let t = tab.clone();
            move || t.term.area.grab_focus()
        };
        let (t1, f1) = (tab.clone(), focus(&tab));
        menu.append(&menu_item_hint("Copy", "Ctrl+Shift+C", has_sel, &pop, move || {
            t1.term.copy();
            f1();
        }));
        let (t2, f2) = (tab.clone(), focus(&tab));
        menu.append(&menu_item_hint("Paste", "Ctrl+Shift+V", true, &pop, move || {
            t2.term.paste();
            f2();
        }));
        let (t3, f3) = (tab.clone(), focus(&tab));
        menu.append(&menu_item_hint("Select All", "", true, &pop, move || {
            t3.term.select_all();
            f3();
        }));
        let wf = Rc::downgrade(self);
        menu.append(&menu_item_hint("Find…", "Ctrl+Shift+F", true, &pop, move || {
            if let Some(p) = wf.upgrade() {
                p.open_search();
            }
        }));
        let (t4, f4) = (tab.clone(), focus(&tab));
        menu.append(&menu_item_hint("Clear Terminal", "", true, &pop, move || {
            t4.term.clear();
            f4();
        }));
        menu.append(&gtk4::Separator::new(Orientation::Horizontal));

        let w = Rc::downgrade(self);
        let w1 = w.clone();
        menu.append(&menu_item_hint("Split Right", "Ctrl+Shift+D", true, &pop, move || {
            if let Some(p) = w1.upgrade() {
                (p.cb.on_split)(&p, Orientation::Horizontal);
            }
        }));
        let w2 = w.clone();
        menu.append(&menu_item_hint("Split Down", "Ctrl+Shift+E", true, &pop, move || {
            if let Some(p) = w2.upgrade() {
                (p.cb.on_split)(&p, Orientation::Vertical);
            }
        }));
        let w3 = w.clone();
        menu.append(&menu_item_hint("New Tab", "Ctrl+Shift+T", true, &pop, move || {
            if let Some(p) = w3.upgrade() {
                p.add_tab();
            }
        }));
        menu.append(&gtk4::Separator::new(Orientation::Horizontal));
        let w4 = w.clone();
        menu.append(&menu_item_hint("Close Tab", "Ctrl+Shift+W", true, &pop, move || {
            if let Some(p) = w4.upgrade() {
                p.request_close_tab(id);
            }
        }));

        show_menu(&pop, &anchor, x, y, &menu);
    }

    pub fn open_search(self: &Rc<Self>) {
        self.search.set_visible(true);
        self.search_entry.grab_focus();
        self.search_entry.select_region(0, -1);
        let text = self.search_entry.text().to_string();
        if !text.is_empty() {
            self.run_search(&text);
        }
    }

    fn set_count(&self, idx: Option<usize>, total: usize, has_query: bool) {
        let text = match (has_query, idx, total) {
            (false, _, _) => String::new(),
            (true, _, 0) => "No results".to_string(),
            (true, Some(i), t) => format!("{} of {}", t - i, t),
            (true, None, t) => format!("{t} found"),
        };
        self.search_label.set_text(&text);
    }

    fn run_search(&self, text: &str) {
        let Some(t) = self.active_tab() else { return };
        let total = t.term.search(text);
        if total == 0 {
            self.set_count(None, 0, !text.is_empty());
            return;
        }
        let r = t.term.search_step(1);
        self.set_count(r.map(|(i, _)| i), total, true);
    }

    fn step_search(&self, dir: i32) {
        let Some(t) = self.active_tab() else { return };
        if self.search_entry.text().is_empty() {
            return;
        }
        match t.term.search_step(dir) {
            Some((i, total)) => self.set_count(Some(i), total, true),
            None => self.set_count(None, 0, true),
        }
    }

    pub fn close_search(&self) {
        if !self.search.is_visible() {
            return;
        }
        self.search.set_visible(false);
        self.search_label.set_text("");
        if let Some(t) = self.active_tab() {
            t.term.search_end();
            t.term.area.grab_focus();
        }
    }

    fn close_many(self: &Rc<Self>, ids: Vec<u64>, keep: u64) {
        for id in ids {
            self.remove_tab(id);
        }
        self.select_tab(keep);
    }

    fn show_tab_menu(self: &Rc<Self>, id: u64, x: f64, y: f64) {
        let (idx, n, tab) = {
            let tabs = self.tabs.borrow();
            let Some(i) = tabs.iter().position(|t| t.id == id) else { return };
            (i, tabs.len(), tabs[i].clone())
        };
        let ids: Vec<u64> = self.tabs.borrow().iter().map(|t| t.id).collect();

        let pop = new_menu_popover(tab.widget.upcast_ref(), x, y);
        let menu = GBox::new(Orientation::Vertical, 0);
        menu.add_css_class("tabmenu");

        let rename = Button::with_label("Rename tab…");
        rename.add_css_class("flat");
        if let Some(l) = rename.child().and_then(|c| c.downcast::<Label>().ok()) {
            l.set_xalign(0.0);
        }
        {
            let (menu, pop, tab) = (menu.clone(), pop.clone(), tab.clone());
            rename.connect_clicked(move |_| {
                while let Some(c) = menu.first_child() {
                    menu.remove(&c);
                }
                let entry = Entry::new();
                entry.set_text(&tab.display_title());
                entry.set_width_chars(24);
                entry.set_placeholder_text(Some("Tab name (empty resets)"));
                menu.append(&entry);
                entry.grab_focus();
                entry.select_region(0, -1);
                let (pop, tab) = (pop.clone(), tab.clone());
                entry.connect_activate(move |e| {
                    let t = e.text().trim().to_string();
                    *tab.custom_title.borrow_mut() = if t.is_empty() { None } else { Some(t) };
                    tab.label.set_text(&tab.display_title());
                    pop.popdown();
                });
            });
        }
        menu.append(&rename);

        let w = Rc::downgrade(self);
        let act = |w: &Weak<Pane>, f: Rc<dyn Fn(&Rc<Pane>)>| {
            let w = w.clone();
            move || {
                if let Some(p) = w.upgrade() {
                    f(&p);
                }
            }
        };
        menu.append(&menu_item("Close tab", true, &pop, act(&w, Rc::new(move |p| p.request_close_tab(id)))));
        let left: Vec<u64> = ids[..idx].to_vec();
        let right: Vec<u64> = ids[idx + 1..].to_vec();
        let others: Vec<u64> = ids.iter().copied().filter(|t| *t != id).collect();
        menu.append(&menu_item("Close tabs to the left", idx > 0, &pop, act(&w, Rc::new(move |p| p.close_many(left.clone(), id)))));
        menu.append(&menu_item("Close tabs to the right", idx + 1 < n, &pop, act(&w, Rc::new(move |p| p.close_many(right.clone(), id)))));
        menu.append(&menu_item("Close other tabs", n > 1, &pop, act(&w, Rc::new(move |p| p.close_many(others.clone(), id)))));
        menu.append(&gtk4::Separator::new(Orientation::Horizontal));
        menu.append(&menu_item("New terminal tab to the right", true, &pop, act(&w, Rc::new(move |p| {
            p.add_tab_at(Some(idx + 1));
        }))));
        menu.append(&menu_item("New terminal tab to the left", true, &pop, act(&w, Rc::new(move |p| {
            p.add_tab_at(Some(idx));
        }))));

        show_menu(&pop, tab.widget.upcast_ref(), x, y, &menu);
    }

    fn reveal_active(&self) {
        let Some(t) = self.active_tab() else { return };
        let adj = self.scroller.hadjustment();
        let Some(r) = t.widget.compute_bounds(&self.tabs_box) else { return };
        if adj.page_size() <= 0.0 || r.width() <= 0.0 {
            return;
        }
        let (x, w) = (r.x() as f64, r.width() as f64);
        if x < adj.value() {
            adj.set_value(x);
        } else if x + w > adj.value() + adj.page_size() {
            adj.set_value(x + w - adj.page_size());
        }
        self.reveal.set(false);
    }

    fn accept_tab(self: &Rc<Self>, id: u64, index: Option<usize>) {
        let Some((_, src)) = lookup(id) else { return };
        if Rc::ptr_eq(&src, self) {
            let mut tabs = self.tabs.borrow_mut();
            let Some(cur) = tabs.iter().position(|t| t.id == id) else { return };
            let mut tgt = index.unwrap_or(tabs.len()).min(tabs.len());
            if tgt > cur {
                tgt -= 1;
            }
            if tgt == cur {
                return;
            }
            let t = tabs.remove(cur);
            tabs.insert(tgt, t.clone());
            if tgt == 0 {
                self.tabs_box.reorder_child_after(&t.widget, None::<&Widget>);
            } else {
                let prev = tabs[tgt - 1].widget.clone();
                self.tabs_box.reorder_child_after(&t.widget, Some(&prev));
            }
            drop(tabs);
            self.select_tab(id);
        } else if let Some(tab) = src.detach_tab(id) {
            self.insert_tab(tab, index);
            self.select_tab(id);
        }
    }

    pub fn adopt(self: &Rc<Self>, tab: Rc<Tab>) {
        let id = tab.id;
        self.insert_tab(tab, None);
        self.select_tab(id);
    }

    pub fn set_attention(&self, on: bool) {
        self.ring.set_visible(on);
    }

    pub fn set_zoomed(&self, on: bool) {
        self.zoom_badge.set_visible(on);
        if on {
            self.root.add_css_class("zoomed");
        } else {
            self.root.remove_css_class("zoomed");
        }
    }

    pub fn active_index(&self) -> usize {
        let tabs = self.tabs.borrow();
        tabs.iter().position(|t| t.id == self.active.get()).unwrap_or(0)
    }

    pub fn active_tab(&self) -> Option<Rc<Tab>> {
        let tabs = self.tabs.borrow();
        tabs.iter().find(|t| t.id == self.active.get()).or(tabs.first()).cloned()
    }

    pub fn close_active_tab(self: &Rc<Self>) {
        if let Some(t) = self.active_tab() {
            self.request_close_tab(t.id);
        }
    }

    pub fn cycle(&self, delta: isize) {
        let tabs = self.tabs.borrow();
        if tabs.len() < 2 {
            return;
        }
        let cur = tabs.iter().position(|t| t.id == self.active.get()).unwrap_or(0) as isize;
        let n = tabs.len() as isize;
        let id = tabs[((cur + delta).rem_euclid(n)) as usize].id;
        drop(tabs);
        self.select_tab(id);
    }

    pub fn focus_active(&self) {
        if let Some(t) = self.active_tab() {
            t.term.area.grab_focus();
        }
    }

    pub fn has_focus(&self) -> bool {
        self.tabs.borrow().iter().any(|t| t.term.area.has_focus())
    }

    pub fn kill_all(&self) {
        for t in self.tabs.borrow().iter() {
            t.term.kill();
            unregister(t.id);
        }
    }
}
