//! `flint`: drive Flint from a terminal, a script or a coding agent.
//!
//! Every command except `serve` talks to the process that hosts the data
//! folder (the desktop app or `flint serve`) over its local socket, so the
//! CLI and the app always agree. `--json` prints machine-readable output on
//! stdout, including errors, and never mixes in prose.
use clap::{Parser, Subcommand};
use flint_core::{
    engine::Engine,
    host::{self, Client, RemoteError},
};
mod agent_guide;
mod recipe;

use serde_json::{json, Value};
use std::{
    io::{self, BufRead, Read, Seek, SeekFrom, Write},
    path::PathBuf,
    process::ExitCode,
    sync::mpsc,
    time::{Duration, Instant},
};

/// Exit codes, stable for scripts.
const FAILED: u8 = 1;
const NOT_RUNNING: u8 = 3;
const TIMED_OUT: u8 = 4;

#[derive(Parser)]
#[command(
    name = "flint",
    version,
    about = "Run and manage local services with Flint."
)]
struct Cli {
    /// Print JSON instead of text. Errors become {"error": {...}} on stdout.
    #[arg(long, global = true)]
    json: bool,
    /// Use this data folder instead of the default (also FLINT_DATA_DIR).
    #[arg(long, global = true, value_name = "DIR")]
    data_dir: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// List services and their state (the default).
    Status,
    /// Show one service in full.
    Get { id: String },
    /// Start a service and wait until it is healthy. `--all` starts every
    /// installed service in Start all, services they use first.
    Start {
        #[arg(required_unless_present = "all", conflicts_with = "all")]
        id: Option<String>,
        #[arg(long)]
        all: bool,
        #[command(flatten)]
        wait: Wait,
    },
    /// Stop a service and wait until it has exited. `--all` stops every
    /// service that runs.
    Stop {
        #[arg(required_unless_present = "all", conflicts_with = "all")]
        id: Option<String>,
        #[arg(long)]
        all: bool,
        #[command(flatten)]
        wait: Wait,
    },
    /// Run a service's install steps and wait for them to finish.
    Install {
        id: String,
        #[command(flatten)]
        wait: Wait,
    },
    /// List the versions a built-in service can switch to: installed ones
    /// switch without a download; "new data folder" ones start with an empty
    /// data folder (the current one is kept for switching back); "copies
    /// data" ones upgrade a copy of it one way and need --allow-data-copy.
    Versions { id: String },
    /// Switch a built-in service to another version, keeping its ID, port,
    /// settings and data, e.g. `flint switch mineru 4.0.12` or
    /// `flint switch llama-cpp 1.1.1+cpu`. Waits for the new version's
    /// health check; if it fails, Flint switches back by itself and this
    /// exits with code 1 and the reason. A version that upgrades a copy of
    /// the data one way ("copies data" in `flint versions`) needs
    /// --allow-data-copy.
    Switch {
        id: String,
        /// `<version>` or `<version>+<variant>`; see `flint versions <id>`.
        version: String,
        /// Accept that the new version works on an upgraded copy of the data:
        /// the current version keeps the original, and changes made after
        /// switching don't carry back to it.
        #[arg(long)]
        allow_data_copy: bool,
        #[command(flatten)]
        wait: Wait,
    },
    /// Update built-in services to their newest release (a version switch
    /// that rolls back by itself on failure). With --check, only list
    /// available updates. Without an id, every service whose policy is not
    /// `off`. Updates that change the API need --allow-breaking; updates
    /// that upgrade a copy of the data one way need --allow-data-copy.
    Update {
        id: Option<String>,
        #[arg(long)]
        check: bool,
        #[arg(long)]
        allow_breaking: bool,
        #[arg(long)]
        allow_data_copy: bool,
        #[command(flatten)]
        wait: Wait,
    },
    /// What a built-in service does about new releases: `notify` (show
    /// "Update available"), `auto-patch` (also apply patch-only updates when
    /// Flint starts) or `off`.
    UpdatePolicy {
        id: String,
        #[arg(value_parser = ["notify", "auto-patch", "off"])]
        policy: String,
    },
    /// Clear the record left when Flint quit while a service was running.
    Acknowledge { id: String },
    /// Let a service use another one, e.g. `flint connect open-webui
    /// llama-cpp`. Takes effect at its next start; `--off` disconnects.
    Connect {
        id: String,
        #[arg(required_unless_present = "off")]
        other: Option<String>,
        /// What to use it for, when the other service offers several things.
        #[arg(long)]
        uses: Option<String>,
        #[arg(long, conflicts_with = "other")]
        off: bool,
    },
    /// Turn one of a service's settings on or off (see `flint catalog` for
    /// a package's settings), e.g. `flint option open-webui
    /// keep-admin-settings on`. Used from its next start.
    Option {
        id: String,
        name: String,
        #[arg(value_parser = ["on", "off"])]
        state: String,
    },
    /// Start a service whenever Flint (the app or `flint serve`) starts, or stop doing so.
    AutoStart {
        id: String,
        #[arg(value_parser = ["on", "off"])]
        state: String,
    },
    /// Restart a service when it stops unexpectedly (`on` by default for
    /// catalog tools, `off` for your own apps).
    AutoRestart {
        id: String,
        #[arg(value_parser = ["on", "off"])]
        state: String,
    },
    /// Put a service in Start all (`on`, the default) or leave it out.
    InStartAll {
        id: String,
        #[arg(value_parser = ["on", "off"])]
        state: String,
    },
    /// Choose the model a built-in service loads (e.g. llama.cpp): an
    /// absolute path to a model file, or a Hugging Face repository id such
    /// as `ggml-org/gemma-3-1b-it-GGUF`. `--clear` removes it.
    Model {
        id: String,
        #[arg(required_unless_present = "clear")]
        model: Option<String>,
        #[arg(long, conflicts_with = "model")]
        clear: bool,
    },
    /// Move a service to another port (it must be stopped). A port conflict
    /// names a free one as `suggestedPort`.
    Port { id: String, port: u16 },
    /// Print a paste-ready MCP client entry (`mcpServers`) for an MCP
    /// service, e.g. Playwright MCP.
    McpConfig { id: String },
    /// Print a service's recent log, or follow it with -f.
    Logs {
        id: String,
        #[arg(short, long)]
        follow: bool,
    },
    /// Register an app from a launcher.yaml. Nothing runs until you start it.
    Add { manifest: PathBuf },
    /// List the packages and their releases, and where each comes from
    /// (`source`: built into Flint, or the signed online catalog). Works
    /// without a running Flint, but then cannot say which releases are
    /// registered.
    Catalog {
        /// Check for a newer online catalog first.
        #[arg(long)]
        refresh: bool,
    },
    /// Show where the catalog comes from, or turn the daily online catalog
    /// check on or off. Off keeps the online catalog already in use.
    CatalogOnline {
        #[arg(value_parser = ["on", "off"])]
        state: Option<String>,
    },
    /// Describe this machine: OS, CPU architecture, GPUs, the GPU interfaces
    /// available and the runtime variants Flint can install. No Flint needed.
    Doctor {
        /// Write a diagnostics report to attach to a GitHub issue: versions,
        /// this check, service states and recent logs, secrets masked.
        /// Default file: flint-diagnostics-<time>.txt in this folder.
        #[arg(long, value_name = "FILE")]
        #[allow(clippy::option_option)]
        bundle: Option<Option<PathBuf>>,
    },
    /// Inspect the runtime store: installed environments per package,
    /// version and hardware variant.
    Runtime {
        #[command(subcommand)]
        command: RuntimeCommand,
    },
    /// Register a built-in release, e.g. `flint add-release mineru 4.1.2`.
    /// See `flint catalog` for packages and versions.
    AddRelease { package: String, version: String },
    /// Unregister a service. Files are kept unless you ask to delete them.
    Remove {
        id: String,
        /// Also delete its Python environment (built-in apps only).
        #[arg(long)]
        delete_environment: bool,
        /// Also delete its downloaded models (built-in apps only).
        #[arg(long)]
        delete_models: bool,
        /// Also delete its instance data and logs.
        #[arg(long)]
        delete_data: bool,
    },
    /// Print every change as one JSON line until interrupted.
    Events,
    /// Send a raw request, e.g. `flint call get '{"id":"..."}'`.
    Call {
        method: String,
        /// Parameters as a JSON object.
        params: Option<String>,
    },
    /// Host the engine without the desktop app, until Ctrl-C or SIGTERM.
    /// Starts the services marked with `flint auto-start <id> on`.
    Serve {
        /// Do not start the services marked to start automatically.
        #[arg(long)]
        no_auto_start: bool,
        /// Also offer the data recipes in this folder, or this one
        /// `<id>.recipe.yaml` (for testing them; see `flint recipe test`).
        /// Turns off online catalog checks.
        #[arg(long, value_name = "PATH")]
        recipe_dir: Option<PathBuf>,
    },
    /// Print a short guide for coding agents: find, install, start and use a
    /// tool, and what each error code means. Built from this command set.
    AgentGuide,
    /// Write, lock and test data recipes for the catalog (contributors).
    Recipe {
        #[command(subcommand)]
        command: recipe::RecipeCommand,
    },
}

