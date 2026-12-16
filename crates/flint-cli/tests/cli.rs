//! Drives the real `flint` binary against a `flint serve` in a temp folder.
use serde_json::Value;
use std::{
    io::{BufRead, BufReader},
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
};

fn flint(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_flint"))
        .arg("--json")
        .arg("--data-dir")
        .arg(root)
        .args(args)
        .output()
        .unwrap()
}
fn json(output: &Output) -> Value {
    let text = String::from_utf8_lossy(&output.stdout);
    serde_json::from_str(text.trim())
        .unwrap_or_else(|e| panic!("{e}: {text}\n{}", String::from_utf8_lossy(&output.stderr)))
}
struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn agents_can_add_start_inspect_stop_and_remove_a_service() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");

    // Nothing hosts the folder yet.
    let out = flint(&data, &["status"]);
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(json(&out)["error"]["code"], "not_running");
    // The catalog is built in, so it works without a host.
    let out = flint(&data, &["catalog"]);
    assert!(out.status.success());
    let offline = json(&out);
    assert!(offline
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["id"] == "mineru" && p["releases"].as_array().unwrap().len() >= 2));

    // Tests stay offline: no online catalog checks.
    let out = flint(&data, &["catalog-online", "off"]);
    assert_eq!(json(&out)["online"], false);
    let mut child = Command::new(env!("CARGO_BIN_EXE_flint"))
        .args(["--json", "--data-dir"])
        .arg(&data)
        .arg("serve")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut ready = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut ready)
        .unwrap();
    let _server = Server(child);
    assert!(ready.contains("serving"), "{ready}");

    // A second host for the same folder waits for the first to exit.
    let mut standby = Command::new(env!("CARGO_BIN_EXE_flint"))
        .args(["--json", "--data-dir"])
        .arg(&data)
        .arg("serve")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut waiting = String::new();
    BufReader::new(standby.stdout.take().unwrap())
        .read_line(&mut waiting)
        .unwrap();
    let _ = standby.kill();
    let _ = standby.wait();
    assert!(waiting.contains("\"waiting\""), "{waiting}");
    assert!(waiting.contains("\"serve\""), "{waiting}");

    // With a host, the catalog says which releases are registered.
    let id = json(&flint(&data, &["add-release", "mineru", "4.0.12"]))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let catalog = json(&flint(&data, &["catalog"]));
    let mineru = catalog
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "mineru")
        .unwrap();
    let release = mineru["releases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["version"] == "4.0.12")
        .unwrap();
    assert_eq!(release["services"], serde_json::json!([id]));
    assert!(flint(&data, &["remove", &id]).status.success());

    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let python = std::env::var("FLINT_TEST_PYTHON")
        .unwrap_or_else(|_| if cfg!(windows) { "python" } else { "python3" }.into());
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/service.py");
    let manifest = root.path().join("launcher.yaml");
    std::fs::write(
        &manifest,
        format!(
            "schemaVersion: \"0.2\"\nid: test.fixture\nversion: \"1.0.0\"\nname: Fixture\n\
             platforms: [macos, linux, windows]\nenvironment:\n  mode: existing\n\
             parameters:\n  port:\n    default: {port}\nservice:\n  protocol: http-api\n  run:\n    \
             program: {python:?}\n    args: [{fixture:?}, --port, \"${{port}}\", --mode, http]\n  \
             healthPath: /health\n",
            fixture = fixture.display().to_string(),
        ),
    )
    .unwrap();

    let out = flint(&data, &["add", manifest.to_str().unwrap()]);
    assert!(out.status.success(), "{out:?}");
    let id = json(&out)["id"].as_str().unwrap().to_owned();

    let out = flint(&data, &["start", &id, "--timeout", "30"]);
    assert!(out.status.success(), "{out:?}");
    let service = json(&out);
    assert_eq!(service["status"], "running");
    assert_eq!(service["endpoint"], format!("http://127.0.0.1:{port}"));

    let status = json(&flint(&data, &["status"]));
    assert!(status["services"]
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s["config"]["id"] == id.as_str() && s["status"] == "running"));
    let out = flint(&data, &["logs", &id]);
    assert!(out.status.success(), "{out:?}");

    let out = flint(&data, &["stop", &id]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(json(&out)["status"], "stopped");
    // Stopping a stopped service returns at once.
    let out = flint(&data, &["stop", &id, "--timeout", "5"]);
    assert!(out.status.success(), "{out:?}");

    // Start all and Stop all, and leaving a service out of Start all.
    let out = flint(&data, &["start", "--all", "--timeout", "30"]);
    assert!(out.status.success(), "{out:?}");
    let results = json(&out);
    assert_eq!(results[0]["id"], id.as_str());
    assert_eq!(results[0]["outcome"], "running");
    let out = flint(&data, &["stop", "--all", "--timeout", "30"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(json(&out)[0]["outcome"], "stopped");
    let out = flint(&data, &["in-start-all", &id, "off"]);
    assert_eq!(json(&out)["config"]["skipStartAll"], true);
    let out = flint(&data, &["start", "--all"]);
    assert_eq!(json(&out), serde_json::json!([]));
    flint(&data, &["in-start-all", &id, "on"]);

    // Removal of a running service stops it first.
    let out = flint(&data, &["start", &id, "--timeout", "30"]);
    assert!(out.status.success(), "{out:?}");
    let out = flint(&data, &["remove", &id]);
    assert!(out.status.success(), "{out:?}");
    let out = flint(&data, &["get", &id]);
    assert_eq!(json(&out)["error"]["code"], "service_not_found");
}

fn serve(data: &Path, extra: &[&str]) -> Server {
    // Tests stay offline: no online catalog checks.
    assert!(flint(data, &["catalog-online", "off"]).status.success());
    let mut child = Command::new(env!("CARGO_BIN_EXE_flint"))
        .args(["--json", "--data-dir"])
        .arg(data)
        .arg("serve")
        .args(extra)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut ready = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut ready)
        .unwrap();
    assert!(ready.contains("serving"), "{ready}");
    Server(child)
}

#[test]
fn serve_starts_services_marked_to_start_automatically() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    let server = serve(&data, &[]);
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let python = std::env::var("FLINT_TEST_PYTHON")
        .unwrap_or_else(|_| if cfg!(windows) { "python" } else { "python3" }.into());
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/service.py");
    let manifest = root.path().join("launcher.yaml");
    std::fs::write(
        &manifest,
        format!(
            "schemaVersion: \"0.2\"\nid: test.auto\nversion: \"1.0.0\"\nname: Auto\n\
             platforms: [macos, linux, windows]\nenvironment:\n  mode: existing\n\
             parameters:\n  port:\n    default: {port}\nservice:\n  protocol: http-api\n  run:\n    \
             program: {python:?}\n    args: [{fixture:?}, --port, \"${{port}}\", --mode, http]\n  \
             healthPath: /health\n",
            fixture = fixture.display().to_string(),
        ),
    )
    .unwrap();
    let out = flint(&data, &["add", manifest.to_str().unwrap()]);
    let id = json(&out)["id"].as_str().unwrap().to_owned();
    let out = flint(&data, &["auto-start", &id, "on"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(json(&out)["config"]["autoStart"], true);
    assert_eq!(
        flint(&data, &["auto-start", &id, "maybe"]).status.code(),
        Some(2)
    );
    drop(server);

    // --no-auto-start leaves it alone.
    let server = serve(&data, &["--no-auto-start"]);
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(json(&flint(&data, &["get", &id]))["status"], "stopped");
    drop(server);

    // A plain serve starts it.
    let _server = serve(&data, &[]);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let mut service = json(&flint(&data, &["get", &id]));
    while service["status"] != "running" && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(200));
        service = json(&flint(&data, &["get", &id]));
    }
    assert_eq!(service["status"], "running", "{service}");
    let out = flint(&data, &["auto-start", &id, "off"]);
    assert_eq!(json(&out)["config"]["autoStart"], false);
    let out = flint(&data, &["stop", &id, "--timeout", "15"]);
    assert_eq!(json(&out)["status"], "stopped");
}
