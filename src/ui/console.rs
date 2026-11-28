//! Console-style building blocks shared by the routing, reverb and effects
//! pages: panels, knob cells with value boxes, button rows and toggles.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;

use super::ctx::Ctx;
use super::knob::Knob;
use super::widgets::{register, Scope};
use ur824_mixer::params;

pub const GREEN: (f64, f64, f64) = (0.30, 0.85, 0.38);
pub const ORANGE: (f64, f64, f64) = (1.0, 0.55, 0.10);
pub const BLUE: (f64, f64, f64) = (0.35, 0.65, 1.0);
pub const CYAN: (f64, f64, f64) = (0.23, 0.83, 0.88);
pub const YELLOW: (f64, f64, f64) = (0.72, 0.83, 0.20);

/// Titled panel with an optional description.
pub fn panel(title: &str, description: &str) -> gtk::Box {
    let p = gtk::Box::new(gtk::Orientation::Vertical, 8);
    p.add_css_class("panel");
    p.add_css_class("route-panel");
    let t = gtk::Label::new(Some(title));
    t.add_css_class("group-label");
    t.set_xalign(0.0);
    p.append(&t);
    if !description.is_empty() {
        let d = gtk::Label::new(Some(description));
        d.add_css_class("dim");
        d.set_xalign(0.0);
        d.set_wrap(true);
        p.append(&d);
    }
    p
}

/// A label in the left column followed by a widget.
pub fn labeled(text: &str, w: &impl IsA<gtk::Widget>) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let l = gtk::Label::new(Some(text));
    l.add_css_class("route-label");
    l.set_xalign(0.0);
    b.append(&l);
    b.append(w);
    b
}

/// Horizontal row of knob cells.
pub fn knob_row() -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    b.set_margin_top(4);
    b
}

/// Title + knob + value box bound through `read` / `write`.
#[allow(clippy::too_many_arguments)]
pub fn knob_cell(
    ctx: &Rc<Ctx>,
    title: &str,
    range: (i32, i32, i32),
    color: (f64, f64, f64),
    bipolar: bool,
    read: impl Fn(&Ctx) -> i32 + 'static,
    write: impl Fn(&Ctx, i32) + 'static,
    fmt: impl Fn(i32) -> String + 'static,
) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 3);
    b.add_css_class("knob-cell");
    let t = gtk::Label::new(Some(title));
    t.add_css_class("knob-title");
    let knob = Knob::new(range.0, range.1, range.2, bipolar, color, 38, ("", ""));
    let value = gtk::Label::new(None);
    value.add_css_class("value-box");
    value.add_css_class("numeric");
    b.append(&t);
    b.append(&knob.widget);
    b.append(&value);
    let c = ctx.clone();
    knob.connect_changed(move |v| {
        if !c.is_suppressed() {
            write(&c, v);
        }
    });
    let c = ctx.clone();
    register(
        ctx,
        Scope::Static,
        Box::new(move || {
            let v = read(&c);
            knob.set_value(v);
            value.set_label(&fmt(v));
        }),
    );
    b
}

/// Knob cell for a single parameter at channel 0.
pub fn param_knob(
    ctx: &Rc<Ctx>,
    title: &str,
    pid: u16,
    color: (f64, f64, f64),
    bipolar: bool,
    fmt: impl Fn(i32) -> String + 'static,
) -> gtk::Box {
    let info = params::info(pid).expect("known parameter");
    knob_cell(
        ctx,
        title,
        (info.min, info.max, info.default),
        color,
        bipolar,
        move |c| c.get(pid, 0),
        move |c, v| c.write(pid, 0, v),
        fmt,
    )
}

/// Row of exclusive buttons (the active one is lit).
pub fn choice_buttons(
    ctx: &Rc<Ctx>,
    labels: &[&str],
    read: impl Fn(&Ctx) -> i32 + 'static,
    write: impl Fn(&Ctx, i32) + 'static,
) -> gtk::Box {
    choice_buttons_in(ctx, Scope::Static, labels, read, write)
}

/// [`choice_buttons`] with an explicit refresher scope (use
/// `Scope::Strip` inside the rebuildable mixer columns).
pub fn choice_buttons_in(
    ctx: &Rc<Ctx>,
    scope: Scope,
    labels: &[&str],
    read: impl Fn(&Ctx) -> i32 + 'static,
    write: impl Fn(&Ctx, i32) + 'static,
) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let read = Rc::new(read);
    let write = Rc::new(write);
    for (i, l) in labels.iter().enumerate() {
        let btn = gtk::ToggleButton::with_label(&l.to_uppercase());
        btn.add_css_class("route-btn");
        let (c, w) = (ctx.clone(), write.clone());
        btn.connect_toggled(move |t| {
            if c.is_suppressed() {
                return;
            }
            if t.is_active() {
                w(&c, i as i32);
            } else {
                c.refresh_all(); // keep exactly one lit
            }
        });
        let (c, t, r) = (ctx.clone(), btn.clone(), read.clone());
        register(ctx, scope, Box::new(move || t.set_active(r(&c) == i as i32)));
        b.append(&btn);
    }
    b
}

/// Drop-down for longer option lists.
pub fn choice_dropdown(
    ctx: &Rc<Ctx>,
    options: &[&str],
    read: impl Fn(&Ctx) -> i32 + 'static,
    write: impl Fn(&Ctx, i32) + 'static,
) -> gtk::DropDown {
    let dd = gtk::DropDown::from_strings(options);
    dd.add_css_class("route-other");
    let c = ctx.clone();
    dd.connect_selected_notify(move |d| {
        if !c.is_suppressed() && d.selected() != gtk::INVALID_LIST_POSITION {
            write(&c, d.selected() as i32);
        }
    });
    let (c, d) = (ctx.clone(), dd.clone());
    register(ctx, Scope::Static, Box::new(move || d.set_selected(read(&c).max(0) as u32)));
    dd
}

/// Lit toggle button (e.g. "ON").
pub fn on_toggle(
    ctx: &Rc<Ctx>,
    label: &str,
    read: impl Fn(&Ctx) -> bool + 'static,
    write: impl Fn(&Ctx, bool) + 'static,
) -> gtk::ToggleButton {
    let btn = gtk::ToggleButton::with_label(label);
    btn.add_css_class("route-btn");
    let c = ctx.clone();
    btn.connect_toggled(move |t| {
        if !c.is_suppressed() {
            write(&c, t.is_active());
        }
    });
    let (c, t) = (ctx.clone(), btn.clone());
    register(ctx, Scope::Static, Box::new(move || t.set_active(read(&c))));
    btn
}

/// Label whose text follows the device state.
pub fn live_label(ctx: &Rc<Ctx>, css: &str, text: impl Fn(&Ctx) -> String + 'static) -> gtk::Label {
    let l = gtk::Label::new(None);
    l.add_css_class(css);
    l.set_xalign(0.0);
    l.set_wrap(true);
    let last: RefCell<String> = RefCell::new(String::new());
    let (c, lb) = (ctx.clone(), l.clone());
    register(
        ctx,
        Scope::Static,
        Box::new(move || {
            let t = text(&c);
            if *last.borrow() != t {
                lb.set_label(&t);
                *last.borrow_mut() = t;
            }
        }),
    );
    l
}
