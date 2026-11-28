//! REV-X settings shown in the drop-down of the REV-X column: type, feed,
//! time, returns and the raw advanced parameters, as buttons and knobs.

use std::rc::Rc;

use super::console::{choice_buttons, knob_row, labeled, on_toggle, panel, param_knob, BLUE, GREEN, ORANGE};
use super::ctx::Ctx;
use gtk::prelude::*;
use ur824_mixer::params::{self, id};

pub fn editor(ctx: &Rc<Ctx>) -> gtk::Box {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.add_css_class("console");

    let p = panel("REV-X", "Yamaha REV-X reverb. One mix feeds it; its return can be added to every mix.");
    p.append(&labeled(
        "Reverb",
        &on_toggle(ctx, "ON", |c| c.get(id::REV_BYPASS, 0) == 0, |c, on| c.write(id::REV_BYPASS, 0, i32::from(!on))),
    ));
    p.append(&labeled(
        "Type",
        &choice_buttons(ctx, &params::REVERB_TYPES, |c| c.get(id::REV_TYPE, 0), |c, v| c.write(id::REV_TYPE, 0, v)),
    ));
    p.append(&labeled(
        "Fed by",
        &choice_buttons(ctx, &params::MIX_NAMES, |c| c.get(id::PATCH_FX_SEND, 0), |c, v| c.write(id::PATCH_FX_SEND, 0, v)),
    ));
    let k = knob_row();
    k.append(&param_knob(ctx, "TIME", id::REV_TIME, ORANGE, false, |v| format!("step {v}")));
    k.append(&param_knob(ctx, "ROOM SIZE", id::REV_ROOM_SIZE, ORANGE, false, |v| v.to_string()));
    k.append(&param_knob(ctx, "DECAY", id::REV_DECAY, ORANGE, false, |v| v.to_string()));
    k.append(&param_knob(ctx, "DIFFUSION", id::REV_DIFF, ORANGE, false, |v| v.to_string()));
    k.append(&param_knob(ctx, "INIT. DELAY", id::REV_INI_DLY, ORANGE, false, |v| v.to_string()));
    p.append(&k);
    let k = knob_row();
    k.append(&param_knob(ctx, "HPF", id::REV_HPF, BLUE, false, |v| v.to_string()));
    k.append(&param_knob(ctx, "LPF", id::REV_LPF, BLUE, false, |v| v.to_string()));
    k.append(&param_knob(ctx, "HIGH RATIO", id::REV_HIGH_RATIO, BLUE, false, |v| v.to_string()));
    k.append(&param_knob(ctx, "LOW RATIO", id::REV_LOW_RATIO, BLUE, false, |v| v.to_string()));
    k.append(&param_knob(ctx, "LOW FREQ", id::REV_LOW_FREQ, BLUE, false, |v| v.to_string()));
    k.append(&param_knob(ctx, "BALANCE", id::REV_BAL, BLUE, false, |v| v.to_string()));
    p.append(&k);
    let note = gtk::Label::new(Some(
        "Time: Hall 0.103–31 s, Room 0.152–45.3 s, Plate 0.176–52 s (linked to room size). The other values are raw device steps.",
    ));
    note.add_css_class("dim");
    note.set_xalign(0.0);
    note.set_wrap(true);
    p.append(&note);
    content.append(&p);

    let p = panel("RETURN LEVEL", "Level of the reverb return in each mix.");
    let row = knob_row();
    for m in 0..params::MIXES {
        let (lvl, on) = (params::rev_return_level(m), params::rev_return_on(m));
        let cell = param_knob(ctx, params::MIX_NAMES[m], lvl, GREEN, false, params::fader_label);
        cell.append(&on_toggle(ctx, "ON", move |c| c.get(on, 0) != 0, move |c, v| c.write(on, 0, i32::from(v))));
        row.append(&cell);
    }
    p.append(&row);
    content.append(&p);

    let p = panel("DAW FX BUS", "DAW Out 9/10 is a send from the computer straight into the REV-X.");
    let row = knob_row();
    let send = param_knob(ctx, "SEND", id::DAW_FX_LEVEL, GREEN, false, params::fader_label);
    send.append(&on_toggle(ctx, "ON", |c| c.get(id::DAW_FX_ON, 0) != 0, |c, v| c.write(id::DAW_FX_ON, 0, i32::from(v))));
    row.append(&send);
    row.append(&param_knob(ctx, "BALANCE", id::DAW_FX_BAL, ORANGE, true, params::pan_label));
    p.append(&row);
    content.append(&p);
    content
}
