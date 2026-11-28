//! Vertical level meter with dB scale, drawn with cairo.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;

use super::ctx::METER_FLOOR_DB;

/// A one- or two-channel peak meter.
#[derive(Clone)]
pub struct Meter {
    pub widget: gtk::DrawingArea,
    values: Rc<RefCell<Vec<(f32, f32)>>>,
}

/// Map dBFS to 0..1 with more resolution near the top of the scale.
pub fn deflection(db: f32) -> f64 {
    let x = ((db - METER_FLOOR_DB) / -METER_FLOOR_DB).clamp(0.0, 1.0) as f64;
    x.powf(1.6)
}

const SCALE_W: f64 = 17.0;
const BAR_W: f64 = 4.0;
const GAP: f64 = 2.0;
const LR_H: f64 = 11.0;

impl Meter {
    pub fn new(channels: usize) -> Self {
        let values = Rc::new(RefCell::new(vec![(METER_FLOOR_DB, METER_FLOOR_DB); channels]));
        let widget = gtk::DrawingArea::new();
        let width = SCALE_W + channels as f64 * BAR_W + (channels as f64 - 1.0) * GAP + 2.0;
        widget.set_content_width(width.ceil() as i32);
        widget.set_vexpand(true);
        widget.add_css_class("meter");
        let v = values.clone();
        widget.set_draw_func(move |_, cr, _w, h| {
            let vals = v.borrow();
            let h = f64::from(h) - LR_H;
            let top = 4.0;
            let span = h - top;
            let y_of = |db: f32| top + span * (1.0 - deflection(db));

            // Scale
            cr.select_font_face("Sans", gtk::cairo::FontSlant::Normal, gtk::cairo::FontWeight::Normal);
            cr.set_font_size(7.5);
            for (db, text) in [(0.0, "0"), (-10.0, "-10"), (-20.0, "-20"), (-30.0, "-30"), (-50.0, "-50")] {
                let y = y_of(db).round() + 0.5;
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.45);
                if let Ok(ext) = cr.text_extents(text) {
                    cr.move_to(SCALE_W - 4.0 - ext.width(), y + 3.0);
                    let _ = cr.show_text(text);
                }
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.35);
                cr.move_to(SCALE_W - 3.0, y);
                cr.line_to(SCALE_W - 0.5, y);
                cr.set_line_width(1.0);
                let _ = cr.stroke();
            }

            for (i, &(level, peak)) in vals.iter().enumerate() {
                let x = SCALE_W + 1.0 + i as f64 * (BAR_W + GAP);
                // Track
                cr.set_source_rgb(0.07, 0.07, 0.07);
                cr.rectangle(x, top, BAR_W, span);
                let _ = cr.fill();
                // Segmented bar
                let d = deflection(level);
                if d > 0.0 {
                    let grad = gtk::cairo::LinearGradient::new(0.0, top + span, 0.0, top);
                    grad.add_color_stop_rgb(0.0, 0.16, 0.66, 0.26);
                    grad.add_color_stop_rgb(deflection(-18.0), 0.30, 0.85, 0.30);
                    grad.add_color_stop_rgb(deflection(-12.0), 0.93, 0.80, 0.18);
                    grad.add_color_stop_rgb(deflection(-4.0), 0.98, 0.45, 0.08);
                    grad.add_color_stop_rgb(1.0, 0.90, 0.10, 0.12);
                    let _ = cr.set_source(&grad);
                    cr.rectangle(x, y_of(level), BAR_W, top + span - y_of(level));
                    let _ = cr.fill();
                    // Segment gaps
                    cr.set_source_rgba(0.07, 0.07, 0.07, 0.9);
                    let mut y = top + span - 3.0;
                    while y > y_of(level) {
                        cr.rectangle(x, y, BAR_W, 1.0);
                        y -= 3.0;
                    }
                    let _ = cr.fill();
                }
                // Peak hold
                let p = deflection(peak);
                if p > 0.01 {
                    if peak >= -0.5 {
                        cr.set_source_rgb(0.95, 0.15, 0.15);
                    } else {
                        cr.set_source_rgba(1.0, 1.0, 1.0, 0.85);
                    }
                    cr.rectangle(x, y_of(peak).max(top), BAR_W, 2.0);
                    let _ = cr.fill();
                }
            }
            // L / R labels
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.45);
            cr.set_font_size(7.5);
            let names: &[&str] = if vals.len() == 2 { &["L", "R"] } else { &[""] };
            for (i, n) in names.iter().enumerate() {
                cr.move_to(SCALE_W + 1.0 + i as f64 * (BAR_W + GAP), h + LR_H - 2.0);
                let _ = cr.show_text(n);
            }
        });
        Self { widget, values }
    }

    /// Set (level, peak) per channel in dBFS and repaint if anything changed.
    pub fn set(&self, vals: &[(f32, f32)]) {
        let mut v = self.values.borrow_mut();
        let changed = v.iter().zip(vals).any(|(a, b)| (a.0 - b.0).abs() > 0.05 || (a.1 - b.1).abs() > 0.05);
        if changed {
            for (a, b) in v.iter_mut().zip(vals) {
                *a = *b;
            }
            drop(v);
            self.widget.queue_draw();
        }
    }
}
