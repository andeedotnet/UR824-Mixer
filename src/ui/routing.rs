//! Output routing page: a console-style matrix. Every output is one row and
//! is routed with a single click on MIX 1–4 or by picking another source.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;

use super::ctx::Ctx;
use super::knob::Knob;
use super::widgets::{register, Scope};
use ur824_mixer::params::{self, id};

const ORANGE: (f64, f64, f64) = (1.0, 0.55, 0.10);

/// Buttons MIX 1..4 for an output; lit = the output plays that mix.
fn mix_buttons(ctx: &Rc<Ctx>, param: u16, enabled: Rc<dyn Fn(&Ctx) -> bool>) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    for m in 0..params::MIXES {
        let btn = gtk::ToggleButton::with_label(&format!("MIX {}", m + 1));
        btn.add_css_class("route-btn");
        let c = ctx.clone();
        btn.connect_toggled(move |t| {
            if c.is_suppressed() {
                return;
            }
            if t.is_active() {
                c.write(param, 0, m as i32);
            } else {
                c.refresh_all(); // an output always has a source
            }
        });
        let (c, t, en) = (ctx.clone(), btn.clone(), enabled.clone());
        register(
            ctx,
            Scope::Static,
            Box::new(move || {
                t.set_active(c.get(param, 0) == m as i32);
                t.set_sensitive(en(&c));
            }),
        );
        b.append(&btn);
    }
    b
}

/// Drop-down for the non-mix sources (index 4.. of the device list).
fn other_sources(
    ctx: &Rc<Ctx>,
    param: u16,
    sources: impl Fn(&Ctx) -> Vec<String> + 'static,
    enabled: Rc<dyn Fn(&Ctx) -> bool>,
) -> gtk::DropDown {
    let dd = gtk::DropDown::from_strings(&["Other source…"]);
    dd.add_css_class("route-other");
    dd.set_width_request(210);
    let current: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let c = ctx.clone();
    dd.connect_selected_notify(move |d| {
        if c.is_suppressed() {
            return;
        }
        let sel = d.selected();
        if sel != gtk::INVALID_LIST_POSITION && sel > 0 {
            c.write(param, 0, 3 + sel as i32);
        } else {
            // "Other source…" is only a title: show the current routing again.
            c.refresh_all();
        }
    });
    let (c, d, en) = (ctx.clone(), dd.clone(), enabled.clone());
    register(
        ctx,
        Scope::Static,
        Box::new(move || {
            let mut opts = vec!["Other source…".to_string()];
            opts.extend(sources(&c).into_iter().skip(params::MIXES));
            if *current.borrow() != opts {
                let strs: Vec<&str> = opts.iter().map(String::as_str).collect();
                d.set_model(Some(&gtk::StringList::new(&strs)));
                *current.borrow_mut() = opts;
            }
            let v = c.get(param, 0);
            let sel = if v >= params::MIXES as i32 { (v - 3) as u32 } else { 0 };
            if d.selected() != sel {
                d.set_selected(sel);
            }
            if sel > 0 {
                d.add_css_class("active");
            } else {
                d.remove_css_class("active");
            }
            d.set_sensitive(en(&c));
        }),
    );
    dd
}

fn row_label(text: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.set_xalign(0.0);
    l.add_css_class("route-label");
    l
}

fn panel(title: &str, description: &str) -> (gtk::Box, gtk::Grid) {
    let p = gtk::Box::new(gtk::Orientation::Vertical, 6);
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
    let grid = gtk::Grid::new();
    grid.set_row_spacing(6);
    grid.set_column_spacing(12);
    grid.set_margin_top(6);
    p.append(&grid);
    (p, grid)
}

fn always(_: &Ctx) -> bool {
    true
}

