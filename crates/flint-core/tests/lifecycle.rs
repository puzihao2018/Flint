use flint_core::{
    api::Request,
    engine::{ensure_port_free, Config, Engine, Event},
};
use std::{
    fs,
    net::TcpListener,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};
fn port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}
/// The Python used by the fixtures: FLINT_TEST_PYTHON, or python3 (python on Windows).
fn python() -> String {
    std::env::var("FLINT_TEST_PYTHON")
        .unwrap_or_else(|_| if cfg!(windows) { "python" } else { "python3" }.into())
}
/// A file in MinerU's runtime for `version` on this platform.
fn runtime(version: &str, file: &str) -> String {
    let variant = if cfg!(target_os = "macos") {
        "metal"
    } else if cfg!(windows) {
        "directml"
    } else {
        "cpu"
    };
    format!("runtimes/mineru/{version}+{variant}/{file}")
}
fn engine() -> (tempfile::TempDir, Engine) {
    let root = tempfile::tempdir().unwrap();
    let e = Engine::new(root.path().to_path_buf(), PathBuf::from("/missing-uv")).unwrap();
    // A new data folder starts empty; most tests work on one MinerU service.
    assert!(e.views().is_empty());
    assert_eq!(e.add_release("mineru", "4.1.2").unwrap(), "mineru");
    (root, e)
}
fn add(e: &Engine, dir: &std::path::Path, mode: &str) -> String {
    let mut c = Config::mineru();
    c.id.clear();
    c.name = format!("Fixture {mode}");
    c.recipe = "custom".into();
    c.cwd = dir.display().to_string();
    c.port = port();
    c.health_path = "/health".into();
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/service.py");
    // Double quotes work in both sh and cmd.exe.
    c.command = format!(
        "{} \"{}\" --port ${{port}} --mode {mode}",
        python(),
        fixture.display()
    );
    if mode.starts_with("mcp") {
        c.protocol = "mcp-http".into();
        c.health_path = "/mcp".into();
    }
    e.upsert(c).unwrap()
}
fn wait(e: &Engine, id: &str, status: &str) {
    // Generous: the bundled examples run `npm install`, which can take
    // more than 18 s on a Windows runner.
    let deadline = Instant::now() + Duration::from_secs(60);
    while Instant::now() < deadline {
        if e.view(id).unwrap().status == status {
            return;
        }
        thread::sleep(Duration::from_millis(100));
    }
    panic!(
        "wanted {status}, got {:?}\n{}",
        e.view(id),
        e.logs(id).unwrap()
    );
}
#[test]
fn http_lifecycle_config_and_port_conflict() {
    let (root, e) = engine();
    let id = add(&e, root.path(), "http");
    let c = e.view(&id).unwrap().config;
    let listener = TcpListener::bind(("127.0.0.1", c.port)).unwrap();
    let error = e.start(&id).unwrap_err();
    assert!(error.code().starts_with("port_in_use"));
    // The error names a free port to use instead, also in its JSON form.
    let json = serde_json::to_value(&error).unwrap();
    let suggested: u16 = json["params"]["suggestedPort"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    assert_ne!(suggested, c.port);
    flint_core::engine::ensure_port_free(suggested).unwrap();
    drop(listener);
    e.start(&id).unwrap();
    for _ in 0..30 {
        assert!(e.start(&id).is_err());
    }
    wait(&e, &id, "running");
    assert!(ensure_port_free(c.port).is_err());
    assert!(e.upsert(c.clone()).is_err());
    assert!(e.remove(&id).is_err());
    e.stop(&id).unwrap();
    wait(&e, &id, "stopped");
    ensure_port_free(c.port).unwrap();
    let loaded = Engine::new(root.path().to_path_buf(), PathBuf::from("/missing-uv")).unwrap();
    assert_eq!(loaded.view(&id).unwrap().config.port, c.port);
    e.start(&id).unwrap();
    wait(&e, &id, "running");
    e.shutdown();
    ensure_port_free(c.port).unwrap();
    assert!(e.start(&id).is_err());
}
#[test]
fn every_change_is_pushed_to_subscribers_through_the_request_api() {
    let (root, e) = engine();
    let events = e.subscribe();
    let request =
        |json: serde_json::Value| e.handle(serde_json::from_value::<Request>(json).unwrap());
    let id = add(&e, root.path(), "http");
    request(serde_json::json!({"method":"start","params":{"id":id}})).unwrap();
    wait(&e, &id, "running");
    request(serde_json::json!({"method":"stop","params":{"id":id}})).unwrap();
    wait(&e, &id, "stopped");
    request(serde_json::json!({"method":"remove","params":{"id":id}})).unwrap();
    let snapshot = request(serde_json::json!({"method":"snapshot"})).unwrap();
    assert!(snapshot["services"]
        .as_array()
        .unwrap()
        .iter()
        .all(|s| s["config"]["id"] != id.as_str()));
    let mut seen = Vec::new();
    while let Ok(event) = events.recv_timeout(Duration::from_millis(200)) {
        match event {
            Event::ServiceChanged { service } if service.config.id == id => {
                let status = service.status.to_string();
                if seen.last() != Some(&status) {
                    seen.push(status);
                }
            }
            Event::ServiceRemoved { id: gone } if gone == id => seen.push("removed".into()),
            _ => {}
        }
    }
    assert_eq!(
        seen,
        ["stopped", "starting", "running", "stopping", "stopped", "removing", "removed"],
        "events for {id}"
    );
}
#[test]
fn descendants_are_stopped() {
    let (root, e) = engine();
    let id = add(&e, root.path(), "tree");
    e.start(&id).unwrap();
    wait(&e, &id, "running");
    let pid = fs::read_to_string(root.path().join("child.pid"))
        .unwrap()
        .parse::<u32>()
        .unwrap();
    e.stop(&id).unwrap();
    wait(&e, &id, "stopped");
    ensure_port_free(e.view(&id).unwrap().config.port).unwrap();
    thread::sleep(Duration::from_millis(300));
    assert!(
        !flint_platform::process::is_running(pid),
        "descendant {pid} survived stop"
    );
}
#[test]
fn crash_and_wrong_health_are_not_running() {
    let (root, e) = engine();
    let id = add(&e, root.path(), "crash");
    e.start(&id).unwrap();
    wait(&e, &id, "error");
    let id = add(&e, root.path(), "bad-health");
    e.start(&id).unwrap();
    thread::sleep(Duration::from_secs(3));
    assert_eq!(e.view(&id).unwrap().status, "starting");
    e.stop(&id).unwrap();
    wait(&e, &id, "stopped");
}
#[test]
fn interrupted_record_blocks_restart_and_preserves_config() {
    let (root, e) = engine();
    let id = add(&e, root.path(), "http");
    fs::create_dir_all(root.path().join("instances").join(&id)).unwrap();
    fs::write(
        root.path().join("instances").join(&id).join("active.json"),
        "{}",
    )
    .unwrap();
    let loaded = Engine::new(root.path().to_path_buf(), PathBuf::from("none")).unwrap();
    assert_eq!(loaded.view(&id).unwrap().status, "interrupted");
    assert!(loaded.start(&id).is_err());
    assert!(loaded.remove(&id).is_err());
    loaded.acknowledge(&id).unwrap();
    assert_eq!(loaded.view(&id).unwrap().status, "stopped");
}

#[test]
fn removing_releases_preserves_files_other_services_and_empty_registry() {
    let (root, e) = engine();
    let id = e.add_release("mineru", "4.0.12").unwrap();
    let other = e.view("mineru").unwrap().config;
    let retained = [
        &runtime("4.0.12", "env/retained.txt") as &str,
        "models/mineru-4.0.12/retained.txt",
        "instances/mineru-4-0-12/service.log",
    ];
    for relative in retained {
        let path = root.path().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "keep").unwrap();
    }
    e.remove(&id).unwrap();
    assert!(e.view(&id).is_err());
    let loaded = Engine::new(root.path().to_path_buf(), "/missing-uv".into()).unwrap();
    assert!(loaded.view(&id).is_err());
    assert_eq!(loaded.view("mineru").unwrap().config.port, other.port);
    for relative in retained {
        assert_eq!(
            fs::read_to_string(root.path().join(relative)).unwrap(),
            "keep"
        );
    }
    // A removed release remains available in the market.
    let restored = loaded.add_release("mineru", "4.0.12").unwrap();
    loaded.remove(&restored).unwrap();
    loaded.remove("mineru").unwrap();
    let empty = Engine::new(root.path().to_path_buf(), "/missing-uv".into()).unwrap();
    assert!(empty.views().is_empty());
}

