//! Built-in recipes: tools that Flint installs and runs itself, in an
//! environment it owns, as opposed to custom services the user brings.
//!
//! The engine never names a specific tool. Everything a built-in tool needs
//! (versions, install steps, run command, extra health checks, files it owns)
//! sits behind [`Recipe`]. Most tools are data only: a launcher.yaml 0.3
//! recipe, a catalog entry and locks in `registry/`, served by
//! [`data::DataRecipe`]. A tool that needs code gets a file here and an entry
//! in [`all`].
use super::{Config, Engine, Result};
use serde_json::Value;
use std::{path::PathBuf, process::Command, sync::atomic::AtomicBool};

pub mod data;
pub mod mineru;

pub(crate) trait Recipe: Sync {
    /// The package ID, as in the catalog and `Config::recipe`.
    fn id(&self) -> &'static str;
    /// The runtime variant this build installs on this machine, one of
    /// [`super::VARIANTS`]; `None` when the machine supports none of the
    /// recipe's variants.
    fn variant(&self) -> Option<&'static str>;
    /// Every variant this machine can run, best first (the first is
    /// [`Recipe::variant`]). A switch may pick any of them.
    fn variants(&self) -> Vec<&'static str> {
        self.variant().into_iter().collect()
    }
    /// The catalog shown in the app store: name, description, releases.
    fn catalog(&self) -> Value;
    /// A fresh configuration for `version`, before Flint assigns an ID and port.
    fn new_instance(&self, version: &str) -> Result<Config>;
    /// Recipe-specific checks on top of [`Config::validate`].
    fn validate(&self, c: &Config) -> Result<()>;
    /// Upgrades configurations saved by an older Flint.
    fn migrate(&self, _c: &mut Config) {}
    /// Recomputes derived fields after the user edits the configuration,
    /// e.g. whether a required model is set.
    fn refresh(&self, _c: &mut Config) {}
    /// Shown in the UI as the command that will run.
    fn command_preview(&self, c: &Config) -> String;
    /// Environment variables for every process of this recipe.
    fn env(&self, engine: &Engine, c: &Config, cmd: &mut Command);
    /// Installs what this service needs: its runtime (unless another
    /// running service uses it, see [`Engine::keep_runtime`]) and anything
    /// per service, such as models or a browser download.
    fn install(&self, engine: &Engine, c: &Config, cancel: &AtomicBool) -> Result<()>;
    /// Installs only the runtime environment `c.runtime` names, from its
    /// lock: nothing per service. Used by `flint runtime get|update|repair`.
    fn install_runtime(&self, engine: &Engine, c: &Config, cancel: &AtomicBool) -> Result<()>;
    /// A digest of what the runtime for `version` + `variant` installs from
    /// (the lock, or the pinned archives), so an installed runtime can tell
    /// whether this Flint ships a newer lock for it.
    fn lock_digest(&self, version: &str, variant: &str) -> Option<String>;
    /// Refuses to start until installation has finished everything it needs.
    fn ready_to_start(&self, c: &Config) -> Result<()>;
    /// Runs right before the service starts, e.g. a model integrity check.
    fn before_start(&self, engine: &Engine, c: &Config, cancel: &AtomicBool) -> Result<()>;
    /// Seconds the service may take to pass its first health check, e.g.
    /// longer when it downloads a model on first start.
    fn startup_timeout(&self) -> u64 {
        300
    }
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

/// The recipes built into this Flint, in the order the catalog lists them.
fn built_in() -> &'static [&'static dyn Recipe] {
    static ALL: std::sync::OnceLock<Vec<&'static dyn Recipe>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let mut list: Vec<&'static dyn Recipe> = vec![&mineru::MinerU];
        for recipe in data::DataRecipe::embedded() {
            list.push(Box::leak(Box::new(recipe)));
        }
        list
    })
}

/// The recipes in use when an online catalog is active (see
/// `engine::catalog`); `None` means the built-in ones.
static ACTIVE: std::sync::RwLock<Option<Vec<&'static dyn Recipe>>> = std::sync::RwLock::new(None);

/// Every recipe in the catalog, in the order it lists them: the built-in
/// ones, with data recipes from a verified online index replacing or
/// joining them.
pub(crate) fn all() -> Vec<&'static dyn Recipe> {
    match ACTIVE.read().unwrap().as_ref() {
        Some(list) => list.clone(),
        None => built_in().to_vec(),
    }
}

