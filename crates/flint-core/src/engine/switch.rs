//! Switching a service to another version, LM Studio style.
//!
//! A built-in service keeps its ID, port, settings and data and points at a
//! runtime (`Config::runtime`). [`Engine::switch`] moves it to another one:
//! stop it, install the target runtime if needed, repoint it, start it and
//! wait for the health and API check. If any step fails, the service goes
//! back to the runtime it had, restarts if it was running, and the reason is
//! kept in [`View::switch`]. Nothing is deleted: the old runtime stays in the
//! store, so switching back is fast.
//!
//! Releases declare a data-compatibility group (`dataCompat` in the
//! catalog). Inside a group the data folder carries over. Across groups the
//! current folder is parked as `data@<group>` and the target group's folder
//! (fresh, or parked by an earlier switch) takes its place, so a rollback or
//! a later switch back finds the old data untouched.
//!
//! A group may upgrade an older group's data one way (`dataUpgrades` in the
//! recipe, e.g. a database migration). Switching into it the first time
//! copies the data folder instead of starting empty: the original is parked
//! for the older releases as it was, so a rollback or switching back is safe,
//! and only changes made after the switch stay with the newer group.
use super::*;
use std::sync::mpsc;

/// Where a version switch is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SwitchState {
    /// Stopping, installing, starting or checking; see the view's `stage`.
    Switching,
    /// The service now runs on the new version.
    Switched,
    /// The new version failed, so the service went back to the old one.
    RolledBack,
    /// The switch could not finish and the old version could not be restored
    /// either; `error` says why.
    Failed,
}

/// The latest version switch of a service, shown in its [`View`].
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Switch {
    /// Runtime references, `<package>/<version>+<variant>`.
    pub from: String,
    pub to: String,
    pub state: SwitchState,
    /// Whether the new version passed its health and API check. A service
    /// that was stopped and cannot start yet (e.g. it needs a model) switches
    /// without the check.
    pub verified: bool,
    /// The new version uses its own data folder (another `dataCompat` group).
    pub fresh_data: bool,
    /// Why the switch was undone or failed.
    pub error: Option<Message>,
}

/// A version a service can switch to, as `flint versions` lists it.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionChoice {
    pub version: String,
    pub variant: String,
    /// The runtime reference, `<package>/<version>+<variant>`.
    pub runtime: String,
    pub label: String,
    /// The service runs on it now.
    pub current: bool,
    /// The service ran on it before its last switch ("switch back").
    pub previous: bool,
    /// Its runtime is installed, so switching needs no download.
    pub installed: bool,
    /// The release is still in the catalog (an installed runtime may outlive it).
    pub available: bool,
    /// Switching keeps the current data folder.
    pub same_data: bool,
    /// Switching copies the current data folder for this release, which
    /// upgrades the copy one way; the current release keeps the original.
    pub copies_data: bool,
    /// This release goes back to the data as it was before the current one
    /// upgraded a copy of it; changes made since stay with the current one.
    pub older_data: bool,
    /// Why this machine can't run the release (e.g. it needs a newer macOS);
    /// listed so the catalog looks complete, but it can't be chosen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<crate::message::Message>,
    /// Measured disk use of this build here, when CI measured it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
    /// The installed runtime: its size with models, who uses it, and what
    /// removing it would free.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_disk: Option<RuntimeInfo>,
}

/// `data@<group>`, with the group reduced to characters safe in a file name.
pub(crate) fn parked(group: &str) -> String {
    let safe: String = group
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("data@{safe}")
}

impl Engine {
    /// The versions a built-in service can switch to: every release in the
    /// catalog plus any other runtime of the package already installed.
    pub fn versions(&self, id: &str) -> Result<Vec<VersionChoice>> {
        let c = self.view(id)?.config;
        let recipe = recipes::find(&c.recipe).ok_or_else(|| msg!("switch_custom"))?;
        let group = recipes::data_compat(recipe, &c.version);
        let variant = self.preferred_variant(recipe, &c);
        let installed = self.installed_runtimes(&c.recipe);
        let catalog = recipe.catalog();
        let releases = catalog["releases"].as_array().cloned().unwrap_or_default();
        let mut list = Vec::new();
        let platform = recipes::platform_key(&hardware().os, &hardware().arch);
        let mut push = |version: &str, variant: &str, label: &str, available: bool| {
            let reference = runtimes::reference(&c.recipe, version, variant);
            if list.iter().any(|v: &VersionChoice| v.runtime == reference) {
                return;
            }
            let installed_here = installed
                .iter()
                .any(|(v, x)| reference == runtimes::reference(&c.recipe, v, x));
            list.push(VersionChoice {
                version: version.into(),
                variant: variant.into(),
                current: c.runtime.as_deref() == Some(reference.as_str()),
                previous: c.previous_runtime.as_deref() == Some(reference.as_str()),
                installed: installed_here,
                available,
                same_data: recipes::data_compat(recipe, version) == group,
                copies_data: self.would_copy_data(id, recipe, &group, version),
                older_data: recipes::copies_data(
                    recipe,
                    &recipes::data_compat(recipe, version),
                    &group,
                ),
                label: label.into(),
                unavailable: if installed_here {
                    None
                } else {
                    releases
                        .iter()
                        .find(|r| r["version"] == version)
                        .and_then(|r| recipes::release_requires(r, hardware()))
                },
                runtime: reference,
                bytes: releases
                    .iter()
                    .find(|r| r["version"] == version)
                    .and_then(|r| recipes::measured_size(r, &platform, Some(variant)))
                    .and_then(|s| recipes::size_bytes(&s)),
                on_disk: None,
            });
        };
        if let Some((_, version, variant)) = c.runtime.as_deref().and_then(runtimes::parse) {
            let label = releases
                .iter()
                .find(|r| r["version"] == version)
                .and_then(|r| r["label"].as_str())
                .unwrap_or(version);
            let available = releases.iter().any(|r| r["version"] == version);
            push(version, variant, label, available);
        }
        for r in &releases {
            let version = r["version"].as_str().unwrap_or_default();
            if let Some(variant) = variant {
                push(
                    version,
                    variant,
                    r["label"].as_str().unwrap_or(version),
                    true,
                );
            }
        }
        // The current release on every other build this machine can run
        // (e.g. CPU next to NVIDIA), so changing build is one switch.
        if let Some(r) = releases.iter().find(|r| r["version"] == c.version.as_str()) {
            for variant in recipe.variants() {
                push(
                    &c.version,
                    variant,
                    r["label"].as_str().unwrap_or(&c.version),
                    true,
                );
            }
        }
        for (version, variant) in &installed {
            let available = releases.iter().any(|x| x["version"] == version.as_str());
            push(version, variant, version, available);
        }
        let on_disk = self.runtimes()?;
        for v in &mut list {
            v.on_disk = on_disk.iter().find(|r| r.id == v.runtime).cloned();
        }
        Ok(list)
    }

