use flint_platform::process::{ProcessTree, GRACE};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Read, Seek, SeekFrom, Write},
    net::{Ipv4Addr, SocketAddrV4, TcpListener},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

mod catalog;
mod commands;
mod connections;
mod events;
mod groups;
pub use commands::CommandSpec;
pub use events::Event;
pub use groups::GroupResult;
mod diagnostics;
mod failures;
mod ports;
pub(crate) mod recipes;
mod removal;
mod runtimes;
mod switch;
mod updates;
pub use catalog::{
    catalog_status, refresh_catalog, set_online_catalog, use_cached_catalog, use_local_recipes,
    CatalogStatus, Skipped, INDEX_URL,
};
pub use ports::ensure_port_free;
pub use removal::{RemovalOptions, RemovalPreview};
pub use runtimes::{RuntimeInfo, RuntimeRecord, VARIANTS};
pub use switch::{Switch, SwitchState, VersionChoice};
pub use updates::{Change, ReleaseNote, UpdateInfo, UpdatePolicy};

pub use crate::message::Message;
pub type Result<T> = std::result::Result<T, Message>;

/// A service that stops unexpectedly more than this many times within
/// [`RESTART_WINDOW`] is not restarted again.
const RESTART_LIMIT: usize = 5;
const RESTART_WINDOW: Duration = Duration::from_secs(600);
fn err(e: impl std::fmt::Display) -> Message {
    Message::raw(e)
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// The built-in packages Flint can install, as shipped in this build, with
/// whether each runs on this machine (`availability`) but no service state.
/// [`Engine::catalog`] adds which releases are registered.
pub fn catalog() -> Vec<Value> {
    recipes::all()
        .iter()
        .map(|r| {
            let mut p = r.catalog();
            p["availability"] = recipes::availability(&p, r.variant(), hardware());
            let platform = recipes::platform_key(&hardware().os, &hardware().arch);
            // The size of the build Flint would install here, per release.
            let variant = p["availability"]["variant"].as_str().map(str::to_owned);
            for release in p["releases"].as_array_mut().into_iter().flatten() {
                release["size"] = recipes::measured_size(release, &platform, variant.as_deref())
                    .unwrap_or(Value::Null);
                // A release this machine can't run although the package can
                // (it needs a newer OS): listed, with the reason, never the default.
                if let Some(why) = recipes::release_requires(release, hardware()) {
                    release["unavailable"] = serde_json::to_value(why).unwrap_or(Value::Null);
                }
            }
            recipes::annotate_checks(&mut p, &platform, recipes::today());
            p
        })
        .collect()
}
pub use recipes::CATEGORIES;

static HARDWARE: std::sync::OnceLock<flint_platform::hardware::Hardware> =
    std::sync::OnceLock::new();

/// This machine's hardware, probed once per process (a few seconds at most).
pub fn hardware() -> &'static flint_platform::hardware::Hardware {
    HARDWARE.get_or_init(|| {
        let mut h = flint_platform::hardware::probe();
        // CI only: `flint recipe test --variant` installs a build this
        // machine cannot run (CUDA on a runner without a GPU) to prove it
        // resolves and installs, and a catalog's `smokeVariant` tests the
        // CPU build where the runner cannot use the GPU (macOS VMs have no
        // Metal device for PyTorch). Flint then offers that variant only.
        if let Ok(only) = std::env::var("FLINT_TEST_VARIANT") {
            if !only.is_empty() {
                h.variants = vec![only];
            }
        }
        h
    })
}

/// What `flint doctor` reports: the hardware probe, plus the runtime variant
/// each built-in package installs on this machine.
pub fn doctor() -> Value {
    let mut report = serde_json::to_value(hardware()).unwrap_or_default();
    report["packages"] = recipes::all()
        .iter()
        .map(|r| json!({ "id": r.id(), "variant": r.variant() }))
        .collect();
    // Whether a new terminal finds the `flint` command, and which one.
    report["cli"] = json!({ "onPath": flint_platform::cli::on_path() });
    report
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    #[serde(default = "legacy_release")]
    pub version: String,
    pub id: String,
    pub name: String,
    pub recipe: String,
    pub port: u16,
    pub command: String,
    #[serde(default)]
    pub app_id: Option<String>,
    #[serde(default)]
    pub run: Option<CommandSpec>,
    #[serde(default)]
    pub install_steps: Vec<CommandSpec>,
    pub cwd: String,
    pub protocol: String,
    pub health_path: String,
    pub tier: String,
    pub model_source: String,
    #[serde(default)]
    pub installed: bool,
    #[serde(default)]
    pub models_ready: bool,
    /// The runtime a built-in service runs on, `<package>/<version>+<variant>`
    /// (see the runtime store). Custom services have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime: Option<String>,
    /// The model a built-in service loads, for recipes that take one: an
    /// absolute file path or a Hugging Face repository id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The runtime this service ran on before its last version switch, so
    /// the switch can be undone in one step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_runtime: Option<String>,
    /// What this service does about new releases (built-in services).
    #[serde(default, skip_serializing_if = "UpdatePolicy::is_default")]
    pub update_policy: UpdatePolicy,
    /// Start this service whenever its host (the desktop app or
    /// `flint serve`) starts.
    #[serde(default)]
    pub auto_start: bool,
    /// Leave this service out of "Start all" (every service is in it by
    /// default). It still starts when a service in Start all uses it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub skip_start_all: bool,
    /// Restart the service when it stops unexpectedly after it was running.
    /// Unset means the default: on for built-in (catalog) services, off for
    /// custom ones. See [`Config::restarts`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restart_on_failure: Option<bool>,
    /// A built-in recipe's on/off settings that differ from its default
    /// (recipe `options`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub options: BTreeMap<String, bool>,
    /// Other services this one uses, by what they provide (`openai-api`):
    /// a built-in recipe declares what it can use (`uses`) and a catalog
    /// entry what a package offers (`provides`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub connections: BTreeMap<String, Connection>,
}
/// A service this one uses: its ID, and the address it had when this
/// service last started (a change is logged, never silent).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Connection {
    pub service: String,
    pub url: String,
}
fn legacy_release() -> String {
    recipes::mineru::LEGACY_VERSION.into()
}

