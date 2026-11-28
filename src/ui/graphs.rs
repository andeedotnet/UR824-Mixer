//! EQ response and compressor transfer graphs of a Channel Strip.

use std::cell::RefCell;
use std::f64::consts::PI;
use std::rc::Rc;

use gtk::prelude::*;

use super::analyzer::{SharedView, SpectrumView};
use super::ctx::Ctx;
use ur824_mixer::analyzer::band_center;
use ur824_mixer::fxtables;
use ur824_mixer::params::id;

const FS: f64 = 48_000.0;

/// EQ settings of one strip in physical units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eq {
    pub low: (f64, f64),
    pub mid: (f64, f64, f64),
    pub high: (f64, f64),
    pub total: f64,
    pub enabled: bool,
}

/// REV-X settings needed for the thumbnails (raw device steps).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rev {
    pub kind: i32,
    pub time: i32,
    pub decay: i32,
    pub ini_dly: i32,
    pub hpf: i32,
    pub lpf: i32,
    pub enabled: bool,
}

pub fn rev_of(ctx: &Ctx) -> Rev {
    Rev {
        kind: ctx.get(id::REV_TYPE, 0),
        time: ctx.get(id::REV_TIME, 0),
        decay: ctx.get(id::REV_DECAY, 0),
        ini_dly: ctx.get(id::REV_INI_DLY, 0),
        hpf: ctx.get(id::REV_HPF, 0),
        lpf: ctx.get(id::REV_LPF, 0),
        enabled: ctx.get(id::REV_BYPASS, 0) == 0,
    }
}

/// Approximate REV-X filter frequency of a step: the display tables run
/// from 22 Hz in 1/6-octave steps (exact offsets unverified).
fn rev_filter_hz(step: i32) -> f64 {
    22.0 * 2f64.powf(f64::from(step) / 6.0)
}

/// Compressor settings of one strip (approximate threshold).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Comp {
    pub threshold: f64,
    pub ratio: f64,
    pub knee: f64,
    pub enabled: bool,
}

fn parse_num(s: &str) -> f64 {
    let s = s.trim();
    match s.strip_suffix('k') {
        Some(k) => k.parse::<f64>().unwrap_or(1.0) * 1000.0,
        None => s.parse::<f64>().unwrap_or(f64::INFINITY),
    }
}

fn freq(v: i32) -> f64 {
    fxtables::FREQ.get(v.max(0) as usize).map_or(1000.0, |s| parse_num(s))
}

fn gain(v: i32) -> f64 {
    f64::from(v - 180) / 10.0
}

pub fn eq_of(ctx: &Ctx, s: u8) -> Eq {
    Eq {
        low: (freq(ctx.get(id::FX_EQ_LOW_FREQ, s)), gain(ctx.get(id::FX_EQ_LOW_GAIN, s))),
        mid: (
            freq(ctx.get(id::FX_EQ_MID_FREQ, s)),
            gain(ctx.get(id::FX_EQ_MID_GAIN, s)),
            fxtables::Q.get(ctx.get(id::FX_EQ_MID_Q, s).max(0) as usize).map_or(1.0, |q| parse_num(q)),
        ),
        high: (freq(ctx.get(id::FX_EQ_HIGH_FREQ, s)), gain(ctx.get(id::FX_EQ_HIGH_GAIN, s))),
        total: gain(ctx.get(id::FX_TOTAL_GAIN, s)),
        enabled: ctx.get(id::FX_EQ_BYPASS, s) == 0,
    }
}

pub fn comp_of(ctx: &Ctx, s: u8) -> Comp {
    let drive = f64::from(ctx.get(id::FX_COMP_DRIVE, s)) / 20.0; // 0..10
    let ratio = fxtables::COMP_RATIO.get(ctx.get(id::FX_COMP_RATIO, s).max(0) as usize).map_or(2.0, |r| parse_num(r));
    Comp {
        // The device does not expose a threshold; DRIVE moves it. This mapping
        // is only used for the picture.
        threshold: -4.0 * drive,
        ratio,
        knee: [12.0, 6.0, 0.0][ctx.get(id::FX_COMP_KNEE, s).clamp(0, 2) as usize],
        enabled: ctx.get(id::FX_COMP_BYPASS, s) == 0,
    }
}

