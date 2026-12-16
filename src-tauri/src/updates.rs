//! Self-update from GitHub releases.
//!
//! Flint publishes every build as a GitHub release. A release that supports
//! in-app updates carries a `latest.json` manifest plus a signed archive per
//! platform (see `scripts/updater-manifest.py`). Flint asks the GitHub API for
//! the newest published release that has a manifest, then lets the Tauri
//! updater fetch that manifest, download the archive and verify its minisign
//! signature against the public key compiled into the app before anything is
//! installed. Drafts are never offered, so a release reaches users only once
//! it has been reviewed and published.
//!
//! A Linux `.deb` install is the exception: apt updates it from Flint's apt
//! repository, so Flint only says that a newer version exists and which
//! command installs it, and never replaces itself.
use flint_core::{engine::Engine, message::Message, msg};
use flint_platform::install::{self, UpdatedBy};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

const REPOSITORY: &str = "puzihao2018/Flint";
const MANIFEST: &str = "latest.json";
/// Every Flint build is still published as a GitHub prerelease, so they count.
const INCLUDE_PRERELEASES: bool = true;
const FIRST_CHECK_DELAY: Duration = Duration::from_secs(20);
const CHECK_INTERVAL: Duration = Duration::from_secs(12 * 60 * 60);

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum UpdateState {
    /// Nothing checked yet in this session.
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    Installing,
    /// This build has no updater public key, so it cannot verify updates.
    Unconfigured,
    Failed,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    pub state: UpdateState,
    pub current: String,
    pub version: Option<String>,
    pub notes: Option<String>,
    pub release_url: Option<String>,
    pub downloaded: u64,
    pub total: Option<u64>,
    pub error: Option<Message>,
    /// Unix seconds of the last finished check.
    pub checked_at: Option<u64>,
    /// "apt" when the system package manager updates this install; Flint
    /// then offers no download or install of its own.
    pub managed_by: Option<String>,
    /// The command that installs the update, for installs Flint does not update.
    pub update_command: Option<String>,
}

#[derive(Default)]
pub struct Updates {
    status: Mutex<UpdateStatus>,
    pending: Mutex<Option<Update>>,
    busy: AtomicBool,
}

#[derive(Debug, Deserialize)]
pub struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    html_url: String,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}
#[derive(Debug, Deserialize)]
pub struct GithubAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, PartialEq)]
pub struct Candidate {
    pub version: Version,
    pub manifest: String,
    pub page: String,
}

/// Picks the newest published release that ships an update manifest.
pub fn newest_release(releases: &[GithubRelease], prereleases: bool) -> Option<Candidate> {
    releases
        .iter()
        .filter(|r| !r.draft && (prereleases || !r.prerelease))
        .filter_map(|r| {
            let version = Version::parse(r.tag_name.trim_start_matches('v')).ok()?;
            let asset = r.assets.iter().find(|a| a.name == MANIFEST)?;
            Some(Candidate {
                version,
                manifest: asset.browser_download_url.clone(),
                page: r.html_url.clone(),
            })
        })
        .max_by(|a, b| a.version.cmp(&b.version))
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

fn configured(app: &AppHandle) -> bool {
    app.config()
        .plugins
        .0
        .get("updater")
        .and_then(|c| c.get("pubkey"))
        .and_then(|k| k.as_str())
        .is_some_and(|k| !k.trim().is_empty())
}

fn fetch_releases() -> Result<Vec<GithubRelease>, Message> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent(concat!("Flint/", env!("CARGO_PKG_VERSION")))
        .build()
        .and_then(|c| {
            c.get(format!(
                "https://api.github.com/repos/{REPOSITORY}/releases?per_page=30"
            ))
            .header("Accept", "application/vnd.github+json")
            .send()
        })
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.json())
        .map_err(Message::raw)
}

impl Updates {
    pub fn new() -> Self {
        let install = install::current();
        let updates = Self::default();
        {
            let mut status = updates.status.lock().unwrap();
            if install.updated_by == UpdatedBy::Apt {
                status.managed_by = Some("apt".into());
                status.update_command = install.update_command.clone();
            }
        }
        updates
    }
    fn managed_by_apt(&self) -> bool {
        self.status.lock().unwrap().managed_by.is_some()
    }
    pub fn status(&self) -> UpdateStatus {
        self.status.lock().unwrap().clone()
    }
    fn publish(&self, app: &AppHandle, change: impl FnOnce(&mut UpdateStatus)) {
        let snapshot = {
            let mut status = self.status.lock().unwrap();
            change(&mut status);
            status.clone()
        };
        let _ = app.emit("update-status", snapshot);
    }
}