#[derive(Subcommand)]
enum RuntimeCommand {
    /// List installed runtimes: size, the services using them, when last
    /// used, and whether this Flint ships a newer lock for them.
    Ls,
    /// Install a runtime ahead of time, e.g. `flint runtime get mineru 4.0.12`
    /// (add `+<variant>` to choose one). Waits until it is installed.
    Get { package: String, version: String },
    /// Reinstall runtimes installed from an older lock: one (e.g.
    /// `mineru/4.1.2+metal`), or all outdated ones.
    Update { runtime: Option<String> },
    /// Delete a runtime's environment and install it again from its lock.
    Repair { runtime: String },
    /// Delete a runtime no service runs on, with the models only that
    /// version uses, or every such runtime with --unused. A version kept
    /// only for "switch back" can be removed (switching back downloads it
    /// again). Service data and download caches are kept.
    Rm {
        #[arg(required_unless_present = "unused")]
        runtime: Option<String>,
        #[arg(long, conflicts_with = "runtime")]
        unused: bool,
        /// Also delete service data parked in this version's data format
        /// (and, with --services, those services' data).
        #[arg(long, conflicts_with = "unused")]
        data: bool,
        /// Also remove the stopped services that run this version.
        #[arg(long, conflicts_with = "unused")]
        services: bool,
    },
}

#[derive(clap::Args)]
struct Wait {
    /// Return as soon as the request is accepted.
    #[arg(long)]
    no_wait: bool,
    /// Give up waiting after this many seconds (exit code 4).
    #[arg(long, value_name = "SECONDS")]
    timeout: Option<u64>,
}

/// Why a command failed, and how to report it.
enum Failure {
    Remote(RemoteError),
    NotRunning(String),
    TimedOut(Value),
    Other(String),
}
impl From<io::Error> for Failure {
    fn from(e: io::Error) -> Self {
        Failure::Other(e.to_string())
    }
}
/// An engine error in this process, reported like one from the host.
fn local(e: flint_core::message::Message) -> Failure {
    match serde_json::from_value::<RemoteError>(json!(e)) {
        Ok(e) => Failure::Remote(e),
        Err(_) => Failure::Other(e.render("en")),
    }
}
impl From<RemoteError> for Failure {
    fn from(e: RemoteError) -> Self {
        Failure::Remote(e)
    }
}
type Outcome = Result<Value, Failure>;

fn main() -> ExitCode {
    let cli = Cli::parse();
    let json = cli.json;
    let data_dir = cli.data_dir.clone();
    let Some(root) = cli.data_dir.or_else(flint_platform::dirs::data_dir) else {
        return report(
            json,
            Err(Failure::Other("cannot find a home folder".into())),
            None,
        );
    };
    let command = cli.command.unwrap_or(Command::Status);
    let printer: Option<fn(&Value)> = match &command {
        Command::Status => Some(print_status),
        Command::Catalog { .. } => Some(print_catalog),
        Command::Recipe { .. } => Some(print_recipe),
        Command::CatalogOnline { .. } => Some(print_catalog_status),
        Command::Doctor { bundle: Some(_) } => Some(print_bundle),
        Command::Doctor { .. } => Some(print_doctor),
        Command::Runtime { .. } => Some(print_runtimes),
        Command::Versions { .. } => Some(print_versions),
        Command::Switch { .. } | Command::UpdatePolicy { .. } => Some(print_service),
        Command::Update { .. } => Some(print_updates),
        Command::Start { all: true, .. } | Command::Stop { all: true, .. } => Some(print_group),
        Command::Get { .. } | Command::Start { .. } | Command::Stop { .. } => Some(print_service),
        Command::Install { .. }
        | Command::Acknowledge { .. }
        | Command::AutoStart { .. }
        | Command::InStartAll { .. }
        | Command::AutoRestart { .. }
        | Command::Connect { .. }
        | Command::Option { .. } => Some(print_service),
        _ => None,
    };
    let result = match command {
        Command::Serve {
            no_auto_start,
            recipe_dir,
        } => serve(root, json, !no_auto_start, recipe_dir),
        Command::Recipe { command } => recipe::run(command, data_dir, json),
        Command::AgentGuide => Ok(Value::String(agent_guide::guide())),
        Command::Catalog { refresh } => catalog(&root, refresh),
        Command::CatalogOnline { state } => catalog_online(&root, state),
        Command::Doctor { bundle: None } => {
            let mut report = flint_core::engine::doctor();
            report["flint"] = json!({
                "version": env!("CARGO_PKG_VERSION"),
                "install": flint_platform::install::current(),
            });
            Ok(report)
        }
        Command::Doctor { bundle: Some(path) } => bundle(&root, path),
        command => run(&root, command, json),
    };
    report(json, result, printer)
}

