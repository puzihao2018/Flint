//! The one entry point every front end uses.
//!
//! The desktop app, the `flint` CLI and the local socket all turn user intent
//! into a [`Request`], pass it to [`Engine::handle`], and show the JSON that
//! comes back. Changes that happen later (a service finishing its install,
//! crashing, becoming healthy) arrive through [`Engine::subscribe`].
//!
//! On the wire a request is `{"method":"start","params":{"id":"..."}}`;
//! methods without parameters may omit `params`.
use crate::{
    engine::{Config, Engine, RemovalOptions, Result, View},
    manifest,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Debug, Deserialize)]
#[serde(
    tag = "method",
    content = "params",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum Request {
    /// Every service, the built-in catalog and where data lives.
    Snapshot,
    /// The built-in packages and their releases, with the services
    /// registered for each release.
    Catalog,
    /// Where the catalog comes from: the online index in use, the last
    /// check and whether daily checks are on.
    CatalogStatus,
    /// Check for a newer signed online catalog now. Returns the status.
    RefreshCatalog,
    /// Turn the daily online catalog check on or off.
    SetOnlineCatalog {
        enabled: bool,
    },
    /// Installed runtimes (environments) and the services using each.
    Runtimes,
    /// A diagnostics report to attach to an issue, secrets masked
    /// (`{"text": ...}`); `host` names the program asking.
    Diagnostics {
        #[serde(default)]
        host: Option<String>,
    },
    /// Install a runtime, `<package>/<version>[+<variant>]`, and wait.
    RuntimeGet {
        runtime: String,
    },
    /// Reinstall runtimes installed from an older lock: one, or all when
    /// `runtime` is omitted. Waits.
    RuntimeUpdate {
        #[serde(default)]
        runtime: Option<String>,
    },
    /// Delete and reinstall a runtime from its lock. Waits.
    RuntimeRepair {
        runtime: String,
    },
    /// Delete a runtime no service uses, or with `unused`, every such one.
    RuntimeRemove {
        #[serde(default)]
        runtime: Option<String>,
        #[serde(default)]
        unused: bool,
        /// Also delete data folders parked in this version's data format
        /// (and, with `services`, those services' data).
        #[serde(default)]
        data: bool,
        /// Also remove the stopped services that run this version.
        #[serde(default)]
        services: bool,
    },
    /// This machine's OS, GPUs, accelerators and runtime variants.
    Doctor,
    /// One service.
    Get {
        id: String,
    },
    /// Create (empty id) or update a service. Returns its id.
    Save {
        config: Box<Config>,
    },
    /// Register an instance of a built-in release. Returns its id.
    AddRelease {
        recipe: String,
        version: String,
    },
    /// Read a launcher.yaml without registering it.
    ReadManifest {
        path: String,
    },
    Install {
        id: String,
    },
    Start {
        id: String,
    },
    Stop {
        id: String,
    },
    /// The versions a built-in service can switch to, with which are
    /// installed and which keep its data folder.
    Versions {
        id: String,
    },
    /// Switch a built-in service to another version (`"4.0.12"` or
    /// `"4.0.12+cpu"`), keeping its ID, port, settings and data. Returns at
    /// once; the view's `switch` field follows the switch, which rolls back
    /// by itself if the new version fails its check.
    Switch {
        id: String,
        version: String,
        /// Required when the target upgrades a copy of the data one way
        /// (`copiesData` in `versions`): the caller showed that first.
        #[serde(default, rename = "allowDataCopy")]
        allow_data_copy: bool,
    },
    /// Services with an update available under their policy.
    Updates,
    /// Update a built-in service to its newest release (a switch). A
    /// breaking update needs `allowBreaking`.
    Update {
        id: String,
        #[serde(default, rename = "allowBreaking")]
        allow_breaking: bool,
        /// Required when the update upgrades a copy of the data one way
        /// (`update.copiesData`).
        #[serde(default, rename = "allowDataCopy")]
        allow_data_copy: bool,
    },
    /// What a built-in service does about new releases: `notify`,
    /// `auto-patch` or `off`.
    SetUpdatePolicy {
        id: String,
        policy: crate::engine::UpdatePolicy,
    },
    /// Let service `id` use service `to` (e.g. Open WebUI chatting through a
    /// llama.cpp server) for `uses` (default: the first thing `to` provides
    /// that `id` can use). Without `to`, remove that connection (all of
    /// them without `uses`). Takes effect at the service's next start.
    Connect {
        id: String,
        #[serde(default)]
        uses: Option<String>,
        #[serde(default)]
        to: Option<String>,
    },
    /// Turn one of a built-in service's on/off settings (its catalog
    /// `options`) on or off; used from its next start.
    SetOption {
        id: String,
        name: String,
        enabled: bool,
    },
    /// Start every installed service in Start all (services they use first).
    StartAll,
    /// Stop every service that runs or is starting.
    StopAll,
    /// Put a service in Start all, or leave it out.
    SetStartAll {
        id: String,
        included: bool,
    },
    /// Restart a service when it stops unexpectedly (default: on for
    /// built-in services, off for custom ones).
    SetRestart {
        id: String,
        enabled: bool,
    },
    /// Start (or stop starting) a service whenever Flint starts.
    SetAutoStart {
        id: String,
        enabled: bool,
    },
    /// Clear the "Flint quit while this ran" state after checking the port.
    Acknowledge {
        id: String,
    },
    /// What removal would delete, with sizes.
    RemovalPreview {
        id: String,
    },
    /// Unregister a service, optionally deleting files it owns.
    Remove {
        id: String,
        #[serde(default)]
        options: RemovalOptions,
    },
    /// The tail of the service log.
    Logs {
        id: String,
    },
    /// Where the full service log is on disk.
    LogPath {
        id: String,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub services: Vec<View>,
    /// Built-in packages; see [`Request::Catalog`].
    pub catalog: Vec<Value>,
    pub data_root: String,
    pub platform: &'static str,
    pub version: &'static str,
}

impl Engine {
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            services: self.views(),
            catalog: self.catalog(),
            data_root: self.root(),
            platform: std::env::consts::OS,
            version: env!("CARGO_PKG_VERSION"),
        }
    }
    /// Run one request. Long work (installs, starts) continues in the
    /// background after this returns; watch [`Engine::subscribe`] for it.
    /// Blocking: front ends with an event loop should call it off that loop.
    pub fn handle(&self, request: Request) -> Result<Value> {
        fn ok<T: Serialize>(v: T) -> Result<Value> {
            serde_json::to_value(v).map_err(crate::message::Message::raw)
        }
        match request {
            Request::Snapshot => ok(self.snapshot()),
            Request::Catalog => ok(self.catalog()),
            Request::CatalogStatus => ok(self.catalog_status()),
            Request::RefreshCatalog => ok(self.refresh_catalog()?),
            Request::SetOnlineCatalog { enabled } => ok(self.set_online_catalog(enabled)?),
            Request::Runtimes => ok(self.runtimes()?),
            Request::Diagnostics { host } => {
                ok(json!({ "text": self.diagnostics(host.as_deref().unwrap_or("flint")) }))
            }
            Request::RuntimeGet { runtime } => ok(self.runtime_get(&runtime)?),
            Request::RuntimeUpdate { runtime } => ok(self.runtime_update(runtime.as_deref())?),
            Request::RuntimeRepair { runtime } => ok(self.runtime_repair(&runtime)?),
            Request::RuntimeRemove {
                runtime,
                unused,
                data,
                services,
            } => match (runtime, unused) {
                (Some(runtime), false) => ok(self.runtime_remove(&runtime, data, services)?),
                (None, true) => ok(self.runtime_remove_unused()?),
                _ => Err(crate::message::Message::raw(
                    "give either runtime or unused: true",
                )),
            },
            Request::Doctor => ok(crate::engine::doctor()),
            Request::Get { id } => ok(self.view(&id)?),
            Request::Save { config } => ok(json!({ "id": self.upsert(*config)? })),
            Request::AddRelease { recipe, version } => {
                ok(json!({ "id": self.add_release(&recipe, &version)? }))
            }
            Request::ReadManifest { path } => ok(manifest::read(&path)?),
            Request::Install { id } => ok(self.install(&id)?),
            Request::Start { id } => ok(self.start(&id)?),
            Request::Stop { id } => ok(self.stop(&id)?),
            Request::Versions { id } => ok(self.versions(&id)?),
            Request::Switch {
                id,
                version,
                allow_data_copy,
            } => {
                self.confirm_data_copy(&id, Some(&version), allow_data_copy)?;
                ok(self.switch(&id, &version)?)
            }
            Request::Updates => ok(self.updates()),
            Request::Update {
                id,
                allow_breaking,
                allow_data_copy,
            } => {
                self.confirm_data_copy(&id, None, allow_data_copy)?;
                ok(self.apply_update(&id, allow_breaking)?)
            }
            Request::SetUpdatePolicy { id, policy } => ok(self.set_update_policy(&id, policy)?),
            Request::Connect { id, uses, to } => {
                ok(self.connect(&id, uses.as_deref(), to.as_deref())?)
            }
            Request::SetOption { id, name, enabled } => ok(self.set_option(&id, &name, enabled)?),
            Request::SetAutoStart { id, enabled } => ok(self.set_auto_start(&id, enabled)?),
            Request::SetRestart { id, enabled } => ok(self.set_restart(&id, enabled)?),
            Request::StartAll => ok(self.start_all()),
            Request::StopAll => ok(self.stop_all()),
            Request::SetStartAll { id, included } => ok(self.set_start_all(&id, included)?),
            Request::Acknowledge { id } => ok(self.acknowledge(&id)?),
            Request::RemovalPreview { id } => ok(self.removal_preview(&id)?),
            Request::Remove { id, options } => ok(self.remove_with_options(&id, options)?),
            Request::Logs { id } => ok(self.logs(&id)?),
            Request::LogPath { id } => ok(self.log_path(&id)?),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_parse_from_the_wire_format() {
        let r: Request = serde_json::from_str(r#"{"method":"snapshot"}"#).unwrap();
        assert!(matches!(r, Request::Snapshot));
        let r: Request = serde_json::from_str(r#"{"method":"catalog"}"#).unwrap();
        assert!(matches!(r, Request::Catalog));
        let r: Request = serde_json::from_str(r#"{"method":"start","params":{"id":"a"}}"#).unwrap();
        assert!(matches!(r, Request::Start { id } if id == "a"));
        let r: Request =
            serde_json::from_str(r#"{"method":"remove","params":{"id":"a"}}"#).unwrap();
        assert!(matches!(r, Request::Remove { options, .. } if !options.data));
        let r: Request =
            serde_json::from_str(r#"{"method":"switch","params":{"id":"a","version":"1+cpu"}}"#)
                .unwrap();
        assert!(matches!(r, Request::Switch { version, .. } if version == "1+cpu"));
        assert!(serde_json::from_str::<Request>(r#"{"method":"format_disk"}"#).is_err());
        assert!(
            serde_json::from_str::<Request>(r#"{"method":"stop","params":{"id":"a","x":1}}"#)
                .is_err()
        );
    }
}