/// Looks for a newer release. Safe to call at any time; overlapping calls and
/// calls during a download return the current status unchanged.
pub async fn check(app: AppHandle) -> UpdateStatus {
    let updates = app.state::<Updates>();
    let current = app.package_info().version.to_string();
    if updates.managed_by_apt() {
        return check_apt(&app, current).await;
    }
    if !configured(&app) {
        updates.publish(&app, |s| {
            s.state = UpdateState::Unconfigured;
            s.current = current;
        });
        return updates.status();
    }
    if updates.busy.swap(true, Ordering::SeqCst) {
        return updates.status();
    }
    updates.publish(&app, |s| {
        s.state = UpdateState::Checking;
        s.current = current.clone();
        s.error = None;
    });
    let result = find_update(&app).await;
    let mut pending = updates.pending.lock().unwrap();
    match result {
        Ok(Some((update, page))) => {
            let version = update.version.clone();
            let notes = update.body.clone();
            *pending = Some(update);
            updates.publish(&app, |s| {
                s.state = UpdateState::Available;
                s.version = Some(version);
                s.notes = notes;
                s.release_url = Some(page);
                s.checked_at = Some(now());
            });
        }
        Ok(None) => {
            *pending = None;
            updates.publish(&app, |s| {
                s.state = UpdateState::UpToDate;
                s.version = None;
                s.notes = None;
                s.release_url = None;
                s.checked_at = Some(now());
            });
        }
        Err(error) => updates.publish(&app, |s| {
            s.state = UpdateState::Failed;
            s.error = Some(msg!("update.check_failed", error = error));
            s.checked_at = Some(now());
        }),
    }
    drop(pending);
    updates.busy.store(false, Ordering::SeqCst);
    updates.status()
}

/// For installs apt updates: only finds whether a newer release exists, so
/// Flint can show the apt command. Nothing is downloaded.
async fn check_apt(app: &AppHandle, current: String) -> UpdateStatus {
    let updates = app.state::<Updates>();
    if updates.busy.swap(true, Ordering::SeqCst) {
        return updates.status();
    }
    updates.publish(app, |s| {
        s.state = UpdateState::Checking;
        s.current = current;
        s.error = None;
    });
    let result = tauri::async_runtime::spawn_blocking(fetch_releases)
        .await
        .map_err(Message::raw)
        .and_then(|r| r);
    let installed = app.package_info().version.clone();
    updates.publish(app, |s| {
        s.checked_at = Some(now());
        match result {
            Ok(releases) => match newest_release(&releases, INCLUDE_PRERELEASES)
                .filter(|c| c.version > installed)
            {
                Some(candidate) => {
                    s.state = UpdateState::Available;
                    s.version = Some(candidate.version.to_string());
                    s.release_url = Some(candidate.page);
                }
                None => {
                    s.state = UpdateState::UpToDate;
                    s.version = None;
                    s.release_url = None;
                }
            },
            Err(error) => {
                s.state = UpdateState::Failed;
                s.error = Some(msg!("update.check_failed", error = error));
            }
        }
    });
    updates.busy.store(false, Ordering::SeqCst);
    updates.status()
}

async fn find_update(app: &AppHandle) -> Result<Option<(Update, String)>, Message> {
    let releases = tauri::async_runtime::spawn_blocking(fetch_releases)
        .await
        .map_err(Message::raw)??;
    let Some(candidate) = newest_release(&releases, INCLUDE_PRERELEASES) else {
        return Ok(None);
    };
    if candidate.version <= app.package_info().version {
        return Ok(None);
    }
    let manifest = candidate
        .manifest
        .parse()
        .map_err(|_| msg!("update.invalid_address"))?;
    let update = app
        .updater_builder()
        .endpoints(vec![manifest])
        .and_then(|b| b.build())
        .map_err(Message::raw)?
        .check()
        .await
        .map_err(Message::raw)?;
    match update {
        // The manifest is not signed, only the archive is. Binding the manifest to
        // the release tag it was published under stops a mismatched manifest from
        // passing an older signed archive off as a newer version.
        Some(update) if update.version.trim_start_matches('v') != candidate.version.to_string() => {
            Err(msg!(
                "update.version_mismatch",
                manifest = &update.version,
                release = candidate.version.to_string()
            ))
        }
        Some(update) => Ok(Some((update, candidate.page))),
        None => Ok(None),
    }
}

/// Downloads and verifies the update found by the last check, installs it,
/// stops the managed services and relaunches Flint.
pub async fn install(app: AppHandle) -> Result<(), Message> {
    let updates = app.state::<Updates>();
    if updates.managed_by_apt() {
        let command = updates.status().update_command.unwrap_or_default();
        return Err(msg!("update.managed_by_apt", command = command));
    }
    let Some(update) = updates.pending.lock().unwrap().clone() else {
        return Err(msg!("update.nothing_to_install"));
    };
    if updates.busy.swap(true, Ordering::SeqCst) {
        return Err(msg!("update.in_progress"));
    }
    let result = download_and_install(&app, update).await;
    if let Err(error) = &result {
        updates.publish(&app, |s| {
            s.state = UpdateState::Failed;
            s.error = Some(error.clone());
        });
        updates.busy.store(false, Ordering::SeqCst);
    }
    result
}