impl Config {
    /// Whether Flint restarts this service after an unexpected stop.
    pub fn restarts(&self) -> bool {
        self.restart_on_failure.unwrap_or(self.recipe != "custom")
    }
    /// The default MinerU service (the built-in recipe Flint ships with).
    pub fn mineru() -> Self {
        recipes::mineru::default_config()
    }
    pub fn validate(&self) -> Result<()> {
        let recipe = recipes::find(&self.recipe);
        if let Some(recipe) = recipe {
            recipe.validate(self)?;
        }
        if let Some(reference) = &self.runtime {
            match runtimes::parse(reference) {
                Some((package, version, _))
                    if recipe.is_some() && package == self.recipe && version == self.version => {}
                _ => return Err(msg!("runtime_invalid", runtime = reference)),
            }
        }
        if let Some(reference) = &self.previous_runtime {
            match runtimes::parse(reference) {
                Some((package, _, _)) if recipe.is_some() && package == self.recipe => {}
                _ => return Err(msg!("runtime_invalid", runtime = reference)),
            }
        }
        if self.name.trim().is_empty() || self.name.len() > 120 {
            return Err(msg!("name_required"));
        }
        if self.port < 1024 {
            return Err(msg!("port_out_of_range"));
        }
        if !["http-api", "mcp-http"].contains(&self.protocol.as_str()) {
            return Err(msg!("protocol_unsupported"));
        }
        if !self.health_path.is_empty()
            && (!self.health_path.starts_with('/')
                || self.health_path.starts_with("//")
                || self.health_path.contains(['\n', '\r', '\\', '#']))
        {
            return Err(msg!("health_path_invalid"));
        }
        if let Some(run) = &self.run {
            run.validate()?;
            if !self.command.is_empty() {
                return Err(msg!("run_and_command_conflict"));
            }
        }
        if self.install_steps.len() > 32 {
            return Err(msg!("too_many_install_steps"));
        }
        for step in &self.install_steps {
            step.validate()?;
        }
        if recipe.is_none()
            && ((self.run.is_none() && self.command.trim().is_empty())
                || !Path::new(&self.cwd).is_dir())
        {
            return Err(msg!("command_and_cwd_required"));
        }
        Ok(())
    }
}

#[derive(Clone, Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub config: Config,
    pub status: Status,
    /// What a busy service is doing right now, e.g. installing step 2 of 3.
    pub stage: Option<Message>,
    pub error: Option<Message>,
    pub pid: Option<u32>,
    pub started_at: Option<u64>,
    pub endpoint: String,
    pub command_preview: String,
    /// The latest version switch: in progress, done, or undone and why.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub switch: Option<Switch>,
    /// A newer release of this built-in service, under its update policy.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update: Option<UpdateInfo>,
    /// How to use it once it runs: pages to open (`open`: label, url) and
    /// copyable examples (`examples`: title, text), from the package's
    /// catalog `usage`, plus an MCP client entry for MCP services.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage: Option<Value>,
}
/// Lifecycle state of a service, serialized in lowercase ("running").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Stopped,
    Installing,
    Starting,
    Running,
    /// The process runs but its health checks keep failing.
    Unhealthy,
    Stopping,
    Removing,
    Error,
    /// Flint did not exit cleanly while this service was active.
    Interrupted,
}
impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Stopped => "stopped",
            Status::Installing => "installing",
            Status::Starting => "starting",
            Status::Running => "running",
            Status::Unhealthy => "unhealthy",
            Status::Stopping => "stopping",
            Status::Removing => "removing",
            Status::Error => "error",
            Status::Interrupted => "interrupted",
        }
    }
}
impl PartialEq<&str> for Status {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}
impl std::fmt::Display for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
pub(crate) struct Entry {
    view: View,
    cancel: Arc<AtomicBool>,
    busy: bool,
    removing: bool,
    /// Length of the service log when the current operation began, so a
    /// failure is explained from this attempt's output only.
    log_mark: u64,
}
#[derive(Clone)]
pub struct Engine {
    root: PathBuf,
    uv: PathBuf,
    registry: Arc<events::Registry>,
    closing: Arc<AtomicBool>,
    /// Runtimes being installed, updated, repaired or removed on their own.
    runtime_ops: Arc<std::sync::Mutex<std::collections::BTreeSet<String>>>,
}