fn report(json: bool, result: Outcome, printer: Option<fn(&Value)>) -> ExitCode {
    match result {
        Ok(Value::Null) => ExitCode::SUCCESS,
        Ok(value) => {
            if json {
                println!("{value}");
            } else if let Some(print) = printer {
                print(&value);
            } else if let Some(text) = value.as_str() {
                print!("{text}");
            } else {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&value).unwrap_or_default()
                );
            }
            ExitCode::SUCCESS
        }
        Err(failure) => {
            let (code, error, exit, params) = match failure {
                Failure::Remote(e) => (e.code.clone(), e.message.clone(), FAILED, e.params),
                Failure::NotRunning(m) => ("not_running".into(), m, NOT_RUNNING, Value::Null),
                Failure::TimedOut(service) => {
                    if json {
                        println!(
                            "{}",
                            json!({"error": {"code": "timed_out", "message": "Gave up waiting", "service": service}})
                        );
                        return ExitCode::from(TIMED_OUT);
                    }
                    eprintln!(
                        "flint: gave up waiting; the service is {}",
                        service["status"]
                    );
                    return ExitCode::from(TIMED_OUT);
                }
                Failure::Other(m) => ("failed".into(), m, FAILED, Value::Null),
            };
            if json {
                let mut body = json!({"code": code, "message": error});
                if params.as_object().is_some_and(|p| !p.is_empty()) {
                    body["params"] = params.clone();
                }
                println!("{}", json!({ "error": body }));
            } else {
                eprintln!("flint: {error}");
                if let Some(port) = params["suggestedPort"].as_str() {
                    eprintln!("flint: port {port} is free; switch with `flint port <id> {port}`");
                }
            }
            ExitCode::from(exit)
        }
    }
}

/// Write the diagnostics report, from the running Flint or, when none runs,
/// from the data folder directly (holding it while reading).
fn bundle(root: &std::path::Path, path: Option<PathBuf>) -> Outcome {
    let text = match Client::connect(root) {
        Ok(mut client) => call(&mut client, "diagnostics", json!({ "host": "cli" }))?["text"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        Err(_) => {
            let fail = |e: flint_core::message::Message| Failure::Other(e.render("en"));
            let _lock = host::lock(root).map_err(fail)?;
            let engine = Engine::new(root.to_path_buf(), uv()).map_err(fail)?;
            let text = engine.diagnostics("cli");
            engine.shutdown();
            text
        }
    };
    let path = if let Some(path) = path {
        path
    } else {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        PathBuf::from(format!("flint-diagnostics-{secs}.txt"))
    };
    std::fs::write(&path, text)?;
    let path = std::fs::canonicalize(&path).unwrap_or(path);
    Ok(json!({ "bundle": path }))
}
fn print_bundle(v: &Value) {
    println!(
        "Wrote {}. Secrets are masked; read it before attaching it to an issue at https://github.com/puzihao2018/Flint/issues/new/choose",
        text(&v["bundle"])
    );
}
fn connect(root: &std::path::Path) -> Result<Client, Failure> {
    Client::connect(root).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused => Failure::NotRunning(format!(
            "Flint is not running for {}. Open the Flint app, or run `flint serve`.",
            root.display()
        )),
        _ => Failure::Other(format!("{}: {e}", host::address(root))),
    })
}
fn call(client: &mut Client, method: &str, params: Value) -> Outcome {
    let params = (!params.is_null()).then_some(params);
    Ok(client.call(method, params)??)
}

