//! UR824 Mixer – a native GNOME control panel for the DSP mixer of the
//! Steinberg UR824 USB audio interface.

mod ui;

use adw::prelude::*;

pub const APP_ID: &str = "io.github.ur824_mixer.UR824Mixer";

static QUIT_REQUESTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn main() -> gtk::glib::ExitCode {
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_startup(|_| {
        // A mixing console is easier on the eyes in the dark.
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
        let css = gtk::CssProvider::new();
        css.load_from_string(include_str!("ui/style.css"));
        let display = gtk::gdk::Display::default().expect("display");
        gtk::style_context_add_provider_for_display(&display, &css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
        // Find the app icons also when the app is not installed.
        gtk::IconTheme::for_display(&display).add_search_path(ui::icons::install());
        gtk::Window::set_default_icon_name(APP_ID);
    });
    // `--background`: start with only the status icon (used by autostart).
    let background = std::env::args().skip(1).any(|a| a == "--background");
    app.connect_activate(move |app| {
        // Launched again while running: show the existing window.
        if ui::window::show_existing() {
            return;
        }
        // The window presents itself once the channel layout is known.
        ui::window::build(app, background);
    });
    // On SIGTERM / SIGINT save the settings, release the device and quit. The handler only sets a flag
    // (async-signal-safe); a timer on the main loop acts on it.
    extern "C" fn on_signal(_: libc::c_int) {
        QUIT_REQUESTED.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    for sig in [libc::SIGTERM, libc::SIGINT] {
        // SAFETY: installing a handler that only stores to an atomic.
        unsafe { libc::signal(sig, on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t) };
    }
    let a = app.clone();
    gtk::glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
        if QUIT_REQUESTED.load(std::sync::atomic::Ordering::SeqCst) {
            // Save and quit even when running in the background.
            ui::window::quit();
            a.quit();
            return gtk::glib::ControlFlow::Break;
        }
        gtk::glib::ControlFlow::Continue
    });
    // Our own options are handled above; do not pass them to GTK.
    app.run_with_args(&[std::env::args().next().unwrap_or_default()])
}