impl Engine {
    pub fn new(root: PathBuf, uv: PathBuf) -> Result<Self> {
        fs::create_dir_all(&root).map_err(err)?;
        // Before services load, so ones from online-only packages resolve.
        catalog::use_cached_catalog(&root);
        let configs: Vec<Config> = if root.join("services.json").exists() {
            serde_json::from_slice(&fs::read(root.join("services.json")).map_err(err)?)
                .map_err(|e| msg!("config_corrupt", error = e.to_string()))?
        } else {
            Vec::new()
        };
        let engine = Self {
            root,
            uv,
            registry: Arc::default(),
            closing: Arc::new(AtomicBool::new(false)),
            runtime_ops: Arc::default(),
        };
        for mut c in configs {
            c.validate()?;
            if let Some(recipe) = recipes::find(&c.recipe) {
                recipe.migrate(&mut c);
            }
            if !c.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') || c.id.is_empty() {
                return Err(msg!("service_id_invalid"));
            }
            let mut view = engine.make_view(c);
            if engine
                .instance_dir(&view.config.id)
                .join("active.json")
                .exists()
            {
                view.status = Status::Interrupted;
                view.error = Some(msg!("previous_run_interrupted"));
            }
            engine.state().insert(
                view.config.id.clone(),
                Entry {
                    view,
                    cancel: Arc::new(AtomicBool::new(false)),
                    busy: false,
                    removing: false,
                    log_mark: 0,
                },
            );
        }
        if HARDWARE.get().is_none() {
            // Probe in the background so `doctor` answers at once later.
            thread::spawn(|| {
                hardware();
            });
        }
        engine.migrate_runtimes();
        engine.save()?;
        Ok(engine)
    }
    pub fn root(&self) -> String {
        self.root.display().to_string()
    }
    /// Every built-in package, each release listing the services registered
    /// for it (empty when none).
    pub fn catalog(&self) -> Vec<Value> {
        let state = self.state();
        let mut packages = catalog();
        for p in &mut packages {
            let id = p["id"].as_str().unwrap_or_default().to_owned();
            for r in p["releases"].as_array_mut().into_iter().flatten() {
                let services: Vec<&str> = state
                    .values()
                    .filter(|e| e.view.config.recipe == id && r["version"] == e.view.config.version)
                    .map(|e| e.view.config.id.as_str())
                    .collect();
                r["services"] = json!(services);
            }
        }
        packages
    }
    pub fn views(&self) -> Vec<View> {
        self.state().values().map(|e| e.view.clone()).collect()
    }
    pub fn view(&self, id: &str) -> Result<View> {
        self.state()
            .get(id)
            .map(|e| e.view.clone())
            .ok_or_else(|| msg!("service_not_found"))
    }
    /// Where a service keeps its data and log. Runtime operations, which act
    /// for no service, use `@<runtime>` and keep theirs inside the runtime.
    pub(crate) fn instance_dir(&self, id: &str) -> PathBuf {
        match id.strip_prefix('@').and_then(runtimes::parse) {
            Some((package, version, variant)) => self
                .root
                .join("runtimes")
                .join(package)
                .join(format!("{version}+{variant}"))
                .join("flint"),
            None => self.root.join("instances").join(id),
        }
    }
    fn cache_dir(&self, id: &str) -> PathBuf {
        if id.starts_with('@') {
            self.instance_dir(id).join("cache")
        } else {
            self.root.join("cache").join(id)
        }
    }
    pub fn log_path(&self, id: &str) -> Result<PathBuf> {
        self.view(id)?;
        Ok(self.instance_dir(id).join("service.log"))
    }
    fn env_dir(&self, c: &Config) -> PathBuf {
        self.runtime_dir(c).join("env")
    }
    /// A command that runs console script `name` from this service's runtime.
    /// It runs the entry point through the runtime's Python instead of the
    /// generated launcher, because launchers embed the absolute path of the
    /// environment they were installed into and break when it moves.
    pub fn script(&self, c: &Config, name: &str) -> Command {
        const SHIM: &str = "import sys;from importlib.metadata import entry_points as e;\
n=sys.argv[1];p=list(e(group='console_scripts',name=n));\
p or sys.exit('console script not found: '+n);sys.argv=[n]+sys.argv[2:];\
sys.exit(p[0].load()())";
        let mut cmd = Command::new(self.bin(c, "python"));
        cmd.args(["-P", "-c", SHIM, name]);
        cmd
    }
    fn bin(&self, c: &Config, name: &str) -> PathBuf {
        if cfg!(windows) {
            self.env_dir(c).join("Scripts").join(format!("{name}.exe"))
        } else {
            self.env_dir(c).join("bin").join(name)
        }
    }
    fn make_view(&self, c: Config) -> View {
        let preview = if let Some(recipe) = recipes::find(&c.recipe) {
            recipe.command_preview(&c)
        } else if let Some(run) = &c.run {
            run.preview()
        } else {
            c.command.replace("${port}", &c.port.to_string())
        };
        let endpoint = format!(
            "http://127.0.0.1:{}{}",
            c.port,
            if c.protocol == "mcp-http" {
                c.health_path.as_str()
            } else {
                ""
            }
        );
        View {
            status: Status::Stopped,
            stage: None,
            error: None,
            pid: None,
            started_at: None,
            command_preview: preview,
            switch: None,
            update: updates::update_for(&c),
            usage: recipes::usage(&c, &endpoint),
            endpoint,
            config: c,
        }
    }
    fn save(&self) -> Result<()> {
        let guard = self.state();
        self.save_entries(&guard)
    }
    fn save_entries(&self, guard: &BTreeMap<String, Entry>) -> Result<()> {
        let configs: Vec<_> = guard.values().map(|e| &e.view.config).collect();
        let data = serde_json::to_vec_pretty(&configs).map_err(err)?;
        let path = self.root.join("services.json");
        let tmp = path.with_extension("json.tmp");
        let mut f = File::create(&tmp).map_err(err)?;
        f.write_all(&data).map_err(err)?;
        f.sync_all().map_err(err)?;
        #[cfg(windows)]
        if path.exists() {
            fs::copy(&path, path.with_extension("json.bak")).map_err(err)?;
            fs::remove_file(&path).map_err(err)?;
        }
        fs::rename(tmp, path).map_err(err)?;
        Ok(())
    }
    pub fn upsert(&self, mut c: Config) -> Result<String> {
        if c.id.is_empty() {
            c.recipe = "custom".into();
        }
        {
            let mut inner = self.state();
            if c.id.is_empty() {
                c.id = uuid::Uuid::new_v4().to_string();
                c.recipe = "custom".into();
                c.runtime = None;
                c.previous_runtime = None;
                c.installed = c.install_steps.is_empty();
                c.models_ready = true;
            } else {
                let old = inner.get(&c.id).ok_or_else(|| msg!("service_not_found"))?;
                if old.busy || old.removing || old.view.status == "interrupted" {
                    return Err(msg!("stop_before_edit"));
                }
                c.recipe = old.view.config.recipe.clone();
                c.runtime = old.view.config.runtime.clone();
                c.previous_runtime = old.view.config.previous_runtime.clone();
                if c.version != old.view.config.version {
                    return Err(msg!("release_immutable"));
                }
                c.installed = old.view.config.installed;
                if recipes::find(&c.recipe).is_none()
                    && (c.cwd != old.view.config.cwd
                        || c.install_steps != old.view.config.install_steps)
                {
                    c.installed = c.install_steps.is_empty();
                }
                c.models_ready = old.view.config.models_ready && c.tier == old.view.config.tier;
                if let Some(recipe) = recipes::find(&c.recipe) {
                    recipe.refresh(&mut c);
                }
            }
            c.validate()?;
            let view = self.make_view(c.clone());
            inner.insert(
                c.id.clone(),
                Entry {
                    view,
                    cancel: Arc::new(AtomicBool::new(false)),
                    busy: false,
                    removing: false,
                    log_mark: 0,
                },
            );
        }
        self.save()?;
        Ok(c.id)
    }
    /// Select an adapted release without replacing another installed version.
    pub fn add_release(&self, recipe: &str, version: &str) -> Result<String> {
        let package = recipes::find(recipe).ok_or_else(|| msg!("recipe_unknown"))?;
        if let Some(why) = recipes::release_blocked(package, version, hardware()) {
            return Err(why);
        }
        let mut c = package.new_instance(version)?;
        let variant = package.variant().ok_or_else(|| {
            msg!(
                "package_no_variant",
                variants = package.catalog()["variants"].to_string()
            )
        })?;
        c.runtime = Some(runtimes::reference(recipe, version, variant));
        let mut inner = self.state();
        if let Some(e) = inner
            .values()
            .find(|e| e.view.config.recipe == recipe && e.view.config.version == version)
        {
            if e.removing {
                return Err(msg!("service_being_removed"));
            }
            return Ok(e.view.config.id.clone());
        }
        // IDs and names leave the version out (it switches); a second
        // service of the same package is "<name> 2" with ID "<package>-2".
        let (base_id, base_name) = (recipe.to_owned(), c.name.clone());
        let mut n = 1;
        while inner.contains_key(&c.id) || inner.values().any(|e| e.view.config.name == c.name) {
            n += 1;
            c.id = format!("{base_id}-{n}");
            c.name = format!("{base_name} {n}");
        }
        // The recipe's default port when it is free, else the next free one
        // (other Flint services and anything else listening both count), so
        // a service never fails to start over a port it was given.
        let default = c.port;
        c.port = (default..=65535)
            .chain(1024..default)
            .find(|port| {
                !inner.values().any(|e| e.view.config.port == *port)
                    && ensure_port_free(*port).is_ok()
            })
            .ok_or_else(|| msg!("no_free_port"))?;
        let id = c.id.clone();
        inner.insert(
            id.clone(),
            Entry {
                view: self.make_view(c),
                cancel: Arc::new(AtomicBool::new(false)),
                busy: false,
                removing: false,
                log_mark: 0,
            },
        );
        drop(inner);
        self.save()?;
        Ok(id)
    }
    pub fn remove(&self, id: &str) -> Result<()> {
        let mut inner = self.state();
        let e = inner.get(id).ok_or_else(|| msg!("service_not_found"))?;
        if e.busy || e.removing || e.view.status == "interrupted" {
            return Err(msg!("stop_or_resolve_first"));
        }
        let removed = inner.remove(id).unwrap();
        let before: Vec<_> = inner
            .iter()
            .map(|(k, e)| (k.clone(), e.view.config.connections.clone()))
            .collect();
        self.drop_connections_to(&mut inner, id);
        // Persist while holding the registry lock. If saving fails, leave the
        // service available in memory as well as in the previous on-disk list.
        if let Err(error) = self.save_entries(&inner) {
            for (k, connections) in before {
                if let Some(e) = inner.get_mut(&k) {
                    e.view.config.connections = connections;
                }
            }
            inner.insert(id.to_owned(), removed);
            return Err(error);
        }
        Ok(())
    }
    /// Turn "start when Flint starts" on or off. Unlike other settings this
    /// may change while the service runs.
    pub fn set_auto_start(&self, id: &str, enabled: bool) -> Result<View> {
        let mut inner = self.state();
        let e = inner.get_mut(id).ok_or_else(|| msg!("service_not_found"))?;
        if e.removing {
            return Err(msg!("service_being_removed"));
        }
        if e.view.config.auto_start == enabled {
            return Ok(e.view.clone());
        }
        e.view.config.auto_start = enabled;
        if let Err(error) = self.save_entries(&inner) {
            if let Some(e) = inner.get_mut(id) {
                e.view.config.auto_start = !enabled;
            }
            return Err(error);
        }
        Ok(inner[id].view.clone())
    }
    /// Turn one of a built-in recipe's `options` on or off for a service;
    /// used from its next start.
    pub fn set_option(&self, id: &str, name: &str, enabled: bool) -> Result<View> {
        let mut inner = self.state();
        let e = inner.get_mut(id).ok_or_else(|| msg!("service_not_found"))?;
        if e.removing {
            return Err(msg!("service_being_removed"));
        }
        let known = recipes::find(&e.view.config.recipe)
            .map(|r| r.catalog()["options"].clone())
            .unwrap_or_default()
            .as_array()
            .into_iter()
            .flatten()
            .any(|o| o["name"] == name);
        if !known {
            return Err(msg!("option_unknown", name = name));
        }
        let old = e.view.config.options.clone();
        e.view.config.options.insert(name.into(), enabled);
        if let Err(error) = self.save_entries(&inner) {
            if let Some(e) = inner.get_mut(id) {
                e.view.config.options = old;
            }
            return Err(error);
        }
        Ok(inner[id].view.clone())
    }
    /// Start every service marked to start with Flint. A host calls this once
    /// after it takes the data folder. A service that cannot start (not
    /// installed, port taken, left interrupted) keeps its state, shows why,
    /// and is noted in its log; the others still start.
    pub fn start_auto_services(&self) -> Vec<(String, Result<()>)> {
        let ids: Vec<String> = self
            .state()
            .values()
            .filter(|e| e.view.config.auto_start)
            .map(|e| e.view.config.id.clone())
            .collect();
        ids.into_iter()
            .map(|id| {
                self.log(&id, msg!("auto_starting"));
                let result = self.start_unattended(&id);
                if let Err(ref error) = result {
                    let error = msg!("auto_start_failed", error = error);
                    self.log(&id, &error);
                    self.update(&id, |e| e.view.error = Some(error));
                }
                (id, result)
            })
            .collect()
    }
    /// Start a service nobody is watching (at launch, or with Start all).
    /// A record left by a run Flint could not stop is cleared first when that
    /// process has ended and its port is free.
    fn start_unattended(&self, id: &str) -> Result<()> {
        let v = self.view(id)?;
        if v.status == "interrupted" {
            if !self.stale_record(id, v.config.port) {
                return Err(msg!("auto_start_interrupted"));
            }
            // Typically a shutdown or logout that did not let Flint stop the
            // service: its process is gone and its port is free, so the
            // record is safe to clear.
            self.log(id, msg!("auto_start_cleared_record"));
            self.acknowledge(id)?;
        }
        self.start(id)
    }
    /// Whether an interrupted run's process has ended and its port is free.
    /// An unreadable record, or a PID that is alive (maybe reused), is not stale.
    fn stale_record(&self, id: &str, port: u16) -> bool {
        let Ok(text) = fs::read(self.instance_dir(id).join("active.json")) else {
            return false;
        };
        let Some(pid) = serde_json::from_slice::<Value>(&text)
            .ok()
            .and_then(|v| v["pid"].as_u64())
            .and_then(|pid| u32::try_from(pid).ok())
        else {
            return false;
        };
        !flint_platform::process::is_running(pid) && ensure_port_free(port).is_ok()
    }
    pub fn acknowledge(&self, id: &str) -> Result<()> {
        let v = self.view(id)?;
        if v.status != "interrupted" {
            return Err(msg!("no_interruption_record"));
        }
        ensure_port_free(v.config.port)?;
        fs::remove_file(self.instance_dir(id).join("active.json")).map_err(err)?;
        self.update(id, |e| {
            e.view.status = Status::Stopped;
            e.view.error = None;
        });
        Ok(())
    }
    fn update(&self, id: &str, f: impl FnOnce(&mut Entry)) {
        if let Some(e) = self.state().get_mut(id) {
            f(e)
        }
    }
    fn reserve(&self, id: &str, status: Status) -> Result<(Config, Arc<AtomicBool>)> {
        if self.closing.load(Ordering::SeqCst) {
            return Err(msg!("flint_quitting"));
        }
        let mut guard = self.state();
        let e = guard.get_mut(id).ok_or_else(|| msg!("service_not_found"))?;
        if e.busy || e.removing || e.view.status == "interrupted" {
            return Err(msg!("service_busy"));
        }
        e.busy = true;
        e.cancel = Arc::new(AtomicBool::new(false));
        e.log_mark = fs::metadata(self.instance_dir(id).join("service.log")).map_or(0, |m| m.len());
        e.view.status = status;
        e.view.error = None;
        e.view.stage = None;
        Ok((e.view.config.clone(), e.cancel.clone()))
    }
    fn finish(&self, id: &str, result: Result<()>, cancelled: bool) {
        // Keep the operation reserved until its marker is removed.
        let _ = fs::remove_file(self.instance_dir(id).join("active.json"));
        // Say what went wrong in plain words when the log shows a common cause.
        let since = self.state().get(id).map_or(0, |e| e.log_mark);
        let result = match (result, self.view(id)) {
            (Err(error), Ok(view)) if !cancelled => Err(self.explain(&view.config, error, since)),
            (result, _) => result,
        };
        self.update(id, |e| {
            e.busy = false;
            e.view.pid = None;
            e.view.started_at = None;
            e.view.stage = None;
            match result {
                Ok(()) => {
                    e.view.status = Status::Stopped;
                    e.view.error = None;
                }
                Err(ref s) if cancelled => {
                    e.view.status = Status::Stopped;
                    e.view.error = Some(msg!("operation_cancelled", error = s));
                }
                Err(s) => {
                    e.view.status = Status::Error;
                    e.view.error = Some(s);
                }
            }
        });
        let _ = self.save();
    }
    fn log(&self, id: &str, line: impl std::fmt::Display) {
        let dir = self.instance_dir(id);
        let _ = fs::create_dir_all(&dir);
        if let Ok(mut f) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("service.log"))
        {
            let _ = writeln!(f, "[{}] {}", now(), line);
        }
    }
    fn log_file(&self, id: &str) -> Result<File> {
        let dir = self.instance_dir(id);
        fs::create_dir_all(&dir).map_err(err)?;
        let p = dir.join("service.log");
        if fs::metadata(&p)
            .map(|m| m.len() > 8 * 1024 * 1024)
            .unwrap_or(false)
        {
            let _ = fs::rename(&p, dir.join("previous.log"));
        }
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(p)
            .map_err(err)
    }
    pub fn logs(&self, id: &str) -> Result<String> {
        let p = self.log_path(id)?;
        if !p.exists() {
            return Ok(String::new());
        }
        let mut f = File::open(p).map_err(err)?;
        let len = f.metadata().map_err(err)?.len();
        f.seek(SeekFrom::Start(len.saturating_sub(64 * 1024)))
            .map_err(err)?;
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes).map_err(err)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
    fn process_env(&self, c: &Config, cmd: &mut Command) -> Result<()> {
        let data = self.instance_dir(&c.id).join("data");
        fs::create_dir_all(&data).map_err(err)?;
        fs::create_dir_all(self.cache_dir(&c.id)).map_err(err)?;
        // Tool-specific environment belongs to built-in recipes only; custom
        // commands keep their own.
        if let Some(recipe) = recipes::find(&c.recipe) {
            recipe.env(self, c, cmd);
        }
        cmd.env("LAUNCHER_DATA_DIR", &data)
            .env("LAUNCHER_CACHE_DIR", self.cache_dir(&c.id))
            .env("LAUNCHER_INSTANCE_ID", &c.id)
            .env("LAUNCHER_PORT", c.port.to_string())
            .env("LAUNCHER_HOST", "127.0.0.1");
        Ok(())
    }
    fn spawn(&self, c: &Config, cmd: &mut Command) -> Result<ProcessTree> {
        self.process_env(c, cmd)?;
        let f = self.log_file(&c.id)?;
        cmd.stdin(Stdio::null())
            .stdout(f.try_clone().map_err(err)?)
            .stderr(f);
        let mut child =
            ProcessTree::spawn(cmd).map_err(|e| msg!("cannot_execute", error = e.to_string()))?;
        self.update(&c.id, |e| e.view.pid = Some(child.id()));
        if let Err(e) = fs::write(
            self.instance_dir(&c.id).join("active.json"),
            json!({"pid":child.id(),"startedAt":now(),"port":c.port}).to_string(),
        ) {
            child.terminate(GRACE);
            return Err(err(e));
        }
        Ok(child)
    }
    fn step(
        &self,
        c: &Config,
        cancel: &AtomicBool,
        label: Message,
        cmd: &mut Command,
    ) -> Result<()> {
        if cancel.load(Ordering::SeqCst) {
            return Err(msg!("task_cancelled"));
        }
        self.log(&c.id, &label);
        self.update(&c.id, |e| e.view.stage = Some(label.clone()));
        let mut child = self.spawn(c, cmd)?;
        let start = Instant::now();
        loop {
            if cancel.load(Ordering::SeqCst) || start.elapsed() > Duration::from_secs(7200) {
                child.terminate(GRACE);
                return Err(msg!("task_cancelled_or_timed_out"));
            }
            if let Some(exit) = match child.try_wait() {
                Ok(value) => value,
                Err(e) => {
                    child.terminate(GRACE);
                    return Err(err(e));
                }
            } {
                child.kill_remaining();
                return if exit.success() {
                    Ok(())
                } else {
                    Err(msg!("step_failed", label = label, exit = exit))
                };
            }
            thread::sleep(Duration::from_millis(200));
        }
    }
    pub fn install(&self, id: &str) -> Result<()> {
        let config = self.view(id)?.config;
        if recipes::find(&config.recipe).is_none() && config.install_steps.is_empty() {
            return Err(msg!("no_install_steps"));
        }
        self.runtime_idle(&config)?;
        let (c, cancel) = self.reserve(id, Status::Installing)?;
        let engine = self.clone();
        thread::spawn(move || {
            let result = engine.install_inner(&c, &cancel);
            if let Err(ref e) = result {
                engine.log(&c.id, e)
            };
            engine.finish(&c.id, result, cancel.load(Ordering::SeqCst));
        });
        Ok(())
    }
    fn install_inner(&self, c: &Config, cancel: &AtomicBool) -> Result<()> {
        if let Some(recipe) = recipes::find(&c.recipe) {
            recipe.install(self, c, cancel)?;
            self.touch_runtime(c, |r| r.installed_at = Some(now()))?;
            return Ok(());
        }
        // A custom service: run its declared install steps in its own directory.
        self.update(&c.id, |e| e.view.config.installed = false);
        self.save()?;
        for (index, spec) in c.install_steps.iter().enumerate() {
            self.step(
                c,
                cancel,
                msg!(
                    "stage_install_step",
                    step = index + 1,
                    total = c.install_steps.len()
                ),
                &mut self.structured_command(c, spec)?,
            )?;
        }
        if cancel.load(Ordering::SeqCst) {
            return Err(msg!("install_cancelled"));
        }
        self.update(&c.id, |e| e.view.config.installed = true);
        if let Err(error) = self.save() {
            self.update(&c.id, |e| e.view.config.installed = false);
            return Err(error);
        }
        self.log(&c.id, msg!("install_complete"));
        Ok(())
    }
    pub fn start(&self, id: &str) -> Result<()> {
        let v = self.view(id)?;
        if !v.config.installed {
            return Err(msg!("install_first"));
        }
        if let Some(recipe) = recipes::find(&v.config.recipe) {
            recipe.ready_to_start(&v.config)?;
        }
        self.runtime_idle(&v.config)?;
        // Reserve first: a repeated start must not bind the port while the first
        // worker is performing its own preflight or starting the real server.
        let (c, cancel) = self.reserve(id, Status::Starting)?;
        if let Err(error) = self.port_free(&c) {
            self.finish(id, Err(error.clone()), false);
            return Err(error);
        }
        self.launch(c, cancel);
        Ok(())
    }
    /// Run a reserved service in the background until it stops or fails.
    fn launch(&self, c: Config, cancel: Arc<AtomicBool>) {
        let engine = self.clone();
        thread::spawn(move || {
            let mut ready = false;
            let result = engine.run(&c, &cancel, &mut ready);
            engine.supervise(&c, &cancel, result, ready);
        });
    }
    /// After a run ends: restart a service that was running and stopped on
    /// its own (when its setting allows, with backoff and a cap), otherwise
    /// record how it ended.
    pub(crate) fn supervise(
        &self,
        c: &Config,
        cancel: &AtomicBool,
        mut result: Result<()>,
        mut ready: bool,
    ) {
        let mut stops: Vec<Instant> = Vec::new();
        let result = loop {
            if let Err(ref e) = result {
                self.log(&c.id, e)
            };
            // Only a service that was running and then stopped on its own is
            // restarted; one that cannot start would fail again.
            let Err(error) = result else { break result };
            if !ready
                || cancel.load(Ordering::SeqCst)
                || self.closing.load(Ordering::SeqCst)
                || !self.restart_wanted(&c.id)
            {
                break Err(error);
            }
            stops.retain(|t| t.elapsed() < RESTART_WINDOW);
            stops.push(Instant::now());
            if stops.len() > RESTART_LIMIT {
                let error = msg!(
                    "restart_gave_up",
                    count = RESTART_LIMIT + 1,
                    minutes = RESTART_WINDOW.as_secs() / 60,
                    error = &error
                );
                self.log(&c.id, &error);
                break Err(error);
            }
            let attempt = stops.len();
            // 2, 4, 8, 16, 32 s (tests shorten the base step).
            let base = std::env::var("FLINT_RESTART_DELAY_MS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(2000u64);
            let delay = Duration::from_millis(base << (attempt - 1).min(5));
            let note = msg!(
                "restarting",
                seconds = delay.as_secs().max(1),
                attempt = attempt,
                limit = RESTART_LIMIT
            );
            self.log(&c.id, &note);
            self.update(&c.id, |e| {
                e.view.status = Status::Starting;
                e.view.pid = None;
                e.view.started_at = None;
                e.view.stage = Some(note);
                e.view.error = Some(error);
            });
            let until = Instant::now() + delay;
            while Instant::now() < until && !cancel.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(100));
            }
            if cancel.load(Ordering::SeqCst) {
                self.log(&c.id, msg!("service_stopped"));
                break Ok(());
            }
            ready = false;
            result = self.run(c, cancel, &mut ready);
        };
        self.finish(&c.id, result, cancel.load(Ordering::SeqCst));
    }
    /// The service's current restart setting (it may change while it runs).
    fn restart_wanted(&self, id: &str) -> bool {
        self.state()
            .get(id)
            .is_some_and(|e| e.view.config.restarts())
    }
    /// Turn "restart if it stops unexpectedly" on or off; takes effect at
    /// once, also while the service runs.
    pub fn set_restart(&self, id: &str, enabled: bool) -> Result<View> {
        let mut inner = self.state();
        let e = inner.get_mut(id).ok_or_else(|| msg!("service_not_found"))?;
        if e.removing {
            return Err(msg!("service_being_removed"));
        }
        let old = e.view.config.restart_on_failure;
        e.view.config.restart_on_failure = Some(enabled);
        if let Err(error) = self.save_entries(&inner) {
            if let Some(e) = inner.get_mut(id) {
                e.view.config.restart_on_failure = old;
            }
            return Err(error);
        }
        Ok(inner[id].view.clone())
    }
    /// A port that is taken says which free port to use instead
    /// (`suggestedPort`), so a person or an agent recovers in one step.
    fn port_free(&self, c: &Config) -> Result<()> {
        ensure_port_free(c.port).map_err(|error| {
            if !error.code().starts_with("port_in_use") {
                return error;
            }
            let taken: Vec<u16> = self
                .state()
                .values()
                .filter(|e| e.view.config.id != c.id)
                .map(|e| e.view.config.port)
                .collect();
            match (c.port.saturating_add(1)..=65535)
                .chain(1024..c.port)
                .find(|p| !taken.contains(p) && ensure_port_free(*p).is_ok())
            {
                Some(port) => error.with("suggestedPort", port),
                None => error,
            }
        })
    }
    fn run(&self, c: &Config, cancel: &AtomicBool, ready: &mut bool) -> Result<()> {
        self.port_free(c)?;
        let startup_timeout = recipes::find(&c.recipe).map_or(300, |r| r.startup_timeout());
        let mut cmd = if let Some(recipe) = recipes::find(&c.recipe) {
            recipe.before_start(self, c, cancel)?;
            recipe.command(self, c)
        } else if let Some(run) = &c.run {
            self.structured_command(c, run)?
        } else {
            let expanded = c.command.replace("${port}", &c.port.to_string());
            let mut cmd = flint_platform::shell::script(&expanded);
            cmd.current_dir(&c.cwd);
            cmd
        };
        self.log(
            &c.id,
            msg!("starting_service", name = &c.name, port = c.port),
        );
        let log_path = self.instance_dir(&c.id).join("service.log");
        let log_offset = fs::metadata(&log_path).map(|m| m.len()).unwrap_or(0);
        let mut child = self.spawn(c, &mut cmd)?;
        let beginning = Instant::now();
        let mut last_probe = Instant::now() - Duration::from_secs(3);
        let mut misses = 0;
        loop {
            if cancel.load(Ordering::SeqCst) {
                child.terminate(GRACE);
                self.log(&c.id, msg!("service_stopped"));
                return Ok(());
            }
            if let Some(exit) = match child.try_wait() {
                Ok(value) => value,
                Err(e) => {
                    child.terminate(GRACE);
                    return Err(err(e));
                }
            } {
                child.kill_remaining();
                return Err(ports::exit_error(
                    c.port, exit, *ready, &log_path, log_offset,
                ));
            }
            if !*ready && beginning.elapsed() > Duration::from_secs(startup_timeout) {
                child.terminate(GRACE);
                return Err(msg!("startup_timeout"));
            }
            if last_probe.elapsed() > Duration::from_secs(if *ready { 5 } else { 1 }) {
                last_probe = Instant::now();
                let check = probe(c, *ready).and_then(|()| {
                    if ports::owned_by(&child, c.port) {
                        Ok(())
                    } else {
                        Err(msg!("port_not_owned", port = c.port))
                    }
                });
                if check.is_ok() {
                    misses = 0;
                    if !*ready {
                        *ready = true;
                        self.update(&c.id, |e| {
                            e.view.status = Status::Running;
                            e.view.started_at = Some(now());
                            e.view.stage = None;
                        });
                        self.log(&c.id, msg!("check_passed"));
                        let _ = self.touch_runtime(c, |r| r.last_used = Some(now()));
                    } else {
                        self.update(&c.id, |e| {
                            e.view.status = Status::Running;
                            e.view.error = None;
                        });
                    }
                } else if *ready {
                    misses += 1;
                    if misses >= 3 {
                        // Say what the check saw, in plain words.
                        let error = match check {
                            Err(why) => msg!("unhealthy_because", error = &why),
                            Ok(()) => msg!("unhealthy"),
                        };
                        if misses == 3 {
                            self.log(&c.id, &error);
                        }
                        self.update(&c.id, |e| {
                            e.view.status = Status::Unhealthy;
                            e.view.error = Some(error);
                        });
                    }
                }
            }
            thread::sleep(Duration::from_millis(200));
        }
    }
    pub fn stop(&self, id: &str) -> Result<()> {
        let mut inner = self.state();
        let e = inner.get_mut(id).ok_or_else(|| msg!("service_not_found"))?;
        if !e.busy {
            return Ok(());
        }
        e.cancel.store(true, Ordering::SeqCst);
        e.view.status = Status::Stopping;
        e.view.stage = Some(msg!("stage_stopping"));
        Ok(())
    }
    pub fn shutdown(&self) {
        self.closing.store(true, Ordering::SeqCst);
        for e in self.state().values() {
            e.cancel.store(true, Ordering::SeqCst);
        }
        let deadline = Instant::now() + Duration::from_secs(15);
        while Instant::now() < deadline && self.state().values().any(|e| e.busy) {
            thread::sleep(Duration::from_millis(100));
        }
    }
}