/// Recipes loaded from a folder for `flint recipe test` (`flint serve
/// --recipe-dir`); they stay on top of whatever catalog is active.
static LOCAL: std::sync::Mutex<Vec<&'static dyn Recipe>> = std::sync::Mutex::new(Vec::new());

/// Puts `extra` over `list`: a recipe replaces the one with its ID, new IDs
/// go last.
fn overlay(list: &mut Vec<&'static dyn Recipe>, extra: &[&'static dyn Recipe]) {
    for &recipe in extra {
        match list.iter().position(|r| r.id() == recipe.id()) {
            Some(i) => list[i] = recipe,
            None => list.push(recipe),
        }
    }
}

/// Use these online data recipes on top of the built-in ones: a recipe
/// replaces the built-in recipe with its ID, if that is a data recipe too,
/// and new IDs follow the built-in ones. Recipes are leaked: an index
/// changes at most a few times a day.
pub(crate) fn activate(online: Vec<data::DataRecipe>) {
    let mut list = built_in().to_vec();
    let online: Vec<&'static dyn Recipe> = online
        .into_iter()
        .map(|r| -> &'static dyn Recipe { Box::leak(Box::new(r)) })
        .collect();
    overlay(&mut list, &online);
    overlay(&mut list, &LOCAL.lock().unwrap());
    *ACTIVE.write().unwrap() = Some(list);
}

/// Adds recipes from a local folder on top of the catalog in use.
pub(crate) fn add_local(local: Vec<data::DataRecipe>) {
    let local: Vec<&'static dyn Recipe> = local
        .into_iter()
        .map(|r| -> &'static dyn Recipe { Box::leak(Box::new(r)) })
        .collect();
    LOCAL.lock().unwrap().extend(local.iter().copied());
    let mut active = ACTIVE.write().unwrap();
    let mut list = active.clone().unwrap_or_else(|| built_in().to_vec());
    overlay(&mut list, &local);
    *active = Some(list);
}

/// Back to the built-in recipes only.
#[cfg(test)]
pub(crate) fn deactivate() {
    *ACTIVE.write().unwrap() = None;
}

/// The built-in data recipe sources (recipe.yaml, catalog JSON, locks) for
/// `id`, which an online index's entry for it is merged with.
pub(crate) fn built_in_sources(
    id: &str,
) -> Option<&'static (&'static str, &'static str, &'static [data::Lock])> {
    data::DATA_RECIPES
        .iter()
        .find(|(_, catalog, _)| serde_json::from_str::<Value>(catalog).is_ok_and(|c| c["id"] == id))
}

/// Whether `id` is a recipe with code of its own, which no index may replace.
pub(crate) fn is_code_recipe(id: &str) -> bool {
    built_in().iter().any(|r| r.id() == id) && built_in_sources(id).is_none()
}

/// The built-in recipe with this ID; `None` means a custom service.
pub(crate) fn find(id: &str) -> Option<&'static dyn Recipe> {
    let found = all().into_iter().find(|r| r.id() == id);
    #[cfg(test)]
    let found = found.or_else(|| {
        TEST_RECIPES
            .lock()
            .unwrap()
            .iter()
            .copied()
            .find(|r| r.id() == id)
    });
    found
}

/// Every recipe [`find`] resolves: the built-ins plus, in unit tests, the
/// test recipes.
pub(crate) fn every() -> Vec<&'static dyn Recipe> {
    #[allow(unused_mut)]
    let mut list = all();
    #[cfg(test)]
    list.extend(TEST_RECIPES.lock().unwrap().iter().copied());
    list
}

/// Recipes unit tests register so the engine resolves them like built-ins.
#[cfg(test)]
pub(crate) static TEST_RECIPES: std::sync::Mutex<Vec<&'static dyn Recipe>> =
    std::sync::Mutex::new(Vec::new());

/// Why one release can't run on this machine although its package can: a
/// release may require a newer OS than the package (`requires.macos` or
/// `requires.glibc` on the release, e.g. MinerU 4.4 needs macOS 14). `None`
/// when it runs here, or the release isn't in the catalog.
pub(crate) fn release_blocked(
    recipe: &dyn Recipe,
    version: &str,
    hw: &flint_platform::hardware::Hardware,
) -> Option<crate::message::Message> {
    let catalog = recipe.catalog();
    let release = catalog["releases"]
        .as_array()?
        .iter()
        .find(|r| r["version"] == version)?;
    release_requires(release, hw)
}

