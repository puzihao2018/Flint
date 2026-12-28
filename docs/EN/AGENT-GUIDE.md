---
name: flint
description: Find, install, start and call local AI tools and MCP servers on this computer through Flint's `flint` command line. Use it when a task needs a local document parser, speech, search, LLM or MCP server, or when the person mentions Flint.
---

# Using local tools through Flint (for coding agents)

Flint runs local AI tools and servers (document parsers, speech, search, LLM servers, MCP servers) as services on this computer. You drive it with the `flint` command; the person sees the same services in the Flint app. Print this guide any time with `flint agent-guide`. To keep it at hand, save it as a skill (for example `.claude/skills/flint/SKILL.md`) or paste it into your instructions file (`AGENTS.md`, `CLAUDE.md`).

Rules:
- Always pass `--json`. Each command prints exactly one JSON value on stdout; errors are `{"error": {"code", "message", "params"}}` with a non-zero exit code.
- `start`, `stop`, `install` and `switch` wait until they are done. Give long installs time: `--timeout 1800`.
- Services belong to the person. Ask before installing something large (the catalog lists sizes), removing a service or version, or changing a port.
- Never edit files in Flint's data folder; use the commands below.

## 1. Find a tool

- `flint catalog --json` lists every package: `id`, `name`, `description`, `releases` (each with a `version`), `availability` (whether it runs on this computer, and which build), `usage` and `protocol` (`http-api` or `mcp-http`).
- `flint status --json` lists the services already set up, with their `status` and `endpoint`. Reuse one when it fits.

## 2. Set it up

```sh
flint add-release --json <package> <version>     # registers it; prints {"id", "endpoint", "port"}
flint install --json <id> --timeout 1800        # downloads and installs; can take minutes
```

## 3. Start it and wait until it is healthy

```sh
flint start --json <id> --timeout 600
```

This returns once the health check passes, with `status: "running"` and the `endpoint` (such as `http://127.0.0.1:5001`). Exit code 4 means the timeout passed first; check again with `flint get --json <id>`.

## 4. Use it

- `flint get --json <id>` gives `endpoint`, and `usage`: `open` (pages such as API docs, with full `url`s) and `examples` (copyable commands with the address filled in). Start from those examples.
- MCP services (`protocol: "mcp-http"`): `flint mcp-config <id>` prints a ready `mcpServers` entry for your MCP client.

## 5. When something goes wrong

- `flint logs <id>` prints the service's recent log (`-f` follows it).
- The `code` says what happened; the `message` is plain English for the person:

| Code | What to do |
|---|---|
| `not_running` | No Flint manages this data folder (exit code 3). Ask the person to open the Flint app, or run `flint serve` in the background yourself. |
| `port_in_use` | Another program holds the port. `params.suggestedPort` names a free one: run `flint port <id> <suggestedPort>`, then start again. |
| `port_in_use_by` | Same as `port_in_use`, and `params` names the program holding the port. |
| `startup_failed` | The service exited or never became healthy. Read `flint logs <id>` and report what it says; don't retry in a loop. |
| `fail_no_network` | No internet connection. Fix or wait for the connection, then repeat the same command: finished downloads are kept. |
| `fail_download_interrupted` | A download broke off. Repeat the same command; it resumes where it stopped. |
| `fail_disk_full` | Not enough disk space (`params.free`, `params.folder`). `flint runtime ls` shows what uses space; ask the person before removing anything. |
| `fail_missing_library` | A system library is missing (`params.library`). `params.hint` is the command that installs it; ask the person to run it. |
| `switch_rolled_back` | The new version failed its check, so Flint switched back by itself. The service runs the old version; read the reason in the message. |
| `stop_before_edit` | Stop the service before changing its port or settings. |

Exit codes: 0 success, 1 Flint refused or the service failed, 2 invalid command line, 3 no Flint running for this data folder, 4 `--timeout` passed.

`flint doctor --json` describes this computer (OS, GPUs, the builds Flint can install); `flint doctor --bundle` writes a diagnostics report the person can attach to a GitHub issue. `flint runtime ls` shows installed versions and their size.

## 6. Versions and stopping

- `flint versions --json <id>` lists versions; `flint switch --json <id> <version>` switches and checks the new one, switching back by itself if it fails.
- `flint stop --json <id>` when you are done, unless the person wants it kept running.
- On a computer without the app (a server, CI), run `flint serve` in the background first.

## Command reference

Generated from `flint --help`; `flint <command> --help` gives the details.

- `flint status`: List services and their state (the default).
- `flint get`: Show one service in full.
- `flint start`: Start a service and wait until it is healthy.
- `flint stop`: Stop a service and wait until it has exited.
- `flint install`: Run a service's install steps and wait for them to finish.
- `flint versions`: List the versions a built-in service can switch to: installed ones switch without a download; "new data folder" ones start with an empty data folder (the current one is kept for switching back); "copies data" ones upgrade a copy of it one way and need --allow-data-copy.
- `flint switch`: Switch a built-in service to another version, keeping its ID, port, settings and data, e.g. `flint switch mineru 4.0.12` or `flint switch llama-cpp 1.1.1+cpu`.
- `flint update`: Update built-in services to their newest release (a version switch that rolls back by itself on failure).
- `flint update-policy`: What a built-in service does about new releases: `notify` (show "Update available"), `auto-patch` (also apply patch-only updates when Flint starts) or `off`.
- `flint acknowledge`: Clear the record left when Flint quit while a service was running.
- `flint connect`: Let a service use another one, e.g. `flint connect open-webui llama-cpp`.
- `flint option`: Turn one of a service's settings on or off (see `flint catalog` for a package's settings), e.g. `flint option open-webui keep-admin-settings on`.
- `flint auto-start`: Start a service whenever Flint (the app or `flint serve`) starts, or stop doing so.
- `flint auto-restart`: Restart a service when it stops unexpectedly (`on` by default for catalog tools, `off` for your own apps).
- `flint in-start-all`: Put a service in Start all (`on`, the default) or leave it out.
- `flint model`: Choose the model a built-in service loads (e.g. llama.cpp): an absolute path to a model file, or a Hugging Face repository id such as `ggml-org/gemma-3-1b-it-GGUF`.
- `flint port`: Move a service to another port (it must be stopped).
- `flint mcp-config`: Print a paste-ready MCP client entry (`mcpServers`) for an MCP service, e.g. Playwright MCP.
- `flint logs`: Print a service's recent log, or follow it with -f.
- `flint add`: Register an app from a launcher.yaml.
- `flint catalog`: List the packages and their releases, and where each comes from (`source`: built into Flint, or the signed online catalog).
- `flint catalog-online`: Show where the catalog comes from, or turn the daily online catalog check on or off.
- `flint doctor`: Describe this machine: OS, CPU architecture, GPUs, the GPU interfaces available and the runtime variants Flint can install.
- `flint runtime`: Inspect the runtime store: installed environments per package, version and hardware variant.
- `flint add-release`: Register a built-in release, e.g. `flint add-release mineru 4.1.2`.
- `flint remove`: Unregister a service.
- `flint events`: Print every change as one JSON line until interrupted.
- `flint call`: Send a raw request, e.g. `flint call get '{"id":"..."}'`.
- `flint serve`: Host the engine without the desktop app, until Ctrl-C or SIGTERM.
- `flint agent-guide`: Print a short guide for coding agents: find, install, start and use a tool, and what each error code means.
- `flint recipe`: Write, lock and test data recipes for the catalog (contributors).
