//! Preference-style pages: output routing, REV-X reverb and device settings.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;

use super::ctx::Ctx;
use super::widgets::{register, Scope};
use ur824_mixer::params::{self, id};
use ur824_mixer::pipewire as pw;

/// A combo row bound to an enumerated parameter. `options` is re-evaluated on
/// every refresh so that labels can follow e.g. the digital mode.
pub(super) fn combo_row(
    ctx: &Rc<Ctx>,
    title: &str,
    subtitle: Option<&str>,
    options: impl Fn(&Ctx) -> Vec<String> + 'static,
    read: impl Fn(&Ctx) -> i32 + 'static,
    write: impl Fn(&Ctx, i32) + 'static,
) -> adw::ComboRow {
    let row = adw::ComboRow::builder().title(title).build();
    if let Some(s) = subtitle {
        row.set_subtitle(s);
    }
    let current: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let c = ctx.clone();
    row.connect_selected_notify(move |r| {
        if c.is_suppressed() || r.selected() == gtk::INVALID_LIST_POSITION {
            return;
        }
        write(&c, r.selected() as i32);
    });
    let c = ctx.clone();
    let r = row.clone();
    register(
        ctx,
        Scope::Static,
        Box::new(move || {
            let opts = options(&c);
            if *current.borrow() != opts {
                let strs: Vec<&str> = opts.iter().map(String::as_str).collect();
                r.set_model(Some(&gtk::StringList::new(&strs)));
                *current.borrow_mut() = opts;
            }
            let v = read(&c).max(0) as u32;
            if r.selected() != v {
                r.set_selected(v);
            }
        }),
    );
    row
}

pub(super) fn page(title: &str, icon: &str) -> adw::PreferencesPage {
    adw::PreferencesPage::builder().title(title).icon_name(icon).build()
}

pub(super) fn group(title: &str, description: Option<&str>) -> adw::PreferencesGroup {
    let g = adw::PreferencesGroup::builder().title(title).build();
    if let Some(d) = description {
        g.set_description(Some(d));
    }
    g
}

// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------

/// Digital mode, rate code and channel links of the device, once all are
/// known.
fn current_layout(c: &Ctx) -> Option<pw::Layout> {
    let known = c.has(id::SYS_DIGITAL_MODE, 0)
        && c.has(id::SYS_FS, 0)
        && (0..params::INPUT_PAIRS).all(|p| c.has(id::CH_PAIR, p * 2));
    known.then(|| pw::Layout {
        mode: c.get(id::SYS_DIGITAL_MODE, 0),
        fs_code: c.get(id::SYS_FS, 0),
        pairs: params::linked_pairs(c.getter()),
    })
}

