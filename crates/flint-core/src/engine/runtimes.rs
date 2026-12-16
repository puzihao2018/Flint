//! The runtime store: each built-in package's installed environments, one
//! per version and hardware variant, at `runtimes/<package>/<version>+<variant>/`.
//!
//! A runtime holds the environment (`env/`), the exact dependency lock it was
//! installed from (`requirements.lock`) and `runtime.json`, which records what
//! it is and when it was installed and last used. Services point at a runtime
//! through `Config::runtime` ("<package>/<version>+<variant>"), so several
//! services can share one. Models and service data live elsewhere and are
//! never moved.
//!
//! Before the store existed, environments lived at `apps/<package>/<version>/`.
//! [`Engine::migrate_runtimes`] moves them in place (a rename: nothing is
//! downloaded again) the first time a newer Flint loads the data folder.
use super::*;

/// Hardware variants a runtime can be built for.
pub const VARIANTS: [&str; 7] = [
    "cpu", "metal", "cuda12", "cuda13", "directml", "vulkan", "rocm",
];

/// `<package>/<version>+<variant>`, the value of `Config::runtime`.
pub(crate) fn reference(package: &str, version: &str, variant: &str) -> String {
    format!("{package}/{version}+{variant}")
}

/// Splits a runtime reference into package, version and variant, refusing
/// anything that could name a path outside the store.
pub(crate) fn parse(reference: &str) -> Option<(&str, &str, &str)> {
    let (package, rest) = reference.split_once('/')?;
    let (version, variant) = rest.rsplit_once('+')?;
    let safe = |s: &str, extra: &[char]| {
        !s.is_empty()
            && !s.starts_with('.')
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || extra.contains(&c))
    };
    (safe(package, &[]) && safe(version, &['.']) && VARIANTS.contains(&variant))
        .then_some((package, version, variant))
}

/// What `runtime.json` records.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeRecord {
    pub version: String,
    pub variant: String,
    /// SHA-256 of the requirements.lock it was installed from, if any.
    #[serde(default)]
    pub lock_hash: Option<String>,
    /// Unix seconds.
    #[serde(default)]
    pub installed_at: Option<u64>,
    #[serde(default)]
    pub last_used: Option<u64>,
    /// Where the environment was before it moved into the store.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub migrated_from: Option<String>,
}

/// One runtime as `flint runtime ls` shows it.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeInfo {
    /// The reference services use, e.g. `mineru/4.1.2+metal`.
    pub id: String,
    pub package: String,
    pub version: String,
    pub variant: String,
    pub path: String,
    /// Whether its environment exists.
    pub installed: bool,
    pub size_bytes: u64,
    pub lock_hash: Option<String>,
    pub installed_at: Option<u64>,
    pub last_used: Option<u64>,
    /// Services that use it. A runtime in use cannot be removed.
    pub services: Vec<String>,
    /// The package's display name.
    pub name: String,
    /// Whether it was installed from the lock this Flint ships for it;
    /// `false` means `flint runtime update` would refresh it, `null` that it
    /// is unknown (installed before Flint recorded it).
    pub up_to_date: Option<bool>,
    /// A runtime operation (get, update, repair, remove) is running on it.
    pub busy: bool,
    /// A service is running (or starting, installing...) on it right now.
    pub running: bool,
    /// Services that keep it for "Switch back" (they run another version).
    pub previous_for: Vec<String>,
    /// `running`, `inUse` (a service points at it), `switchBack` (only kept
    /// for Switch back) or `unused`.
    pub state: &'static str,
    /// Models only this version uses, removed with it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub models: Option<RuntimeFiles>,
    /// Service data folders parked in this version's data format by a
    /// switch. Removed with it only when asked (`data: true`).
    pub parked: Vec<ParkedData>,
    /// The environment plus its models.
    pub total_bytes: u64,
}

/// A folder that belongs to one runtime.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeFiles {
    pub path: String,
    pub bytes: u64,
}

/// A service's data folder parked for another version's data format.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParkedData {
    pub service: String,
    pub path: String,
    pub bytes: u64,
}

