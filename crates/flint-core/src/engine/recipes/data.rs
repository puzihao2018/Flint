//! Data-only recipes: a built-in tool described entirely by files in
//! `registry/`, with no Rust of its own.
//!
//! - `<id>.recipe.yaml`: launcher.yaml schema 0.3 with a managed environment
//!   (how to install and run it; see docs/EN/RECIPES.md),
//! - `<id>.json`: its catalog entry (name, description, releases, support),
//! - `<id>-<version>-<platform>[-<variant>].lock`: pinned dependencies.
//!
//! One [`DataRecipe`] serves all of them. Commands name an entry point
//! (`script`) or module (`module`) of the managed environment, or a
//! `program`; arguments are data, never shell source.
use super::{platform_key, Recipe};
use crate::engine::{err, runtimes, Config, Engine, Result, VARIANTS};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, path::PathBuf, process::Command, sync::atomic::AtomicBool};

include!(concat!(env!("OUT_DIR"), "/data_recipes.rs"));

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct RecipeFile {
    schema_version: String,
    id: String,
    environment: Environment,
    /// Runtime variants in order of preference; Flint installs the first one
    /// this machine supports.
    variants: Vec<String>,
    parameters: Parameters,
    #[serde(default)]
    install: Vec<Step>,
    service: Service,
    /// Environment variables for every process of this recipe.
    #[serde(default)]
    env: BTreeMap<String, String>,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Environment {
    mode: String,
    kind: String,
    /// The Python version uv installs, e.g. "3.12".
    python: String,
    /// What the locks are compiled from (scripts/lock-recipe.py), e.g.
    /// `docling-serve==${version}`.
    packages: Vec<String>,
    /// Ignore packages published after this time when compiling locks, so
    /// regenerating them is reproducible (RFC 3339).
    locked_at: String,
    /// Extra package indexes per platform key, used both to compile the
    /// locks and to install from them, e.g. PyTorch's CPU wheels on Linux.
    #[serde(default)]
    indexes: BTreeMap<String, Vec<String>>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Parameters {
    port: Port,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Port {
    default: u16,
}
/// One command: exactly one of `script` (a console-script entry point of
/// the managed environment), `module` (`python -m`), or `program`.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    #[serde(default)]
    script: Option<String>,
    #[serde(default)]
    module: Option<String>,
    #[serde(default)]
    program: Option<String>,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
    /// What the step does, shown while it runs (install steps only).
    #[serde(default)]
    label: Option<String>,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Service {
    protocol: String,
    run: Step,
    health_path: String,
    /// Checks on the JSON body of the health response, all of which must hold.
    #[serde(default)]
    check: Vec<Check>,
}
/// `path` is dotted (`a.b.0.c`); `equals` may use `${version}`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Check {
    path: String,
    #[serde(default)]
    equals: Option<Value>,
    #[serde(default)]
    exists: Option<bool>,
}

pub(crate) struct DataRecipe {
    file: RecipeFile,
    id: &'static str,
    catalog: Value,
    locks: BTreeMap<String, &'static str>,
}

fn invalid(id: &str, why: impl std::fmt::Display) -> String {
    format!("registry recipe {id}: {why}")
}

impl Step {
    fn validate(&self, id: &str) -> std::result::Result<(), String> {
        let named = [&self.script, &self.module, &self.program]
            .iter()
            .filter(|v| v.is_some())
            .count();
        if named != 1 {
            return Err(invalid(
                id,
                "a command needs exactly one of script, module, program",
            ));
        }
        let name = self
            .script
            .as_deref()
            .or(self.module.as_deref())
            .or(self.program.as_deref())
            .unwrap();
        if name.trim().is_empty()
            || name.contains(['\0', '\n', '\r', '/', '\\']) && self.program.is_none()
        {
            return Err(invalid(id, format!("bad command name {name:?}")));
        }
        // Reuse the structured-command rules for program, args and env.
        crate::engine::CommandSpec {
            program: name.into(),
            args: self.args.clone(),
            env: self.env.clone(),
        }
        .validate()
        .map_err(|e| invalid(id, e))
    }
    fn preview(&self) -> String {
        let head = match (&self.script, &self.module) {
            (Some(s), _) => s.clone(),
            (_, Some(m)) => format!("python -m {m}"),
            _ => self.program.clone().unwrap_or_default(),
        };
        std::iter::once(head)
            .chain(self.args.iter().cloned())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

impl DataRecipe {
    /// Parse one recipe and its catalog; errors name the recipe and the problem.
    pub(crate) fn parse(
        recipe: &str,
        catalog: &str,
        locks: &[(&str, &'static str)],
    ) -> std::result::Result<Self, String> {
        let file: RecipeFile = serde_yaml::from_str(recipe).map_err(|e| invalid("?", e))?;
        let id = file.id.as_str();
        let mut catalog: Value = serde_json::from_str(catalog).map_err(|e| invalid(id, e))?;
        if file.schema_version != "0.3" {
            return Err(invalid(id, "schemaVersion must be \"0.3\""));
        }
        if catalog["id"] != id {
            return Err(invalid(id, "catalog id differs from recipe id"));
        }
        if !id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            || id.is_empty()
        {
            return Err(invalid(id, "id must be lowercase letters, digits and '-'"));
        }
        let e = &file.environment;
        if e.mode != "managed" || e.kind != "python-uv" || e.python.is_empty() {
            return Err(invalid(
                id,
                "environment must be mode managed, kind python-uv, with python",
            ));
        }
        if e.packages.is_empty() || e.locked_at.is_empty() {
            return Err(invalid(id, "environment needs packages and lockedAt"));
        }
        if e.indexes
            .values()
            .flatten()
            .any(|url| !url.starts_with("https://"))
        {
            return Err(invalid(id, "indexes must be https URLs"));
        }
        if file.variants.is_empty()
            || file
                .variants
                .iter()
                .any(|v| !VARIANTS.contains(&v.as_str()))
        {
            return Err(invalid(
                id,
                format!("variants must be some of {VARIANTS:?}"),
            ));
        }
        if !["http-api", "mcp-http"].contains(&file.service.protocol.as_str())
            || catalog["protocol"] != file.service.protocol.as_str()
        {
            return Err(invalid(
                id,
                "protocol must be http-api or mcp-http and match the catalog",
            ));
        }
        if file.parameters.port.default < 1024 {
            return Err(invalid(id, "default port must be 1024 or higher"));
        }
        if !file.service.health_path.starts_with('/') {
            return Err(invalid(id, "healthPath must start with /"));
        }
        for c in &file.service.check {
            if c.path.is_empty() || (c.equals.is_some() == c.exists.is_some()) {
                return Err(invalid(
                    id,
                    "each check needs a path and one of equals, exists",
                ));
            }
        }
        file.service.run.validate(id)?;
        for step in &file.install {
            step.validate(id)?;
        }
        crate::engine::CommandSpec {
            program: "env".into(),
            args: Vec::new(),
            env: file.env.clone(),
        }
        .validate()
        .map_err(|e| invalid(id, e))?;
        // The catalog shows what installing will run, and which variants exist.
        catalog["variants"] = json!(file.variants);
        catalog["installSteps"] = json!(std::iter::once(format!(
            "uv pip sync (pinned dependencies for Python {})",
            e.python
        ))
        .chain(file.install.iter().map(Step::preview))
        .collect::<Vec<_>>());
        if catalog["defaultPort"].is_null() {
            catalog["defaultPort"] = json!(file.parameters.port.default);
        }
        let id: &'static str = Box::leak(file.id.clone().into_boxed_str());
        Ok(Self {
            id,
            catalog,
            locks: locks.iter().map(|(n, t)| (n.to_string(), *t)).collect(),
            file,
        })
    }

    /// Every data recipe built into Flint.
    pub(crate) fn embedded() -> Vec<Self> {
        DATA_RECIPES
            .iter()
            .map(|(recipe, catalog, locks)| {
                Self::parse(recipe, catalog, locks).unwrap_or_else(|e| panic!("{e}"))
            })
            .collect()
    }

    fn release(&self, version: &str) -> Result<&Value> {
        self.catalog["releases"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|r| r["version"] == version)
            .ok_or_else(|| msg!("release_not_adapted"))
    }

    /// The lock for this release on this platform: a variant-specific one
    /// (`-<variant>.lock`) if present, else the platform's.
    fn lock(&self, version: &str, variant: &str) -> Result<&'static str> {
        let platform = platform_key(std::env::consts::OS, std::env::consts::ARCH);
        let base = format!("{}-{version}-{platform}", self.id);
        self.locks
            .get(&format!("{base}-{variant}.lock"))
            .or_else(|| self.locks.get(&format!("{base}.lock")))
            .copied()
            .ok_or_else(|| msg!("release_lock_missing"))
    }

    /// `--extra-index-url` arguments for this platform's extra indexes. The
    /// locks pin exact versions, so taking the best match across indexes is
    /// safe and lets e.g. `torch==2.x+cpu` come from PyTorch's index.
    fn index_args(&self) -> Vec<String> {
        let platform = platform_key(std::env::consts::OS, std::env::consts::ARCH);
        let urls = self.file.environment.indexes.get(&platform);
        let mut args: Vec<String> = urls
            .into_iter()
            .flatten()
            .flat_map(|u| ["--extra-index-url".to_owned(), u.clone()])
            .collect();
        if !args.is_empty() {
            args.extend(["--index-strategy".into(), "unsafe-best-match".into()]);
        }
        args
    }

    /// Lock file names, for checks.
    #[cfg(test)]
    pub(crate) fn lock_names(&self) -> impl Iterator<Item = &String> {
        self.locks.keys()
    }

    fn command(&self, engine: &Engine, c: &Config, step: &Step) -> Result<Command> {
        let expand = |v: &String| engine.expand(c, v);
        let mut cmd = match (&step.script, &step.module, &step.program) {
            (Some(script), _, _) => engine.script(c, script),
            (_, Some(module), _) => {
                let mut cmd = Command::new(engine.bin(c, "python"));
                cmd.args(["-P", "-m", module]);
                cmd
            }
            (_, _, Some(program)) => flint_platform::shell::program(program),
            _ => return Err(msg!("program_invalid")),
        };
        cmd.args(step.args.iter().map(expand))
            .envs(step.env.iter().map(|(k, v)| (k, expand(v))))
            .current_dir(engine.instance_dir(&c.id));
        Ok(cmd)
    }

    /// The value at dotted `path` (`a.b.0`) in `body`.
    fn lookup<'a>(body: &'a Value, path: &str) -> Option<&'a Value> {
        path.split('.').try_fold(body, |v, key| match v {
            Value::Array(items) => items.get(key.parse::<usize>().ok()?),
            _ => v.get(key),
        })
    }

    pub(crate) fn check_body(&self, c: &Config, body: &Value) -> Result<()> {
        for check in &self.file.service.check {
            let found = Self::lookup(body, &check.path);
            let ok = match (&check.equals, check.exists) {
                (Some(Value::String(s)), _) => {
                    found.and_then(Value::as_str) == Some(&s.replace("${version}", &c.version))
                }
                (Some(expected), _) => found == Some(expected),
                (None, Some(exists)) => found.is_some_and(|v| !v.is_null()) == exists,
                (None, None) => true,
            };
            if !ok {
                return Err(msg!("api_check_failed", path = &check.path));
            }
        }
        Ok(())
    }
}

impl Recipe for DataRecipe {
    fn id(&self) -> &'static str {
        self.id
    }
    fn variant(&self) -> Option<&'static str> {
        let supported = &crate::engine::hardware().variants;
        self.file
            .variants
            .iter()
            .find(|v| supported.contains(v))
            .and_then(|v| VARIANTS.iter().copied().find(|k| k == v))
    }
    fn catalog(&self) -> Value {
        self.catalog.clone()
    }
    fn new_instance(&self, version: &str) -> Result<Config> {
        self.release(version)?;
        let name = self.catalog["name"].as_str().unwrap_or(self.id);
        Ok(Config {
            version: version.into(),
            id: self.id.into(),
            name: format!("{name} {version}"),
            recipe: self.id.into(),
            port: self.file.parameters.port.default,
            command: String::new(),
            app_id: None,
            run: None,
            install_steps: Vec::new(),
            cwd: String::new(),
            protocol: self.file.service.protocol.clone(),
            health_path: self.file.service.health_path.clone(),
            tier: String::new(),
            model_source: String::new(),
            installed: false,
            models_ready: true,
            auto_start: false,
            runtime: None,
        })
    }
    fn validate(&self, c: &Config) -> Result<()> {
        self.release(&c.version).map(|_| ())
    }
    fn command_preview(&self, c: &Config) -> String {
        self.file
            .service
            .run
            .preview()
            .replace("${port}", &c.port.to_string())
            .replace("${host}", "127.0.0.1")
    }
    fn env(&self, engine: &Engine, c: &Config, cmd: &mut Command) {
        cmd.env("PYTHONUNBUFFERED", "1")
            .env("PYTHONNOUSERSITE", "1")
            .env("UV_CACHE_DIR", engine.root.join("cache/uv"))
            .env("UV_PYTHON_INSTALL_DIR", engine.root.join("runtimes/python"))
            .env("UV_PYTHON_PREFERENCE", "only-managed")
            .env("HF_HOME", engine.root.join("cache/huggingface"));
        for (k, v) in &self.file.env {
            cmd.env(k, engine.expand(c, v));
        }
    }
    fn install(&self, engine: &Engine, c: &Config, cancel: &AtomicBool) -> Result<()> {
        if !engine.uv.is_file() {
            return Err(msg!("uv_missing"));
        }
        let (_, _, variant) = c
            .runtime
            .as_deref()
            .and_then(runtimes::parse)
            .ok_or_else(|| {
                msg!(
                    "runtime_invalid",
                    runtime = c.runtime.clone().unwrap_or_default()
                )
            })?;
        let lock_text = self.lock(&c.version, variant)?;
        let python = &self.file.environment.python;
        if !engine.bin(c, "python").exists() {
            engine.step(
                c,
                cancel,
                msg!("stage_prepare_python", version = python),
                Command::new(&engine.uv)
                    .args(["venv", "--python", python])
                    .arg(engine.env_dir(c)),
            )?;
        }
        let lock = engine.runtime_dir(c).join("requirements.lock");
        fs::write(&lock, lock_text).map_err(err)?;
        let name = self.catalog["name"].as_str().unwrap_or(self.id);
        engine.step(
            c,
            cancel,
            msg!("stage_install_package", name = name, version = &c.version),
            Command::new(&engine.uv)
                .args(["pip", "sync", "--python"])
                .arg(engine.bin(c, "python"))
                .args(self.index_args())
                .arg(&lock),
        )?;
        let total = self.file.install.len();
        for (i, step) in self.file.install.iter().enumerate() {
            let label = match &step.label {
                Some(label) => msg!(
                    "stage_recipe_step",
                    step = i + 1,
                    total = total,
                    label = label
                ),
                None => msg!("stage_install_step", step = i + 1, total = total),
            };
            engine.step(c, cancel, label, &mut self.command(engine, c, step)?)?;
        }
        engine.update(&c.id, |e| e.view.config.installed = true);
        engine.save()?;
        engine.log(&c.id, msg!("install_complete"));
        Ok(())
    }
    fn ready_to_start(&self, _c: &Config) -> Result<()> {
        Ok(())
    }
    fn before_start(&self, _: &Engine, _: &Config, _: &AtomicBool) -> Result<()> {
        Ok(())
    }
    fn command(&self, engine: &Engine, c: &Config) -> Command {
        // Validated at parse time, so building it cannot fail.
        self.command(engine, c, &self.file.service.run)
            .expect("validated recipe command")
    }
    fn verify_api(
        &self,
        c: &Config,
        _http: &reqwest::blocking::Client,
        _base: &str,
        health: reqwest::blocking::Response,
    ) -> Result<()> {
        if self.file.service.check.is_empty() {
            return Ok(());
        }
        let body: Value = health.json().map_err(|_| msg!("api_check_not_json"))?;
        self.check_body(c, &body)
    }
    fn managed_paths(&self, engine: &Engine, c: &Config) -> Vec<(&'static str, PathBuf)> {
        vec![("environment", engine.runtime_dir(c))]
    }
}

#[cfg(test)]
mod tests;