/// "Named Audio Devices": install the PipeWire configuration of
/// [`ur824_mixer::pipewire`].
fn pipewire_group(ctx: &Rc<Ctx>) -> adw::PreferencesGroup {
    let g = group(
        "Named Audio Devices",
        Some(
            "PipeWire shows the UR824 as one device with the channels AUX0, AUX1, … \
             UR824 Mixer can add named devices such as “UR824 Analog 1/2” or “UR824 Mix 1 (DAW 1/2)” \
             for the sound settings and all applications. Inputs are mono or stereo as linked in the mixer. \
             The devices depend on the optical format and the channel links.",
        ),
    );
    let status = adw::ActionRow::builder().title("PipeWire devices").subtitle("–").build();
    let install = gtk::Button::with_label("Install");
    install.set_valign(gtk::Align::Center);
    let remove = gtk::Button::with_label("Remove");
    remove.set_valign(gtk::Align::Center);
    status.add_suffix(&remove);
    status.add_suffix(&install);
    g.add(&status);
    let restart_row = adw::ActionRow::builder()
        .title("Restart PipeWire")
        .subtitle("Needed after installing, updating or removing. Audio stops for a moment.")
        .build();
    let restart = gtk::Button::with_label("Restart…");
    restart.set_valign(gtk::Align::Center);
    restart_row.add_suffix(&restart);
    g.add(&restart_row);

    // Installed layout, and whether a restart is pending.
    let installed: Rc<Cell<Option<pw::Layout>>> = Rc::new(Cell::new(pw::installed()));
    let pending = Rc::new(Cell::new(false));

    let refresh: Rc<dyn Fn(&Ctx)> = {
        let (status, install, remove, restart_row, installed, pending) =
            (status.clone(), install.clone(), remove.clone(), restart_row.clone(), installed.clone(), pending.clone());
        Rc::new(move |c: &Ctx| {
            let now = current_layout(c);
            let (text, label, can_install) = match (installed.get(), now) {
                (None, _) => ("Not installed".to_string(), "Install", now.is_some()),
                (Some(i), Some(n)) if (i.mode, i.fs_code) != (n.mode, n.fs_code) => (
                    format!(
                        "Made for {} – the UR824 now uses {}. Update them.",
                        pw::describe(i.mode, i.fs_code),
                        pw::describe(n.mode, n.fs_code)
                    ),
                    "Update",
                    true,
                ),
                (Some(i), Some(n)) if i.pairs != n.pairs => {
                    ("Mono/stereo no longer matches the channel links in the mixer. Update them.".to_string(), "Update", true)
                }
                (Some(i), _) => (format!("Installed for {}", pw::describe(i.mode, i.fs_code)), "Update", false),
            };
            status.set_subtitle(&text);
            install.set_label(label);
            install.set_sensitive(can_install);
            if can_install { install.add_css_class("suggested-action") } else { install.remove_css_class("suggested-action") }
            remove.set_sensitive(installed.get().is_some());
            if pending.get() {
                restart_row.set_subtitle("Restart PipeWire to apply the change. Audio stops for a moment.");
                restart_row.add_css_class("accent");
            } else {
                restart_row.set_subtitle("Needed after installing, updating or removing. Audio stops for a moment.");
                restart_row.remove_css_class("accent");
            }
        })
    };
    let (c, r) = (ctx.clone(), refresh.clone());
    register(ctx, Scope::Static, Box::new(move || r(&c)));

    // After a change in the mixer (e.g. linking two channels) that makes the
    // installed devices outdated, offer the update right away.
    let last: Rc<Cell<Option<pw::Layout>>> = Rc::new(Cell::new(None));
    let toast: Rc<RefCell<Option<adw::Toast>>> = Rc::new(RefCell::new(None));
    let (c, inst, pend, inst_btn, restart_btn) =
        (ctx.clone(), installed.clone(), pending.clone(), install.clone(), restart.clone());
    register(
        ctx,
        Scope::Static,
        Box::new(move || {
            let now = current_layout(&c);
            let before = last.replace(now);
            let Some(now) = now else { return };
            let outdated = inst.get().is_some_and(|i| i != now);
            if !outdated {
                if let Some(t) = toast.borrow_mut().take() {
                    t.dismiss();
                }
                return;
            }
            if !matches!(before, Some(b) if b != now) {
                return; // not a change made just now
            }
            let Some(overlay) = c.toasts.borrow().clone() else { return };
            if let Some(t) = toast.borrow_mut().take() {
                t.dismiss();
            }
            let t = adw::Toast::builder()
                .title("The named PipeWire devices no longer match the mixer")
                .button_label("Update")
                .timeout(10)
                .build();
            let (ib, rb, pend) = (inst_btn.clone(), restart_btn.clone(), pend.clone());
            t.connect_button_clicked(move |_| {
                ib.emit_clicked();
                if pend.get() {
                    rb.emit_clicked(); // asks before restarting PipeWire
                }
            });
            overlay.add_toast(t.clone());
            *toast.borrow_mut() = Some(t);
        }),
    );

    let (c, r, inst, pend) = (ctx.clone(), refresh.clone(), installed.clone(), pending.clone());
    install.connect_clicked(move |_| {
        let Some(layout) = current_layout(&c) else {
            return c.message("Wait until all settings have been read from the UR824");
        };
        let nodes = match pw::find_nodes() {
            Ok(n) => n,
            Err(e) => return c.message(&format!("Cannot ask PipeWire: {e}")),
        };
        let (Some(input), Some(output)) = (nodes.input, nodes.output) else {
            return c.message("PipeWire shows no UR824 source and sink – check the sound settings (profile “Multichannel”)");
        };
        match pw::install(&pw::config(&layout, &input.name, &output.name)) {
            Ok(_) => {
                inst.set(Some(layout));
                pend.set(true);
                c.message("Named devices installed – restart PipeWire to use them");
            }
            Err(e) => c.message(&format!("Cannot install: {e}")),
        }
        r(&c);
    });
    let (c, r, inst, pend) = (ctx.clone(), refresh.clone(), installed.clone(), pending.clone());
    remove.connect_clicked(move |_| {
        match pw::remove() {
            Ok(_) => {
                inst.set(None);
                pend.set(true);
                c.message("Named devices removed – restart PipeWire to apply");
            }
            Err(e) => c.message(&format!("Cannot remove: {e}")),
        }
        r(&c);
    });
    let (c, r, pend) = (ctx.clone(), refresh.clone(), pending.clone());
    restart.connect_clicked(move |b| {
        let dialog = adw::AlertDialog::new(
            Some("Restart PipeWire?"),
            Some("Audio stops for a moment in all applications. The UR824 mixer is not affected."),
        );
        dialog.add_response("cancel", "Cancel");
        dialog.add_response("restart", "Restart");
        dialog.set_response_appearance("restart", adw::ResponseAppearance::Destructive);
        dialog.set_close_response("cancel");
        let (c, r, pend) = (c.clone(), r.clone(), pend.clone());
        dialog.connect_response(Some("restart"), move |_, _| {
            let (c, r, pend) = (c.clone(), r.clone(), pend.clone());
            gtk::glib::spawn_future_local(async move {
                match gtk::gio::spawn_blocking(pw::restart).await {
                    Ok(Ok(())) => {
                        pend.set(false);
                        c.message("PipeWire restarted");
                    }
                    Ok(Err(e)) => c.message(&format!("Cannot restart PipeWire: {e}")),
                    Err(_) => c.message("Cannot restart PipeWire"),
                }
                r(&c);
            });
        });
        dialog.present(Some(b));
    });
    g
}

