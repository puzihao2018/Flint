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
    assert_eq!((c.port, c.name.as_str()), (18555, "Fixture"));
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
                if r.file.environment.kind == "binary" {
                    assert!(
                        release["artifacts"][platform].is_object(),
                        "{} {version} has no archives for {platform}",
                        r.id()
                    );
                    continue;
                }
                let base = format!("{}-{version}-{platform}", r.id());
                let shared = format!("{}-{version}.lock", r.id());
                assert!(
                    r.lock_names().any(|n| n == &format!("{base}.lock")
                        || n.starts_with(&format!("{base}-"))
                        || r.file.environment.kind == "node" && n == &shared),
                    "{} {version} has no lock for {platform}",
                    r.id()
                );
            }
            for (variant, platforms) in &r.file.environment.variant_indexes {
                for platform in platforms.keys() {
                    let name = format!("{}-{version}-{platform}-{variant}.lock", r.id());
                    assert!(r.lock_names().any(|n| n == &name), "{name} is missing");
                }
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

// ---- binary recipes ----

const SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn binary_catalog(url: &str, sha: &str) -> String {
    let platform = platform_key(std::env::consts::OS, std::env::consts::ARCH);
    json!({"id": "tool", "name": "Tool", "description": "A test binary.",
        "upstream": "https://example.com", "protocol": "http-api", "categories": ["llm"],
        "support": {"linux-x64": "ci", "windows-x64": "ci", "macos-arm64": "ci"},
        "unverifiedVariants": ["cuda12"],
        "releases": [{"version": "1", "label": "1", "notes": "", "releaseUrl": "",
            "artifacts": {platform: {"cpu": [{"name": "tool.tar.gz", "url": url,
                "sha256": sha, "size": 1}]}}}]})
    .to_string()
}

fn binary_yaml() -> String {
    let platform = platform_key(std::env::consts::OS, std::env::consts::ARCH);
    format!(
        r#"schemaVersion: "0.3"
id: tool
environment:
  mode: managed
  kind: binary
  github: owner/tool
  tag: "v${{version}}"
  assets: {{{platform}: {{cpu: ["tool-${{tag}}.tar.gz"], cuda12: ["x.zip"]}}}}
variants: [cuda12, cpu]
parameters:
  port: {{default: 18556}}
  model: {{required: true, pathFlag: "-m", huggingfaceFlag: "-hf", extensions: [".gguf"]}}
service:
  protocol: http-api
  run:
    binary: tool-server
    args: [--port, "${{port}}", "${{model}}"]
  healthPath: /health
  startupTimeout: 600
  check: [{{path: status, equals: ok}}]
"#
    )
}

#[test]
fn binary_recipes_parse_pin_and_take_a_model() {
    let r = DataRecipe::parse(
        &binary_yaml(),
        &binary_catalog("https://e.com/t.tar.gz", SHA),
        &[],
    )
    .unwrap();
    // Only cpu has an archive here, so cuda12 is never picked.
    assert_eq!(r.variant(), Some("cpu"));
    assert_eq!(r.startup_timeout(), 600);
    assert_eq!(r.catalog()["model"]["required"], true);
    let mut c = r.new_instance("1").unwrap();
    assert!(!c.models_ready);
    assert_eq!(r.ready_to_start(&c).unwrap_err().code(), "model_required");
    assert_eq!(r.command_preview(&c), "tool-server --port 18556");

    let gguf = if cfg!(windows) {
        r"C:\models\m.gguf"
    } else {
        "/models/m.gguf"
    };
    for (model, ok) in [
        (gguf, true),
        ("ggml-org/gemma-3-1b-it-GGUF", true),
        ("ggml-org/gemma-3-1b-it-GGUF:Q4_K_M", true),
        ("relative/file.gguf", true), // a repo id that happens to end in .gguf
        ("just-a-name", false),
        ("a/b/c", false),
        ("../x/y", false),
        ("owner/name:", false),
        ("", false),
    ] {
        c.model = Some(model.into());
        assert_eq!(r.validate(&c).is_ok(), ok, "{model}");
    }
    let wrong = if cfg!(windows) { r"C:\m.bin" } else { "/m.bin" };
    c.model = Some(wrong.into());
    assert_eq!(r.validate(&c).unwrap_err().code(), "model_extension");

    c.model = Some("owner/name".into());
    r.refresh(&mut c);
    assert!(c.models_ready);
    assert_eq!(
        r.command_preview(&c),
        "tool-server --port 18556 -hf owner/name"
    );
    c.model = Some(gguf.into());
    assert_eq!(
        r.ready_to_start(&c).unwrap_err().code(),
        "model_file_missing"
    );
    assert_eq!(
        r.command_preview(&c),
        format!("tool-server --port 18556 -m {gguf}")
    );

    let good = binary_yaml();
    for (bad, why) in [
        (good.replace("kind: binary", "kind: python-uv"), "python"),
        (
            good.replace("binary: tool-server", "script: tool-server"),
            "kind python-uv",
        ),
        (good.replace("\"${model}\"]", "]"), "${model}"),
        (
            good.replace("startupTimeout: 600", "startupTimeout: 9000"),
            "startupTimeout",
        ),
        (good.replace("github: owner/tool", "github: tool"), "github"),
    ] {
        let error = DataRecipe::parse(&bad, &binary_catalog("https://e.com/t.tar.gz", SHA), &[])
            .err()
            .unwrap_or_else(|| panic!("accepted: {why}"));
        assert!(error.contains(why), "{why}: {error}");
    }
    for (catalog, why) in [
        (binary_catalog("http://e.com/t.tar.gz", SHA), "https"),
        (binary_catalog("https://e.com/t.tar.gz", "abc"), "sha256"),
        (
            binary_catalog("https://e.com/t.tar.gz", SHA).replace("\"cuda12\"]", "\"rocm\"]"),
            "unverifiedVariants",
        ),
    ] {
        let error = DataRecipe::parse(&good, &catalog, &[])
            .err()
            .unwrap_or_else(|| panic!("accepted: {why}"));
        assert!(error.contains(why), "{why}: {error}");
    }
}

/// Serve `body` once per connection on a local port; returns the URL base.
#[cfg(unix)]
fn serve_bytes(body: Vec<u8>) -> String {
    use std::io::{Read as _, Write as _};
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        }
    });
    format!("http://127.0.0.1:{port}")
}

