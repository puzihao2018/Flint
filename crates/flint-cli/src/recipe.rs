//! `flint recipe init | test | lock`: the contributor path for data recipes.
//!
//! `test` does what CI does for every recipe (.github/workflows/recipes.yml
//! runs this very command): host a throwaway Flint with the recipe loaded
//! from its folder, register the newest release, run the recipe's setup
//! script, install, start until the health and API checks pass, make one
//! real request with the smoke script, measure disk use, stop and remove.
use super::{act, call, connect, local, uv, Failure, Outcome, Wait};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(clap::Subcommand)]
pub(crate) enum RecipeCommand {
    /// Write a new data recipe to start from: `<id>.recipe.yaml` and
    /// `<id>.json` in registry/ (or --dir). Then edit them, lock and test.
    Init {
        /// Package ID: lowercase letters, digits and '-'.
        id: String,
        /// How it installs: a Python package (python-uv), an npm package
        /// (node) or prebuilt archives from GitHub releases (binary).
        #[arg(long, default_value = "python-uv", value_parser = ["python-uv", "node", "binary"])]
        kind: String,
        /// The release to start with, e.g. 1.4.2.
        #[arg(long)]
        version: String,
        /// Display name (default: the ID).
        #[arg(long)]
        name: Option<String>,
        /// PyPI or npm package name (default: the ID).
        #[arg(long)]
        package: Option<String>,
        /// binary: the GitHub repository with the release archives (owner/repo).
        #[arg(long, required_if_eq("kind", "binary"))]
        github: Option<String>,
        /// The port the service listens on by default.
        #[arg(long, default_value_t = 8000)]
        port: u16,
        /// Serves MCP over Streamable HTTP rather than a plain HTTP API.
        #[arg(long)]
        mcp: bool,
        /// Folder to write to (default: registry/ here, else this folder).
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Install, start, check and remove a recipe in a throwaway Flint,
    /// exactly as CI does. TARGET is a recipe ID in registry/, a folder
    /// with one recipe, or a `<id>.recipe.yaml`.
    Test {
        target: String,
        /// The release to test (default: the newest).
        #[arg(long)]
        version: Option<String>,
        /// Keep the service, its files and the data folder afterwards.
        #[arg(long)]
        keep: bool,
        /// Give up on install or start after this many seconds each.
        #[arg(long, default_value_t = 3600, value_name = "SECONDS")]
        timeout: u64,
        /// Install this runtime variant even if this machine cannot run it
        /// (e.g. cuda13 on a runner without a GPU), then check it with
        /// scripts/smoke/<id>-<variant>.py instead of starting it.
        #[arg(long)]
        variant: Option<String>,
    },
    /// Write the dependency locks (python-uv, node) or archive pins (binary)
    /// for every release and platform, with scripts/ from a Flint checkout.
    Lock {
        id: String,
        /// Only check that they are current.
        #[arg(long)]
        check: bool,
    },
}

pub(crate) fn run(command: RecipeCommand, data_dir: Option<PathBuf>, json: bool) -> Outcome {
    match command {
        RecipeCommand::Init {
            id,
            kind,
            version,
            name,
            package,
            github,
            port,
            mcp,
            dir,
        } => init(Init {
            name: name.unwrap_or_else(|| id.clone()),
            package: package.unwrap_or_else(|| id.clone()),
            id,
            kind,
            version,
            github,
            port,
            mcp,
            dir: dir.unwrap_or_else(|| {
                if Path::new("registry").is_dir() {
                    "registry".into()
                } else {
                    ".".into()
                }
            }),
        }),
        RecipeCommand::Test {
            target,
            version,
            keep,
            timeout,
            variant,
        } => test(&target, version, keep, timeout, variant, data_dir, json),
        RecipeCommand::Lock { id, check } => lock(&id, check),
    }
}

/// Today as YYYY-MM-DD (UTC), for `lockedAt`.
fn today() -> String {
    let days = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() / 86_400)
        .unwrap_or(0) as i64;
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

struct Init {
    id: String,
    kind: String,
    version: String,
    name: String,
    package: String,
    github: Option<String>,
    port: u16,
    mcp: bool,
    dir: PathBuf,
}

fn init(o: Init) -> Outcome {
    let id = &o.id;
    if id.is_empty()
        || !id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err(Failure::Other(
            "the ID must be lowercase letters, digits and '-'".into(),
        ));
    }
    let recipe_path = o.dir.join(format!("{id}.recipe.yaml"));
    let catalog_path = o.dir.join(format!("{id}.json"));
    for p in [&recipe_path, &catalog_path] {
        if p.exists() {
            return Err(Failure::Other(format!(
                "{} already exists; edit it instead",
                p.display()
            )));
        }
    }
    let protocol = if o.mcp { "mcp-http" } else { "http-api" };
    let (environment, run) = match o.kind.as_str() {
        "python-uv" => (
            format!(
                "  kind: python-uv\n  python: \"3.12\"\n  packages: [\"{}==${{version}}\"]\n  lockedAt: \"{}T00:00:00Z\"\n",
                o.package,
                today()
            ),
            format!(
                "    # A console script of the package; or `module:` to run python -m.\n    script: {}\n",
                o.package.rsplit('/').next().unwrap_or(&o.package)
            ),
        ),
        "node" => {
            let pins = fs::read_to_string(o.dir.join("node.json"))
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok());
            let node = pins
                .as_ref()
                .and_then(|p| p["versions"].as_object())
                .and_then(|v| v.keys().max_by_key(|k| version_key(k)).cloned())
                .ok_or_else(|| {
                    Failure::Other(format!(
                        "no Node.js pins in {}; run this in a Flint checkout",
                        o.dir.join("node.json").display()
                    ))
                })?;
            (
                format!(
                    "  kind: node\n  node: \"{node}\"\n  packages: [\"{}@${{version}}\"]\n  lockedAt: \"{}T00:00:00Z\"\n",
                    o.package,
                    today()
                ),
                format!(
                    "    # A bin from the package's package.json.\n    script: {}\n",
                    o.package.rsplit('/').next().unwrap_or(&o.package)
                ),
            )
        }
        _ => {
            let github = o.github.clone().unwrap_or_default();
            if github.split('/').count() != 2 {
                return Err(Failure::Other("--github must be owner/repo".into()));
            }
            (
                format!(
                    "  kind: binary\n  github: {github}\n  tag: \"v${{version}}\"\n  # Asset name patterns per platform and variant; `flint recipe lock {id}`\n  # pins each match (URL, SHA-256) in {id}.json.\n  assets:\n    macos-arm64:\n      cpu: [\"*macos*arm64*\"]\n    linux-x64:\n      cpu: [\"*linux*x64*\"]\n    windows-x64:\n      cpu: [\"*win*x64*\"]\n"
                ),
                format!("    # The executable inside the archives.\n    binary: {id}\n"),
            )
        }
    };
    let recipe = format!(
        "# {name}: TODO one line on what it does. See docs/EN/RECIPES.md.\n\
         # Locks: flint recipe lock {id}   Test: flint recipe test {id}\n\
         schemaVersion: \"0.3\"\n\
         id: {id}\n\
         environment:\n  mode: managed\n{environment}\
         variants: [cpu]\n\
         parameters:\n  port:\n    default: {port}\n\
         service:\n  protocol: {protocol}\n  run:\n{run}    \
         args: [--host, \"${{host}}\", --port, \"${{port}}\"]\n  \
         # A path that answers 200 once the service is ready.\n  \
         healthPath: {health}\n",
        name = o.name,
        port = o.port,
        health = if o.mcp { "/mcp" } else { "/health" },
    );
    let upstream = match &o.github {
        Some(g) => format!("https://github.com/{g}"),
        None => "https://github.com/OWNER/REPO".into(),
    };
    let catalog = json!({
        "schemaVersion": "0.1",
        "id": id,
        "name": o.name,
        "category": "service",
        "tier": "community",
        "categories": ["developer"],
        "protocol": protocol,
        "exposes": [if o.mcp { "mcp" } else { "http-api" }],
        "upstream": upstream,
        "license": "TODO",
        "description": "TODO: one sentence, in English, on what it does for the user.",
        "support": {
            "macos-arm64": "untested",
            "linux-x64": "untested",
            "windows-x64": "untested"
        },
        "releases": [{
            "version": o.version,
            "label": o.version,
            "notes": "TODO: what this release offers."
        }]
    });
    fs::create_dir_all(&o.dir)?;
    fs::write(&recipe_path, recipe)?;
    fs::write(
        &catalog_path,
        serde_json::to_string_pretty(&catalog).unwrap_or_default() + "\n",
    )?;
    Ok(json!({
        "id": id,
        "files": [recipe_path, catalog_path],
        "next": [
            format!("Fill in the TODOs in {} (description, upstream, license, categories, support) and check the run command and healthPath in {}", catalog_path.display(), recipe_path.display()),
            format!("flint recipe lock {id}"),
            format!("flint recipe test {id}"),
            format!("Optional: scripts/smoke/{id}.py makes one real request (see the others there)"),
            "Open a pull request with the recipe template (docs/EN/CONTRIBUTING.md)".to_owned(),
        ],
    }))
}