fn client() -> Result<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(2))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(err)
}
fn probe(c: &Config, already_ready: bool) -> Result<()> {
    if c.protocol == "mcp-http" && already_ready {
        std::net::TcpStream::connect_timeout(
            &SocketAddrV4::new(Ipv4Addr::LOCALHOST, c.port).into(),
            Duration::from_secs(1),
        )
        .map_err(err)?;
        return Ok(());
    }
    let http = client()?;
    let base = format!("http://127.0.0.1:{}", c.port);
    if c.protocol == "mcp-http" {
        let response=http.post(format!("{base}{}",c.health_path)).header("Accept","application/json, text/event-stream")
          .json(&json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"launcher-probe","version":"0.1.0"}}})).send().map_err(err)?;
        let status = response.status();
        let session = response.headers().get("mcp-session-id").cloned();
        let is_sse = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .starts_with("text/event-stream");
        let value: Value = if is_sse {
            let mut reader = BufReader::new(response.take(1024 * 1024));
            let mut data = String::new();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).map_err(err)? == 0 {
                    return Err(msg!("mcp_stream_ended"));
                }
                if line.trim().is_empty() {
                    if !data.is_empty() {
                        let v: Value = serde_json::from_str(&data).map_err(err)?;
                        if v["id"] == 1 {
                            break v;
                        }
                        data.clear();
                    }
                } else if let Some(part) = line.strip_prefix("data:") {
                    if !data.is_empty() {
                        data.push('\n');
                    }
                    data.push_str(part.trim());
                }
            }
        } else {
            serde_json::from_reader(response.take(1024 * 1024)).map_err(err)?
        };
        let version = value["result"]["protocolVersion"].as_str().unwrap_or("");
        let valid = status.is_success()
            && value["jsonrpc"] == "2.0"
            && value["id"] == 1
            && version == "2025-03-26"
            && value["result"]["capabilities"].is_object();
        let initialized = if valid {
            let mut request = http
                .post(format!("{base}{}", c.health_path))
                .header("Accept", "application/json, text/event-stream")
                .header("MCP-Protocol-Version", version)
                .json(&json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
            if let Some(ref s) = session {
                request = request.header("Mcp-Session-Id", s);
            }
            request
                .send()
                .map(|r| r.status().is_success())
                .unwrap_or(false)
        } else {
            false
        };
        if let Some(session) = session {
            let _ = http
                .delete(format!("{base}{}", c.health_path))
                .header("Mcp-Session-Id", session)
                .header("MCP-Protocol-Version", version)
                .send();
        }
        if !valid || !initialized {
            return Err(msg!("mcp_initialize_failed"));
        }
        return Ok(());
    }
    let response = http
        .get(format!(
            "{base}{}",
            if c.health_path.is_empty() {
                "/"
            } else {
                &c.health_path
            }
        ))
        .send()
        .map_err(err)?;
    if !response.status().is_success() {
        return Err(msg!("http_check_failed"));
    }
    if let Some(recipe) = recipes::find(&c.recipe) {
        recipe.verify_api(c, &http, &base, response)?;
    }
    Ok(())
}