/// Download, verify, unpack and run a binary recipe end to end. The
/// "binary" is a shell script starting a Python HTTP server, so this runs on
/// Unix with FLINT_TEST_PYTHON set.
#[cfg(unix)]
#[test]
fn a_binary_recipe_downloads_verifies_unpacks_and_runs() {
    use sha2::{Digest, Sha256};
    let Ok(python) = std::env::var("FLINT_TEST_PYTHON") else {
        eprintln!("skipped: set FLINT_TEST_PYTHON");
        return;
    };
    const SERVER: &str = r#"import sys, json, http.server as h
class H(h.BaseHTTPRequestHandler):
    def do_GET(s):
        b = json.dumps({"status": "ok", "argv": sys.argv[1:]}).encode()
        s.send_response(200); s.end_headers(); s.wfile.write(b)
    def log_message(s, *a): pass
h.HTTPServer(("127.0.0.1", int(sys.argv[2])), H).serve_forever()
"#;
    let server = format!("#!/bin/sh\nexec {python:?} -c '{SERVER}' \"$@\"\n");
    let mut tgz = Vec::new();
    {
        let gz = flate2::write::GzEncoder::new(&mut tgz, flate2::Compression::fast());
        let mut t = tar::Builder::new(gz);
        let mut header = tar::Header::new_gnu();
        header.set_size(server.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        t.append_data(&mut header, "tool-v1/bin/tool-server", server.as_bytes())
            .unwrap();
        t.into_inner().unwrap().finish().unwrap();
    }
    let sha = format!("{:x}", Sha256::digest(&tgz));
    let url = serve_bytes(tgz) + "/tool.tar.gz";
    // The validator wants https; the test swaps the URL in after parsing.
    let mut r = DataRecipe::parse(
        &binary_yaml(),
        &binary_catalog("https://x/t.tar.gz", &sha),
        &[],
    )
    .unwrap();
    let platform = platform_key(std::env::consts::OS, std::env::consts::ARCH);
    r.catalog["releases"][0]["artifacts"][&platform]["cpu"][0]["url"] = json!(url);

    let root = tempfile::tempdir().unwrap();
    let engine = Engine::new(root.path().join("data"), root.path().join("no-uv")).unwrap();
    let mut c = r.new_instance("1").unwrap();
    c.port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    c.runtime = Some(runtimes::reference("tool", "1", "cpu"));
    let model = root.path().join("m.gguf");
    fs::write(&model, b"gguf").unwrap();
    c.model = Some(model.display().to_string());
    fs::create_dir_all(engine.runtime_dir(&c)).unwrap();
    fs::create_dir_all(engine.instance_dir(&c.id)).unwrap();
    let cancel = AtomicBool::new(false);
    r.install(&engine, &c, &cancel)
        .unwrap_or_else(|e| panic!("{e}\n{}", engine.logs(&c.id).unwrap_or_default()));
    assert!(!engine
        .runtime_dir(&c)
        .join("downloads/tool.tar.gz")
        .exists());
    // A repair with nothing changed downloads nothing (the server is gone
    // for this URL's sake: point it somewhere dead).
    r.catalog["releases"][0]["artifacts"][&platform]["cpu"][0]["url"] =
        json!("http://127.0.0.1:9/none");
    r.install(&engine, &c, &cancel).unwrap();

    r.ready_to_start(&c).unwrap();
    r.before_start(&engine, &c, &cancel).unwrap();
    let mut cmd = Recipe::command(&r, &engine, &c);
    r.env(&engine, &c, &mut cmd);
    let mut child = cmd.spawn().unwrap();
    let http = reqwest::blocking::Client::new();
    let start = Instant::now();
    let body: Value = loop {
        if let Ok(r) = http
            .get(format!("http://127.0.0.1:{}/health", c.port))
            .send()
        {
            break r.json().unwrap();
        }
        if let Ok(Some(status)) = child.try_wait() {
            panic!("server exited with {status}");
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "server did not start"
        );
        std::thread::sleep(Duration::from_millis(200));
    };
    let _ = child.kill();
    let _ = child.wait();
    r.check_body(&c, &body).unwrap();
    assert_eq!(
        body["argv"],
        json!([
            "--port",
            c.port.to_string(),
            "-m",
            model.display().to_string()
        ])
    );

    // A corrupted pin is refused and nothing is kept.
    let mut c2 = c.clone();
    c2.id = "other".into();
    c2.runtime = Some(runtimes::reference("tool", "1", "cpu"));
    fs::remove_dir_all(engine.runtime_dir(&c2)).unwrap();
    fs::create_dir_all(engine.runtime_dir(&c2)).unwrap();
    fs::create_dir_all(engine.instance_dir(&c2.id)).unwrap();
    r.catalog["releases"][0]["artifacts"][&platform]["cpu"][0]["url"] = json!(url);
    r.catalog["releases"][0]["artifacts"][&platform]["cpu"][0]["sha256"] = json!(SHA);
    assert_eq!(
        r.install(&engine, &c2, &cancel).unwrap_err().code(),
        "download_hash_mismatch"
    );
}

#[test]
fn node_recipes_need_a_pinned_node_and_npm_locks() {
    let catalog = CATALOG;
    let yaml = r#"schemaVersion: "0.3"
id: fixture
environment: {mode: managed, kind: node, node: "26.15.0", packages: ["@scope/fixture@${version}"], lockedAt: "2026-12-14T00:00:00Z"}
variants: [cpu]
parameters: {port: {default: 18557}}
install:
  - script: fixture-setup
service:
  protocol: http-api
  run: {script: fixture-serve, args: [--port, "${port}"]}
  healthPath: /health
"#;
    let r = DataRecipe::parse(yaml, catalog, &[("fixture-1.0.lock", "{}")]).unwrap();
    assert!(r.catalog()["installSteps"][0]
        .as_str()
        .unwrap()
        .contains("Node.js 26.15.0"));
    // One npm lock serves every platform.
    assert_eq!(r.lock("1.0", "cpu").unwrap(), "{}");
    for (bad, why) in [
        (yaml.replace("26.15.0", "1.2.3"), "not pinned"),
        (
            yaml.replace("script: fixture-setup", "module: fixture"),
            "module",
        ),
        (
            yaml.replace("lockedAt: \"2026-12-14T00:00:00Z\"", "python: \"3.12\""),
            "lockedAt",
        ),
    ] {
        let error = DataRecipe::parse(&bad, catalog, &[])
            .err()
            .unwrap_or_else(|| panic!("accepted: {why}"));
        assert!(error.contains(why), "{why}: {error}");
    }
}

// ---- source recipes ----

const SOURCE_URL: &str = "https://example.com/app-${version}.tar.gz";

fn source_catalog(url: &str, sha: &str) -> String {
    let mut catalog: Value = serde_json::from_str(CATALOG).unwrap();
    catalog["releases"][0]["source"] =
        json!({"name": "app-1.0.tar.gz", "url": url, "sha256": sha, "size": 1});
    catalog.to_string()
}

fn source_yaml(python: &str) -> String {
    recipe_yaml(python)
        .replace(
            "lockedAt: \"2026-12-14T00:00:00Z\"}",
            &format!("lockedAt: \"2026-12-14T00:00:00Z\", source: {{url: \"{SOURCE_URL}\"}}}}"),
        )
        .replace(
            "args: [--port, \"${port}\"]",
            "args: [--port, \"${port}\", --aliases, \"${sourceDir}/aliases.json\"]",
        )
}

#[test]
fn source_recipes_need_a_pinned_archive() {
    let url = SOURCE_URL.replace("${version}", "1.0");
    let good = source_yaml("3.12");
    let r = DataRecipe::parse(&good, &source_catalog(&url, SHA), &[]).unwrap();
    assert!(r.catalog()["installSteps"][0]
        .as_str()
        .unwrap()
        .contains("source archive"));
    for (yaml, catalog, why) in [
        (good.clone(), CATALOG.to_string(), "needs its source pinned"),
        (
            good.clone(),
            source_catalog("https://example.com/other.tar.gz", SHA),
            "needs its source pinned",
        ),
        (
            good.clone(),
            source_catalog(&url, "abc"),
            "needs its source pinned",
        ),
        (
            good.replace(SOURCE_URL, "http://example.com/app.tar.gz"),
            source_catalog(&url, SHA),
            "https .tar.gz or .zip",
        ),
        (
            recipe_yaml("3.12").replace("${dataDir}\"]", "${sourceDir}\"]"),
            CATALOG.to_string(),
            "${sourceDir} needs environment.source",
        ),
    ] {
        let error = DataRecipe::parse(&yaml, &catalog, &[])
            .err()
            .unwrap_or_else(|| panic!("accepted: {why}"));
        assert!(error.contains(why), "{why}: {error}");
    }
}

#[test]
fn source_locks_install_from_the_checked_tree() {
    let dir = tempfile::tempdir().unwrap();
    let url = "https://example.com/app-1.0.tar.gz";
    let lock = format!("anyio==4.0\napp @ {url}\n");
    let out = install_from_tree(&lock, url, dir.path()).unwrap();
    let file = reqwest::Url::from_directory_path(dir.path()).unwrap();
    assert_eq!(
        out,
        format!(
            "anyio==4.0\napp @ {}\n",
            file.as_str().trim_end_matches('/')
        )
    );
}

/// Download, verify and unpack a source archive, install the environment
/// from the lock, and run the service inside the tree. Needs FLINT_TEST_UV
/// and FLINT_TEST_PYTHON (offline: the lock holds a local wheel).
#[cfg(unix)]
#[test]
fn a_source_recipe_unpacks_its_tree_and_runs_inside_it() {
    use sha2::{Digest, Sha256};
    let (Some(uv), Some(python)) = (
        std::env::var_os("FLINT_TEST_UV"),
        std::env::var("FLINT_TEST_PYTHON").ok(),
    ) else {
        eprintln!("skipped: set FLINT_TEST_UV and FLINT_TEST_PYTHON");
        return;
    };
    let mut tgz = Vec::new();
    {
        let gz = flate2::write::GzEncoder::new(&mut tgz, flate2::Compression::fast());
        let mut t = tar::Builder::new(gz);
        let mut header = tar::Header::new_gnu();
        header.set_size(2);
        header.set_mode(0o644);
        header.set_cksum();
        t.append_data(&mut header, "app-1.0/aliases.json", &b"{}"[..])
            .unwrap();
        t.into_inner().unwrap().finish().unwrap();
    }
    let sha = format!("{:x}", Sha256::digest(&tgz));
    let served = serve_bytes(tgz) + "/app-1.0.tar.gz";
    let root = tempfile::tempdir().unwrap();
    let wheel = fixture_wheel(&python, root.path());
    let lock = format!(
        "flintfixture @ file:///{}\n",
        wheel.display().to_string().trim_start_matches('/')
    );
    let platform = platform_key(std::env::consts::OS, std::env::consts::ARCH);
    let name: &'static str = Box::leak(format!("fixture-1.0-{platform}.lock").into_boxed_str());
    let lock: &'static str = Box::leak(lock.into_boxed_str());
    let pinned = SOURCE_URL.replace("${version}", "1.0");
    let mut r = DataRecipe::parse(
        &source_yaml(&python),
        &source_catalog(&pinned, &sha),
        &[(name, lock)],
    )
    .unwrap();
    // The validator wants https; the test swaps the URL in after parsing.
    r.catalog["releases"][0]["source"]["url"] = json!(served);

    let engine = Engine::new(root.path().join("data"), uv.into()).unwrap();
    let mut c = r.new_instance("1.0").unwrap();
    c.runtime = Some(runtimes::reference("fixture", "1.0", "cpu"));
    fs::create_dir_all(engine.runtime_dir(&c)).unwrap();
    fs::create_dir_all(engine.instance_dir(&c.id)).unwrap();
    let cancel = AtomicBool::new(false);
    r.install(&engine, &c, &cancel)
        .unwrap_or_else(|e| panic!("{e}\n{}", engine.logs(&c.id).unwrap_or_default()));
    let tree = engine.runtime_dir(&c).join("source");
    // The archive's single top folder is dropped.
    assert_eq!(fs::read_to_string(tree.join("aliases.json")).unwrap(), "{}");
    assert!(!engine
        .runtime_dir(&c)
        .join("downloads/app-1.0.tar.gz")
        .exists());
    // A repair with nothing changed downloads nothing.
    r.catalog["releases"][0]["source"]["url"] = json!("http://127.0.0.1:9/none");
    r.install(&engine, &c, &cancel).unwrap();

    let cmd = Recipe::command(&r, &engine, &c);
    assert_eq!(cmd.get_current_dir(), Some(tree.as_path()));
    let args: Vec<_> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        args.last().unwrap(),
        &tree.join("aliases.json").display().to_string()
    );
    // The source archive is part of what a runtime is pinned to.
    let digest = r.lock_digest("1.0", "cpu").unwrap();
    assert_ne!(digest, runtimes::sha256(lock.as_bytes()));
}

