//! Putting the `flint` command on PATH without admin rights.
//!
//! The desktop app ships `flint` next to its own executable. On macOS and
//! Linux it is linked into a folder on PATH that the user can write to
//! (`/usr/local/bin` when writable, else `~/.local/bin`, which is added to
//! the login shell's profile when it is not on PATH yet). On Windows the
//! app's folder is added to the user's own `Path`. Both take effect in new
//! terminals.
use serde::Serialize;
use std::path::{Path, PathBuf};

/// The command's file name on this system.
pub const NAME: &str = if cfg!(windows) { "flint.exe" } else { "flint" };

/// Where `flint` resolves on the PATH a new terminal gets, if anywhere.
/// An app started from the Finder or Start menu has a shorter PATH than a
/// terminal, so this also reads what terminals add (`/etc/paths` on macOS,
/// the user's own `Path` on Windows).
pub fn on_path() -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    dirs.extend(imp::terminal_dirs());
    on_path_in(&std::env::join_paths(dirs).ok()?)
}

fn on_path_in(path: &std::ffi::OsStr) -> Option<PathBuf> {
    std::env::split_paths(path)
        .map(|dir| dir.join(NAME))
        .find(|candidate| candidate.is_file())
}

/// What installing did, for the person to read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    /// The `flint` a new terminal will run.
    pub path: PathBuf,
    /// The shell profile or setting that was changed to put it on PATH,
    /// when one was.
    pub changed: Option<String>,
}

/// Put `binary` (the bundled `flint`) on PATH for this user.
pub fn install(binary: &Path) -> Result<Installed, String> {
    if !binary.is_file() {
        return Err(format!("{} was not found", binary.display()));
    }
    imp::install(binary)
}

#[cfg(unix)]
mod imp {
    use super::*;
    use std::fs;

    pub fn install(binary: &Path) -> Result<Installed, String> {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|h| h.is_absolute())
            .ok_or("no home folder")?;
        // A folder already on PATH that this user may write to, else
        // ~/.local/bin (on PATH by default on most Linux systems).
        let system = PathBuf::from("/usr/local/bin");
        let dir = if writable(&system) && path_has(&system) {
            system
        } else {
            home.join(".local/bin")
        };
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let link = dir.join(NAME);
        if fs::symlink_metadata(&link).is_ok() {
            fs::remove_file(&link).map_err(|e| format!("{}: {e}", link.display()))?;
        }
        std::os::unix::fs::symlink(binary, &link)
            .map_err(|e| format!("{}: {e}", link.display()))?;
        let changed = if path_has(&dir) {
            None
        } else {
            Some(add_to_profile(&home, &dir)?)
        };
        Ok(Installed {
            path: link,
            changed,
        })
    }

    fn path_has(dir: &Path) -> bool {
        std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d == dir))
            || terminal_dirs().iter().any(|d| d == dir)
    }

    /// Folders macOS terminals add to PATH (`/etc/paths`, `/etc/paths.d`).
    pub fn terminal_dirs() -> Vec<PathBuf> {
        if !cfg!(target_os = "macos") {
            return Vec::new();
        }
        let mut files = vec![PathBuf::from("/etc/paths")];
        if let Ok(entries) = fs::read_dir("/etc/paths.d") {
            files.extend(entries.flatten().map(|e| e.path()));
        }
        files
            .iter()
            .filter_map(|f| fs::read_to_string(f).ok())
            .flat_map(|text| {
                text.lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(PathBuf::from)
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    fn writable(dir: &Path) -> bool {
        use std::os::unix::ffi::OsStrExt;
        let Ok(c) = std::ffi::CString::new(dir.as_os_str().as_bytes()) else {
            return false;
        };
        // SAFETY: a valid NUL-terminated path.
        unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 }
    }

    /// Add `dir` to PATH in the login shell's profile, once.
    fn add_to_profile(home: &Path, dir: &Path) -> Result<String, String> {
        let shell = std::env::var("SHELL").unwrap_or_default();
        let profile = if shell.ends_with("zsh") || (cfg!(target_os = "macos") && shell.is_empty()) {
            home.join(".zprofile")
        } else if shell.ends_with("fish") {
            home.join(".config/fish/conf.d/flint.fish")
        } else if cfg!(target_os = "macos") {
            home.join(".bash_profile")
        } else {
            home.join(".profile")
        };
        let shown = dir
            .strip_prefix(home)
            .map(|rest| format!("$HOME/{}", rest.display()))
            .unwrap_or_else(|_| dir.display().to_string());
        let line = if shell.ends_with("fish") {
            format!("fish_add_path \"{shown}\"")
        } else {
            format!("export PATH=\"{shown}:$PATH\"")
        };
        let old = fs::read_to_string(&profile).unwrap_or_default();
        if !old.lines().any(|l| l.trim() == line) {
            if let Some(parent) = profile.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut text = old;
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(&format!("# Added by Flint: the flint command\n{line}\n"));
            fs::write(&profile, text).map_err(|e| format!("{}: {e}", profile.display()))?;
        }
        Ok(profile.display().to_string())
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::process::Command;

    /// The user's own `Path` as stored, which an app started before a
    /// change does not have yet.
    pub fn terminal_dirs() -> Vec<PathBuf> {
        let Ok(out) = Command::new("reg")
            .args(["query", r"HKCU\Environment", "/v", "Path"])
            .output()
        else {
            return Vec::new();
        };
        let text = String::from_utf8_lossy(&out.stdout);
        text.lines()
            .find_map(|l| {
                let l = l.trim();
                l.strip_prefix("Path")
                    .and_then(|rest| rest.trim_start().split_once("REG_"))
                    .and_then(|(_, rest)| rest.split_once(char::is_whitespace))
                    .map(|(_, value)| value.trim().to_owned())
            })
            .map(|value| {
                value
                    .split(';')
                    .filter(|d| !d.is_empty())
                    .map(PathBuf::from)
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn install(binary: &Path) -> Result<Installed, String> {
        let dir = binary.parent().ok_or("no folder")?.to_path_buf();
        // The user's own Path (no admin rights); .NET broadcasts the change
        // so new terminals see it.
        let script = format!(
            "$d = '{}'; $p = [Environment]::GetEnvironmentVariable('Path', 'User'); \
             if (-not $p) {{ $p = '' }}; \
             if (($p -split ';') -notcontains $d) {{ \
               [Environment]::SetEnvironmentVariable('Path', ($p.TrimEnd(';') + ';' + $d).TrimStart(';'), 'User') }}",
            dir.display().to_string().replace('\'', "''")
        );
        let status = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .status()
            .map_err(|e| e.to_string())?;
        if !status.success() {
            return Err(format!("could not update the user Path ({status})"));
        }
        Ok(Installed {
            path: binary.to_path_buf(),
            changed: Some("user Path".into()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_command_on_a_path() {
        let dir = std::env::temp_dir().join(format!("flint-cli-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = std::env::join_paths([dir.clone()]).unwrap();
        assert_eq!(on_path_in(&path), None);
        std::fs::write(dir.join(NAME), "").unwrap();
        assert_eq!(on_path_in(&path), Some(dir.join(NAME)));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
