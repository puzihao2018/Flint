//! Built-in recipes: tools that Flint installs and runs itself, in an
//! environment it owns, as opposed to custom services the user brings.
//!
//! The engine never names a specific tool. Everything a built-in tool needs
//! (versions, install steps, run command, extra health checks, files it owns)
//! sits behind [`Recipe`]. Adding a tool means adding a file here and an entry
//! in [`all`].
use super::{Config, Engine, Result};
use serde_json::Value;
use std::{path::PathBuf, process::Command, sync::atomic::AtomicBool};

pub mod mineru;

pub(crate) trait Recipe: Sync {
    /// The package ID, as in the catalog and `Config::recipe`.
    fn id(&self) -> &'static str;
    /// The runtime variant this build installs on this machine, one of
    /// [`super::VARIANTS`].
    fn variant(&self) -> &'static str;
    /// The catalog shown in the app store: name, description, releases.
    fn catalog(&self) -> Value;
    /// A fresh configuration for `version`, before Flint assigns an ID and port.
    fn new_instance(&self, version: &str) -> Result<Config>;
    /// Recipe-specific checks on top of [`Config::validate`].
    fn validate(&self, c: &Config) -> Result<()>;
    /// Upgrades configurations saved by an older Flint.
    fn migrate(&self, _c: &mut Config) {}
    /// Shown in the UI as the command that will run.
    fn command_preview(&self, c: &Config) -> String;
    /// Environment variables for every process of this recipe.
    fn env(&self, engine: &Engine, c: &Config, cmd: &mut Command);
    /// Installs or repairs the managed environment.
    fn install(&self, engine: &Engine, c: &Config, cancel: &AtomicBool) -> Result<()>;
    /// Refuses to start until installation has finished everything it needs.
    fn ready_to_start(&self, c: &Config) -> Result<()>;
    /// Runs right before the service starts, e.g. a model integrity check.
    fn before_start(&self, engine: &Engine, c: &Config, cancel: &AtomicBool) -> Result<()>;
    /// The long-running service command.
    fn command(&self, engine: &Engine, c: &Config) -> Command;
    /// Extra checks after the generic HTTP health check passed, e.g. that the
    /// right version answers.
    fn verify_api(
        &self,
        c: &Config,
        http: &reqwest::blocking::Client,
        base: &str,
        health: reqwest::blocking::Response,
    ) -> Result<()>;
    /// Files this recipe owns and may delete on uninstall, by removal category.
    fn managed_paths(&self, engine: &Engine, c: &Config) -> Vec<(&'static str, PathBuf)>;
}

/// Every built-in recipe, in the order the catalog lists them.
pub(crate) fn all() -> &'static [&'static dyn Recipe] {
    &[&mineru::MinerU]
}

/// The built-in recipe with this ID; `None` means a custom service.
pub(crate) fn find(id: &str) -> Option<&'static dyn Recipe> {
    all().iter().copied().find(|r| r.id() == id)
}

/// Categories a package may list, in the order the market shows them.
pub const CATEGORIES: [&str; 8] = [
    "documents",
    "llm",
    "speech",
    "image",
    "search",
    "browser",
    "data",
    "developer",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_package_is_complete_and_unique() {
        let mut ids = std::collections::BTreeSet::new();
        for recipe in all() {
            let p = recipe.catalog();
            let id = p["id"].as_str().unwrap();
            assert_eq!(id, recipe.id());
            assert!(ids.insert(id.to_owned()), "duplicate package {id}");
            assert!(std::ptr::eq(find(id).unwrap(), *recipe));
            for key in ["name", "description", "upstream", "protocol"] {
                assert!(p[key].as_str().is_some_and(|v| !v.is_empty()), "{id}.{key}");
            }
            let categories = p["categories"].as_array().unwrap();
            assert!(!categories.is_empty(), "{id} has no category");
            for c in categories {
                assert!(CATEGORIES.contains(&c.as_str().unwrap()), "{id}: {c}");
            }
            let releases = p["releases"].as_array().unwrap();
            assert!(!releases.is_empty(), "{id} has no release");
            for r in releases {
                let version = r["version"].as_str().unwrap();
                recipe.new_instance(version).unwrap();
            }
        }
    }

    #[test]
    fn only_built_in_ids_resolve_to_recipes() {
        assert!(find("custom").is_none());
        assert!(find("").is_none());
        let mineru = find(mineru::ID).unwrap();
        assert!(mineru.catalog()["releases"].as_array().unwrap().len() >= 2);
        let c = mineru.new_instance("4.0.12").unwrap();
        assert_eq!(
            (c.recipe.as_str(), c.name.as_str()),
            ("mineru", "MinerU 4.0.12")
        );
        mineru.validate(&c).unwrap();
        assert_eq!(
            mineru.new_instance("0.0.1").unwrap_err().code(),
            "release_not_adapted"
        );
        let mut bad = c.clone();
        bad.tier = "huge".into();
        assert_eq!(
            mineru.validate(&bad).unwrap_err().code(),
            "deployment_unsupported"
        );
    }
}
