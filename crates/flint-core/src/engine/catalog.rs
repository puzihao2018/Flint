//! The online catalog: new packages and releases without a Flint update.
//!
//! CI publishes `registry/` (data recipes, catalog entries, locks) as one
//! JSON index on the project website, signed with the same key as app
//! updates. Flint downloads it at launch and then daily, verifies the
//! signature with the public key built into it, and uses the data recipes it
//! carries on top of the built-in ones. Anything that fails (offline, bad
//! signature, unknown format, an older index than the one in use) leaves the
//! last verified index, or else the built-in catalog, in place.
//!
//! An index can only carry data recipes, which run only what their declared
//! kind allows (a pinned Python environment, pinned archives or pinned npm
//! packages): it can never replace a recipe that has code of its own, and an
//! online recipe may not run a program from the system. Each entry is merged
//! with the built-in one, so releases this Flint already knows stay known.
use super::*;
use base64::Engine as _;
use recipes::{data::DataRecipe, Recipe as _};
use std::sync::Mutex;

include!(concat!(env!("OUT_DIR"), "/catalog_key.rs"));

/// Where CI publishes the signed index (GitHub Pages of this repository).
pub const INDEX_URL: &str = "https://puzihao2018.github.io/Flint/catalog/v1/index.json";
/// The index format this Flint reads.
const FORMAT: u64 = 1;
/// An index larger than this is refused (today's is well under 2 MB).
const MAX_BYTES: u64 = 32 << 20;
/// How often a running Flint checks for a newer index.
const CHECK_EVERY: u64 = 24 * 3600;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Index {
    format: u64,
    /// Increases with every publication; an older index is never used.
    serial: u64,
    /// The oldest Flint this index is for, e.g. "0.1.17".
    #[serde(default)]
    min_flint: Option<String>,
    packages: Vec<IndexPackage>,
}

#[derive(Deserialize)]
struct IndexPackage {
    id: String,
    /// The launcher.yaml 0.3 recipe, as in `registry/<id>.recipe.yaml`.
    recipe: String,
    /// The catalog entry, as in `registry/<id>.json`.
    catalog: Value,
    /// Lock files by name, as in `registry/<id>-<version>-*.lock`.
    #[serde(default)]
    locks: BTreeMap<String, String>,
}

/// A package the index carries but this Flint does not use, and why.
#[derive(Clone, Debug, Serialize)]
pub struct Skipped {
    pub id: String,
    pub reason: String,
}

/// What `flint catalog-online` reports.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogStatus {
    /// Whether Flint checks for a newer index (Settings, `flint catalog-online`).
    pub online: bool,
    pub url: String,
    /// The index in use; `None` means the catalog built into this Flint.
    pub serial: Option<u64>,
    /// When Flint last checked (Unix seconds), successful or not.
    pub checked_at: Option<u64>,
    /// Why the last check failed, if it did (a message: code, params, text).
    pub error: Option<Value>,
    /// Packages that come from the index.
    pub packages: Vec<String>,
    pub skipped: Vec<Skipped>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    #[serde(default = "yes")]
    online: bool,
}
fn yes() -> bool {
    true
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Checked {
    checked_at: Option<u64>,
    error: Option<Value>,
}

/// The index in use in this process.
#[derive(Default)]
struct Active {
    serial: Option<u64>,
    packages: Vec<String>,
    skipped: Vec<Skipped>,
}
static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);
/// One check at a time.
static CHECKING: Mutex<()> = Mutex::new(());

fn dir(root: &Path) -> PathBuf {
    root.join("catalog")
}