    /// `(version, variant)` of each installed runtime of a package.
    fn installed_runtimes(&self, package: &str) -> Vec<(String, String)> {
        let dir = self.root.join("runtimes").join(package);
        let mut list: Vec<(String, String)> = fs::read_dir(dir)
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().join("env").is_dir() || e.path().join("files").is_dir())
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                let (version, variant) = name.rsplit_once('+')?;
                runtimes::parse(&runtimes::reference(package, version, variant))?;
                Some((version.to_owned(), variant.to_owned()))
            })
            .collect();
        list.sort();
        list
    }

    /// The variant a switch uses when none is named: the one the service has
    /// now if this machine still offers it, else the best one here.
    fn preferred_variant(&self, recipe: &dyn recipes::Recipe, c: &Config) -> Option<&'static str> {
        let offered = recipe.variants();
        c.runtime
            .as_deref()
            .and_then(runtimes::parse)
            .and_then(|(_, _, current)| offered.iter().copied().find(|v| *v == current))
            .or_else(|| recipe.variant())
    }

    /// Switch a built-in service to `target`, `<version>` or
    /// `<version>+<variant>`. Returns at once; the switch continues in the
    /// background and reports each step through the service's view
    /// (`switch`, `status`, `stage`).
    pub fn switch(&self, id: &str, target: &str) -> Result<View> {
        if self.closing.load(Ordering::SeqCst) {
            return Err(msg!("flint_quitting"));
        }
        let c = self.view(id)?.config;
        let recipe = recipes::find(&c.recipe).ok_or_else(|| msg!("switch_custom"))?;
        let (version, variant) = match target.split_once('+') {
            Some((version, variant)) => (version, Some(variant)),
            None => (target, None),
        };
        recipe.new_instance(version)?;
        if !self
            .installed_runtimes(&c.recipe)
            .iter()
            .any(|(v, _)| v == version)
        {
            if let Some(why) = recipes::release_blocked(recipe, version, hardware()) {
                return Err(why);
            }
        }
        let variant = match variant {
            Some(wanted) => {
                let offered = recipe.variants();
                let installed = self
                    .installed_runtimes(&c.recipe)
                    .iter()
                    .any(|(v, x)| v == version && x == wanted);
                offered
                    .iter()
                    .copied()
                    .find(|v| *v == wanted)
                    .or_else(|| {
                        installed
                            .then(|| VARIANTS.iter().copied().find(|v| *v == wanted))
                            .flatten()
                    })
                    .ok_or_else(|| {
                        msg!(
                            "variant_unavailable",
                            variant = wanted,
                            variants = offered.join(", ")
                        )
                    })?
            }
            None => self.preferred_variant(recipe, &c).ok_or_else(|| {
                msg!(
                    "package_no_variant",
                    variants = recipe.catalog()["variants"].to_string()
                )
            })?,
        };
        let to = runtimes::reference(&c.recipe, version, variant);
        if c.runtime.as_deref() == Some(to.as_str()) {
            return Err(msg!("switch_same_version", version = target));
        }
        if self.runtime_ops.lock().unwrap().contains(&to) {
            return Err(msg!("runtime_busy", runtime = &to));
        }
        let was_running;
        {
            let mut state = self.state();
            let e = state.get_mut(id).ok_or_else(|| msg!("service_not_found"))?;
            if e.removing || e.view.status == Status::Interrupted {
                return Err(msg!("stop_or_resolve_first"));
            }
            if e.view
                .switch
                .as_ref()
                .is_some_and(|s| s.state == SwitchState::Switching)
            {
                return Err(msg!("service_busy"));
            }
            was_running = matches!(
                e.view.status,
                Status::Running | Status::Unhealthy | Status::Starting
            );
            // Installing or stopping: let that finish first.
            if e.busy && !was_running {
                return Err(msg!("service_busy"));
            }
            e.view.switch = Some(Switch {
                from: c
                    .runtime
                    .clone()
                    .unwrap_or_else(|| runtimes::reference(&c.recipe, &c.version, variant)),
                to: to.clone(),
                state: SwitchState::Switching,
                verified: false,
                fresh_data: false,
                error: None,
            });
        }
        self.log(id, msg!("switch_started", from = &c.version, to = target));
        let engine = self.clone();
        let owned = id.to_owned();
        thread::spawn(move || engine.switch_worker(&owned, &to, was_running));
        self.view(id)
    }

    fn set_switch(&self, id: &str, f: impl FnOnce(&mut Switch)) {
        self.update(id, |e| {
            if let Some(s) = e.view.switch.as_mut() {
                f(s)
            }
        });
    }

    /// Wait until no operation holds the service, at most `limit`.
    fn wait_idle(&self, id: &str, limit: Duration) -> bool {
        let deadline = Instant::now() + limit;
        while Instant::now() < deadline {
            match self.state().get(id) {
                Some(e) if e.busy => {}
                Some(_) => return true,
                None => return false,
            }
            thread::sleep(Duration::from_millis(100));
        }
        false
    }

    /// Move the data folder between compatibility groups: park the current
    /// one as `data@<from>` and bring back `data@<to>` if an earlier switch
    /// parked it (otherwise the new version starts with an empty folder).
    /// Refuses a switch (or, without `target`, the available update) that
    /// copies the data for a one-way upgrade unless the caller says it told
    /// the person (`allow`): changes made after it don't carry back.
    pub fn confirm_data_copy(&self, id: &str, target: Option<&str>, allow: bool) -> Result<()> {
        if allow {
            return Ok(());
        }
        let c = self.view(id)?.config;
        let Some(recipe) = recipes::find(&c.recipe) else {
            return Ok(());
        };
        let version = match target {
            Some(t) => t.split_once('+').map_or(t, |(v, _)| v).to_owned(),
            None => {
                let mut asked = c.clone();
                asked.update_policy = UpdatePolicy::Notify;
                match updates::update_for(&asked) {
                    Some(u) => u.version,
                    None => return Ok(()),
                }
            }
        };
        let group = recipes::data_compat(recipe, &c.version);
        if self.would_copy_data(id, recipe, &group, &version) {
            return Err(msg!(
                "switch_copies_data",
                name = &c.name,
                version = &version,
                current = &c.version
            ));
        }
        Ok(())
    }

    /// Whether switching service `id` (data group `group`) to `version`
    /// copies its data: the target group upgrades this one and has no
    /// parked folder of its own yet.
    fn would_copy_data(
        &self,
        id: &str,
        recipe: &dyn recipes::Recipe,
        group: &str,
        version: &str,
    ) -> bool {
        let to = recipes::data_compat(recipe, version);
        let dir = self.instance_dir(id);
        recipes::copies_data(recipe, group, &to)
            && dir.join("data").exists()
            && !dir.join(parked(&to)).exists()
    }

    /// [`Self::swap_data`] for a group that upgrades `from`'s data one way:
    /// park the data folder as it is and give `to` a copy of it. Returns
    /// where the original was parked. On failure the original is back as
    /// `data` (or, if even that fails, the error says where it is) and no
    /// copy is left.
    fn copy_data(&self, id: &str, from: &str, to: &str) -> Result<PathBuf> {
        let dir = self.instance_dir(id);
        let data = dir.join("data");
        let mut kept = dir.join(parked(from));
        if kept.exists() {
            kept = dir.join(format!("{}-{}", parked(from), now()));
        }
        fs::rename(&data, &kept).map_err(err)?;
        let copied = copy_tree(&kept, &data);
        #[cfg(test)]
        let copied = match tests::FAIL_NEXT_COPY.swap(false, Ordering::SeqCst) {
            true => copied.and(Err(std::io::Error::other("simulated copy failure"))),
            false => copied,
        };
        if let Err(error) = copied {
            let _ = fs::remove_dir_all(&data);
            if let Err(restore) = fs::rename(&kept, &data) {
                return Err(msg!(
                    "switch_data_restore_failed",
                    path = kept.display().to_string(),
                    error = restore.to_string()
                ));
            }
            return Err(msg!(
                "switch_data_copy_failed",
                group = to,
                error = error.to_string()
            ));
        }
        Ok(kept)
    }

    /// Undoes [`Self::copy_data`]: the original goes back from `kept` and the
    /// copy, which may be half upgraded, is deleted, so the next try copies
    /// the original again. The copy is set aside before the original moves,
    /// so a failed step never touches the original.
    fn uncopy_data(&self, id: &str, kept: &Path) -> Result<()> {
        let dir = self.instance_dir(id);
        let data = dir.join("data");
        let discard = dir.join(format!("data-discard-{}", now()));
        if data.exists() {
            fs::rename(&data, &discard).map_err(err)?;
        }
        if let Err(error) = fs::rename(kept, &data) {
            // Put the copy back rather than leave no data folder.
            let _ = fs::rename(&discard, &data);
            return Err(err(error));
        }
        let _ = fs::remove_dir_all(&discard);
        Ok(())
    }

    fn swap_data(&self, id: &str, from: &str, to: &str) -> Result<()> {
        let dir = self.instance_dir(id);
        let data = dir.join("data");
        if data.exists() {
            let mut target = dir.join(parked(from));
            if target.exists() {
                // Never overwrite parked data: keep both.
                target = dir.join(format!("{}-{}", parked(from), now()));
            }
            fs::rename(&data, &target).map_err(err)?;
        }
        let back = dir.join(parked(to));
        if back.exists() {
            fs::rename(&back, &data).map_err(err)?;
        }
        Ok(())
    }

    /// The configuration `old` becomes on runtime `to`.
    fn retarget(&self, old: &Config, to: &str) -> Result<Config> {
        let recipe = recipes::find(&old.recipe).ok_or_else(|| msg!("switch_custom"))?;
        let (_, version, _) =
            runtimes::parse(to).ok_or_else(|| msg!("runtime_invalid", runtime = to))?;
        let fresh = recipe.new_instance(version)?;
        let mut c = old.clone();
        // Names from older Flint versions ended in the version ("Docling
        // Serve 1.42.0"); keep following it there. Any other name stays.
        if old.name == format!("{} {}", fresh.name, old.version) {
            c.name = format!("{} {version}", fresh.name);
        }
        c.version = version.into();
        c.runtime = Some(to.into());
        c.previous_runtime = old.runtime.clone();
        c.protocol = fresh.protocol;
        c.health_path = fresh.health_path;
        c.installed = false;
        c.models_ready = fresh.models_ready;
        recipe.refresh(&mut c);
        c.validate()?;
        Ok(c)
    }

    fn switch_worker(&self, id: &str, to: &str, was_running: bool) {
        if was_running {
            let _ = self.stop(id);
            if !self.wait_idle(id, Duration::from_secs(60)) {
                let error = msg!("switch_stop_timeout");
                self.log(id, &error);
                return self.set_switch(id, |s| {
                    s.state = SwitchState::Failed;
                    s.error = Some(error);
                });
            }
        }
        let (old, cancel) = match self.reserve(id, Status::Installing) {
            Ok(reserved) => reserved,
            Err(error) => {
                return self.set_switch(id, |s| {
                    s.state = SwitchState::Failed;
                    s.error = Some(error);
                })
            }
        };
        let new = match self.retarget(&old, to) {
            Ok(c) => c,
            Err(error) => {
                self.finish(id, Ok(()), false);
                return self.set_switch(id, |s| {
                    s.state = SwitchState::Failed;
                    s.error = Some(error);
                });
            }
        };
        let recipe = recipes::find(&new.recipe).expect("built-in");
        let from_group = recipes::data_compat(recipe, &old.version);
        let to_group = recipes::data_compat(recipe, &new.version);
        let fresh = from_group != to_group;
        let copies = self.would_copy_data(id, recipe, &from_group, &new.version);
        let mut undo = Undo {
            old: old.clone(),
            data: DataMove::None,
            from_group: from_group.clone(),
            to_group: to_group.clone(),
            restart: was_running,
        };

        // Repoint, then install what the new version needs.
        // What happened to the data folder so far: a rollback undoes exactly
        // that, never what was only planned.
        let mut moved = DataMove::None;
        let prepared = (|| {
            if copies {
                moved = DataMove::Copied(self.copy_data(id, &from_group, &to_group)?);
                self.log(
                    id,
                    msg!("switch_data_copied", group = &to_group, from = &from_group),
                );
            } else if fresh {
                self.swap_data(id, &from_group, &to_group)?;
                moved = DataMove::Swapped;
                self.log(id, msg!("switch_data_folder", group = &to_group));
            }
            self.set_switch(id, |s| s.fresh_data = fresh);
            self.update(id, |e| {
                e.view.config = new.clone();
                e.view.command_preview = recipe.command_preview(&new);
                e.view.update = updates::update_for(&new);
            });
            self.save()?;
            fs::create_dir_all(self.runtime_dir(&new)).map_err(err)?;
            self.install_inner(&new, &cancel)
        })();
        undo.data = moved;
        if let Err(reason) = prepared {
            let cancelled = cancel.load(Ordering::SeqCst);
            return self.roll_back(id, &new, undo, reason, cancelled);
        }
        let new = self.view(id).map(|v| v.config).unwrap_or(new);

        // Start it and wait for the health and API check.
        if let Err(reason) = recipe
            .ready_to_start(&new)
            .and_then(|()| self.port_free(&new))
        {
            if was_running {
                return self.roll_back(id, &new, undo, reason, false);
            }
            // It was stopped and cannot start yet (e.g. no model chosen):
            // switch without the check; it runs at the next start.
            self.finish(id, Ok(()), false);
            self.log(
                id,
                msg!("switch_complete_unverified", version = &new.version),
            );
            return self.set_switch(id, |s| s.state = SwitchState::Switched);
        }
        self.update(id, |e| {
            e.view.status = Status::Starting;
            e.view.stage = None;
        });
        let verifying = Arc::new(AtomicBool::new(true));
        let (tx, rx) = mpsc::channel();
        {
            let engine = self.clone();
            let c = new.clone();
            let cancel = cancel.clone();
            let verifying = verifying.clone();
            thread::spawn(move || {
                let mut ready = false;
                let result = engine.run(&c, &cancel, &mut ready);
                if verifying.swap(false, Ordering::SeqCst) {
                    // Still being checked: the switch decides what happens.
                    let _ = tx.send(result);
                    return;
                }
                engine.supervise(&c, &cancel, result, ready);
            });
        }
        loop {
            if let Ok(result) = rx.recv_timeout(Duration::from_millis(200)) {
                // The new version exited before it passed its check.
                let cancelled = cancel.load(Ordering::SeqCst);
                let reason = result.err().unwrap_or_else(|| msg!("task_cancelled"));
                return self.roll_back(id, &new, undo, reason, cancelled);
            }
            let running = self.view(id).is_ok_and(|v| v.status == Status::Running);
            if running && verifying.swap(false, Ordering::SeqCst) {
                break;
            }
        }
        self.log(id, msg!("switch_complete", version = &new.version));
        self.set_switch(id, |s| {
            s.state = SwitchState::Switched;
            s.verified = true;
        });
        if !was_running {
            // It was stopped before the switch; leave it stopped.
            let _ = self.stop(id);
        }
    }

    /// Put the old version back after a failed switch. The service is still
    /// reserved by the switch.
    fn roll_back(&self, id: &str, new: &Config, undo: Undo, reason: Message, cancelled: bool) {
        self.log(id, &reason);
        let _ = fs::remove_file(self.instance_dir(id).join("active.json"));
        let mut problems = Vec::new();
        let undone = match &undo.data {
            DataMove::None => Ok(()),
            DataMove::Swapped => self.swap_data(id, &undo.to_group, &undo.from_group),
            DataMove::Copied(kept) => self.uncopy_data(id, kept),
        };
        if let Err(error) = undone {
            problems.push(error);
        }
        let old = undo.old;
        let recipe = recipes::find(&old.recipe).expect("built-in");
        self.update(id, |e| {
            e.view.config = old.clone();
            e.view.command_preview = recipe.command_preview(&old);
            e.view.update = updates::update_for(&old);
            e.view.pid = None;
            e.view.started_at = None;
        });
        if let Err(error) = self.save() {
            problems.push(error);
        }
        let error = if cancelled {
            msg!("switch_cancelled", version = &new.version)
        } else {
            msg!(
                "switch_rolled_back",
                version = &new.version,
                reason = &reason
            )
        };
        self.log(id, &error);
        if let Some(problem) = problems.into_iter().next() {
            self.finish(id, Err(problem.clone()), false);
            return self.set_switch(id, |s| {
                s.state = SwitchState::Failed;
                s.error = Some(msg!(
                    "switch_restore_failed",
                    reason = &reason,
                    error = &problem
                ));
            });
        }
        let cancel = self.state().get(id).map(|e| e.cancel.clone());
        let restart = undo.restart && !cancelled && old.installed;
        match (restart, cancel) {
            (true, Some(cancel)) if self.port_free(&old).is_ok() => {
                self.update(id, |e| {
                    e.view.status = Status::Starting;
                    e.view.stage = None;
                    e.view.error = None;
                });
                self.launch(old, cancel);
            }
            _ => {
                self.finish(id, Ok(()), false);
                self.update(id, |e| e.view.error = Some(error.clone()));
            }
        }
        self.set_switch(id, |s| {
            s.state = SwitchState::RolledBack;
            s.verified = false;
            s.error = Some(error);
        });
    }
}