fn version_key(v: &str) -> Vec<u64> {
    v.split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .map(|p| p.parse().unwrap_or(0))
        .collect()
}

/// The folder holding the recipe and its ID.
fn locate(target: &str) -> Result<(PathBuf, String), Failure> {
    let path = Path::new(target);
    if let Some(id) = path
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_suffix(".recipe.yaml"))
    {
        let dir = path.parent().filter(|p| !p.as_os_str().is_empty());
        return Ok((dir.unwrap_or(Path::new(".")).to_path_buf(), id.to_owned()));
    }
    if path.is_dir() {
        let ids: Vec<String> = fs::read_dir(path)?
            .flatten()
            .filter_map(|e| {
                e.file_name()
                    .to_str()?
                    .strip_suffix(".recipe.yaml")
                    .map(str::to_owned)
            })
            .collect();
        return match ids.as_slice() {
            [id] => Ok((path.to_path_buf(), id.clone())),
            [] => Err(Failure::Other(format!(
                "there is no *.recipe.yaml in {target}"
            ))),
            _ => Err(Failure::Other(format!(
                "{target} has several recipes; name one, e.g. {}/{}.recipe.yaml",
                target.trim_end_matches('/'),
                ids[0]
            ))),
        };
    }
    // An ID: look in registry/ here or in a parent folder.
    let mut dir = std::env::current_dir()?;
    loop {
        if dir
            .join("registry")
            .join(format!("{target}.recipe.yaml"))
            .exists()
        {
            return Ok((dir.join("registry"), target.to_owned()));
        }
        if !dir.pop() {
            return Err(Failure::Other(format!(
                "no recipe {target}: give a recipe ID in registry/, a folder or a .recipe.yaml"
            )));
        }
    }
}

