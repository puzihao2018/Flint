//! Release updates for built-in services.
//!
//! A newer release of a service's package is an update. Each release says
//! how it differs from the one before (`change` in the catalog: patch, minor
//! or breaking) and carries release notes. A service's update policy decides
//! what happens: `notify` (the default) shows "Update available", `auto-patch`
//! also applies updates made only of patches when Flint starts, `off` hides
//! them. Applying an update is a version switch, so it rolls back the same way.
//!
//! Releases come from a [`ReleaseSource`]. Today that is the catalog built
//! into this Flint, so new releases arrive with Flint updates; a remote index
//! can implement the same trait later without touching the rest.
use super::*;

/// How a release differs from the one before it, in increasing weight.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Change {
    Patch,
    Minor,
    /// Clients may need changes, e.g. MinerU 4.0 Jobs API to 4.1 Tasks API.
    Breaking,
}

/// What a service does about new releases.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UpdatePolicy {
    /// Show "Update available"; never change anything by itself.
    #[default]
    Notify,
    /// Also apply updates made only of patch releases when Flint starts.
    AutoPatch,
    /// Show nothing.
    Off,
}
impl UpdatePolicy {
    pub(crate) fn is_default(&self) -> bool {
        *self == Self::Notify
    }
}

/// One release between the current version and the update.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseNote {
    pub version: String,
    pub change: Change,
    pub notes: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api: Option<String>,
}

/// An update available to a service, in its view (`update`).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    /// The newest release.
    pub version: String,
    /// The heaviest change on the way there.
    pub change: Change,
    /// Every release on the way, oldest first.
    pub releases: Vec<ReleaseNote>,
    /// The newest release upgrades a copy of the data one way (`dataUpgrades`
    /// in the recipe): the current version keeps the original, and changes
    /// made after updating don't carry back. Never applied automatically.
    pub copies_data: bool,
}

/// Where Flint learns about releases.
pub(crate) trait ReleaseSource: Sync {
    /// A package's releases, oldest first, as catalog JSON objects.
    fn releases(&self, recipe: &dyn recipes::Recipe) -> Vec<Value>;
}

/// The catalog built into this Flint.
struct Bundled;
impl ReleaseSource for Bundled {
    fn releases(&self, recipe: &dyn recipes::Recipe) -> Vec<Value> {
        // Never offer an update this machine can't run (a release that needs a newer OS).
        recipe.catalog()["releases"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|r| recipes::release_requires(r, crate::engine::hardware()).is_none())
            .collect()
    }
}

pub(crate) fn source() -> &'static dyn ReleaseSource {
    &Bundled
}

/// The update available to this configuration under its policy, if any.
pub(crate) fn update_for(c: &Config) -> Option<UpdateInfo> {
    if c.update_policy == UpdatePolicy::Off {
        return None;
    }
    let recipe = recipes::find(&c.recipe)?;
    let releases = source().releases(recipe);
    let at = releases.iter().position(|r| r["version"] == c.version)?;
    let newer: Vec<ReleaseNote> = releases[at + 1..]
        .iter()
        .filter_map(|r| {
            Some(ReleaseNote {
                version: r["version"].as_str()?.to_owned(),
                // A release that does not say is treated as a minor change.
                change: serde_json::from_value(r["change"].clone()).unwrap_or(Change::Minor),
                notes: r["notes"].as_str().unwrap_or_default().to_owned(),
                api: r["api"].as_str().map(str::to_owned),
            })
        })
        .collect();
    let last = newer.last()?;
    let copies_data = recipes::copies_data(
        recipe,
        &recipes::data_compat(recipe, &c.version),
        &recipes::data_compat(recipe, &last.version),
    );
    Some(UpdateInfo {
        version: last.version.clone(),
        change: newer.iter().map(|r| r.change).max()?,
        releases: newer,
        copies_data,
    })
}

