//! MinerU: PDF and image parsing as a local HTTP API, installed into a
//! version-specific Python environment with pinned dependencies and models.
use super::Recipe;
use crate::engine::{err, Config, Engine, Result};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::{fs, path::PathBuf, process::Command, sync::atomic::AtomicBool};

pub const ID: &str = "mineru";
/// The version configurations saved before releases were selectable used.
pub const LEGACY_VERSION: &str = "4.1.2";
const TIERS: [&str; 3] = ["standard", "basic", "flash"];
const MODEL_SOURCES: [&str; 2] = ["huggingface", "modelscope"];

pub struct MinerU;

fn catalog() -> Value {
    serde_json::from_str(include_str!("../../../../../registry/mineru.json"))
        .expect("valid registry/mineru.json")
}

fn release(version: &str) -> Result<Value> {
    catalog()["releases"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|r| r["version"] == version)
        .cloned()
        .ok_or_else(|| msg!("release_not_adapted"))
}

/// Pinned dependencies for this release on this platform. Each lock is
/// `uv pip compile mineru==<version>` for Python 3.12 on that platform, with
/// the macOS lock as constraints so shared packages keep the same versions.
/// Linux locks target manylinux_2_34 (glibc 2.34 or newer).
fn lock(version: &str) -> Result<&'static str> {
    macro_rules! locks {
        ($v40:literal, $v41:literal, $v44:literal) => {
            match version {
                "4.0.12" => Ok(include_str!(concat!("../../../../../registry/", $v40))),
                "4.1.2" => Ok(include_str!(concat!("../../../../../registry/", $v41))),
                "4.4.6" => Ok(include_str!(concat!("../../../../../registry/", $v44))),
                _ => Err(msg!("release_lock_missing")),
            }
        };
    }
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        locks!(
            "mineru-4.0.12-macos-arm64.lock",
            "mineru-macos-arm64.lock",
            "mineru-4.4.6-macos-arm64.lock"
        )
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        locks!(
            "mineru-4.0.12-linux-x64.lock",
            "mineru-linux-x64.lock",
            "mineru-4.4.6-linux-x64.lock"
        )
    } else if cfg!(all(windows, target_arch = "x86_64")) {
        locks!(
            "mineru-4.0.12-windows-x64.lock",
            "mineru-windows-x64.lock",
            "mineru-4.4.6-windows-x64.lock"
        )
    } else {
        Err(msg!("mineru_platform_unsupported"))
    }
}

/// The default MinerU configuration (port 8000, standard tier).
pub fn default_config() -> Config {
    Config {
        version: LEGACY_VERSION.into(),
        id: ID.into(),
        name: "MinerU".into(),
        recipe: ID.into(),
        port: 8000,
        command: String::new(),
        app_id: None,
        run: None,
        install_steps: Vec::new(),
        cwd: String::new(),
        protocol: "http-api".into(),
        health_path: "/v1/health".into(),
        tier: "standard".into(),
        model_source: "huggingface".into(),
        installed: false,
        models_ready: false,
        auto_start: false,
        skip_start_all: false,
        restart_on_failure: None,
        runtime: None,
        model: None,
        previous_runtime: None,
        update_policy: Default::default(),
        connections: Default::default(),
        options: Default::default(),
    }
}

impl MinerU {
    fn model_dir(engine: &Engine, c: &Config) -> PathBuf {
        if c.version == LEGACY_VERSION {
            engine.root.join("models/mineru")
        } else {
            engine
                .root
                .join("models")
                .join(format!("mineru-{}", c.version))
        }
    }
    fn verify_models(engine: &Engine, c: &Config) -> Command {
        let mut cmd = engine.script(c, "mineru-kit");
        cmd.args(["models", "verify", "--tier", &c.tier]);
        cmd
    }
}

