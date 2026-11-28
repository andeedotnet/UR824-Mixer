//! Keeping the mixer state across device power cycles.
//!
//! * Every change is saved (debounced) to `~/.config/ur824-mixer/state.json`.
//! * When the device connects and has reported all values, the saved state
//!   is compared with the device. If they differ (typically after the UR824
//!   was switched off) the saved state is written back, with an Undo button.
//!   Without a saved state the device's current state is saved.
//! * App preferences (window size, switches) are kept in `preferences.json`.
//! * "Save Settings As…" / "Load Settings…" export and import named setups.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;
use serde_json::{Map, Value};

use super::ctx::Ctx;
use ur824_mixer::settings::{self, State};

/// `$XDG_CONFIG_HOME/ur824-mixer` (or `~/.config/ur824-mixer`).
pub fn config_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
    base.join("ur824-mixer")
}

pub fn state_path() -> PathBuf {
    config_dir().join("state.json")
}

fn prefs_path() -> PathBuf {
    config_dir().join("preferences.json")
}

/// Preferences of earlier versions (`key=value` lines).
fn prefs_v1_path() -> PathBuf {
    config_dir().join("preferences.txt")
}

type Prefs = Map<String, Value>;

/// The stored preferences; on the first start after an update those of the
/// old `preferences.txt` (which is left in place).
fn read_prefs() -> Prefs {
    match std::fs::read_to_string(prefs_path()) {
        Ok(text) => match serde_json::from_str(&text) {
            Ok(Value::Object(map)) => map,
            _ => Prefs::new(),
        },
        Err(_) => parse_prefs_v1(&std::fs::read_to_string(prefs_v1_path()).unwrap_or_default()),
    }
}

fn parse_prefs_v1(text: &str) -> Prefs {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| {
            let v = v.trim();
            let value = match v {
                "true" => Value::Bool(true),
                "false" => Value::Bool(false),
                _ => v.parse::<i64>().map(Value::from).unwrap_or_else(|_| Value::from(v)),
            };
            (k.trim().to_string(), value)
        })
        .collect()
}

fn pref_bool(key: &str, default: bool) -> bool {
    read_prefs().get(key).and_then(Value::as_bool).unwrap_or(default)
}

fn pref_i32(key: &str) -> Option<i32> {
    read_prefs().get(key)?.as_i64().and_then(|v| i32::try_from(v).ok())
}

fn set_prefs(values: Vec<(&str, Value)>) {
    let mut prefs = read_prefs();
    for (k, v) in values {
        prefs.insert(k.to_string(), v);
    }
    let text = serde_json::to_string_pretty(&Value::Object(prefs)).unwrap_or_default() + "\n";
    let path = prefs_path();
    let write = || -> std::io::Result<()> {
        std::fs::create_dir_all(config_dir())?;
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, &text)?;
        std::fs::rename(tmp, &path)
    };
    if let Err(e) = write() {
        eprintln!("ur824-mixer: cannot save {}: {e}", path.display());
    }
}

fn set_pref_bool(key: &str, value: bool) {
    set_prefs(vec![(key, Value::Bool(value))]);
}

/// Create `preferences.json` if it does not exist, with the values in
/// effect (those of an old `preferences.txt`, otherwise the defaults).
pub fn ensure_prefs() {
    if prefs_path().exists() {
        return;
    }
    set_prefs(vec![
        ("analyzer", Value::Bool(analyzer_enabled())),
        ("restore_on_connect", Value::Bool(restore_on_connect())),
        ("run_in_background", Value::Bool(run_in_background())),
    ]);
}

/// Whether the spectrum analyzer of the effect dialog is switched on.
pub fn analyzer_enabled() -> bool {
    pref_bool("analyzer", false)
}

pub fn set_analyzer_enabled(on: bool) {
    set_pref_bool("analyzer", on);
}

/// Window size (width, height, maximized) of the last session.
pub fn window_size() -> Option<(i32, i32, bool)> {
    let w = pref_i32("window_width")?;
    let h = pref_i32("window_height")?;
    (w > 0 && h > 0).then(|| (w, h, pref_bool("window_maximized", false)))
}

pub fn set_window_size(width: i32, height: i32, maximized: bool) {
    if width <= 0 || height <= 0 {
        return;
    }
    if window_size() == Some((width, height, maximized)) {
        return;
    }
    set_prefs(vec![
        ("window_width", Value::from(width)),
        ("window_height", Value::from(height)),
        ("window_maximized", Value::Bool(maximized)),
    ]);
}

/// Whether the saved state is written to the device on connect (default on).
pub fn restore_on_connect() -> bool {
    pref_bool("restore_on_connect", true)
}

