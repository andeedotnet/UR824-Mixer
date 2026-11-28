//! DSP effects: the per-channel effect dialog (a popover on the FX button of
//! every input column) with the Channel Strip and Guitar Amp Classics
//! editors built into it.

use std::rc::Rc;

use adw::prelude::*;

use super::analyzer::AnalyzerUi;
use super::ctx::Ctx;
use super::console::{
    choice_buttons, choice_buttons_in, choice_dropdown, knob_cell, knob_row, labeled, live_label, on_toggle, panel,
    param_knob, BLUE, CYAN, GREEN, ORANGE, YELLOW,
};
use super::widgets::{register, Scope};
use ur824_mixer::params::{self, id, Insert};

/// Channel names for messages (e.g. "Analog 3").
fn channel_name(ctx: &Ctx, ch: u8) -> String {
    params::input_channels(ctx.get(id::SYS_DIGITAL_MODE, 0))
        .into_iter()
        .find(|c| c.ch == ch)
        .map(|c| c.name)
        .unwrap_or_else(|| format!("channel {}", ch + 1))
}

/// Remove every insert from the given channels.
fn clear_inserts(ctx: &Ctx, chans: &[u8]) {
    // Unlink the Channel Strips the channels used, so that a strip that is
    // later given to another channel is not still coupled to its partner.
    unlink_channel_strips(ctx, chans);
    for &c in chans {
        for p in [id::CH_FX_INS_PRE, id::CH_FX_INS_POST, id::CH_GTR_INS_PRE, id::CH_GTR_INS_POST] {
            if ctx.get(p, c) != 0 {
                ctx.write(p, c, 0);
            }
        }
    }
}

/// Unlink the Channel Strips used by `chans` (and their partners).
pub fn unlink_channel_strips(ctx: &Ctx, chans: &[u8]) {
    for &c in chans {
        if let Insert::Strip { strip, .. } = params::channel_insert(&ctx.getter(), c) {
            unlink_strip_pair(ctx, strip - 1);
        }
    }
}

/// Clear the stereo link flag of strip `s` (0-based) and of its partner.
fn unlink_strip_pair(ctx: &Ctx, s: u8) {
    for t in [s, s ^ 1] {
        if ctx.get(id::FX_STEREO_LINK, t) != 0 {
            ctx.write(id::FX_STEREO_LINK, t, 0);
        }
    }
}

/// Insert Channel Strips on `chans` (one per channel, a linked pair for stereo).
fn insert_strips(ctx: &Ctx, chans: &[u8], ins: bool) -> bool {
    let get = ctx.getter();
    let used = params::used_strips(&get, chans);
    let Some(strips) = params::allocate_strips(used, chans.len() == 2) else {
        ctx.message(if chans.len() == 2 {
            "No free Channel Strip pair (a stereo channel needs 1/2, 3/4, 5/6 or 7/8)"
        } else {
            "All eight Channel Strips are in use"
        });
        return false;
    };
    clear_inserts(ctx, chans);
    let (param, other) = if ins { (id::CH_FX_INS_PRE, id::CH_FX_INS_POST) } else { (id::CH_FX_INS_POST, id::CH_FX_INS_PRE) };
    for (&c, &s) in chans.iter().zip(&strips) {
        ctx.write(other, c, 0);
        ctx.write(param, c, i32::from(s));
        if chans.len() == 2 {
            ctx.write(id::FX_STEREO_LINK, s - 1, 1);
        } else {
            // A free strip's partner is free or used by a mono channel.
            unlink_strip_pair(ctx, s - 1);
        }
    }
    true
}

/// Insert the Guitar Amp on a mono channel.
fn insert_amp(ctx: &Ctx, chans: &[u8], ins: bool) -> bool {
    if chans.len() != 1 {
        ctx.message("Guitar Amp Classics can only be used on a mono channel");
        return false;
    }
    if let Some(user) = params::amp_user(&ctx.getter(), chans) {
        ctx.message(&format!("Guitar Amp Classics is already used on {}", channel_name(ctx, user)));
        return false;
    }
    clear_inserts(ctx, chans);
    ctx.write(if ins { id::CH_GTR_INS_PRE } else { id::CH_GTR_INS_POST }, chans[0], 1);
    true
}