#[test]
fn rolling_sources_pin_a_full_commit() {
    let commit = "24d2ed53d4df3d2693700beae5c2db3a610e67e3";
    let yaml = source_yaml("3.12").replace(SOURCE_URL, "https://example.com/app/${ref}.tar.gz");
    let url = format!("https://example.com/app/{commit}.tar.gz");
    let mut catalog: Value = serde_json::from_str(&source_catalog(&url, SHA)).unwrap();
    // No ref: refused, with the reason.
    let error = DataRecipe::parse(&yaml, &catalog.to_string(), &[])
        .err()
        .unwrap();
    assert!(error.contains("needs ref"), "{error}");
    catalog["releases"][0]["ref"] = json!("main");
    assert!(DataRecipe::parse(&yaml, &catalog.to_string(), &[]).is_err());
    catalog["releases"][0]["ref"] = json!(commit);
    DataRecipe::parse(&yaml, &catalog.to_string(), &[]).unwrap();
    // The pinned URL must be the recipe's URL for that commit.
    catalog["releases"][0]["ref"] = json!("0".repeat(40));
    let error = DataRecipe::parse(&yaml, &catalog.to_string(), &[])
        .err()
        .unwrap();
    assert!(error.contains("needs its source pinned"), "{error}");
}

#[test]
fn secrets_live_in_env_and_persist_per_service() {
    let good = recipe_yaml("3.12").replace(
        "env: {FIXTURE_DATA: \"${dataDir}\"}",
        "env: {FIXTURE_DATA: \"${dataDir}\", FIXTURE_SECRET: \"${secret}\"}",
    );
    let r = parse(&good).unwrap();
    let bad = recipe_yaml("3.12").replace("args: [--port,", "args: [--key, \"${secret}\", --port,");
    let error = parse(&bad).err().unwrap();
    assert!(error.contains("only appear in env"), "{error}");

    let root = tempfile::tempdir().unwrap();
    let engine = Engine::new(root.path().join("data"), root.path().join("no-uv")).unwrap();
    let c = r.new_instance("1.0").unwrap();
    let mut cmd = Command::new("true");
    r.env(&engine, &c, &mut cmd);
    let secret = |cmd: &Command| {
        cmd.get_envs()
            .find(|(k, _)| *k == "FIXTURE_SECRET")
            .and_then(|(_, v)| v)
            .unwrap()
            .to_string_lossy()
            .into_owned()
    };
    let first = secret(&cmd);
    assert!(first.len() >= 32 && first.chars().all(|c| c.is_ascii_hexdigit()));
    // The same secret next time, and it never shows in the preview.
    let mut again = Command::new("true");
    r.env(&engine, &c, &mut again);
    assert_eq!(secret(&again), first);
    assert!(!r.command_preview(&c).contains(&first));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(engine.instance_dir(&c.id).join("secret"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o077, 0);
    }
}