/// What `flint runtime rm` freed.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovedRuntimes {
    pub removed: Vec<String>,
    /// Services removed along with it (`services: true`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub services: Vec<String>,
    pub freed_bytes: u64,
}

/// Holds a runtime for one operation; dropping it releases the runtime.
struct OpGuard<'a> {
    engine: &'a Engine,
    reference: String,
}
impl Drop for OpGuard<'_> {
    fn drop(&mut self) {
        self.engine
            .runtime_ops
            .lock()
            .unwrap()
            .remove(&self.reference);
    }
}

pub(crate) fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

impl Engine {
    /// The folder of the runtime this service uses. Services saved before the
    /// store existed, and not migrated yet, still use `apps/<recipe>/<version>`.
    pub(crate) fn runtime_dir(&self, c: &Config) -> PathBuf {
        match c.runtime.as_deref().and_then(parse) {
            Some((package, version, variant)) => self
                .root
                .join("runtimes")
                .join(package)
                .join(format!("{version}+{variant}")),
            None => self.root.join("apps").join(&c.recipe).join(&c.version),
        }
    }
    fn read_record(dir: &Path) -> Option<RuntimeRecord> {
        serde_json::from_slice(&fs::read(dir.join("runtime.json")).ok()?).ok()
    }
    fn write_record(dir: &Path, record: &RuntimeRecord) -> Result<()> {
        let path = dir.join("runtime.json");
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(record).map_err(err)?).map_err(err)?;
        #[cfg(windows)]
        let _ = fs::remove_file(&path);
        fs::rename(tmp, path).map_err(err)
    }
    /// Update (or create) this service's runtime.json. Best effort for
    /// bookkeeping such as `lastUsed`; installs check the result.
    pub(crate) fn touch_runtime(
        &self,
        c: &Config,
        f: impl FnOnce(&mut RuntimeRecord),
    ) -> Result<()> {
        let Some((_, version, variant)) = c.runtime.as_deref().and_then(parse) else {
            return Ok(());
        };
        let dir = self.runtime_dir(c);
        if !dir.is_dir() {
            return Ok(());
        }
        let mut record = Self::read_record(&dir).unwrap_or_else(|| RuntimeRecord {
            version: version.into(),
            variant: variant.into(),
            ..Default::default()
        });
        if let Some(digest) = recipes::find(&c.recipe).and_then(|r| r.lock_digest(version, variant))
        {
            record.lock_hash = Some(digest);
        }
        f(&mut record);
        Self::write_record(&dir, &record)
    }
    /// Refuse to install or start a service while its runtime is being
    /// updated, repaired or removed on its own.
    pub(crate) fn runtime_idle(&self, c: &Config) -> Result<()> {
        match &c.runtime {
            Some(reference) if self.runtime_ops.lock().unwrap().contains(reference) => {
                Err(msg!("runtime_busy", runtime = reference))
            }
            _ => Ok(()),
        }
    }
    /// `<package>/<version>[+<variant>]` as a configuration for runtime
    /// operations (ID `@<runtime>`), with the best variant here when none is
    /// named.
    fn runtime_target(&self, reference: &str) -> Result<(&'static dyn recipes::Recipe, Config)> {
        let invalid = || msg!("runtime_invalid", runtime = reference);
        let (package, rest) = reference.split_once('/').ok_or_else(invalid)?;
        let recipe = recipes::find(package).ok_or_else(|| msg!("recipe_unknown"))?;
        let (version, variant) = match rest.rsplit_once('+') {
            Some((version, variant)) => (version, variant),
            None => (
                rest,
                recipe.variant().ok_or_else(|| {
                    msg!(
                        "package_no_variant",
                        variants = recipe.catalog()["variants"].to_string()
                    )
                })?,
            ),
        };
        let full = self::reference(package, version, variant);
        parse(&full).ok_or_else(invalid)?;
        let mut c = recipe.new_instance(version)?;
        c.id = format!("@{full}");
        c.runtime = Some(full);
        Ok((recipe, c))
    }
    /// Reserve a runtime for an operation: no other runtime operation, and
    /// no service using it busy (running, installing...).
    fn hold(&self, reference: &str) -> Result<OpGuard<'_>> {
        if let Some(e) = self
            .state()
            .values()
            .find(|e| e.busy && e.view.config.runtime.as_deref() == Some(reference))
        {
            return Err(msg!(
                "runtime_in_use_running",
                runtime = reference,
                service = &e.view.config.name
            ));
        }
        if !self
            .runtime_ops
            .lock()
            .unwrap()
            .insert(reference.to_owned())
        {
            return Err(msg!("runtime_busy", runtime = reference));
        }
        Ok(OpGuard {
            engine: self,
            reference: reference.to_owned(),
        })
    }
    pub(crate) fn runtime_info(&self, reference: &str) -> Result<RuntimeInfo> {
        self.runtimes()?
            .into_iter()
            .find(|r| r.id == reference)
            .ok_or_else(|| msg!("runtime_not_found", runtime = reference))
    }
    /// Install a runtime from its lock, e.g. ahead of a switch. Waits until
    /// it is done. An installed, up-to-date runtime is left as it is.
    pub fn runtime_get(&self, reference: &str) -> Result<RuntimeInfo> {
        let (recipe, c) = self.runtime_target(reference)?;
        let full = c.runtime.clone().unwrap_or_default();
        if let Ok(info) = self.runtime_info(&full) {
            if info.installed && info.up_to_date != Some(false) {
                return Ok(info);
            }
        }
        let _hold = self.hold(&full)?;
        self.install_runtime_now(recipe, &c, false)?;
        self.runtime_info(&full)
    }
    /// Reinstall a runtime from the lock this Flint ships: its environment
    /// (or unpacked files) is deleted and installed again. Downloads come
    /// from the shared caches where possible.
    pub fn runtime_repair(&self, reference: &str) -> Result<RuntimeInfo> {
        let (recipe, c) = self.runtime_target(reference)?;
        let full = c.runtime.clone().unwrap_or_default();
        let _hold = self.hold(&full)?;
        self.install_runtime_now(recipe, &c, true)?;
        self.runtime_info(&full)
    }
    /// Bring runtimes installed from an older lock up to date: `reference`,
    /// or every outdated runtime when `None`. Returns the runtimes updated.
    pub fn runtime_update(&self, reference: Option<&str>) -> Result<Vec<RuntimeInfo>> {
        let targets: Vec<String> = match reference {
            Some(r) => {
                let (_, c) = self.runtime_target(r)?;
                vec![c.runtime.unwrap_or_default()]
            }
            None => self
                .runtimes()?
                .into_iter()
                .filter(|r| r.installed && r.up_to_date == Some(false))
                .map(|r| r.id)
                .collect(),
        };
        let mut updated = Vec::new();
        for target in targets {
            let info = self.runtime_info(&target)?;
            if info.up_to_date == Some(false) {
                updated.push(self.runtime_repair(&target)?);
            }
        }
        Ok(updated)
    }
    fn install_runtime_now(
        &self,
        recipe: &dyn recipes::Recipe,
        c: &Config,
        fresh: bool,
    ) -> Result<()> {
        let dir = self.runtime_dir(c);
        if fresh {
            for name in ["env", "files", "files.done", "downloads"] {
                let path = dir.join(name);
                validate_runtime_path(&self.root, &path)?;
                if path.is_dir() {
                    fs::remove_dir_all(&path).map_err(err)?;
                } else if path.exists() {
                    fs::remove_file(&path).map_err(err)?;
                }
            }
        }
        fs::create_dir_all(&dir).map_err(err)?;
        // Not installed until this finishes: a failure leaves it marked so.
        self.touch_runtime(c, |r| r.installed_at = None)?;
        self.log(
            &c.id,
            msg!(
                "runtime_installing",
                runtime = c.runtime.as_deref().unwrap_or_default()
            ),
        );
        let result = recipe.install_runtime(self, c, &self.closing);
        if let Err(ref error) = result {
            self.log(&c.id, error);
            return result;
        }
        self.touch_runtime(c, |r| r.installed_at = Some(now()))
    }
    /// Delete a runtime no service points at, with the models only that
    /// version uses. A version kept only for "Switch back" can go: switching
    /// back then downloads it again. Data folders parked for its data format
    /// go too only with `data`; service data and download caches stay.
    ///
    /// With `services`, the stopped services that run this version are
    /// removed first (their data too with `data`), so an old version that
    /// is its own service goes in one step. Running ones must stop first.
    pub fn runtime_remove(
        &self,
        reference: &str,
        data: bool,
        services: bool,
    ) -> Result<RemovedRuntimes> {
        let (_, c) = self.runtime_target(reference)?;
        let full = c.runtime.clone().unwrap_or_default();
        let mut info = self.runtime_info(&full)?;
        let name = |id: &String| {
            self.view(id)
                .map(|v| v.config.name)
                .unwrap_or_else(|_| id.clone())
        };
        let mut freed = 0;
        let mut removed = Vec::new();
        if services && !info.services.is_empty() {
            if let Some(e) = self
                .state()
                .values()
                .find(|e| e.busy && e.view.config.runtime.as_deref() == Some(full.as_str()))
            {
                return Err(msg!(
                    "runtime_in_use_running",
                    runtime = &full,
                    service = &e.view.config.name
                ));
            }
            for id in &info.services {
                if data {
                    freed += removal::tree_bytes(&self.instance_dir(id)).unwrap_or(0);
                }
                self.remove_with_options(
                    id,
                    removal::RemovalOptions {
                        environment: false,
                        models: false,
                        data,
                    },
                )?;
                removed.push(id.clone());
            }
            info = self.runtime_info(&full)?;
        }
        if !info.services.is_empty() {
            let services: Vec<String> = info.services.iter().map(name).collect();
            return Err(msg!(
                "runtime_in_use",
                runtime = &full,
                services = services.join(", ")
            ));
        }
        let _hold = self.hold(&full)?;
        let dir = self.runtime_dir(&c);
        validate_runtime_path(&self.root, &dir)?;
        fs::remove_dir_all(&dir).map_err(err)?;
        if let Some(parent) = dir.parent() {
            let _ = fs::remove_dir(parent);
        }
        freed += info.size_bytes;
        let mut extra = info.models.iter().map(|m| &m.path).collect::<Vec<_>>();
        if data {
            extra.extend(info.parked.iter().map(|p| &p.path));
        }
        for path in extra {
            let path = PathBuf::from(path);
            if !path.exists() {
                continue;
            }
            removal::validate_path(&self.root, &path)?;
            let bytes = removal::tree_bytes(&path)?;
            fs::remove_dir_all(&path).map_err(err)?;
            freed += bytes;
        }
        Ok(RemovedRuntimes {
            removed: vec![full],
            services: removed,
            freed_bytes: freed,
        })
    }
    /// Delete every runtime no service points at ("Remove unused"), with
    /// their models. Parked data folders stay.
    pub fn runtime_remove_unused(&self) -> Result<RemovedRuntimes> {
        let mut total = RemovedRuntimes {
            removed: Vec::new(),
            services: Vec::new(),
            freed_bytes: 0,
        };
        for r in self.runtimes()? {
            if r.services.is_empty() && !r.busy && !r.running {
                let done = self.runtime_remove(&r.id, false, false)?;
                total.removed.extend(done.removed);
                total.freed_bytes += done.freed_bytes;
            }
        }
        Ok(total)
    }
    /// Give every built-in service a runtime, moving environments installed
    /// by an older Flint from `apps/` into the store. Moving is a rename, so
    /// nothing is downloaded again; models and data stay where they are. A
    /// service left running by an unclean exit keeps its old folder until a
    /// later launch, so a live process never loses its files. Safe to repeat:
    /// each step checks what is already done.
    pub(crate) fn migrate_runtimes(&self) {
        let mut state = self.state();
        let interrupted: Vec<(String, String)> = state
            .values()
            .filter(|e| e.view.status == Status::Interrupted)
            .map(|e| (e.view.config.recipe.clone(), e.view.config.version.clone()))
            .collect();
        for e in state.values_mut() {
            let c = &mut e.view.config;
            let Some(recipe) = recipes::find(&c.recipe) else {
                continue;
            };
            let Some(variant) = recipe.variant() else {
                continue;
            };
            if c.runtime.is_some() || interrupted.contains(&(c.recipe.clone(), c.version.clone())) {
                continue;
            }
            let reference = reference(&c.recipe, &c.version, variant);
            let old = self.root.join("apps").join(&c.recipe).join(&c.version);
            let new = {
                let mut target = c.clone();
                target.runtime = Some(reference.clone());
                self.runtime_dir(&target)
            };
            if old.is_dir() && !new.exists() {
                let moved =
                    fs::create_dir_all(new.parent().unwrap()).and_then(|()| fs::rename(&old, &new));
                if let Err(error) = moved {
                    // Retried at the next launch; the old folder still works.
                    let error = msg!("runtime_migration_failed", error = error.to_string());
                    self.log(&c.id, &error);
                    continue;
                }
                self.log(
                    &c.id,
                    msg!(
                        "runtime_migrated",
                        from = old.display().to_string(),
                        to = new.display().to_string()
                    ),
                );
                let mut record = RuntimeRecord {
                    version: c.version.clone(),
                    variant: variant.into(),
                    installed_at: c.installed.then(now),
                    migrated_from: Some(format!("apps/{}/{}", c.recipe, c.version)),
                    ..Default::default()
                };
                if let Ok(lock) = fs::read(new.join("requirements.lock")) {
                    record.lock_hash = Some(sha256(&lock));
                }
                let _ = Self::write_record(&new, &record);
                // Tidy empty parents; never delete anything with content.
                let _ = fs::remove_dir(old.parent().unwrap());
                let _ = fs::remove_dir(self.root.join("apps"));
            }
            c.runtime = Some(reference);
            e.view.command_preview = recipe.command_preview(c);
        }
    }
    /// Whether this service's runtime is installed and another service is
    /// running on it (or busy with it) right now. Such a runtime is reused as
    /// it is: reinstalling would rewrite files under a live process.
    pub(crate) fn keep_runtime(&self, c: &Config) -> bool {
        let Some(reference) = c.runtime.as_deref() else {
            return false;
        };
        let dir = self.runtime_dir(c);
        let complete = Self::read_record(&dir).is_some_and(|r| r.installed_at.is_some())
            && (dir.join("env").is_dir() || dir.join("files").is_dir());
        complete
            && self.state().values().any(|e| {
                e.view.config.id != c.id
                    && e.view.config.runtime.as_deref() == Some(reference)
                    && e.busy
            })
    }
    /// Every runtime in the store, with the services that use it.
    pub fn runtimes(&self) -> Result<Vec<RuntimeInfo>> {
        let state = self.state();
        let mut list = Vec::new();
        for recipe in recipes::every() {
            let package = recipe.id();
            let dir = self.root.join("runtimes").join(package);
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            let mut names: Vec<String> = entries
                .filter_map(|e| e.ok())
                .filter(|e| e.path().is_dir())
                .filter_map(|e| e.file_name().into_string().ok())
                .collect();
            names.sort();
            let display = recipe.catalog()["name"]
                .as_str()
                .unwrap_or(package)
                .to_owned();
            let ops = self.runtime_ops.lock().unwrap().clone();
            for name in names {
                let id = format!("{package}/{name}");
                let Some((_, version, variant)) = parse(&id) else {
                    continue;
                };
                let path = dir.join(&name);
                let record = Self::read_record(&path).unwrap_or_default();
                let up_to_date = match (&record.lock_hash, recipe.lock_digest(version, variant)) {
                    (Some(have), Some(want)) => Some(*have == want),
                    _ => None,
                };
                let complete = path.join("env").is_dir() || path.join("files").is_dir();
                let size_bytes = removal::tree_bytes(&path)?;
                let on_it = |e: &&Entry| e.view.config.runtime.as_deref() == Some(id.as_str());
                let services: Vec<String> = state
                    .values()
                    .filter(on_it)
                    .map(|e| e.view.config.id.clone())
                    .collect();
                let previous_for: Vec<String> = state
                    .values()
                    .filter(|e| e.view.config.previous_runtime.as_deref() == Some(id.as_str()))
                    .map(|e| e.view.config.id.clone())
                    .collect();
                let running = state.values().filter(on_it).any(|e| e.busy);
                list.push(RuntimeInfo {
                    name: display.clone(),
                    up_to_date,
                    busy: ops.contains(&id),
                    package: package.into(),
                    version: version.into(),
                    variant: variant.into(),
                    // python-uv and node install into env/, binary into files/.
                    // A runtime whose install did not finish has its folder
                    // but no install time.
                    installed: complete
                        && (record.installed_at.is_some() || record.migrated_from.is_some()),
                    size_bytes,
                    total_bytes: size_bytes,
                    state: if running {
                        "running"
                    } else if !services.is_empty() {
                        "inUse"
                    } else if !previous_for.is_empty() {
                        "switchBack"
                    } else {
                        "unused"
                    },
                    running,
                    previous_for,
                    models: None,
                    parked: Vec::new(),
                    path: path.display().to_string(),
                    lock_hash: record.lock_hash,
                    installed_at: record.installed_at,
                    last_used: record.last_used,
                    services,
                    id,
                });
            }
        }
        // What else belongs to one runtime alone: the models of its version
        // when no service on another build runs that version and no other
        // build of it is installed, and data parked in its data format when no other
        // installed version reads that format.
        let snapshot = list.clone();
        for r in &mut list {
            let Some(recipe) = recipes::find(&r.package) else {
                continue;
            };
            let others = || {
                snapshot
                    .iter()
                    .filter(|o| o.package == r.package && o.id != r.id)
            };
            // Services on this very runtime go with it (`services: true`).
            let version_used = state.values().any(|e| {
                e.view.config.recipe == r.package
                    && e.view.config.version == r.version
                    && e.view.config.runtime.as_deref() != Some(r.id.as_str())
            });
            if !version_used && !others().any(|o| o.version == r.version) {
                if let Ok(mut c) = recipe.new_instance(&r.version) {
                    c.runtime = Some(r.id.clone());
                    r.models = recipe
                        .managed_paths(self, &c)
                        .into_iter()
                        .filter(|(key, path)| *key == "models" && path.is_dir())
                        .filter(|(_, path)| removal::validate_path(&self.root, path).is_ok())
                        .find_map(|(_, path)| {
                            Some(RuntimeFiles {
                                bytes: removal::tree_bytes(&path).ok()?,
                                path: path.display().to_string(),
                            })
                        });
                }
            }
            r.total_bytes = r.size_bytes + r.models.as_ref().map_or(0, |m| m.bytes);
            let group = recipes::data_compat(recipe, &r.version);
            if others().any(|o| recipes::data_compat(recipe, &o.version) == group) {
                continue;
            }
            let parked = switch::parked(&group);
            for e in state.values().filter(|e| e.view.config.recipe == r.package) {
                if recipes::data_compat(recipe, &e.view.config.version) == group {
                    continue;
                }
                let dir = self.instance_dir(&e.view.config.id);
                let Ok(entries) = fs::read_dir(&dir) else {
                    continue;
                };
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    // data@<group>, or data@<group>-<time> when one was kept.
                    if name == parked || name.starts_with(&format!("{parked}-")) {
                        let path = entry.path();
                        if let Ok(bytes) = removal::tree_bytes(&path) {
                            r.parked.push(ParkedData {
                                service: e.view.config.id.clone(),
                                path: path.display().to_string(),
                                bytes,
                            });
                        }
                    }
                }
            }
        }
        Ok(list)
    }
}

/// A runtime path must sit inside `<root>/runtimes/` with no link on the way.
fn validate_runtime_path(root: &Path, path: &Path) -> Result<()> {
    if !path.starts_with(root.join("runtimes")) {
        return Err(msg!("removal_path_outside"));
    }
    removal::validate_path(root, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_parse_and_refuse_paths() {
        assert_eq!(
            parse("mineru/4.1.2+metal"),
            Some(("mineru", "4.1.2", "metal"))
        );
        assert_eq!(
            parse(&reference("a-b", "1.0.0-rc1", "cpu")),
            Some(("a-b", "1.0.0-rc1", "cpu"))
        );
        for bad in [
            "mineru/4.1.2",
            "mineru/4.1.2+gpu",
            "../x/1+cpu",
            "mineru/..+cpu",
            "mineru/../../x+cpu",
            "mineru/a/b+cpu",
            "/4.1.2+cpu",
            "mineru\\x/1+cpu",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