#[test]
fn removal_save_failure_keeps_registration_and_custom_project() {
    let (root, e) = engine();
    let id = add(&e, root.path(), "http");
    let project = root.path().join("user-project.txt");
    fs::write(&project, "keep").unwrap();
    let previous = fs::read(root.path().join("services.json")).unwrap();
    let blocked = root.path().join("services.json.tmp");
    fs::create_dir(&blocked).unwrap();
    assert!(e.remove(&id).is_err());
    assert!(e.view(&id).is_ok());
    assert_eq!(
        fs::read(root.path().join("services.json")).unwrap(),
        previous
    );
    fs::remove_dir(blocked).unwrap();
    e.remove(&id).unwrap();
    assert!(e.view(&id).is_err());
    assert_eq!(fs::read_to_string(project).unwrap(), "keep");
}
#[test]
fn mcp_json_and_sse_initialize_then_release_session() {
    for mode in ["mcp-json", "mcp-sse"] {
        let (root, e) = engine();
        let id = add(&e, root.path(), mode);
        e.start(&id).unwrap();
        wait(&e, &id, "running");
        assert!(root.path().join("initialized").exists());
        assert!(root.path().join("deleted").exists());
        e.shutdown();
    }
}
#[test]
fn missing_installer_is_reported() {
    let (_root, e) = engine();
    e.install("mineru").unwrap();
    wait(&e, "mineru", "error");
    assert!(!e.view("mineru").unwrap().config.installed);
}
#[test]
fn invalid_and_corrupt_configuration_is_rejected() {
    let (root, e) = engine();
    let mut c = Config::mineru();
    c.id.clear();
    c.command = "echo hi".into();
    c.cwd = root.path().display().to_string();
    c.health_path = "//example.com".into();
    assert!(e.upsert(c).is_err());
    let path = root.path().join("services.json");
    fs::write(&path, "invalid").unwrap();
    assert!(Engine::new(root.path().to_path_buf(), PathBuf::from("none")).is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), "invalid");
}

#[cfg(unix)]
#[test]
fn install_cancellation_cleans_its_process_group() {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    let fake = root.path().join("fake-uv");
    fs::write(&fake, "#!/bin/sh\nsleep 60\n").unwrap();
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
    let e = Engine::new(root.path().join("data"), fake).unwrap();
    e.add_release("mineru", "4.1.2").unwrap();
    e.install("mineru").unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while e.view("mineru").unwrap().pid.is_none() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(50));
    }
    let pid = e.view("mineru").unwrap().pid.unwrap();
    e.stop("mineru").unwrap();
    wait(&e, "mineru", "stopped");
    assert!(!e.view("mineru").unwrap().config.installed);
    assert_eq!(unsafe { libc::kill(-(pid as i32), 0) }, -1);
}