#[test]
fn recipe_files_are_written_once_into_the_data_folder() {
    let with = |files: &str| {
        recipe_yaml("3.12").replace("install:\n", &format!("files:\n{files}install:\n"))
    };
    for bad in ["../x.yml", "/etc/x.yml", "a/../../x", ""] {
        let error = parse(&with(&format!("  {bad:?}: hi\n"))).err().unwrap();
        assert!(error.contains("inside the data folder"), "{bad}: {error}");
    }
    let r = parse(&with("  conf/settings.yml: |\n    a: 1\n")).unwrap();
    let root = tempfile::tempdir().unwrap();
    let engine = Engine::new(root.path().join("data"), root.path().join("no-uv")).unwrap();
    let c = r.new_instance("1.0").unwrap();
    let path = engine.instance_dir(&c.id).join("data/conf/settings.yml");
    // The runtime is missing, so the start check fails, but the file is there.
    let _ = r.before_start(&engine, &c, &AtomicBool::new(false));
    assert_eq!(fs::read_to_string(&path).unwrap(), "a: 1\n");
    // A user's edit is kept.
    fs::write(&path, "a: 2\n").unwrap();
    let _ = r.before_start(&engine, &c, &AtomicBool::new(false));
    assert_eq!(fs::read_to_string(&path).unwrap(), "a: 2\n");
}

