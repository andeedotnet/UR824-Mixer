//! Main window, connection handling and the UI event loop.

use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use adw::prelude::*;
use gtk::glib;

use super::ctx::Ctx;
use super::{mixer, pages, persist, routing, scenes};
use ur824_mixer::device::{Device, DeviceEvent};

const APP_NAME: &str = "UR824 Mixer";
/// Bulk dump attempts before the state is read parameter by parameter.
const MAX_BULK_ATTEMPTS: u32 = 3;

struct Ui {
    stack: gtk::Stack,
    status: adw::StatusPage,
    toasts: adw::ToastOverlay,
}

/// Try to open the device. On success the parameter cache is (re)loaded.
fn connect(ctx: &Rc<Ctx>, ui: &Ui, quiet: bool) -> bool {
    let (tx, rx) = mpsc::channel();
    match Device::open(tx) {
        Ok(dev) => {
            // Read a fresh state: the device may have been power cycled.
            ctx.clear_values();
            ctx.connected_at.set(Some(std::time::Instant::now()));
            ctx.bulk_failures.set(0);
            dev.request_state();
            // Slow meters while the window is hidden (running in the background).
            if !ui.stack.is_mapped() {
                dev.set_metering(false);
            }
            *ctx.events.borrow_mut() = Some(rx);
            *ctx.device.borrow_mut() = Some(dev);
            // Route the meters to the shown mix.
            let m = ctx.mix.get();
            ctx.select_mix(m);
            if let Some(d) = ctx.device.borrow().as_ref() {
                d.set(ur824_mixer::params::id::PATCH_DAW_METER, 0, m as i32);
                d.set(ur824_mixer::params::id::PATCH_MASTER_METER, 0, m as i32);
            }
            ui.stack.set_visible_child_name("main");
            if !quiet {
                ui.toasts.add_toast(adw::Toast::new("Connected to Steinberg UR824"));
            }
            true
        }
        Err(e) => {
            ui.status.set_description(Some(&format!("{e}\n\nRetrying automatically…")));
            ui.stack.set_visible_child_name("status");
            false
        }
    }
}

fn disconnect(ctx: &Rc<Ctx>, ui: &Ui, reason: &str) {
    ctx.device.borrow_mut().take();
    ctx.events.borrow_mut().take();
    ui.status.set_description(Some(&format!("{reason}\n\nRetrying automatically…")));
    ui.stack.set_visible_child_name("status");
    // Update everything that shows the connection (e.g. the header status).
    ctx.refresh_all();
}

/// Drain device events; returns false if the device went away.
fn pump(ctx: &Rc<Ctx>) -> Result<(), String> {
    let mut changed = false;
    let mut lost = None;
    if let Some(rx) = ctx.events.borrow().as_ref() {
        for ev in rx.try_iter() {
            match ev {
                DeviceEvent::Param { id, ch, value } => changed |= ctx.store_from_device(id, ch, value),
                DeviceEvent::Meters(frame) => ctx.store_meter_frame(frame),
                DeviceEvent::Firmware(f) => {
                    *ctx.firmware.borrow_mut() = f;
                    changed = true;
                }
                DeviceEvent::Bulk(values) => {
                    ctx.bulk_failures.set(0);
                    for (id, ch, value) in values {
                        changed |= ctx.store_from_device(id, ch, value);
                    }
                }
                DeviceEvent::BulkError(e) => {
                    let n = ctx.bulk_failures.get() + 1;
                    ctx.bulk_failures.set(n);
                    if let Some(d) = ctx.device.borrow().as_ref() {
                        // A lost dump is rare and the next one almost always
                        // arrives; reading ~1500 values one by one is the
                        // last resort.
                        if n <= MAX_BULK_ATTEMPTS - 1 {
                            eprintln!("ur824-mixer: {e}; requesting it again");
                            d.request_state();
                        } else {
                            eprintln!("ur824-mixer: {e}; reading parameters one by one");
                            d.request_all();
                        }
                    }
                }
                DeviceEvent::Disconnected(reason) => lost = Some(reason),
            }
        }
    }
    if changed {
        ctx.refresh_all();
    }
    if !ctx.synced.get() && ctx.device.borrow().is_some() && ctx.state_complete() {
        ctx.synced.set(true);
        persist::on_synced(ctx);
    }
    ctx.tick_meters();
    match lost {
        Some(r) => Err(r),
        None => Ok(()),
    }
}

