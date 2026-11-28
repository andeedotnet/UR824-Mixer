//! Rotary knob with a coloured value arc (console style).
//!
//! Drag vertically or use the scroll wheel to change the value, double click
//! to reset it, and use the arrow keys when it has keyboard focus.

use std::cell::{Cell, RefCell};
use std::f64::consts::PI;
use std::rc::Rc;

use gtk::prelude::*;

const START: f64 = 0.75 * PI; // bottom left
const SWEEP: f64 = 1.5 * PI; // 270°

/// Change the value from user input and notify.
fn user_set(st: &State, widget: &gtk::DrawingArea, v: i32) {
    let v = v.clamp(st.min, st.max);
    if v == st.value.get() {
        return;
    }
    st.value.set(v);
    widget.queue_draw();
    if let Some(f) = st.on_change.borrow().as_ref() {
        f(v);
    }
}

struct State {
    value: Cell<i32>,
    min: i32,
    max: i32,
    default: i32,
    bipolar: bool,
    color: (f64, f64, f64),
    drag_start: Cell<i32>,
    on_change: RefCell<Option<Box<dyn Fn(i32)>>>,
    labels: (&'static str, &'static str),
}

#[derive(Clone)]
pub struct Knob {
    pub widget: gtk::DrawingArea,
    st: Rc<State>,
}

impl Knob {
    /// `bipolar` draws the arc from the centre (pan); otherwise from the minimum.
    pub fn new(
        min: i32,
        max: i32,
        default: i32,
        bipolar: bool,
        color: (f64, f64, f64),
        size: i32,
        labels: (&'static str, &'static str),
    ) -> Self {
        let st = Rc::new(State {
            value: Cell::new(default),
            min,
            max,
            default,
            bipolar,
            color,
            drag_start: Cell::new(default),
            on_change: RefCell::new(None),
            labels,
        });
        let widget = gtk::DrawingArea::new();
        widget.set_content_width(size + 14);
        widget.set_content_height(size + 6);
        widget.set_halign(gtk::Align::Center);
        widget.set_focusable(true);
        widget.add_css_class("knob");
        widget.set_cursor_from_name(Some("ns-resize"));
        widget.set_tooltip_text(Some("Drag up/down or scroll to change · double click to reset"));

        let s = st.clone();
        widget.set_draw_func(move |_, cr, w, h| draw(&s, cr, w, h));

        // The controllers belong to the widget, so they only hold a weak
        // reference to it (a strong one would keep both alive forever).
        let weak = widget.downgrade();
        let with = move |f: &dyn Fn(&gtk::DrawingArea)| {
            if let Some(w) = weak.upgrade() {
                f(&w);
            }
        };
        let with = Rc::new(with);

        // Drag
        let drag = gtk::GestureDrag::new();
        let (s, w) = (st.clone(), with.clone());
        drag.connect_drag_begin(move |_, _, _| {
            s.drag_start.set(s.value.get());
            w(&|w| {
                w.grab_focus();
            });
        });
        let (s, w) = (st.clone(), with.clone());
        drag.connect_drag_update(move |_, _, dy| {
            let range = f64::from(s.max - s.min);
            let v = f64::from(s.drag_start.get()) - dy / 160.0 * range;
            w(&|w| user_set(&s, w, v.round() as i32));
        });
        widget.add_controller(drag);

        // Double click resets
        let click = gtk::GestureClick::new();
        let (s, w) = (st.clone(), with.clone());
        click.connect_pressed(move |_, n, _, _| {
            if n == 2 {
                w(&|w| user_set(&s, w, s.default));
            }
        });
        widget.add_controller(click);

        // Scroll wheel
        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        let (s, w) = (st.clone(), with.clone());
        scroll.connect_scroll(move |_, _, dy| {
            let step = if dy < 0.0 { 1 } else { -1 };
            w(&|w| user_set(&s, w, s.value.get() + step));
            gtk::glib::Propagation::Stop
        });
        widget.add_controller(scroll);

        // Keyboard
        let keys = gtk::EventControllerKey::new();
        let (s, w) = (st.clone(), with);
        keys.connect_key_pressed(move |_, key, _, _| {
            use gtk::gdk::Key;
            let v = s.value.get();
            let big = ((s.max - s.min) / 10).max(1);
            let nv = match key {
                Key::Up | Key::Right => v + 1,
                Key::Down | Key::Left => v - 1,
                Key::Page_Up => v + big,
                Key::Page_Down => v - big,
                Key::Home => s.min,
                Key::End => s.max,
                Key::Delete | Key::BackSpace => s.default,
                _ => return gtk::glib::Propagation::Proceed,
            };
            w(&|w| user_set(&s, w, nv));
            gtk::glib::Propagation::Stop
        });
        widget.add_controller(keys);
        Knob { widget, st }
    }

