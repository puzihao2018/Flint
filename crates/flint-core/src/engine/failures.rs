//! Plain-words help for the most common install and start failures.
//!
//! A failed step often only says "exited with 1"; the reason is in the log.
//! [`Engine::explain`] reads the end of the service log and, when it
//! recognises a common cause, replaces the error with a specific message that
//! says what to do next. Every such message has a code starting with `fail_`
//! and the original error as `error`, and carries `retry: "resume"`: trying again
//! resumes, because finished downloads (packages, archives, models) are kept.
//!
//! Covered: `fail_no_network`, `fail_download_interrupted`, `fail_disk_full`,
//! `fail_missing_library`. A taken port already has its own messages
//! (`port_in_use`, `port_in_use_by` with `suggestedPort`, and
//! `startup_failed` when the app reports it), so those stay as they are.
use super::*;

/// How much of the log end to read.
const TAIL: u64 = 64 * 1024;

const DISK_FULL: &[&str] = &[
    "no space left on device",
    "os error 28",
    "enospc",
    "not enough space on the disk",
    "os error 112",
    "disk quota exceeded",
];
/// Signs that a transfer started and then broke off.
const INTERRUPTED: &[&str] = &[
    "incompleteread",
    "chunkedencodingerror",
    "connection reset",
    "connection broken",
    "connection aborted",
    "readtimeout",
    "read timed out",
    "unexpected eof",
    "error decoding response body",
    "end of file before message length reached",
    "connection closed before message completed",
];
/// Signs that the network (or DNS) could not be reached at all.
const OFFLINE: &[&str] = &[
    "temporary failure in name resolution",
    "name or service not known",
    "nodename nor servname provided",
    "getaddrinfo failed",
    "failed to lookup address",
    "dns error",
    "could not resolve host",
    "network is unreachable",
    "no route to host",
    "connecttimeout",
    "connect timeout",
    "connection timed out",
    "tcp connect error",
    "failed to establish a new connection",
    "max retries exceeded",
    "error sending request",
    "no such host is known",
    "we couldn't connect to",
];

impl Engine {
    /// The error a service shows after a failed install or start: `error`
    /// itself, or a specific `fail_*` message when the log shows a common
    /// cause.
    pub(crate) fn explain(&self, c: &Config, error: Message, since: u64) -> Message {
        let code = error.code();
        if code.starts_with("fail_")
            || code.starts_with("port_in_use")
            || code == "startup_failed"
            || matches!(code, "task_cancelled" | "operation_cancelled")
        {
            return error;
        }
        let tail = read_tail(&self.instance_dir(&c.id).join("service.log"), since);
        let text = format!("{}\n{tail}", error.render("en")).to_lowercase();
        let has = |list: &[&str]| list.iter().any(|s| text.contains(s));
        let found = if has(DISK_FULL) {
            let free = flint_platform::disk::free_bytes(&self.root).unwrap_or(0);
            msg!(
                "fail_disk_full",
                free = format!("{:.1} GB", free as f64 / 1e9),
                folder = self.root.display().to_string(),
                error = &error
            )
        } else if let Some(library) = missing_library(&tail) {
            let hint = install_hint(&library);
            msg!(
                "fail_missing_library",
                library = &library,
                hint = hint,
                error = &error
            )
        } else if has(INTERRUPTED) {
            msg!("fail_download_interrupted", error = &error)
        } else if has(OFFLINE) {
            msg!("fail_no_network", error = &error)
        } else {
            return error;
        };
        found.with("retry", "resume")
    }
}

/// The log from `since` (when this attempt began), at most its last [`TAIL`]
/// bytes; the whole end when the log was rotated meanwhile.
fn read_tail(path: &Path, since: u64) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut file) = fs::File::open(path) else {
        return String::new();
    };
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let since = if since > len { 0 } else { since };
    let _ = file.seek(SeekFrom::Start(since.max(len.saturating_sub(TAIL))));
    let mut bytes = Vec::new();
    let _ = file.read_to_end(&mut bytes);
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The shared library a process could not load, from the loader's message
/// on Linux, macOS or Windows.
fn missing_library(log: &str) -> Option<String> {
    let token = |s: &str| {
        s.trim_start_matches([' ', ':', '\'', '"'])
            .split(|c: char| c.is_whitespace() || matches!(c, ':' | '\'' | '"' | ','))
            .next()
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
    };
    for line in log.lines().rev() {
        // Linux: "error while loading shared libraries: libGL.so.1: cannot open..."
        if let Some(rest) = line.split("error while loading shared libraries").nth(1) {
            return token(rest);
        }
        // Python: "ImportError: libGL.so.1: cannot open shared object file"
        if line.contains("cannot open shared object file") {
            let before = line.split(": cannot open shared object file").next()?;
            return before
                .rsplit([' ', ':'])
                .find(|t| !t.is_empty())
                .map(str::to_owned);
        }
        // macOS: "Library not loaded: /opt/homebrew/opt/libomp/lib/libomp.dylib"
        if let Some(rest) = line.split("Library not loaded").nth(1) {
            let path = token(rest)?;
            return Some(path.rsplit('/').next().unwrap_or(&path).to_owned());
        }
        // Windows: "ImportError: DLL load failed while importing _C: ..."
        if line.contains("DLL load failed") {
            return Some(
                line.split("while importing")
                    .nth(1)
                    .and_then(token)
                    .map(|m| format!("a DLL needed by {m}"))
                    .unwrap_or_else(|| "a DLL".into()),
            );
        }
    }
    None
}

