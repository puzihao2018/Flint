//! `flint agent-guide`: a short guide for coding agents, built from the real
//! command set. Every command it names is looked up in the CLI definition
//! (a missing one fails the tests), and the reference at the end is
//! generated from it, so the guide can't drift from what `flint` accepts.
//! docs/EN/AGENT-GUIDE.md is this output; a test keeps the two equal.
use clap::CommandFactory;
use std::fmt::Write;

/// The error codes the guide explains, with what an agent should do next.
/// A test checks that each one exists in the engine's messages.
pub const ERRORS: &[(&str, &str)] = &[
    ("not_running", "No Flint manages this data folder (exit code 3). Ask the person to open the Flint app, or run `flint serve` in the background yourself."),
    ("port_in_use", "Another program holds the port. `params.suggestedPort` names a free one: run `flint port <id> <suggestedPort>`, then start again."),
    ("port_in_use_by", "Same as `port_in_use`, and `params` names the program holding the port."),
    ("startup_failed", "The service exited or never became healthy. Read `flint logs <id>` and report what it says; don't retry in a loop."),
    ("fail_no_network", "No internet connection. Fix or wait for the connection, then repeat the same command: finished downloads are kept."),
    ("fail_download_interrupted", "A download broke off. Repeat the same command; it resumes where it stopped."),
    ("fail_disk_full", "Not enough disk space (`params.free`, `params.folder`). `flint runtime ls` shows what uses space; ask the person before removing anything."),
    ("fail_missing_library", "A system library is missing (`params.library`). `params.hint` is the command that installs it; ask the person to run it."),
    ("switch_rolled_back", "The new version failed its check, so Flint switched back by itself. The service runs the old version; read the reason in the message."),
    ("stop_before_edit", "Stop the service before changing its port or settings."),
];

/// `flint <name>`, after checking that the CLI has that (sub)command.
fn cmd(name: &str) -> String {
    let mut c = crate::Cli::command();
    for part in name.split(' ') {
        c = c
            .find_subcommand(part)
            .unwrap_or_else(|| panic!("agent guide names `flint {name}`, which does not exist"))
            .clone();
    }
    format!("flint {name}")
}