/// "Copy This Mix To…": copy the shown mix to another one (with Undo).
fn copy_mix_dialog(window: &adw::ApplicationWindow, ctx: &Rc<Ctx>) {
    if ctx.device.borrow().is_none() || !ctx.synced.get() {
        ctx.message("Wait until the UR824 is connected and all settings have been read");
        return;
    }
    let names = ur824_mixer::params::MIX_NAMES;
    let from = ctx.mix.get();
    let dialog = adw::AlertDialog::new(
        Some(&format!("Copy {} to…", names[from])),
        Some(
            "Copies the levels, pans and on switches of all inputs, the DAW return and the REV-X return. \
             The solo switches and the master of the target mix stay as they are. \
             The outputs that play the target mix change at once.",
        ),
    );
    dialog.add_response("cancel", "Cancel");
    for (m, name) in names.iter().enumerate().filter(|(m, _)| *m != from) {
        dialog.add_response(&format!("mix{m}"), name);
    }
    dialog.set_close_response("cancel");
    dialog.set_default_response(Some("cancel"));
    let c = ctx.clone();
    dialog.connect_response(None, move |_, response| {
        let Some(to) = response.strip_prefix("mix").and_then(|m| m.parse::<usize>().ok()) else { return };
        let current = c.snapshot();
        let mut target = current.clone();
        target.extend(ur824_mixer::settings::copy_mix(&current, from, to));
        persist::apply_state(&c, &target, move |n| format!("Copied {} to {} ({n} changes)", names[from], names[to]));
    });
    dialog.present(Some(window));
}

fn about(window: &adw::ApplicationWindow, ctx: &Rc<Ctx>) {
    let fw = ctx.firmware.borrow().iter().map(|(n, v)| format!("{n} {v}")).collect::<Vec<_>>().join("\n");
    let dialog = adw::AboutDialog::builder()
        .application_name(APP_NAME)
        .application_icon("io.github.ur824_mixer.UR824Mixer")
        .version(env!("CARGO_PKG_VERSION"))
        .comments("Control panel for the DSP mixer of the Steinberg UR824 audio interface – a native replacement for dspMixFx on Linux.")
        .license_type(gtk::License::MitX11)
        .debug_info(if fw.is_empty() { "Device not connected".to_string() } else { format!("UR824 firmware\n{fw}") })
        .build();
    dialog.present(Some(window));
}

thread_local! {
    /// Shows the (possibly hidden) main window; set by [`build`].
    static SHOW_WINDOW: std::cell::RefCell<Option<Rc<dyn Fn()>>> = const { std::cell::RefCell::new(None) };
    /// Saves, releases the device and quits; set by [`build`].
    static QUIT_APP: std::cell::RefCell<Option<Rc<dyn Fn()>>> = const { std::cell::RefCell::new(None) };
}

/// Quit for real (also when running in the background).
pub fn quit() {
    QUIT_APP.with(|q| {
        if let Some(f) = q.borrow().as_ref() {
            f();
        }
    });
}

/// Show the main window if it exists (e.g. when the app is launched again
/// while running in the background). Returns false if there is none yet.
pub fn show_existing() -> bool {
    SHOW_WINDOW.with(|s| match s.borrow().as_ref() {
        Some(f) => {
            f();
            true
        }
        None => false,
    })
}