    /// Set the value without notifying.
    pub fn set_value(&self, v: i32) {
        let v = v.clamp(self.st.min, self.st.max);
        if v != self.st.value.get() {
            self.st.value.set(v);
            self.widget.queue_draw();
        }
    }

    pub fn connect_changed(&self, f: impl Fn(i32) + 'static) {
        *self.st.on_change.borrow_mut() = Some(Box::new(f));
    }
}

fn angle(st: &State, v: i32) -> f64 {
    let t = f64::from(v - st.min) / f64::from((st.max - st.min).max(1));
    START + t * SWEEP
}

fn draw(st: &State, cr: &gtk::cairo::Context, w: i32, h: i32) {
    let (w, h) = (f64::from(w), f64::from(h));
    let cx = w / 2.0;
    let r = (h - 6.0).min(w - 14.0) / 2.0;
    let cy = r + 2.0;
    cr.set_line_cap(gtk::cairo::LineCap::Round);

    // Track
    cr.set_line_width(3.0);
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.10);
    cr.arc(cx, cy, r, START, START + SWEEP);
    let _ = cr.stroke();

    // Value arc
    let a = angle(st, st.value.get());
    let from = if st.bipolar { angle(st, (st.min + st.max) / 2) } else { START };
    let (a0, a1) = if a < from { (a, from) } else { (from, a) };
    if (a1 - a0).abs() > 0.001 {
        let (r_, g_, b_) = st.color;
        cr.set_source_rgb(r_, g_, b_);
        cr.arc(cx, cy, r, a0, a1);
        let _ = cr.stroke();
    }

    // Knob body
    let br = r - 5.0;
    let grad = gtk::cairo::RadialGradient::new(cx - br * 0.3, cy - br * 0.4, br * 0.1, cx, cy, br);
    grad.add_color_stop_rgb(0.0, 0.97, 0.97, 0.97);
    grad.add_color_stop_rgb(0.7, 0.78, 0.78, 0.78);
    grad.add_color_stop_rgb(1.0, 0.55, 0.55, 0.55);
    cr.arc(cx, cy, br, 0.0, 2.0 * PI);
    let _ = cr.set_source(&grad);
    let _ = cr.fill_preserve();
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.6);
    cr.set_line_width(1.0);
    let _ = cr.stroke();

    // Pointer
    cr.set_source_rgb(0.13, 0.13, 0.13);
    cr.set_line_width(2.5);
    cr.move_to(cx + a.cos() * br * 0.15, cy + a.sin() * br * 0.15);
    cr.line_to(cx + a.cos() * br * 0.85, cy + a.sin() * br * 0.85);
    let _ = cr.stroke();

    // End labels
    cr.select_font_face("Sans", gtk::cairo::FontSlant::Normal, gtk::cairo::FontWeight::Normal);
    cr.set_font_size(7.5);
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.45);
    let ly = cy + r * 0.95 + 4.0;
    cr.move_to(cx - r - 6.0, ly);
    let _ = cr.show_text(st.labels.0);
    if let Ok(ext) = cr.text_extents(st.labels.1) {
        cr.move_to(cx + r + 6.0 - ext.width(), ly);
        let _ = cr.show_text(st.labels.1);
    }
}