#[test]
fn releases_coexist_and_legacy_config_migrates_without_overwrite() {
    let root = tempfile::tempdir().unwrap();
    let mut legacy = serde_json::to_value(Config::mineru()).unwrap();
    legacy.as_object_mut().unwrap().remove("version");
    legacy["port"] = 8341.into();
    legacy["installed"] = true.into();
    legacy["modelsReady"] = true.into();
    fs::write(
        root.path().join("services.json"),
        serde_json::to_vec(&vec![legacy]).unwrap(),
    )
    .unwrap();
    let e = Engine::new(root.path().to_path_buf(), "/missing-uv".into()).unwrap();
    let old = e.view("mineru").unwrap().config;
    assert_eq!(old.version, "4.1.2");
    assert_eq!(old.port, 8341);
    assert!(old.models_ready);
    let id = e.add_release("mineru", "4.0.12").unwrap();
    assert_eq!(e.add_release("mineru", "4.0.12").unwrap(), id);
    assert_eq!(e.add_release("mineru", "4.1.2").unwrap(), "mineru");
    assert_eq!(e.views().len(), 2);
    let mut new = e.view(&id).unwrap().config;
    assert_eq!(new.version, "4.0.12");
    assert!(!new.installed);
    assert!(!new.models_ready);
    assert_ne!(new.port, old.port);
    assert!(e.start(&id).is_err());
    new.version = "4.1.2".into();
    assert!(e.upsert(new).is_err());
    assert!(e.add_release("mineru", "../../invalid").is_err());
    assert!(e.add_release("unknown", "4.0.12").is_err());
    let loaded = Engine::new(root.path().to_path_buf(), "/missing-uv".into()).unwrap();
    assert_eq!(loaded.view(&id).unwrap().config.version, "4.0.12");
    assert!(loaded.view("mineru").unwrap().config.models_ready);
}

fn uninstall_options(
    environment: bool,
    models: bool,
    data: bool,
) -> flint_core::engine::RemovalOptions {
    flint_core::engine::RemovalOptions {
        environment,
        models,
        data,
    }
}
fn fixture_file(root: &std::path::Path, relative: &str) -> PathBuf {
    let p = root.join(relative);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(&p, "keep until selected").unwrap();
    p
}
#[test]
fn uninstall_is_per_version_and_preserves_shared_downloads() {
    let (root, e) = engine();
    let id = e.add_release("mineru", "4.0.12").unwrap();
    let env = fixture_file(root.path(), &runtime("4.0.12", "env/test"));
    let model = fixture_file(root.path(), "models/mineru-4.0.12/test");
    assert_eq!(id, "mineru-2");
    let data = fixture_file(root.path(), &format!("instances/{id}/data/test"));
    let cache = fixture_file(root.path(), &format!("cache/{id}/test"));
    let other = runtime("4.1.2", "env/test");
    let kept: Vec<_> = [
        other.as_str(),
        "models/mineru/test",
        "cache/uv/test",
        "cache/huggingface/test",
        "runtimes/python/test",
    ]
    .iter()
    .map(|p| fixture_file(root.path(), p))
    .collect();
    let preview = serde_json::to_value(e.removal_preview(&id).unwrap()).unwrap();
    assert_eq!(preview["managed"], true);
    assert!(preview["items"]
        .as_array()
        .unwrap()
        .iter()
        .all(|x| x["bytes"].as_u64().unwrap() > 0));
    e.remove_with_options(&id, uninstall_options(true, true, true))
        .unwrap();
    for p in [env, model, data, cache] {
        assert!(!p.exists());
    }
    for p in kept {
        assert!(p.exists());
    }
    assert!(e.view("mineru").is_ok());
    assert!(Engine::new(root.path().into(), "/missing".into())
        .unwrap()
        .view(&id)
        .is_err());
}
#[test]
fn uninstall_only_selected_categories_and_legacy_model_path() {
    let (root, e) = engine();
    let env = fixture_file(root.path(), &runtime("4.1.2", "env/test"));
    let model = fixture_file(root.path(), "models/mineru/test");
    let data = fixture_file(root.path(), "instances/mineru/data/test");
    e.remove_with_options("mineru", uninstall_options(true, false, false))
        .unwrap();
    assert!(!env.exists());
    assert!(model.exists());
    assert!(data.exists());
    let id = e.add_release("mineru", "4.1.2").unwrap();
    e.remove_with_options(&id, uninstall_options(false, true, false))
        .unwrap();
    assert!(!model.exists());
    assert!(data.exists());
}
#[test]
fn removal_stops_owned_service_and_preserves_external_project() {
    let (root, e) = engine();
    let id = add(&e, root.path(), "http");
    let project = fixture_file(root.path(), "project/test");
    let port = e.view(&id).unwrap().config.port;
    e.start(&id).unwrap();
    wait(&e, &id, "running");
    e.remove_with_options(&id, uninstall_options(false, false, true))
        .unwrap();
    ensure_port_free(port).unwrap();
    assert!(e.view(&id).is_err());
    assert!(project.exists());
    assert!(!root.path().join("instances").join(id).exists());
}
#[test]
fn uninstall_refuses_shared_versions_and_custom_environments() {
    let root = tempfile::tempdir().unwrap();
    let first = Config::mineru();
    let mut second = first.clone();
    second.id = "duplicate".into();
    second.port = 8001;
    fs::write(
        root.path().join("services.json"),
        serde_json::to_vec(&vec![first, second]).unwrap(),
    )
    .unwrap();
    let e = Engine::new(root.path().into(), "/missing".into()).unwrap();
    let model = fixture_file(root.path(), "models/mineru/test");
    assert!(e
        .remove_with_options("mineru", uninstall_options(false, true, false))
        .is_err());
    assert!(model.exists());
    assert!(e.view("mineru").is_ok());
    let id = add(&e, root.path(), "http");
    assert!(e
        .remove_with_options(&id, uninstall_options(true, false, false))
        .is_err());
    assert!(e.view(&id).is_ok());
}
#[cfg(unix)]
#[test]
fn uninstall_never_follows_links_or_deletes_through_symlink_ancestors() {
    use std::os::unix::fs::symlink;
    let (root, e) = engine();
    let external = tempfile::tempdir().unwrap();
    let outside = fixture_file(external.path(), "external.txt");
    fs::create_dir_all(root.path().join("models")).unwrap();
    symlink(external.path(), root.path().join("models/mineru")).unwrap();
    e.remove_with_options("mineru", uninstall_options(false, true, false))
        .unwrap();
    assert!(outside.exists());
    assert!(!root.path().join("models/mineru").exists());
    let id = e.add_release("mineru", "4.0.12").unwrap();
    let env = fixture_file(root.path(), &runtime("4.0.12", "env/test"));
    fs::remove_dir(root.path().join("models")).unwrap();
    symlink(external.path(), root.path().join("models")).unwrap();
    assert!(e
        .remove_with_options(&id, uninstall_options(true, true, false))
        .is_err());
    assert!(env.exists());
    assert!(outside.exists());
}
#[test]
fn uninstall_persistence_failure_happens_before_file_deletion() {
    let (root, e) = engine();
    let env = fixture_file(root.path(), &runtime("4.1.2", "env/test"));
    fs::create_dir(root.path().join("services.json.tmp")).unwrap();
    assert!(e
        .remove_with_options("mineru", uninstall_options(true, true, true))
        .is_err());
    assert!(env.exists());
    assert!(e.view("mineru").is_ok());
    fs::remove_dir(root.path().join("services.json.tmp")).unwrap();
    e.remove_with_options("mineru", uninstall_options(true, true, true))
        .unwrap();
    assert!(!env.exists());
}