#[test]
fn a_service_uses_another_and_follows_its_port() {
    let yaml = recipe_yaml("3.12")
        .replace("id: fixture", "id: chatfront")
        .replace("parameters: {port: {default: 18555}}", "parameters: {port: {default: 18556}}")
        .replace(
            "install:\n",
            "uses:\n  openai-api:\n    env: {CHAT_BASE: \"${use.baseUrl}/v1\", CHAT_KEY: \"${secret}\"}\ninstall:\n",
        );
    let catalog = CATALOG.replace("\"id\":\"fixture\"", "\"id\":\"chatfront\"");
    let bad = yaml.replace("  openai-api:", "  OpenAI:");
    let error = DataRecipe::parse(&bad, &catalog, &[]).err().unwrap();
    assert!(error.contains("lowercase name"), "{error}");
    let bad_provides = catalog.replace("\"protocol\"", "\"provides\":[\"Open AI\"],\"protocol\"");
    let error = DataRecipe::parse(&yaml, &bad_provides, &[]).err().unwrap();
    assert!(error.contains("provides"), "{error}");

    let r: &'static DataRecipe =
        Box::leak(Box::new(DataRecipe::parse(&yaml, &catalog, &[]).unwrap()));
    assert_eq!(r.catalog()["uses"], json!(["openai-api"]));
    {
        let mut list = crate::engine::recipes::TEST_RECIPES.lock().unwrap();
        if !list.iter().any(|x| x.id() == "chatfront") {
            list.push(r);
        }
    }
    let root = tempfile::tempdir().unwrap();
    let engine = Engine::new(root.path().join("data"), root.path().join("no-uv")).unwrap();
    let front = engine.add_release("chatfront", "1.0").unwrap();
    let llm = engine.add_release("llama-cpp", "1.1.1").unwrap();
    let env = |name: &str| {
        let c = engine.view(&front).unwrap().config;
        let mut cmd = Command::new("true");
        r.env(&engine, &c, &mut cmd);
        cmd.get_envs()
            .find(|(k, _)| *k == name)
            .and_then(|(_, v)| v)
            .map(|v| v.to_string_lossy().into_owned())
    };
    // Not connected: nothing is set.
    assert_eq!(env("CHAT_BASE"), None);
    // Only what the other service provides can be used, never itself.
    assert!(engine.connect(&front, None, Some(&front)).is_err());
    let other = engine.add_release("markitdown-mcp", "0.0.1a9").unwrap();
    assert_eq!(
        engine
            .connect(&front, None, Some(&other))
            .err()
            .unwrap()
            .code(),
        "connect_unsupported"
    );
    let v = engine.connect(&front, None, Some(&llm)).unwrap();
    let port = engine.view(&llm).unwrap().config.port;
    assert_eq!(v.config.connections["openai-api"].service, llm);
    assert_eq!(
        env("CHAT_BASE").unwrap(),
        format!("http://127.0.0.1:{port}/v1")
    );
    assert!(env("CHAT_KEY").unwrap().len() >= 32);
    // The connection survives a restart of Flint.
    drop(engine);
    let engine = Engine::new(root.path().join("data"), root.path().join("no-uv")).unwrap();
    assert_eq!(engine.view(&front).unwrap().config.connections.len(), 1);
    // The other service moves: the next start uses the new port and says so.
    let mut c = engine.view(&llm).unwrap().config;
    c.port = port + 7;
    engine.upsert(c).unwrap();
    let c = engine.view(&front).unwrap().config;
    let mut cmd = Command::new("true");
    r.env(&engine, &c, &mut cmd);
    let base = cmd
        .get_envs()
        .find(|(k, _)| *k == "CHAT_BASE")
        .and_then(|(_, v)| v)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert_eq!(base, format!("http://127.0.0.1:{}/v1", port + 7));
    let log = engine.logs(&front).unwrap();
    assert!(
        log.contains(&format!("moved from http://127.0.0.1:{port}")),
        "{log}"
    );
    assert_eq!(
        engine.view(&front).unwrap().config.connections["openai-api"].url,
        format!("http://127.0.0.1:{}", port + 7)
    );
    // Removing the other service removes the connection.
    engine.remove(&llm).unwrap();
    engine.remove(&other).unwrap();
    assert!(engine.view(&front).unwrap().config.connections.is_empty());
    // Disconnecting works too.
    let llm = engine.add_release("llama-cpp", "1.1.1").unwrap();
    engine.connect(&front, None, Some(&llm)).unwrap();
    let v = engine.connect(&front, None, None).unwrap();
    assert!(v.config.connections.is_empty());
}