/// Biquad coefficients (b0, b1, b2, a0, a1, a2) after the RBJ cookbook.
fn biquad(kind: u8, f0: f64, g: f64, q: f64) -> [f64; 6] {
    let a = 10f64.powf(g / 40.0);
    let w0 = 2.0 * PI * f0.min(FS * 0.49) / FS;
    let (sn, cs) = w0.sin_cos();
    match kind {
        // peaking
        1 => {
            let alpha = sn / (2.0 * q.max(0.1));
            [1.0 + alpha * a, -2.0 * cs, 1.0 - alpha * a, 1.0 + alpha / a, -2.0 * cs, 1.0 - alpha / a]
        }
        // low shelf (S = 1)
        0 => {
            let alpha = sn / 2.0 * 2f64.sqrt();
            let s = 2.0 * a.sqrt() * alpha;
            [
                a * ((a + 1.0) - (a - 1.0) * cs + s),
                2.0 * a * ((a - 1.0) - (a + 1.0) * cs),
                a * ((a + 1.0) - (a - 1.0) * cs - s),
                (a + 1.0) + (a - 1.0) * cs + s,
                -2.0 * ((a - 1.0) + (a + 1.0) * cs),
                (a + 1.0) + (a - 1.0) * cs - s,
            ]
        }
        // high shelf
        _ => {
            let alpha = sn / 2.0 * 2f64.sqrt();
            let s = 2.0 * a.sqrt() * alpha;
            [
                a * ((a + 1.0) + (a - 1.0) * cs + s),
                -2.0 * a * ((a - 1.0) + (a + 1.0) * cs),
                a * ((a + 1.0) + (a - 1.0) * cs - s),
                (a + 1.0) - (a - 1.0) * cs + s,
                2.0 * ((a - 1.0) - (a + 1.0) * cs),
                (a + 1.0) - (a - 1.0) * cs - s,
            ]
        }
    }
}

fn mag_db(c: &[f64; 6], f: f64) -> f64 {
    let w = 2.0 * PI * f / FS;
    let (s1, c1) = w.sin_cos();
    let (s2, c2) = (2.0 * w).sin_cos();
    let (nr, ni) = (c[0] + c[1] * c1 + c[2] * c2, -(c[1] * s1 + c[2] * s2));
    let (dr, di) = (c[3] + c[4] * c1 + c[5] * c2, -(c[4] * s1 + c[5] * s2));
    10.0 * ((nr * nr + ni * ni) / (dr * dr + di * di)).log10()
}

/// Response of the EQ in dB at frequency `f`.
pub fn eq_response(e: &Eq, f: f64) -> f64 {
    let mut db = e.total;
    if e.enabled {
        db += mag_db(&biquad(0, e.low.0, e.low.1, 0.7), f);
        db += mag_db(&biquad(1, e.mid.0, e.mid.1, e.mid.2), f);
        db += mag_db(&biquad(2, e.high.0, e.high.1, 0.7), f);
    }
    db
}