#[test]
fn port_preflight_detects_ipv4_and_ipv6_loopback_and_wildcard_listeners() {
    for address in ["127.0.0.1:0", "0.0.0.0:0", "[::1]:0", "[::]:0"] {
        let listener = match TcpListener::bind(address) {
            Ok(listener) => listener,
            // Hosts without IPv6 (some containers) cannot run the IPv6 cases.
            Err(error) if address.starts_with('[') => {
                eprintln!("skipping {address}: {error}");
                continue;
            }
            Err(error) => panic!("{address}: {error}"),
        };
        let port = listener.local_addr().unwrap().port();
        let error = ensure_port_free(port).unwrap_err();
        assert_eq!(error.code(), "port_in_use_by");
        let error = error.render("zh-CN");
        assert!(error.contains(&format!("端口 {port} 已被占用")), "{error}");
        assert!(
            error.contains(&format!("PID {}", std::process::id())),
            "{error}"
        );
        assert!(
            error.contains(if address.starts_with('[') {
                "IPv6"
            } else {
                "IPv4"
            }),
            "{error}"
        );
        drop(listener);
        ensure_port_free(port).unwrap();
    }
}
#[test]
fn startup_collision_is_clear_and_old_errors_do_not_taint_later_failures() {
    let (root, e) = engine();
    let id = add(&e, root.path(), "address-in-use");
    e.start(&id).unwrap();
    wait(&e, &id, "error");
    let message = e.view(&id).unwrap().error.unwrap();
    assert_eq!(message.code(), "startup_failed");
    assert!(
        message.render("en").contains("is already in use"),
        "{message}"
    );
    let message = message.render("zh-CN");
    assert!(message.contains("已被占用"), "{message}");
    assert!(message.contains("修改此服务的端口"), "{message}");
    let mut config = e.view(&id).unwrap().config;
    config.command = config.command.replace("address-in-use", "crash");
    e.upsert(config).unwrap();
    e.start(&id).unwrap();
    wait(&e, &id, "error");
    let message = e.view(&id).unwrap().error.unwrap();
    assert_eq!(message.code(), "exited_unexpectedly");
    let message = message.render("zh-CN");
    assert!(message.contains("服务意外退出"), "{message}");
    assert!(!message.contains("已被占用"), "{message}");
}

#[test]
fn structured_manifest_install_run_persist_and_reconfigure() {
    use flint_core::manifest;
    let (root, e) = engine();
    let project = root.path().join("project with spaces");
    fs::create_dir(&project).unwrap();
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/service.py");
    // These metacharacters must remain literal arguments, never shell source.
    let literal = "space ' quote ; $(touch SHOULD_NOT_EXIST) `touch ALSO_NOT`";
    let manifest = serde_json::json!({
        "schemaVersion":"0.2", "id":"example.test", "version":"1.0.0", "name":"Structured",
        "environment":{"mode":"existing"}, "parameters":{"port":{"default":port()}},
        "install":[{"program":python(), "args":["-c",
          "import os,sys,pathlib; pathlib.Path('arguments.txt').write_text(sys.argv[1]); pathlib.Path('port.txt').write_text(os.environ['TEST_PORT']); assert os.path.isdir(os.environ['LAUNCHER_CACHE_DIR'])", literal],
          "env":{"TEST_PORT":"${port}"}}],
        "service":{"protocol":"http-api", "healthPath":"/health", "run":{
          "program":python(), "args":[fixture.to_str().unwrap(),"--port","${port}","--mode","http"]}}
    });
    let c = manifest::parse(&manifest.to_string(), &project).unwrap();
    assert!(!project.join("arguments.txt").exists());
    let id = e.upsert(c).unwrap();
    assert!(!project.join("arguments.txt").exists());
    assert_eq!(e.start(&id).unwrap_err().code(), "install_first");
    e.install(&id).unwrap();
    wait(&e, &id, "stopped");
    assert!(e.view(&id).unwrap().config.installed);
    assert_eq!(
        fs::read_to_string(project.join("arguments.txt")).unwrap(),
        literal
    );
    assert!(!project.join("SHOULD_NOT_EXIST").exists());
    assert!(!project.join("ALSO_NOT").exists());
    let config = e.view(&id).unwrap().config;
    assert_eq!(
        fs::read_to_string(project.join("port.txt")).unwrap(),
        config.port.to_string()
    );
    e.start(&id).unwrap();
    wait(&e, &id, "running");
    e.stop(&id).unwrap();
    wait(&e, &id, "stopped");
    ensure_port_free(config.port).unwrap();
    let mut c = config.clone();
    c.port = port();
    e.upsert(c).unwrap();
    assert!(e.view(&id).unwrap().config.installed);
    e.start(&id).unwrap();
    wait(&e, &id, "running");
    e.stop(&id).unwrap();
    wait(&e, &id, "stopped");
    let loaded = Engine::new(root.path().to_path_buf(), PathBuf::from("/missing-uv")).unwrap();
    let mut c = loaded.view(&id).unwrap().config;
    assert_eq!(c.app_id.as_deref(), Some("example.test"));
    assert_eq!(c.run, config.run);
    assert!(c.installed);
    c.install_steps[0].args = vec!["-c".into(), "raise SystemExit(7)".into()];
    loaded.upsert(c).unwrap();
    assert!(!loaded.view(&id).unwrap().config.installed);
    loaded.install(&id).unwrap();
    wait(&loaded, &id, "error");
    assert!(!loaded.view(&id).unwrap().config.installed);
    assert!(loaded.start(&id).is_err());
    assert!(loaded
        .view(&id)
        .unwrap()
        .error
        .unwrap()
        .render("zh-CN")
        .contains("安装步骤"));
}