/// [`release_blocked`] for one catalog release.
pub(crate) fn release_requires(
    release: &Value,
    hw: &flint_platform::hardware::Hardware,
) -> Option<crate::message::Message> {
    let requires = &release["requires"];
    if hw.os == "macos" {
        let required = requires["macos"].as_str()?;
        let found = hw.macos.as_deref()?;
        return older(found, required).then(|| {
            msg!(
                "release_macos_too_old",
                version = release["version"].as_str().unwrap_or_default(),
                required = required,
                found = found
            )
        });
    }
    if hw.os == "linux" {
        let required = requires["glibc"].as_str()?;
        let found = hw.glibc.as_deref()?;
        return older(found, required).then(|| {
            msg!(
                "release_glibc_too_old",
                version = release["version"].as_str().unwrap_or_default(),
                required = required,
                found = found
            )
        });
    }
    None
}

/// Whether switching from data group `from` to `to` copies the data folder:
/// `to` upgrades `from`'s data one way (`dataUpgrades` in the recipe), so the
/// older releases keep the original.
pub(crate) fn copies_data(recipe: &dyn Recipe, from: &str, to: &str) -> bool {
    from != to
        && recipe.catalog()["releases"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| r["dataCompat"].as_str().unwrap_or("default") == to)
            .any(|r| {
                r["upgradesDataFrom"]
                    .as_array()
                    .is_some_and(|f| f.iter().any(|g| g == from))
            })
}

/// The data-compatibility group of a release (`dataCompat` in the catalog).
/// Releases in the same group read each other's data folder; a release
/// without one shares the package's default group.
pub(crate) fn data_compat(recipe: &dyn Recipe, version: &str) -> String {
    recipe.catalog()["releases"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|r| r["version"] == version)
        .and_then(|r| r["dataCompat"].as_str())
        .unwrap_or("default")
        .to_owned()
}

/// This machine as a catalog platform key, e.g. `macos-arm64`, `linux-x64`.
pub(crate) fn platform_key(os: &str, arch: &str) -> String {
    let arch = match arch {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        other => other,
    };
    format!("{os}-{arch}")
}

/// Whether a package runs here: `{"available", "variant", "reason"}`, where
/// `reason` is a message saying why not. A package lists the platforms it
/// supports under `support`, and may require a minimum glibc on Linux under
/// `requires.glibc`.
pub(crate) fn availability(
    package: &Value,
    variant: Option<&str>,
    hw: &flint_platform::hardware::Hardware,
) -> Value {
    let platform = platform_key(&hw.os, &hw.arch);
    let reason = if package["support"].get(&platform).is_none() {
        Some(msg!("package_platform_unsupported", platform = &platform))
    } else {
        match (package["requires"]["glibc"].as_str(), hw.glibc.as_deref()) {
            (Some(required), Some(found)) if hw.os == "linux" && older(found, required) => Some(
                msg!("package_glibc_too_old", required = required, found = found),
            ),
            _ if hw.os == "macos"
                && package["requires"]["macos"]
                    .as_str()
                    .is_some_and(|required| {
                        hw.macos
                            .as_deref()
                            .is_some_and(|found| older(found, required))
                    }) =>
            {
                Some(msg!(
                    "package_macos_too_old",
                    required = package["requires"]["macos"].as_str().unwrap_or_default(),
                    found = hw.macos.as_deref().unwrap_or_default()
                ))
            }
            _ if variant.is_none() => Some(msg!(
                "package_no_variant",
                variants = package["variants"]
                    .as_array()
                    .map(|v| v
                        .iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(", "))
                    .unwrap_or_default()
            )),
            _ => None,
        }
    };
    let variant = if reason.is_none() { variant } else { None };
    // A variant nobody has run on real hardware yet (e.g. a GPU build CI
    // cannot test) is offered but labelled.
    let verified = variant.is_some_and(|v| {
        !package["unverifiedVariants"]
            .as_array()
            .is_some_and(|u| u.iter().any(|x| x == v))
    });
    // Says what has been checked: a build CI installs (`ciVariants`) or
    // nothing beyond the archive existing.
    let note = variant.filter(|_| !verified).map(|v| {
        let hardware = match v {
            "cuda12" | "cuda13" => "NVIDIA GPU",
            "rocm" => "AMD GPU",
            "metal" => "Apple GPU",
            _ => "GPU",
        };
        let in_ci = package["ciVariants"]
            .as_array()
            .is_some_and(|u| u.iter().any(|x| x == v));
        if in_ci {
            msg!("variant_untested_ci", hardware = hardware)
        } else {
            msg!("variant_untested", hardware = hardware)
        }
    });
    serde_json::json!({
        "platform": platform,
        "available": reason.is_none(),
        "variant": variant,
        "verified": verified,
        "note": note,
        "fallback": variant.and_then(|v| nvidia_fallback(package, v, hw)),
        "reason": reason,
    })
}

