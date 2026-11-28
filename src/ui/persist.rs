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

type Prefs = Map<String, Value>;

/// What is on disk at a settings path.
#[derive(Debug)]
enum PrefsFile {
    Missing,
    Ok(Prefs),
    /// Readable, but not a JSON object (the reason).
    Damaged(String),
    /// Could not be read (permissions, I/O error).
    Unreadable(std::io::Error),
}

fn load_prefs(path: &Path) -> PrefsFile {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return PrefsFile::Missing,
        Err(e) => return PrefsFile::Unreadable(e),
    };
    let Ok(text) = String::from_utf8(bytes) else { return PrefsFile::Damaged("not UTF-8 text".into()) };
    match serde_json::from_str(settings::strip_bom(&text)) {
        Ok(Value::Object(map)) => PrefsFile::Ok(map),
        Ok(_) => PrefsFile::Damaged("not a JSON object".into()),
        Err(e) => PrefsFile::Damaged(e.to_string()),
    }
}

/// The stored preferences (none if the file is missing or cannot be used).
fn read_prefs() -> Prefs {
    match load_prefs(&prefs_path()) {
        PrefsFile::Ok(map) => map,
        _ => Prefs::new(),
    }
}

fn pref_bool(key: &str, default: bool) -> bool {
    read_prefs().get(key).and_then(Value::as_bool).unwrap_or(default)
}

fn pref_i32(key: &str) -> Option<i32> {
    read_prefs().get(key)?.as_i64().and_then(|v| i32::try_from(v).ok())
}

/// Change preferences. A file that is damaged or cannot be read is never
/// overwritten (see [`ensure_prefs`]).
fn set_prefs(values: Vec<(&str, Value)>) {
    let path = prefs_path();
    let mut prefs = match load_prefs(&path) {
        PrefsFile::Ok(map) => map,
        PrefsFile::Missing => Prefs::new(),
        PrefsFile::Damaged(e) => return eprintln!("ur824-mixer: {} is damaged ({e}); not overwritten", path.display()),
        PrefsFile::Unreadable(e) => return eprintln!("ur824-mixer: cannot read {} ({e}); not overwritten", path.display()),
    };
    for (k, v) in values {
        prefs.insert(k.to_string(), v);
    }
    let text = serde_json::to_string_pretty(&Value::Object(prefs)).unwrap_or_default() + "\n";
    if let Err(e) = write_atomic(&path, text.as_bytes()) {
        eprintln!("ur824-mixer: cannot save {}: {e}", path.display());
    }
}

fn set_pref_bool(key: &str, value: bool) {
    set_prefs(vec![(key, Value::Bool(value))]);
}

/// Make sure `preferences.json` exists, with the values in effect. A damaged
/// file is kept as `preferences.json.bad` and replaced by the defaults; a
/// file that cannot be read is left alone. Returns a message for the user
/// if something was wrong.
pub fn ensure_prefs() -> Option<String> {
    let path = prefs_path();
    let warning = match load_prefs(&path) {
        PrefsFile::Ok(_) => return None,
        PrefsFile::Missing => None,
        PrefsFile::Unreadable(e) => {
            return Some(format!("Cannot read the preferences ({e}). Changes to them are not saved."));
        }
        PrefsFile::Damaged(e) => {
            let bad = path.with_extension("json.bad");
            if let Err(re) = std::fs::rename(&path, &bad) {
                return Some(format!("The preferences are damaged ({e}) and could not be moved aside ({re}). They are not overwritten."));
            }
            eprintln!("ur824-mixer: {} was damaged ({e}); kept as {}", path.display(), bad.display());
            Some(format!("The preferences were damaged ({e}) and were kept as {}. Using the defaults.", bad.display()))
        }
    };
    set_prefs(vec![
        ("analyzer", Value::Bool(analyzer_enabled())),
        ("restore_on_connect", Value::Bool(restore_on_connect())),
        ("run_in_background", Value::Bool(run_in_background())),
    ]);
    warning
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

/// Replace `path` atomically: write a new temporary file next to it (never
/// an existing file), flush it to disk, then rename it over the target.
pub(super) fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    let written = file.write_all(data).and_then(|()| file.sync_all()).and_then(|()| std::fs::rename(&tmp, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp); // ours: created above
    }
    written
}

/// Write a settings file atomically.
pub(super) fn write_state(path: &Path, state: &State) -> std::io::Result<()> {
    write_atomic(path, settings::serialize(state).as_bytes())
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
    use super::{exec_quote, load_prefs, write_atomic, PrefsFile};
    use serde_json::Value;
    use std::path::PathBuf;

    /// A fresh directory for one test.
    fn test_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ur824-mixer-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn preferences_files_are_classified() {
        let d = test_dir("prefs");
        let p = d.join("preferences.json");
        assert!(matches!(load_prefs(&p), PrefsFile::Missing));
        std::fs::write(&p, "\u{feff}{\"analyzer\": true}").unwrap();
        match load_prefs(&p) {
            PrefsFile::Ok(m) => assert_eq!(m.get("analyzer"), Some(&Value::Bool(true))),
            other => panic!("{other:?}"),
        }
        for bad in [&b"{\"analyzer\": true,}"[..], b"[1, 2]", b"\xff\xfe{}"] {
            std::fs::write(&p, bad).unwrap();
            assert!(matches!(load_prefs(&p), PrefsFile::Damaged(_)), "{bad:?}");
        }
        // A directory in place of the file cannot be read (and is not "missing").
        std::fs::remove_file(&p).unwrap();
        std::fs::create_dir(&p).unwrap();
        assert!(matches!(load_prefs(&p), PrefsFile::Unreadable(_)));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn atomic_write_leaves_other_files_alone() {
        let d = test_dir("atomic");
        let target = d.join("Live.json");
        let unrelated = d.join("Live.tmp");
        std::fs::write(&unrelated, "keep me").unwrap();
        std::fs::write(&target, "old").unwrap();
        write_atomic(&target, b"new").unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(&unrelated).unwrap(), "keep me");
        let mut names: Vec<String> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, ["Live.json", "Live.tmp"]);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn exec_arguments_are_quoted() {
        assert_eq!(exec_quote("/usr/local/bin/ur824-mixer"), "/usr/local/bin/ur824-mixer");
        assert_eq!(exec_quote("/home/u/My Apps/ur824-mixer"), "\"/home/u/My Apps/ur824-mixer\"");
        assert_eq!(exec_quote("/a b/$x"), "\"/a b/\\\\$x\"");
        assert_eq!(exec_quote("/a b/100%"), "\"/a b/100%%\"");
    }
}
