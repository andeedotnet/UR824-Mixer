//! The mixer console: one column per input channel (or linked pair), the DAW
//! and REV-X returns and the master of the selected mix.
//!
//! All columns share the same rows (aligned with size groups) and a row
//! label column on the left, in the style of a hardware console.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use adw::prelude::*;
use gtk::glib;

use super::ctx::{input_slots, Ctx, MeterState, DAW_SLOTS, MASTER_SLOTS, METER_FLOOR_DB};
use super::effects;
use super::graphs::{self, Graph};
use super::knob::Knob;
use super::meter::Meter;
use super::widgets::{bind_toggle, rd, rd_mix, register, wr, wr_mix, Scope};
use ur824_mixer::params::{self, id, InputChannel, InputGroup, Insert, FADER_0DB};

const GREEN: (f64, f64, f64) = (0.30, 0.85, 0.38);
const ORANGE: (f64, f64, f64) = (1.0, 0.55, 0.10);

type Read = Rc<dyn Fn(&Ctx) -> i32>;
type Write = Rc<dyn Fn(&Ctx, i32)>;

/// Rows shared by all columns, top to bottom.
const ROWS: [&str; 11] = ["name", "tally", "input", "fx", "eq", "dyn", "send", "peak", "value", "pan", "buttons"];
/// The fader area is inserted after this row.
const FADER_AFTER: &str = "peak";

/// Size groups that keep every row at the same height in all columns.
pub struct Rows {
    groups: HashMap<&'static str, gtk::SizeGroup>,
    caption: gtk::SizeGroup,
}

impl Rows {
    fn new() -> Rc<Self> {
        let groups = ROWS.iter().map(|k| (*k, gtk::SizeGroup::new(gtk::SizeGroupMode::Vertical))).collect();
        Rc::new(Self { groups, caption: gtk::SizeGroup::new(gtk::SizeGroupMode::Vertical) })
    }
}

/// Builds one console column row by row.
struct Column {
    b: gtk::Box,
    rows: Rc<Rows>,
    filled: HashMap<&'static str, gtk::Box>,
    /// A widget drawn over a run of (empty) rows without changing their height.
    overlay: Option<(&'static [&'static str], gtk::Widget)>,
}

impl Column {
    fn new(rows: &Rc<Rows>, css: &[&str]) -> Self {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.add_css_class("strip");
        for c in css {
            b.add_css_class(c);
        }
        b.set_hexpand(false);
        Self { b, rows: rows.clone(), filled: HashMap::new(), overlay: None }
    }

    /// Put `w` into row `key` (rows may be filled in any order).
    fn set(&mut self, key: &'static str, w: &impl IsA<gtk::Widget>) {
        self.row_box(key).append(w);
    }

    fn row_box(&mut self, key: &'static str) -> gtk::Box {
        self.filled
            .entry(key)
            .or_insert_with(|| {
                let r = gtk::Box::new(gtk::Orientation::Horizontal, 3);
                r.add_css_class("row");
                r.set_halign(gtk::Align::Center);
                r.set_valign(gtk::Align::Center);
                r
            })
            .clone()
    }

    /// Draw `w` over the consecutive rows `keys`.
    fn overlay(&mut self, keys: &'static [&'static str], w: &impl IsA<gtk::Widget>) {
        self.overlay = Some((keys, w.clone().upcast()));
    }

    fn cell(&mut self, key: &'static str) -> gtk::Box {
        let row = self.row_box(key);
        // The cell gets its height from the size group; the row is centred
        // inside it. Setting vexpand explicitly on the cell keeps the row's
        // expansion from spreading to the column.
        let cell = gtk::Box::new(gtk::Orientation::Vertical, 0);
        cell.set_vexpand(false);
        row.set_vexpand(true);
        cell.append(&row);
        self.rows.groups[key].add_widget(&cell);
        cell
    }

    /// Assemble rows in order with the fader area in the middle.
    fn finish(mut self, fader: Option<gtk::Box>) -> gtk::Box {
        let overlay = self.overlay.take();
        for key in ROWS {
            if let Some((keys, w)) = &overlay {
                if keys.contains(&key) {
                    if keys[0] == key {
                        let stack = gtk::Box::new(gtk::Orientation::Vertical, 0);
                        for k in keys.iter() {
                            stack.append(&self.cell(k));
                        }
                        let ov = gtk::Overlay::new();
                        ov.set_child(Some(&stack));
                        w.set_halign(gtk::Align::Center);
                        w.set_valign(gtk::Align::Center);
                        ov.add_overlay(w);
                        self.b.append(&ov);
                    }
                    continue;
                }
            }
            let cell = self.cell(key);
            self.b.append(&cell);
            if key == FADER_AFTER {
                let area = fader.clone().unwrap_or_else(|| gtk::Box::new(gtk::Orientation::Horizontal, 0));
                area.set_vexpand(true);
                self.b.append(&area);
            }
        }
        self.b
    }
}

