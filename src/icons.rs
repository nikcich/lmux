use std::f64::consts::PI;

use gtk4::cairo;
use gtk4::prelude::*;
use gtk4::{Button, DrawingArea};

#[derive(Clone, Copy)]
pub enum Icon {
    Sidebar,
    Bell,
    Plus,
    Close,
    SplitRight,
    SplitDown,
    Minimize,
    Maximize,
    #[allow(dead_code)]
    Branch,
    Terminal,
    Folder,
    ChevronUp,
    ChevronDown,
    Settings,
}

fn rounded_rect(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -PI / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, PI / 2.0);
    cr.arc(x + r, y + h - r, r, PI / 2.0, PI);
    cr.arc(x + r, y + r, r, PI, 3.0 * PI / 2.0);
    cr.close_path();
}

fn draw(kind: Icon, cr: &cairo::Context) {
    cr.set_line_cap(cairo::LineCap::Round);
    cr.set_line_join(cairo::LineJoin::Round);
    cr.set_line_width(1.4);
    match kind {
        Icon::Plus => {
            cr.move_to(8.0, 3.5);
            cr.line_to(8.0, 12.5);
            cr.move_to(3.5, 8.0);
            cr.line_to(12.5, 8.0);
            let _ = cr.stroke();
        }
        Icon::Close => {
            cr.move_to(4.5, 4.5);
            cr.line_to(11.5, 11.5);
            cr.move_to(11.5, 4.5);
            cr.line_to(4.5, 11.5);
            let _ = cr.stroke();
        }
        Icon::Minimize => {
            cr.move_to(4.0, 8.0);
            cr.line_to(12.0, 8.0);
            let _ = cr.stroke();
        }
        Icon::Maximize => {
            rounded_rect(cr, 4.0, 4.0, 8.0, 8.0, 1.6);
            let _ = cr.stroke();
        }
        Icon::Folder => {
            cr.move_to(2.0, 5.0);
            cr.line_to(2.0, 12.0);
            cr.curve_to(2.0, 12.6, 2.4, 13.0, 3.0, 13.0);
            cr.line_to(13.0, 13.0);
            cr.curve_to(13.6, 13.0, 14.0, 12.6, 14.0, 12.0);
            cr.line_to(14.0, 6.2);
            cr.curve_to(14.0, 5.6, 13.6, 5.2, 13.0, 5.2);
            cr.line_to(8.0, 5.2);
            cr.line_to(6.8, 3.6);
            cr.line_to(3.0, 3.6);
            cr.curve_to(2.4, 3.6, 2.0, 4.0, 2.0, 4.6);
            cr.close_path();
            let _ = cr.stroke();
        }
        Icon::Terminal => {
            rounded_rect(cr, 2.0, 3.0, 12.0, 10.0, 2.2);
            let _ = cr.stroke();
            cr.move_to(5.0, 6.2);
            cr.line_to(7.4, 8.0);
            cr.line_to(5.0, 9.8);
            let _ = cr.stroke();
            cr.move_to(8.8, 10.0);
            cr.line_to(11.0, 10.0);
            let _ = cr.stroke();
        }
        Icon::Branch => {
            cr.arc(5.0, 3.8, 1.6, 0.0, 2.0 * PI);
            let _ = cr.stroke();
            cr.arc(5.0, 12.2, 1.6, 0.0, 2.0 * PI);
            let _ = cr.stroke();
            cr.arc(11.0, 6.0, 1.6, 0.0, 2.0 * PI);
            let _ = cr.stroke();
            cr.move_to(5.0, 5.4);
            cr.line_to(5.0, 10.6);
            let _ = cr.stroke();
            cr.move_to(11.0, 7.6);
            cr.curve_to(11.0, 9.6, 5.0, 8.2, 5.0, 10.0);
            let _ = cr.stroke();
        }
        Icon::ChevronUp => {
            cr.move_to(4.0, 10.0);
            cr.line_to(8.0, 6.0);
            cr.line_to(12.0, 10.0);
            let _ = cr.stroke();
        }
        Icon::ChevronDown => {
            cr.move_to(4.0, 6.0);
            cr.line_to(8.0, 10.0);
            cr.line_to(12.0, 6.0);
            let _ = cr.stroke();
        }
        Icon::Settings => {
            cr.set_line_width(1.2);
            for (y, kx) in [(4.0, 10.5), (8.0, 5.5), (12.0, 9.5)] {
                cr.move_to(2.5, y);
                cr.line_to(kx - 2.5, y);
                cr.move_to(kx + 2.5, y);
                cr.line_to(13.5, y);
                let _ = cr.stroke();
                cr.arc(kx, y, 1.7, 0.0, 2.0 * PI);
                let _ = cr.stroke();
            }
        }
        Icon::Sidebar => {
            rounded_rect(cr, 2.0, 3.0, 12.0, 10.0, 2.2);
            let _ = cr.stroke();
            cr.move_to(6.4, 3.4);
            cr.line_to(6.4, 12.6);
            let _ = cr.stroke();
        }
        Icon::SplitRight => {
            rounded_rect(cr, 2.0, 3.0, 12.0, 10.0, 2.2);
            let _ = cr.stroke();
            cr.move_to(8.0, 3.4);
            cr.line_to(8.0, 12.6);
            let _ = cr.stroke();
        }
        Icon::SplitDown => {
            rounded_rect(cr, 2.0, 3.0, 12.0, 10.0, 2.2);
            let _ = cr.stroke();
            cr.move_to(2.4, 8.0);
            cr.line_to(13.6, 8.0);
            let _ = cr.stroke();
        }
        Icon::Bell => {
            cr.move_to(3.6, 11.0);
            cr.curve_to(4.9, 10.0, 5.0, 8.6, 5.0, 7.0);
            cr.curve_to(5.0, 4.9, 6.3, 3.6, 8.0, 3.6);
            cr.curve_to(9.7, 3.6, 11.0, 4.9, 11.0, 7.0);
            cr.curve_to(11.0, 8.6, 11.1, 10.0, 12.4, 11.0);
            cr.close_path();
            let _ = cr.stroke();
            cr.arc(8.0, 12.6, 1.2, 0.0, PI);
            let _ = cr.stroke();
        }
    }
}

pub fn icon_widget(kind: Icon, size: i32) -> DrawingArea {
    let area = DrawingArea::new();
    area.set_content_width(size);
    area.set_content_height(size);
    area.set_halign(gtk4::Align::Center);
    area.set_valign(gtk4::Align::Center);
    area.set_can_target(false);
    area.set_draw_func(move |a, cr, w, h| {
        let c = a.color();
        cr.set_source_rgba(c.red() as f64, c.green() as f64, c.blue() as f64, c.alpha() as f64);
        cr.scale(w as f64 / 16.0, h as f64 / 16.0);
        draw(kind, cr);
    });
    area
}

pub fn icon_button(kind: Icon, size: i32, tip: Option<&str>) -> Button {
    let b = Button::new();
    b.set_child(Some(&icon_widget(kind, size)));
    b.add_css_class("flat");
    b.set_focus_on_click(false);
    b.set_halign(gtk4::Align::Center);
    b.set_valign(gtk4::Align::Center);
    if let Some(t) = tip {
        b.set_tooltip_text(Some(t));
    }
    b
}