/// Why a package with an NVIDIA build runs on another one here: this
/// machine has an NVIDIA GPU whose driver is too old for that build.
fn nvidia_fallback(
    package: &Value,
    variant: &str,
    hw: &flint_platform::hardware::Hardware,
) -> Option<crate::message::Message> {
    if variant.starts_with("cuda") {
        return None;
    }
    let found = hw.nvidia_driver.as_deref()?;
    let major: u32 = found.split('.').next()?.parse().ok()?;
    let offered = package["variants"].as_array()?;
    // The NVIDIA build this package offers that needs the oldest driver.
    let required = [("cuda12", 525), ("cuda13", 580)]
        .into_iter()
        .find(|(v, _)| offered.iter().any(|o| o == v))
        .map(|(_, r)| r)?;
    (major < required).then(|| {
        msg!(
            "nvidia_driver_too_old",
            found = found,
            required = required.to_string()
        )
    })
}

/// The measured disk use of a release for one build on one platform:
/// `sizes["<platform>+<variant>"]`, else `sizes["<platform>"]` unless that
/// was measured for another variant (its `variant`).
pub(crate) fn measured_size(
    release: &Value,
    platform: &str,
    variant: Option<&str>,
) -> Option<Value> {
    let sizes = &release["sizes"];
    if let Some(v) = variant {
        let own = &sizes[format!("{platform}+{v}")];
        if own.is_object() {
            return Some(own.clone());
        }
    }
    let s = &sizes[platform];
    let other = s["variant"]
        .as_str()
        .is_some_and(|measured| Some(measured) != variant);
    (s.is_object() && !other).then(|| s.clone())
}

/// The bytes a measured size adds up to: the environment, its downloads
/// and the smallest model tier.
pub(crate) fn size_bytes(size: &Value) -> Option<u64> {
    let models = size["models"]
        .as_object()
        .and_then(|m| m.values().filter_map(Value::as_u64).min())
        .unwrap_or(0);
    Some(size["environment"].as_u64()? + size["downloads"].as_u64().unwrap_or(0) + models)
}

/// A hand validation counts for this many days.
pub(crate) const VALIDATION_DAYS: i64 = 183;

/// Days since 1970-01-01 for a `YYYY-MM-DD` date.
pub(crate) fn days_from_date(date: &str) -> Option<i64> {
    let mut parts = date.splitn(3, '-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || date.len() != 10 {
        return None;
    }
    // Howard Hinnant's days_from_civil.
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146097 + doe - 719468)
}

/// Today, in days since 1970-01-01.
pub(crate) fn today() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| (d.as_secs() / 86_400) as i64)
        .unwrap_or(0)
}