fn dim_label(text: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.add_css_class("dim");
    l
}

fn value_box() -> gtk::Label {
    let l = gtk::Label::new(Some(""));
    l.add_css_class("value-box");
    l.add_css_class("numeric");
    l
}

fn name_label(text: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.add_css_class("strip-name");
    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
    l
}

/// Knob + value box bound to a parameter.
fn knob_block(ctx: &Rc<Ctx>, scope: Scope, knob: Knob, read: Read, write: Write, fmt: fn(i32) -> String, small: bool) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let vb = value_box();
    if small {
        vb.add_css_class("small");
    }
    b.append(&knob.widget);
    b.append(&vb);
    let c = ctx.clone();
    knob.connect_changed(move |v| {
        if !c.is_suppressed() {
            write(&c, v);
        }
    });
    let c = ctx.clone();
    register(
        ctx,
        scope,
        Box::new(move || {
            let v = read(&c);
            knob.set_value(v);
            vb.set_label(&fmt(v));
        }),
    );
    b
}

/// Vertical fader + meter; returns the fader area and the value box.
fn fader_area(ctx: &Rc<Ctx>, scope: Scope, meter: Option<&Meter>, read: Read, write: Write) -> (gtk::Box, gtk::Label) {
    let scale = gtk::Scale::with_range(gtk::Orientation::Vertical, 0.0, 127.0, 1.0);
    scale.set_inverted(true);
    scale.set_draw_value(false);
    scale.set_vexpand(true);
    scale.add_css_class("fader");

    let gesture = gtk::GestureClick::new();
    gesture.set_propagation_phase(gtk::PropagationPhase::Capture);
    let (c, w) = (ctx.clone(), write.clone());
    gesture.connect_pressed(move |_, n, _, _| {
        if n == 2 {
            w(&c, FADER_0DB);
        }
    });
    scale.add_controller(gesture);

    let c = ctx.clone();
    scale.connect_value_changed(move |s| {
        if !c.is_suppressed() {
            write(&c, s.value().round() as i32);
        }
    });
    let vb = value_box();
    let (c, s, v) = (ctx.clone(), scale.clone(), vb.clone());
    register(
        ctx,
        scope,
        Box::new(move || {
            let val = read(&c);
            s.set_value(f64::from(val));
            v.set_label(&params::fader_label(val));
            s.set_tooltip_text(Some(&format!("{} dB – double click for 0 dB", params::fader_label(val))));
        }),
    );

    let area = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    area.add_css_class("fader-area");
    area.set_halign(gtk::Align::Center);
    area.append(&scale);
    if let Some(m) = meter {
        area.append(&m.widget);
    }
    (area, vb)
}