pub fn guide() -> String {
    let catalog = cmd("catalog");
    let status = cmd("status");
    let add_release = cmd("add-release");
    let install = cmd("install");
    let start = cmd("start");
    let get = cmd("get");
    let mcp = cmd("mcp-config");
    let logs = cmd("logs");
    let stop = cmd("stop");
    let versions = cmd("versions");
    let switch = cmd("switch");
    let doctor = cmd("doctor");
    // Named in the error table below.
    cmd("port");
    let serve = cmd("serve");
    let runtime_ls = cmd("runtime ls");
    let mut out = format!(
        r#"---
name: flint
description: Find, install, start and call local AI tools and MCP servers on this computer through Flint's `flint` command line. Use it when a task needs a local document parser, speech, search, LLM or MCP server, or when the person mentions Flint.
---

# Using local tools through Flint (for coding agents)

Flint runs local AI tools and servers (document parsers, speech, search, LLM servers, MCP servers) as services on this computer. You drive it with the `flint` command; the person sees the same services in the Flint app. Print this guide any time with `flint agent-guide`. To keep it at hand, save it as a skill (for example `.claude/skills/flint/SKILL.md`) or paste it into your instructions file (`AGENTS.md`, `CLAUDE.md`).

Rules:
- Always pass `--json`. Each command prints exactly one JSON value on stdout; errors are `{{"error": {{"code", "message", "params"}}}}` with a non-zero exit code.
- `start`, `stop`, `install` and `switch` wait until they are done. Give long installs time: `--timeout 1800`.
- Services belong to the person. Ask before installing something large (the catalog lists sizes), removing a service or version, or changing a port.
- Never edit files in Flint's data folder; use the commands below.

## 1. Find a tool

- `{catalog} --json` lists every package: `id`, `name`, `description`, `releases` (each with a `version`), `availability` (whether it runs on this computer, and which build), `usage` and `protocol` (`http-api` or `mcp-http`).
- `{status} --json` lists the services already set up, with their `status` and `endpoint`. Reuse one when it fits.

## 2. Set it up

```sh
{add_release} --json <package> <version>     # registers it; prints {{"id", "endpoint", "port"}}
{install} --json <id> --timeout 1800        # downloads and installs; can take minutes
```

## 3. Start it and wait until it is healthy

```sh
{start} --json <id> --timeout 600
```

This returns once the health check passes, with `status: "running"` and the `endpoint` (such as `http://127.0.0.1:5001`). Exit code 4 means the timeout passed first; check again with `{get} --json <id>`.

## 4. Use it

- `{get} --json <id>` gives `endpoint`, and `usage`: `open` (pages such as API docs, with full `url`s) and `examples` (copyable commands with the address filled in). Start from those examples.
- MCP services (`protocol: "mcp-http"`): `{mcp} <id>` prints a ready `mcpServers` entry for your MCP client.

## 5. When something goes wrong

- `{logs} <id>` prints the service's recent log (`-f` follows it).
- The `code` says what happened; the `message` is plain English for the person:

"#
    );
    out.push_str("| Code | What to do |\n|---|---|\n");
    for (code, what) in ERRORS {
        writeln!(out, "| `{code}` | {what} |").unwrap();
    }
    write!(
        out,
        r#"
Exit codes: 0 success, 1 Flint refused or the service failed, 2 invalid command line, 3 no Flint running for this data folder, 4 `--timeout` passed.

`{doctor} --json` describes this computer (OS, GPUs, the builds Flint can install); `{doctor} --bundle` writes a diagnostics report the person can attach to a GitHub issue. `{runtime_ls}` shows installed versions and their size.

## 6. Versions and stopping

- `{versions} --json <id>` lists versions; `{switch} --json <id> <version>` switches and checks the new one, switching back by itself if it fails.
- `{stop} --json <id>` when you are done, unless the person wants it kept running.
- On a computer without the app (a server, CI), run `{serve}` in the background first.

## Command reference

Generated from `flint --help`; `flint <command> --help` gives the details.

"#
    )
    .unwrap();
    let cli = crate::Cli::command();
    for sub in cli.get_subcommands() {
        let name = sub.get_name();
        if name == "help" {
            continue;
        }
        let about = sub.get_about().map(|a| a.to_string()).unwrap_or_default();
        writeln!(out, "- `flint {name}`: {}", first_sentence(&about)).unwrap();
    }
    out
}

/// The first sentence of a command's help, not cut at "e.g." or "i.e.".
fn first_sentence(about: &str) -> String {
    let about = about.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut from = 0;
    while let Some(i) = about[from..].find(". ") {
        let end = from + i;
        if about[..end].ends_with("e.g") || about[..end].ends_with("i.e") {
            from = end + 2;
            continue;
        }
        return about[..=end].to_string();
    }
    // clap drops the final full stop of a one-sentence help.
    if about.ends_with('.') {
        about
    } else {
        about + "."
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_error_code_exists_in_the_engine_messages() {
        let messages: serde_json::Value =
            serde_json::from_str(include_str!("../../flint-core/messages.json")).unwrap();
        for (code, _) in ERRORS {
            assert!(
                *code == "not_running" || messages.get(code).is_some(),
                "{code} is not an engine message"
            );
        }
    }

    #[test]
    fn sentences_do_not_stop_at_abbreviations() {
        assert_eq!(
            first_sentence("Register a release, e.g. `flint add-release mineru 4.1.2`. See more."),
            "Register a release, e.g. `flint add-release mineru 4.1.2`."
        );
        assert_eq!(first_sentence("One line."), "One line.");
    }

    #[test]
    fn every_command_has_help() {
        for sub in crate::Cli::command().get_subcommands() {
            assert!(
                sub.get_about().is_some(),
                "`flint {}` has no help text",
                sub.get_name()
            );
        }
    }

    #[test]
    fn the_docs_copy_matches_the_command() {
        // Windows checkouts may turn the file's line endings into CRLF.
        let docs = include_str!("../../../docs/EN/AGENT-GUIDE.md").replace("\r\n", "\n");
        assert!(
            docs == guide(),
            "docs/EN/AGENT-GUIDE.md is out of date: run `cargo run -q -p flint-cli -- agent-guide > docs/EN/AGENT-GUIDE.md`"
        );
    }
}