fn run(root: &std::path::Path, command: Command, json: bool) -> Outcome {
    let mut client = connect(root)?;
    match command {
        Command::Status => call(&mut client, "snapshot", Value::Null),
        Command::Get { id } => call(&mut client, "get", json!({ "id": id })),
        Command::Start {
            id: Some(id), wait, ..
        } => act(root, &mut client, "start", &id, &wait),
        Command::Stop {
            id: Some(id), wait, ..
        } => act(root, &mut client, "stop", &id, &wait),
        Command::Start { wait, .. } => act_all(root, &mut client, "start", &wait),
        Command::Stop { wait, .. } => act_all(root, &mut client, "stop", &wait),
        Command::Install { id, wait } => act(root, &mut client, "install", &id, &wait),
        Command::Versions { id } => call(&mut client, "versions", json!({ "id": id })),
        Command::UpdatePolicy { id, policy } => call(
            &mut client,
            "set_update_policy",
            json!({ "id": id, "policy": policy }),
        ),
        Command::Update {
            id,
            check,
            allow_breaking,
            allow_data_copy,
            wait,
        } => {
            let mut list: Vec<Value> = call(&mut client, "updates", Value::Null)?
                .as_array()
                .cloned()
                .unwrap_or_default();
            if let Some(id) = &id {
                list.retain(|s| s["config"]["id"] == id.as_str());
            }
            if check {
                return Ok(json!(list
                    .iter()
                    .map(|s| json!({
                        "id": s["config"]["id"],
                        "version": s["config"]["version"],
                        "update": s["update"],
                    }))
                    .collect::<Vec<_>>()));
            }
            // A service named explicitly updates even if its policy is off.
            let ids: Vec<String> = match id {
                Some(id) => vec![id],
                None => list
                    .iter()
                    .filter_map(|s| s["config"]["id"].as_str().map(str::to_owned))
                    .collect(),
            };
            let single = ids.len() == 1;
            let mut results = Vec::new();
            for sid in ids {
                let params = json!({
                    "id": sid,
                    "allowBreaking": allow_breaking,
                    "allowDataCopy": allow_data_copy,
                });
                match follow_switch(root, &mut client, &sid, "update", params, &wait) {
                    Ok(view) => results.push(json!({
                        "id": sid,
                        "result": "updated",
                        "version": view["config"]["version"],
                        "service": view,
                    })),
                    Err(Failure::Remote(e)) if single => return Err(Failure::Remote(e)),
                    Err(Failure::Remote(e))
                        if e.code == "update_breaking" || e.code == "switch_copies_data" =>
                    {
                        results.push(json!({
                            "id": sid,
                            "result": "skipped",
                            "version": e.params["version"],
                            "error": { "code": e.code, "message": e.message },
                        }))
                    }
                    Err(Failure::Remote(e)) => results.push(json!({
                        "id": sid,
                        "result": "rolled_back",
                        "version": e.params["version"],
                        "error": { "code": e.code, "message": e.message },
                    })),
                    Err(other) => return Err(other),
                }
            }
            Ok(json!(results))
        }
        Command::Switch {
            id,
            version,
            allow_data_copy,
            wait,
        } => follow_switch(
            root,
            &mut client,
            &id,
            "switch",
            json!({ "id": id, "version": version, "allowDataCopy": allow_data_copy }),
            &wait,
        ),
        Command::Acknowledge { id } => {
            call(&mut client, "acknowledge", json!({ "id": id }))?;
            call(&mut client, "get", json!({ "id": id }))
        }
        Command::Connect {
            id, other, uses, ..
        } => call(
            &mut client,
            "connect",
            json!({ "id": id, "uses": uses, "to": other }),
        ),
        Command::Option { id, name, state } => call(
            &mut client,
            "set_option",
            json!({ "id": id, "name": name, "enabled": state == "on" }),
        ),
        Command::AutoStart { id, state } => call(
            &mut client,
            "set_auto_start",
            json!({ "id": id, "enabled": state == "on" }),
        ),
        Command::AutoRestart { id, state } => call(
            &mut client,
            "set_restart",
            json!({ "id": id, "enabled": state == "on" }),
        ),
        Command::InStartAll { id, state } => call(
            &mut client,
            "set_start_all",
            json!({ "id": id, "included": state == "on" }),
        ),
        Command::Model { id, model, .. } => {
            let mut view = call(&mut client, "get", json!({ "id": id }))?;
            let model = match model {
                // A relative path means a file here, not a repository id.
                Some(m) if std::path::Path::new(&m).exists() => {
                    std::path::absolute(&m)?.display().to_string().into()
                }
                Some(m) => Value::String(m),
                None => Value::Null,
            };
            view["config"]["model"] = model;
            call(&mut client, "save", json!({ "config": view["config"] }))?;
            call(&mut client, "get", json!({ "id": id }))
        }
        Command::Port { id, port } => {
            let mut view = call(&mut client, "get", json!({ "id": id }))?;
            view["config"]["port"] = json!(port);
            call(&mut client, "save", json!({ "config": view["config"] }))?;
            call(&mut client, "get", json!({ "id": id }))
        }
        Command::McpConfig { id } => {
            let view = call(&mut client, "get", json!({ "id": id }))?;
            let config = &view["config"];
            if config["protocol"] != "mcp-http" {
                return Err(Failure::Other(format!("{id} is not an MCP service")));
            }
            let base = if config["recipe"] != "custom" {
                &config["recipe"]
            } else {
                &config["name"]
            };
            let key: String = base
                .as_str()
                .unwrap_or("flint")
                .to_lowercase()
                .split(|c: char| !c.is_ascii_alphanumeric())
                .filter(|p| !p.is_empty())
                .collect::<Vec<_>>()
                .join("-");
            Ok(json!({ "mcpServers": { key: { "type": "http", "url": view["endpoint"] } } }))
        }
        Command::Logs { id, follow: false } => call(&mut client, "logs", json!({ "id": id })),
        Command::Logs { id, follow: true } => {
            let path = call(&mut client, "log_path", json!({ "id": id }))?;
            follow(PathBuf::from(path.as_str().unwrap_or_default()))
        }
        Command::Add { manifest } => {
            let path = std::path::absolute(&manifest)?;
            let config = call(&mut client, "read_manifest", json!({ "path": path }))?;
            call(&mut client, "save", json!({ "config": config }))
        }
        Command::Runtime { command } => match command {
            RuntimeCommand::Ls => call(&mut client, "runtimes", Value::Null),
            RuntimeCommand::Get { package, version } => call(
                &mut client,
                "runtime_get",
                json!({ "runtime": format!("{package}/{version}") }),
            )
            .map(|r| json!([r])),
            RuntimeCommand::Update { runtime } => {
                call(&mut client, "runtime_update", json!({ "runtime": runtime }))
            }
            RuntimeCommand::Repair { runtime } => {
                call(&mut client, "runtime_repair", json!({ "runtime": runtime }))
                    .map(|r| json!([r]))
            }
            RuntimeCommand::Rm {
                runtime,
                unused,
                data,
                services,
            } => call(
                &mut client,
                "runtime_remove",
                json!({ "runtime": runtime, "unused": unused, "data": data, "services": services }),
            ),
        },
        Command::AddRelease { package, version } => {
            let added = call(
                &mut client,
                "add_release",
                json!({ "recipe": package, "version": version }),
            )?;
            // Say which port it got: the default one, or the next free one.
            let view = call(&mut client, "get", json!({ "id": added["id"] }))?;
            Ok(json!({
                "id": added["id"],
                "port": view["config"]["port"],
                "endpoint": view["endpoint"],
            }))
        }
        Command::Remove {
            id,
            delete_environment,
            delete_models,
            delete_data,
        } => {
            let options = json!({"environment": delete_environment, "models": delete_models, "data": delete_data});
            call(
                &mut client,
                "remove",
                json!({ "id": id, "options": options }),
            )?;
            Ok(json!({ "removed": id }))
        }
        Command::Events => {
            let snapshot = client.subscribe()?;
            if json {
                println!("{}", json!({"event": "snapshot", "snapshot": snapshot}));
            }
            loop {
                let event = client.next_event()?;
                if json {
                    println!("{event}");
                } else {
                    print_event(&event);
                }
                io::stdout().flush()?;
            }
        }
        Command::Call { method, params } => {
            let params = match params {
                Some(p) => serde_json::from_str(&p)
                    .map_err(|e| Failure::Other(format!("params are not JSON: {e}")))?,
                None => Value::Null,
            };
            call(&mut client, &method, params)
        }
        Command::Serve { .. }
        | Command::AgentGuide
        | Command::Recipe { .. }
        | Command::Catalog { .. }
        | Command::CatalogOnline { .. }
        | Command::Doctor { .. } => unreachable!(),
    }
}

/// The catalog from the running Flint, which knows the registered services,
/// or the one built into this binary when Flint is not running.
fn catalog(root: &std::path::Path, refresh: bool) -> Outcome {
    match connect(root) {
        Ok(mut client) => {
            if refresh {
                call(&mut client, "refresh_catalog", Value::Null)?;
            }
            call(&mut client, "catalog", Value::Null)
        }
        Err(Failure::NotRunning(_)) => {
            if refresh {
                flint_core::engine::refresh_catalog(root).map_err(local)?;
            } else {
                flint_core::engine::use_cached_catalog(root);
            }
            Ok(json!(flint_core::engine::catalog()))
        }
        Err(e) => Err(e),
    }
}

/// The online catalog status, after turning daily checks on or off.
fn catalog_online(root: &std::path::Path, state: Option<String>) -> Outcome {
    let on = state.map(|s| s == "on");
    match connect(root) {
        Ok(mut client) => match on {
            Some(enabled) => call(
                &mut client,
                "set_online_catalog",
                json!({ "enabled": enabled }),
            ),
            None => call(&mut client, "catalog_status", Value::Null),
        },
        Err(Failure::NotRunning(_)) => {
            flint_core::engine::use_cached_catalog(root);
            let status = match on {
                Some(enabled) => {
                    flint_core::engine::set_online_catalog(root, enabled).map_err(local)?
                }
                None => flint_core::engine::catalog_status(root),
            };
            Ok(json!(status))
        }
        Err(e) => Err(e),
    }
}