/// Peak readout above the fader (peak hold of the meter, coloured). It
/// doubles as the clip indicator of the meter `slots`: after an over it stays
/// red until it is clicked.
fn peak_label(ctx: &Rc<Ctx>, scope: Scope, slots: Vec<usize>, source: impl Fn(&MeterState) -> f32 + 'static) -> gtk::Label {
    let l = gtk::Label::new(Some("−∞"));
    l.add_css_class("peak");
    l.add_css_class("off");
    l.add_css_class("numeric");
    let slots: Rc<[usize]> = slots.into();
    let click = gtk::GestureClick::new();
    let (c, s) = (ctx.clone(), slots.clone());
    click.connect_released(move |_, _, _, _| c.meters.borrow_mut().reset_clip(&s));
    l.add_controller(click);
    let last = Cell::new(Instant::now());
    let shown_clip = Cell::new(false);
    let lbl = l.clone();
    let sink = Box::new(move |m: &MeterState| {
        let clip = m.clipped(&slots);
        if clip != shown_clip.replace(clip) {
            if clip {
                lbl.add_css_class("clip");
                lbl.set_tooltip_text(Some("Clipped – click to reset"));
            } else {
                lbl.remove_css_class("clip");
                lbl.set_tooltip_text(None);
            }
        }
        if last.get().elapsed().as_millis() < 150 {
            return;
        }
        last.set(Instant::now());
        let p = source(m);
        let (text, class) = if p <= METER_FLOOR_DB + 0.5 {
            ("−∞".to_string(), "off")
        } else if p >= -6.0 {
            (format!("{p:.2}"), "red")
        } else if p >= -18.0 {
            (format!("{p:.2}"), "yellow")
        } else {
            (format!("{p:.2}"), "green")
        };
        if lbl.label() != text {
            lbl.set_label(&text);
            for c in ["off", "red", "yellow", "green"] {
                lbl.remove_css_class(c);
            }
            lbl.add_css_class(class);
        }
    });
    match scope {
        Scope::Strip => ctx.add_strip_meter(sink),
        Scope::Static => ctx.add_static_meter(sink),
    }
    l
}

/// Coloured bar showing whether a column is live in the selected mix.
fn tally(ctx: &Rc<Ctx>, scope: Scope, state: impl Fn(&Ctx) -> &'static str + 'static) -> gtk::Box {
    let t = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    t.add_css_class("tally");
    let c = ctx.clone();
    let tt = t.clone();
    register(
        ctx,
        scope,
        Box::new(move || {
            let s = state(&c);
            for cls in ["live", "solo", "off"] {
                tt.remove_css_class(cls);
            }
            tt.add_css_class(s);
        }),
    );
    t
}

fn on_button(ctx: &Rc<Ctx>, scope: Scope, read: Read, write: Write) -> gtk::ToggleButton {
    let b = gtk::ToggleButton::with_label("ON");
    b.add_css_class("on-btn");
    b.set_tooltip_text(Some("On in this mix (off = muted)"));
    bind_toggle(ctx, scope, &b, false, read, write);
    b
}

fn solo_button(ctx: &Rc<Ctx>, scope: Scope, read: Read, write: Write) -> gtk::ToggleButton {
    let b = gtk::ToggleButton::new();
    b.set_icon_name("audio-headphones-symbolic");
    b.add_css_class("solo-btn");
    b.add_css_class("circular");
    b.set_tooltip_text(Some("Solo in this mix"));
    bind_toggle(ctx, scope, &b, false, read, write);
    b
}

fn tiny_toggle(label: &str, tooltip: &str) -> gtk::ToggleButton {
    let b = gtk::ToggleButton::with_label(label);
    b.add_css_class("tiny");
    b.set_tooltip_text(Some(tooltip));
    b
}

fn live_state(on: bool, level: i32, solo: bool) -> &'static str {
    if solo {
        "solo"
    } else if on && level > 0 {
        "live"
    } else {
        "off"
    }
}

