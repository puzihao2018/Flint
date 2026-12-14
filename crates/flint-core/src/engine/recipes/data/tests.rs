use super::*;
use crate::engine::Engine;
use std::{
    net::TcpListener,
    path::Path,
    time::{Duration, Instant},
};

const CATALOG: &str = r#"{"id":"fixture","name":"Fixture","description":"A test service.",
"upstream":"https://example.com","protocol":"http-api","categories":["developer"],
"support":{"linux-x64":"ci","windows-x64":"ci","macos-arm64":"ci"},
"releases":[{"version":"1.0","label":"1.0","notes":"","releaseUrl":""}]}"#;

fn recipe_yaml(python: &str) -> String {
    format!(
        r#"schemaVersion: "0.3"
id: fixture
environment: {{mode: managed, kind: python-uv, python: {python:?}, packages: [flintfixture], lockedAt: "2026-12-14T00:00:00Z"}}
variants: [cuda12, cpu]
parameters: {{port: {{default: 18555}}}}
env: {{FIXTURE_DATA: "${{dataDir}}"}}
install:
  - module: flintfixture
    args: [prepare, "${{dataDir}}"]
    label: Prepare data
service:
  protocol: http-api
  run:
    script: fixture-serve
    args: [--port, "${{port}}"]
  healthPath: /health
  check:
    - {{path: status, equals: ok}}
    - {{path: version, equals: "${{version}}"}}
    - {{path: features.0.name, exists: true}}
"#
    )
}

fn parse(yaml: &str) -> std::result::Result<DataRecipe, String> {
    DataRecipe::parse(yaml, CATALOG, &[])
}

#[test]
fn recipes_parse_and_bad_ones_say_why() {
    let r = parse(&recipe_yaml("3.12")).unwrap();
    assert_eq!(r.id(), "fixture");
    let catalog = r.catalog();
    assert_eq!(catalog["variants"], json!(["cuda12", "cpu"]));
    assert_eq!(catalog["installSteps"].as_array().unwrap().len(), 2);
    assert_eq!(catalog["defaultPort"], 18555);
    let c = r.new_instance("1.0").unwrap();
    assert_eq!((c.port, c.name.as_str()), (18555, "Fixture 1.0"));
    assert_eq!(r.command_preview(&c), "fixture-serve --port 18555");
    assert!(r.new_instance("2.0").is_err());
    // cpu is always available, so a recipe that lists it always has a variant.
    let has_cuda = crate::engine::hardware().accelerators.cuda;
    assert_eq!(r.variant(), Some(if has_cuda { "cuda12" } else { "cpu" }));

    let good = recipe_yaml("3.12");
    for (bad, why) in [
        (good.replace("\"0.3\"", "\"0.2\""), "schemaVersion"),
        (good.replace("[cuda12, cpu]", "[gpu]"), "variants"),
        (good.replace("[cuda12, cpu]", "[]"), "variants"),
        (
            good.replace("kind: python-uv", "kind: conda"),
            "environment",
        ),
        (
            good.replace(
                "script: fixture-serve",
                "script: fixture-serve\n    module: x",
            ),
            "exactly one",
        ),
        (
            good.replace("protocol: http-api", "protocol: mcp-http"),
            "protocol",
        ),
        (
            good.replace("{path: status, equals: ok}", "{path: status}"),
            "check",
        ),
        (good.replace("${port}", "${secret}"), "${secret}"),
        (
            good.replace("healthPath: /health", "healthPath: health"),
            "healthPath",
        ),
        (good.replace("default: 18555", "default: 80"), "port"),
        (good.replace("id: fixture", "id: Other"), "catalog id"),
        (
            good.replace("label: Prepare data", "shell: true"),
            "unknown field",
        ),
    ] {
        let error = parse(&bad)
            .err()
            .unwrap_or_else(|| panic!("accepted: {why}"));
        assert!(error.contains(why), "{why}: {error}");
    }
}

#[test]
fn health_checks_follow_dotted_paths() {
    let r = parse(&recipe_yaml("3.12")).unwrap();
    let c = r.new_instance("1.0").unwrap();
    let ok = json!({"status": "ok", "version": "1.0", "features": [{"name": "x"}]});
    r.check_body(&c, &ok).unwrap();
    for bad in [
        json!({"status": "ok", "version": "0.9", "features": [{"name": "x"}]}),
        json!({"status": "ok", "version": "1.0", "features": []}),
        json!({"status": "ok", "version": "1.0", "features": [{"name": null}]}),
        json!({"version": "1.0", "features": [{"name": "x"}]}),
    ] {
        assert_eq!(
            r.check_body(&c, &bad).unwrap_err().code(),
            "api_check_failed"
        );
    }
}

#[test]
fn a_variant_lock_wins_over_the_platform_lock() {
    let platform = platform_key(std::env::consts::OS, std::env::consts::ARCH);
    let generic = format!("fixture-1.0-{platform}.lock");
    let cuda = format!("fixture-1.0-{platform}-cuda12.lock");
    let names: Vec<&'static str> = [generic, cuda]
        .into_iter()
        .map(|n| &*Box::leak(n.into_boxed_str()))
        .collect();
    let r = DataRecipe::parse(
        &recipe_yaml("3.12"),
        CATALOG,
        &[(names[0], "generic"), (names[1], "cuda")],
    )
    .unwrap();
    assert_eq!(r.lock("1.0", "cuda12").unwrap(), "cuda");
    assert_eq!(r.lock("1.0", "cpu").unwrap(), "generic");
    assert_eq!(
        r.lock("2.0", "cpu").unwrap_err().code(),
        "release_lock_missing"
    );
}