/// Send `method` for `id`, then follow the service until it settles.
fn act(
    root: &std::path::Path,
    client: &mut Client,
    method: &str,
    id: &str,
    wait: &Wait,
) -> Outcome {
    // Subscribe first, on a second connection, so no change is missed.
    let events = watch(root, wait)?;
    call(client, method, json!({ "id": id }))?;
    let service = call(client, "get", json!({ "id": id }))?;
    match events {
        Some(rx) => settle(&rx, service, method, id, deadline(wait)),
        None => Ok(service),
    }
}
/// `start --all` / `stop --all`: one request, then wait for each service
/// it started or is stopping. Prints every result; fails if any did.
fn act_all(root: &std::path::Path, client: &mut Client, method: &str, wait: &Wait) -> Outcome {
    let events = watch(root, wait)?;
    let mut results = call(client, &format!("{method}_all"), Value::Null)?;
    let Some(rx) = events else {
        return Ok(results);
    };
    let deadline = deadline(wait);
    for r in results.as_array_mut().into_iter().flatten() {
        if r["outcome"] != "started" && r["outcome"] != "stopping" {
            continue;
        }
        let id = r["id"].as_str().unwrap_or_default().to_owned();
        let service = call(client, "get", json!({ "id": id }))?;
        match settle(&rx, service, method, &id, deadline) {
            Ok(_) => {
                r["outcome"] = if method == "start" {
                    "running"
                } else {
                    "stopped"
                }
                .into()
            }
            Err(Failure::Remote(e)) => {
                r["outcome"] = "failed".into();
                r["reason"] = json!({ "code": e.code, "params": e.params, "message": e.message });
            }
            Err(e) => return Err(e),
        }
    }
    let failures: Vec<String> = results
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["outcome"] == "failed")
        .map(|r| format!("{} ({})", text(&r["id"]), text(&r["reason"]["message"])))
        .collect();
    if !failures.is_empty() {
        return Err(Failure::Other(format!(
            "did not {method}: {}",
            failures.join(", ")
        )));
    }
    Ok(results)
}
fn deadline(wait: &Wait) -> Option<Instant> {
    wait.timeout
        .map(|s| Instant::now() + Duration::from_secs(s))
}
/// Subscribe to service changes on a second connection (unless `--no-wait`).
fn watch(root: &std::path::Path, wait: &Wait) -> Result<Option<mpsc::Receiver<Value>>, Failure> {
    if wait.no_wait {
        return Ok(None);
    }
    let mut events = connect(root)?;
    events.subscribe()?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        while let Ok(event) = events.next_event() {
            if tx.send(event).is_err() {
                break;
            }
        }
    });
    Ok(Some(rx))
}
/// Follow one service's changes until it settles after `method`.
fn settle(
    rx: &mpsc::Receiver<Value>,
    mut service: Value,
    method: &str,
    id: &str,
    deadline: Option<Instant>,
) -> Outcome {
    let wanted = |service: &Value| match method {
        "start" => service["status"] == "running",
        "stop" => service["status"] == "stopped",
        _ => service["status"] != "error",
    };
    // Until the service has been busy, a settled state other than the one
    // wanted is from before the request took effect.
    let mut moved = busy(&service);
    while busy(&service) || (!moved && !wanted(&service)) {
        let event = match deadline {
            Some(d) => match rx.recv_timeout(d.saturating_duration_since(Instant::now())) {
                Ok(e) => e,
                Err(mpsc::RecvTimeoutError::Timeout) => return Err(Failure::TimedOut(service)),
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            },
            None => match rx.recv() {
                Ok(e) => e,
                Err(_) => break,
            },
        };
        if event["event"] == "service_removed" && event["id"] == id {
            return Err(Failure::Other(format!("{id} was removed")));
        }
        if event["event"] == "service_changed" && event["service"]["config"]["id"] == id {
            service = event["service"].clone();
            moved |= busy(&service);
        }
    }
    if wanted(&service) {
        Ok(service)
    } else {
        let message = service["error"]["message"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{id} is {}", service["status"]));
        Err(Failure::Remote(RemoteError {
            code: service["error"]["code"].as_str().unwrap_or("failed").into(),
            params: service["error"]["params"].clone(),
            message,
        }))
    }
}
/// Request a version switch (`switch` or `update`), then follow it until it
/// has settled: switched (and back to the state it had), rolled back, or
/// failed.
fn follow_switch(
    root: &std::path::Path,
    client: &mut Client,
    id: &str,
    method: &str,
    params: Value,
    wait: &Wait,
) -> Outcome {
    let mut events = if wait.no_wait {
        None
    } else {
        Some(connect(root)?)
    };
    if let Some(events) = &mut events {
        events.subscribe()?;
    }
    let mut service = call(client, method, params)?;
    let Some(mut events) = events else {
        return Ok(service);
    };
    let deadline = wait
        .timeout
        .map(|s| Instant::now() + Duration::from_secs(s));
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        while let Ok(event) = events.next_event() {
            if tx.send(event).is_err() {
                break;
            }
        }
    });
    let settled =
        |s: &Value| s["switch"]["state"] != "switching" && (!busy(s) || s["status"] == "running");
    while !settled(&service) {
        let event = match deadline {
            Some(d) => match rx.recv_timeout(d.saturating_duration_since(Instant::now())) {
                Ok(e) => e,
                Err(mpsc::RecvTimeoutError::Timeout) => return Err(Failure::TimedOut(service)),
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            },
            None => match rx.recv() {
                Ok(e) => e,
                Err(_) => break,
            },
        };
        if event["event"] == "service_removed" && event["id"] == id {
            return Err(Failure::Other(format!("{id} was removed")));
        }
        if event["event"] == "service_changed" && event["service"]["config"]["id"] == id {
            service = event["service"].clone();
        }
    }
    if service["switch"]["state"] == "switched" {
        return Ok(service);
    }
    let error = &service["switch"]["error"];
    Err(Failure::Remote(RemoteError {
        code: error["code"].as_str().unwrap_or("switch_failed").into(),
        params: error["params"].clone(),
        message: error["message"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{id} did not switch")),
    }))
}
fn busy(service: &Value) -> bool {
    matches!(
        service["status"].as_str(),
        Some("installing" | "starting" | "stopping" | "removing")
    )
}

fn follow(path: PathBuf) -> Outcome {
    let mut offset = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    // Show the last screenful first, like `tail -f`.
    if let Ok(mut f) = std::fs::File::open(&path) {
        let start = offset.saturating_sub(4096);
        f.seek(SeekFrom::Start(start))?;
        let mut tail = String::new();
        let _ = f.read_to_string(&mut tail);
        let skip = if start > 0 {
            tail.find('\n').map_or(0, |i| i + 1)
        } else {
            0
        };
        print!("{}", &tail[skip..]);
    }
    loop {
        std::thread::sleep(Duration::from_millis(500));
        let Ok(len) = std::fs::metadata(&path).map(|m| m.len()) else {
            continue;
        };
        if len < offset {
            offset = 0; // rotated on restart
        }
        if len > offset {
            let mut f = std::fs::File::open(&path)?;
            f.seek(SeekFrom::Start(offset))?;
            let mut reader = io::BufReader::new(f.take(len - offset));
            let mut out = io::stdout().lock();
            loop {
                let mut line = Vec::new();
                if reader.read_until(b'\n', &mut line)? == 0 {
                    break;
                }
                out.write_all(&line)?;
            }
            out.flush()?;
            offset = len;
        }
    }
}