#[test]
fn options_switch_environment_per_service() {
    let with = |options: &str| {
        recipe_yaml("3.12")
            .replace("id: fixture", "id: optioned")
            .replace(
                "parameters: {port: {default: 18555}}",
                "parameters: {port: {default: 18557}}",
            )
            .replace("install:\n", &format!("options:\n{options}install:\n"))
    };
    let catalog = CATALOG.replace("\"id\":\"fixture\"", "\"id\":\"optioned\"");
    for (bad, why) in [
        (
            "  Keep:\n    label: x\n    env: {on: {A: \"1\"}}\n",
            "lowercase name",
        ),
        (
            "  keep:\n    label: \"\"\n    env: {on: {A: \"1\"}}\n",
            "label",
        ),
        ("  keep:\n    label: x\n    env: {}\n", "sets no env"),
    ] {
        let error = DataRecipe::parse(&with(bad), &catalog, &[]).err().unwrap();
        assert!(error.contains(why), "{error}");
    }
    let yaml = with(
        "  keep:\n    label: Keep settings\n    help: More.\n    env:\n      on: {KEEP: \"True\"}\n      off: {KEEP: \"False\"}\n",
    );
    let r: &'static DataRecipe =
        Box::leak(Box::new(DataRecipe::parse(&yaml, &catalog, &[]).unwrap()));
    assert_eq!(
        r.catalog()["options"],
        json!([{"name": "keep", "label": "Keep settings", "help": "More.", "default": false}])
    );
    {
        let mut list = crate::engine::recipes::TEST_RECIPES.lock().unwrap();
        if !list.iter().any(|x| x.id() == "optioned") {
            list.push(r);
        }
    }
    let root = tempfile::tempdir().unwrap();
    let engine = Engine::new(root.path().join("data"), root.path().join("no-uv")).unwrap();
    let id = engine.add_release("optioned", "1.0").unwrap();
    let keep = |engine: &Engine| {
        let c = engine.view(&id).unwrap().config;
        let mut cmd = Command::new("true");
        r.env(engine, &c, &mut cmd);
        cmd.get_envs()
            .find(|(k, _)| *k == "KEEP")
            .and_then(|(_, v)| v)
            .map(|v| v.to_string_lossy().into_owned())
    };
    assert_eq!(keep(&engine).as_deref(), Some("False"));
    assert_eq!(
        engine.set_option(&id, "nope", true).err().unwrap().code(),
        "option_unknown"
    );
    engine.set_option(&id, "keep", true).unwrap();
    assert_eq!(keep(&engine).as_deref(), Some("True"));
    // Saved with the service.
    drop(engine);
    let engine = Engine::new(root.path().join("data"), root.path().join("no-uv")).unwrap();
    assert_eq!(keep(&engine).as_deref(), Some("True"));
}

