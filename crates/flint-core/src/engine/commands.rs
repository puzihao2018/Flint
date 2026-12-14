//! Argument boundaries are preserved; structured arguments are never shell source.
use super::{Config, Engine, Result};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, process::Command};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandSpec {
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}
impl CommandSpec {
    pub fn validate(&self) -> Result<()> {
        if self.program.trim().is_empty()
            || self.program.contains(['\0', '\n', '\r'])
            || self.program.contains("${")
        {
            return Err(msg!("program_invalid"));
        }
        for (key, value) in &self.env {
            if key.is_empty()
                || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                || key.as_bytes()[0].is_ascii_digit()
                || key.to_ascii_uppercase().starts_with("LAUNCHER_")
            {
                return Err(msg!("env_name_invalid"));
            }
            validate_template(value)?;
        }
        for arg in &self.args {
            validate_template(arg)?;
        }
        Ok(())
    }
    pub fn preview(&self) -> String {
        // JSON is a display format, not an executable shell command.
        serde_json::to_string_pretty(self).unwrap()
    }
}
fn validate_template(value: &str) -> Result<()> {
    if value.contains('\0') {
        return Err(msg!("argument_has_nul"));
    }
    let mut rest = value;
    while let Some((_, tail)) = rest.split_once("${") {
        let (key, suffix) = tail
            .split_once('}')
            .ok_or_else(|| msg!("placeholder_unclosed"))?;
        if !["port", "host", "dataDir", "cacheDir"].contains(&key) {
            return Err(msg!(
                "placeholder_unsupported",
                placeholder = format!("${{{key}}}")
            ));
        }
        rest = suffix;
    }
    Ok(())
}
impl Engine {
    /// Fill in `${port}`, `${host}`, `${dataDir}`, `${cacheDir}`,
    /// `${sourceDir}` (a source recipe's unpacked tree) and `${secret}` in a
    /// validated template. Single pass: replacement values are never
    /// interpreted again.
    pub(super) fn expand(&self, c: &Config, value: &str) -> String {
        let mut output = String::new();
        let mut rest = value;
        while let Some((prefix, tail)) = rest.split_once("${") {
            let Some((key, suffix)) = tail.split_once('}') else {
                break;
            };
            output.push_str(prefix);
            output.push_str(&match key {
                "port" => c.port.to_string(),
                "host" => "127.0.0.1".into(),
                "dataDir" => self.instance_dir(&c.id).join("data").display().to_string(),
                "cacheDir" => self.cache_dir(&c.id).display().to_string(),
                "sourceDir" => self.runtime_dir(c).join("source").display().to_string(),
                "secret" => self.instance_secret(&c.id),
                other => format!("${{{other}}}"),
            });
            rest = suffix;
        }
        output.push_str(rest);
        output
    }
    /// A random secret for this service, made on first use and kept in its
    /// instance folder (owner-only on Unix), so it survives restarts and
    /// version switches. Callers put it in the environment, never in logs.
    pub(super) fn instance_secret(&self, id: &str) -> String {
        let path = self.instance_dir(id).join("secret");
        if let Ok(secret) = std::fs::read_to_string(&path) {
            if secret.trim().len() >= 32 {
                return secret.trim().to_owned();
            }
        }
        let secret = format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        let _ = std::fs::create_dir_all(self.instance_dir(id));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        if let Ok(mut file) = options.open(&path) {
            use std::io::Write;
            let _ = file.write_all(secret.as_bytes());
        }
        secret
    }
    pub(super) fn structured_command(&self, c: &Config, spec: &CommandSpec) -> Result<Command> {
        spec.validate()?;
        let expand = |value: &str| self.expand(c, value);
        let args: Vec<_> = spec.args.iter().map(|v| expand(v)).collect();
        // Resolve the program like the user's terminal would (login PATH on
        // Unix, PATHEXT on Windows); arguments stay data, never shell source.
        let mut cmd = flint_platform::shell::program(&spec.program);
        cmd.args(args).current_dir(&c.cwd);
        cmd.envs(spec.env.iter().map(|(k, v)| (k, expand(v))));
        Ok(cmd)
    }
}