/// Column for one mono input channel or a linked stereo pair.
fn input_column(ctx: &Rc<Ctx>, rows: &Rc<Rows>, editors: &Rc<effects::Editors>, chans: &[InputChannel], can_link: bool) -> gtk::Box {
    let stereo = chans.len() == 2;
    let ch: Vec<u8> = chans.iter().map(|c| c.ch).collect();
    let ch0 = ch[0];
    let mut col = Column::new(rows, if stereo { &["stereo"] } else { &[] });
    let title = if stereo {
        match chans[0].group {
            InputGroup::Analog => format!("{}/{}", chans[0].short, chans[1].short),
            _ if chans[0].name.starts_with("S/PDIF") => format!("S/PDIF {}", &chans[0].short[..1]),
            _ => format!("{}/{}", chans[0].short, &chans[1].short[1..]),
        }
    } else {
        chans[0].short.clone()
    };
    col.b.set_tooltip_text(Some(&chans.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(" + ")));

    col.set("name", &name_label(&title));
    col.set(
        "tally",
        &tally(ctx, Scope::Strip, move |c| {
            let m = c.mix.get();
            live_state(c.get(params::ch_on(m), ch0) != 0, c.get(params::ch_level(m), ch0), c.get(params::ch_solo(m), ch0) != 0)
        }),
    );

    // Input: +48V, phase, HPF, link
    if chans[0].analog {
        let p48 = gtk::Label::new(Some("48V"));
        p48.add_css_class("badge");
        p48.set_tooltip_text(Some("Phantom power (+48V button on the front panel)"));
        let (c, l, pair) = (ctx.clone(), p48.clone(), ch0 / 2);
        register(
            ctx,
            Scope::Strip,
            Box::new(move || {
                if c.get(id::PHANTOM, pair) != 0 {
                    l.add_css_class("lit");
                } else {
                    l.remove_css_class("lit");
                }
            }),
        );
        col.set("input", &p48);
    }
    let phase = tiny_toggle("Ø", "Invert phase");
    bind_toggle(ctx, Scope::Strip, &phase, false, rd(id::CH_PHASE, ch0), wr(id::CH_PHASE, ch.clone()));
    col.set("input", &phase);
    if chans[0].analog {
        let hpf = tiny_toggle("HPF", "High-pass filter (frequency on the Device page)");
        bind_toggle(ctx, Scope::Strip, &hpf, false, rd(id::CH_HPF, ch0), wr(id::CH_HPF, ch.clone()));
        col.set("input", &hpf);
    }
    if can_link {
        let link = gtk::ToggleButton::new();
        link.set_icon_name("insert-link-symbolic");
        link.add_css_class("tiny");
        link.add_css_class("link-btn");
        link.set_tooltip_text(Some("Stereo link with the neighbouring channel"));
        let first = ch0 - ch0 % 2;
        let pair = wr(id::CH_PAIR, vec![first, first + 1]);
        let write: super::widgets::WriteFn = Rc::new(move |c: &Ctx, v| {
            if v == 0 {
                // Two mono channels: their Channel Strips are no longer coupled.
                effects::unlink_channel_strips(c, &[first, first + 1]);
            }
            pair(c, v);
        });
        bind_toggle(ctx, Scope::Strip, &link, false, rd(id::CH_PAIR, first), write);
        col.set("name", &link);
    }

    // Effect insert + EQ / dynamics thumbnails
    let fx = effects::fx_button(ctx, editors, ch.clone(), &chans.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(" + "));
    col.set("fx", &fx);
    let width = if stereo { 104 } else { 76 };
    let eq = Graph::eq(width, 26, false);
    let dynamics = Graph::dynamics(width, 26, false);
    let (c, e, d) = (ctx.clone(), eq.clone(), dynamics.clone());
    register(
        ctx,
        Scope::Strip,
        Box::new(move || match params::channel_insert(&c.getter(), ch0) {
            Insert::Strip { strip, .. } => {
                e.set_eq(Some(graphs::eq_of(&c, strip - 1)));
                d.set_comp(Some(graphs::comp_of(&c, strip - 1)));
            }
            _ => {
                e.set_eq(None);
                d.set_comp(None);
            }
        }),
    );
    for (g, key) in [(&eq, "eq"), (&dynamics, "dyn")] {
        let click = gtk::GestureClick::new();
        let f = fx.clone();
        click.connect_released(move |_, _, _, _| f.popup());
        g.widget.add_controller(click);
        g.widget.set_tooltip_text(Some("Channel Strip curve – click to open the effect"));
        col.set(key, &g.widget);
    }

    // REV-X send
    let send = Knob::new(0, 127, 0, false, GREEN, 34, ("-∞", "+6"));
    col.set(
        "send",
        &knob_block(
            ctx,
            Scope::Strip,
            send,
            rd(id::CH_FX_SEND_LEVEL, ch0),
            wr(id::CH_FX_SEND_LEVEL, ch.clone()),
            params::fader_label,
            false,
        ),
    );

    // Peak, fader, meter
    let meter = Meter::new(ch.len());
    let (chm, m2) = (ch.clone(), meter.clone());
    ctx.add_strip_meter(Box::new(move |m| {
        let v: Vec<(f32, f32)> = chm.iter().map(|c| m.input(*c)).collect();
        m2.set(&v);
    }));
    let chp = ch.clone();
    let clip_slots = ch.iter().flat_map(|c| input_slots(*c)).collect();
    col.set(
        "peak",
        &peak_label(ctx, Scope::Strip, clip_slots, move |m| chp.iter().map(|c| m.input(*c).1).fold(f32::MIN, f32::max)),
    );
    let (area, value) =
        fader_area(ctx, Scope::Strip, Some(&meter), rd_mix(params::ch_level, ch0), wr_mix(params::ch_level, ch.clone()));
    col.set("value", &value);

    // Pan (each channel of a linked pair keeps its own pan)
    let pans = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    for (i, c) in ch.iter().enumerate() {
        let labels = if !stereo { ("L", "R") } else if i == 0 { ("L", "") } else { ("", "R") };
        let k = Knob::new(-16, 16, 0, true, ORANGE, if stereo { 28 } else { 34 }, labels);
        pans.append(&knob_block(
            ctx,
            Scope::Strip,
            k,
            rd_mix(params::ch_pan, *c),
            wr_mix(params::ch_pan, vec![*c]),
            params::pan_label,
            stereo,
        ));
    }
    col.set("pan", &pans);

    col.set("buttons", &on_button(ctx, Scope::Strip, rd_mix(params::ch_on, ch0), wr_mix(params::ch_on, ch.clone())));
    col.set("buttons", &solo_button(ctx, Scope::Strip, rd_mix(params::ch_solo, ch0), wr_mix(params::ch_solo, ch.clone())));
    col.finish(Some(area))
}