fn say(json: bool, text: &str) {
    if !json {
        eprintln!("{text}");
    }
}

/// A Flint host for the test, stopped when dropped.
struct Host(Child);
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn folder_size(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => folder_size(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

fn test(
    target: &str,
    version: Option<String>,
    keep: bool,
    timeout: u64,
    variant: Option<String>,
    data_dir: Option<PathBuf>,
    json: bool,
) -> Outcome {
    let (dir, id) = locate(target)?;
    let dir = std::path::absolute(&dir)?;
    let recipe_file = dir.join(format!("{id}.recipe.yaml"));
    // Parse it here first, so a broken recipe fails in a second.
    flint_core::engine::use_local_recipes(&recipe_file).map_err(local)?;
    let catalog: Value = serde_json::from_str(&fs::read_to_string(dir.join(format!("{id}.json")))?)
        .map_err(|e| Failure::Other(e.to_string()))?;
    let version = match version {
        Some(v) => v,
        None => catalog["releases"]
            .as_array()
            .and_then(|r| r.last())
            .and_then(|r| r["version"].as_str())
            .map(str::to_owned)
            .ok_or_else(|| Failure::Other(format!("{id}.json lists no release")))?,
    };
    // A throwaway data folder, unless one was given (CI gives one).
    let given = data_dir.or_else(|| std::env::var_os("FLINT_DATA_DIR").map(PathBuf::from));
    let root = match &given {
        Some(d) => d.clone(),
        None => std::env::temp_dir().join(format!("flint-recipe-test-{id}-{}", std::process::id())),
    };
    fs::create_dir_all(&root)?;
    let root = std::path::absolute(&root)?;
    say(
        json,
        &format!("Testing {id} {version} in {}", root.display()),
    );

    let started = Instant::now();
    let log = fs::File::create(root.join("recipe-test-serve.log"))?;
    let host = Host(
        Command::new(std::env::current_exe()?)
            .arg("--data-dir")
            .arg(&root)
            .args(["serve", "--no-auto-start", "--recipe-dir"])
            .arg(&recipe_file)
            .env("FLINT_UV", uv())
            // --variant, else the variant CI asked for (a catalog's smokeVariant).
            .env(
                "FLINT_TEST_VARIANT",
                variant
                    .clone()
                    .or_else(|| std::env::var("FLINT_TEST_VARIANT").ok())
                    .unwrap_or_default(),
            )
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(log)
            .spawn()?,
    );
    let mut client = loop {
        match connect(&root) {
            Ok(c) => break c,
            Err(_) if started.elapsed() < Duration::from_secs(60) => {
                std::thread::sleep(Duration::from_millis(300))
            }
            Err(e) => return Err(e),
        }
    };
    let service = call(
        &mut client,
        "add_release",
        json!({ "recipe": id, "version": version }),
    )?["id"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let mut report = json!({ "id": id, "version": version, "service": service, "dataDir": root });
    let result = steps(
        &root,
        &dir,
        &id,
        &service,
        timeout,
        variant.as_deref(),
        json,
        &mut client,
        &mut report,
    );
    if result.is_err() {
        if let Ok(logs) = call(&mut client, "logs", json!({ "id": service })) {
            let logs = logs.as_str().unwrap_or_default();
            let tail: Vec<&str> = logs.lines().rev().take(80).collect();
            eprintln!("--- last lines of the service log ---");
            for line in tail.into_iter().rev() {
                eprintln!("{line}");
            }
        }
    }
    let wait = Wait {
        no_wait: false,
        timeout: Some(120),
    };
    let _ = act(&root, &mut client, "stop", &service, &wait);
    if !keep {
        let _ = call(
            &mut client,
            "remove",
            json!({ "id": service, "options": {"environment": true, "models": true, "data": true} }),
        );
    }
    drop(client);
    drop(host);
    if result.is_ok() && !keep && given.is_none() {
        let _ = fs::remove_dir_all(&root);
        report["dataDir"] = Value::Null;
    } else if result.is_err() {
        eprintln!("The data folder is kept for a look: {}", root.display());
    }
    result?;
    report["seconds"] = json!(started.elapsed().as_secs());
    say(
        json,
        &format!(
            "{id} {version} passed in {} s.",
            started.elapsed().as_secs()
        ),
    );
    Ok(if json { report } else { Value::Null })
}

#[allow(clippy::too_many_arguments)]
fn steps(
    root: &Path,
    dir: &Path,
    id: &str,
    service: &str,
    timeout: u64,
    variant: Option<&str>,
    json: bool,
    client: &mut flint_core::host::Client,
    report: &mut Value,
) -> Result<(), Failure> {
    let repo = dir.parent().unwrap_or(dir).to_path_buf();
    let smoke = repo.join("scripts/smoke");
    let wait = Wait {
        no_wait: false,
        timeout: Some(timeout),
    };
    let exe_dir = std::env::current_exe()?
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    // Scripts call `flint`: this one, on this data folder.
    let path = std::env::join_paths(std::iter::once(exe_dir).chain(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    )))
    .map_err(|e| Failure::Other(e.to_string()))?;
    let script_env = |cmd: &mut Command| {
        cmd.env("FLINT_DATA_DIR", root).env("PATH", &path).env(
            "RUNNER_TEMP",
            std::env::var_os("RUNNER_TEMP").unwrap_or_else(|| root.as_os_str().to_owned()),
        );
    };
    let setup = smoke.join(format!("{id}.setup.sh"));
    if setup.exists() {
        say(json, &format!("Setup: {}", setup.display()));
        let mut cmd = Command::new("bash");
        cmd.arg(&setup).arg(service);
        script_env(&mut cmd);
        if !cmd.status()?.success() {
            return Err(Failure::Other(format!("{} failed", setup.display())));
        }
    }
    let t = Instant::now();
    say(json, "Install…");
    act(root, client, "install", service, &wait)?;
    report["installSeconds"] = json!(t.elapsed().as_secs());
    if let Some(variant) = variant {
        // A build this machine cannot run: prove it installed, and that it
        // is the build asked for, without starting it.
        let runtimes = call(client, "runtimes", Value::Null)?;
        let runtime = runtimes
            .as_array()
            .into_iter()
            .flatten()
            .find(|r| {
                r["services"]
                    .as_array()
                    .is_some_and(|s| s.iter().any(|x| x == service))
            })
            .cloned()
            .unwrap_or_default();
        if runtime["variant"] != variant || runtime["installed"] != true {
            return Err(Failure::Other(format!(
                "expected an installed {variant} runtime, got {runtime}"
            )));
        }
        let script = smoke.join(format!("{id}-{variant}.py"));
        if script.exists() {
            say(json, &format!("Check the build: {}", script.display()));
            let python = if cfg!(windows) { "python" } else { "python3" };
            let mut cmd = Command::new(python);
            cmd.arg(&script)
                .arg("--runtime")
                .arg(text_of(&runtime["path"]));
            script_env(&mut cmd);
            if !cmd.status()?.success() {
                return Err(Failure::Other(format!("{} failed", script.display())));
            }
        }
        say(
            json,
            &format!(
                "MEASURED {}",
                json!({"id": runtime["id"], "environment": runtime["sizeBytes"]})
            ),
        );
        return Ok(());
    }
    let t = Instant::now();
    say(json, "Start and pass the health checks…");
    let view = act(root, client, "start", service, &wait)?;
    report["startSeconds"] = json!(t.elapsed().as_secs());
    let endpoint = view["endpoint"].as_str().unwrap_or_default().to_owned();
    report["endpoint"] = json!(endpoint);
    let script = smoke.join(format!("{id}.py"));
    if script.exists() {
        say(json, &format!("A real request: {}", script.display()));
        let python = if cfg!(windows) { "python" } else { "python3" };
        let mut cmd = Command::new(python);
        cmd.arg(&script).arg("--base").arg(&endpoint);
        let fixture = repo.join("tests/fixtures/hello.pdf");
        if fixture.exists() {
            cmd.arg(fixture);
        }
        script_env(&mut cmd);
        if !cmd.status()?.success() {
            return Err(Failure::Other(format!("{} failed", script.display())));
        }
        report["smoke"] = json!(true);
    } else {
        say(
            json,
            &format!("No scripts/smoke/{id}.py, so only the health and API checks ran."),
        );
        report["smoke"] = json!(false);
    }
    // Disk use, for `sizes` in the catalog.
    let runtimes = call(client, "runtimes", Value::Null)?;
    if let Some(r) = runtimes.as_array().into_iter().flatten().find(|r| {
        r["services"]
            .as_array()
            .is_some_and(|s| s.iter().any(|x| x == service))
    }) {
        let measured = json!({
            "id": r["id"],
            "environment": r["sizeBytes"],
            "downloads": folder_size(&root.join("cache").join(service)),
        });
        // CI logs show this line; copy the numbers into `sizes`.
        say(json, &format!("MEASURED {measured}"));
        report["measured"] = measured;
    }
    Ok(())
}

fn text_of(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_owned()
}

fn lock(id: &str, check: bool) -> Outcome {
    let (dir, id) = locate(id)?;
    let repo = std::path::absolute(dir.parent().unwrap_or(&dir))?;
    let recipe = fs::read_to_string(dir.join(format!("{id}.recipe.yaml")))?;
    let binary = recipe.lines().any(|l| l.trim() == "kind: binary");
    let script = repo.join(if binary {
        "scripts/pin-binary.py"
    } else {
        "scripts/lock-recipe.py"
    });
    if !script.exists() {
        return Err(Failure::Other(format!(
            "{} is missing; run this in a Flint checkout",
            script.display()
        )));
    }
    let mut cmd = Command::new(uv());
    cmd.args(["run", "-q", "--with", "pyyaml", "python"])
        .arg(&script)
        .arg(&id)
        .current_dir(&repo);
    // lock-recipe.py writes unless --check; pin-binary.py only with --write.
    if check {
        cmd.arg("--check");
    } else if binary {
        cmd.arg("--write");
    }
    let status = cmd.status()?;
    if status.success() {
        Ok(Value::Null)
    } else {
        Err(Failure::Other(format!(
            "{} failed. Platforms this machine cannot resolve (for example a \
             package index it cannot reach) are locked in CI: push the recipe and \
             the `locks` job of .github/workflows/recipes.yml prints every lock \
             and pin to commit; save its log and run \
             `python3 scripts/locks-from-ci.py <log>` to write them.",
            script.file_name().unwrap_or_default().to_string_lossy()
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scaffold(dir: &Path, id: &str, kind: &str, mcp: bool) {
        init(Init {
            id: id.into(),
            kind: kind.into(),
            version: "1.2.3".into(),
            name: id.into(),
            package: id.into(),
            github: (kind == "binary").then(|| "owner/repo".into()),
            port: 8123,
            mcp,
            dir: dir.into(),
        })
        .ok()
        .expect("init");
    }

    #[test]
    fn new_recipes_parse_and_are_community() {
        let dir = tempfile::tempdir().unwrap();
        let registry = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry");
        fs::copy(registry.join("node.json"), dir.path().join("node.json")).unwrap();
        scaffold(dir.path(), "demo-py", "python-uv", false);
        scaffold(dir.path(), "demo-node", "node", true);
        for id in ["demo-py", "demo-node"] {
            let file = dir.path().join(format!("{id}.recipe.yaml"));
            assert_eq!(
                flint_core::engine::use_local_recipes(&file).ok(),
                Some(vec![id.to_owned()]),
                "{id}"
            );
        }
        let packages = flint_core::engine::catalog();
        let demo = packages.iter().find(|p| p["id"] == "demo-node").unwrap();
        assert_eq!(
            (&demo["tier"], &demo["source"], &demo["protocol"]),
            (&json!("community"), &json!("local"), &json!("mcp-http"))
        );
        // A binary recipe needs its archives pinned first, and says how.
        scaffold(dir.path(), "demo-bin", "binary", false);
        let e = flint_core::engine::use_local_recipes(&dir.path().join("demo-bin.recipe.yaml"))
            .unwrap_err();
        assert!(e.to_string().contains("flint recipe lock demo-bin"), "{e}");
        // Existing files are never overwritten.
        assert!(init(Init {
            id: "demo-py".into(),
            kind: "python-uv".into(),
            version: "1".into(),
            name: "x".into(),
            package: "x".into(),
            github: None,
            port: 8000,
            mcp: false,
            dir: dir.path().into(),
        })
        .is_err());
        assert_eq!(today().len(), 10);
    }
}