/// How `release` was checked on `platform`: `{"how", "message", ...}`.
/// `ci` when the platform's support note starts with `ci-` (the weekly
/// recipe tests); `hand` for a `validated-` note backed by a `validations`
/// entry for this platform and release from the last [`VALIDATION_DAYS`];
/// `stale` for an older one or one for another release; `unsupported` when
/// the package does not list the platform.
pub(crate) fn check(package: &Value, platform: &str, release: &str, today: i64) -> Value {
    let Some(note) = package["support"][platform].as_str() else {
        return serde_json::json!({"how": "unsupported"});
    };
    if note.starts_with("ci-") {
        return serde_json::json!({"how": "ci", "message": msg!("checked_ci")});
    }
    let newest = package["validations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|v| v["platform"] == platform && v["release"] == release)
        .filter_map(|v| Some((days_from_date(v["date"].as_str()?)?, v)))
        .max_by_key(|(day, _)| *day);
    match newest {
        Some((day, v)) if note.starts_with("validated-") && today - day <= VALIDATION_DAYS => {
            let date = v["date"].as_str().unwrap_or_default();
            let hardware = v["hardware"].as_str().unwrap_or_default();
            serde_json::json!({
                "how": "hand",
                "date": date,
                "hardware": hardware,
                "message": msg!("checked_by_hand", date = date, hardware = hardware),
            })
        }
        _ => serde_json::json!({"how": "stale", "message": msg!("checked_not_recently")}),
    }
}

/// Adds `checked` (how each release was checked on this machine's
/// platform) and keeps `tier` verified only while every listed platform is
/// tested in CI or validated by hand recently for the newest release.
pub(crate) fn annotate_checks(package: &mut Value, platform: &str, today: i64) {
    let releases: Vec<String> = package["releases"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| r["version"].as_str().map(str::to_owned))
        .collect();
    let mut here = serde_json::Map::new();
    for r in &releases {
        here.insert(r.clone(), check(package, platform, r, today));
    }
    package["checked"] = serde_json::json!({"platform": platform, "releases": here});
    if package["tier"] == "verified" {
        let newest = releases.last().cloned().unwrap_or_default();
        let platforms: Vec<String> = package["support"]
            .as_object()
            .map(|s| s.keys().cloned().collect())
            .unwrap_or_default();
        if let Some(lapsed) = platforms.iter().find(|p| {
            !matches!(
                check(package, p, &newest, today)["how"].as_str(),
                Some("ci" | "hand")
            )
        }) {
            package["tier"] = serde_json::json!("community");
            package["tierNote"] =
                serde_json::to_value(msg!("tier_validation_lapsed", platform = lapsed.as_str()))
                    .unwrap_or_default();
        }
    }
}

/// Whether dotted version `a` is older than `b` ("2.31" < "2.34").
fn older(a: &str, b: &str) -> bool {
    let parse = |v: &str| -> Vec<u32> { v.split('.').map(|p| p.parse().unwrap_or(0)).collect() };
    parse(a) < parse(b)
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

/// What a package provides or a recipe uses: `openai-api`.
pub(crate) fn capability_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// What a package provides to other services (catalog `provides`).
pub(crate) fn provides(catalog: &Value) -> Vec<String> {
    catalog["provides"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect()
}

/// A catalog's `provides` must be a list of capability names.
pub(crate) fn check_provides(catalog: &Value) -> std::result::Result<(), String> {
    match catalog.get("provides") {
        None => Ok(()),
        Some(Value::Array(list))
            if list.iter().all(|v| v.as_str().is_some_and(capability_name)) =>
        {
            Ok(())
        }
        Some(_) => Err("`provides` must be a list of names like `openai-api`".into()),
    }
}

/// A catalog's `usage` must be {open: [{label, path "/..."}], examples:
/// [{title, text}]}, all strings, paths on the service itself.
pub(crate) fn check_usage(catalog: &Value) -> std::result::Result<(), String> {
    let Some(usage) = catalog.get("usage") else {
        return Ok(());
    };
    let list = |key: &str, fields: [&str; 2]| {
        usage.get(key).is_none_or(|v| {
            v.as_array().is_some_and(|items| {
                items.iter().all(|i| {
                    fields
                        .iter()
                        .all(|f| i[f].as_str().is_some_and(|s| !s.trim().is_empty()))
                })
            })
        })
    };
    let paths_local = usage["open"].as_array().is_none_or(|items| {
        items.iter().all(|i| {
            i["path"]
                .as_str()
                .is_some_and(|p| p.starts_with('/') && !p.starts_with("//"))
        })
    });
    let known = usage
        .as_object()
        .is_some_and(|o| o.keys().all(|k| k == "open" || k == "examples"));
    if known
        && list("open", ["label", "path"])
        && list("examples", ["title", "text"])
        && paths_local
    {
        Ok(())
    } else {
        Err("usage must be {open: [{label, path: \"/...\"}], examples: [{title, text}]}".into())
    }
}

/// What a service shows under "Use it": its package's pages and examples
/// with `${baseUrl}`, `${endpoint}` and `${port}` filled in, and for MCP
/// services a paste-ready client entry.
pub(crate) fn usage(c: &Config, endpoint: &str) -> Option<Value> {
    let base = format!("http://127.0.0.1:{}", c.port);
    let fill = |s: &str| {
        s.replace("${baseUrl}", &base)
            .replace("${endpoint}", endpoint)
            .replace("${port}", &c.port.to_string())
    };
    let catalog = find(&c.recipe).map(|r| r.catalog()).unwrap_or_default();
    let open: Vec<Value> = catalog["usage"]["open"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|o| {
            serde_json::json!({
                "label": o["label"],
                "url": format!("{base}{}", o["path"].as_str().unwrap_or("/")),
            })
        })
        .collect();
    let mut examples: Vec<Value> = Vec::new();
    if c.protocol == "mcp-http" {
        let key = if c.recipe != "custom" {
            &c.recipe
        } else {
            &c.name
        };
        let key: String = key
            .to_lowercase()
            .split(|ch: char| !ch.is_ascii_alphanumeric())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("-");
        let key = if key.is_empty() { "flint".into() } else { key };
        let entry = serde_json::json!({"mcpServers": {key: {"type": "http", "url": endpoint}}});
        examples.push(serde_json::json!({
            "title": "MCP client config",
            "text": serde_json::to_string_pretty(&entry).unwrap_or_default(),
        }));
    }
    examples.extend(
        catalog["usage"]["examples"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|e| {
                serde_json::json!({
                    "title": e["title"],
                    "text": fill(e["text"].as_str().unwrap_or_default()),
                })
            }),
    );
    (!open.is_empty() || !examples.is_empty())
        .then(|| serde_json::json!({ "open": open, "examples": examples }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_package_is_complete_and_unique() {
        let mut ids = std::collections::BTreeSet::new();
        for recipe in all() {
            let p = recipe.catalog();
            assert!(
                ["verified", "community"].contains(&p["tier"].as_str().unwrap_or_default()),
                "{id}: tier",
                id = recipe.id()
            );
            let id = p["id"].as_str().unwrap();
            assert_eq!(id, recipe.id());
            check_usage(&p).unwrap_or_else(|e| panic!("{id}: {e}"));
            check_provides(&p).unwrap_or_else(|e| panic!("{id}: {e}"));
            assert!(
                p.get("provides").is_none_or(|v| v
                    .as_array()
                    .is_some_and(|a| a.iter().all(|x| x.as_str().is_some_and(capability_name)))),
                "{id}: provides must be a list of names"
            );
            assert!(ids.insert(id.to_owned()), "duplicate package {id}");
            // By ID, not by address: catalog tests running at the same time
            // may swap in an online index's copy of the same recipe.
            assert_eq!(find(id).map(|r| r.id()), Some(recipe.id()));
            for key in ["name", "description", "upstream", "protocol"] {
                assert!(p[key].as_str().is_some_and(|v| !v.is_empty()), "{id}.{key}");
            }
            for platform in p["support"].as_object().unwrap().keys() {
                assert!(
                    [
                        "macos-arm64",
                        "macos-x64",
                        "linux-x64",
                        "linux-arm64",
                        "windows-x64",
                        "windows-arm64"
                    ]
                    .contains(&platform.as_str()),
                    "{id}: platform {platform}"
                );
            }
            if let Some(exposes) = p.get("exposes") {
                for e in exposes.as_array().unwrap() {
                    assert!(
                        ["http-api", "mcp", "web-ui"].contains(&e.as_str().unwrap()),
                        "{id}: {e}"
                    );
                }
            }
            let categories = p["categories"].as_array().unwrap();
            assert!(!categories.is_empty(), "{id} has no category");
            for c in categories {
                assert!(CATEGORIES.contains(&c.as_str().unwrap()), "{id}: {c}");
            }
            let releases = p["releases"].as_array().unwrap();
            assert!(!releases.is_empty(), "{id} has no release");
            for r in releases {
                // Measured sizes: bytes per platform (or `<platform>+<variant>`
                // for one build), models per tier.
                for (key, s) in r["sizes"].as_object().into_iter().flatten() {
                    let (platform, variant) = key.split_once('+').unwrap_or((key, ""));
                    assert!(
                        variant.is_empty()
                            || p["variants"]
                                .as_array()
                                .is_some_and(|v| v.iter().any(|x| x == variant)),
                        "{id}: sizes for {key}"
                    );
                    assert!(
                        p["support"].get(platform).is_some(),
                        "{id}: sizes for {platform}"
                    );
                    assert!(
                        s["environment"].as_u64().is_some_and(|b| b > 0),
                        "{id} {platform}"
                    );
                    for (_, bytes) in s["models"].as_object().into_iter().flatten() {
                        assert!(bytes.is_u64(), "{id} {platform}");
                    }
                }
                let version = r["version"].as_str().unwrap();
                recipe.new_instance(version).unwrap();
            }
        }
    }

    #[test]
    fn sizes_follow_the_build() {
        let r = serde_json::json!({"sizes": {
            "linux-x64": {"environment": 2, "downloads": 1, "variant": "cpu"},
            "linux-x64+cuda13": {"environment": 7},
            "macos-arm64": {"environment": 3, "models": {"a": 5, "b": 4}}
        }});
        let bytes = |p: &str, v: &str| measured_size(&r, p, Some(v)).and_then(|s| size_bytes(&s));
        assert_eq!(bytes("linux-x64", "cpu"), Some(3));
        assert_eq!(bytes("linux-x64", "cuda13"), Some(7));
        assert_eq!(bytes("linux-x64", "vulkan"), None);
        assert_eq!(bytes("macos-arm64", "metal"), Some(7));
    }

    #[test]
    fn an_old_nvidia_driver_is_explained() {
        use flint_platform::hardware::Hardware;
        let p = serde_json::json!({
            "support": {"linux-x64": "ci"},
            "variants": ["cuda13", "cpu"]
        });
        let hw = |driver: &str| Hardware {
            os: "linux".into(),
            arch: "x86_64".into(),
            nvidia_driver: Some(driver.into()),
            ..Default::default()
        };
        let a = availability(&p, Some("cpu"), &hw("570.10"));
        assert_eq!(a["fallback"]["code"], "nvidia_driver_too_old");
        assert_eq!(a["fallback"]["params"]["required"], "580");
        assert!(availability(&p, Some("cpu"), &hw("580.1"))["fallback"].is_null());
        assert!(availability(&p, Some("cuda13"), &hw("590.1"))["fallback"].is_null());
    }

    #[test]
    fn availability_follows_platform_and_glibc() {
        use flint_platform::hardware::Hardware;
        let p = serde_json::json!({
            "support": {"linux-x64": "ci", "macos-arm64": "ok"},
            "requires": {"glibc": "2.34"}
        });
        let hw = |os: &str, arch: &str, glibc: Option<&str>| Hardware {
            os: os.into(),
            arch: arch.into(),
            glibc: glibc.map(Into::into),
            ..Default::default()
        };
        let a = availability(&p, Some("cpu"), &hw("linux", "x86_64", Some("2.39")));
        assert_eq!(
            (a["available"].clone(), a["variant"].clone()),
            (true.into(), "cpu".into())
        );
        let a = availability(&p, Some("cpu"), &hw("linux", "x86_64", Some("2.31")));
        assert_eq!(a["reason"]["code"], "package_glibc_too_old");
        assert!(a["variant"].is_null());
        let a = availability(&p, Some("directml"), &hw("windows", "x86_64", None));
        assert_eq!(a["reason"]["code"], "package_platform_unsupported");
        assert_eq!(a["reason"]["params"]["platform"], "windows-x64");
        assert_eq!(
            availability(&p, Some("metal"), &hw("macos", "aarch64", None))["available"],
            true
        );
        assert!(older("2.9", "2.34") && !older("2.34", "2.34") && !older("2.40", "2.34"));
        let p =
            serde_json::json!({"support": {"macos-arm64": "ok"}, "requires": {"macos": "14.0"}});
        let mac = |v: &str| Hardware {
            os: "macos".into(),
            arch: "aarch64".into(),
            macos: Some(v.into()),
            ..Default::default()
        };
        assert_eq!(
            availability(&p, Some("cpu"), &mac("13.6"))["reason"]["code"],
            "package_macos_too_old"
        );
        assert_eq!(
            availability(&p, Some("cpu"), &mac("15.1"))["available"],
            true
        );
        assert_eq!(
            availability(&p, None, &mac("15.1"))["reason"]["code"],
            "package_no_variant"
        );
        // A single release may need a newer OS than its package (MinerU 4.4).
        let release = serde_json::json!({"version": "4.4.6", "requires": {"macos": "14.0"}});
        let why = release_requires(&release, &mac("13.6")).unwrap();
        assert_eq!(why.code(), "release_macos_too_old");
        assert!(release_requires(&release, &mac("14.0")).is_none());
        let linux = Hardware {
            os: "linux".into(),
            glibc: Some("2.31".into()),
            ..Default::default()
        };
        assert!(release_requires(&release, &linux).is_none());
        let mineru = find("mineru").unwrap();
        assert!(release_blocked(mineru, "4.4.6", &mac("13.6")).is_some());
        assert!(release_blocked(mineru, "4.1.2", &mac("13.6")).is_none());
        let p = serde_json::json!({"support": {"macos-arm64": "ok"},
            "unverifiedVariants": ["metal"]});
        assert_eq!(
            availability(&p, Some("metal"), &mac("15.1"))["verified"],
            false
        );
        assert_eq!(
            availability(&p, Some("cpu"), &mac("15.1"))["verified"],
            true
        );
    }

    #[test]
    fn checks_say_how_each_release_was_tested_and_validations_expire() {
        assert_eq!(days_from_date("1970-01-01"), Some(0));
        assert_eq!(days_from_date("2000-03-01"), Some(11017));
        assert_eq!(days_from_date("2026-13-01"), None);
        let day = days_from_date("2026-10-29").unwrap();
        let p = serde_json::json!({
            "tier": "verified",
            "support": {"linux-x64": "ci-installs", "macos-arm64": "validated-on-m5"},
            "validations": [{"platform": "macos-arm64", "release": "2", "date": "2026-10-29",
                "hardware": "Apple M5 Max"}],
            "releases": [{"version": "1"}, {"version": "2"}]
        });
        assert_eq!(check(&p, "linux-x64", "2", day)["how"], "ci");
        assert_eq!(check(&p, "windows-x64", "2", day)["how"], "unsupported");
        let hand = check(&p, "macos-arm64", "2", day + 30);
        assert_eq!(
            (hand["how"].as_str(), hand["hardware"].as_str()),
            (Some("hand"), Some("Apple M5 Max"))
        );
        assert_eq!(
            hand["message"]["message"],
            "Validated by hand on 2026-10-29, Apple M5 Max"
        );
        // Another release, or more than six months later: not recently checked.
        assert_eq!(check(&p, "macos-arm64", "1", day)["how"], "stale");
        assert_eq!(check(&p, "macos-arm64", "2", day + 184)["how"], "stale");

        let mut fresh = p.clone();
        annotate_checks(&mut fresh, "macos-arm64", day + 30);
        assert_eq!(fresh["tier"], "verified");
        assert_eq!(fresh["checked"]["releases"]["2"]["how"], "hand");
        assert_eq!(fresh["checked"]["releases"]["1"]["how"], "stale");
        // A lapsed validation anywhere stops the package counting as verified,
        // also on a platform that is tested in CI.
        let mut lapsed = p.clone();
        annotate_checks(&mut lapsed, "linux-x64", day + 200);
        assert_eq!(lapsed["tier"], "community");
        assert_eq!(lapsed["tierNote"]["code"], "tier_validation_lapsed");
        assert_eq!(lapsed["checked"]["releases"]["2"]["how"], "ci");
    }

    #[test]
    fn hand_validated_platforms_name_their_validations() {
        for r in all() {
            let p = r.catalog();
            for (platform, note) in p["support"].as_object().into_iter().flatten() {
                if note.as_str().is_some_and(|n| n.starts_with("validated-")) {
                    let found = p["validations"].as_array().into_iter().flatten().any(|v| {
                        v["platform"] == *platform
                            && v["hardware"].is_string()
                            && v["date"].as_str().and_then(days_from_date).is_some()
                    });
                    assert!(found, "{}: {platform} has no dated validation", p["id"]);
                }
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
        assert_eq!((c.recipe.as_str(), c.name.as_str()), ("mineru", "MinerU"));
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