fn daw_column(ctx: &Rc<Ctx>, rows: &Rc<Rows>) -> gtk::Box {
    let mut col = Column::new(rows, &["stereo"]);
    col.b.set_tooltip_text(Some("Playback return of this mix: DAW Out 1/2 feeds Mix 1, 3/4 Mix 2, 5/6 Mix 3, 7/8 Mix 4"));
    col.set("name", &name_label("DAW"));
    col.set(
        "tally",
        &tally(ctx, Scope::Static, |c| {
            let m = c.mix.get();
            live_state(c.get(params::daw_on(m), 0) != 0, c.get(params::daw_level(m), 0), c.get(params::daw_solo(m), 0) != 0)
        }),
    );
    let sub = dim_label("Out 1/2");
    let (c, s) = (ctx.clone(), sub.clone());
    register(
        ctx,
        Scope::Static,
        Box::new(move || {
            let m = c.mix.get();
            s.set_label(&format!("Out {}/{}", 2 * m + 1, 2 * m + 2));
        }),
    );
    col.set("input", &sub);
    let meter = Meter::new(2);
    let m2 = meter.clone();
    ctx.add_static_meter(Box::new(move |m| m2.set(&m.daw())));
    col.set("peak", &peak_label(ctx, Scope::Static, DAW_SLOTS.to_vec(), |m| m.daw()[0].1.max(m.daw()[1].1)));
    let (area, value) =
        fader_area(ctx, Scope::Static, Some(&meter), rd_mix(params::daw_level, 0), wr_mix(params::daw_level, vec![0]));
    col.set("value", &value);
    let k = Knob::new(-16, 16, 0, true, ORANGE, 34, ("L", "R"));
    col.set(
        "pan",
        &knob_block(ctx, Scope::Static, k, rd_mix(params::daw_bal, 0), wr_mix(params::daw_bal, vec![0]), params::pan_label, false),
    );
    col.set("buttons", &on_button(ctx, Scope::Static, rd_mix(params::daw_on, 0), wr_mix(params::daw_on, vec![0])));
    col.set("buttons", &solo_button(ctx, Scope::Static, rd_mix(params::daw_solo, 0), wr_mix(params::daw_solo, vec![0])));
    col.finish(Some(area))
}