async fn download_and_install(app: &AppHandle, update: Update) -> Result<(), Message> {
    let updates = app.state::<Updates>();
    updates.publish(app, |s| {
        s.state = UpdateState::Downloading;
        s.downloaded = 0;
        s.total = None;
        s.error = None;
    });
    let mut downloaded = 0u64;
    let mut reported = 0u64;
    // `download` verifies the signature before returning the bytes.
    let bytes = update
        .download(
            |chunk, total| {
                downloaded += chunk as u64;
                // Report about every 1% so the UI is not flooded with events.
                if downloaded - reported >= total.unwrap_or(u64::MAX) / 100
                    || Some(downloaded) == total
                {
                    reported = downloaded;
                    updates.publish(app, |s| {
                        s.downloaded = downloaded;
                        s.total = total;
                    });
                }
            },
            || {},
        )
        .await
        .map_err(|e| msg!("update.download_failed", error = e.to_string()))?;
    updates.publish(app, |s| s.state = UpdateState::Installing);
    let engine = app.state::<Engine>().inner().clone();
    // Windows installers terminate this process themselves, so services stop
    // first there. Elsewhere the new bundle is swapped in while services keep
    // running, so a failed install leaves everything as it was.
    #[cfg(windows)]
    tauri::async_runtime::spawn_blocking({
        let engine = engine.clone();
        move || engine.shutdown()
    })
    .await
    .map_err(Message::raw)?;
    tauri::async_runtime::spawn_blocking(move || update.install(bytes))
        .await
        .map_err(Message::raw)?
        .map_err(|e| msg!("update.install_failed", error = e.to_string()))?;
    tauri::async_runtime::spawn_blocking(move || engine.shutdown())
        .await
        .map_err(Message::raw)?;
    app.restart();
}

/// Checks shortly after launch and then twice a day, while the user allows it.
pub fn schedule(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(FIRST_CHECK_DELAY);
        loop {
            // apt installs only get a notice, which has no setting of its own.
            let enabled = app.state::<Updates>().managed_by_apt()
                || app
                    .state::<crate::preferences::PreferenceStore>()
                    .get()
                    .check_updates;
            if enabled {
                tauri::async_runtime::block_on(check(app.clone()));
            }
            std::thread::sleep(CHECK_INTERVAL);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, draft: bool, prerelease: bool, manifest: bool) -> GithubRelease {
        let mut assets = vec![GithubAsset {
            name: "Flint.dmg".into(),
            browser_download_url: format!("https://example.test/{tag}/Flint.dmg"),
        }];
        if manifest {
            assets.push(GithubAsset {
                name: MANIFEST.into(),
                browser_download_url: format!("https://example.test/{tag}/latest.json"),
            });
        }
        GithubRelease {
            tag_name: tag.into(),
            draft,
            prerelease,
            html_url: format!("https://example.test/{tag}"),
            assets,
        }
    }

    #[test]
    fn picks_the_newest_published_release_with_a_manifest() {
        let releases = vec![
            release("v0.1.14", false, true, true),
            release("v0.1.16", true, true, true), // draft: not published yet
            release("v0.1.15", false, true, false), // built before updates existed
            release("v0.1.9", false, false, true),
            release("nightly", false, true, true), // not a version
        ];
        let newest = newest_release(&releases, true).unwrap();
        assert_eq!(newest.version, Version::new(0, 1, 14));
        assert_eq!(newest.manifest, "https://example.test/v0.1.14/latest.json");
        assert_eq!(newest.page, "https://example.test/v0.1.14");
        // Semantic, not lexical, ordering: 0.1.14 beats 0.1.9.
        assert_eq!(
            newest_release(&releases, false).unwrap().version,
            Version::new(0, 1, 9)
        );
        assert_eq!(newest_release(&[], true), None);
    }

    #[test]
    fn parses_the_github_release_payload() {
        let payload = r#"[{"tag_name":"v0.2.0","draft":false,"prerelease":true,
            "html_url":"https://github.com/puzihao2018/Flint/releases/tag/v0.2.0",
            "assets":[{"name":"latest.json","browser_download_url":"https://github.com/puzihao2018/Flint/releases/download/v0.2.0/latest.json","size":1}]}]"#;
        let releases: Vec<GithubRelease> = serde_json::from_str(payload).unwrap();
        assert_eq!(
            newest_release(&releases, INCLUDE_PRERELEASES)
                .unwrap()
                .version,
            Version::new(0, 2, 0)
        );
    }

    #[test]
    fn status_serializes_for_the_interface() {
        let status = UpdateStatus {
            state: UpdateState::UpToDate,
            current: "0.1.13".into(),
            ..Default::default()
        };
        let json = serde_json::to_value(status).unwrap();
        assert_eq!(json["state"], "upToDate");
        assert_eq!(json["releaseUrl"], serde_json::Value::Null);
    }
}
