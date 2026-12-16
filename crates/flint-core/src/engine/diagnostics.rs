//! A diagnostics report a user can attach to a GitHub issue
//! (`flint doctor --bundle`, Settings → Copy diagnostics).
//!
//! One plain-text file: versions, the hardware check, every service's state
//! and last error, the runtime store, the catalog state, and the end of each
//! service log. Secrets are masked: the per-service secrets Flint generated,
//! values of keys and flags that name a key, token, secret or password,
//! common token formats, credentials in URLs, and the home folder.
use super::*;

/// Log lines included per service.
const LOG_LINES: usize = 150;

impl Engine {
    /// The diagnostics report, with secrets masked. `host` says which
    /// program made it (`desktop` or `cli`).
    pub fn diagnostics(&self, host: &str) -> String {
        let mut out = String::new();
        let mut line = |s: String| {
            out.push_str(&s);
            out.push('\n');
        };
        line("# Flint diagnostics".into());
        line(String::new());
        line(format!(
            "Flint {} ({host}), generated {} UTC",
            env!("CARGO_PKG_VERSION"),
            utc(now())
        ));
        line(format!(
            "Installed as: {}",
            serde_json::to_string(&flint_platform::install::current()).unwrap_or_default()
        ));
        line(format!("Data folder: {}", self.root.display()));
        line(String::new());
        line("## Hardware check".into());
        line("```json".into());
        line(serde_json::to_string_pretty(&doctor()).unwrap_or_default());
        line("```".into());
        line(String::new());
        let views: Vec<View> = {
            let state = self.state();
            let mut v: Vec<View> = state.values().map(|e| e.view.clone()).collect();
            v.sort_by(|a, b| a.config.id.cmp(&b.config.id));
            v
        };
        line(format!("## Services ({})", views.len()));
        for v in &views {
            let c = &v.config;
            line(format!(
                "- {} · {} {} · {} · port {} · {}",
                c.id,
                c.recipe,
                c.version,
                c.runtime.as_deref().unwrap_or("own environment"),
                c.port,
                v.status
            ));
            line(format!(
                "  installed: {}, start with Flint: {}, restarts if it stops: {}",
                c.installed,
                c.auto_start,
                c.restarts()
            ));
            if let Some(stage) = &v.stage {
                line(format!("  stage: {}", stage.render("en")));
            }
            if let Some(error) = &v.error {
                line(format!(
                    "  error [{}]: {}",
                    error.code(),
                    error.render("en")
                ));
            }
            if recipes::find(&c.recipe).is_none() {
                line(format!("  command: {}", v.command_preview));
            }
        }
        line(String::new());
        line("## Runtimes".into());
        match self.runtimes() {
            Ok(list) if list.is_empty() => line("none".into()),
            Ok(list) => {
                for r in list {
                    line(format!(
                        "- {} · {:.2} GB · {}{}",
                        r.id,
                        r.total_bytes as f64 / 1e9,
                        r.state,
                        if r.installed {
                            ""
                        } else {
                            " · not fully installed"
                        }
                    ));
                }
            }
            Err(e) => line(format!("unavailable: {}", e.render("en"))),
        }
        line(String::new());
        line("## App catalog".into());
        line(serde_json::to_string(&self.catalog_status()).unwrap_or_default());
        for v in &views {
            line(String::new());
            line(format!("## Log: {} (last {LOG_LINES} lines)", v.config.id));
            line("```text".into());
            let text = fs::read_to_string(self.instance_dir(&v.config.id).join("service.log"))
                .unwrap_or_default();
            let lines: Vec<&str> = text.lines().collect();
            for l in &lines[lines.len().saturating_sub(LOG_LINES)..] {
                line((*l).to_owned());
            }
            line("```".into());
        }
        let secrets: Vec<String> = views
            .iter()
            .filter_map(|v| fs::read_to_string(self.instance_dir(&v.config.id).join("secret")).ok())
            .flat_map(|s| {
                s.lines()
                    .map(|l| l.split_once('=').map_or(l, |(_, v)| v).trim().to_owned())
                    .collect::<Vec<_>>()
            })
            .collect();
        mask(&out, &secrets, flint_platform::dirs::home().as_deref())
    }
}

/// `YYYY-MM-DD HH:MM` for Unix seconds.
fn utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let (h, m) = ((secs % 86_400) / 3600, (secs % 3600) / 60);
    // Civil from days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(mo <= 2);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{m:02}")
}

const MASK: &str = "[masked]";

/// Whether a key or flag name says its value is secret.
fn secret_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    [
        "key",
        "token",
        "secret",
        "password",
        "passwd",
        "auth",
        "credential",
    ]
    .iter()
    .any(|w| n.contains(w))
        && !n.ends_with("_path")
        && !n.ends_with("file")
}