#[test]
fn custom_install_cancellation_keeps_start_disabled() {
    let (root, e) = engine();
    let id = add(&e, root.path(), "http");
    let mut c = e.view(&id).unwrap().config;
    c.install_steps = vec![flint_core::engine::CommandSpec {
        program: python(),
        args: vec!["-c".into(), "import time; time.sleep(60)".into()],
        env: Default::default(),
    }];
    e.upsert(c).unwrap();
    e.install(&id).unwrap();
    thread::sleep(Duration::from_millis(300));
    e.stop(&id).unwrap();
    wait(&e, &id, "stopped");
    assert!(!e.view(&id).unwrap().config.installed);
    assert!(e.start(&id).is_err());
}

#[test]
fn bundled_webapp_examples_install_serve_change_port_and_stop() {
    let examples = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    for name in ["node-webapp", "python-webapp"] {
        let (root, e) = engine();
        let project = root.path().join("project with spaces");
        fs::create_dir(&project).unwrap();
        for file in fs::read_dir(examples.join(name)).unwrap() {
            let file = file.unwrap();
            if file.file_type().unwrap().is_file() {
                fs::copy(file.path(), project.join(file.file_name())).unwrap();
            }
        }
        let mut c =
            flint_core::manifest::read(project.join("launcher.yaml").to_str().unwrap()).unwrap();
        c.port = port();
        // Use the verified bundled uv and existing CI Python; no network/model downloads.
        if name == "python-webapp" {
            // The desktop build bundles uv here; CI on other platforms may point
            // FLINT_TEST_UV at a pinned uv instead.
            let uv = std::env::var_os("FLINT_TEST_UV")
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/resources/uv")
                });
            for spec in c.install_steps.iter_mut().chain(c.run.iter_mut()) {
                spec.program = uv.display().to_string();
                spec.env.insert("UV_OFFLINE".into(), "true".into());
                spec.env.insert("UV_PYTHON".into(), python());
                spec.env
                    .insert("UV_PYTHON_DOWNLOADS".into(), "never".into());
            }
        }
        let id = e.upsert(c).unwrap();
        e.install(&id).unwrap();
        wait(&e, &id, "stopped");
        assert!(e.view(&id).unwrap().config.installed);
        for _ in 0..2 {
            e.start(&id).unwrap();
            wait(&e, &id, "running");
            let view = e.view(&id).unwrap();
            let response = reqwest::blocking::get(&view.endpoint).unwrap();
            assert_eq!(response.status(), 200);
            assert!(response.text().unwrap().contains("Web App is running"));
            e.stop(&id).unwrap();
            wait(&e, &id, "stopped");
            ensure_port_free(view.config.port).unwrap();
            let mut c = view.config;
            c.port = port();
            e.upsert(c).unwrap();
        }
        e.shutdown();
    }
}

#[test]
fn auto_start_persists_and_starts_only_marked_services_with_the_host() {
    let (root, e) = engine();
    let marked = add(&e, root.path(), "http");
    let unmarked = add(&e, root.path(), "http");
    let request =
        |json: serde_json::Value| e.handle(serde_json::from_value::<Request>(json).unwrap());
    let view = request(
        serde_json::json!({"method":"set_auto_start","params":{"id":marked,"enabled":true}}),
    )
    .unwrap();
    assert_eq!(view["config"]["autoStart"], true);
    // Editing other settings keeps the flag; the default MinerU entry has it off.
    let c = e.view(&marked).unwrap().config;
    e.upsert(Config {
        name: "Renamed".into(),
        ..c
    })
    .unwrap();
    assert!(e.view(&marked).unwrap().config.auto_start);
    assert!(!e
        .view("mineru")
        .map(|v| v.config.auto_start)
        .unwrap_or(false));
    let loaded = Engine::new(root.path().to_path_buf(), PathBuf::from("/missing-uv")).unwrap();
    assert!(loaded.view(&marked).unwrap().config.auto_start);
    assert!(!loaded.view(&unmarked).unwrap().config.auto_start);
    drop(e);
    let results = loaded.start_auto_services();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].0, marked);
    assert!(results[0].1.is_ok());
    wait(&loaded, &marked, "running");
    assert_eq!(loaded.view(&unmarked).unwrap().status, "stopped");
    // It may be switched off while running, and the service keeps running.
    loaded.set_auto_start(&marked, false).unwrap();
    assert_eq!(loaded.view(&marked).unwrap().status, "running");
    loaded.shutdown();
    assert!(loaded.start_auto_services().is_empty());
}