/// Build the main window. With `start_hidden` (autostart) the app only
/// shows its status icon until the window is requested.
pub fn build(app: &adw::Application, start_hidden: bool) -> adw::ApplicationWindow {
    let prefs_warning = persist::ensure_prefs();
    let ctx = Ctx::new();
    if let Some(msg) = prefs_warning {
        // Shown once the window and its toast overlay exist.
        let c = ctx.clone();
        glib::timeout_add_local_once(Duration::from_secs(2), move || c.message(&msg));
    }

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(APP_NAME)
        .build();

    // Pages
    let views = adw::ViewStack::new();
    let mixer_page = mixer::build(&ctx);
    views.add_named(&mixer_page, Some("mixer"));
    views.add_named(&routing::build(&ctx), Some("outputs"));
    let c = ctx.clone();
    let reload = move || {
        if let Some(d) = c.device.borrow().as_ref() {
            d.raw(ur824_mixer::protocol::FIRMWARE_REQUEST.to_vec());
            d.request_state();
        }
    };
    views.add_named(&pages::device(&ctx, reload.clone()), Some("settings"));

    // Header bar: app title, mix selection, phones assignment, device status
    let header = adw::HeaderBar::new();
    header.add_css_class("console-header");
    // App icon instead of a title; the navigation follows on the left.
    header.set_show_title(false);
    let icon = gtk::Image::from_icon_name(super::icons::APP_ICON);
    icon.set_pixel_size(32);
    icon.set_tooltip_text(Some(APP_NAME));
    icon.add_css_class("app-icon");
    header.pack_start(&icon);

    // Navigation: MIX 1–4 (left) show the mixer with that mix; OUTPUTS and
    // SETTINGS (right) show those pages. Only the group of the shown page has
    // an active toggle, so any mix button leads back to the mixer.
    let mixes = adw::ToggleGroup::new();
    mixes.set_can_shrink(false);
    mixes.set_valign(gtk::Align::Center);
    mixes.add_css_class("mix-selector");
    for (i, name) in ur824_mixer::params::MIX_NAMES.iter().enumerate() {
        mixes.add(adw::Toggle::builder().label(name.to_uppercase()).name(format!("mix{i}")).build());
    }
    mixes.set_active_name(Some("mix0"));
    let (c, v) = (ctx.clone(), views.clone());
    mixes.connect_active_name_notify(move |g| {
        let Some(m) = g.active_name().and_then(|n| n.strip_prefix("mix").and_then(|m| m.parse::<usize>().ok())) else {
            return;
        };
        if m.min(3) != c.mix.get() {
            c.select_mix(m.min(3));
        }
        v.set_visible_child_name("mixer");
    });
    // Follow mix changes made elsewhere (while the mixer is shown).
    let (m, c, v) = (mixes.clone(), ctx.clone(), views.clone());
    super::widgets::register(&ctx, super::widgets::Scope::Static, Box::new(move || {
        let want = format!("mix{}", c.mix.get());
        if v.visible_child_name().as_deref() == Some("mixer") && m.active_name().as_deref() != Some(want.as_str()) {
            m.set_active_name(Some(&want));
        }
    }));
    header.pack_start(&mixes);

    let pages_nav = adw::ToggleGroup::new();
    pages_nav.set_can_shrink(false);
    pages_nav.set_valign(gtk::Align::Center);
    pages_nav.add_css_class("mix-selector");
    for (name, label, tip) in [
        ("outputs", "OUTPUTS", "Routing of the mixes to the outputs and headphones"),
        ("settings", "SETTINGS", "Device, settings memory, background mode and digital I/O"),
    ] {
        pages_nav.add(adw::Toggle::builder().label(label).name(name).tooltip(tip).build());
    }
    pages_nav.set_active(gtk::INVALID_LIST_POSITION);
    let v = views.clone();
    pages_nav.connect_active_name_notify(move |g| {
        if let Some(name) = g.active_name() {
            v.set_visible_child_name(&name);
        }
    });

    let menu = gtk::gio::Menu::new();
    let file_section = gtk::gio::Menu::new();
    file_section.append(Some("Save Settings As…"), Some("win.save-as"));
    file_section.append(Some("Load Settings…"), Some("win.load"));
    menu.append_section(None, &file_section);
    let mix_section = gtk::gio::Menu::new();
    mix_section.append(Some("Copy This Mix To…"), Some("win.copy-mix"));
    mix_section.append(Some("Reset Clip Indicators"), Some("win.reset-clips"));
    menu.append_section(None, &mix_section);
    let dev_section = gtk::gio::Menu::new();
    dev_section.append(Some("Reload from Device"), Some("win.reload"));
    dev_section.append(Some("About UR824 Mixer"), Some("win.about"));
    menu.append_section(None, &dev_section);
    let menu_btn = gtk::MenuButton::builder().icon_name("open-menu-symbolic").menu_model(&menu).primary(true).build();
    menu_btn.set_tooltip_text(Some("Main Menu"));
    header.pack_end(&menu_btn);
    header.pack_end(&pages_nav);
    header.pack_end(&scenes::button(&ctx));

    let status_lbl = gtk::Label::new(Some("UR824"));
    status_lbl.add_css_class("device-status");
    let c = ctx.clone();
    let sl = status_lbl.clone();
    super::widgets::register(&ctx, super::widgets::Scope::Static, Box::new(move || {
        let connected = c.device.borrow().is_some();
        let rate = if c.has(ur824_mixer::params::id::SYS_FS, 0) {
            let v = c.get(ur824_mixer::params::id::SYS_FS, 0).clamp(0, 5) as usize;
            format!(" · {}", ur824_mixer::params::SAMPLE_RATES[v])
        } else {
            String::new()
        };
        sl.set_label(&format!("Steinberg UR824{rate}"));
        if connected { sl.add_css_class("online") } else { sl.remove_css_class("online") }
    }));
    header.pack_end(&status_lbl);

    // Phones assignment, styled like the mix toggle group. The two buttons
    // are independent (both outputs may play the shown mix), so this is a
    // box of toggle buttons with the look of an AdwToggleGroup.
    let phones = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    phones.add_css_class("phones-box");
    let pl = gtk::Label::new(Some("PHONES"));
    pl.add_css_class("group-label");
    phones.append(&pl);
    let group = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    group.add_css_class("phones-group");
    group.set_valign(gtk::Align::Center);
    let p1 = mixer::phones_button(&ctx, ur824_mixer::params::id::PATCH_PHONES1, 1);
    let p2 = mixer::phones_button(&ctx, ur824_mixer::params::id::PATCH_PHONES2, 2);
    let sep = gtk::Separator::new(gtk::Orientation::Vertical);
    group.append(&p1);
    group.append(&sep);
    group.append(&p2);
    let (a, b, sp) = (p1.clone(), p2.clone(), sep.clone());
    super::widgets::register(&ctx, super::widgets::Scope::Static, Box::new(move || {
        if a.is_active() || b.is_active() { sp.add_css_class("hidden") } else { sp.remove_css_class("hidden") }
    }));
    phones.append(&group);
    header.pack_start(&phones);

    // The phones buttons assign the shown mix, so they belong to the mixer
    // page. Keep both navigation groups in step with the page (also when the
    // page is changed programmatically).
    let (mx, pn, ph, c) = (mixes.clone(), pages_nav.clone(), phones.clone(), ctx.clone());
    views.connect_visible_child_name_notify(move |v| {
        let page = v.visible_child_name().unwrap_or_default();
        let on_mixer = page == "mixer";
        ph.set_visible(on_mixer);
        if on_mixer {
            pn.set_active(gtk::INVALID_LIST_POSITION);
            let want = format!("mix{}", c.mix.get());
            if mx.active_name().as_deref() != Some(want.as_str()) {
                mx.set_active_name(Some(&want));
            }
        } else {
            mx.set_active(gtk::INVALID_LIST_POSITION);
            if pn.active_name().as_deref() != Some(page.as_str()) {
                pn.set_active_name(Some(&page));
            }
        }
    });

    let reload_action = gtk::gio::SimpleAction::new("reload", None);
    reload_action.connect_activate(move |_, _| reload());
    window.add_action(&reload_action);
    let save_action = gtk::gio::SimpleAction::new("save-as", None);
    let (w, c) = (window.clone(), ctx.clone());
    save_action.connect_activate(move |_, _| persist::save_as(&c, &w));
    window.add_action(&save_action);
    let load_action = gtk::gio::SimpleAction::new("load", None);
    let (w, c) = (window.clone(), ctx.clone());
    load_action.connect_activate(move |_, _| persist::load(&c, &w));
    window.add_action(&load_action);
    let copy_action = gtk::gio::SimpleAction::new("copy-mix", None);
    let (w, c) = (window.clone(), ctx.clone());
    copy_action.connect_activate(move |_, _| copy_mix_dialog(&w, &c));
    window.add_action(&copy_action);
    let clips_action = gtk::gio::SimpleAction::new("reset-clips", None);
    let c = ctx.clone();
    clips_action.connect_activate(move |_, _| c.meters.borrow_mut().reset_all_clips());
    window.add_action(&clips_action);
    // Ctrl+1 … Ctrl+9 recall the first nine scenes.
    let scene_action = gtk::gio::SimpleAction::new("scene", Some(glib::VariantTy::INT32));
    let c = ctx.clone();
    scene_action.connect_activate(move |_, p| {
        if let Some(n) = p.and_then(|v| v.get::<i32>()).filter(|n| *n >= 1) {
            scenes::recall_index(&c, n as usize - 1);
        }
    });
    window.add_action(&scene_action);
    for n in 1..=scenes::SHORTCUTS {
        app.set_accels_for_action(&format!("win.scene({n})"), &[&format!("<Control>{n}")]);
    }
    let about_action = gtk::gio::SimpleAction::new("about", None);
    let (w, c) = (window.clone(), ctx.clone());
    about_action.connect_activate(move |_, _| about(&w, &c));
    window.add_action(&about_action);

    // Status page shown while disconnected
    let retry = gtk::Button::builder().label("Retry").halign(gtk::Align::Center).build();
    retry.add_css_class("pill");
    retry.add_css_class("suggested-action");
    let status = adw::StatusPage::builder()
        .icon_name("audio-card-symbolic")
        .title("UR824 not connected")
        .description("Connect and power on the Steinberg UR824.")
        .child(&retry)
        .build();

    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.add_named(&status, Some("status"));
    stack.add_named(&views, Some("main"));

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&stack));

    let toolbar_for_size = toolbar.clone();
    let toasts = adw::ToastOverlay::new();
    toasts.set_child(Some(&toolbar));
    window.set_content(Some(&toasts));

    *ctx.toasts.borrow_mut() = Some(toasts.clone());
    let t = toasts.clone();
    *ctx.notify.borrow_mut() = Some(Box::new(move |msg: &str| t.add_toast(adw::Toast::new(msg))));
    let ui = Rc::new(Ui { stack, status, toasts });

    let (c, u) = (ctx.clone(), ui.clone());
    retry.connect_clicked(move |_| {
        connect(&c, &u, false);
    });

    connect(&ctx, &ui, true);

    // Event pump + meter animation (~30 fps).
    let (c, u) = (ctx.clone(), ui.clone());
    glib::timeout_add_local(Duration::from_millis(33), move || {
        if let Err(reason) = pump(&c) {
            disconnect(&c, &u, &reason);
        }
        glib::ControlFlow::Continue
    });
    // The device reports the OUTPUT LEVEL knob position in SysLineOutNLevel
    // of the line outputs that follow the knob, but only when asked.
    let c = ctx.clone();
    glib::timeout_add_local(Duration::from_millis(150), move || {
        if c.synced.get() {
            if let Some(d) = c.device.borrow().as_ref() {
                let mask = c.get(ur824_mixer::params::id::SYS_OUTPUT_KNOB, 0);
                for i in 0..4u16 {
                    if mask & (1 << i) != 0 {
                        d.request(ur824_mixer::params::id::SYS_LINE_LEVEL_BASE + i, 0);
                    }
                }
            }
        }
        glib::ControlFlow::Continue
    });

    // Automatic reconnect; while connected, poll the +48V state, which is
    // switched on the front panel and not reported spontaneously.
    let (c, u) = (ctx.clone(), ui.clone());
    glib::timeout_add_local(Duration::from_secs(2), move || {
        persist::autosave(&c);
        let connected = c.device.borrow().is_some();
        if !connected {
            connect(&c, &u, false);
        } else if let Some(d) = c.device.borrow().as_ref() {
            for pair in 0..4 {
                d.request(ur824_mixer::params::id::PHANTOM, pair);
            }
            // Ask again for anything that has not arrived yet (replies can
            // get lost; give the bulk dump a few seconds first).
            if c.connected_at.get().is_some_and(|t| t.elapsed().as_secs() >= 3) {
                for (id, ch) in c.missing().into_iter().take(200) {
                    d.request(id, ch);
                }
            }
        }
        glib::ControlFlow::Continue
    });

    // Status icon in the top bar; it reopens the window or quits the app.
    let (tray_tx, tray_rx) = mpsc::channel();
    let tray = Rc::new(super::tray::StatusIcon::spawn(tray_tx));
    let presented = Rc::new(std::cell::Cell::new(false));

    // Show the window (sized to its content the first time).
    let (w, c, content, pr) = (window.clone(), ctx.clone(), toolbar_for_size.clone(), presented.clone());
    let show: Rc<dyn Fn()> = Rc::new(move || {
        if !pr.replace(true) {
            restore_window_size(&w, &content);
        }
        if let Some(d) = c.device.borrow().as_ref() {
            d.set_metering(true);
        }
        w.set_visible(true);
        w.present();
    });
    SHOW_WINDOW.with(|s| *s.borrow_mut() = Some(show.clone()));

    // Quit for real: save, release the device, end the application.
    let (c, a) = (ctx.clone(), app.clone());
    let (w, pr) = (window.clone(), presented.clone());
    let quit: Rc<dyn Fn()> = Rc::new(move || {
        if pr.get() {
            save_window_size(&w);
        }
        persist::autosave(&c);
        c.device.borrow_mut().take();
        a.quit();
    });

    QUIT_APP.with(|s| *s.borrow_mut() = Some(quit.clone()));

    let (c, sh, q) = (ctx.clone(), show.clone(), quit.clone());
    glib::timeout_add_local(Duration::from_millis(100), move || {
        for cmd in tray_rx.try_iter() {
            match cmd {
                super::tray::TrayCommand::Show => sh(),
                super::tray::TrayCommand::Quit => q(),
            }
        }
        let _ = &c;
        glib::ControlFlow::Continue
    });

    // Closing the window keeps the app running in the background (with the
    // status icon) unless that is switched off in the settings.
    let (c, a, t, q) = (ctx.clone(), app.clone(), tray.clone(), quit.clone());
    let hinted = std::cell::Cell::new(false);
    window.connect_close_request(move |w| {
        save_window_size(w);
        if persist::run_in_background() && t.is_some() {
            persist::autosave(&c);
            if let Some(d) = c.device.borrow().as_ref() {
                d.set_metering(false);
            }
            w.set_visible(false);
            if !hinted.replace(true) {
                let n = gtk::gio::Notification::new("UR824 Mixer is still running");
                n.set_body(Some("It keeps your settings and restores them when the UR824 is switched on. Use the icon in the top bar to open or quit it."));
                a.send_notification(Some("background"), &n);
            }
            return glib::Propagation::Stop;
        }
        q();
        glib::Propagation::Proceed
    });

    // Keep the status icon's text up to date.
    let (c, t) = (ctx.clone(), tray.clone());
    glib::timeout_add_local(Duration::from_secs(2), move || {
        if let Some(t) = t.as_ref() {
            let status = if c.device.borrow().is_some() {
                let m = |p: u16| ur824_mixer::params::MIX_NAMES[c.get(p, 0).clamp(0, 3) as usize];
                format!(
                    "UR824 connected · Phones 1: {} · Phones 2: {}",
                    m(ur824_mixer::params::id::PATCH_PHONES1),
                    m(ur824_mixer::params::id::PATCH_PHONES2)
                )
            } else {
                "UR824 not connected".to_string()
            };
            t.set_status(&status);
        }
        glib::ControlFlow::Continue
    });

    // Development aid: UR824_SCREENSHOT=/path/file.png [UR824_PAGE=outputs]
    // renders the window to a PNG after a few seconds and quits.
    if let Some(path) = std::env::var_os("UR824_SCREENSHOT") {
        if let Ok(page) = std::env::var("UR824_PAGE") {
            views.set_visible_child_name(&page);
        }
        if let Ok(mix) = std::env::var("UR824_MIX") {
            if let Ok(m) = mix.parse::<usize>() {
                ctx.select_mix(m.min(3));
            }
        }
        let w = window.clone();
        let c = ctx.clone();
        if let Ok(name) = std::env::var("UR824_POPUP") {
            let c = ctx.clone();
            glib::timeout_add_local_once(Duration::from_millis(3000), move || {
                if let Some(p) = c.popovers.borrow().get(&name) {
                    // A menu button's popover is opened through the button.
                    match p.parent().and_downcast::<gtk::MenuButton>() {
                        Some(mb) => mb.popup(),
                        None => p.popup(),
                    }
                }
            });
        }
        glib::timeout_add_local_once(Duration::from_secs(4), move || {
            if let Ok(name) = std::env::var("UR824_POPUP") {
                if let Some(p) = c.popovers.borrow().get(&name) {
                    save_native_png(p, std::path::Path::new(&path));
                    c.device.borrow_mut().take();
                    if let Some(a) = w.application() {
                        a.quit();
                    }
                    return;
                }
            }
            save_png(&w, std::path::Path::new(&path));
            c.device.borrow_mut().take();
            if let Some(a) = w.application() {
                a.quit();
            }
        });
    }

    // Development aid for documentation screenshots of the running, connected
    // app: with UR824_REMOTE_SCREENSHOTS=1 the application action
    // "screenshot" (path, page, popup) shows a page and/or opens a popover
    // ("fx<ch>", "reverb", "scenes") and renders it to a PNG, e.g.
    //   gdbus call --session --dest io.github.ur824_mixer.UR824Mixer \
    //     --object-path /io/github/ur824_mixer/UR824Mixer --method org.gtk.Actions.Activate \
    //     screenshot "[<('/tmp/fx.png', '', 'fx0')>]" "{}"
    if std::env::var_os("UR824_REMOTE_SCREENSHOTS").is_some() {
        let ty = glib::VariantTy::new("(sss)").expect("valid variant type");
        let action = gtk::gio::SimpleAction::new("screenshot", Some(ty));
        let (w, c, v) = (window.clone(), ctx.clone(), views.clone());
        action.connect_activate(move |_, param| {
            let Some((path, page, popup)) = param.and_then(|p| p.get::<(String, String, String)>()) else { return };
            if !page.is_empty() {
                v.set_visible_child_name(&page);
            }
            let popover = if popup.is_empty() { None } else { c.popovers.borrow().get(&popup).cloned() };
            if let Some(p) = &popover {
                match p.parent().and_downcast::<gtk::MenuButton>() {
                    Some(mb) => mb.popup(),
                    None => p.popup(),
                }
            }
            // Give meters and the analyzer time to show live values.
            let w = w.clone();
            glib::timeout_add_local_once(Duration::from_millis(2500), move || match &popover {
                Some(p) => {
                    save_native_png(p, std::path::Path::new(&path));
                    p.popdown();
                }
                None => save_png(&w, std::path::Path::new(&path)),
            });
        });
        app.add_action(&action);
    }

    // Open the window once the channel layout is known (it depends on the
    // device's optical format), wide enough to show all channels.
    if start_hidden && tray.is_some() {
        if let Some(d) = ctx.device.borrow().as_ref() {
            d.set_metering(false);
        }
    } else {
        let c = ctx.clone();
        let start = std::time::Instant::now();
        glib::timeout_add_local(Duration::from_millis(40), move || {
            let ready = c.synced.get() || c.device.borrow().is_none() || start.elapsed() > Duration::from_millis(2500);
            if !ready {
                return glib::ControlFlow::Continue;
            }
            // The column rebuild after the first read runs from an idle callback.
            let sh = show.clone();
            glib::idle_add_local_once(move || sh());
            glib::ControlFlow::Break
        });
    }

    window
}

