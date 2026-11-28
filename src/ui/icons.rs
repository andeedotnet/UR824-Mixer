//! The app icons. They are bundled into the binary and written to a cache
//! directory that is added to the icon theme, so that the header, the window
//! and the top-bar icon look right also when the app is not installed.

use std::path::PathBuf;

pub const APP_ICON: &str = "io.github.ur824_mixer.UR824Mixer";
pub const SYMBOLIC_ICON: &str = "io.github.ur824_mixer.UR824Mixer-symbolic";

const APP_SVG: &str = include_str!("../../data/io.github.ur824_mixer.UR824Mixer.svg");
const SYMBOLIC_SVG: &str = include_str!("../../data/io.github.ur824_mixer.UR824Mixer-symbolic.svg");

/// `$XDG_CACHE_HOME/ur824-mixer/icons` (or `~/.cache/ur824-mixer/icons`).
pub fn dir() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache"))
        .join("ur824-mixer")
        .join("icons")
}

/// Write the bundled icons (if changed) and return their directory.
pub fn install() -> PathBuf {
    let dir = dir();
    let _ = std::fs::create_dir_all(&dir);
    for (name, svg) in [(APP_ICON, APP_SVG), (SYMBOLIC_ICON, SYMBOLIC_SVG)] {
        let path = dir.join(format!("{name}.svg"));
        if std::fs::read_to_string(&path).ok().as_deref() != Some(svg) {
            let _ = std::fs::write(&path, svg);
        }
    }
    dir
}