/// Move the current insert of `chans` to INS.FX (`ins`) or MON.FX.
fn set_location(ctx: &Ctx, chans: &[u8], ins: bool) {
    for &c in chans {
        match params::channel_insert(&ctx.getter(), c) {
            Insert::Strip { strip, ins: cur } if cur != ins => {
                let (from, to) =
                    if ins { (id::CH_FX_INS_POST, id::CH_FX_INS_PRE) } else { (id::CH_FX_INS_PRE, id::CH_FX_INS_POST) };
                ctx.write(from, c, 0);
                ctx.write(to, c, i32::from(strip));
            }
            Insert::Amp { ins: cur } if cur != ins => {
                let (from, to) =
                    if ins { (id::CH_GTR_INS_POST, id::CH_GTR_INS_PRE) } else { (id::CH_GTR_INS_PRE, id::CH_GTR_INS_POST) };
                ctx.write(from, c, 0);
                ctx.write(to, c, 1);
            }
            _ => {}
        }
    }
}

/// The editors of the eight Channel Strips and of the Guitar Amp. They are
/// built once and moved into the effect dialog of whichever channel opens.
pub struct Editors {
    strips: Vec<gtk::Box>,
    amp: gtk::Box,
    /// Spectrum behind the EQ curve, for the channel whose dialog is open.
    analyzer: Rc<AnalyzerUi>,
}

pub fn editors(ctx: &Rc<Ctx>) -> Rc<Editors> {
    let analyzer = AnalyzerUi::new(ctx);
    Rc::new(Editors {
        strips: (0..params::CHANNEL_STRIPS).map(|s| strip_editor(ctx, s, &analyzer)).collect(),
        amp: amp_editor(ctx),
        analyzer,
    })
}

impl Editors {
    fn for_insert(&self, ins: Insert) -> Option<&gtk::Box> {
        match ins {
            Insert::Strip { strip, .. } => self.strips.get(usize::from(strip - 1)),
            Insert::Amp { .. } => Some(&self.amp),
            Insert::None => None,
        }
    }
}

/// Show the editor for `ins` in `slot` (moving it from another dialog).
fn place_editor(slot: &gtk::Box, editors: &Editors, ins: Insert) {
    let wanted = editors.for_insert(ins);
    // Remove whatever else is in the slot.
    let mut child = slot.first_child();
    while let Some(c) = child {
        child = c.next_sibling();
        if wanted.map(|w| w.upcast_ref::<gtk::Widget>()) != Some(&c) {
            slot.remove(&c);
        }
    }
    if let Some(w) = wanted {
        if w.parent().as_ref() != Some(slot.upcast_ref()) {
            if let Some(p) = w.parent().and_downcast::<gtk::Box>() {
                p.remove(w);
            }
            slot.append(w);
        }
    }
    let placeholder = slot.first_child().is_none();
    slot.set_visible(!placeholder);
}