pub fn build(ctx: &Rc<Ctx>) -> gtk::ScrolledWindow {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.add_css_class("console");
    content.set_margin_bottom(8);

    // Headphones
    let (p, g) = panel("HEADPHONES", "Each PHONES output on the front panel plays one of the four mixes.");
    for (row, (n, param)) in [(1, id::PATCH_PHONES1), (2, id::PATCH_PHONES2)].into_iter().enumerate() {
        let icon = gtk::Image::from_icon_name("audio-headphones-symbolic");
        icon.add_css_class("route-icon");
        g.attach(&icon, 0, row as i32, 1, 1);
        g.attach(&row_label(&format!("Phones {n}")), 1, row as i32, 1, 1);
        g.attach(&mix_buttons(ctx, param, Rc::new(always)), 2, row as i32, 1, 1);
    }
    content.append(&p);

    // Line outputs
    let (p, g) = panel(
        "LINE OUTPUTS",
        "Rear LINE OUTPUT jacks. Outputs that follow the OUTPUT LEVEL knob are set on the front panel; the others use the fixed level.",
    );
    for (i, name) in params::LINE_OUT_NAMES.iter().enumerate() {
        let r = i as i32;
        let param = id::PATCH_LINE_OUT_BASE + i as u16;
        let icon = gtk::Image::from_icon_name("audio-speakers-symbolic");
        icon.add_css_class("route-icon");
        g.attach(&icon, 0, r, 1, 1);
        g.attach(&row_label(name), 1, r, 1, 1);
        g.attach(&mix_buttons(ctx, param, Rc::new(always)), 2, r, 1, 1);
        g.attach(
            &other_sources(ctx, param, |c| params::line_out_sources(c.get(id::SYS_DIGITAL_MODE, 0)), Rc::new(always)),
            3,
            r,
            1,
            1,
        );

        // Follows the OUTPUT LEVEL knob / fixed level
        let bit = 1 << i;
        let knob_follow = gtk::ToggleButton::with_label("KNOB");
        knob_follow.add_css_class("route-btn");
        knob_follow.set_tooltip_text(Some("Level set by the OUTPUT LEVEL knob on the front panel"));
        let c = ctx.clone();
        knob_follow.connect_toggled(move |t| {
            if !c.is_suppressed() {
                let v = c.get(id::SYS_OUTPUT_KNOB, 0);
                c.write(id::SYS_OUTPUT_KNOB, 0, if t.is_active() { v | bit } else { v & !bit });
            }
        });
        let level_param = id::SYS_LINE_LEVEL_BASE + i as u16;
        let knob = Knob::new(0, 127, 127, false, ORANGE, 26, ("", ""));
        let value = gtk::Label::new(None);
        value.add_css_class("value-box");
        value.add_css_class("small");
        value.add_css_class("numeric");
        let c = ctx.clone();
        knob.connect_changed(move |v| {
            if !c.is_suppressed() {
                c.write(level_param, 0, v);
            }
        });
        let level = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        level.append(&knob.widget);
        level.append(&value);
        let (c, kf, lv) = (ctx.clone(), knob_follow.clone(), level.clone());
        register(
            ctx,
            Scope::Static,
            Box::new(move || {
                let follows = c.get(id::SYS_OUTPUT_KNOB, 0) & bit != 0;
                kf.set_active(follows);
                lv.set_sensitive(!follows);
                let v = c.get(level_param, 0);
                knob.set_value(v);
                value.set_label(&format!(
                    "{} dB{}",
                    params::db_label(params::line_level_db(v)),
                    if follows { " (knob)" } else { "" }
                ));
            }),
        );
        g.attach(&knob_follow, 4, r, 1, 1);
        g.attach(&level, 5, r, 1, 1);
    }
    content.append(&p);

    // Optical outputs
    let (p, g) = panel("OPTICAL OUTPUTS", "OPTICAL OUT A and B. In S/PDIF mode only the first pair of a port carries audio.");
    for i in 0..8usize {
        let r = i as i32;
        let param = id::PATCH_DIGITAL_OUT_BASE + i as u16;
        let icon = gtk::Image::from_icon_name("media-optical-symbolic");
        icon.add_css_class("route-icon");
        g.attach(&icon, 0, r, 1, 1);
        let label = row_label("");
        let (c, l) = (ctx.clone(), label.clone());
        register(
            ctx,
            Scope::Static,
            Box::new(move || {
                let (name, used) = params::optical_out_names(c.get(id::SYS_DIGITAL_MODE, 0))[i].clone();
                l.set_label(&name);
                l.set_sensitive(used);
            }),
        );
        g.attach(&label, 1, r, 1, 1);
        let used: Rc<dyn Fn(&Ctx) -> bool> =
            Rc::new(move |c: &Ctx| params::optical_out_names(c.get(id::SYS_DIGITAL_MODE, 0))[i].1);
        g.attach(&mix_buttons(ctx, param, used.clone()), 2, r, 1, 1);
        g.attach(&other_sources(ctx, param, |_| params::optical_out_sources(), used), 3, r, 1, 1);
    }
    content.append(&p);

    // Loopback
    let (p, g) = panel("LOOPBACK", "Returns Mix 1 to the computer, e.g. for streaming. Turn it off for multitrack recording.");
    let lb = gtk::ToggleButton::with_label("LOOPBACK");
    lb.add_css_class("route-btn");
    lb.set_halign(gtk::Align::Start);
    let c = ctx.clone();
    lb.connect_toggled(move |t| {
        if !c.is_suppressed() {
            c.write(id::PATCH_LOOPBACK, 0, i32::from(t.is_active()));
        }
    });
    let (c, t) = (ctx.clone(), lb.clone());
    register(ctx, Scope::Static, Box::new(move || t.set_active(c.get(id::PATCH_LOOPBACK, 0) != 0)));
    g.attach(&lb, 0, 0, 1, 1);
    content.append(&p);

    let clamp = adw::Clamp::builder().maximum_size(1100).child(&content).build();
    gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&clamp).build()
}