fn reverb_column(ctx: &Rc<Ctx>, rows: &Rc<Rows>) -> gtk::Box {
    let mut col = Column::new(rows, &[]);
    col.b.set_tooltip_text(Some("REV-X reverb return in this mix"));
    col.set("name", &name_label("REV-X"));
    col.set(
        "tally",
        &tally(ctx, Scope::Static, |c| {
            let m = c.mix.get();
            live_state(c.get(params::rev_return_on(m), 0) != 0, c.get(params::rev_return_level(m), 0), false)
        }),
    );
    col.set("input", &dim_label("Return"));

    // REV-X on/off where the channels have their FX button
    let on = gtk::ToggleButton::with_label("ON");
    on.add_css_class("tiny");
    on.add_css_class("rev-on");
    on.set_tooltip_text(Some("REV-X on/off"));
    bind_toggle(ctx, Scope::Static, &on, true, rd(id::REV_BYPASS, 0), wr(id::REV_BYPASS, vec![0]));
    col.set("fx", &on);

    // Thumbnails like the channels' EQ / dynamics fields; a click opens all
    // REV-X settings.
    let tail = Graph::reverb_tail(76, 26);
    let band = Graph::reverb_filter(76, 26);
    let (c, t, f) = (ctx.clone(), tail.clone(), band.clone());
    register(
        ctx,
        Scope::Static,
        Box::new(move || {
            let r = graphs::rev_of(&c);
            t.set_rev(Some(r));
            f.set_rev(Some(r));
        }),
    );
    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .propagate_natural_width(true)
        .max_content_height(720)
        .child(&super::reverb::editor(ctx))
        .build();
    let popover = gtk::Popover::new();
    popover.add_css_class("console-popover");
    popover.set_child(Some(&scroller));
    popover.set_parent(&tail.widget);
    let p = popover.clone();
    tail.widget.connect_destroy(move |_| p.unparent());
    ctx.popovers.borrow_mut().insert("reverb".into(), popover.clone());
    for (g, key, tip) in [(&tail, "eq", "Reverb tail"), (&band, "dyn", "Reverb filter band")] {
        let click = gtk::GestureClick::new();
        let p = popover.clone();
        click.connect_released(move |_, _, _, _| p.popup());
        g.widget.add_controller(click);
        g.widget.set_tooltip_text(Some(&format!("{tip} – click for all REV-X settings")));
        g.widget.set_cursor_from_name(Some("pointer"));
        col.set(key, &g.widget);
    }

    // TIME like the channels' REV-X send knob
    let time = Knob::new(0, 69, 23, false, GREEN, 34, ("", ""));
    col.set(
        "send",
        &knob_block(ctx, Scope::Static, time, rd(id::REV_TIME, 0), wr(id::REV_TIME, vec![0]), |v| format!("time {v}"), false),
    );

    let feed = gtk::ToggleButton::with_label("FEED");
    feed.add_css_class("tiny");
    feed.add_css_class("feed-btn");
    feed.set_tooltip_text(Some("This mix feeds the REV-X (one mix at a time)"));
    let c = ctx.clone();
    feed.connect_toggled(move |btn| {
        if c.is_suppressed() {
            return;
        }
        if btn.is_active() {
            c.write(id::PATCH_FX_SEND, 0, c.mix.get() as i32);
        } else {
            c.refresh_all(); // one mix always feeds the reverb
        }
    });
    let (c, f) = (ctx.clone(), feed.clone());
    register(ctx, Scope::Static, Box::new(move || f.set_active(c.get(id::PATCH_FX_SEND, 0) == c.mix.get() as i32)));
    col.set("pan", &feed);
    let (area, value) =
        fader_area(ctx, Scope::Static, None, rd_mix(params::rev_return_level, 0), wr_mix(params::rev_return_level, vec![0]));
    col.set("value", &value);
    col.set("buttons", &on_button(ctx, Scope::Static, rd_mix(params::rev_return_on, 0), wr_mix(params::rev_return_on, vec![0])));
    col.finish(Some(area))
}

/// Line output pairs (0..3) that play mix `m`.
fn lines_of_mix(c: &Ctx, m: usize) -> Vec<usize> {
    (0..4).filter(|&i| c.get(id::PATCH_LINE_OUT_BASE + i as u16, 0) == m as i32).collect()
}

