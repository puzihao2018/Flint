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

mod archive;
mod node;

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
    /// Files Flint writes into the service's data folder before the first
    /// start (path relative to that folder -> text). Users may edit them;
    /// Flint never overwrites one that exists.
    #[serde(default)]
    files: BTreeMap<String, String>,
    /// What this app can use from other services, by what they provide
    /// (`openai-api`): environment variables that receive that service's
    /// address (`${use.baseUrl}`, `${use.endpoint}`, `${use.port}`).
    #[serde(default)]
    uses: BTreeMap<String, Uses>,
    /// On/off settings a person can change per service, each setting
    /// environment variables (`on` / `off`), shown on the service page.
    #[serde(default)]
    options: BTreeMap<String, RecipeOption>,
    /// Data groups (`dataCompat` in the catalog) whose releases upgrade the
    /// data of older groups one way, e.g. a database migration: group ->
    /// the groups it takes data from. Switching into such a group copies the
    /// data folder, so the older releases keep theirs as it was. Flint
    /// versions that don't know this field skip the whole recipe and keep
    /// their built-in one, so they never offer such a release.
    #[serde(default)]
    data_upgrades: BTreeMap<String, Vec<String>>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RecipeOption {
    /// What the switch does, in English (translated in the catalog).
    label: String,
    /// One more line, e.g. what to keep in mind when it is on.
    #[serde(default)]
    help: Option<String>,
    #[serde(default)]
    default: bool,
    env: OptionEnv,
}
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct OptionEnv {
    #[serde(default)]
    on: BTreeMap<String, String>,
    #[serde(default)]
    off: BTreeMap<String, String>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Uses {
    env: BTreeMap<String, String>,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Environment {
    mode: String,
    /// `python-uv` (a uv environment from per-platform locks), `binary`
    /// (per-platform archives, pinned by SHA-256 in the catalog release) or
    /// `node` (npm packages from a package-lock, on a Flint-managed Node).
    kind: String,
    /// node: the Node.js version, pinned in registry/node.json.
    #[serde(default)]
    node: String,
    /// python-uv: the Python version uv installs, e.g. "3.12".
    #[serde(default)]
    python: String,
    /// python-uv and node: what the locks are compiled from
    /// (scripts/lock-recipe.py), e.g. `docling-serve==${version}` or
    /// `@playwright/mcp@${version}`.
    #[serde(default)]
    packages: Vec<String>,
    /// python-uv and node: ignore packages published after this time when
    /// compiling locks, so regenerating them is reproducible (RFC 3339).
    #[serde(default)]
    locked_at: String,
    /// binary: the GitHub repository whose releases carry the archives.
    #[serde(default)]
    github: String,
    /// binary: release tag for a version, e.g. `v${version}`.
    #[serde(default)]
    tag: String,
    /// binary: when that release ships no archives itself, an asset of it
    /// whose text names the release that does (llama.cpp's stable releases
    /// point at a nightly build this way). Only scripts/pin-binary.py reads it.
    #[serde(default)]
    #[allow(dead_code)]
    assets_tag_file: Option<String>,
    /// binary: asset names per platform key and variant (`${tag}` allowed),
    /// which scripts/pin-binary.py resolves to URL + SHA-256 in the catalog.
    #[serde(default)]
    assets: BTreeMap<String, BTreeMap<String, Vec<String>>>,
    /// Extra package indexes per platform key, used both to compile the
    /// locks and to install from them, e.g. PyTorch's CPU wheels on Linux.
    #[serde(default)]
    indexes: BTreeMap<String, Vec<String>>,
    /// python-uv: variants with their own builds (e.g. CUDA PyTorch), by
    /// variant and platform key: the indexes to use instead of `indexes`.
    /// Such a variant gets its own lock (`<id>-<version>-<platform>-<variant>.lock`)
    /// and is only offered on the platforms listed here.
    #[serde(default)]
    variant_indexes: BTreeMap<String, BTreeMap<String, Vec<String>>>,
    /// python-uv: an app that runs from its own source tree. The release
    /// archive (pinned by SHA-256 in each catalog release's `source`) is
    /// unpacked into the runtime, the service runs inside it, and the lock
    /// line that names this URL installs from the unpacked tree.
    #[serde(default)]
    source: Option<SourceSpec>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SourceSpec {
    /// https URL of the release archive (.tar.gz or .zip); `${version}`.
    url: String,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Parameters {
    port: Port,
    /// A model the user chooses; `${model}` in the run arguments expands to
    /// the matching flag and the value, or to nothing when none is set.
    #[serde(default)]
    model: Option<ModelParameter>,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ModelParameter {
    /// The service refuses to start without one ("needs a model").
    #[serde(default)]
    required: bool,
    /// Flag for a local file path, e.g. `-m`.
    path_flag: String,
    /// Flag for a Hugging Face repository id, e.g. `-hf`.
    #[serde(default)]
    huggingface_flag: Option<String>,
    /// File extensions a local model may have, e.g. [".gguf"].
    #[serde(default)]
    extensions: Vec<String>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Port {
    default: u16,
}
/// One command: exactly one of `script` (a console-script entry point of
/// the managed environment), `module` (`python -m`), `binary` (an
/// executable from the downloaded archives), or `program`.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    #[serde(default)]
    script: Option<String>,
    #[serde(default)]
    module: Option<String>,
    #[serde(default)]
    binary: Option<String>,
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
    /// Seconds to wait for the first healthy answer (default 300, at most
    /// 7200), e.g. when the service downloads a model on first start.
    #[serde(default)]
    startup_timeout: Option<u64>,
    /// Checks on the JSON body of the health response, all of which must hold.
    #[serde(default)]
    check: Vec<Check>,
    /// Arguments added after `run.args` when the service runs on a given
    /// runtime variant, e.g. `{cpu: [--cpu]}`.
    #[serde(default)]
    variant_args: BTreeMap<String, Vec<String>>,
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

/// One pinned download of a binary release.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Artifact {
    name: String,
    url: String,
    sha256: String,
    #[serde(default)]
    size: u64,
}

#[derive(Debug, PartialEq)]
pub(crate) enum ModelKind {
    Path,
    HuggingFace,
}

/// A local file (absolute path) or a Hugging Face repository id
/// (`owner/name`, optionally `:quant`); anything else is invalid.
pub(crate) fn model_kind(model: &str) -> ModelKind {
    if std::path::Path::new(model).is_absolute() {
        ModelKind::Path
    } else {
        ModelKind::HuggingFace
    }
}

fn valid_repo_id(model: &str) -> bool {
    let repo = model.split_once(':').map_or(model, |(r, _)| r);
    let parts: Vec<&str> = repo.split('/').collect();
    parts.len() == 2
        && parts.iter().all(|p| {
            !p.is_empty()
                && !p.starts_with(['.', '-'])
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        })
        && model.split_once(':').is_none_or(|(_, q)| {
            !q.is_empty()
                && q.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        })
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
    fn validate(&self, id: &str, kind: &str) -> std::result::Result<(), String> {
        let named = [&self.script, &self.module, &self.binary, &self.program]
            .iter()
            .filter(|v| v.is_some())
            .count();
        if named != 1 {
            return Err(invalid(
                id,
                "a command needs exactly one of script, module, binary, program",
            ));
        }
        let fits = match kind {
            "python-uv" => self.binary.is_none(),
            "node" => self.module.is_none() && self.binary.is_none(),
            _ => self.script.is_none() && self.module.is_none(),
        };
        if !fits {
            return Err(invalid(
                id,
                "script needs kind python-uv or node, module kind python-uv, binary kind binary",
            ));
        }
        let name = self
            .script
            .as_deref()
            .or(self.module.as_deref())
            .or(self.binary.as_deref())
            .or(self.program.as_deref())
            .unwrap();
        if name.trim().is_empty()
            || name.contains(['\0', '\n', '\r', '/', '\\']) && self.program.is_none()
        {
            return Err(invalid(id, format!("bad command name {name:?}")));
        }
        // Reuse the structured-command rules for program, args and env;
        // `${model}` is only known to recipes.
        crate::engine::CommandSpec {
            program: name.into(),
            args: self
                .args
                .iter()
                .map(|a| {
                    a.replace("${model}", "${port}")
                        .replace("${sourceDir}", "${dataDir}")
                        .replace("${secret}", "${port}")
                })
                .collect(),
            env: self
                .env
                .iter()
                .map(|(k, v)| {
                    let v = v
                        .replace("${sourceDir}", "${dataDir}")
                        .replace("${secret}", "${port}");
                    (k.clone(), v)
                })
                .collect(),
        }
        .validate()
        .map_err(|e| invalid(id, e))
    }
    fn preview(&self) -> String {
        let head = match (&self.script, &self.module, &self.binary) {
            (Some(s), _, _) => s.clone(),
            (_, Some(m), _) => format!("python -m {m}"),
            (_, _, Some(b)) => b.clone(),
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
        match (e.mode.as_str(), e.kind.as_str()) {
            ("managed", "python-uv") => {
                if e.python.is_empty() || e.packages.is_empty() || e.locked_at.is_empty() {
                    return Err(invalid(
                        id,
                        "environment kind python-uv needs python, packages and lockedAt",
                    ));
                }
                if !(e.github.is_empty() && e.assets.is_empty() && e.node.is_empty()) {
                    return Err(invalid(id, "github, assets and node need another kind"));
                }
                if let Some(source) = &e.source {
                    Self::validate_source(id, &catalog, source)?;
                }
            }
            ("managed", "node") => {
                if e.packages.is_empty() || e.locked_at.is_empty() {
                    return Err(invalid(
                        id,
                        "environment kind node needs node, packages and lockedAt",
                    ));
                }
                if e.source.is_some() {
                    return Err(invalid(id, "source needs kind python-uv"));
                }
                if node::pin(&e.node).is_none() {
                    return Err(invalid(
                        id,
                        format!("node {:?} is not pinned in registry/node.json", e.node),
                    ));
                }
                if !(e.python.is_empty()
                    && e.github.is_empty()
                    && e.assets.is_empty()
                    && e.indexes.is_empty())
                {
                    return Err(invalid(
                        id,
                        "python, github, assets and indexes need another kind",
                    ));
                }
            }
            ("managed", "binary") => {
                if e.github.split('/').count() != 2 || e.tag.is_empty() || e.assets.is_empty() {
                    return Err(invalid(
                        id,
                        "environment kind binary needs github (owner/repo), tag and assets",
                    ));
                }
                if !(e.python.is_empty()
                    && e.packages.is_empty()
                    && e.indexes.is_empty()
                    && e.node.is_empty())
                {
                    return Err(invalid(
                        id,
                        "python, packages, indexes and node need another kind",
                    ));
                }
                if e.source.is_some() {
                    return Err(invalid(id, "source needs kind python-uv"));
                }
                Self::validate_artifacts(id, &catalog, &e.assets)?;
            }
            _ => {
                return Err(invalid(
                    id,
                    "environment must be mode managed, kind python-uv, binary or node",
                ))
            }
        }
        if e.indexes
            .values()
            .chain(e.variant_indexes.values().flat_map(|m| m.values()))
            .flatten()
            .any(|url| !url.starts_with("https://"))
        {
            return Err(invalid(id, "indexes must be https URLs"));
        }
        if !e.variant_indexes.is_empty() && e.kind != "python-uv" {
            return Err(invalid(id, "variantIndexes needs kind python-uv"));
        }
        for (variant, platforms) in &e.variant_indexes {
            if !file.variants.contains(variant) || platforms.is_empty() {
                return Err(invalid(
                    id,
                    format!("variantIndexes.{variant}: not in variants, or no platforms"),
                ));
            }
            for platform in platforms.keys() {
                if catalog["support"].get(platform).is_none() {
                    return Err(invalid(
                        id,
                        format!("variantIndexes.{variant}: {platform} is not supported"),
                    ));
                }
            }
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
        if file
            .service
            .startup_timeout
            .is_some_and(|t| !(10..=7200).contains(&t))
        {
            return Err(invalid(id, "startupTimeout must be 10 to 7200 seconds"));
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
        let uses_source_dir = std::iter::once(&file.service.run)
            .chain(&file.install)
            .flat_map(|s| s.args.iter().chain(s.env.values()))
            .chain(file.env.values())
            .any(|v| v.contains("${sourceDir}"));
        if std::iter::once(&file.service.run)
            .chain(&file.install)
            .flat_map(|s| &s.args)
            .any(|a| a.contains("${secret}"))
        {
            return Err(invalid(
                id,
                "${secret} may only appear in env (arguments are visible to other programs)",
            ));
        }
        if uses_source_dir && e.source.is_none() {
            return Err(invalid(id, "${sourceDir} needs environment.source"));
        }
        file.service.run.validate(id, &e.kind)?;
        for (variant, args) in &file.service.variant_args {
            if !file.variants.contains(variant) {
                return Err(invalid(
                    id,
                    format!("service.variantArgs: {variant} is not in variants"),
                ));
            }
            if args.iter().any(|a| a.contains("${")) {
                return Err(invalid(id, "service.variantArgs: plain arguments only"));
            }
        }
        for step in &file.install {
            step.validate(id, &e.kind)?;
        }
        let uses_model = file.service.run.args.iter().any(|a| a == "${model}");
        if uses_model != file.parameters.model.is_some()
            || file
                .service
                .run
                .args
                .iter()
                .any(|a| a != "${model}" && a.contains("${model}"))
        {
            return Err(invalid(
                id,
                "parameters.model and a run argument that is exactly ${model} go together",
            ));
        }
        crate::engine::CommandSpec {
            program: "env".into(),
            args: Vec::new(),
            env: file
                .env
                .iter()
                .map(|(k, v)| {
                    let v = v
                        .replace("${sourceDir}", "${dataDir}")
                        .replace("${secret}", "${port}");
                    (k.clone(), v)
                })
                .collect(),
        }
        .validate()
        .map_err(|e| invalid(id, e))?;
        for (what, u) in &file.uses {
            if !super::capability_name(what) || u.env.is_empty() {
                return Err(invalid(
                    id,
                    format!("uses.{what}: needs a lowercase name and env"),
                ));
            }
            crate::engine::CommandSpec {
                program: "env".into(),
                args: Vec::new(),
                env: u
                    .env
                    .iter()
                    .map(|(k, v)| {
                        let v = v
                            .replace("${use.baseUrl}", "${port}")
                            .replace("${use.endpoint}", "${port}")
                            .replace("${use.port}", "${port}")
                            .replace("${secret}", "${port}");
                        (k.clone(), v)
                    })
                    .collect(),
            }
            .validate()
            .map_err(|e| invalid(id, format!("uses.{what}: {e}")))?;
        }
        if !file.uses.is_empty() {
            catalog["uses"] = json!(file.uses.keys().collect::<Vec<_>>());
        }
        for (name, o) in &file.options {
            if !super::capability_name(name) || o.label.trim().is_empty() {
                return Err(invalid(
                    id,
                    format!("options.{name}: needs a lowercase name and a label"),
                ));
            }
            if o.env.on.is_empty() && o.env.off.is_empty() {
                return Err(invalid(id, format!("options.{name}: sets no env")));
            }
            for env in [&o.env.on, &o.env.off] {
                crate::engine::CommandSpec {
                    program: "env".into(),
                    args: Vec::new(),
                    env: env
                        .iter()
                        .map(|(k, v)| (k.clone(), v.replace("${secret}", "${port}")))
                        .collect(),
                }
                .validate()
                .map_err(|e| invalid(id, format!("options.{name}: {e}")))?;
            }
        }
        if !file.options.is_empty() {
            catalog["options"] = file
                .options
                .iter()
                .map(|(name, o)| {
                    json!({"name": name, "label": o.label, "help": o.help, "default": o.default})
                })
                .collect();
        }
        // One-way data upgrades go on each release of the group, where the
        // engine and the app read `dataCompat` too.
        for (group, from) in &file.data_upgrades {
            let mut found = false;
            for release in catalog["releases"].as_array_mut().into_iter().flatten() {
                if release["dataCompat"].as_str().unwrap_or("default") == group {
                    release["upgradesDataFrom"] = json!(from);
                    found = true;
                }
            }
            if !found || from.is_empty() || from.contains(group) {
                return Err(invalid(
                    id,
                    format!("dataUpgrades.{group}: needs a release in that group and other groups to take data from"),
                ));
            }
        }
        // The catalog shows what installing will run, and which variants exist.
        if catalog["unverifiedVariants"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|v| {
                !v.as_str()
                    .is_some_and(|v| file.variants.iter().any(|f| f == v))
            })
        {
            return Err(invalid(id, "unverifiedVariants must be some of variants"));
        }
        // ciVariants: unverified builds that CI installs (and starts where it
        // can), which the package page says.
        if catalog["ciVariants"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|v| {
                !catalog["unverifiedVariants"]
                    .as_array()
                    .is_some_and(|u| u.contains(v))
            })
        {
            return Err(invalid(id, "ciVariants must be some of unverifiedVariants"));
        }
        // smokeVariant: per platform, the build CI's smoke test runs where the
        // runner cannot run the one Flint would pick.
        if let Some(pick) = catalog["smokeVariant"].as_object() {
            let support = catalog["support"].as_object();
            if pick.iter().any(|(platform, v)| {
                !support.is_some_and(|s| s.contains_key(platform))
                    || !v
                        .as_str()
                        .is_some_and(|v| file.variants.iter().any(|f| f == v))
            }) {
                return Err(invalid(
                    id,
                    "smokeVariant must map supported platforms to variants",
                ));
            }
        }
        catalog["variants"] = json!(file.variants);
        let first = if e.kind == "binary" {
            format!(
                "Download the {} release archive and check its SHA-256",
                e.github
            )
        } else if e.kind == "node" {
            format!("npm ci (pinned packages, on Node.js {})", e.node)
        } else if e.source.is_some() {
            format!(
                "Download the release source archive, check its SHA-256, then uv pip sync \
                 (pinned dependencies for Python {})",
                e.python
            )
        } else {
            format!("uv pip sync (pinned dependencies for Python {})", e.python)
        };
        catalog["installSteps"] = json!(std::iter::once(first)
            .chain(file.install.iter().map(Step::preview))
            .collect::<Vec<_>>());
        if let Some(model) = &file.parameters.model {
            catalog["model"] = json!({
                "required": model.required,
                "huggingface": model.huggingface_flag.is_some(),
                "extensions": model.extensions,
            });
        }
        if catalog["defaultPort"].is_null() {
            catalog["defaultPort"] = json!(file.parameters.port.default);
        }
        match catalog["tier"].as_str() {
            None => catalog["tier"] = json!("community"),
            Some("community") => {}
            // Verified: every platform it lists is tested by CI each week
            // (`ci-…`) or was checked on real hardware (`validated-…`).
            Some("verified") => {
                let tested = catalog["support"].as_object().is_some_and(|s| {
                    !s.is_empty()
                        && s.values().all(|v| {
                            v.as_str().is_some_and(|v| {
                                v.starts_with("ci-") || v.starts_with("validated-")
                            })
                        })
                });
                if !tested {
                    return Err(invalid(
                        id,
                        "tier verified needs every support entry to start with ci- or validated-",
                    ));
                }
            }
            Some(_) => return Err(invalid(id, "tier must be verified or community")),
        }
        super::check_usage(&catalog).map_err(|e| invalid(id, e))?;
        super::check_provides(&catalog).map_err(|e| invalid(id, e))?;
        // Its own translations: {"zh-CN": {"<English text>": "<text>"}}.
        if let Some(t) = catalog.get("translations") {
            let ok = t.as_object().is_some_and(|locales| {
                locales.values().all(|entries| {
                    entries
                        .as_object()
                        .is_some_and(|e| e.values().all(Value::is_string))
                })
            });
            if !ok {
                return Err(invalid(
                    id,
                    "translations must map a locale to {English text: translation}",
                ));
            }
        }
        for name in file.files.keys() {
            let path = std::path::Path::new(name);
            let plain = !name.is_empty()
                && path.is_relative()
                && path
                    .components()
                    .all(|c| matches!(c, std::path::Component::Normal(_)))
                && !name.contains(['\\', ':', '\0']);
            if !plain {
                return Err(invalid(
                    id,
                    format!("files: {name:?} must be a plain path inside the data folder"),
                ));
            }
        }
        catalog["source"] = json!("bundled");
        let id: &'static str = Box::leak(file.id.clone().into_boxed_str());
        Ok(Self {
            id,
            catalog,
            locks: locks.iter().map(|(n, t)| (n.to_string(), *t)).collect(),
            file,
        })
    }

    /// Binary recipes: every release's `artifacts` must be pinned (https URL,
    /// SHA-256) and match the recipe's `assets` platforms and variants.
    fn validate_artifacts(
        id: &str,
        catalog: &Value,
        assets: &BTreeMap<String, BTreeMap<String, Vec<String>>>,
    ) -> std::result::Result<(), String> {
        for release in catalog["releases"].as_array().into_iter().flatten() {
            let version = release["version"].as_str().unwrap_or("?");
            let Some(platforms) = release["artifacts"].as_object() else {
                return Err(invalid(id, format!("release {version} has no artifacts; pin them with `flint recipe lock {id}`")));
            };
            for (platform, variants) in platforms {
                for (variant, files) in variants.as_object().into_iter().flatten() {
                    if !assets
                        .get(platform)
                        .is_some_and(|a| a.contains_key(variant))
                    {
                        return Err(invalid(
                            id,
                            format!("release {version}: {platform}/{variant} is not in assets"),
                        ));
                    }
                    let files: Vec<Artifact> = serde_json::from_value(files.clone())
                        .map_err(|e| invalid(id, format!("release {version}: {e}")))?;
                    if files.is_empty()
                        || files.iter().any(|f| {
                            !f.url.starts_with("https://")
                                || f.sha256.len() != 64
                                || !f.sha256.bytes().all(|b| b.is_ascii_hexdigit())
                                || !(f.name.ends_with(".zip") || f.name.ends_with(".tar.gz"))
                                || f.name.contains(['/', '\\'])
                        })
                    {
                        return Err(invalid(
                            id,
                            format!(
                                "release {version}: {platform}/{variant} artifacts need a \
                                 .zip or .tar.gz name, an https url and a sha256"
                            ),
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    /// Source recipes: every release pins `source` (name, https URL equal to
    /// the recipe's URL for that version, SHA-256).
    fn validate_source(
        id: &str,
        catalog: &Value,
        spec: &SourceSpec,
    ) -> std::result::Result<(), String> {
        if !spec.url.starts_with("https://")
            || !(spec.url.ends_with(".tar.gz") || spec.url.ends_with(".zip"))
        {
            return Err(invalid(id, "source url must be an https .tar.gz or .zip"));
        }
        for release in catalog["releases"].as_array().into_iter().flatten() {
            let version = release["version"].as_str().unwrap_or("?");
            let pinned: Option<Artifact> = serde_json::from_value(release["source"].clone()).ok();
            // Projects without release tags pin a full commit per release.
            let reference = release["ref"].as_str().unwrap_or_default();
            if spec.url.contains("${ref}")
                && !(reference.len() == 40 && reference.bytes().all(|b| b.is_ascii_hexdigit()))
            {
                return Err(invalid(
                    id,
                    format!(
                        "release {version} needs ref, the full commit its archive is made from"
                    ),
                ));
            }
            let ok = pinned.is_some_and(|a| {
                a.url
                    == spec
                        .url
                        .replace("${version}", version)
                        .replace("${ref}", reference)
                    && a.sha256.len() == 64
                    && a.sha256.bytes().all(|b| b.is_ascii_hexdigit())
                    && (a.name.ends_with(".tar.gz") || a.name.ends_with(".zip"))
                    && !a.name.contains(['/', '\\'])
            });
            if !ok {
                return Err(invalid(
                    id,
                    format!(
                        "release {version} needs its source pinned (name, url, sha256); \
                         pin it with `flint recipe lock {id}`"
                    ),
                ));
            }
        }
        Ok(())
    }

    /// The pinned source archive of a release, for source recipes.
    fn source(&self, version: &str) -> Result<Option<Artifact>> {
        if self.file.environment.source.is_none() {
            return Ok(None);
        }
        serde_json::from_value(self.release(version)?["source"].clone())
            .map(Some)
            .map_err(|_| msg!("release_lock_missing"))
    }

    /// Where a source recipe's tree is unpacked.
    fn source_dir(engine: &Engine, c: &Config) -> PathBuf {
        engine.runtime_dir(c).join("source")
    }

    /// The pinned archives of a binary release for this platform and variant.
    fn artifacts(&self, version: &str, variant: &str) -> Result<Vec<Artifact>> {
        let platform = platform_key(std::env::consts::OS, std::env::consts::ARCH);
        let files = &self.release(version)?["artifacts"][&platform][variant];
        serde_json::from_value(files.clone()).map_err(|_| msg!("release_lock_missing"))
    }

    /// Whether this build can run `variant` here at all: python-uv recipes
    /// install any variant from the platform's lock; binary ones need an
    /// archive for it in the newest release (catalogs list oldest first).
    fn has_variant(&self, variant: &str) -> bool {
        let platform = platform_key(std::env::consts::OS, std::env::consts::ARCH);
        if let Some(platforms) = self.file.environment.variant_indexes.get(variant) {
            return platforms.contains_key(&platform);
        }
        if self.file.environment.kind != "binary" {
            return true;
        }
        self.catalog["releases"]
            .as_array()
            .and_then(|r| r.last())
            .is_some_and(|r| r["artifacts"][&platform][variant].is_array())
    }

    /// Whether any step runs a `program` from the system rather than from
    /// the managed environment. Online recipes may not.
    pub(crate) fn runs_system_programs(&self) -> bool {
        std::iter::once(&self.file.service.run)
            .chain(&self.file.install)
            .any(|s| s.program.is_some())
    }

    /// Marks the catalog entry as loaded from a local folder.
    pub(crate) fn set_local(&mut self) {
        self.catalog["source"] = json!("local");
    }

    /// Marks the catalog entry as coming from online index `serial`.
    pub(crate) fn set_online(&mut self, serial: u64) {
        self.catalog["source"] = json!("online");
        self.catalog["indexSerial"] = json!(serial);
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
            // npm locks are the same everywhere: <id>-<version>.lock
            .or_else(|| self.locks.get(&format!("{}-{version}.lock", self.id)))
            .copied()
            .ok_or_else(|| msg!("release_lock_missing"))
    }

    /// `--extra-index-url` arguments for this platform's extra indexes. The
    /// locks pin exact versions, so taking the best match across indexes is
    /// safe and lets e.g. `torch==2.x+cpu` come from PyTorch's index.
    fn index_args(&self, variant: &str) -> Vec<String> {
        let platform = platform_key(std::env::consts::OS, std::env::consts::ARCH);
        let env = &self.file.environment;
        let urls = env
            .variant_indexes
            .get(variant)
            .and_then(|p| p.get(&platform))
            .or_else(|| env.indexes.get(&platform));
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

    /// The arguments `${model}` stands for: the flag that fits the chosen
    /// model and the model itself, or nothing.
    fn model_args(&self, c: &Config) -> Vec<String> {
        let (Some(p), Some(model)) = (&self.file.parameters.model, &c.model) else {
            return Vec::new();
        };
        match (model_kind(model), &p.huggingface_flag) {
            (ModelKind::HuggingFace, Some(flag)) => vec![flag.clone(), model.clone()],
            _ => vec![p.path_flag.clone(), model.clone()],
        }
    }

    /// Where binary archives are unpacked.
    fn files_dir(engine: &Engine, c: &Config) -> PathBuf {
        engine.runtime_dir(c).join("files")
    }

    /// The executable `name` (plus `.exe` on Windows) somewhere in the
    /// unpacked archives; archives differ in how deep they nest it.
    fn find_binary(dir: &std::path::Path, name: &str) -> Option<PathBuf> {
        let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
        let mut queue = std::collections::VecDeque::from([(dir.to_path_buf(), 0)]);
        while let Some((dir, depth)) = queue.pop_front() {
            let mut entries: Vec<_> = fs::read_dir(&dir).ok()?.filter_map(|e| e.ok()).collect();
            entries.sort_by_key(|e| e.file_name());
            for entry in entries {
                let path = entry.path();
                if path.is_dir() && depth < 4 {
                    queue.push_back((path, depth + 1));
                } else if entry.file_name() == file.as_str() {
                    return Some(path);
                }
            }
        }
        None
    }

    fn command(&self, engine: &Engine, c: &Config, step: &Step) -> Result<Command> {
        let mut cmd = match (&step.script, &step.module, &step.binary, &step.program) {
            (Some(script), ..) if self.file.environment.kind == "node" => {
                let entry = node::bin(&engine.env_dir(c), script)
                    .ok_or_else(|| msg!("binary_missing", name = script))?;
                let mut cmd = Command::new(node::executable(engine, &self.file.environment.node));
                cmd.arg(entry);
                cmd
            }
            (Some(script), ..) => engine.script(c, script),
            (_, Some(module), ..) => {
                let mut cmd = Command::new(engine.bin(c, "python"));
                cmd.args(["-P", "-m", module]);
                cmd
            }
            (_, _, Some(binary), _) => {
                let files = Self::files_dir(engine, c);
                let path = Self::find_binary(&files, binary)
                    .ok_or_else(|| msg!("binary_missing", name = binary))?;
                let mut cmd = Command::new(&path);
                // Shared libraries ship next to the executable.
                if cfg!(target_os = "linux") {
                    if let Some(dir) = path.parent() {
                        cmd.env("LD_LIBRARY_PATH", dir);
                    }
                }
                cmd
            }
            (.., Some(program)) => flint_platform::shell::program(program),
            _ => return Err(msg!("program_invalid")),
        };
        let mut args = Vec::new();
        for arg in &step.args {
            if arg == "${model}" {
                args.extend(self.model_args(c));
            } else {
                args.push(engine.expand(c, arg));
            }
        }
        let expand = |v: &String| engine.expand(c, v);
        // Apps that run from their source tree find their files relative to
        // it; everything else runs in the instance folder.
        let cwd = if self.file.environment.source.is_some() {
            Self::source_dir(engine, c)
        } else {
            engine.instance_dir(&c.id)
        };
        cmd.args(args)
            .envs(step.env.iter().map(|(k, v)| (k, expand(v))))
            .current_dir(cwd);
        Ok(cmd)
    }

    /// The service's extra arguments for the variant it runs on.
    fn variant_args(&self, c: &Config) -> &[String] {
        c.runtime
            .as_deref()
            .and_then(crate::engine::runtimes::parse)
            .and_then(|(_, _, variant)| self.file.service.variant_args.get(variant))
            .map_or(&[], Vec::as_slice)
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
            .find(|v| supported.contains(v) && self.has_variant(v))
            .and_then(|v| VARIANTS.iter().copied().find(|k| k == v))
    }
    fn variants(&self) -> Vec<&'static str> {
        let supported = &crate::engine::hardware().variants;
        self.file
            .variants
            .iter()
            .filter(|v| supported.contains(v) && self.has_variant(v))
            .filter_map(|v| VARIANTS.iter().copied().find(|k| k == v))
            .collect()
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
            // The version is shown beside the name; it changes on a switch.
            name: name.into(),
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
            models_ready: !self.needs_model(),
            auto_start: false,
            skip_start_all: false,
            restart_on_failure: None,
            runtime: None,
            model: None,
            previous_runtime: None,
            update_policy: Default::default(),
            connections: Default::default(),
            options: Default::default(),
        })
    }
    fn validate(&self, c: &Config) -> Result<()> {
        self.release(&c.version)?;
        let Some(model) = &c.model else {
            return Ok(());
        };
        let Some(p) = &self.file.parameters.model else {
            return Err(msg!("model_not_supported"));
        };
        if model.is_empty() || model.len() > 1024 || model.chars().any(char::is_control) {
            return Err(msg!("model_invalid"));
        }
        match model_kind(model) {
            ModelKind::Path => {
                let lower = model.to_lowercase();
                if !p.extensions.is_empty() && !p.extensions.iter().any(|e| lower.ends_with(e)) {
                    return Err(msg!(
                        "model_extension",
                        extensions = p.extensions.join(", ")
                    ));
                }
            }
            ModelKind::HuggingFace => {
                if p.huggingface_flag.is_none() || !valid_repo_id(model) {
                    return Err(msg!("model_invalid"));
                }
            }
        }
        Ok(())
    }
    fn refresh(&self, c: &mut Config) {
        if self.file.parameters.model.is_some() {
            c.models_ready = !self.needs_model() || c.model.is_some();
        }
    }
    fn command_preview(&self, c: &Config) -> String {
        let extra = self.variant_args(c).join(" ");
        format!("{} {extra}", self.file.service.run.preview())
            .replace("${model}", &self.model_args(c).join(" "))
            .replace("${port}", &c.port.to_string())
            .replace("${host}", "127.0.0.1")
            .trim_end()
            .replace("  ", " ")
    }
    fn env(&self, engine: &Engine, c: &Config, cmd: &mut Command) {
        cmd.env("PYTHONUNBUFFERED", "1")
            .env("PYTHONNOUSERSITE", "1")
            .env("UV_CACHE_DIR", engine.root.join("cache/uv"))
            .env("UV_PYTHON_INSTALL_DIR", engine.root.join("runtimes/python"))
            .env("UV_PYTHON_PREFERENCE", "only-managed")
            .env("HF_HOME", engine.root.join("cache/huggingface"));
        if self.file.environment.kind == "node" {
            node::env(engine, &self.file.environment.node, cmd);
        }
        for (k, v) in &self.file.env {
            cmd.env(k, engine.expand(c, v));
        }
        for (name, o) in &self.file.options {
            let on = c.options.get(name).copied().unwrap_or(o.default);
            for (k, v) in if on { &o.env.on } else { &o.env.off } {
                cmd.env(k, engine.expand(c, v));
            }
        }
        for (what, u) in &self.file.uses {
            let Some(used) = engine.connected(c, what) else {
                continue;
            };
            for (k, v) in &u.env {
                let v = v
                    .replace("${use.baseUrl}", &used.url)
                    .replace("${use.endpoint}", &used.endpoint)
                    .replace("${use.port}", &used.port.to_string());
                cmd.env(k, engine.expand(c, &v));
            }
        }
    }
    fn install(&self, engine: &Engine, c: &Config, cancel: &AtomicBool) -> Result<()> {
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
    fn lock_digest(&self, version: &str, variant: &str) -> Option<String> {
        let text = if self.file.environment.kind == "binary" {
            self.artifacts(version, variant)
                .ok()?
                .iter()
                .map(|a| format!("{}\n", a.sha256))
                .collect()
        } else {
            let mut text = self.lock(version, variant).ok()?.to_owned();
            if let Some(source) = self.source(version).ok()? {
                text.push_str(&format!("\nsource {}\n", source.sha256));
            }
            text
        };
        Some(runtimes::sha256(text.as_bytes()))
    }
    fn install_runtime(&self, engine: &Engine, c: &Config, cancel: &AtomicBool) -> Result<()> {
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
        if self.file.environment.kind == "binary" {
            self.install_archives(engine, c, variant, cancel)
        } else if self.file.environment.kind == "node" {
            let lock = self.lock(&c.version, variant)?;
            let name = self.catalog["name"].as_str().unwrap_or(self.id);
            node::install(engine, c, cancel, &self.file.environment, lock, name)
        } else {
            self.install_python(engine, c, variant, cancel)
        }
    }
    fn ready_to_start(&self, c: &Config) -> Result<()> {
        match &c.model {
            None if self.needs_model() => Err(msg!("model_required")),
            Some(model) if model_kind(model) == ModelKind::Path => {
                if std::path::Path::new(model).is_file() {
                    Ok(())
                } else {
                    Err(msg!("model_file_missing", path = model))
                }
            }
            _ => Ok(()),
        }
    }
    fn before_start(&self, engine: &Engine, c: &Config, _: &AtomicBool) -> Result<()> {
        let data = engine.instance_dir(&c.id).join("data");
        for (name, text) in &self.file.files {
            let path = data.join(name);
            if !path.exists() {
                if let Some(dir) = path.parent() {
                    fs::create_dir_all(dir).map_err(err)?;
                }
                fs::write(&path, text).map_err(err)?;
            }
        }
        // Catches a runtime whose files were deleted, with a clear message.
        self.command(engine, c, &self.file.service.run).map(|_| ())
    }
    fn startup_timeout(&self) -> u64 {
        self.file.service.startup_timeout.unwrap_or(300)
    }
    fn command(&self, engine: &Engine, c: &Config) -> Command {
        // before_start checked this; if files vanished since, spawning the
        // bare name fails with "not found".
        let run = &self.file.service.run;
        let mut cmd = self
            .command(engine, c, run)
            .unwrap_or_else(|_| Command::new(run.binary.as_deref().unwrap_or("missing-command")));
        cmd.args(self.variant_args(c));
        cmd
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

impl DataRecipe {
    fn needs_model(&self) -> bool {
        self.file
            .parameters
            .model
            .as_ref()
            .is_some_and(|m| m.required)
    }

    fn install_python(
        &self,
        engine: &Engine,
        c: &Config,
        variant: &str,
        cancel: &AtomicBool,
    ) -> Result<()> {
        if !engine.uv.is_file() {
            return Err(msg!("uv_missing"));
        }
        let mut lock_text = self.lock(&c.version, variant)?.to_owned();
        if let Some(source) = self.source(&c.version)? {
            let tree = self.install_source(engine, c, &source, cancel)?;
            lock_text = install_from_tree(&lock_text, &source.url, &tree)?;
        }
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
                .args(self.index_args(variant))
                .arg(&lock),
        )
    }

    /// Download the pinned source archive, check its SHA-256 and unpack it
    /// into `source/`, dropping the archive's single top folder. A finished
    /// unpack is recorded, so a repair skips it.
    fn install_source(
        &self,
        engine: &Engine,
        c: &Config,
        source: &Artifact,
        cancel: &AtomicBool,
    ) -> Result<PathBuf> {
        let runtime = engine.runtime_dir(c);
        let tree = Self::source_dir(engine, c);
        let done = runtime.join("source.done");
        if tree.is_dir() && fs::read_to_string(&done).is_ok_and(|d| d.trim() == source.sha256) {
            return Ok(tree);
        }
        let _ = fs::remove_file(&done);
        let _ = fs::remove_dir_all(&tree);
        let downloads = runtime.join("downloads");
        fs::create_dir_all(&downloads).map_err(err)?;
        let archive_path = downloads.join(&source.name);
        archive::download(engine, c, cancel, source, &archive_path)?;
        engine.log(&c.id, msg!("stage_unpack", name = &source.name));
        engine.update(&c.id, |e| {
            e.view.stage = Some(msg!("stage_unpack", name = &source.name))
        });
        let staging = runtime.join("source.part");
        let _ = fs::remove_dir_all(&staging);
        fs::create_dir_all(&staging).map_err(err)?;
        archive::unpack(&archive_path, &staging)
            .map_err(|e| msg!("unpack_failed", name = &source.name, error = e.to_string()))?;
        let entries: Vec<_> = fs::read_dir(&staging)
            .map_err(err)?
            .filter_map(|e| e.ok())
            .collect();
        let top = match entries.as_slice() {
            [only] if only.path().is_dir() => only.path(),
            _ => staging.clone(),
        };
        fs::rename(&top, &tree).map_err(err)?;
        let _ = fs::remove_dir_all(&staging);
        let _ = fs::remove_file(&archive_path);
        fs::write(done, &source.sha256).map_err(err)?;
        Ok(tree)
    }

    /// Download each pinned archive, check its SHA-256, and unpack it into
    /// `files/`. A finished unpack is recorded, so a repair skips it.
    fn install_archives(
        &self,
        engine: &Engine,
        c: &Config,
        variant: &str,
        cancel: &AtomicBool,
    ) -> Result<()> {
        let runtime = engine.runtime_dir(c);
        let files = Self::files_dir(engine, c);
        let downloads = runtime.join("downloads");
        fs::create_dir_all(&downloads).map_err(err)?;
        let artifacts = self.artifacts(&c.version, variant)?;
        let done = runtime.join("files.done");
        let expected: String = artifacts
            .iter()
            .map(|a| format!("{}\n", a.sha256))
            .collect();
        if fs::read_to_string(&done).is_ok_and(|d| d == expected) {
            return Ok(());
        }
        let _ = fs::remove_file(&done);
        let _ = fs::remove_dir_all(&files);
        fs::create_dir_all(&files).map_err(err)?;
        for a in &artifacts {
            let archive = downloads.join(&a.name);
            archive::download(engine, c, cancel, a, &archive)?;
            engine.log(&c.id, msg!("stage_unpack", name = &a.name));
            engine.update(&c.id, |e| {
                e.view.stage = Some(msg!("stage_unpack", name = &a.name))
            });
            archive::unpack(&archive, &files)
                .map_err(|e| msg!("unpack_failed", name = &a.name, error = e.to_string()))?;
            let _ = fs::remove_file(&archive);
        }
        fs::write(done, expected).map_err(err)
    }
}

/// A source recipe's lock names the release archive URL; point that line at
/// the unpacked tree, whose archive Flint has checked against its SHA-256.
fn install_from_tree(lock: &str, url: &str, tree: &std::path::Path) -> Result<String> {
    let file = reqwest::Url::from_directory_path(tree)
        .map_err(|_| msg!("runtime_invalid", runtime = tree.display().to_string()))?;
    Ok(lock.replace(url, file.as_str().trim_end_matches('/')))
}

#[cfg(test)]
mod tests;