#[test]
fn auto_start_failure_is_shown_and_does_not_block_others() {
    let (root, e) = engine();
    let blocked = add(&e, root.path(), "http");
    let fine = add(&e, root.path(), "http");
    e.set_auto_start(&blocked, true).unwrap();
    e.set_auto_start(&fine, true).unwrap();
    let port = e.view(&blocked).unwrap().config.port;
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
    let results = e.start_auto_services();
    assert_eq!(results.len(), 2);
    let failed = e.view(&blocked).unwrap();
    assert_eq!(failed.error.unwrap().code(), "auto_start_failed");
    assert!(e
        .logs(&blocked)
        .unwrap()
        .contains("Could not start automatically"));
    wait(&e, &fine, "running");
    drop(listener);
    e.shutdown();
    // A service left interrupted is not started behind the user's back.
    fs::write(
        root.path()
            .join("instances")
            .join(&fine)
            .join("active.json"),
        "{}",
    )
    .unwrap();
    let loaded = Engine::new(root.path().to_path_buf(), PathBuf::from("/missing-uv")).unwrap();
    let results = loaded.start_auto_services();
    let interrupted = results.iter().find(|(id, _)| id == &fine).unwrap();
    assert_eq!(
        interrupted.1.as_ref().unwrap_err().code(),
        "auto_start_interrupted"
    );
    assert_eq!(loaded.view(&fine).unwrap().status, "interrupted");
}

#[test]
fn auto_start_clears_a_stale_interrupted_record_after_an_unclean_exit() {
    let (root, e) = engine();
    let id = add(&e, root.path(), "http");
    e.set_auto_start(&id, true).unwrap();
    let port = e.view(&id).unwrap().config.port;
    // A process that has already exited, as after a reboot.
    let mut gone = std::process::Command::new(python())
        .arg("-c")
        .arg("pass")
        .spawn()
        .unwrap();
    let pid = gone.id();
    gone.wait().unwrap();
    fs::create_dir_all(root.path().join("instances").join(&id)).unwrap();
    fs::write(
        root.path().join("instances").join(&id).join("active.json"),
        format!("{{\"pid\":{pid},\"port\":{port}}}"),
    )
    .unwrap();
    let loaded = Engine::new(root.path().to_path_buf(), PathBuf::from("/missing-uv")).unwrap();
    assert_eq!(loaded.view(&id).unwrap().status, "interrupted");
    let results = loaded.start_auto_services();
    assert!(results[0].1.is_ok(), "{:?}", results[0].1);
    wait(&loaded, &id, "running");
    assert!(loaded.logs(&id).unwrap().contains("cleared the record"));
    loaded.shutdown();
}

/// services.json as an older Flint wrote it: MinerU releases with no runtime,
/// environments under apps/<recipe>/<version>.
fn legacy_folder(root: &std::path::Path) {
    let mut configs = Vec::new();
    for (id, version, port) in [("mineru", "4.1.2", 8000), ("mineru-4-0-12", "4.0.12", 8001)] {
        let mut c = serde_json::to_value(Config::mineru()).unwrap();
        c["id"] = id.into();
        c["version"] = version.into();
        c["name"] = format!("MinerU {version}").into();
        c["port"] = port.into();
        c["installed"] = true.into();
        c["modelsReady"] = true.into();
        c.as_object_mut().unwrap().remove("runtime");
        configs.push(c);
    }
    fs::write(
        root.join("services.json"),
        serde_json::to_vec(&configs).unwrap(),
    )
    .unwrap();
    for version in ["4.1.2", "4.0.12"] {
        fixture_file(root, &format!("apps/mineru/{version}/env/marker"));
        fs::write(
            root.join(format!("apps/mineru/{version}/requirements.lock")),
            format!("mineru=={version}\n"),
        )
        .unwrap();
    }
    fixture_file(root, "models/mineru/weights");
    fixture_file(root, "models/mineru-4.0.12/weights");
}

#[test]
fn older_installs_move_into_the_runtime_store_without_losing_anything() {
    let root = tempfile::tempdir().unwrap();
    legacy_folder(root.path());
    let e = Engine::new(root.path().into(), "/missing-uv".into()).unwrap();
    for (id, version) in [("mineru", "4.1.2"), ("mineru-4-0-12", "4.0.12")] {
        let c = e.view(id).unwrap().config;
        let dir = root.path().join(runtime(version, ""));
        assert_eq!(
            c.runtime.as_deref(),
            Some(
                runtime(version, "")
                    .trim_start_matches("runtimes/")
                    .trim_end_matches('/')
            )
        );
        assert!(c.installed && c.models_ready, "install state kept");
        assert_eq!(
            fs::read_to_string(dir.join("env/marker")).unwrap(),
            "keep until selected"
        );
        let record: serde_json::Value =
            serde_json::from_slice(&fs::read(dir.join("runtime.json")).unwrap()).unwrap();
        assert_eq!(record["version"], version);
        assert_eq!(record["migratedFrom"], format!("apps/mineru/{version}"));
        assert_eq!(record["lockHash"].as_str().unwrap().len(), 64);
    }
    // Moved, not copied; models stay where they were.
    assert!(!root.path().join("apps").exists());
    assert!(root.path().join("models/mineru/weights").exists());
    assert!(root.path().join("models/mineru-4.0.12/weights").exists());
    let listed = e.runtimes().unwrap();
    assert_eq!(listed.len(), 2);
    assert!(listed
        .iter()
        .all(|r| r.installed && r.size_bytes > 0 && r.services.len() == 1));
    // The reference is saved, so the next launch has nothing to do.
    let saved = fs::read_to_string(root.path().join("services.json")).unwrap();
    assert!(saved.contains("\"runtime\""));
    let again = Engine::new(root.path().into(), "/missing-uv".into()).unwrap();
    assert_eq!(
        again.view("mineru").unwrap().config.runtime,
        e.view("mineru").unwrap().config.runtime
    );
    // Removing the environment deletes the runtime, not the other release's.
    again
        .remove_with_options("mineru-4-0-12", uninstall_options(true, false, false))
        .unwrap();
    assert!(!root.path().join(runtime("4.0.12", "")).exists());
    assert!(root.path().join(runtime("4.1.2", "env/marker")).exists());
    assert!(root.path().join("models/mineru-4.0.12/weights").exists());
}