#[test]
fn variant_args_follow_the_runtime_variant() {
    let yaml = recipe_yaml("3.12").replace(
        "  healthPath: /health\n",
        "  healthPath: /health\n  variantArgs: {cpu: [--cpu]}\n",
    );
    let r = parse(&yaml).unwrap();
    let mut c = r.new_instance("1.0").unwrap();
    c.runtime = Some("fixture/1.0+cpu".into());
    assert_eq!(r.command_preview(&c), "fixture-serve --port 18555 --cpu");
    c.runtime = Some("fixture/1.0+cuda12".into());
    assert_eq!(r.command_preview(&c), "fixture-serve --port 18555");
    let error = parse(&yaml.replace("{cpu:", "{metal:")).err().unwrap();
    assert!(error.contains("not in variants"), "{error}");
}

#[test]
fn variants_with_their_own_builds_have_their_own_indexes() {
    let here = platform_key(std::env::consts::OS, std::env::consts::ARCH);
    let other = if here == "windows-x64" {
        "linux-x64"
    } else {
        "windows-x64"
    };
    let with = |platform: &str| {
        recipe_yaml("3.12").replace(
            "lockedAt: \"2026-12-14T00:00:00Z\"}",
            &format!(
                "lockedAt: \"2026-12-14T00:00:00Z\", variantIndexes: {{cuda12: {{{platform}: [\"https://download.pytorch.org/whl/cu128\"]}}}}}}"
            ),
        )
    };
    let r = parse(&with(&here)).unwrap();
    assert!(r.has_variant("cuda12") && r.has_variant("cpu"));
    assert_eq!(
        r.index_args("cuda12")[..2],
        [
            "--extra-index-url",
            "https://download.pytorch.org/whl/cu128"
        ]
    );
    assert!(!r.index_args("cpu").iter().any(|a| a.contains("cu128")));
    // Offered only where it has a build.
    let elsewhere = parse(&with(other)).unwrap();
    assert!(!elsewhere.has_variant("cuda12"));
    for (bad, why) in [
        (with(&here).replace("{cuda12:", "{rocm:"), "not in variants"),
        (
            with(&here).replace(&format!("{{{here}:"), "{linux-arm64:"),
            "not supported",
        ),
        (
            with(&here).replace("https://download", "http://download"),
            "https",
        ),
    ] {
        let error = parse(&bad).err().unwrap();
        assert!(error.contains(why), "{error}");
    }
}