/// Size the window to the natural size of its content, limited to the
/// smallest monitor.
/// Remember the window size for the next start.
fn save_window_size(window: &adw::ApplicationWindow) {
    let (w, h) = window.default_size();
    persist::set_window_size(w, h, window.is_maximized());
}

/// Size the window as in the last session, or to fit all channels on the
/// first start (and for documentation screenshots).
fn restore_window_size(window: &adw::ApplicationWindow, content: &impl IsA<gtk::Widget>) {
    let saved = persist::window_size().filter(|_| std::env::var_os("UR824_SCREENSHOT").is_none());
    let Some((w, h, maximized)) = saved else {
        return fit_to_content(window, content);
    };
    // The monitor may have changed since then.
    let (max_w, max_h) = monitor_limits();
    window.set_default_size(w.clamp(600, max_w.max(600)), h.clamp(500, max_h.max(500)));
    if maximized {
        window.maximize();
    }
}

/// Largest window that fits on the smallest monitor.
fn monitor_limits() -> (i32, i32) {
    let (mut max_w, mut max_h) = (i32::MAX, i32::MAX);
    if let Some(display) = gtk::gdk::Display::default() {
        let monitors = display.monitors();
        for i in 0..monitors.n_items() {
            if let Some(m) = monitors.item(i).and_downcast::<gtk::gdk::Monitor>() {
                let g = m.geometry();
                max_w = max_w.min(g.width() - 40);
                max_h = max_h.min(g.height() - 120);
            }
        }
    }
    if max_w == i32::MAX {
        (max_w, max_h) = (1600, 900);
    }
    (max_w, max_h)
}