#[test]
fn a_service_left_running_keeps_its_environment_until_a_later_launch() {
    let root = tempfile::tempdir().unwrap();
    legacy_folder(root.path());
    fixture_file(root.path(), "instances/mineru/active.json");
    fs::write(
        root.path().join("instances/mineru/active.json"),
        r#"{"pid":4000000,"port":8000}"#,
    )
    .unwrap();
    let e = Engine::new(root.path().into(), "/missing-uv".into()).unwrap();
    assert!(e.view("mineru").unwrap().config.runtime.is_none());
    assert!(root.path().join("apps/mineru/4.1.2/env/marker").exists());
    // The other release is not running, so it moves.
    assert!(e.view("mineru-4-0-12").unwrap().config.runtime.is_some());
    assert!(root.path().join(runtime("4.0.12", "env/marker")).exists());
    e.acknowledge("mineru").unwrap();
    drop(e);
    let later = Engine::new(root.path().into(), "/missing-uv".into()).unwrap();
    assert!(later.view("mineru").unwrap().config.runtime.is_some());
    assert!(root.path().join(runtime("4.1.2", "env/marker")).exists());
    assert!(!root.path().join("apps").exists());
}

#[test]
fn runtime_references_cannot_point_elsewhere() {
    let root = tempfile::tempdir().unwrap();
    for bad in ["mineru/4.0.12+cpu", "other/4.1.2+cpu", "mineru/../../x+cpu"] {
        let mut c = serde_json::to_value(Config::mineru()).unwrap();
        c["runtime"] = bad.into();
        fs::write(
            root.path().join("services.json"),
            serde_json::to_vec(&vec![c]).unwrap(),
        )
        .unwrap();
        let error = Engine::new(root.path().into(), "/missing-uv".into())
            .err()
            .expect("refused");
        assert_eq!(error.code(), "runtime_invalid", "{bad}");
    }
}

/// A real environment still runs its console scripts after it moves: Flint
/// runs them through the environment's Python, not the launcher, which has
/// the old path baked in.
#[test]
fn a_moved_environment_still_runs_its_console_scripts() {
    let Some(uv) = std::env::var_os("FLINT_TEST_UV") else {
        eprintln!("skipped: set FLINT_TEST_UV to a uv binary");
        return;
    };
    let root = tempfile::tempdir().unwrap();
    legacy_folder(root.path());
    let env = root.path().join("apps/mineru/4.1.2/env");
    fs::remove_dir_all(&env).unwrap();
    let run = |cmd: &mut std::process::Command| {
        let out = cmd
            .env("UV_PYTHON_DOWNLOADS", "never")
            .env("UV_OFFLINE", "true")
            .env("UV_CACHE_DIR", root.path().join("cache/uv"))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        out
    };
    run(std::process::Command::new(&uv)
        .args(["venv", "--python", &python()])
        .arg(&env));
    // A minimal wheel with a `mineru-kit` console script, built offline.
    let wheel = root.path().join("flintfixture-1.0-py3-none-any.whl");
    let script = r#"
import sys, zipfile
files = {
    "flintfixture.py": "import sys\ndef main():\n    print('relocated', *sys.argv[1:])\n",
    "flintfixture-1.0.dist-info/METADATA": "Metadata-Version: 2.1\nName: flintfixture\nVersion: 1.0\n",
    "flintfixture-1.0.dist-info/WHEEL": "Wheel-Version: 1.0\nGenerator: test\nRoot-Is-Purelib: true\nTag: py3-none-any\n",
    "flintfixture-1.0.dist-info/entry_points.txt": "[console_scripts]\nmineru-kit = flintfixture:main\n",
}
files["flintfixture-1.0.dist-info/RECORD"] = "".join(f"{n},,\n" for n in files) + "flintfixture-1.0.dist-info/RECORD,,\n"
with zipfile.ZipFile(sys.argv[1], "w") as z:
    for name, text in files.items():
        z.writestr(name, text)
"#;
    run(std::process::Command::new(python())
        .args(["-c", script])
        .arg(&wheel));
    let env_python = if cfg!(windows) {
        env.join("Scripts/python.exe")
    } else {
        env.join("bin/python")
    };
    run(std::process::Command::new(&uv)
        .args(["pip", "install", "--python"])
        .arg(&env_python)
        .arg(&wheel));

    let e = Engine::new(root.path().into(), "/missing-uv".into()).unwrap();
    let c = e.view("mineru").unwrap().config;
    assert!(!env.exists());
    let out = run(e.script(&c, "mineru-kit").arg("ok"));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "relocated ok");
    let missing = e.script(&c, "not-installed").output().unwrap();
    assert!(!missing.status.success());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("console script not found"));
}

#[test]
fn a_new_service_gets_its_default_port_or_the_next_free_one() {
    let (_root, e) = engine();
    let catalog = flint_core::engine::catalog();
    let default = |id: &str| {
        catalog.iter().find(|p| p["id"] == id).unwrap()["defaultPort"]
            .as_u64()
            .unwrap() as u16
    };
    // Something else on the machine holds Docling's default port: the new
    // service is given the next free port, never a port that fails at start.
    let port = default("docling");
    let _held = std::net::TcpListener::bind(("127.0.0.1", port));
    let expected = (port..)
        .find(|p| flint_core::engine::ensure_port_free(*p).is_ok())
        .unwrap();
    let id = e.add_release("docling", "1.42.0").unwrap();
    let given = e.view(&id).unwrap().config.port;
    assert_eq!(given, expected);
    assert_ne!(given, port);
    flint_core::engine::ensure_port_free(given).unwrap();
    // Another Flint service's port counts as taken too.
    let first = e.add_release("mineru", "4.0.12").unwrap();
    let second = e.add_release("mineru", "4.1.2").unwrap();
    let ports = [
        e.view(&first).unwrap().config.port,
        e.view(&second).unwrap().config.port,
        given,
    ];
    assert!(ports[0] != ports[1] && ports[1] != ports[2] && ports[0] != ports[2]);
    assert!(ports[0] >= default("mineru") && ports[1] >= default("mineru"));
}

