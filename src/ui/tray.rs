//! Status icon in the top bar (StatusNotifierItem, shown by GNOME's
//! AppIndicator support), so that the app can keep running in the
//! background.

use std::sync::mpsc::Sender;

use ksni::blocking::TrayMethods;
use ksni::menu::StandardItem;
use ksni::{MenuItem, ToolTip};


/// Requests from the tray (handled on the GTK main thread).
pub enum TrayCommand {
    Show,
    Quit,
}

struct Tray {
    tx: Sender<TrayCommand>,
    icon_dir: String,
    status: String,
}

impl ksni::Tray for Tray {
    fn id(&self) -> String {
        "ur824-mixer".into()
    }

    fn title(&self) -> String {
        "UR824 Mixer".into()
    }

    fn category(&self) -> ksni::Category {
        ksni::Category::Hardware
    }

    fn icon_name(&self) -> String {
        super::icons::SYMBOLIC_ICON.into()
    }

    fn icon_theme_path(&self) -> String {
        self.icon_dir.clone()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip { title: "UR824 Mixer".into(), description: self.status.clone(), ..Default::default() }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        let _ = self.tx.send(TrayCommand::Show);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        vec![
            StandardItem {
                label: self.status.clone(),
                enabled: false,
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Show UR824 Mixer".into(),
                activate: Box::new(|t: &mut Self| {
                    let _ = t.tx.send(TrayCommand::Show);
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Quit".into(),
                icon_name: "application-exit-symbolic".into(),
                activate: Box::new(|t: &mut Self| {
                    let _ = t.tx.send(TrayCommand::Quit);
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}

/// Handle to the running status icon.
pub struct StatusIcon {
    handle: ksni::blocking::Handle<Tray>,
}

impl StatusIcon {
    /// Show the icon. Returns `None` if there is no session bus.
    pub fn spawn(tx: Sender<TrayCommand>) -> Option<Self> {
        // The tray host looks the icon up in `icon_theme_path` when the app
        // is not installed.
        let dir = super::icons::install();
        let tray = Tray { tx, icon_dir: dir.display().to_string(), status: "Starting…".into() };
        match tray.spawn() {
            Ok(handle) => Some(Self { handle }),
            Err(e) => {
                eprintln!("ur824-mixer: no status icon: {e}");
                None
            }
        }
    }

    pub fn set_status(&self, status: &str) {
        let s = status.to_string();
        self.handle.update(move |t| {
            if t.status != s {
                t.status = s;
            }
        });
    }
}