fn fit_to_content(window: &adw::ApplicationWindow, content: &impl IsA<gtk::Widget>) {
    let (_, nat_w, _, _) = content.measure(gtk::Orientation::Horizontal, -1);
    let (_, nat_h, _, _) = content.measure(gtk::Orientation::Vertical, nat_w);
    let (max_w, max_h) = monitor_limits();
    let width = nat_w.clamp(900, max_w.max(900));
    let height = nat_h.max(900).min(max_h.max(700));
    window.set_default_size(width, height);
}

fn save_native_png(widget: &gtk::Popover, path: &std::path::Path) {
    let paintable = gtk::WidgetPaintable::new(Some(widget));
    let (w, h) = (widget.width(), widget.height());
    let snap = gtk::Snapshot::new();
    paintable.snapshot(&snap, f64::from(w), f64::from(h));
    let Some(node) = snap.to_node() else {
        return eprintln!("screenshot failed: the popover is not shown ({w}×{h}, visible {})", widget.is_visible());
    };
    let Some(renderer) = widget.renderer() else { return eprintln!("screenshot failed: no renderer") };
    if let Err(e) = renderer.render_texture(&node, None).save_to_png(path) {
        eprintln!("screenshot failed: {e}");
    }
}

fn save_png(window: &adw::ApplicationWindow, path: &std::path::Path) {
    let paintable = gtk::WidgetPaintable::new(Some(window));
    let (w, h) = (window.width(), window.height());
    let snap = gtk::Snapshot::new();
    paintable.snapshot(&snap, f64::from(w), f64::from(h));
    let Some(node) = snap.to_node() else { return };
    let Some(renderer) = window.renderer() else { return };
    let texture = renderer.render_texture(&node, None);
    if let Err(e) = texture.save_to_png(path) {
        eprintln!("screenshot failed: {e}");
    }
}
