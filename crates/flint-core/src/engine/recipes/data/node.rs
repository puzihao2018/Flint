//! `kind: node` recipes: npm packages installed from a committed
//! package-lock on a Node.js that Flint downloads, checks and keeps under
//! `runtimes/node/<version>/` (shared by every node recipe, like the Python
//! uv keeps under `runtimes/python/`).
use super::{archive, platform_key, Artifact, Environment};
use crate::engine::{err, Config, Engine, Result};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{atomic::AtomicBool, OnceLock},
};

const PINS: &str = include_str!("../../../../../../registry/node.json");

fn pins() -> &'static Value {
    static PINS_JSON: OnceLock<Value> = OnceLock::new();
    PINS_JSON.get_or_init(|| serde_json::from_str(PINS).expect("registry/node.json"))
}

/// The pinned archive of Node `version` for this platform.
pub(super) fn pin(version: &str) -> Option<Artifact> {
    let platform = platform_key(std::env::consts::OS, std::env::consts::ARCH);
    let mut v = pins()["versions"][version][&platform].clone();
    v.as_object()?;
    v["size"] = json!(0);
    serde_json::from_value(v).ok()
}

fn home(engine: &Engine, version: &str) -> PathBuf {
    engine.root.join("runtimes/node").join(version)
}

/// The folder holding `node` (`bin/` on macOS and Linux, the top on Windows).
fn bin_dir(engine: &Engine, version: &str) -> PathBuf {
    let top = home(engine, version).join("files");
    let inner = fs::read_dir(&top)
        .ok()
        .and_then(|mut d| d.find_map(|e| e.ok().map(|e| e.path()).filter(|p| p.is_dir())))
        .unwrap_or(top);
    if cfg!(windows) {
        inner
    } else {
        inner.join("bin")
    }
}

pub(super) fn executable(engine: &Engine, version: &str) -> PathBuf {
    bin_dir(engine, version).join(format!("node{}", std::env::consts::EXE_SUFFIX))
}

fn npm_cli(engine: &Engine, version: &str) -> PathBuf {
    let bin = bin_dir(engine, version);
    if cfg!(windows) {
        bin.join("node_modules/npm/bin/npm-cli.js")
    } else {
        bin.join("../lib/node_modules/npm/bin/npm-cli.js")
    }
}

/// Node first on PATH, so tools that start `node` find the managed one;
/// npm's cache in Flint's shared cache.
pub(super) fn env(engine: &Engine, version: &str, cmd: &mut Command) {
    let mut path = vec![bin_dir(engine, version)];
    path.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    if let Ok(joined) = std::env::join_paths(path) {
        cmd.env("PATH", joined);
    }
    cmd.env("npm_config_cache", engine.root.join("cache/npm"))
        .env("npm_config_update_notifier", "false")
        .env("npm_config_fund", "false")
        .env("npm_config_audit", "false");
}