pub fn set_restore_on_connect(on: bool) {
    set_pref_bool("restore_on_connect", on);
}

/// Whether closing the window keeps the app running in the background
/// (default on).
pub fn run_in_background() -> bool {
    pref_bool("run_in_background", true)
}

pub fn set_run_in_background(on: bool) {
    set_pref_bool("run_in_background", on);
}

fn autostart_path() -> PathBuf {
    config_dir().parent().map(|p| p.join("autostart")).unwrap_or_default().join(format!("{}.desktop", crate::APP_ID))
}

/// Whether the app starts (in the background) when the user logs in.
pub fn autostart() -> bool {
    autostart_path().exists()
}

pub fn set_autostart(on: bool) -> std::io::Result<()> {
    let path = autostart_path();
    if !on {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    // Use the installed command if this is the installed binary, otherwise
    // the absolute path of the running executable.
    let exe = std::env::current_exe()?;
    let cmd = if exe == Path::new("/usr/bin/ur824-mixer") { "ur824-mixer".to_string() } else { exec_quote(&exe.display().to_string()) };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(
        &path,
        format!(
            "[Desktop Entry]\nType=Application\nName=UR824 Mixer\nComment=Control the DSP mixer of the Steinberg UR824\n\
             Exec={cmd} --background\nIcon={}\nTerminal=false\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n",
            crate::APP_ID
        ),
    )
}

/// Quote an argument for the `Exec` key of a desktop entry.
fn exec_quote(arg: &str) -> String {
    if !arg.chars().any(|c| " \t\n\"'\\><~|&;$*?#()`=%".contains(c)) {
        return arg.to_string();
    }
    let mut out = String::from("\"");
    for c in arg.chars() {
        match c {
            '"' | '`' | '$' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out.push('"');
    // The desktop entry format unescapes backslashes once more.
    out.replace('\\', "\\\\")
}

/// Write a state file atomically (temporary file + rename).
pub(super) fn write_state(path: &Path, state: &State) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, settings::serialize(state))?;
    std::fs::rename(tmp, path)
}

fn read_state(path: &Path) -> Result<State, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    settings::parse(&text)
}

/// Save the current state if something changed. Only complete states are
/// saved, never the partial cache of a device that is still being read.
pub fn autosave(ctx: &Ctx) {
    if !ctx.synced.get() || !ctx.dirty.get() || ctx.hold_autosave.get() {
        return;
    }
    match write_state(&state_path(), &ctx.snapshot()) {
        Ok(()) => ctx.dirty.set(false),
        Err(e) => eprintln!("ur824-mixer: cannot save {}: {e}", state_path().display()),
    }
}

pub(super) fn toast_with_action(ctx: &Rc<Ctx>, title: &str, button: &str, timeout: u32, action: impl Fn() + 'static) {
    let Some(overlay) = ctx.toasts.borrow().clone() else { return };
    let toast = adw::Toast::builder().title(title).button_label(button).timeout(timeout).build();
    toast.connect_button_clicked(move |_| action());
    overlay.add_toast(toast);
}

/// Write `target` to the device and offer to undo it.
pub(super) fn apply_state(ctx: &Rc<Ctx>, target: &State, message: impl Fn(usize) -> String) {
    let current = ctx.snapshot();
    let writes = settings::diff(&current, target);
    if writes.is_empty() {
        ctx.message("The device already has these settings");
        return;
    }
    // Previous values of everything we are about to change.
    let previous: State = writes.iter().filter_map(|&(p, c, _)| current.get(&(p, c)).map(|v| ((p, c), *v))).collect();
    for &(p, c, v) in &writes {
        let name = ur824_mixer::params::info(p).map(|i| i.name).unwrap_or("?");
        let old = current.get(&(p, c)).map_or("?".to_string(), |o| o.to_string());
        eprintln!("ur824-mixer: restore {name} [{c}] {old} -> {v}");
    }
    ctx.write_batch(&writes);
    let c = ctx.clone();
    toast_with_action(ctx, &message(writes.len()), "Undo", 8, move || {
        let undo = settings::diff(&c.snapshot(), &previous);
        c.write_batch(&undo);
    });
}