/// Mask secrets in `text`: the given values, `NAME=value` / `"name": "value"`
/// / `--name value` when the name says secret, bearer and common API tokens,
/// `user:pass@` in URLs, and the home folder.
pub(crate) fn mask(text: &str, secrets: &[String], home: Option<&Path>) -> String {
    let mut text = text.to_owned();
    for s in secrets.iter().filter(|s| s.len() >= 6) {
        text = text.replace(s.as_str(), MASK);
    }
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        out.push_str(&mask_line(line));
        out.push('\n');
    }
    if let Some(home) = home
        .map(|h| h.display().to_string())
        .filter(|h| h.len() > 1)
    {
        out = out.replace(&home, "~");
    }
    out
}

fn mask_line(line: &str) -> String {
    let words: Vec<&str> = line.split(' ').collect();
    let mut out: Vec<String> = Vec::with_capacity(words.len());
    let mut hide_next = false;
    for word in words {
        if hide_next && !word.is_empty() {
            out.push(MASK.into());
            hide_next = false;
            continue;
        }
        let w = word.trim_matches(|c: char| matches!(c, '"' | '\'' | ',' | ';'));
        let lower = w.to_ascii_lowercase();
        let masked = if let Some((name, value)) = w
            .split_once('=')
            .filter(|(n, v)| !v.is_empty() && secret_name(n.trim_start_matches('-')))
        {
            let _ = value;
            Some(word.replacen(w, &format!("{name}={MASK}"), 1))
        } else if w.starts_with("--") && secret_name(w) {
            hide_next = true;
            None
        } else if w.ends_with(':') && secret_name(w.trim_end_matches(':')) {
            // "api_key": "value" or Authorization: Bearer x: hide the rest.
            out.push(word.to_owned());
            out.push(MASK.into());
            return out.join(" ");
        } else if lower == "bearer" {
            hide_next = true;
            None
        } else if ["hf_", "sk-", "ghp_", "github_pat_", "glpat-", "xoxb-"]
            .iter()
            .any(|p| w.starts_with(p) && w.len() >= 20)
        {
            Some(word.replacen(w, MASK, 1))
        } else if let Some(at) = w.find('@').filter(|_| w.contains("://")) {
            // https://user:pass@host -> https://[masked]@host
            let scheme = w.find("://").unwrap() + 3;
            (at > scheme && w[scheme..at].contains(':'))
                .then(|| word.replacen(&w[scheme..at], MASK, 1))
        } else {
            None
        };
        out.push(masked.unwrap_or_else(|| word.to_owned()));
    }
    out.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_masked() {
        let home = Path::new("/home/ana");
        let text = [
            "SEARXNG_SECRET=abcdef123456 started",
            "OPENAI_API_KEY=sk-live-0123456789abcdefghij path=/home/ana/x",
            "run --api-key hunter22 --port 8000",
            "\"api_key\": \"zzz999\", \"port\": 1",
            "Authorization: Bearer eyJhbGciOi",
            "token hf_abcdefghijklmnopqrstuvwxyz used",
            "fetch https://bob:pw@example.com/x",
            "generated s3cr3t-value-here",
            "MODEL_PATH=/models/a.gguf KEY_FILE=/x",
        ]
        .join("\n");
        let got = mask(&text, &["s3cr3t-value-here".into()], Some(home));
        for leaked in [
            "abcdef123456",
            "sk-live",
            "hunter22",
            "zzz999",
            "eyJhbGciOi",
            "hf_abc",
            "bob:pw",
            "s3cr3t",
            "/home/ana",
        ] {
            assert!(!got.contains(leaked), "{leaked} leaked:\n{got}");
        }
        assert!(got.contains("--port 8000"), "{got}");
        assert!(got.contains("path=~/x"), "{got}");
        assert!(
            got.contains("MODEL_PATH=/models/a.gguf KEY_FILE=/x"),
            "{got}"
        );
        assert!(got.contains("https://[masked]@example.com/x"), "{got}");
    }

    #[test]
    fn the_report_names_services_and_masks_their_secret() {
        let root = tempfile::tempdir().unwrap();
        let engine = Engine::new(root.path().to_path_buf(), root.path().join("no-uv")).unwrap();
        let id = engine.add_release("docling", "1.42.0").unwrap();
        fs::create_dir_all(engine.instance_dir(&id)).unwrap();
        fs::write(
            engine.instance_dir(&id).join("secret"),
            "X_SECRET=verysecret123\n",
        )
        .unwrap();
        engine.log(&id, "using verysecret123 now");
        let report = engine.diagnostics("cli");
        assert!(report.contains("# Flint diagnostics"));
        assert!(
            report.contains(&format!("- {id} · docling 1.42.0")),
            "{report}"
        );
        assert!(report.contains("## Log: "), "{report}");
        assert!(!report.contains("verysecret123"), "{report}");
        assert_eq!(utc(0), "1970-01-01 00:00");
        assert_eq!(utc(1_797_264_394), "2026-12-14 16:06");
        engine.shutdown();
    }
}