/// Static compressor curve: output level for input level `x` (dB).
pub fn comp_curve(c: &Comp, x: f64) -> f64 {
    if !c.enabled || c.ratio <= 1.0 {
        return x;
    }
    let (t, k) = (c.threshold, c.knee);
    let slope = 1.0 / c.ratio - 1.0;
    if k > 0.0 && (x - t).abs() <= k / 2.0 {
        x + slope * (x - t + k / 2.0).powi(2) / (2.0 * k)
    } else if x > t {
        t + (x - t) / c.ratio
    } else {
        x
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Eq,
    Dyn,
    RevTail,
    RevFilter,
}

/// A small or large graph that shows the EQ or compressor curve of a strip.
#[derive(Clone)]
pub struct Graph {
    pub widget: gtk::DrawingArea,
    eq: Rc<RefCell<Option<Eq>>>,
    comp: Rc<RefCell<Option<Comp>>>,
    rev: Rc<RefCell<Option<Rev>>>,
}

impl Graph {
    fn new(kind: Kind, width: i32, height: i32, detailed: bool, spectrum: Option<SharedView>) -> Self {
        let widget = gtk::DrawingArea::new();
        widget.set_content_width(width);
        widget.set_content_height(height);
        widget.add_css_class("graph");
        let eq: Rc<RefCell<Option<Eq>>> = Rc::new(RefCell::new(None));
        let comp: Rc<RefCell<Option<Comp>>> = Rc::new(RefCell::new(None));
        let rev: Rc<RefCell<Option<Rev>>> = Rc::new(RefCell::new(None));
        let (e, c, r) = (eq.clone(), comp.clone(), rev.clone());
        widget.set_draw_func(move |_, cr, w, h| {
            let (w, h) = (f64::from(w), f64::from(h));
            // Panel (lighter when no Channel Strip is inserted)
            let empty = match kind {
                Kind::Eq => e.borrow().is_none(),
                Kind::Dyn => c.borrow().is_none(),
                Kind::RevTail | Kind::RevFilter => r.borrow().is_none(),
            };
            if empty {
                cr.set_source_rgb(0.15, 0.15, 0.15);
            } else {
                cr.set_source_rgb(0.09, 0.09, 0.09);
            }
            rounded(cr, 0.0, 0.0, w, h, 3.0);
            let _ = cr.fill();
            cr.set_line_width(1.0);
            match kind {
                Kind::Eq => {
                    let view = spectrum.as_ref().map(|s| s.borrow());
                    let view = view.as_ref().and_then(|v| Option::as_ref(v));
                    draw_eq(cr, w, h, e.borrow().as_ref(), detailed, view)
                }
                Kind::Dyn => draw_dyn(cr, w, h, c.borrow().as_ref(), detailed),
                Kind::RevTail => draw_rev_tail(cr, w, h, r.borrow().as_ref()),
                Kind::RevFilter => draw_rev_filter(cr, w, h, r.borrow().as_ref()),
            }
        });
        Self { widget, eq, comp, rev }
    }

    pub fn eq(width: i32, height: i32, detailed: bool) -> Self {
        Self::new(Kind::Eq, width, height, detailed, None)
    }

    /// Detailed EQ graph with the analyzer's spectrum behind the curve.
    pub fn eq_with_spectrum(width: i32, height: i32, spectrum: SharedView) -> Self {
        Self::new(Kind::Eq, width, height, true, Some(spectrum))
    }

    pub fn dynamics(width: i32, height: i32, detailed: bool) -> Self {
        Self::new(Kind::Dyn, width, height, detailed, None)
    }

    pub fn reverb_tail(width: i32, height: i32) -> Self {
        Self::new(Kind::RevTail, width, height, false, None)
    }

    pub fn reverb_filter(width: i32, height: i32) -> Self {
        Self::new(Kind::RevFilter, width, height, false, None)
    }

    pub fn set_rev(&self, r: Option<Rev>) {
        if *self.rev.borrow() != r {
            *self.rev.borrow_mut() = r;
            self.widget.queue_draw();
        }
    }

    pub fn set_eq(&self, e: Option<Eq>) {
        if *self.eq.borrow() != e {
            *self.eq.borrow_mut() = e;
            self.widget.queue_draw();
        }
    }

    pub fn set_comp(&self, c: Option<Comp>) {
        if *self.comp.borrow() != c {
            *self.comp.borrow_mut() = c;
            self.widget.queue_draw();
        }
    }
}

fn rounded(cr: &gtk::cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -PI / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, PI / 2.0);
    cr.arc(x + r, y + h - r, r, PI / 2.0, PI);
    cr.arc(x + r, y + r, r, PI, 1.5 * PI);
    cr.close_path();
}

fn label(cr: &gtk::cairo::Context, x: f64, y: f64, text: &str) {
    cr.set_font_size(9.0);
    cr.move_to(x, y);
    let _ = cr.show_text(text);
}

/// Range of the spectrum scale below 0 dBFS (top edge).
const SPECTRUM_RANGE_DB: f64 = 100.0;
const SPECTRUM: (f64, f64, f64) = (0.80, 0.86, 1.0);

/// Analyzer spectrum (own dBFS scale, labelled at the right edge) and its
/// source label in the top left corner.
fn draw_spectrum(cr: &gtk::cairo::Context, w: f64, h: f64, s: &SpectrumView, fx: impl Fn(f64) -> f64) {
    let (r, g, b) = SPECTRUM;
    let sy = |db: f32| 3.0 + (-f64::from(db) / SPECTRUM_RANGE_DB).clamp(0.0, 1.0) * (h - 3.0);
    if !s.bands.is_empty() {
        let points: Vec<(f64, f64)> = s.bands.iter().enumerate().map(|(i, &db)| (fx(band_center(i)), sy(db))).collect();
        cr.move_to(0.0, h);
        for &(x, y) in &points {
            cr.line_to(x, y);
        }
        cr.line_to(w, h);
        cr.close_path();
        cr.set_source_rgba(r, g, b, 0.13);
        let _ = cr.fill();
        for (i, &(x, y)) in points.iter().enumerate() {
            if i == 0 {
                cr.move_to(x, y);
            } else {
                cr.line_to(x, y);
            }
        }
        cr.set_source_rgba(r, g, b, 0.45);
        cr.set_line_width(1.0);
        let _ = cr.stroke();
        cr.set_source_rgba(r, g, b, 0.30);
        cr.set_font_size(9.0);
        for db in [-30.0f32, -60.0, -90.0] {
            let t = format!("{db}");
            let tw = cr.text_extents(&t).map_or(14.0, |e| e.x_advance());
            cr.move_to(w - 3.0 - tw, sy(db) - 2.0);
            let _ = cr.show_text(&t);
        }
    }
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.45);
    label(cr, 4.0, 11.0, &s.label);
}