pub fn device(ctx: &Rc<Ctx>, reload: impl Fn() + 'static) -> adw::PreferencesPage {
    let p = page("Settings", "emblem-system-symbolic");

    let g = group("Device", None);
    let port = adw::ActionRow::builder().title("Control port").subtitle("–").build();
    port.add_css_class("property");
    let fw = adw::ActionRow::builder().title("Firmware").subtitle("–").build();
    fw.add_css_class("property");
    let fs = adw::ActionRow::builder().title("Sample rate").subtitle("–").build();
    fs.add_css_class("property");
    let c = ctx.clone();
    let (port2, fw2, fs2) = (port.clone(), fw.clone(), fs.clone());
    register(
        ctx,
        Scope::Static,
        Box::new(move || {
            if let Some(d) = c.device.borrow().as_ref() {
                port2.set_subtitle(&format!("{} (ALSA card {})", d.path.display(), d.card));
            }
            let f = c.firmware.borrow();
            if !f.is_empty() {
                fw2.set_subtitle(&f.iter().map(|(n, v)| format!("{n} {v}")).collect::<Vec<_>>().join(" · "));
            }
            if c.has(id::SYS_FS, 0) {
                let v = c.get(id::SYS_FS, 0).clamp(0, 5) as usize;
                fs2.set_subtitle(params::SAMPLE_RATES[v]);
            }
        }),
    );
    g.add(&port);
    g.add(&fw);
    g.add(&fs);
    let reload_btn = gtk::Button::with_label("Reload");
    reload_btn.set_valign(gtk::Align::Center);
    reload_btn.connect_clicked(move |_| reload());
    let reload_row = adw::ActionRow::builder()
        .title("Read all settings from the device")
        .subtitle("Useful after changing settings with another program")
        .build();
    reload_row.add_suffix(&reload_btn);
    g.add(&reload_row);
    p.add(&g);

    let g = group(
        "Settings Memory",
        Some("The UR824 loses its mixer settings when it is switched off. UR824 Mixer saves every change on this computer and can write it back to the device."),
    );
    let restore = adw::SwitchRow::builder()
        .title("Restore saved settings when the UR824 connects")
        .subtitle("Otherwise you are asked when the device differs from the saved settings")
        .active(super::persist::restore_on_connect())
        .build();
    restore.connect_active_notify(|r| super::persist::set_restore_on_connect(r.is_active()));
    g.add(&restore);
    let file_row = adw::ActionRow::builder()
        .title("Saved automatically to")
        .subtitle(super::persist::state_path().display().to_string())
        .build();
    file_row.add_css_class("property");
    g.add(&file_row);
    let files = adw::ActionRow::builder().title("Setups").subtitle("Save or load named settings files").build();
    let save_btn = gtk::Button::with_label("Save As…");
    save_btn.set_valign(gtk::Align::Center);
    save_btn.set_action_name(Some("win.save-as"));
    let load_btn = gtk::Button::with_label("Load…");
    load_btn.set_valign(gtk::Align::Center);
    load_btn.set_action_name(Some("win.load"));
    files.add_suffix(&save_btn);
    files.add_suffix(&load_btn);
    g.add(&files);
    p.add(&g);

    let g = group("Background", None);
    let bg = adw::SwitchRow::builder()
        .title("Keep running when the window is closed")
        .subtitle("An icon in the top bar opens the window again. Settings are restored when the UR824 is switched on.")
        .active(super::persist::run_in_background())
        .build();
    bg.connect_active_notify(|r| super::persist::set_run_in_background(r.is_active()));
    g.add(&bg);
    let auto = adw::SwitchRow::builder()
        .title("Start at login")
        .subtitle("Starts in the background with the icon in the top bar")
        .active(super::persist::autostart())
        .build();
    let c = ctx.clone();
    auto.connect_active_notify(move |r| {
        if let Err(e) = super::persist::set_autostart(r.is_active()) {
            c.message(&format!("Cannot change autostart: {e}"));
        }
    });
    g.add(&auto);
    p.add(&g);

    let g = group("Digital I/O", None);
    g.add(&combo_row(
        ctx,
        "Optical format",
        Some("Format of OPTICAL A and B (ADAT carries 8 channels at 44.1/48 kHz, S/PDIF 2 channels)"),
        |_| params::DIGITAL_MODE_NAMES.iter().map(|s| s.to_string()).collect(),
        |c| c.get(id::SYS_DIGITAL_MODE, 0),
        |c, v| c.write(id::SYS_DIGITAL_MODE, 0, v),
    ));
    p.add(&g);

    p.add(&pipewire_group(ctx));

    let g = group("Inputs", None);
    g.add(&combo_row(
        ctx,
        "High-pass filter frequency",
        Some("Cut-off of the HPF buttons on the input channels"),
        |_| params::HPF_FREQS.iter().map(|s| s.to_string()).collect(),
        |c| c.get(id::CH_HPF_FREQ, 0),
        |c, v| {
            for ch in 0..params::INPUT_CHANNELS {
                c.write(id::CH_HPF_FREQ, ch, v);
            }
        },
    ));
    p.add(&g);
    p
}