#[test]
fn data_upgrades_mark_the_group_and_must_name_one() {
    let catalog = r#"{"id":"fixture","name":"Fixture","description":"A test service.",
"upstream":"https://example.com","protocol":"http-api","categories":["developer"],
"support":{"linux-x64":"ci","windows-x64":"ci","macos-arm64":"ci"},
"releases":[{"version":"1.0","label":"1.0"},{"version":"2.0","label":"2.0","dataCompat":"2"}]}"#;
    let with = |rule: &str| recipe_yaml("3.12").replace("variants:", &format!("{rule}\nvariants:"));
    let r = DataRecipe::parse(&with("dataUpgrades: {\"2\": [default]}"), catalog, &[]).unwrap();
    let releases = r.catalog()["releases"].clone();
    assert!(releases[0]["upgradesDataFrom"].is_null());
    assert_eq!(releases[1]["upgradesDataFrom"], json!(["default"]));
    assert!(super::super::copies_data(&r, "default", "2"));
    assert!(!super::super::copies_data(&r, "2", "default"));
    for bad in [
        "dataUpgrades: {\"9\": [default]}",
        "dataUpgrades: {\"2\": []}",
        "dataUpgrades: {\"2\": [\"2\"]}",
    ] {
        let error = DataRecipe::parse(&with(bad), catalog, &[]).err().unwrap();
        assert!(error.contains("dataUpgrades"), "{bad}: {error}");
    }
}