impl Recipe for MinerU {
    fn id(&self) -> &'static str {
        ID
    }
    /// MinerU picks its accelerator at run time: PyTorch with Metal on
    /// macOS, ONNX Runtime with DirectML on Windows, the CPU on Linux.
    fn variant(&self) -> Option<&'static str> {
        Some(if cfg!(target_os = "macos") {
            "metal"
        } else if cfg!(windows) {
            "directml"
        } else {
            "cpu"
        })
    }
    fn catalog(&self) -> Value {
        let mut c = catalog();
        c["source"] = "bundled".into();
        c
    }
    fn new_instance(&self, version: &str) -> Result<Config> {
        release(version)?;
        let mut c = default_config();
        c.version = version.into();
        Ok(c)
    }
    fn validate(&self, c: &Config) -> Result<()> {
        release(&c.version)?;
        if !TIERS.contains(&c.tier.as_str()) || !MODEL_SOURCES.contains(&c.model_source.as_str()) {
            return Err(msg!("deployment_unsupported"));
        }
        Ok(())
    }
    fn command_preview(&self, c: &Config) -> String {
        format!(
            "mineru-kit api-server --host 127.0.0.1 --port {} --tier {}",
            c.port, c.tier
        )
    }
    fn env(&self, engine: &Engine, c: &Config, cmd: &mut Command) {
        // Transformers 5 async safetensors loading can deadlock during cold
        // model initialization on macOS. Set this before Python imports it.
        if cfg!(target_os = "macos") {
            cmd.env("HF_DEACTIVATE_ASYNC_LOAD", "1");
        }
        let data = engine.instance_dir(&c.id).join("data");
        cmd.env("PYTHONUNBUFFERED", "1")
            .env("PYTHONNOUSERSITE", "1")
            .env("UV_CACHE_DIR", engine.root.join("cache/uv"))
            .env("UV_PYTHON_INSTALL_DIR", engine.root.join("runtimes/python"))
            .env("UV_PYTHON_PREFERENCE", "only-managed")
            .env("HF_HOME", engine.root.join("cache/huggingface"))
            .env("MODELSCOPE_CACHE", engine.root.join("cache/modelscope"))
            .env("MINERU_HOME", data.join("mineru"))
            .env("MINERU_CONFIG", data.join("mineru/config.yaml"));
    }
    fn install(&self, engine: &Engine, c: &Config, cancel: &AtomicBool) -> Result<()> {
        let cfg_dir = engine.instance_dir(&c.id).join("data/mineru");
        fs::create_dir_all(&cfg_dir).map_err(err)?;
        let models = Self::model_dir(engine, c);
        fs::create_dir_all(&models).map_err(err)?;
        let config =
            serde_yaml::to_string(&json!({"model":{"source":c.model_source,"base_dir":models}}))
                .map_err(err)?;
        fs::write(cfg_dir.join("config.yaml"), config).map_err(err)?;
        if engine.keep_runtime(c) {
            engine.log(
                &c.id,
                msg!(
                    "runtime_reused",
                    runtime = c.runtime.as_deref().unwrap_or_default()
                ),
            );
        } else {
            self.install_runtime(engine, c, cancel)?;
        }
        engine.update(&c.id, |e| e.view.config.installed = true);
        engine.save()?;
        if c.tier != "flash" {
            engine.step(
                c,
                cancel,
                msg!("stage_download_models"),
                engine.script(c, "mineru-kit").args([
                    "models",
                    "download",
                    "--tier",
                    &c.tier,
                    "--source",
                    &c.model_source,
                ]),
            )?;
            engine.step(
                c,
                cancel,
                msg!("stage_verify_models"),
                &mut Self::verify_models(engine, c),
            )?;
        }
        engine.update(&c.id, |e| e.view.config.models_ready = true);
        engine.save()?;
        engine.log(&c.id, msg!("deploy_complete"));
        Ok(())
    }
    fn install_runtime(&self, engine: &Engine, c: &Config, cancel: &AtomicBool) -> Result<()> {
        if !engine.uv.is_file() {
            return Err(msg!("uv_missing"));
        }
        let spec = release(&c.version)?;
        let python = spec["python"]
            .as_str()
            .ok_or_else(|| msg!("release_missing_python"))?;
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
        let lock_text = lock(&c.version)?;
        let lock = engine.runtime_dir(c).join("requirements.lock");
        fs::write(&lock, lock_text).map_err(err)?;
        engine.step(
            c,
            cancel,
            msg!("stage_install_mineru", version = &c.version),
            Command::new(&engine.uv)
                .args(["pip", "sync", "--python"])
                .arg(engine.bin(c, "python"))
                .arg(&lock),
        )
    }
    fn lock_digest(&self, version: &str, _variant: &str) -> Option<String> {
        lock(version)
            .ok()
            .map(|l| crate::engine::runtimes::sha256(l.as_bytes()))
    }
    fn ready_to_start(&self, c: &Config) -> Result<()> {
        if !c.models_ready {
            return Err(msg!("models_not_ready"));
        }
        Ok(())
    }
    fn before_start(&self, engine: &Engine, c: &Config, cancel: &AtomicBool) -> Result<()> {
        if c.tier != "flash" {
            if let Err(error) = engine.step(
                c,
                cancel,
                msg!("stage_check_models"),
                &mut Self::verify_models(engine, c),
            ) {
                if !cancel.load(Ordering::SeqCst) {
                    engine.update(&c.id, |e| e.view.config.models_ready = false);
                }
                return Err(error);
            }
            engine.update(&c.id, |e| e.view.stage = Some(msg!("stage_start_api")));
        }
        if cfg!(target_os = "macos") {
            engine.log(&c.id, msg!("serial_model_loading"));
        }
        Ok(())
    }
    fn command(&self, engine: &Engine, c: &Config) -> Command {
        let mut cmd = engine.script(c, "mineru-kit");
        cmd.args([
            "api-server",
            "--host",
            "127.0.0.1",
            "--port",
            &c.port.to_string(),
            "--tier",
            &c.tier,
        ]);
        cmd.current_dir(engine.instance_dir(&c.id));
        cmd
    }
    fn verify_api(
        &self,
        c: &Config,
        http: &reqwest::blocking::Client,
        base: &str,
        health: reqwest::blocking::Response,
    ) -> Result<()> {
        let body: Value = health.json().map_err(err)?;
        let feature = if c.version.starts_with("4.0.") {
            "output_formats"
        } else {
            "task_output_formats"
        };
        if body["status"] != "ok"
            || body["version"] != c.version
            || !body["features"][feature].is_array()
        {
            return Err(msg!("mineru_api_mismatch", version = &c.version));
        }
        let models: Value = http
            .get(format!("{base}/v1/models"))
            .send()
            .map_err(err)?
            .json()
            .map_err(err)?;
        if !models["data"]
            .as_array()
            .map(|a| a.iter().any(|m| m["id"] == format!("mineru-{}", c.version)))
            .unwrap_or(false)
        {
            return Err(msg!("mineru_version_mismatch"));
        }
        Ok(())
    }
    fn managed_paths(&self, engine: &Engine, c: &Config) -> Vec<(&'static str, PathBuf)> {
        vec![
            (
                "environment",
                engine.env_dir(c).parent().unwrap().to_path_buf(),
            ),
            ("models", Self::model_dir(engine, c)),
        ]
    }
}