/// Big knob showing the level of the line output(s) the shown mix is
/// routed to: the live position of the OUTPUT LEVEL knob for outputs that
/// follow it (read-only), otherwise the fixed level, which can be set here.
fn output_level_block(ctx: &Rc<Ctx>) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 4);
    b.add_css_class("output-level");
    let title = gtk::Label::new(Some("LINE"));
    title.add_css_class("knob-title");
    let knob = Knob::new(0, 127, 127, false, ORANGE, 60, ("-∞", "0"));
    let value = value_box();
    let badge = gtk::Label::new(Some("KNOB"));
    badge.add_css_class("badge");
    badge.set_tooltip_text(Some("Set by the OUTPUT LEVEL knob on the front panel"));
    b.append(&title);
    b.append(&knob.widget);
    b.append(&value);
    b.append(&badge);
    let c = ctx.clone();
    knob.connect_changed(move |v| {
        if c.is_suppressed() {
            return;
        }
        let mask = c.get(id::SYS_OUTPUT_KNOB, 0);
        for i in lines_of_mix(&c, c.mix.get()) {
            if mask & (1 << i) == 0 {
                c.write(id::SYS_LINE_LEVEL_BASE + i as u16, 0, v);
            }
        }
    });
    let (c, bb) = (ctx.clone(), b.clone());
    register(
        ctx,
        Scope::Static,
        Box::new(move || {
            let b = &bb;
            let lines = lines_of_mix(&c, c.mix.get());
            let Some(&first) = lines.first() else {
                title.set_label("NO LINE OUT");
                knob.widget.set_sensitive(false);
                knob.set_value(0);
                value.set_label("–");
                badge.set_visible(false);
                b.set_tooltip_text(Some("This mix is not routed to a line output (see Outputs)"));
                return;
            };
            let names: Vec<&str> = lines.iter().map(|&i| ["1/2", "3/4", "5/6", "7/8"][i]).collect();
            title.set_label(&format!("LINE {}", names.join(" · ")));
            let follows = c.get(id::SYS_OUTPUT_KNOB, 0) & (1 << first) != 0;
            let v = c.get(id::SYS_LINE_LEVEL_BASE + first as u16, 0);
            knob.set_value(v);
            knob.widget.set_sensitive(!follows);
            value.set_label(&params::db_label(params::line_level_db(v)));
            badge.set_visible(true);
            if follows {
                badge.add_css_class("lit-accent");
            } else {
                badge.remove_css_class("lit-accent");
            }
            badge.set_label(if follows { "KNOB" } else { "FIXED" });
            b.set_tooltip_text(Some(if follows {
                "Live position of the OUTPUT LEVEL knob on the front panel"
            } else {
                "Fixed level of this line output – drag to change"
            }));
        }),
    );
    b
}

fn master_column(ctx: &Rc<Ctx>, rows: &Rc<Rows>) -> gtk::Box {
    let mut col = Column::new(rows, &["stereo", "master"]);
    col.overlay(&["fx", "eq", "dyn", "send"], &output_level_block(ctx));
    col.set("name", &name_label("Master"));
    col.set(
        "tally",
        &tally(ctx, Scope::Static, |c| {
            let m = c.mix.get();
            live_state(c.get(params::master_on(m), 0) != 0, c.get(params::master_level(m), 0), false)
        }),
    );
    let sub = dim_label("Mix 1");
    let (c, s) = (ctx.clone(), sub.clone());
    register(ctx, Scope::Static, Box::new(move || s.set_label(params::MIX_NAMES[c.mix.get()])));
    col.set("input", &sub);
    let meter = Meter::new(2);
    let m2 = meter.clone();
    ctx.add_static_meter(Box::new(move |m| m2.set(&m.master())));
    col.set("peak", &peak_label(ctx, Scope::Static, MASTER_SLOTS.to_vec(), |m| m.master()[0].1.max(m.master()[1].1)));
    let (area, value) =
        fader_area(ctx, Scope::Static, Some(&meter), rd_mix(params::master_level, 0), wr_mix(params::master_level, vec![0]));
    col.set("value", &value);
    let k = Knob::new(-16, 16, 0, true, ORANGE, 34, ("L", "R"));
    col.set(
        "pan",
        &knob_block(ctx, Scope::Static, k, rd_mix(params::master_bal, 0), wr_mix(params::master_bal, vec![0]), params::pan_label, false),
    );
    col.set("buttons", &on_button(ctx, Scope::Static, rd_mix(params::master_on, 0), wr_mix(params::master_on, vec![0])));
    col.finish(Some(area))
}

/// A titled section: caption + horizontal box for columns.
fn section(rows: &Rc<Rows>, title: &str) -> (gtk::Box, gtk::Box) {
    let outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let l = gtk::Label::new(Some(title));
    l.add_css_class("group-label");
    l.set_xalign(0.0);
    rows.caption.add_widget(&l);
    outer.append(&l);
    let inner = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    inner.set_vexpand(true);
    outer.append(&inner);
    (outer, inner)
}