impl Engine {
    /// Choose what a service does about new releases. Like auto-start, this
    /// may change while it runs.
    pub fn set_update_policy(&self, id: &str, policy: UpdatePolicy) -> Result<View> {
        let mut inner = self.state();
        let e = inner.get_mut(id).ok_or_else(|| msg!("service_not_found"))?;
        if recipes::find(&e.view.config.recipe).is_none() {
            return Err(msg!("switch_custom"));
        }
        let before = e.view.config.update_policy;
        e.view.config.update_policy = policy;
        e.view.update = update_for(&e.view.config);
        if let Err(error) = self.save_entries(&inner) {
            if let Some(e) = inner.get_mut(id) {
                e.view.config.update_policy = before;
                e.view.update = update_for(&e.view.config);
            }
            return Err(error);
        }
        Ok(inner[id].view.clone())
    }

    /// Services with an update, as `flint update --check` lists them.
    pub fn updates(&self) -> Vec<View> {
        self.views()
            .into_iter()
            .filter(|v| v.update.is_some())
            .collect()
    }

    /// Apply a service's update: a switch to the newest release. A breaking
    /// update needs `allow_breaking`, so nothing that calls the service
    /// breaks unasked.
    pub fn apply_update(&self, id: &str, allow_breaking: bool) -> Result<View> {
        let v = self.view(id)?;
        recipes::find(&v.config.recipe).ok_or_else(|| msg!("switch_custom"))?;
        // Asked for by name: the policy only governs what Flint does unasked.
        let mut c = v.config.clone();
        c.update_policy = UpdatePolicy::Notify;
        let update = update_for(&c).ok_or_else(|| msg!("no_update", name = &v.config.name))?;
        if update.change == Change::Breaking && !allow_breaking {
            return Err(msg!(
                "update_breaking",
                name = &v.config.name,
                version = &update.version
            ));
        }
        self.switch(id, &update.version)
    }

    /// At start-up, apply updates made only of patch releases to services
    /// whose policy is `auto-patch`, one at a time, waiting for each switch.
    /// A host calls this before starting services marked to start with Flint.
    pub fn apply_auto_updates(&self) -> Vec<(String, Result<View>)> {
        let due: Vec<String> = self
            .views()
            .into_iter()
            .filter(|v| {
                v.config.update_policy == UpdatePolicy::AutoPatch
                    && v.status != Status::Interrupted
                    && v.update
                        .as_ref()
                        .is_some_and(|u| u.change == Change::Patch && !u.copies_data)
            })
            .map(|v| v.config.id)
            .collect();
        due.into_iter()
            .map(|id| {
                self.log(&id, msg!("auto_update_starting"));
                let result = self.apply_update(&id, false).map(|_| {
                    self.wait_switch(&id, Duration::from_secs(7200));
                    self.view(&id)
                });
                let result = result.and_then(|v| v);
                (id, result)
            })
            .collect()
    }

    /// Wait until a switch has settled (and the service is back to the state
    /// it should have), at most `limit`.
    pub fn wait_switch(&self, id: &str, limit: Duration) {
        let deadline = Instant::now() + limit;
        while Instant::now() < deadline {
            let Some((switching, busy, running)) = self.state().get(id).map(|e| {
                (
                    e.view
                        .switch
                        .as_ref()
                        .is_some_and(|s| s.state == SwitchState::Switching),
                    e.busy,
                    e.view.status == Status::Running,
                )
            }) else {
                return;
            };
            if !switching && (!busy || running) {
                return;
            }
            thread::sleep(Duration::from_millis(200));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updates_follow_the_catalog_and_the_policy() {
        let mut c = Config::mineru();
        c.version = "4.0.12".into();
        let u = update_for(&c).unwrap();
        // The update is as big as its biggest step: 4.1.2 changed the API.
        assert_eq!((u.version.as_str(), u.change), ("4.4.6", Change::Breaking));
        assert_eq!(u.releases.len(), 2);
        c.version = "4.1.2".into();
        let u = update_for(&c).unwrap();
        assert_eq!((u.version.as_str(), u.change), ("4.4.6", Change::Minor));
        c.version = "4.4.6".into();
        assert!(update_for(&c).is_none());
        c.version = "4.0.12".into();
        c.update_policy = UpdatePolicy::Off;
        assert!(update_for(&c).is_none());
        assert_eq!(
            serde_json::to_value(UpdatePolicy::AutoPatch).unwrap(),
            "auto-patch"
        );
    }
}
