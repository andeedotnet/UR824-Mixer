//! Small helpers that bind GTK widgets to device parameters.
//!
//! Every helper registers a *refresher* that copies the cached value into the
//! widget, and a change handler that writes user input back to the device.
//! While refreshers run, [`Ctx::is_suppressed`] is true so that programmatic
//! updates are never echoed to the device.

use std::rc::Rc;

use gtk::prelude::*;

use super::ctx::Ctx;

/// Where a refresher is registered.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// Lives as long as the window.
    Static,
    /// Belongs to the rebuildable mixer strips.
    Strip,
}

pub fn register(ctx: &Ctx, scope: Scope, f: Box<dyn Fn()>) {
    match scope {
        Scope::Static => ctx.add_static_refresher(f),
        Scope::Strip => ctx.add_strip_refresher(f),
    }
}

type Read = Rc<dyn Fn(&Ctx) -> i32>;
pub type WriteFn = Rc<dyn Fn(&Ctx, i32)>;

/// Bind a toggle button to a boolean parameter (`active` = `read() != 0`,
/// optionally inverted for "Onf" parameters shown as mute buttons).
pub fn bind_toggle(ctx: &Rc<Ctx>, scope: Scope, btn: &gtk::ToggleButton, invert: bool, read: Read, write: WriteFn) {
    let c = ctx.clone();
    btn.connect_toggled(move |b| {
        if c.is_suppressed() {
            return;
        }
        write(&c, i32::from(b.is_active() != invert));
    });
    let c = ctx.clone();
    let b = btn.clone();
    register(ctx, scope, Box::new(move || b.set_active((read(&c) != 0) != invert)));
}

/// Read helper for a single parameter at a fixed channel.
pub fn rd(id: u16, ch: u8) -> Read {
    Rc::new(move |c: &Ctx| c.get(id, ch))
}

/// Write helper for a single parameter on several (linked) channels.
pub fn wr(id: u16, chans: Vec<u8>) -> WriteFn {
    Rc::new(move |c: &Ctx, v| c.write_ch(id, &chans, v))
}

/// Read helper for a mix-relative parameter (`f(mix)` gives the id).
pub fn rd_mix(f: fn(usize) -> u16, ch: u8) -> Read {
    Rc::new(move |c: &Ctx| c.get(f(c.mix.get()), ch))
}

/// Write helper for a mix-relative parameter.
pub fn wr_mix(f: fn(usize) -> u16, chans: Vec<u8>) -> WriteFn {
    Rc::new(move |c: &Ctx, v| c.write_ch(f(c.mix.get()), &chans, v))
}