#[test]
fn every_embedded_recipe_has_a_lock_for_each_supported_platform() {
    for r in DataRecipe::embedded() {
        let catalog = r.catalog();
        for release in catalog["releases"].as_array().unwrap() {
            let version = release["version"].as_str().unwrap();
            for platform in catalog["support"].as_object().unwrap().keys() {
                let base = format!("{}-{version}-{platform}", r.id());
                assert!(
                    r.lock_names().any(|n| n == &format!("{base}.lock") || n.starts_with(&format!("{base}-"))),
                    "{} {version} has no lock for {platform}",
                    r.id()
                );
            }
        }
    }
}

/// A wheel with a `fixture-serve` HTTP server and a `flintfixture prepare`
/// module command, built with the test Python.
fn fixture_wheel(python: &str, dir: &Path) -> std::path::PathBuf {
    let wheel = dir.join("flintfixture-1.0-py3-none-any.whl");
    let script = r#"
import sys, zipfile
code = '''
import json, sys, os, pathlib
from http.server import BaseHTTPRequestHandler, HTTPServer
def serve():
    port = int(sys.argv[sys.argv.index("--port") + 1])
    class H(BaseHTTPRequestHandler):
        def do_GET(self):
            body = json.dumps({"status": "ok", "version": "1.0", "features": [{"name": os.environ["FIXTURE_DATA"]}]}).encode()
            self.send_response(200); self.send_header("Content-Type", "application/json"); self.end_headers(); self.wfile.write(body)
        def log_message(self, *a): pass
    HTTPServer(("127.0.0.1", port), H).serve_forever()
if __name__ == "__main__" and sys.argv[1] == "prepare":
    pathlib.Path(sys.argv[2]).mkdir(parents=True, exist_ok=True)
    (pathlib.Path(sys.argv[2]) / "prepared").write_text("yes")
'''
files = {
    "flintfixture.py": code,
    "flintfixture-1.0.dist-info/METADATA": "Metadata-Version: 2.1\nName: flintfixture\nVersion: 1.0\n",
    "flintfixture-1.0.dist-info/WHEEL": "Wheel-Version: 1.0\nGenerator: test\nRoot-Is-Purelib: true\nTag: py3-none-any\n",
    "flintfixture-1.0.dist-info/entry_points.txt": "[console_scripts]\nfixture-serve = flintfixture:serve\n",
}
files["flintfixture-1.0.dist-info/RECORD"] = "".join(f"{n},,\n" for n in files) + "flintfixture-1.0.dist-info/RECORD,,\n"
with zipfile.ZipFile(sys.argv[1], "w") as z:
    for name, text in files.items():
        z.writestr(name, text)
"#;
    let status = Command::new(python)
        .args(["-c", script])
        .arg(&wheel)
        .status()
        .unwrap();
    assert!(status.success());
    wheel
}

/// Install, run and health-check a data recipe end to end with a real uv
/// and Python, offline. Skipped without FLINT_TEST_UV.
#[test]
fn a_data_recipe_installs_runs_and_passes_its_checks() {
    let (Some(uv), Some(python)) = (
        std::env::var_os("FLINT_TEST_UV"),
        std::env::var("FLINT_TEST_PYTHON").ok(),
    ) else {
        eprintln!("skipped: set FLINT_TEST_UV and FLINT_TEST_PYTHON");
        return;
    };
    let root = tempfile::tempdir().unwrap();
    let wheel = fixture_wheel(&python, root.path());
    let url = format!(
        "flintfixture @ file:///{}\n",
        wheel
            .display()
            .to_string()
            .replace('\\', "/")
            .trim_start_matches('/')
    );
    let platform = platform_key(std::env::consts::OS, std::env::consts::ARCH);
    let name: &'static str = Box::leak(format!("fixture-1.0-{platform}.lock").into_boxed_str());
    let lock: &'static str = Box::leak(url.into_boxed_str());
    let r = DataRecipe::parse(&recipe_yaml(&python), CATALOG, &[(name, lock)]).unwrap();

    let engine = Engine::new(root.path().join("data"), uv.into()).unwrap();
    let mut c = r.new_instance("1.0").unwrap();
    c.port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    c.runtime = Some(runtimes::reference("fixture", "1.0", "cpu"));
    fs::create_dir_all(engine.runtime_dir(&c)).unwrap();
    fs::create_dir_all(engine.instance_dir(&c.id)).unwrap();
    let cancel = AtomicBool::new(false);
    r.install(&engine, &c, &cancel)
        .unwrap_or_else(|e| panic!("{e}\n{}", engine.logs(&c.id).unwrap_or_default()));
    let data = engine.instance_dir(&c.id).join("data");
    assert_eq!(fs::read_to_string(data.join("prepared")).unwrap(), "yes");
    assert_eq!(
        fs::read_to_string(engine.runtime_dir(&c).join("requirements.lock")).unwrap(),
        lock
    );

    let mut cmd = Recipe::command(&r, &engine, &c);
    r.env(&engine, &c, &mut cmd);
    let mut child = cmd.spawn().unwrap();
    let http = reqwest::blocking::Client::new();
    let base = format!("http://127.0.0.1:{}", c.port);
    let start = Instant::now();
    let response = loop {
        if let Ok(r) = http.get(format!("{base}/health")).send() {
            break r;
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "server did not start"
        );
        std::thread::sleep(Duration::from_millis(200));
    };
    let result = r.verify_api(&c, &http, &base, response);
    let _ = child.kill();
    let _ = child.wait();
    result.unwrap();
}
