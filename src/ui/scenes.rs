//! Scenes: named snapshots of the mixer and effect settings, like the scenes
//! of dspMixFx. A scene holds what the device itself counts as a scene (its
//! `F_CurrentScene` dump block): inputs, DAW returns, masters, effects and
//! REV-X – but not the output routing and the system settings, so recalling a
//! scene never changes which mix plays on which output.
//!
//! Scenes are settings files (JSON, see `settings`) in
//! `~/.config/ur824-mixer/scenes/<name>.scene`.
//! Ctrl+1 … Ctrl+9 recall the first nine scenes (sorted by name).

use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;

use super::ctx::Ctx;
use super::persist;
use ur824_mixer::settings;

const EXT: &str = "scene";
/// Scenes that have a keyboard shortcut (Ctrl+1 … Ctrl+9).
pub const SHORTCUTS: usize = 9;

fn dir() -> PathBuf {
    persist::config_dir().join("scenes")
}

/// A scene name that is safe as a file name.
fn clean_name(name: &str) -> String {
    let n: String = name
        .trim()
        .chars()
        .map(|c| if matches!(c, '/' | '\\' | '\0') || c.is_control() { '-' } else { c })
        .take(60)
        .collect();
    n.trim_start_matches('.').trim().to_string()
}

fn path(name: &str) -> PathBuf {
    dir().join(format!("{}.{EXT}", clean_name(name)))
}

/// Names of the stored scenes, sorted (case-insensitive).
pub fn list() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == EXT))
        .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

fn ready(ctx: &Ctx) -> bool {
    if ctx.device.borrow().is_none() || !ctx.synced.get() {
        ctx.message("Wait until the UR824 is connected and all settings have been read");
        return false;
    }
    true
}

/// Store the current mixer and effect settings as scene `name`.
pub fn store(ctx: &Rc<Ctx>, name: &str) {
    if !ready(ctx) {
        return;
    }
    let name = clean_name(name);
    if name.is_empty() {
        return;
    }
    let p = path(&name);
    let previous = std::fs::read(&p).ok();
    if let Err(e) = persist::write_state(&p, &settings::scene(&ctx.snapshot())) {
        ctx.message(&format!("Cannot store the scene: {e}"));
        return;
    }
    match previous {
        Some(old) => persist::toast_with_action(ctx, &format!("Scene “{name}” updated"), "Undo", 6, move || {
            let _ = std::fs::write(&p, &old);
        }),
        None => ctx.message(&format!("Scene “{name}” stored")),
    }
}

/// Write scene `name` to the device (with an Undo button).
pub fn recall(ctx: &Rc<Ctx>, name: &str) {
    if !ready(ctx) {
        return;
    }
    let text = match std::fs::read_to_string(path(name)) {
        Ok(t) => t,
        Err(e) => return ctx.message(&format!("Cannot read scene “{name}”: {e}")),
    };
    match settings::parse(&text) {
        // Only the scene part, also if the file holds more.
        Ok(state) => {
            let name = name.to_string();
            persist::apply_state(ctx, &settings::scene(&state), move |n| format!("Scene “{name}” recalled ({n} changes)"));
        }
        Err(e) => ctx.message(&format!("Scene “{name}” is damaged: {e}")),
    }
}

/// Recall the scene at `index` (0-based, in [`list`] order).
pub fn recall_index(ctx: &Rc<Ctx>, index: usize) {
    match list().get(index) {
        Some(name) => recall(ctx, name),
        None => ctx.message(&format!("There is no scene {}", index + 1)),
    }
}

fn delete(ctx: &Rc<Ctx>, name: &str) {
    let p = path(name);
    let Ok(old) = std::fs::read(&p) else { return };
    if let Err(e) = std::fs::remove_file(&p) {
        return ctx.message(&format!("Cannot delete the scene: {e}"));
    }
    persist::toast_with_action(ctx, &format!("Scene “{name}” deleted"), "Undo", 6, move || {
        let _ = std::fs::write(&p, &old);
    });
}

struct Ui {
    ctx: Rc<Ctx>,
    list: gtk::Box,
    popover: gtk::Popover,
}