/// FX button of an input column. Its popover holds the effect type, the
/// insert position and the editor of the inserted effect.
pub fn fx_button(ctx: &Rc<Ctx>, editors: &Rc<Editors>, chans: Vec<u8>, title: &str) -> gtk::MenuButton {
    let btn = gtk::MenuButton::new();
    btn.add_css_class("tiny");
    btn.add_css_class("fx");
    btn.set_always_show_arrow(false);
    btn.set_child(Some(&gtk::Label::new(Some("FX"))));

    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.add_css_class("console");
    let head = panel(&format!("EFFECT · {}", title.to_uppercase()), "");
    let ch = chans.clone();
    head.append(&labeled(
        "Effect",
        &choice_buttons_in(
            ctx,
            Scope::Strip,
            &["No effect", "Channel Strip", "Guitar Amp"],
            move |c| match params::channel_insert(&c.getter(), ch[0]) {
                Insert::None => 0,
                Insert::Strip { .. } => 1,
                Insert::Amp { .. } => 2,
            },
            {
                let ch = chans.clone();
                move |c, v| {
                    let ins = params::channel_insert(&c.getter(), ch[0]).is_ins();
                    let ok = match v {
                        1 => insert_strips(c, &ch, ins),
                        2 => insert_amp(c, &ch, ins),
                        _ => {
                            clear_inserts(c, &ch);
                            true
                        }
                    };
                    if !ok {
                        c.refresh_all();
                    }
                }
            },
        ),
    ));
    let ch = chans.clone();
    let position = choice_buttons_in(
        ctx,
        Scope::Strip,
        &["INS.FX", "MON.FX"],
        move |c| if params::channel_insert(&c.getter(), ch[0]).is_ins() { 0 } else { 1 },
        {
            let ch = chans.clone();
            move |c, v| set_location(c, &ch, v == 0)
        },
    );
    position.set_tooltip_text(Some("INS.FX: recorded and monitored · MON.FX: monitor only"));
    head.append(&labeled("Position", &position));
    content.append(&head);

    let slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.append(&slot);

    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .propagate_natural_width(true)
        .max_content_height(720)
        .child(&content)
        .build();
    let popover = gtk::Popover::new();
    popover.add_css_class("console-popover");
    popover.set_child(Some(&scroller));
    btn.set_popover(Some(&popover));
    ctx.popovers.borrow_mut().insert(format!("fx{}", chans[0]), popover.clone());

    let (c, e, sl, ch) = (ctx.clone(), editors.clone(), slot.clone(), chans.clone());
    popover.connect_show(move |_| place_editor(&sl, &e, params::channel_insert(&c.getter(), ch[0])));
    // Record this channel for the analyzer only while its dialog is on screen
    // (unmap also covers a dialog destroyed while open).
    let (e, ch) = (editors.clone(), chans.clone());
    popover.connect_map(move |_| e.analyzer.open(&ch));
    let (e, ch) = (editors.clone(), chans.clone());
    popover.connect_unmap(move |_| e.analyzer.close(&ch));

    // Refresh from the device state
    let (c, b, e, pop) = (ctx.clone(), btn.clone(), editors.clone(), popover.clone());
    register(
        ctx,
        Scope::Strip,
        Box::new(move || {
            let get = c.getter();
            let cur = params::channel_insert(&get, chans[0]);
            position.set_sensitive(cur != Insert::None);
            if pop.is_visible() {
                place_editor(&slot, &e, cur);
            }
            for cls in ["fx-ins", "fx-mon"] {
                b.remove_css_class(cls);
            }
            match cur {
                Insert::None => {}
                i if i.is_ins() => b.add_css_class("fx-ins"),
                _ => b.add_css_class("fx-mon"),
            }
            b.set_tooltip_text(Some(&match cur {
                Insert::None => "No effect inserted – click to add one".to_string(),
                Insert::Strip { strip, ins } => format!(
                    "Channel Strip {strip} as {} – click to edit",
                    if ins { "INS.FX (recorded and monitored)" } else { "MON.FX (monitor only)" }
                ),
                Insert::Amp { ins } => format!(
                    "Guitar Amp Classics as {} – click to edit",
                    if ins { "INS.FX (recorded and monitored)" } else { "MON.FX (monitor only)" }
                ),
            }));
        }),
    );
    btn
}

// ---------------------------------------------------------------------------
// Editors

/// Text describing where a strip (0..7) / the amp (None) is inserted.
fn usage_text(ctx: &Ctx, target: Option<u8>) -> String {
    let get = ctx.getter();
    let mut users = Vec::new();
    for ch in 0..params::INPUT_CHANNELS {
        let ins = params::channel_insert(&get, ch);
        let hit = match (ins, target) {
            (Insert::Strip { strip, .. }, Some(t)) => strip == t + 1,
            (Insert::Amp { .. }, None) => true,
            _ => false,
        };
        if hit {
            users.push(format!("{} · {}", channel_name(ctx, ch), if ins.is_ins() { "INS.FX" } else { "MON.FX" }));
        }
    }
    if users.is_empty() {
        "Not inserted on any channel – choose it with the FX button of a mixer channel".into()
    } else {
        format!("Inserted on {}", users.join(", "))
    }
}

/// Channels a strip edit is written to: the strip and, if stereo linked,
/// its pair partner.
fn strip_targets(ctx: &Ctx, s: u8) -> Vec<u8> {
    // Only a pair whose flags are both set is linked (a stale flag on one
    // strip must not make edits leak into another channel's strip).
    if ctx.get(id::FX_STEREO_LINK, s) != 0 && ctx.get(id::FX_STEREO_LINK, s ^ 1) != 0 {
        vec![s, s ^ 1]
    } else {
        vec![s]
    }
}

/// Knob cell for a Channel Strip parameter (written to linked partners too).
fn strip_knob(ctx: &Rc<Ctx>, s: u8, title: &str, pid: u16, color: (f64, f64, f64), bipolar: bool, fmt: fn(i32) -> String) -> gtk::Box {
    let info = params::info(pid).expect("known parameter");
    knob_cell(
        ctx,
        title,
        (info.min, info.max, info.default),
        color,
        bipolar,
        move |c| c.get(pid, s),
        move |c, v| {
            for t in strip_targets(c, s) {
                c.write(pid, t, v);
            }
        },
        fmt,
    )
}

fn strip_switch(ctx: &Rc<Ctx>, s: u8, label: &str, bypass_pid: u16) -> gtk::ToggleButton {
    on_toggle(
        ctx,
        label,
        move |c| c.get(bypass_pid, s) == 0,
        move |c, on| {
            for t in strip_targets(c, s) {
                c.write(bypass_pid, t, i32::from(!on));
            }
        },
    )
}