#[test]
fn new_services_leave_the_version_out_and_say_how_to_use_them() {
    let (_root, e) = engine();
    let id = e.add_release("docling", "1.42.0").unwrap();
    let v = e.view(&id).unwrap();
    assert_eq!(
        (id.as_str(), v.config.name.as_str()),
        ("docling", "Docling Serve")
    );
    let usage = v.usage.unwrap();
    let port = v.config.port;
    assert_eq!(
        usage["open"][0]["url"],
        format!("http://127.0.0.1:{port}/docs")
    );
    let example = usage["examples"][0]["text"].as_str().unwrap();
    assert!(
        example.contains(&format!("http://127.0.0.1:{port}/v1/convert/file")),
        "{example}"
    );
    // MCP services get a paste-ready client entry pointing at their endpoint.
    let mcp = e
        .view(&e.add_release("playwright-mcp", "0.0.87").unwrap())
        .unwrap();
    let entry: serde_json::Value =
        serde_json::from_str(mcp.usage.unwrap()["examples"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(
        entry["mcpServers"]["playwright-mcp"]["url"],
        mcp.endpoint.as_str()
    );
}

#[test]
fn start_all_starts_included_services_after_the_ones_they_use() {
    let (root, e) = engine();
    let consumer = add(&e, root.path(), "http");
    let provider = add(&e, root.path(), "http");
    let left_out = add(&e, root.path(), "http");
    let request =
        |json: serde_json::Value| e.handle(serde_json::from_value::<Request>(json).unwrap());
    let view = request(serde_json::json!(
        {"method":"set_start_all","params":{"id":provider,"included":false}}
    ))
    .unwrap();
    assert_eq!(view["config"]["skipStartAll"], true);
    e.set_start_all(&left_out, false).unwrap();
    // The consumer uses the provider, which is left out but still starts first.
    let mut c = e.view(&consumer).unwrap().config;
    c.connections.insert(
        "openai-api".into(),
        flint_core::engine::Connection {
            service: provider.clone(),
            url: "http://127.0.0.1:1".into(),
        },
    );
    e.upsert(c).unwrap();
    let mut order = e.start_all_order();
    order.retain(|id| id != "mineru");
    assert_eq!(order, vec![provider.clone(), consumer.clone()]);
    let results = request(serde_json::json!({"method":"start_all"})).unwrap();
    let outcome = |id: &str| {
        results
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == id)
            .map(|r| r["outcome"].as_str().unwrap().to_owned())
    };
    assert_eq!(outcome(&provider).as_deref(), Some("started"));
    assert_eq!(outcome(&consumer).as_deref(), Some("started"));
    assert_eq!(outcome(&left_out), None);
    wait(&e, &consumer, "running");
    wait(&e, &provider, "running");
    assert_eq!(e.view(&left_out).unwrap().status, "stopped");
    // Running services are reported, not started twice.
    let again = e.start_all();
    assert!(again
        .iter()
        .filter(|r| r.id != "mineru")
        .all(|r| r.outcome == "running"));
    let stopped = e.stop_all();
    assert_eq!(stopped.len(), 2);
    wait(&e, &consumer, "stopped");
    wait(&e, &provider, "stopped");
    // The flag survives a reload.
    let loaded = Engine::new(root.path().to_path_buf(), PathBuf::from("/missing-uv")).unwrap();
    assert!(loaded.view(&left_out).unwrap().config.skip_start_all);
    assert!(!loaded.view(&consumer).unwrap().config.skip_start_all);
}

#[test]
fn a_service_that_stops_unexpectedly_is_restarted_until_it_keeps_failing() {
    std::env::set_var("FLINT_RESTART_DELAY_MS", "50");
    let (root, e) = engine();
    // Custom services do not restart unless asked to.
    let id = add(&e, root.path(), "http");
    assert!(!e.view(&id).unwrap().config.restarts());
    let request =
        |json: serde_json::Value| e.handle(serde_json::from_value::<Request>(json).unwrap());
    let view = request(serde_json::json!(
        {"method":"set_restart","params":{"id":id,"enabled":true}}
    ))
    .unwrap();
    assert_eq!(view["config"]["restartOnFailure"], true);
    e.start(&id).unwrap();
    wait(&e, &id, "running");
    let first = e.view(&id).unwrap().pid;
    let port = e.view(&id).unwrap().config.port;
    let _ = std::net::TcpStream::connect(("127.0.0.1", port)).and_then(|mut s| {
        use std::io::Write;
        s.write_all(b"GET /exit HTTP/1.0\r\n\r\n")
    });
    // It comes back by itself, as a new process.
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let v = e.view(&id).unwrap();
        if v.status == "running" && v.pid.is_some() && v.pid != first {
            break;
        }
        assert!(Instant::now() < deadline, "not restarted: {v:?}");
        thread::sleep(Duration::from_millis(100));
    }
    assert!(e.logs(&id).unwrap().contains("restarting in"));
    e.stop(&id).unwrap();
    wait(&e, &id, "stopped");

    // One that keeps stopping is given up on, with the reason.
    let dies = add(&e, root.path(), "dies");
    e.set_restart(&dies, true).unwrap();
    e.start(&dies).unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    let v = loop {
        let v = e.view(&dies).unwrap();
        if v.status == "error" {
            break v;
        }
        assert!(Instant::now() < deadline, "still restarting: {v:?}");
        thread::sleep(Duration::from_millis(100));
    };
    assert_eq!(v.error.unwrap().code(), "restart_gave_up");
    // A service that never got running is not restarted.
    let crash = add(&e, root.path(), "crash");
    e.set_restart(&crash, true).unwrap();
    e.start(&crash).unwrap();
    wait(&e, &crash, "error");
    assert!(!e.logs(&crash).unwrap().contains("restarting in"));
}