/// Installed package names: the recipe's own first, then every package npm
/// placed at the top of node_modules (e.g. a dependency's CLI).
fn packages(env_dir: &Path) -> Vec<String> {
    let manifest: Value = fs::read(env_dir.join("package.json"))
        .ok()
        .and_then(|t| serde_json::from_slice(&t).ok())
        .unwrap_or_default();
    let mut names: Vec<String> = manifest["dependencies"]
        .as_object()
        .map(|d| d.keys().cloned().collect())
        .unwrap_or_default();
    let modules = env_dir.join("node_modules");
    let mut hoisted = Vec::new();
    for entry in fs::read_dir(&modules).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('@') {
            for inner in fs::read_dir(entry.path()).into_iter().flatten().flatten() {
                hoisted.push(format!("{name}/{}", inner.file_name().to_string_lossy()));
            }
        } else if !name.starts_with('.') {
            hoisted.push(name);
        }
    }
    hoisted.sort();
    for name in hoisted {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// The script of package bin `name` among the installed packages, read from
/// their package.json (never `.bin/` shims, which differ per OS).
pub(super) fn bin(env_dir: &Path, name: &str) -> Option<PathBuf> {
    for package in &packages(env_dir) {
        let dir = env_dir.join("node_modules").join(package);
        let Ok(text) = fs::read(dir.join("package.json")) else {
            continue;
        };
        let Ok(meta) = serde_json::from_slice::<Value>(&text) else {
            continue;
        };
        let short = package.rsplit('/').next().unwrap_or(package);
        let script = match &meta["bin"] {
            Value::String(s) if short == name => Some(s.as_str()),
            Value::Object(map) => map.get(name).and_then(Value::as_str),
            _ => None,
        };
        if let Some(script) = script {
            let path = dir.join(script);
            // A bin pointing outside its package is not one we run.
            if path.starts_with(&dir) && !script.contains("..") {
                return Some(path);
            }
        }
    }
    None
}

/// `name@version` → (`name`, `version`), scoped names included.
fn split_spec(spec: &str) -> Option<(&str, &str)> {
    let at = spec[1..].find('@')? + 1;
    Some((&spec[..at], &spec[at + 1..]))
}

fn ensure_node(engine: &Engine, c: &Config, cancel: &AtomicBool, version: &str) -> Result<()> {
    let artifact = pin(version).ok_or_else(|| msg!("release_lock_missing"))?;
    let home = home(engine, version);
    let done = home.join("files.done");
    if fs::read_to_string(&done).is_ok_and(|d| d.trim() == artifact.sha256)
        && executable(engine, version).is_file()
    {
        return Ok(());
    }
    let files = home.join("files");
    let _ = fs::remove_dir_all(&files);
    fs::create_dir_all(&files).map_err(err)?;
    let archive = home.join(&artifact.name);
    archive::download(engine, c, cancel, &artifact, &archive)?;
    engine.update(&c.id, |e| {
        e.view.stage = Some(msg!("stage_unpack", name = &artifact.name))
    });
    archive::unpack(&archive, &files).map_err(|e| {
        msg!(
            "unpack_failed",
            name = &artifact.name,
            error = e.to_string()
        )
    })?;
    let _ = fs::remove_file(&archive);
    fs::write(done, &artifact.sha256).map_err(err)
}

/// Node, then `npm ci` from the lock into the runtime's `env/`. Package
/// scripts do not run: any setup a recipe needs is a visible install step.
pub(super) fn install(
    engine: &Engine,
    c: &Config,
    cancel: &AtomicBool,
    environment: &Environment,
    lock: &str,
    name: &str,
) -> Result<()> {
    ensure_node(engine, c, cancel, &environment.node)?;
    let env_dir = engine.env_dir(c);
    fs::create_dir_all(&env_dir).map_err(err)?;
    let mut dependencies = serde_json::Map::new();
    for spec in &environment.packages {
        let spec = spec.replace("${version}", &c.version);
        let (name, version) = split_spec(&spec).ok_or_else(|| msg!("release_lock_missing"))?;
        dependencies.insert(name.into(), json!(version));
    }
    let manifest = json!({
        "name": format!("flint-{}", c.recipe),
        "private": true,
        "dependencies": dependencies,
    });
    fs::write(
        env_dir.join("package.json"),
        serde_json::to_string_pretty(&manifest).map_err(err)? + "\n",
    )
    .map_err(err)?;
    fs::write(env_dir.join("package-lock.json"), lock).map_err(err)?;
    let mut cmd = Command::new(executable(engine, &environment.node));
    cmd.arg(npm_cli(engine, &environment.node))
        .args([
            "ci",
            "--ignore-scripts",
            "--omit=dev",
            "--no-audit",
            "--no-fund",
        ])
        .current_dir(&env_dir);
    env(engine, &environment.node, &mut cmd);
    engine.step(
        c,
        cancel,
        msg!("stage_install_package", name = name, version = &c.version),
        &mut cmd,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_is_pinned_for_every_platform_and_specs_split() {
        for (version, platforms) in pins()["versions"].as_object().unwrap() {
            for platform in ["macos-arm64", "linux-x64", "windows-x64"] {
                let p = &platforms[platform];
                assert!(
                    p["url"]
                        .as_str()
                        .unwrap()
                        .starts_with("https://nodejs.org/dist/"),
                    "{version} {platform}"
                );
                assert_eq!(p["sha256"].as_str().unwrap().len(), 64);
            }
        }
        assert_eq!(
            split_spec("@playwright/mcp@0.0.87"),
            Some(("@playwright/mcp", "0.0.87"))
        );
        assert_eq!(split_spec("left-pad@1.3.0"), Some(("left-pad", "1.3.0")));
        assert_eq!(split_spec("left-pad"), None);
    }

    #[test]
    fn bins_resolve_from_package_json_and_stay_inside() {
        let dir = tempfile::tempdir().unwrap();
        let env = dir.path();
        fs::write(
            env.join("package.json"),
            r#"{"dependencies":{"@scope/tool":"1.0.0","plain":"1.0.0"}}"#,
        )
        .unwrap();
        let scoped = env.join("node_modules/@scope/tool");
        fs::create_dir_all(&scoped).unwrap();
        fs::write(
            scoped.join("package.json"),
            r#"{"bin":{"tool-cli":"cli.js","evil":"../../x.js"}}"#,
        )
        .unwrap();
        let plain = env.join("node_modules/plain");
        fs::create_dir_all(&plain).unwrap();
        fs::write(plain.join("package.json"), r#"{"bin":"index.js"}"#).unwrap();
        assert_eq!(bin(env, "tool-cli"), Some(scoped.join("cli.js")));
        assert_eq!(bin(env, "plain"), Some(plain.join("index.js")));
        // A dependency's CLI, hoisted by npm, is found too.
        let dep = env.join("node_modules/dep");
        fs::create_dir_all(&dep).unwrap();
        fs::write(dep.join("package.json"), r#"{"bin":{"dep-cli":"bin.js"}}"#).unwrap();
        assert_eq!(bin(env, "dep-cli"), Some(dep.join("bin.js")));
        assert_eq!(bin(env, "evil"), None);
        assert_eq!(bin(env, "missing"), None);
    }
}