fn strip_editor(ctx: &Rc<Ctx>, s: u8, analyzer: &Rc<AnalyzerUi>) -> gtk::Box {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);

    // Status, curves, morph and total gain
    let p = panel(&format!("CHANNEL STRIP {}", s + 1), "");
    p.append(&live_label(ctx, "dim", move |c| {
        let mut t = usage_text(c, Some(s));
        if c.get(id::FX_STEREO_LINK, s) != 0 {
            t.push_str(&format!(" – stereo linked with Channel Strip {}", (s ^ 1) + 1));
        }
        t
    }));
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    top.set_margin_top(4);
    let eq = super::graphs::Graph::eq_with_spectrum(420, 128, analyzer.view.clone());
    analyzer.add_graph(&eq.widget);
    let eq_box = gtk::Overlay::new();
    eq_box.set_child(Some(&eq.widget));
    let toggle = analyzer.toggle();
    toggle.set_halign(gtk::Align::End);
    toggle.set_valign(gtk::Align::Start);
    eq_box.add_overlay(&toggle);
    let dynamics = super::graphs::Graph::dynamics(128, 128, true);
    eq_box.set_valign(gtk::Align::Start);
    dynamics.widget.set_valign(gtk::Align::Start);
    top.append(&eq_box);
    top.append(&dynamics.widget);
    let c = ctx.clone();
    register(
        ctx,
        Scope::Static,
        Box::new(move || {
            eq.set_eq(Some(super::graphs::eq_of(&c, s)));
            dynamics.set_comp(Some(super::graphs::comp_of(&c, s)));
        }),
    );
    let morph = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    morph.set_valign(gtk::Align::Start);
    morph.append(&strip_knob(ctx, s, "MORPH", id::FX_MORPH, ORANGE, false, params::morph_label));
    morph.append(&strip_knob(ctx, s, "TOTAL GAIN", id::FX_TOTAL_GAIN, ORANGE, true, params::gain_label));
    top.append(&morph);
    p.append(&top);
    content.append(&p);

    // Compressor
    let p = panel("COMPRESSOR", "");
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.append(&strip_switch(ctx, s, "ON", id::FX_COMP_BYPASS));
    row.append(&choice_buttons(
        ctx,
        &params::KNEE,
        move |c| c.get(id::FX_COMP_KNEE, s),
        move |c, v| {
            for t in strip_targets(c, s) {
                c.write(id::FX_COMP_KNEE, t, v);
            }
        },
    ));
    p.append(&row);
    let k = knob_row();
    k.append(&strip_knob(ctx, s, "DRIVE", id::FX_COMP_DRIVE, YELLOW, false, params::drive_label));
    k.append(&strip_knob(ctx, s, "ATTACK", id::FX_COMP_ATTACK, YELLOW, false, params::attack_label));
    k.append(&strip_knob(ctx, s, "RELEASE", id::FX_COMP_RELEASE, YELLOW, false, params::release_label));
    k.append(&strip_knob(ctx, s, "RATIO", id::FX_COMP_RATIO, YELLOW, false, params::ratio_label));
    k.append(&strip_knob(ctx, s, "SC FREQ", id::FX_COMP_SC_FREQ, BLUE, false, params::freq_label));
    k.append(&strip_knob(ctx, s, "SC GAIN", id::FX_COMP_SC_GAIN, BLUE, true, params::gain_label));
    k.append(&strip_knob(ctx, s, "SC Q", id::FX_COMP_SC_Q, BLUE, false, params::q_label));
    p.append(&k);
    content.append(&p);

    // Equalizer
    let p = panel("EQUALIZER", "");
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.append(&strip_switch(ctx, s, "ON", id::FX_EQ_BYPASS));
    p.append(&row);
    let k = knob_row();
    k.append(&strip_knob(ctx, s, "LOW F", id::FX_EQ_LOW_FREQ, CYAN, false, params::freq_label));
    k.append(&strip_knob(ctx, s, "LOW G", id::FX_EQ_LOW_GAIN, CYAN, true, params::gain_label));
    k.append(&strip_knob(ctx, s, "MID F", id::FX_EQ_MID_FREQ, CYAN, false, params::freq_label));
    k.append(&strip_knob(ctx, s, "MID G", id::FX_EQ_MID_GAIN, CYAN, true, params::gain_label));
    k.append(&strip_knob(ctx, s, "MID Q", id::FX_EQ_MID_Q, CYAN, false, params::q_label));
    k.append(&strip_knob(ctx, s, "HIGH F", id::FX_EQ_HIGH_FREQ, CYAN, false, params::freq_label));
    k.append(&strip_knob(ctx, s, "HIGH G", id::FX_EQ_HIGH_GAIN, CYAN, true, params::gain_label));
    p.append(&k);
    content.append(&p);
    content
}