/// What to install for libraries Flint's apps commonly miss.
fn install_hint(library: &str) -> String {
    let known: &[(&str, &str, &str)] = &[
        (
            "libGL.so",
            "sudo apt install libgl1",
            "sudo dnf install mesa-libGL",
        ),
        (
            "libglib-2.0.so",
            "sudo apt install libglib2.0-0",
            "sudo dnf install glib2",
        ),
        (
            "libgomp.so",
            "sudo apt install libgomp1",
            "sudo dnf install libgomp",
        ),
        (
            "libsndfile.so",
            "sudo apt install libsndfile1",
            "sudo dnf install libsndfile",
        ),
        (
            "libvulkan.so",
            "sudo apt install libvulkan1",
            "sudo dnf install vulkan-loader",
        ),
        ("libcuda.so", "the NVIDIA driver", "the NVIDIA driver"),
        (
            "libstdc++.so",
            "sudo apt install libstdc++6",
            "sudo dnf install libstdc++",
        ),
    ];
    for (prefix, apt, dnf) in known {
        if library.starts_with(prefix) {
            return if apt.starts_with("sudo") {
                format!("{apt} (Ubuntu, Debian) or {dnf} (Fedora)")
            } else {
                (*apt).to_owned()
            };
        }
    }
    if library.ends_with(".dylib") && library.contains("omp") {
        return "brew install libomp".into();
    }
    if library.starts_with("a DLL") {
        return "the latest Microsoft Visual C++ Redistributable (x64)".into();
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::Param;

    #[test]
    fn missing_libraries_are_named_on_each_system() {
        let linux = "python: error while loading shared libraries: libGL.so.1: cannot open shared object file: No such file or directory";
        assert_eq!(missing_library(linux).as_deref(), Some("libGL.so.1"));
        let py =
            "ImportError: libgomp.so.1: cannot open shared object file: No such file or directory";
        assert_eq!(missing_library(py).as_deref(), Some("libgomp.so.1"));
        let mac = "dyld[123]: Library not loaded: /opt/homebrew/opt/libomp/lib/libomp.dylib";
        assert_eq!(missing_library(mac).as_deref(), Some("libomp.dylib"));
        let win = "ImportError: DLL load failed while importing _C: The specified module could not be found.";
        assert_eq!(missing_library(win).as_deref(), Some("a DLL needed by _C"));
        assert!(install_hint("libGL.so.1").starts_with("sudo apt install libgl1"));
        assert_eq!(install_hint("libomp.dylib"), "brew install libomp");
        assert!(missing_library("all good").is_none());
    }

    #[test]
    fn common_failures_get_specific_messages() {
        let root = tempfile::tempdir().unwrap();
        let engine = Engine::new(root.path().to_path_buf(), root.path().join("no-uv")).unwrap();
        let id = engine.add_release("docling", "1.42.0").unwrap();
        let c = engine.view(&id).unwrap().config;
        let log = engine.instance_dir(&id).join("service.log");
        fs::create_dir_all(log.parent().unwrap()).unwrap();
        let step = || msg!("step_failed", label = "Install", exit = "exit status: 1");
        let cases = [
            (
                "OSError: [Errno 28] No space left on device",
                "fail_disk_full",
            ),
            (
                "requests.exceptions.ChunkedEncodingError: Connection broken: IncompleteRead",
                "fail_download_interrupted",
            ),
            (
                "error: Failed to fetch: dns error: failed to lookup address information",
                "fail_no_network",
            ),
            (
                "error while loading shared libraries: libGL.so.1: cannot open",
                "fail_missing_library",
            ),
            ("Traceback: KeyError 'x'", "step_failed"),
        ];
        for (line, code) in cases {
            fs::write(&log, format!("starting\n{line}\n")).unwrap();
            let got = engine.explain(&c, step(), 0);
            assert_eq!(got.code(), code, "{line}");
            if code != "step_failed" {
                assert_eq!(got.param("retry"), Some(&Param::Text("resume".into())));
                assert_eq!(got.param("error"), Some(&Param::Message(Box::new(step()))));
            }
        }
        // Only this attempt's output counts.
        fs::write(&log, "OSError: [Errno 28] No space left on device\n").unwrap();
        let mark = fs::metadata(&log).unwrap().len();
        assert_eq!(engine.explain(&c, step(), mark).code(), "step_failed");
        // Already specific errors stay as they are.
        assert_eq!(
            engine.explain(&c, msg!("port_in_use", port = 1), 0).code(),
            "port_in_use"
        );
        engine.shutdown();
    }
}