/// Build the input columns for the current digital mode and pairing.
fn build_inputs(ctx: &Rc<Ctx>, rows: &Rc<Rows>, editors: &Rc<effects::Editors>, container: &gtk::Box) {
    ctx.clear_strips();
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
    let chans = params::input_channels(ctx.get(id::SYS_DIGITAL_MODE, 0));
    for (group, title) in
        [(InputGroup::Analog, "ANALOG"), (InputGroup::OpticalA, "OPTICAL A"), (InputGroup::OpticalB, "OPTICAL B")]
    {
        let list: Vec<&InputChannel> = chans.iter().filter(|c| c.group == group).collect();
        if list.is_empty() {
            continue;
        }
        let (outer, inner) = section(rows, title);
        let mut i = 0;
        while i < list.len() {
            let c = list[i];
            let has_partner = c.ch % 2 == 0 && i + 1 < list.len() && list[i + 1].ch == c.ch + 1;
            if has_partner && ctx.get(id::CH_PAIR, c.ch) != 0 {
                inner.append(&input_column(ctx, rows, editors, &[c.clone(), list[i + 1].clone()], true));
                i += 2;
            } else {
                inner.append(&input_column(ctx, rows, editors, &[c.clone()], has_partner));
                i += 1;
            }
        }
        container.append(&outer);
    }
    ctx.refresh_all();
}

/// Phones assignment toggle (lit when PHONES n plays the shown mix).
pub fn phones_button(ctx: &Rc<Ctx>, param: u16, n: u8) -> gtk::ToggleButton {
    let content = adw::ButtonContent::builder().icon_name("audio-headphones-symbolic").label(n.to_string()).build();
    let btn = gtk::ToggleButton::new();
    btn.set_child(Some(&content));
    btn.add_css_class("phones-btn");
    let c = ctx.clone();
    btn.connect_toggled(move |b| {
        if c.is_suppressed() {
            return;
        }
        if b.is_active() {
            c.write(param, 0, c.mix.get() as i32);
        } else {
            c.refresh_all(); // a phones output always plays some mix
        }
    });
    let c = ctx.clone();
    let b = btn.clone();
    register(
        ctx,
        Scope::Static,
        Box::new(move || {
            let assigned = c.get(param, 0).clamp(0, 3);
            b.set_active(assigned == c.mix.get() as i32);
            b.set_tooltip_text(Some(&format!(
                "PHONES {n} plays {} – click to play {} instead",
                params::MIX_NAMES[assigned as usize],
                params::MIX_NAMES[c.mix.get()]
            )));
        }),
    );
    btn
}

pub fn build(ctx: &Rc<Ctx>) -> gtk::Box {
    let rows = Rows::new();
    let page = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    page.add_css_class("console");

    // Inputs panel: row labels + scrollable channel columns
    let inputs_panel = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    inputs_panel.add_css_class("panel");
    inputs_panel.add_css_class("panel-inputs");
    inputs_panel.set_hexpand(true);
    let inputs = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .hexpand(true)
        // Report the full width of all columns so that the window can open
        // wide enough to show every channel.
        .propagate_natural_width(true)
        .child(&inputs)
        .build();
    inputs_panel.append(&scroller);
    page.append(&inputs_panel);

    let (ret_outer, ret) = section(&rows, "RETURNS");
    ret_outer.add_css_class("panel");
    ret_outer.add_css_class("panel-returns");
    ret.append(&daw_column(ctx, &rows));
    ret.append(&reverb_column(ctx, &rows));
    page.append(&ret_outer);

    let (mst_outer, mst) = section(&rows, "MASTER");
    mst_outer.add_css_class("panel");
    mst_outer.add_css_class("panel-master");
    mst.append(&master_column(ctx, &rows));
    page.append(&mst_outer);

    let editors = effects::editors(ctx);
    let c = ctx.clone();
    let container = inputs.clone();
    let (r, e) = (rows.clone(), editors.clone());
    *ctx.on_layout_change.borrow_mut() = Some(Box::new(move || {
        let (c, container, r, e) = (c.clone(), container.clone(), r.clone(), e.clone());
        glib::idle_add_local_once(move || build_inputs(&c, &r, &e, &container));
    }));
    build_inputs(ctx, &rows, &editors, &inputs);
    page
}