/// One control of a guitar amp model.
enum AmpCtl {
    Knob(&'static str, u16),
    Output(u16),
    Choice(&'static str, u16, &'static [&'static str]),
}

fn amp_model_controls(model: usize) -> Vec<AmpCtl> {
    use AmpCtl::*;
    match model {
        0 => vec![
            Knob("VOLUME", 147),
            Knob("DISTORTION", 148),
            Knob("BLEND", 146),
            Knob("BASS", 149),
            Knob("MIDDLE", 150),
            Knob("TREBLE", 151),
            Knob("HIGH TREBLE", 152),
            Knob("SPEED", 160),
            Knob("DEPTH", 161),
            Output(154),
            Choice("Modulation", 159, &params::CLEAN_MODULATION),
            Choice("Speaker", 156, &params::SPEAKERS),
            Choice("Mic position", 158, &params::MIC_POSITIONS),
        ],
        1 => vec![
            Knob("VOLUME", 165),
            Knob("BASS", 167),
            Knob("MIDDLE", 168),
            Knob("TREBLE", 169),
            Knob("PRESENCE", 170),
            Output(172),
            Choice("Amp type", 164, &params::CRUNCH_TYPES),
            Choice("Speaker", 174, &params::SPEAKERS),
            Choice("Mic position", 176, &params::MIC_POSITIONS),
        ],
        2 => vec![
            Knob("PRE-AMP", 183),
            Knob("MASTER", 189),
            Knob("BASS", 185),
            Knob("MIDDLE", 186),
            Knob("TREBLE", 187),
            Knob("PRESENCE", 188),
            Output(190),
            Choice("Sensitivity", 182, &params::LEAD_SENSITIVITY),
            Choice("Speaker", 192, &params::SPEAKERS),
            Choice("Mic position", 194, &params::MIC_POSITIONS),
        ],
        _ => vec![
            Knob("GAIN", 201),
            Knob("MASTER", 207),
            Knob("BASS", 203),
            Knob("MIDDLE", 204),
            Knob("TREBLE", 205),
            Knob("PRESENCE", 206),
            Output(208),
            Choice("Amp type", 200, &params::DRIVE_TYPES),
            Choice("Speaker", 210, &params::SPEAKERS),
            Choice("Mic position", 212, &params::MIC_POSITIONS),
        ],
    }
}

fn amp_editor(ctx: &Rc<Ctx>) -> gtk::Box {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);

    let p = panel("GUITAR AMP CLASSICS", "");
    p.append(&live_label(ctx, "dim", |c| usage_text(c, None)));
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.append(&on_toggle(ctx, "ON", |c| c.get(id::GTR_BYPASS, 0) == 0, |c, on| c.write(id::GTR_BYPASS, 0, i32::from(!on))));
    row.append(&choice_buttons(ctx, &params::AMP_MODELS, |c| c.get(id::GTR_TYPE, 0), |c, v| c.write(id::GTR_TYPE, 0, v)));
    p.append(&row);
    content.append(&p);

    for (m, name) in params::AMP_MODELS.iter().enumerate() {
        let p = panel(&name.to_uppercase(), "");
        let knobs = knob_row();
        for ctl in amp_model_controls(m) {
            match ctl {
                AmpCtl::Knob(title, pid) => knobs.append(&param_knob(ctx, title, pid, ORANGE, false, params::amp_knob_label)),
                AmpCtl::Output(pid) => knobs.append(&param_knob(ctx, "OUTPUT", pid, GREEN, false, params::amp_output_label)),
                AmpCtl::Choice(title, pid, opts) => {
                    let w: gtk::Widget = if opts.len() > 4 {
                        choice_dropdown(ctx, opts, move |c| c.get(pid, 0), move |c, v| c.write(pid, 0, v)).upcast()
                    } else {
                        choice_buttons(ctx, opts, move |c| c.get(pid, 0), move |c, v| c.write(pid, 0, v)).upcast()
                    };
                    p.append(&labeled(title, &w));
                }
            }
        }
        p.append(&knobs);
        let c = ctx.clone();
        let pp = p.clone();
        register(ctx, Scope::Static, Box::new(move || pp.set_visible(c.get(id::GTR_TYPE, 0) == m as i32)));
        content.append(&p);
    }
    content
}