fn rebuild(ui: &Rc<Ui>) {
    while let Some(child) = ui.list.first_child() {
        ui.list.remove(&child);
    }
    let names = list();
    if names.is_empty() {
        let l = gtk::Label::new(Some("No scenes yet"));
        l.add_css_class("dim-label");
        l.set_margin_top(6);
        l.set_margin_bottom(6);
        ui.list.append(&l);
    }
    for (i, name) in names.iter().enumerate() {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        let inner = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let key = gtk::Label::new(Some(&if i < SHORTCUTS { format!("Ctrl+{}", i + 1) } else { String::new() }));
        key.add_css_class("scene-key");
        key.set_width_chars(6);
        key.set_xalign(0.0);
        let label = gtk::Label::new(Some(name));
        label.set_xalign(0.0);
        label.set_hexpand(true);
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        inner.append(&key);
        inner.append(&label);
        let recall_btn = gtk::Button::builder().child(&inner).hexpand(true).tooltip_text("Recall this scene").build();
        recall_btn.add_css_class("flat");
        let (u, n) = (ui.clone(), name.clone());
        recall_btn.connect_clicked(move |_| {
            u.popover.popdown();
            recall(&u.ctx, &n);
        });
        let del = gtk::Button::from_icon_name("user-trash-symbolic");
        del.add_css_class("flat");
        del.set_tooltip_text(Some("Delete this scene"));
        let (u, n) = (ui.clone(), name.clone());
        del.connect_clicked(move |_| {
            delete(&u.ctx, &n);
            rebuild(&u);
        });
        row.append(&recall_btn);
        row.append(&del);
        ui.list.append(&row);
    }
}

/// The SCENES button of the header bar.
pub fn button(ctx: &Rc<Ctx>) -> gtk::MenuButton {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.set_margin_top(6);
    content.set_margin_bottom(6);
    content.set_margin_start(6);
    content.set_margin_end(6);
    content.set_width_request(320);

    let store_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let entry = gtk::Entry::builder().placeholder_text("Name of a new scene").hexpand(true).build();
    let store_btn = gtk::Button::with_label("Store");
    store_btn.add_css_class("suggested-action");
    store_btn.set_tooltip_text(Some("Store the current mixer and effect settings under this name"));
    store_row.append(&entry);
    store_row.append(&store_btn);
    content.append(&store_row);

    let list_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let scroller = gtk::ScrolledWindow::builder()
        .child(&list_box)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(360)
        .build();
    content.append(&scroller);

    let note = gtk::Label::new(Some(
        "A scene holds the mixer and effect settings. Recalling it does not change the output routing or the system settings.",
    ));
    note.add_css_class("dim-label");
    note.add_css_class("caption");
    note.set_wrap(true);
    note.set_xalign(0.0);
    note.set_max_width_chars(40);
    content.append(&note);

    let popover = gtk::Popover::builder().child(&content).build();
    // Reachable by name, e.g. for documentation screenshots (UR824_POPUP=scenes).
    ctx.popovers.borrow_mut().insert("scenes".into(), popover.clone());
    let ui = Rc::new(Ui { ctx: ctx.clone(), list: list_box, popover: popover.clone() });

    let store_now = {
        let (u, e) = (ui.clone(), entry.clone());
        move || {
            let text = e.text().to_string();
            let name = if text.trim().is_empty() { next_free_name() } else { text };
            store(&u.ctx, &name);
            e.set_text("");
            rebuild(&u);
        }
    };
    let s = store_now.clone();
    store_btn.connect_clicked(move |_| s());
    entry.connect_activate(move |_| store_now());
    let u = ui.clone();
    popover.connect_show(move |_| rebuild(&u));

    let btn = gtk::MenuButton::builder()
        .label("SCENES")
        .popover(&popover)
        .tooltip_text("Store and recall scenes (mixer and effect settings) – Ctrl+1 … Ctrl+9")
        .valign(gtk::Align::Center)
        .build();
    btn.add_css_class("scenes-btn");
    btn
}

/// "Scene 1", "Scene 2", … – the first name that is not taken.
fn next_free_name() -> String {
    let taken = list();
    (1..).map(|n| format!("Scene {n}")).find(|n| !taken.iter().any(|t| t.eq_ignore_ascii_case(n))).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::clean_name;

    #[test]
    fn names_are_safe_file_names() {
        assert_eq!(clean_name("  Verse 1 "), "Verse 1");
        assert_eq!(clean_name("a/b\\c"), "a-b-c");
        assert_eq!(clean_name("../../etc"), "-..-etc");
        assert_eq!(clean_name("..hidden"), "hidden");
        assert_eq!(clean_name(&"x".repeat(100)).len(), 60);
    }
}