fn draw_eq(cr: &gtk::cairo::Context, w: f64, h: f64, e: Option<&Eq>, detailed: bool, spectrum: Option<&SpectrumView>) {
    let range = 18.0;
    let fx = |f: f64| (f / 20.0).log10() / 3.0 * w; // 20 Hz .. 20 kHz
    let gy = |db: f64| h / 2.0 - db / range * (h / 2.0 - 3.0);
    cr.select_font_face("Sans", gtk::cairo::FontSlant::Normal, gtk::cairo::FontWeight::Normal);
    if let Some(s) = spectrum.filter(|_| detailed) {
        draw_spectrum(cr, w, h, s, fx);
    }
    if detailed {
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.07);
        for f in [50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0] {
            cr.move_to(fx(f).round() + 0.5, 0.0);
            cr.line_to(fx(f).round() + 0.5, h);
        }
        for db in [-12.0, -6.0, 6.0, 12.0] {
            cr.move_to(0.0, gy(db).round() + 0.5);
            cr.line_to(w, gy(db).round() + 0.5);
        }
        let _ = cr.stroke();
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.35);
        for (f, t) in [(100.0, "100"), (1000.0, "1k"), (10000.0, "10k")] {
            label(cr, fx(f) + 3.0, h - 4.0, t);
        }
        for (db, t) in [(12.0, "+12"), (-12.0, "-12")] {
            label(cr, 3.0, gy(db) - 2.0, t);
        }
    }
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.12);
    cr.move_to(0.0, gy(0.0).round() + 0.5);
    cr.line_to(w, gy(0.0).round() + 0.5);
    let _ = cr.stroke();

    let Some(e) = e else { return };
    if e.enabled {
        cr.set_source_rgb(0.23, 0.83, 0.88);
    } else {
        cr.set_source_rgba(0.23, 0.83, 0.88, 0.35);
    }
    cr.set_line_width(if detailed { 2.0 } else { 1.5 });
    let n = (w as usize).max(32);
    for i in 0..=n {
        let x = i as f64 / n as f64 * w;
        let f = 20.0 * 10f64.powf(x / w * 3.0);
        let y = gy(eq_response(e, f).clamp(-range, range));
        if i == 0 {
            cr.move_to(x, y);
        } else {
            cr.line_to(x, y);
        }
    }
    let _ = cr.stroke();
}

fn draw_dyn(cr: &gtk::cairo::Context, w: f64, h: f64, c: Option<&Comp>, detailed: bool) {
    let lo = -60.0;
    let px = |db: f64| (db - lo) / -lo * w;
    let py = |db: f64| h - (db - lo) / -lo * h;
    cr.select_font_face("Sans", gtk::cairo::FontSlant::Normal, gtk::cairo::FontWeight::Normal);
    if detailed {
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.07);
        for db in [-50.0, -40.0, -30.0, -20.0, -10.0] {
            cr.move_to(px(db).round() + 0.5, 0.0);
            cr.line_to(px(db).round() + 0.5, h);
            cr.move_to(0.0, py(db).round() + 0.5);
            cr.line_to(w, py(db).round() + 0.5);
        }
        let _ = cr.stroke();
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.35);
        label(cr, 3.0, h - 4.0, "in →");
        label(cr, 3.0, 11.0, "out");
    }
    let Some(c) = c else { return };
    // Threshold marker
    if c.enabled {
        cr.set_source_rgba(0.35, 0.45, 1.0, 0.8);
        cr.move_to(px(c.threshold).round() + 0.5, 0.0);
        cr.line_to(px(c.threshold).round() + 0.5, h);
        let _ = cr.stroke();
    }
    if c.enabled {
        cr.set_source_rgb(0.72, 0.83, 0.20);
    } else {
        cr.set_source_rgba(0.72, 0.83, 0.20, 0.35);
    }
    cr.set_line_width(if detailed { 2.0 } else { 1.5 });
    let n = 60;
    for i in 0..=n {
        let x = lo + f64::from(i) / f64::from(n) * -lo;
        let y = comp_curve(c, x);
        if i == 0 {
            cr.move_to(px(x), py(y));
        } else {
            cr.line_to(px(x), py(y));
        }
    }
    let _ = cr.stroke();
}