/// Checks `bytes` against a Tauri/minisign signature file (base64 text) and
/// a base64 public key file.
fn verify(bytes: &[u8], signature: &str, public_key: &str) -> Result<()> {
    let b64 = base64::engine::general_purpose::STANDARD;
    let text = |s: &str| {
        b64.decode(s.trim())
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
    };
    let key = text(public_key)
        .and_then(|k| minisign_verify::PublicKey::decode(&k).ok())
        .ok_or_else(|| msg!("catalog_signature_invalid"))?;
    let sig = text(signature)
        .and_then(|s| minisign_verify::Signature::decode(&s).ok())
        .ok_or_else(|| msg!("catalog_signature_invalid"))?;
    key.verify(bytes, &sig, false)
        .map_err(|_| msg!("catalog_signature_invalid"))
}

/// Numeric parts of a version, for ordering releases ("1.10.0" > "1.9.2").
fn version_key(v: &str) -> Vec<u64> {
    v.split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .map(|p| p.parse().unwrap_or(0))
        .collect()
}

/// One index entry, merged with the built-in recipe of the same ID: the
/// index's recipe and catalog text win, built-in releases it no longer
/// lists stay, and locks from both are kept.
fn merge(p: IndexPackage, serial: u64) -> std::result::Result<DataRecipe, String> {
    if recipes::is_code_recipe(&p.id) {
        return Err("has code of its own; only Flint updates can change it".into());
    }
    let mut catalog = p.catalog;
    let mut locks: BTreeMap<String, &'static str> = BTreeMap::new();
    if let Some((_, built_in, built_in_locks)) = recipes::built_in_sources(&p.id) {
        let built_in: Value = serde_json::from_str(built_in).map_err(|e| e.to_string())?;
        let releases = catalog["releases"]
            .as_array_mut()
            .ok_or("catalog has no releases")?;
        for r in built_in["releases"].as_array().into_iter().flatten() {
            if !releases.iter().any(|o| o["version"] == r["version"]) {
                releases.push(r.clone());
            }
        }
        releases.sort_by_key(|r| version_key(r["version"].as_str().unwrap_or_default()));
        locks.extend(built_in_locks.iter().map(|(n, t)| (n.to_string(), *t)));
    }
    for (name, text) in p.locks {
        if !(name.starts_with(&format!("{}-", p.id)) && name.ends_with(".lock"))
            || name.contains(['/', '\\'])
        {
            return Err(format!("bad lock name {name:?}"));
        }
        locks.insert(name, Box::leak(text.into_boxed_str()));
    }
    let locks: Vec<(&str, &'static str)> = locks.iter().map(|(n, t)| (n.as_str(), *t)).collect();
    let mut recipe = DataRecipe::parse(&p.recipe, &catalog.to_string(), &locks)?;
    if recipe.id() != p.id {
        return Err("entry id differs from recipe id".into());
    }
    if recipe.runs_system_programs() {
        return Err("online recipes may not run system programs".into());
    }
    recipe.set_online(serial);
    Ok(recipe)
}

/// Reads a verified index: its serial, the recipes it adds, and what it
/// carries that this Flint cannot use.
fn load(bytes: &[u8]) -> Result<(u64, Vec<DataRecipe>, Vec<Skipped>)> {
    let index: Index = serde_json::from_slice(bytes)
        .map_err(|e| msg!("catalog_invalid", error = e.to_string()))?;
    if index.format != FORMAT {
        return Err(msg!("catalog_format_unsupported"));
    }
    if let Some(min) = &index.min_flint {
        if version_key(env!("CARGO_PKG_VERSION")) < version_key(min) {
            return Err(msg!("catalog_needs_newer_flint", version = min));
        }
    }
    let (mut recipes, mut skipped) = (Vec::new(), Vec::new());
    for p in index.packages {
        let id = p.id.clone();
        match merge(p, index.serial) {
            Ok(r) => recipes.push(r),
            Err(reason) => skipped.push(Skipped { id, reason }),
        }
    }
    Ok((index.serial, recipes, skipped))
}

fn activate(serial: u64, recipes: Vec<DataRecipe>, skipped: Vec<Skipped>) {
    let packages = recipes.iter().map(|r| r.id().to_owned()).collect();
    recipes::activate(recipes);
    *ACTIVE.lock().unwrap() = Some(Active {
        serial: Some(serial),
        packages,
        skipped,
    });
}

/// Uses the last verified index saved under `root`, if there is one and it
/// still verifies. Called before services are loaded, so services of
/// packages that only the index has keep their recipe.
pub fn use_cached_catalog(root: &Path) {
    let d = dir(root);
    let (Ok(bytes), Ok(sig)) = (
        fs::read(d.join("index.json")),
        fs::read_to_string(d.join("index.json.sig")),
    ) else {
        return;
    };
    if verify(&bytes, &sig, PUBLIC_KEY).is_err() {
        return;
    }
    if let Ok((serial, recipes, skipped)) = load(&bytes) {
        let current = ACTIVE.lock().unwrap().as_ref().and_then(|a| a.serial);
        if current.is_none_or(|c| serial > c) {
            activate(serial, recipes, skipped);
        }
    }
}

fn settings(root: &Path) -> Settings {
    fs::read(dir(root).join("settings.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Settings { online: true })
}

fn checked(root: &Path) -> Checked {
    fs::read(dir(root).join("checked.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes).map_err(err)?;
    fs::rename(&tmp, path).map_err(err)
}

/// Where the catalog in use comes from, and the last check.
pub fn catalog_status(root: &Path) -> CatalogStatus {
    let checked = checked(root);
    let active = ACTIVE.lock().unwrap();
    let active = active.as_ref();
    CatalogStatus {
        online: settings(root).online,
        url: INDEX_URL.into(),
        serial: active.and_then(|a| a.serial),
        checked_at: checked.checked_at,
        error: checked.error,
        packages: active.map(|a| a.packages.clone()).unwrap_or_default(),
        skipped: active.map(|a| a.skipped.clone()).unwrap_or_default(),
    }
}

/// Turns the daily check for a newer index on or off. Off keeps the index
/// already in use (it was verified), so services from it keep working.
pub fn set_online_catalog(root: &Path, online: bool) -> Result<CatalogStatus> {
    fs::create_dir_all(dir(root)).map_err(err)?;
    write_atomic(
        &dir(root).join("settings.json"),
        &serde_json::to_vec_pretty(&Settings { online }).map_err(err)?,
    )?;
    Ok(catalog_status(root))
}

fn download(http: &reqwest::blocking::Client, url: &str) -> Result<Vec<u8>> {
    let failed = |e: String| msg!("catalog_fetch_failed", error = e);
    let response = http
        .get(url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| failed(e.to_string()))?;
    let mut bytes = Vec::new();
    response
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| failed(e.to_string()))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(failed("index too large".into()));
    }
    Ok(bytes)
}

/// Downloads the index at `url` now (whatever the setting), verifies it
/// with `public_key` and uses it if it is newer than the one in use.
/// Returns whether the catalog changed.
fn refresh_from(root: &Path, url: &str, public_key: &str) -> Result<bool> {
    let _one = CHECKING.lock().unwrap_or_else(|e| e.into_inner());
    let result = (|| {
        let http = reqwest::blocking::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(120))
            .user_agent(concat!("Flint/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(err)?;
        let bytes = download(&http, url)?;
        let sig = download(&http, &format!("{url}.sig"))?;
        let sig = String::from_utf8(sig).map_err(|_| msg!("catalog_signature_invalid"))?;
        verify(&bytes, &sig, public_key)?;
        let (serial, recipes, skipped) = load(&bytes)?;
        let current = ACTIVE.lock().unwrap().as_ref().and_then(|a| a.serial);
        match current {
            Some(c) if serial < c => {
                return Err(msg!(
                    "catalog_older",
                    serial = serial.to_string(),
                    current = c.to_string()
                ))
            }
            Some(c) if serial == c => return Ok(false),
            _ => {}
        }
        fs::create_dir_all(dir(root)).map_err(err)?;
        write_atomic(&dir(root).join("index.json.sig"), sig.as_bytes())?;
        write_atomic(&dir(root).join("index.json"), &bytes)?;
        activate(serial, recipes, skipped);
        Ok(true)
    })();
    let record = Checked {
        checked_at: Some(now()),
        error: result.as_ref().err().map(|e| json!(e)),
    };
    if fs::create_dir_all(dir(root)).is_ok() {
        let _ = write_atomic(
            &dir(root).join("checked.json"),
            &serde_json::to_vec_pretty(&record).unwrap_or_default(),
        );
    }
    result
}

/// The files of data recipe `id` in `dir`, chosen as Flint's build and
/// the index builder choose them: (recipe.yaml, catalog JSON, locks).
pub(crate) fn recipe_files(
    dir: &Path,
    id: &str,
) -> Result<(String, String, BTreeMap<String, String>)> {
    let read = |name: &str| {
        fs::read_to_string(dir.join(name))
            .map_err(|e| msg!("recipe_file_missing", file = name, error = e.to_string()))
    };
    let recipe = read(&format!("{id}.recipe.yaml"))?;
    let catalog = read(&format!("{id}.json"))?;
    let mut locks = BTreeMap::new();
    for entry in fs::read_dir(dir).map_err(err)?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let is_lock = name.ends_with(".lock")
            && name
                .strip_prefix(&format!("{id}-"))
                .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
        if is_lock {
            locks.insert(name.clone(), read(&name)?);
        }
    }
    Ok((recipe, catalog, locks))
}

/// Loads data recipes from a folder (every `<id>.recipe.yaml` in it, with
/// its catalog entry and locks) or one `<id>.recipe.yaml`, on top of the
/// catalog in use, for `flint recipe test`. Returns their IDs. They are
/// listed with `source: "local"`.
pub fn use_local_recipes(path: &Path) -> Result<Vec<String>> {
    let missing = |e: std::io::Error| {
        msg!(
            "recipe_file_missing",
            file = path.display().to_string(),
            error = e.to_string()
        )
    };
    let one = path
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_suffix(".recipe.yaml"))
        .map(str::to_owned);
    let (dir, ids) = match one {
        Some(id) => (path.parent().unwrap_or(Path::new(".")), vec![id]),
        None => {
            let mut ids: Vec<String> = fs::read_dir(path)
                .map_err(missing)?
                .flatten()
                .filter_map(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .strip_suffix(".recipe.yaml")
                        .map(str::to_owned)
                })
                .collect();
            ids.sort();
            (path, ids)
        }
    };
    if ids.is_empty() {
        return Err(msg!("recipe_none_found", dir = path.display().to_string()));
    }
    let mut loaded = Vec::new();
    for id in &ids {
        let (recipe, catalog, locks) = recipe_files(dir, id)?;
        let locks: Vec<(&str, &'static str)> = locks
            .into_iter()
            .map(|(n, t)| -> (&str, &'static str) {
                (Box::leak(n.into_boxed_str()), Box::leak(t.into_boxed_str()))
            })
            .collect();
        let mut r = DataRecipe::parse(&recipe, &catalog, &locks)
            .map_err(|e| msg!("recipe_invalid", error = e))?;
        if r.id() != id {
            return Err(msg!(
                "recipe_invalid",
                error = format!("{id}.recipe.yaml has id {}", r.id())
            ));
        }
        r.set_local();
        loaded.push(r);
    }
    recipes::add_local(loaded);
    Ok(ids)
}

/// Checks for a newer index now (`flint catalog --refresh` without a
/// running Flint). See [`Engine::refresh_catalog`].
pub fn refresh_catalog(root: &Path) -> Result<CatalogStatus> {
    use_cached_catalog(root);
    refresh_from(root, INDEX_URL, PUBLIC_KEY)?;
    Ok(catalog_status(root))
}

impl Engine {
    pub fn catalog_status(&self) -> CatalogStatus {
        catalog_status(&self.root)
    }

    pub fn set_online_catalog(&self, online: bool) -> Result<CatalogStatus> {
        set_online_catalog(&self.root, online)
    }

    /// Checks for a newer index now, even when daily checks are off, and
    /// tells front ends when the catalog changed.
    pub fn refresh_catalog(&self) -> Result<CatalogStatus> {
        if refresh_from(&self.root, INDEX_URL, PUBLIC_KEY)? {
            self.catalog_changed();
        }
        Ok(self.catalog_status())
    }

    /// New releases may mean new updates; front ends reload the catalog.
    fn catalog_changed(&self) {
        let mut state = self.state();
        for e in state.values_mut() {
            e.view.update = updates::update_for(&e.view.config);
        }
        drop(state);
        self.registry.send(Event::CatalogChanged {
            serial: self.catalog_status().serial,
        });
    }

    /// Checks for a newer index now and then daily while Flint runs, unless
    /// online catalog updates are off. Failures are recorded in the status
    /// and change nothing.
    pub fn start_catalog_updates(&self) {
        let engine = self.clone();
        thread::spawn(move || {
            let mut first = true;
            while !engine.closing.load(Ordering::SeqCst) {
                let due = first
                    || checked(&engine.root)
                        .checked_at
                        .is_none_or(|t| now().saturating_sub(t) >= CHECK_EVERY);
                if due && settings(&engine.root).online {
                    let _ = engine.refresh_catalog();
                }
                first = false;
                for _ in 0..360 {
                    if engine.closing.load(Ordering::SeqCst) {
                        return;
                    }
                    thread::sleep(Duration::from_secs(10));
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A throwaway minisign key pair made with `tauri signer generate`
    /// (password "test"), and an index signed with it by `tauri signer sign`.
    const TEST_PUBLIC_KEY: &str = include_str!("catalog/test.key.pub");

    fn index(serial: u64, packages: Value) -> Vec<u8> {
        serde_json::to_vec(&json!({"format": 1, "serial": serial, "packages": packages})).unwrap()
    }

    #[test]
    fn merges_entries_with_built_in_ones_and_refuses_code() {
        let recipe = include_str!("../../../../registry/docling.recipe.yaml");
        let mut catalog: Value =
            serde_json::from_str(include_str!("../../../../registry/docling.json")).unwrap();
        let mut newer = catalog["releases"][0].clone();
        newer["version"] = json!("9.0.0");
        newer["change"] = json!("minor");
        catalog["releases"] = json!([newer]);
        let fake = "fake-lock";
        let entry = |id: &str, recipe: &str, catalog: &Value| {
            json!({"id": id, "recipe": recipe, "catalog": catalog,
                   "locks": {format!("{id}-9.0.0-linux-x64.lock"): fake,
                             format!("{id}-9.0.0-macos-arm64.lock"): fake,
                             format!("{id}-9.0.0-windows-x64.lock"): fake}})
        };
        let mineru = json!({"id": "mineru", "recipe": "", "catalog": {}});
        let mut sneaky: Value = catalog.clone();
        sneaky["id"] = json!("sneaky");
        let sneaky_recipe = recipe
            .replace("id: docling", "id: sneaky")
            .replace("script: docling-serve", "program: /bin/sh");
        let bytes = index(
            7,
            json!([
                entry("docling", recipe, &catalog),
                mineru,
                entry("sneaky", &sneaky_recipe, &sneaky)
            ]),
        );
        let (serial, recipes, skipped) = load(&bytes).unwrap();
        assert_eq!(serial, 7);
        assert_eq!(recipes.len(), 1, "{skipped:?}");
        let docling = &recipes[0].catalog();
        let versions: Vec<&str> = docling["releases"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["version"].as_str().unwrap())
            .collect();
        assert_eq!(
            versions,
            ["1.42.0", "1.43.0", "9.0.0"],
            "built-in releases stay"
        );
        assert_eq!(
            (docling["source"].as_str(), docling["indexSerial"].as_u64()),
            (Some("online"), Some(7))
        );
        let reasons: BTreeMap<_, _> = skipped.iter().map(|s| (s.id.as_str(), &s.reason)).collect();
        assert!(reasons["mineru"].contains("code"));
        assert!(reasons["sneaky"].contains("system programs"), "{reasons:?}");
        assert_eq!(
            load(&serde_json::to_vec(&json!({"format": 2, "serial": 1, "packages": []})).unwrap())
                .err()
                .unwrap()
                .code(),
            "catalog_format_unsupported"
        );
        assert!(version_key("1.10.0") > version_key("1.9.2"));
    }

    /// Serves `files` over HTTP on a local port, one request per connection.
    fn serve(files: Vec<(&'static str, Vec<u8>)>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut stream = stream;
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let path = line.split(' ').nth(1).unwrap_or_default().to_owned();
                match files.iter().find(|(p, _)| *p == path) {
                    Some((_, body)) => {
                        let _ = write!(
                            stream,
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        );
                        let _ = stream.write_all(body);
                    }
                    None => {
                        let _ = stream.write_all(
                            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        );
                    }
                }
            }
        });
        format!("http://127.0.0.1:{port}/index.json")
    }

    #[test]
    fn uses_only_signed_newer_indexes_and_keeps_them_offline() {
        let bytes = include_bytes!("catalog/test-index.json").to_vec();
        let sig = include_bytes!("catalog/test-index.json.sig").to_vec();
        let root = tempfile::tempdir().unwrap();
        let root = root.path();

        // A tampered index fails and changes nothing.
        let mut tampered = bytes.clone();
        tampered.extend_from_slice(b" ");
        let url = serve(vec![
            ("/index.json", tampered),
            ("/index.json.sig", sig.clone()),
        ]);
        let e = refresh_from(root, &url, TEST_PUBLIC_KEY).unwrap_err();
        assert_eq!(e.code(), "catalog_signature_invalid");
        assert!(catalog_status(root).serial.is_none());
        assert_eq!(
            catalog_status(root).error.unwrap()["code"],
            "catalog_signature_invalid"
        );
        // The wrong key fails too.
        let url = serve(vec![
            ("/index.json", bytes.clone()),
            ("/index.json.sig", sig.clone()),
        ]);
        assert_eq!(
            refresh_from(root, &url, PUBLIC_KEY).unwrap_err().code(),
            "catalog_signature_invalid"
        );
        // Offline: nothing changes.
        assert_eq!(
            refresh_from(root, "http://127.0.0.1:9/index.json", TEST_PUBLIC_KEY)
                .unwrap_err()
                .code(),
            "catalog_fetch_failed"
        );

        // The signed index is used, saved, and listed as the source.
        assert!(refresh_from(root, &url, TEST_PUBLIC_KEY).unwrap());
        let status = catalog_status(root);
        assert_eq!(status.serial, Some(5));
        assert!(status.error.is_none());
        assert_eq!(status.packages, ["docling"]);
        let docling = recipes::find("docling").unwrap().catalog();
        assert_eq!(docling["source"], "online");
        assert!(root.join("catalog/index.json").exists());
        // Same serial again: no change.
        assert!(!refresh_from(root, &url, TEST_PUBLIC_KEY).unwrap());

        // Back to the built-in catalog for other tests.
        *ACTIVE.lock().unwrap() = None;
        recipes::deactivate();
        assert_eq!(
            recipes::find("docling").unwrap().catalog()["source"],
            "bundled"
        );

        // Off keeps the setting; the saved index needs the real key to load.
        assert!(!set_online_catalog(root, false).unwrap().online);
        assert!(catalog_status(root).online.eq(&false));
        use_cached_catalog(root);
        assert!(
            catalog_status(root).serial.is_none(),
            "test key is not trusted"
        );
    }
}
