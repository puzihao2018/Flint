//! Building commands the way the user's own terminal would run them.
//!
//! A GUI app does not inherit the PATH a user sets up in their shell profile
//! (nvm, Homebrew, uv, pyenv). On Unix, Flint therefore runs commands through a
//! login shell. On Windows, PATH comes from the registry, so the program is
//! looked up directly, including `.cmd` and `.bat` shims such as `npm`.
use std::process::Command;

/// Runs `script` as shell source: `<login shell> -lc` on Unix, `cmd.exe /C` on Windows.
/// Only for the legacy free-form `command` field; the script is trusted user input.
pub fn script(script: &str) -> Command {
    #[cfg(unix)]
    {
        let mut cmd = Command::new(login_shell());
        cmd.args(["-lc", script]);
        cmd
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new("cmd.exe");
        // cmd.exe does not follow the C runtime quoting rules that `arg` applies,
        // so pass the line verbatim. /S strips exactly the outer pair of quotes.
        cmd.raw_arg(format!("/D /S /C \"{script}\""));
        cmd
    }
}

/// Runs `program` with arguments added by the caller as data, never as shell source.
/// The program is resolved with the user's login PATH on Unix and with
/// PATH + PATHEXT on Windows.
pub fn program(program: &str) -> Command {
    #[cfg(unix)]
    {
        let mut cmd = Command::new(login_shell());
        // "$@" keeps every argument boundary; the program name is positional data.
        cmd.args(["-lc", "exec \"$@\"", "flint-run", program]);
        cmd
    }
    #[cfg(windows)]
    {
        Command::new(resolve_windows(program).unwrap_or_else(|| program.into()))
    }
}

/// The shell used for PATH lookup: the user's `$SHELL` when it is a POSIX shell,
/// otherwise zsh (the macOS default) or `/bin/sh`.
#[cfg(unix)]
pub fn login_shell() -> std::path::PathBuf {
    use std::path::{Path, PathBuf};
    const POSIX: [&str; 5] = ["sh", "bash", "zsh", "dash", "ksh"];
    if let Some(shell) = std::env::var_os("SHELL").map(PathBuf::from) {
        let posix = shell
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| POSIX.contains(&n));
        if shell.is_absolute() && posix && shell.is_file() {
            return shell;
        }
    }
    if Path::new("/bin/zsh").is_file() {
        "/bin/zsh".into()
    } else {
        "/bin/sh".into()
    }
}

/// Finds `program` on PATH, trying each PATHEXT extension, like cmd.exe does.
#[cfg(windows)]
pub fn resolve_windows(program: &str) -> Option<std::path::PathBuf> {
    use std::path::{Path, PathBuf};
    let extensions: Vec<String> = std::env::var("PATHEXT")
        .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into())
        .split(';')
        .filter(|e| !e.is_empty())
        .map(|e| e.to_ascii_lowercase())
        .collect();
    let candidates = |base: &Path| -> Option<PathBuf> {
        if base.extension().is_some() && base.is_file() {
            return Some(base.to_path_buf());
        }
        extensions
            .iter()
            .map(|ext| PathBuf::from(format!("{}{ext}", base.display())))
            .find(|p| p.is_file())
    };
    let path = Path::new(program);
    if path.is_absolute() || program.contains(['\\', '/']) {
        return candidates(path);
    }
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>())
        .find_map(|dir| candidates(&dir.join(program)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    #[test]
    fn arguments_stay_literal() {
        let literal = "a b ' \" ; $(echo nope) `echo nope` & echo nope";
        let out = program("printf").args(["%s", literal]).output().unwrap();
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout), literal);
    }
    #[cfg(windows)]
    #[test]
    fn programs_resolve_with_pathext() {
        let cmd = resolve_windows("cmd").expect("cmd on PATH");
        assert!(cmd
            .to_string_lossy()
            .to_ascii_lowercase()
            .ends_with("cmd.exe"));
        assert!(resolve_windows("flint-no-such-program").is_none());
    }
    #[test]
    fn scripts_run_through_the_shell() {
        let out = script("echo flint-ok").output().unwrap();
        assert!(out.status.success());
        assert!(String::from_utf8_lossy(&out.stdout).contains("flint-ok"));
    }
    #[cfg(windows)]
    #[test]
    fn quoted_script_survives_cmd() {
        let out = script("echo \"a b\"").output().unwrap();
        assert!(String::from_utf8_lossy(&out.stdout).contains("\"a b\""));
    }
}