/// Called once per connection when the device has reported all values.
pub fn on_synced(ctx: &Rc<Ctx>) {
    ctx.hold_autosave.set(false);
    let path = state_path();
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // No saved settings yet: save the device's current state.
            ctx.dirty.set(true);
            autosave(ctx);
            return;
        }
        Err(e) => {
            // Never replace a file we could not read.
            eprintln!("ur824-mixer: cannot read {}: {e}", path.display());
            ctx.message(&format!("Cannot read the saved settings ({e}). They are not overwritten."));
            ctx.hold_autosave.set(true);
            return;
        }
    };
    let saved = match settings::parse(&text) {
        Ok(s) => s,
        Err(e) => {
            // Keep the damaged file next to the new one.
            let bad = path.with_extension("json.bad");
            let kept = std::fs::rename(&path, &bad).is_ok();
            eprintln!("ur824-mixer: {} is invalid ({e}); kept as {}", path.display(), bad.display());
            if kept {
                ctx.message(&format!("The saved settings were damaged ({e}) and were kept as {}", bad.display()));
                ctx.dirty.set(true);
                autosave(ctx);
            } else {
                ctx.message(&format!("The saved settings are damaged ({e}). They are not overwritten."));
                ctx.hold_autosave.set(true);
            }
            return;
        }
    };
    let pending = settings::diff(&ctx.snapshot(), &saved);
    if pending.is_empty() {
        return;
    }
    if restore_on_connect() {
        apply_state(ctx, &saved, |n| format!("Restored {n} settings from the last session"));
    } else {
        // Keep the saved file until the user decides: Restore, or change
        // something in the app (values reported by the device, e.g. the
        // OUTPUT LEVEL knob, do not count).
        ctx.hold_autosave.set(true);
        let c = ctx.clone();
        toast_with_action(ctx, "The UR824 differs from your saved settings", "Restore", 0, move || {
            c.hold_autosave.set(false);
            apply_state(&c, &saved, |n| format!("Restored {n} settings"));
        });
    }
}

fn file_filter() -> gio::ListStore {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("UR824 Mixer settings"));
    filter.add_suffix("json");
    // Files saved by earlier versions.
    filter.add_suffix("ur824");
    filter.add_suffix("txt");
    let all = gtk::FileFilter::new();
    all.set_name(Some("All files"));
    all.add_pattern("*");
    let store = gio::ListStore::new::<gtk::FileFilter>();
    store.append(&filter);
    store.append(&all);
    store
}

/// "Save Settings As…"
pub fn save_as(ctx: &Rc<Ctx>, parent: &impl IsA<gtk::Window>) {
    if !ctx.synced.get() {
        ctx.message("Wait until all settings have been read from the device");
        return;
    }
    let dialog = gtk::FileDialog::builder()
        .title("Save Settings")
        .initial_name("UR824 settings.json")
        .filters(&file_filter())
        .modal(true)
        .build();
    let c = ctx.clone();
    dialog.save(Some(parent), gio::Cancellable::NONE, move |res| {
        let Ok(file) = res else { return };
        let Some(path) = file.path() else { return };
        match write_state(&path, &c.snapshot()) {
            Ok(()) => c.message(&format!("Saved to {}", path.display())),
            Err(e) => c.message(&format!("Cannot save: {e}")),
        }
    });
}

/// "Load Settings…"
pub fn load(ctx: &Rc<Ctx>, parent: &impl IsA<gtk::Window>) {
    if ctx.device.borrow().is_none() || !ctx.synced.get() {
        ctx.message("Wait until the UR824 is connected and all settings have been read");
        return;
    }
    let dialog = gtk::FileDialog::builder().title("Load Settings").filters(&file_filter()).modal(true).build();
    let c = ctx.clone();
    dialog.open(Some(parent), gio::Cancellable::NONE, move |res| {
        let Ok(file) = res else { return };
        let Some(path) = file.path() else { return };
        match read_state(&path) {
            Ok(state) => {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                apply_state(&c, &state, move |n| format!("Loaded “{name}” ({n} changes)"));
            }
            Err(e) => c.message(&format!("Cannot load {}: {e}", path.display())),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{exec_quote, parse_prefs_v1};
    use serde_json::Value;

    #[test]
    fn old_preferences_are_read_with_types() {
        let p = parse_prefs_v1("window_width=1644\nwindow_maximized=false\nanalyzer=true\nodd = x y\n");
        assert_eq!(p.get("window_width"), Some(&Value::from(1644)));
        assert_eq!(p.get("window_maximized"), Some(&Value::Bool(false)));
        assert_eq!(p.get("analyzer"), Some(&Value::Bool(true)));
        assert_eq!(p.get("odd"), Some(&Value::from("x y")));
    }

    #[test]
    fn exec_arguments_are_quoted() {
        assert_eq!(exec_quote("/usr/local/bin/ur824-mixer"), "/usr/local/bin/ur824-mixer");
        assert_eq!(exec_quote("/home/u/My Apps/ur824-mixer"), "\"/home/u/My Apps/ur824-mixer\"");
        assert_eq!(exec_quote("/a b/$x"), "\"/a b/\\\\$x\"");
        assert_eq!(exec_quote("/a b/100%"), "\"/a b/100%%\"");
    }
}