fn serve(root: PathBuf, json: bool, auto_start: bool, recipe_dir: Option<PathBuf>) -> Outcome {
    let fail = |e: flint_core::message::Message| Failure::Other(e.render("en"));
    let (tx, rx) = mpsc::channel();
    ctrlc::set_handler(move || {
        let _ = tx.send(());
    })
    .map_err(|e| Failure::Other(e.to_string()))?;
    let lock = match host::lock(&root) {
        Ok(lock) => lock,
        // The app (or another serve) owns the folder: every `flint` command
        // already reaches its services through it. Stand by and take over
        // when it quits, rather than compete or fail.
        Err(busy) => {
            let owner = host::Client::connect(&root)
                .ok()
                .and_then(|mut c| c.call("hello", None).ok())
                .and_then(|r| r.ok())
                .ok_or_else(|| fail(busy))?;
            if json {
                println!("{}", json!({"waiting": root, "owner": owner}));
            } else {
                eprintln!(
                    "{} (process {}) already manages {}; `flint` commands use it. \
                     Waiting to take over when it exits. Press Ctrl-C to cancel.",
                    if owner["host"] == "desktop" {
                        "The Flint app"
                    } else {
                        "Another flint serve"
                    },
                    owner["pid"],
                    root.display()
                );
            }
            io::stdout().flush()?;
            loop {
                if rx.recv_timeout(Duration::from_secs(1)).is_ok() {
                    return Ok(Value::Null);
                }
                if let Ok(lock) = host::lock(&root) {
                    break lock;
                }
            }
        }
    };
    if let Some(dir) = &recipe_dir {
        let ids = flint_core::engine::use_local_recipes(dir).map_err(fail)?;
        eprintln!("Offering local recipes: {}", ids.join(", "));
    }
    let engine = Engine::new(root.clone(), uv()).map_err(fail)?;
    host::serve(engine.clone(), &root, &lock, "serve").map_err(fail)?;
    let ready =
        json!({"serving": root, "address": host::address(&root), "pid": std::process::id()});
    if json {
        println!("{ready}");
    } else {
        eprintln!(
            "Flint is serving {} on {}. Press Ctrl-C to stop all services and exit.",
            root.display(),
            host::address(&root)
        );
    }
    io::stdout().flush()?;
    if recipe_dir.is_none() {
        engine.start_catalog_updates();
    }
    for (id, result) in engine.apply_auto_updates() {
        match result {
            Ok(v) if !json => eprintln!("Updated {id} to {} automatically.", v.config.version),
            Err(e) if !json => eprintln!("Could not update {id}: {}", e.render("en")),
            _ => {}
        }
    }
    if auto_start {
        for (id, result) in engine.start_auto_services() {
            match result {
                Ok(()) if !json => eprintln!("Starting {id} automatically."),
                Err(e) if !json => {
                    eprintln!("Could not start {id} automatically: {}", e.render("en"))
                }
                _ => {}
            }
        }
    }
    let _ = rx.recv();
    eprintln!("Stopping services…");
    engine.shutdown();
    Ok(Value::Null)
}

