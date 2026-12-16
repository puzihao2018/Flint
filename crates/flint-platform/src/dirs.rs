//! Where Flint keeps its data, computed without a GUI toolkit so that a CLI
//! and the desktop app agree on the same folder.
use std::path::PathBuf;

/// The bundle identifier; the data folder is named after it on every OS.
pub const APP_IDENTIFIER: &str = "local.flint.services";

/// The data folder: `FLINT_DATA_DIR` if set, otherwise the per-user
/// application data folder the desktop app uses.
///
/// - macOS: `~/Library/Application Support/local.flint.services`
/// - Linux: `$XDG_DATA_HOME/local.flint.services` (default `~/.local/share/...`)
/// - Windows: `%APPDATA%\local.flint.services`
pub fn data_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("FLINT_DATA_DIR").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    system_data_dir().map(|base| base.join(APP_IDENTIFIER))
}

/// The user's home folder (`HOME`, or `USERPROFILE` on Windows).
pub fn home() -> Option<PathBuf> {
    absolute_env(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
}

fn absolute_env(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

#[cfg(target_os = "macos")]
fn system_data_dir() -> Option<PathBuf> {
    absolute_env("HOME").map(|home| home.join("Library/Application Support"))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn system_data_dir() -> Option<PathBuf> {
    absolute_env("XDG_DATA_HOME").or_else(|| absolute_env("HOME").map(|h| h.join(".local/share")))
}

#[cfg(windows)]
fn system_data_dir() -> Option<PathBuf> {
    absolute_env("APPDATA")
}

#[cfg(test)]
mod tests {
    #[test]
    fn data_dir_is_named_after_the_app() {
        if std::env::var_os("FLINT_DATA_DIR").is_none() {
            let dir = super::data_dir().expect("a home folder");
            assert!(dir.is_absolute());
            assert!(dir.ends_with(super::APP_IDENTIFIER));
        }
    }
}
