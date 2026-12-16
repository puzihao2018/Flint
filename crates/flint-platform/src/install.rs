//! How this copy of Flint was installed, and so what keeps it up to date.
//!
//! A Linux `.deb` install is updated by apt from Flint's apt repository (the
//! package adds that source itself), so Flint must not replace itself there.
//! Other installs (AppImage, the macOS app, the Windows installer) update
//! themselves from GitHub releases.
use serde::Serialize;
use std::path::Path;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum InstallKind {
    /// Installed from Flint's `.deb`: the running binary belongs to a dpkg package.
    Deb,
    /// Running from an AppImage.
    Appimage,
    /// The macOS app bundle (from the DMG or zip).
    Dmg,
    /// Installed by the Windows (NSIS) installer.
    Nsis,
    /// A development build or a copy Flint cannot place.
    Other,
}

/// What brings new versions of Flint itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdatedBy {
    /// The system package manager (`apt upgrade`, the Software Updater).
    Apt,
    /// Flint's own updater, from GitHub releases.
    Flint,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Install {
    pub kind: InstallKind,
    pub updated_by: UpdatedBy,
    /// The dpkg package that owns the binary, for `.deb` installs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    /// The command that updates this install, where Flint does not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_command: Option<String>,
}

/// How the running executable was installed. Computed once per process.
pub fn current() -> &'static Install {
    static INSTALL: OnceLock<Install> = OnceLock::new();
    INSTALL.get_or_init(|| {
        let exe = std::env::current_exe().ok();
        let (kind, package) = detect(exe.as_deref());
        Install::new(kind, package)
    })
}

impl Install {
    pub fn new(kind: InstallKind, package: Option<String>) -> Self {
        let updated_by = match kind {
            InstallKind::Deb => UpdatedBy::Apt,
            _ => UpdatedBy::Flint,
        };
        let update_command = package
            .as_ref()
            .filter(|_| kind == InstallKind::Deb)
            .map(|p| apt_upgrade_command(p));
        Self {
            kind,
            updated_by,
            package,
            update_command,
        }
    }
}

/// The copyable command that updates one apt package and nothing else.
pub fn apt_upgrade_command(package: &str) -> String {
    format!("sudo apt update && sudo apt install --only-upgrade {package}")
}

#[cfg(target_os = "linux")]
fn detect(exe: Option<&Path>) -> (InstallKind, Option<String>) {
    // The AppImage runtime sets APPIMAGE to the image's path for its payload.
    if std::env::var_os("APPIMAGE").is_some() {
        return (InstallKind::Appimage, None);
    }
    let Some(exe) = exe else {
        return (InstallKind::Other, None);
    };
    match dpkg_owner(exe) {
        Some(package) => (InstallKind::Deb, Some(package)),
        None => (InstallKind::Other, None),
    }
}

/// The dpkg package that owns `path`, asking dpkg itself rather than guessing
/// from the location. Tries the path as run and with symlinks resolved.
#[cfg(target_os = "linux")]
fn dpkg_owner(path: &Path) -> Option<String> {
    let mut candidates = vec![path.to_path_buf()];
    if let Ok(real) = path.canonicalize() {
        if real != path {
            candidates.push(real);
        }
    }
    candidates.into_iter().find_map(|p| {
        let output = std::process::Command::new("dpkg-query")
            .arg("--search")
            .arg(&p)
            .stderr(std::process::Stdio::null())
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        parse_dpkg_search(&String::from_utf8_lossy(&output.stdout), &p)
    })
}

/// Reads `dpkg-query --search` output (`package[:arch][, other]: /path`) for
/// the line that names exactly `path`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_dpkg_search(output: &str, path: &Path) -> Option<String> {
    output.lines().find_map(|line| {
        let (packages, file) = line.rsplit_once(": ")?;
        if Path::new(file.trim()) != path {
            return None;
        }
        // Diversions read "diversion by x from: /path"; they are not owners.
        if packages.starts_with("diversion by") {
            return None;
        }
        let first = packages.split(", ").next()?.trim();
        let name = first.split(':').next()?.trim();
        (!name.is_empty()).then(|| name.to_string())
    })
}

#[cfg(target_os = "macos")]
fn detect(exe: Option<&Path>) -> (InstallKind, Option<String>) {
    let in_bundle = exe.is_some_and(|e| e.to_string_lossy().contains(".app/Contents/MacOS/"));
    (
        if in_bundle {
            InstallKind::Dmg
        } else {
            InstallKind::Other
        },
        None,
    )
}

#[cfg(windows)]
fn detect(exe: Option<&Path>) -> (InstallKind, Option<String>) {
    // The NSIS installer puts its uninstaller next to the app.
    let installed = exe
        .and_then(Path::parent)
        .is_some_and(|dir| dir.join("uninstall.exe").is_file());
    (
        if installed {
            InstallKind::Nsis
        } else {
            InstallKind::Other
        },
        None,
    )
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn detect(_exe: Option<&Path>) -> (InstallKind, Option<String>) {
    (InstallKind::Other, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_owning_package() {
        let path = Path::new("/usr/bin/flint");
        assert_eq!(
            parse_dpkg_search("flint: /usr/bin/flint\n", path).as_deref(),
            Some("flint")
        );
        assert_eq!(
            parse_dpkg_search("flint:amd64: /usr/bin/flint\n", path).as_deref(),
            Some("flint")
        );
        assert_eq!(
            parse_dpkg_search(
                "diversion by x from: /usr/bin/flint\nflint: /usr/bin/flint\n",
                path
            )
            .as_deref(),
            Some("flint")
        );
        assert_eq!(parse_dpkg_search("other: /usr/bin/other\n", path), None);
    }

    #[test]
    fn deb_installs_are_updated_by_apt() {
        let deb = Install::new(InstallKind::Deb, Some("flint".into()));
        assert_eq!(deb.updated_by, UpdatedBy::Apt);
        assert_eq!(
            deb.update_command.as_deref(),
            Some("sudo apt update && sudo apt install --only-upgrade flint")
        );
        let json = serde_json::to_value(&deb).unwrap();
        assert_eq!(json["kind"], "deb");
        assert_eq!(json["updatedBy"], "apt");
        let app = Install::new(InstallKind::Appimage, None);
        assert_eq!(app.updated_by, UpdatedBy::Flint);
        assert_eq!(app.update_command, None);
    }
}