const VIOLET: (f64, f64, f64) = (0.66, 0.52, 1.0);

fn rev_color(cr: &gtk::cairo::Context, enabled: bool, alpha: f64) {
    let (r, g, b) = VIOLET;
    cr.set_source_rgba(r, g, b, if enabled { alpha } else { alpha * 0.35 });
}

/// Reverb tail: pre-delay, then a decay whose length follows TIME.
fn draw_rev_tail(cr: &gtk::cairo::Context, w: f64, h: f64, r: Option<&Rev>) {
    let Some(r) = r else { return };
    let pre = f64::from(r.ini_dly.clamp(0, 127)) / 127.0 * w * 0.25;
    let len = (f64::from(r.time.clamp(0, 69)) + 4.0) / 73.0 * (w - pre) * 1.6;
    let top = 3.0;
    let y = |x: f64| {
        if x < pre {
            h
        } else {
            let t = (x - pre) / len;
            top + (h - top) * (1.0 - (-4.0 * t).exp()).min(1.0)
        }
    };
    cr.move_to(0.0, h);
    cr.line_to(pre, h);
    let n = w as usize;
    for i in 0..=n {
        let x = pre + i as f64 / n as f64 * (w - pre);
        cr.line_to(x, y(x));
    }
    cr.line_to(w, h);
    cr.close_path();
    rev_color(cr, r.enabled, 0.25);
    let _ = cr.fill_preserve();
    rev_color(cr, r.enabled, 1.0);
    cr.set_line_width(1.2);
    let _ = cr.stroke();
    cr.select_font_face("Sans", gtk::cairo::FontSlant::Normal, gtk::cairo::FontWeight::Bold);
    cr.set_font_size(8.0);
    cr.set_source_rgba(1.0, 1.0, 1.0, if r.enabled { 0.7 } else { 0.3 });
    cr.move_to(w - 30.0, 10.0);
    let _ = cr.show_text(["HALL", "ROOM", "PLATE"][r.kind.clamp(0, 2) as usize]);
}

/// Reverb input filter band (HPF / LPF, approximate frequencies).
fn draw_rev_filter(cr: &gtk::cairo::Context, w: f64, h: f64, r: Option<&Rev>) {
    let Some(r) = r else { return };
    let (hp, lp) = (rev_filter_hz(r.hpf), rev_filter_hz(r.lpf));
    let fx = |x: f64| 20.0 * 10f64.powf(x / w * 3.0);
    let gy = |db: f64| 3.0 + (-db / 24.0).clamp(0.0, 1.0) * (h - 6.0);
    let n = w as usize;
    cr.move_to(0.0, h);
    for i in 0..=n {
        let x = i as f64 / n as f64 * w;
        let f = fx(x);
        let mag = 1.0 / ((1.0 + (hp / f).powi(4)) * (1.0 + (f / lp).powi(4))).sqrt();
        cr.line_to(x, gy(20.0 * mag.log10()));
    }
    cr.line_to(w, h);
    cr.close_path();
    rev_color(cr, r.enabled, 0.25);
    let _ = cr.fill_preserve();
    rev_color(cr, r.enabled, 1.0);
    cr.set_line_width(1.2);
    let _ = cr.stroke();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_eq_is_flat() {
        let e = Eq { low: (100.0, 0.0), mid: (1000.0, 0.0, 1.0), high: (10000.0, 0.0), total: 0.0, enabled: true };
        for f in [30.0, 300.0, 3000.0, 15000.0] {
            assert!(eq_response(&e, f).abs() < 0.01);
        }
    }

    #[test]
    fn peaking_band_hits_its_gain() {
        let e = Eq { low: (100.0, 0.0), mid: (1000.0, 6.0, 1.0), high: (10000.0, 0.0), total: 0.0, enabled: true };
        assert!((eq_response(&e, 1000.0) - 6.0).abs() < 0.1);
        assert!(eq_response(&e, 20.0).abs() < 0.5);
    }

    #[test]
    fn compressor_curve() {
        let c = Comp { threshold: -20.0, ratio: 4.0, knee: 0.0, enabled: true };
        assert_eq!(comp_curve(&c, -40.0), -40.0);
        assert!((comp_curve(&c, 0.0) - -15.0).abs() < 1e-9);
    }
}