/// The uv used for built-in apps: FLINT_UV, else the copy the app ships
/// (next to this binary on Windows, in Resources in a macOS bundle, under
/// lib/Flint in a Linux package), else `uv` on PATH.
fn uv() -> PathBuf {
    if let Some(uv) = std::env::var_os("FLINT_UV") {
        return PathBuf::from(uv);
    }
    let name = if cfg!(windows) { "uv.exe" } else { "uv" };
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(PathBuf::from))
    {
        for candidate in [
            dir.join(name),
            dir.join("resources").join(name),
            dir.join("../Resources/resources").join(name),
            dir.join("../lib/Flint/resources").join(name),
        ] {
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    PathBuf::from(name)
}

fn print_status(snapshot: &Value) {
    let services = snapshot["services"].as_array().cloned().unwrap_or_default();
    if services.is_empty() {
        println!("No services. Add one with `flint add launcher.yaml`.");
        return;
    }
    let rows: Vec<[String; 5]> = services
        .iter()
        .map(|s| {
            [
                text(&s["config"]["id"]),
                text(&s["config"]["name"]),
                text(&s["status"]),
                text(&s["config"]["port"]),
                if s["status"] == "running" {
                    text(&s["endpoint"])
                } else {
                    String::new()
                },
            ]
        })
        .collect();
    let header = ["ID", "NAME", "STATUS", "PORT", "ENDPOINT"].map(String::from);
    let widths: Vec<usize> = (0..5)
        .map(|i| {
            rows.iter()
                .chain([&header])
                .map(|r| r[i].chars().count())
                .max()
                .unwrap_or(0)
        })
        .collect();
    for row in [&header].into_iter().chain(&rows) {
        let line: Vec<String> = row
            .iter()
            .zip(&widths)
            .map(|(cell, w)| format!("{cell:<w$}"))
            .collect();
        println!("{}", line.join("  ").trim_end());
    }
}
fn print_recipe(r: &Value) {
    for f in r["files"].as_array().into_iter().flatten() {
        println!("Wrote {}", text(f));
    }
    let next: Vec<String> = r["next"]
        .as_array()
        .into_iter()
        .flatten()
        .map(text)
        .collect();
    if !next.is_empty() {
        println!("Next:");
        for (i, step) in next.iter().enumerate() {
            println!("  {}. {step}", i + 1);
        }
    }
}

fn print_catalog_status(s: &Value) {
    let source = match s["serial"].as_u64() {
        Some(serial) => format!(
            "online catalog {serial} ({})",
            s["packages"]
                .as_array()
                .into_iter()
                .flatten()
                .map(text)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        None => "the catalog built into Flint".into(),
    };
    println!("Using {source}");
    println!(
        "Daily online check: {}  ({})",
        if s["online"] == true { "on" } else { "off" },
        text(&s["url"])
    );
    if let Some(t) = s["checkedAt"].as_u64() {
        let ago = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs().saturating_sub(t))
            .unwrap_or(0);
        println!("Last checked {} min ago", ago / 60);
    }
    if let Some(e) = s["error"]["message"].as_str() {
        println!("Last check failed: {e}");
    }
    for k in s["skipped"].as_array().into_iter().flatten() {
        println!("Not used: {} ({})", text(&k["id"]), text(&k["reason"]));
    }
}

fn print_catalog(packages: &Value) {
    for (i, p) in packages.as_array().into_iter().flatten().enumerate() {
        if i > 0 {
            println!();
        }
        let categories: Vec<String> = p["categories"]
            .as_array()
            .into_iter()
            .flatten()
            .map(text)
            .collect();
        println!(
            "{} ({})  {}  [{}]",
            text(&p["name"]),
            text(&p["id"]),
            text(&p["protocol"]),
            categories.join(", ")
        );
        println!("  {}", text(&p["description"]));
        let tier = if p["tier"] == "verified" {
            "verified (tested in CI or validated by hand on every platform it lists)"
        } else {
            "community"
        };
        let source = match p["indexSerial"].as_u64() {
            Some(serial) => format!("online catalog {serial}"),
            None => "the catalog built into Flint".into(),
        };
        println!("  {tier}; from {source}");
        if let Some(note) = p["tierNote"]["message"].as_str() {
            println!("  {note}");
        }
        // How the newest release was checked on this platform.
        if let Some(newest) = p["releases"].as_array().and_then(|r| r.last()) {
            let version = text(&newest["version"]);
            let check = &p["checked"]["releases"][&version];
            if let Some(how) = check["message"]["message"].as_str() {
                println!("  {version} on {}: {how}", text(&p["checked"]["platform"]));
            }
        }
        let a = &p["availability"];
        if a["available"] == true {
            let unverified = match a["note"]["message"].as_str() {
                Some(note) if a["verified"] == false => format!(" ({note})"),
                _ if a["verified"] == false => " (not yet tested on real hardware)".into(),
                _ => String::new(),
            };
            println!(
                "  runs here with the {} runtime{unverified}",
                text(&a["variant"])
            );
            if let Some(why) = a["fallback"]["message"].as_str() {
                println!("  {why}");
            }
        } else if let Some(reason) = a["reason"]["message"].as_str() {
            println!("  not available here: {reason}");
        }
        if let Some(license) = p["license"].as_str() {
            println!("  license: {license}");
        }
        if let Some(note) = p["licenseNote"].as_str() {
            println!("           {note}");
        }
        for o in p["options"].as_array().into_iter().flatten() {
            println!(
                "  setting: {} ({}, default {})",
                text(&o["name"]),
                text(&o["label"]),
                if o["default"] == true { "on" } else { "off" }
            );
        }
        if let Some(uses) = p["uses"].as_array() {
            let uses: Vec<&str> = uses.iter().filter_map(Value::as_str).collect();
            println!("  can use: {} (`flint connect`)", uses.join(", "));
        }
        for r in p["releases"].as_array().into_iter().flatten() {
            let services: Vec<String> = r["services"]
                .as_array()
                .into_iter()
                .flatten()
                .map(text)
                .collect();
            let registered = if services.is_empty() {
                String::new()
            } else {
                format!("  registered as {}", services.join(", "))
            };
            // The build Flint would install here (the engine picks it).
            let measured = &r["size"];
            let disk = match measured["environment"].as_u64() {
                Some(env) => {
                    let tiers: Vec<String> = measured["models"]
                        .as_object()
                        .into_iter()
                        .flatten()
                        .filter_map(|(tier, m)| Some(format!("{} {tier}", size(env + m.as_u64()?))))
                        .collect();
                    if tiers.is_empty() {
                        let downloads = measured["downloads"].as_u64().unwrap_or(0);
                        format!("  about {}", size(env + downloads))
                    } else {
                        format!("  about {}", tiers.join(", "))
                    }
                }
                None => String::new(),
            };
            println!(
                "  {:<10} {}{disk}{registered}",
                text(&r["version"]),
                text(&r["api"])
            );
        }
    }
    println!();
    println!("Register a release with `flint add-release <package> <version>`.");
}

fn print_doctor(d: &Value) {
    let install = &d["flint"]["install"];
    let updates = match (install["kind"].as_str(), install["updatedBy"].as_str()) {
        (_, Some("apt")) => format!("updates through apt: {}", text(&install["updateCommand"])),
        (Some("other"), _) => "not installed from a release".into(),
        _ => "updates itself from GitHub releases".into(),
    };
    println!(
        "flint:       {} ({} install, {updates})",
        text(&d["flint"]["version"]),
        text(&install["kind"])
    );
    let mut system = format!("{} {}", text(&d["os"]), text(&d["arch"]));
    if let Some(glibc) = d["glibc"].as_str() {
        system += &format!(", glibc {glibc}");
    }
    println!("system:      {system}");
    if let Some(memory) = d["memoryBytes"].as_u64() {
        println!("memory:      {}", size(memory));
    }
    let gpus = d["gpus"].as_array().cloned().unwrap_or_default();
    if gpus.is_empty() {
        println!("gpu:         none found");
    }
    for g in &gpus {
        let vram = g["vramBytes"]
            .as_u64()
            .map(|b| format!(" ({})", size(b)))
            .unwrap_or_default();
        println!("gpu:         {}{vram}", text(&g["name"]));
    }
    if let Some(driver) = d["nvidiaDriver"].as_str() {
        println!("nvidia:      driver {driver}");
    }
    match d["cli"]["onPath"].as_str() {
        Some(path) => println!("command:     flint on PATH ({path})"),
        None => println!(
            "command:     flint is not on PATH (Flint app: Settings > Command line > Install)"
        ),
    }
    let available: Vec<&str> = ["metal", "cuda", "directml", "vulkan", "rocm"]
        .into_iter()
        .filter(|k| d["accelerators"][*k] == true)
        .collect();
    println!(
        "accelerate:  {}",
        if available.is_empty() {
            "none (CPU only)".into()
        } else {
            available.join(", ")
        }
    );
    let variants: Vec<String> = d["variants"]
        .as_array()
        .into_iter()
        .flatten()
        .map(text)
        .collect();
    println!("variants:    {}", variants.join(", "));
    for p in d["packages"].as_array().into_iter().flatten() {
        println!(
            "package:     {} installs {}",
            text(&p["id"]),
            text(&p["variant"])
        );
    }
}

fn print_runtimes(runtimes: &Value) {
    if let Some(removed) = runtimes["removed"].as_array() {
        if removed.is_empty() {
            println!("Nothing to remove.");
        } else {
            for r in removed {
                println!("removed {}", text(r));
            }
            for s in runtimes["services"].as_array().into_iter().flatten() {
                println!("removed service {}", text(s));
            }
            println!(
                "freed {}",
                size(runtimes["freedBytes"].as_u64().unwrap_or(0))
            );
        }
        return;
    }
    let list = runtimes.as_array().cloned().unwrap_or_default();
    if list.is_empty() {
        println!("No runtimes to show. Install a built-in service to create one.");
        return;
    }
    let rows: Vec<[String; 4]> = list
        .iter()
        .map(|r| {
            let services: Vec<String> = r["services"]
                .as_array()
                .into_iter()
                .flatten()
                .map(text)
                .collect();
            [
                if r["upToDate"] == false {
                    format!("{} (update available)", text(&r["id"]))
                } else {
                    text(&r["id"])
                },
                if r["installed"] == true {
                    let total = size(r["totalBytes"].as_u64().unwrap_or(0));
                    if r["models"].is_object() {
                        format!("{total} (with models)")
                    } else {
                        total
                    }
                } else {
                    "not installed".into()
                },
                match r["state"].as_str() {
                    Some("running") => format!("{} (running)", services.join(", ")),
                    Some("switchBack") => format!(
                        "switch back for {}",
                        r["previousFor"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(text)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    _ if services.is_empty() => "-".into(),
                    _ => services.join(", "),
                },
                text(&r["path"]),
            ]
        })
        .collect();
    let header = ["RUNTIME", "SIZE", "USED BY", "PATH"].map(String::from);
    let widths: Vec<usize> = (0..4)
        .map(|i| {
            rows.iter()
                .chain([&header])
                .map(|r| r[i].chars().count())
                .max()
                .unwrap_or(0)
        })
        .collect();
    for row in [&header].into_iter().chain(&rows) {
        let line: Vec<String> = row
            .iter()
            .zip(&widths)
            .map(|(cell, w)| format!("{cell:<w$}"))
            .collect();
        println!("{}", line.join("  ").trim_end());
    }
}
fn print_updates(list: &Value) {
    let items = list.as_array().cloned().unwrap_or_default();
    if items.is_empty() {
        println!("Everything is up to date.");
        return;
    }
    for item in items {
        let id = text(&item["id"]);
        if let Some(update) = item.get("update") {
            let change = text(&update["change"]);
            println!(
                "{id}: {} -> {} ({change}{})",
                text(&item["version"]),
                text(&update["version"]),
                if change == "breaking" {
                    ", API changes: update with --allow-breaking"
                } else {
                    ""
                }
            );
            for r in update["releases"].as_array().into_iter().flatten() {
                let notes = text(&r["notes"]);
                if !notes.is_empty() {
                    println!("  {}: {notes}", text(&r["version"]));
                }
            }
            continue;
        }
        match item["result"].as_str() {
            Some("updated") => println!("{id}: updated to {}", text(&item["version"])),
            Some("skipped") => println!(
                "{id}: {} changes the API; skipped (add --allow-breaking)",
                text(&item["version"])
            ),
            Some("rolled_back") => println!(
                "{id}: could not update to {}: {}",
                text(&item["version"]),
                text(&item["error"]["message"])
            ),
            _ => println!("{id}: {}", text(&item["result"])),
        }
    }
}
fn print_versions(versions: &Value) {
    for v in versions.as_array().into_iter().flatten() {
        let mut notes: Vec<String> = Vec::new();
        if let Some(bytes) = v["bytes"].as_u64() {
            notes.push(format!("about {}", size(bytes)));
        }
        if v["current"] == true {
            notes.push("current".into());
        }
        if v["previous"] == true {
            notes.push("kept for switch back".into());
        }
        let disk = &v["onDisk"];
        if v["installed"] == true && disk.is_object() {
            let mut line = format!(
                "installed, {}",
                size(disk["totalBytes"].as_u64().unwrap_or(0))
            );
            if disk["models"].is_object() {
                line.push_str(" with models");
            }
            notes.push(line);
            let others: Vec<String> = disk["services"]
                .as_array()
                .into_iter()
                .flatten()
                .map(text)
                .collect();
            if v["current"] != true && !others.is_empty() {
                notes.push(format!("used by {}", others.join(", ")));
            }
            if disk["services"].as_array().is_some_and(|s| s.is_empty()) {
                notes.push(format!("remove: flint runtime rm {}", text(&v["runtime"])));
            }
        } else {
            notes.push(
                if v["installed"] == true {
                    "installed"
                } else {
                    "downloads on switch"
                }
                .into(),
            );
        }
        if v["copiesData"] == true {
            notes.push("copies data (one-way upgrade, needs --allow-data-copy)".into());
        } else if v["olderData"] == true {
            notes.push("data as before the last upgrade".into());
        } else if v["sameData"] != true {
            notes.push("new data folder".into());
        }
        if v["available"] != true {
            notes.push("no longer in catalog".into());
        }
        println!(
            "{:<24}  {}",
            format!("{}+{}", text(&v["version"]), text(&v["variant"])),
            notes.join(", ")
        );
    }
}
fn size(bytes: u64) -> String {
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.2} GiB", b / GIB)
    } else {
        format!("{:.1} MiB", b / 1024.0 / 1024.0)
    }
}

/// `start --all` / `stop --all`: one line per service.
fn print_group(results: &Value) {
    let results = results.as_array().cloned().unwrap_or_default();
    if results.is_empty() {
        println!("nothing to do");
    }
    for r in results {
        let reason = r["reason"]["message"]
            .as_str()
            .map(|m| format!(": {m}"))
            .unwrap_or_default();
        let outcome = match r["outcome"].as_str().unwrap_or_default() {
            "running" => "running",
            "stopped" => "stopped",
            "started" => "starting",
            "stopping" => "stopping",
            "skipped" => "skipped",
            _ => "failed",
        };
        println!("{:<24} {outcome}{reason}", text(&r["id"]));
    }
}
fn print_service(s: &Value) {
    println!(
        "{} ({})",
        text(&s["config"]["name"]),
        text(&s["config"]["id"])
    );
    println!("  status:   {}", text(&s["status"]));
    if let Some(runtime) = s["config"]["runtime"].as_str() {
        println!(
            "  version:  {}",
            runtime.split_once('/').map_or(runtime, |(_, v)| v)
        );
    }
    if let Some(options) = s["config"]["options"].as_object() {
        for (name, on) in options {
            println!(
                "  setting:  {name} {}",
                if on == true { "on" } else { "off" }
            );
        }
    }
    if let Some(links) = s["config"]["connections"].as_object() {
        for (what, link) in links {
            println!(
                "  uses:     {} for {what} ({})",
                text(&link["service"]),
                text(&link["url"])
            );
        }
    }
    if let Some(version) = s["update"]["version"].as_str() {
        let mut flags = String::new();
        if s["update"]["change"] == "breaking" {
            flags.push_str(" --allow-breaking");
        }
        if s["update"]["copiesData"] == true {
            flags.push_str(" --allow-data-copy");
        }
        println!(
            "  update:   {version} available ({}); `flint update {}{flags}`",
            text(&s["update"]["change"]),
            text(&s["config"]["id"])
        );
        if s["update"]["copiesData"] == true {
            println!(
                "            upgrades a copy of the data one way; {} keeps the original",
                text(&s["config"]["version"])
            );
        }
    }
    if let Some(state) = s["switch"]["state"].as_str() {
        let to = text(&s["switch"]["to"]);
        let to = to.split_once('/').map_or(to.as_str(), |(_, v)| v);
        let line = match state {
            "switching" => format!("switching to {to}"),
            "switched" if s["switch"]["verified"] == true => {
                format!("switched to {to}, check passed")
            }
            "switched" => format!("switched to {to}, checked at next start"),
            "rolled_back" => format!("switch to {to} undone"),
            _ => format!("switch to {to} failed"),
        };
        println!("  switch:   {line}");
        if let Some(error) = s["switch"]["error"]["message"].as_str() {
            println!("            {error}");
        }
    }
    if let Some(stage) = s["stage"]["message"].as_str() {
        println!("  doing:    {stage}");
    }
    if let Some(error) = s["error"]["message"].as_str() {
        println!("  error:    {error}");
    }
    println!("  endpoint: {}", text(&s["endpoint"]));
    if s["config"]["autoStart"] == true {
        println!("  starts with Flint: yes");
    }
    let restarts = s["config"]["restartOnFailure"]
        .as_bool()
        .unwrap_or(s["config"]["recipe"] != "custom");
    println!(
        "  restarts if it stops: {}",
        if restarts { "yes" } else { "no" }
    );
    if s["config"]["skipStartAll"] == true {
        println!("  in Start all: no");
    }
    if let Some(pid) = s["pid"].as_u64() {
        println!("  pid:      {pid}");
    }
    let preview = text(&s["commandPreview"]);
    // Structured commands preview as JSON; show them as a command line.
    let command = match serde_json::from_str::<Value>(&preview) {
        Ok(run) if run["program"].is_string() => std::iter::once(&run["program"])
            .chain(run["args"].as_array().into_iter().flatten())
            .map(text)
            .collect::<Vec<_>>()
            .join(" "),
        _ => preview,
    };
    println!("  command:  {command}");
    for page in s["usage"]["open"].as_array().into_iter().flatten() {
        println!(
            "  open:     {} {}",
            text(&page["label"]),
            text(&page["url"])
        );
    }
    for example in s["usage"]["examples"].as_array().into_iter().flatten() {
        println!("  use it:   {}", text(&example["title"]));
        for line in text(&example["text"]).lines() {
            println!("            {line}");
        }
    }
}
fn print_event(event: &Value) {
    match event["event"].as_str() {
        Some("service_changed") => {
            let s = &event["service"];
            let detail = s["error"]["message"]
                .as_str()
                .or(s["stage"]["message"].as_str())
                .unwrap_or("");
            println!(
                "{}  {}  {detail}",
                text(&s["config"]["id"]),
                text(&s["status"])
            );
        }
        Some("service_removed") => println!("{}  removed", text(&event["id"])),
        _ => {}
    }
}
fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}