/// What a rollback needs to restore.
/// What a switch has done to the data folder, for its rollback.
enum DataMove {
    None,
    /// Parked for another group (see [`Engine::swap_data`]).
    Swapped,
    /// The new group got a copy; the original is parked here
    /// (see [`Engine::copy_data`]).
    Copied(PathBuf),
}

struct Undo {
    old: Config,
    data: DataMove,
    from_group: String,
    to_group: String,
    restart: bool,
}

/// Copies a folder and everything in it (files, folders, symlinks as links).
fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_tree(&src, &dst)?;
        } else if kind.is_symlink() {
            let target = fs::read_link(&src)?;
            #[cfg(unix)]
            std::os::unix::fs::symlink(&target, &dst)?;
            #[cfg(windows)]
            {
                if src.is_dir() {
                    std::os::windows::fs::symlink_dir(&target, &dst)?;
                } else {
                    std::os::windows::fs::symlink_file(&target, &dst)?;
                }
            }
        } else {
            fs::copy(&src, &dst)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::recipes::Recipe;

    /// Makes the next [`Engine::copy_data`] fail after copying (a full disk).
    pub(crate) static FAIL_NEXT_COPY: AtomicBool = AtomicBool::new(false);

    /// Bumping this makes every fixture runtime look outdated.
    pub(crate) static LOCK_EPOCH: std::sync::atomic::AtomicU32 =
        std::sync::atomic::AtomicU32::new(0);

    /// A recipe whose releases run the lifecycle fixture: 1 and 2 share data,
    /// 3 has its own, 4 crashes at start.
    struct Fixture {
        id: &'static str,
        catalog: &'static str,
    }
    const SWITCHY: Fixture = Fixture {
        id: "switchy",
        catalog: CATALOG,
    };
    /// 1 runs in the default group; 5 and 6 upgrade its data one way
    /// (`upgradesDataFrom`, as `dataUpgrades` in a recipe puts it), and 6
    /// crashes at start.
    const UPGRADY: Fixture = Fixture {
        id: "upgrady",
        catalog: r#"{"id":"upgrady","name":"Upgrady","variants":["cpu"],
        "releases":[{"version":"1","label":"1"},
        {"version":"5","label":"5","dataCompat":"v5","upgradesDataFrom":["default"]},
        {"version":"6","label":"6","dataCompat":"v5","upgradesDataFrom":["default"]}]}"#,
    };
    const CATALOG: &str = r#"{"id":"switchy","name":"Switchy","variants":["cpu"],
        "releases":[{"version":"1","label":"1"},{"version":"2","label":"2","change":"patch"},
        {"version":"3","label":"3","dataCompat":"v3","change":"breaking","notes":"New API"},
        {"version":"4","label":"4","dataCompat":"v3","change":"patch"}]}"#;
    impl Recipe for Fixture {
        fn id(&self) -> &'static str {
            self.id
        }
        fn variant(&self) -> Option<&'static str> {
            Some("cpu")
        }
        fn catalog(&self) -> Value {
            serde_json::from_str(self.catalog).unwrap()
        }
        fn new_instance(&self, version: &str) -> Result<Config> {
            let known = self.catalog()["releases"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["version"] == version);
            if !known {
                return Err(msg!("release_not_adapted"));
            }
            let mut c = Config::mineru();
            c.recipe = self.id.into();
            c.id = self.id.into();
            c.version = version.into();
            c.name = "Switchy".into();
            c.health_path = "/health".into();
            c.tier = String::new();
            c.model_source = String::new();
            c.models_ready = true;
            Ok(c)
        }
        fn validate(&self, c: &Config) -> Result<()> {
            self.new_instance(&c.version).map(|_| ())
        }
        fn command_preview(&self, c: &Config) -> String {
            format!("fixture {}", c.version)
        }
        fn env(&self, _: &Engine, _: &Config, _: &mut Command) {}
        fn install(&self, engine: &Engine, c: &Config, cancel: &AtomicBool) -> Result<()> {
            self.install_runtime(engine, c, cancel)?;
            engine.update(&c.id, |e| e.view.config.installed = true);
            engine.save()
        }
        fn install_runtime(&self, engine: &Engine, c: &Config, _: &AtomicBool) -> Result<()> {
            let files = engine.runtime_dir(c).join("files");
            fs::create_dir_all(&files).map_err(err)?;
            fs::write(files.join("version"), &c.version).map_err(err)?;
            engine.log(&c.id, "installed");
            Ok(())
        }
        fn lock_digest(&self, version: &str, _: &str) -> Option<String> {
            Some(format!(
                "lock-{version}-{}",
                LOCK_EPOCH.load(Ordering::SeqCst)
            ))
        }
        fn ready_to_start(&self, _: &Config) -> Result<()> {
            Ok(())
        }
        fn before_start(&self, _: &Engine, _: &Config, _: &AtomicBool) -> Result<()> {
            Ok(())
        }
        fn command(&self, engine: &Engine, c: &Config) -> Command {
            let python = std::env::var("FLINT_TEST_PYTHON")
                .unwrap_or_else(|_| if cfg!(windows) { "python" } else { "python3" }.into());
            let fixture =
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/service.py");
            let mut cmd = Command::new(python);
            cmd.arg(fixture)
                .args(["--port", &c.port.to_string(), "--mode"])
                .arg(if c.version == "4" || c.version == "6" {
                    "crash"
                } else {
                    "http"
                })
                .current_dir(engine.instance_dir(&c.id));
            cmd
        }
        fn verify_api(
            &self,
            _: &Config,
            _: &reqwest::blocking::Client,
            _: &str,
            _: reqwest::blocking::Response,
        ) -> Result<()> {
            Ok(())
        }
        fn managed_paths(&self, engine: &Engine, c: &Config) -> Vec<(&'static str, PathBuf)> {
            vec![
                ("environment", engine.runtime_dir(c)),
                (
                    "models",
                    engine
                        .root
                        .join(format!("models/{}-{}", self.id, c.version)),
                ),
            ]
        }
    }

    /// Register the fixture once, and run these tests one at a time: they
    /// share the fixture's default port.
    fn register() -> std::sync::MutexGuard<'static, ()> {
        static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut list = recipes::TEST_RECIPES.lock().unwrap();
        for fixture in [&SWITCHY, &UPGRADY] {
            if !list.iter().any(|r| r.id() == fixture.id) {
                list.push(fixture);
            }
        }
        guard
    }

    fn settle(engine: &Engine, id: &str) -> View {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let v = engine.view(id).unwrap();
            let switching = v
                .switch
                .as_ref()
                .is_some_and(|s| s.state == SwitchState::Switching);
            let busy = engine.state()[id].busy;
            let settled =
                !switching && (!busy || matches!(v.status, Status::Running | Status::Unhealthy));
            if settled {
                return v;
            }
            assert!(Instant::now() < deadline, "switch did not settle: {v:?}");
            thread::sleep(Duration::from_millis(100));
        }
    }

    impl Engine {
        fn runtimes_of(&self, package: &str) -> Vec<RuntimeInfo> {
            let mut seen = std::collections::BTreeSet::new();
            self.runtimes()
                .unwrap()
                .into_iter()
                .filter(|r| r.package == package && seen.insert(r.id.clone()))
                .collect()
        }
    }

    fn wait_status(engine: &Engine, id: &str, status: Status) {
        let deadline = Instant::now() + Duration::from_secs(30);
        while engine.view(id).unwrap().status != status {
            assert!(Instant::now() < deadline, "{:?}", engine.view(id).unwrap());
            thread::sleep(Duration::from_millis(100));
        }
    }

    #[test]
    fn a_one_way_upgrade_works_on_a_copy_and_needs_consent() {
        let _serial = register();
        let root = tempfile::tempdir().unwrap();
        let engine = Engine::new(root.path().to_path_buf(), root.path().join("no-uv")).unwrap();
        let id = engine.add_release("upgrady", "1").unwrap();
        engine.install(&id).unwrap();
        assert!(engine.wait_idle(&id, Duration::from_secs(30)));
        let dir = engine.instance_dir(&id);
        let data = dir.join("data");
        fs::create_dir_all(data.join("db")).unwrap();
        fs::write(data.join("db/chats"), "before").unwrap();

        // The way there copies the data; the update says so and needs consent.
        let find = |v: &str| {
            engine
                .versions(&id)
                .unwrap()
                .into_iter()
                .find(|c| c.version == v)
                .unwrap()
        };
        assert!(find("5").copies_data && !find("5").same_data && !find("5").older_data);
        assert!(engine.view(&id).unwrap().update.unwrap().copies_data);
        for target in [Some("5"), Some("5+cpu"), None] {
            assert_eq!(
                engine
                    .confirm_data_copy(&id, target, false)
                    .unwrap_err()
                    .code(),
                "switch_copies_data"
            );
        }
        engine.confirm_data_copy(&id, Some("5"), true).unwrap();
        // Auto-patch never applies it.
        engine
            .set_update_policy(&id, UpdatePolicy::AutoPatch)
            .unwrap();
        assert!(engine.apply_auto_updates().is_empty());

        // 1 -> 6 crashes: the original comes back and the copy is gone.
        engine.start(&id).unwrap();
        wait_status(&engine, &id, Status::Running);
        engine.switch(&id, "6").unwrap();
        let v = settle(&engine, &id);
        assert_eq!(
            v.switch.as_ref().unwrap().state,
            SwitchState::RolledBack,
            "{v:?}"
        );
        assert_eq!(fs::read_to_string(data.join("db/chats")).unwrap(), "before");
        assert!(!dir.join("data@v5").exists() && !dir.join("data@default").exists());
        wait_status(&engine, &id, Status::Running);

        // 1 -> 5: works on a copy; the original is parked untouched.
        engine.switch(&id, "5").unwrap();
        let v = settle(&engine, &id);
        let s = v.switch.unwrap();
        assert_eq!((s.state, s.fresh_data), (SwitchState::Switched, true));
        assert_eq!(fs::read_to_string(data.join("db/chats")).unwrap(), "before");
        fs::write(data.join("db/chats"), "upgraded").unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("data@default/db/chats")).unwrap(),
            "before"
        );
        // The way back goes to the data as it was, without asking.
        assert!(find("1").older_data && !find("1").copies_data);
        engine.confirm_data_copy(&id, Some("1"), false).unwrap();
        engine.switch(&id, "1").unwrap();
        settle(&engine, &id);
        assert_eq!(fs::read_to_string(data.join("db/chats")).unwrap(), "before");
        // Going forward again finds 5's own data: no second copy, no question.
        assert!(!find("5").copies_data);
        engine.confirm_data_copy(&id, Some("5"), false).unwrap();
        engine.switch(&id, "5").unwrap();
        settle(&engine, &id);
        assert_eq!(
            fs::read_to_string(data.join("db/chats")).unwrap(),
            "upgraded"
        );
        engine.shutdown();
    }

    #[test]
    fn a_failed_copy_leaves_the_original_where_it_was() {
        let _serial = register();
        let root = tempfile::tempdir().unwrap();
        let engine = Engine::new(root.path().to_path_buf(), root.path().join("no-uv")).unwrap();
        let id = engine.add_release("upgrady", "1").unwrap();
        engine.install(&id).unwrap();
        assert!(engine.wait_idle(&id, Duration::from_secs(30)));
        let dir = engine.instance_dir(&id);
        let data = dir.join("data");
        fs::create_dir_all(data.join("db")).unwrap();
        fs::write(data.join("db/chats"), "before").unwrap();
        engine.start(&id).unwrap();
        wait_status(&engine, &id, Status::Running);
        let folders = || {
            let mut names: Vec<String> = fs::read_dir(&dir)
                .unwrap()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.starts_with("data"))
                .collect();
            names.sort();
            names
        };

        // The copy fails part way: the switch rolls back, and the original
        // is the data folder again, untouched, with nothing else left over.
        FAIL_NEXT_COPY.store(true, Ordering::SeqCst);
        engine.switch(&id, "5").unwrap();
        let v = settle(&engine, &id);
        let s = v.switch.clone().unwrap();
        assert_eq!(s.state, SwitchState::RolledBack, "{v:?}");
        assert!(
            format!("{:?}", s.error).contains("switch_data_copy_failed"),
            "{s:?}"
        );
        assert_eq!(fs::read_to_string(data.join("db/chats")).unwrap(), "before");
        assert_eq!(folders(), ["data"]);
        wait_status(&engine, &id, Status::Running);
        assert_eq!(engine.view(&id).unwrap().config.version, "1");

        // A later try copies again and works.
        engine.switch(&id, "5").unwrap();
        let v = settle(&engine, &id);
        assert_eq!(v.switch.unwrap().state, SwitchState::Switched);
        assert_eq!(folders(), ["data", "data@default"]);
        assert_eq!(fs::read_to_string(data.join("db/chats")).unwrap(), "before");
        engine.shutdown();
    }

    #[test]
    fn a_rollback_restores_the_original_even_beside_older_parked_data() {
        let _serial = register();
        let root = tempfile::tempdir().unwrap();
        let engine = Engine::new(root.path().to_path_buf(), root.path().join("no-uv")).unwrap();
        let id = engine.add_release("upgrady", "1").unwrap();
        engine.install(&id).unwrap();
        assert!(engine.wait_idle(&id, Duration::from_secs(30)));
        let dir = engine.instance_dir(&id);
        let data = dir.join("data");
        fs::create_dir_all(&data).unwrap();
        fs::write(data.join("chats"), "current").unwrap();
        // An older folder already parked under the name the original would get.
        fs::create_dir_all(dir.join("data@default")).unwrap();
        fs::write(dir.join("data@default/chats"), "older").unwrap();
        engine.start(&id).unwrap();
        wait_status(&engine, &id, Status::Running);

        // 6 crashes: the rollback must bring back the current data, not the older folder.
        engine.switch(&id, "6").unwrap();
        let v = settle(&engine, &id);
        assert_eq!(
            v.switch.as_ref().unwrap().state,
            SwitchState::RolledBack,
            "{v:?}"
        );
        assert_eq!(fs::read_to_string(data.join("chats")).unwrap(), "current");
        assert_eq!(
            fs::read_to_string(dir.join("data@default/chats")).unwrap(),
            "older"
        );
        let left: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("data"))
            .collect();
        assert_eq!(left.len(), 2, "{left:?}");
        engine.shutdown();
    }

    #[test]
    fn switching_keeps_the_service_and_rolls_back_on_failure() {
        let _serial = register();
        let root = tempfile::tempdir().unwrap();
        let engine = Engine::new(root.path().to_path_buf(), root.path().join("no-uv")).unwrap();
        let id = engine.add_release("switchy", "1").unwrap();
        let port = engine.view(&id).unwrap().config.port;
        engine.install(&id).unwrap();
        assert!(engine.wait_idle(&id, Duration::from_secs(30)));
        let data = engine.instance_dir(&id).join("data");
        fs::create_dir_all(&data).unwrap();
        fs::write(data.join("note"), "from 1").unwrap();
        engine.start(&id).unwrap();
        wait_status(&engine, &id, Status::Running);

        // 1 -> 2: same data group, verified, still running.
        engine.switch(&id, "2").unwrap();
        let v = settle(&engine, &id);
        let s = v.switch.clone().unwrap();
        assert_eq!(s.state, SwitchState::Switched, "{v:?}");
        assert!(s.verified && !s.fresh_data);
        assert_eq!(v.status, Status::Running);
        assert_eq!(
            (v.config.id.as_str(), v.config.port, v.config.name.as_str()),
            (id.as_str(), port, "Switchy")
        );
        // A name from an older Flint that ended in the version follows it.
        let mut legacy = v.config.clone();
        legacy.name = "Switchy 2".into();
        assert_eq!(
            engine.retarget(&legacy, "switchy/3+cpu").unwrap().name,
            "Switchy 3"
        );
        legacy.name = "My search".into();
        assert_eq!(
            engine.retarget(&legacy, "switchy/3+cpu").unwrap().name,
            "My search"
        );
        assert_eq!(v.config.runtime.as_deref(), Some("switchy/2+cpu"));
        assert_eq!(v.config.previous_runtime.as_deref(), Some("switchy/1+cpu"));
        assert_eq!(fs::read_to_string(data.join("note")).unwrap(), "from 1");
        // The old runtime stays installed.
        assert!(engine
            .runtime_dir(&{
                let mut c = v.config.clone();
                c.runtime = Some("switchy/1+cpu".into());
                c
            })
            .join("files/version")
            .exists());
        assert_eq!(
            engine.switch(&id, "2").unwrap_err().code(),
            "switch_same_version"
        );

        // 2 -> 4: crashes at start, so it goes back to 2 and runs again.
        engine.switch(&id, "4").unwrap();
        let v = settle(&engine, &id);
        let s = v.switch.clone().unwrap();
        assert_eq!(s.state, SwitchState::RolledBack, "{v:?}");
        assert_eq!(s.error.as_ref().unwrap().code(), "switch_rolled_back");
        assert_eq!(v.config.runtime.as_deref(), Some("switchy/2+cpu"));
        wait_status(&engine, &id, Status::Running);
        // Its data came back where it was.
        assert_eq!(fs::read_to_string(data.join("note")).unwrap(), "from 1");

        // Stopped 2 -> 3: another data group gets a fresh folder, the old one
        // is parked, and the service stays stopped.
        engine.stop(&id).unwrap();
        wait_status(&engine, &id, Status::Stopped);
        engine.switch(&id, "3").unwrap();
        let v = settle(&engine, &id);
        let s = v.switch.clone().unwrap();
        assert_eq!(
            (s.state, s.verified, s.fresh_data),
            (SwitchState::Switched, true, true)
        );
        wait_status(&engine, &id, Status::Stopped);
        assert!(!data.join("note").exists());
        assert_eq!(
            fs::read_to_string(engine.instance_dir(&id).join("data@default/note")).unwrap(),
            "from 1"
        );
        // A new service of the version this one left gets its own ID.
        let alongside = engine.add_release("switchy", "1").unwrap();
        assert_eq!(alongside, format!("{id}-2"));
        assert_eq!(engine.view(&alongside).unwrap().config.name, "Switchy 2");
        assert_ne!(engine.view(&alongside).unwrap().config.port, port);
        // Switching back restores it.
        engine.switch(&id, "1").unwrap();
        let v = settle(&engine, &id);
        assert_eq!(v.switch.unwrap().state, SwitchState::Switched);
        assert_eq!(fs::read_to_string(data.join("note")).unwrap(), "from 1");
        assert_eq!(v.config.previous_runtime.as_deref(), Some("switchy/3+cpu"));

        let choices = engine.versions(&id).unwrap();
        let find = |v: &str| choices.iter().find(|c| c.version == v).unwrap();
        assert!(find("1").current && find("1").installed);
        assert!(find("3").previous && !find("3").same_data && find("2").same_data);
        assert_eq!(
            engine.switch(&id, "9").unwrap_err().code(),
            "release_not_adapted"
        );
        assert_eq!(
            engine.switch(&id, "2+rocm").unwrap_err().code(),
            "variant_unavailable"
        );
        engine.shutdown();
    }

    #[test]
    fn runtimes_install_update_repair_and_remove_only_when_unused() {
        let _serial = register();
        let root = tempfile::tempdir().unwrap();
        let engine = Engine::new(root.path().to_path_buf(), root.path().join("no-uv")).unwrap();
        let id = engine.add_release("switchy", "1").unwrap();
        engine.install(&id).unwrap();
        assert!(engine.wait_idle(&id, Duration::from_secs(30)));
        let one = "switchy/1+cpu";

        let two = engine.runtime_get("switchy/2").unwrap();
        assert_eq!(two.id, "switchy/2+cpu");
        assert!(two.installed && two.services.is_empty());
        assert_eq!(two.up_to_date, Some(true));
        // Runtime operations log inside the runtime, not as a service.
        assert!(root
            .path()
            .join("runtimes/switchy/2+cpu/flint/service.log")
            .exists());
        assert!(!root.path().join("instances/@switchy").exists());

        assert_eq!(
            engine.runtime_remove(one, false, false).unwrap_err().code(),
            "runtime_in_use"
        );
        engine.start(&id).unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        while engine.view(&id).unwrap().status != Status::Running {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(
            engine.runtime_repair(one).unwrap_err().code(),
            "runtime_in_use_running"
        );
        engine.stop(&id).unwrap();
        assert!(engine.wait_idle(&id, Duration::from_secs(30)));

        // A newer lock makes both outdated; update refreshes them.
        LOCK_EPOCH.fetch_add(1, Ordering::SeqCst);
        let list = engine.runtimes_of("switchy");
        assert!(list.iter().all(|r| r.up_to_date == Some(false)), "{list:?}");
        let updated = engine.runtime_update(None).unwrap();
        assert_eq!(updated.len(), 2);
        assert!(engine
            .runtimes_of("switchy")
            .iter()
            .all(|r| r.up_to_date == Some(true)));
        assert!(engine.runtime_update(None).unwrap().is_empty());

        // Repair reinstalls from scratch.
        let file = root.path().join("runtimes/switchy/2+cpu/files/version");
        fs::write(&file, "broken").unwrap();
        engine.runtime_repair("switchy/2+cpu").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "2");

        // A busy runtime blocks starting its services.
        engine.runtime_ops.lock().unwrap().insert(one.into());
        assert_eq!(engine.start(&id).unwrap_err().code(), "runtime_busy");
        engine.runtime_ops.lock().unwrap().remove(one);

        let removed = engine.runtime_remove_unused().unwrap();
        assert_eq!(removed.removed, vec!["switchy/2+cpu".to_owned()]);
        assert!(removed.freed_bytes > 0);
        assert!(!root.path().join("runtimes/switchy/2+cpu").exists());
        assert!(root.path().join("runtimes/switchy/1+cpu").exists());
        assert_eq!(
            engine
                .runtime_remove("switchy/9+cpu", false, false)
                .unwrap_err()
                .code(),
            "release_not_adapted"
        );
        engine.shutdown();
    }

    #[test]
    fn a_version_kept_for_switch_back_is_removed_with_its_models_and_asked_for_data() {
        let _serial = register();
        let root = tempfile::tempdir().unwrap();
        let engine = Engine::new(root.path().to_path_buf(), root.path().join("no-uv")).unwrap();
        let id = engine.add_release("switchy", "1").unwrap();
        engine.install(&id).unwrap();
        assert!(engine.wait_idle(&id, Duration::from_secs(30)));
        let models = root.path().join("models/switchy-1");
        fs::create_dir_all(&models).unwrap();
        fs::write(models.join("weights"), vec![0u8; 4096]).unwrap();
        fs::create_dir_all(engine.instance_dir(&id).join("data")).unwrap();
        fs::write(engine.instance_dir(&id).join("data/note"), "from 1").unwrap();
        // Stopped 1 -> 3 (another data format): 1 is kept for Switch back.
        engine.switch(&id, "3").unwrap();
        let v = settle(&engine, &id);
        assert_eq!(v.switch.unwrap().state, SwitchState::Switched);
        let parked = engine.instance_dir(&id).join("data@default");
        assert!(parked.join("note").exists());

        let info = engine.runtime_info("switchy/1+cpu").unwrap();
        assert_eq!(info.state, "switchBack");
        assert_eq!(info.previous_for, vec![id.clone()]);
        assert!(info.services.is_empty());
        assert_eq!(info.models.as_ref().unwrap().bytes, 4096);
        assert_eq!(info.total_bytes, info.size_bytes + 4096);
        assert_eq!(info.parked.len(), 1);
        assert_eq!(engine.runtime_info("switchy/3+cpu").unwrap().state, "inUse");
        assert_eq!(
            engine
                .runtime_remove("switchy/3+cpu", false, false)
                .unwrap_err()
                .code(),
            "runtime_in_use"
        );

        // Without `data`, the parked folder stays.
        let removed = engine
            .runtime_remove("switchy/1+cpu", false, false)
            .unwrap();
        assert!(removed.freed_bytes >= info.total_bytes);
        assert!(!models.exists() && !root.path().join("runtimes/switchy/1+cpu").exists());
        assert!(parked.exists());
        // Switch back still offers it, as a download.
        let back = engine.versions(&id).unwrap();
        let one = back.iter().find(|c| c.version == "1").unwrap();
        assert!(one.previous && !one.installed);

        // Another build that reads the parked format owns it now.
        let two = engine.runtime_get("switchy/2").unwrap();
        assert_eq!(two.state, "unused");
        assert_eq!(
            engine.runtime_info("switchy/2+cpu").unwrap().parked.len(),
            1
        );
        engine.runtime_remove("switchy/2+cpu", true, false).unwrap();
        assert!(!parked.exists());
        assert!(engine.instance_dir(&id).join("data").exists());

        // An old version that is its own (stopped) service goes in one step;
        // a running one has to stop first.
        let old = engine.add_release("switchy", "2").unwrap();
        engine.install(&old).unwrap();
        assert!(engine.wait_idle(&old, Duration::from_secs(30)));
        assert_eq!(
            engine
                .runtime_remove("switchy/2+cpu", false, false)
                .unwrap_err()
                .code(),
            "runtime_in_use"
        );
        engine.start(&old).unwrap();
        wait_status(&engine, &old, Status::Running);
        assert_eq!(
            engine
                .runtime_remove("switchy/2+cpu", true, true)
                .unwrap_err()
                .code(),
            "runtime_in_use_running"
        );
        engine.stop(&old).unwrap();
        wait_status(&engine, &old, Status::Stopped);
        let done = engine.runtime_remove("switchy/2+cpu", true, true).unwrap();
        assert_eq!(done.services, vec![old.clone()]);
        assert!(engine.view(&old).is_err());
        assert!(!engine.instance_dir(&old).exists());
        assert!(!root.path().join("runtimes/switchy/2+cpu").exists());
        engine.shutdown();
    }

    #[test]
    fn updates_are_switches_and_auto_patch_rolls_back_too() {
        let _serial = register();
        let root = tempfile::tempdir().unwrap();
        let engine = Engine::new(root.path().to_path_buf(), root.path().join("no-uv")).unwrap();
        let id = engine.add_release("switchy", "1").unwrap();
        let u = engine.view(&id).unwrap().update.unwrap();
        assert_eq!((u.version.as_str(), u.change), ("4", Change::Breaking));
        assert_eq!(u.releases.len(), 3);
        assert_eq!(
            engine.apply_update(&id, false).unwrap_err().code(),
            "update_breaking"
        );
        // Notify never changes anything by itself.
        assert!(engine.apply_auto_updates().is_empty());

        let three = engine.add_release("switchy", "3").unwrap();
        engine.install(&three).unwrap();
        assert!(engine.wait_idle(&three, Duration::from_secs(30)));
        engine
            .set_update_policy(&three, UpdatePolicy::AutoPatch)
            .unwrap();
        assert_eq!(
            engine.view(&three).unwrap().update.unwrap().change,
            Change::Patch
        );
        // 4 crashes, so the automatic update rolls back to 3.
        let done = engine.apply_auto_updates();
        assert_eq!(done.len(), 1);
        let v = done[0].1.clone().unwrap();
        assert_eq!(v.switch.unwrap().state, SwitchState::RolledBack);
        assert_eq!(v.config.version, "3");
        assert_eq!(v.status, Status::Stopped);
        // Off hides the update; the policy persists.
        engine.set_update_policy(&three, UpdatePolicy::Off).unwrap();
        assert!(engine.view(&three).unwrap().update.is_none());
        assert!(engine.updates().iter().all(|v| v.config.id != three));
        let saved = fs::read_to_string(root.path().join("services.json")).unwrap();
        assert!(saved.contains("\"updatePolicy\": \"off\""), "{saved}");
        engine.shutdown();
    }
}
