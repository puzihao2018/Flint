# Command line and agent access

[简体中文](../CN/CLI.md)

The `flint` command drives the same Flint you see in the app. Scripts and coding agents use it to start a service, wait until it is healthy, read its logs, and stop it, without the GUI. Every command accepts `--json` for machine-readable output.

Exactly one process manages a data folder at a time: the Flint app, or `flint serve` on a machine without a desktop. `flint` talks to that process, so the app and the command line always show the same state. If `flint serve` already manages the folder when the app opens, the app attaches to it (quitting the app then leaves those services running) and takes over when `flint serve` exits. The other way round, `flint serve` waits and takes over when the app quits.

## Where `flint` is

The app ships `flint` next to itself. To put it on your PATH, use **Settings → Command line → Install command line tool** (no admin rights). On macOS and Linux it links `flint` into `/usr/local/bin` when you may write there, otherwise into `~/.local/bin`, which it adds to your shell profile (`~/.zprofile`, `~/.bash_profile` or `~/.profile`) if needed. On Windows it adds the install folder to your user `Path`. Open a new terminal afterwards. `flint doctor` says whether `flint` is on PATH.

- **macOS:** `/Applications/Flint.app/Contents/MacOS/flint`.
- **Windows:** `%LOCALAPPDATA%\Flint\flint.exe` (the install folder).
- **Linux:** `/usr/bin/flint` with the .deb package or apt. With the AppImage, build `flint` from source (`cargo install --path crates/flint-cli`).

## Commands

| Command | What it does |
|---|---|
| `flint` or `flint status` | List services with their status, port and address |
| `flint get <id>` | Show one service in full, including how to use it: pages to open and copyable examples (`usage` in `--json`) |
| `flint start <id>` | Start it and wait until its health check passes |
| `flint stop <id>` | Stop it and wait until it has exited |
| `flint install <id>` | Run its install steps and wait for them to finish |
| `flint logs <id> [-f]` | Print its recent log, or follow it |
| `flint add <launcher.yaml>` | Register an app from a manifest. Nothing runs until you start it. |
| `flint catalog [--refresh]` | List the packages, their releases and which are registered. Each package says its `tier` (`verified`: tested every week on every platform it lists; `community`) and `source` (`bundled`, or `online` with `indexSerial`). `--refresh` first checks for a newer signed online catalog and fails (exit 1) with the reason if it cannot get one. Works without a running Flint. |
| `flint catalog-online [on\|off]` | Show where the catalog comes from (`serial` of the online index in use, `checkedAt`, the last `error`, packages it carries and any it `skipped`), or turn the daily online check on or off. Off keeps the online catalog already in use. |
| `flint doctor` | Describe this machine: OS, CPU architecture, glibc, memory, GPUs with VRAM, the GPU interfaces available (Metal, CUDA, DirectML, Vulkan, ROCm), the runtime variants Flint can install, and the variant each built-in package uses. Works without a running Flint. |
| `flint doctor --bundle [FILE]` | Write a diagnostics report to attach to a GitHub issue: versions, this check, every service's state and last error, runtimes, the catalog state and the last 150 log lines per service. Secrets (generated keys, values of keys and flags named key, token, secret or password, common token formats, credentials in URLs) and your home folder are masked. Default file: `flint-diagnostics-<time>.txt` in the current folder. |
| `flint runtime ls` | List installed runtimes (one per package, version and hardware variant) with size, path, the services using them, last use, and `upToDate` (false when this Flint ships a newer lock for it) |
| `flint runtime get <package> <version>[+<variant>]` | Install a runtime ahead of time, e.g. before a switch. Waits; an installed, up-to-date runtime is left as it is |
| `flint runtime update [<runtime>]` | Reinstall runtimes installed from an older lock: one (`mineru/4.1.2+metal`) or all outdated ones |
| `flint runtime repair <runtime>` | Delete a runtime's environment and install it again from its lock |
| `flint runtime rm <runtime> [--data] [--services]` / `--unused` | Delete a runtime no service runs on, or every such one, with the models only that version uses. A version kept only for switching back can be removed (switching back downloads it again). `--data` also deletes service data parked in that version's data format. `--services` also removes the stopped services that run that version (with their data only with `--data`). Service data and download caches are otherwise kept; a runtime a service points at is refused (`runtime_in_use`, naming the services). `flint runtime ls` and `flint versions <id>` show sizes with models and who uses each version. Nothing is ever deleted automatically. |
| `flint add-release <package> <version>` | Register a built-in release as a new service, e.g. `flint add-release mineru 4.1.2`. To change an existing service's version, use `flint switch` instead. |
| `flint update [<id>] [--check] [--allow-breaking] [--allow-data-copy]` | Update built-in services to their newest release. `--check` only lists updates (`version`, `update.change` patch/minor/breaking and the release notes). Without an id, every service whose policy is not `off`; with one, that service. An update is a switch, so it rolls back the same way. Updates that change the API (`breaking`, e.g. MinerU 4.0 to 4.1) are refused (`update_breaking`) unless you add `--allow-breaking`. Updates that upgrade a copy of the data one way (`update.copiesData`) are refused (`switch_copies_data`) unless you add `--allow-data-copy`; never applied automatically. |
| `flint update-policy <id> notify\|auto-patch\|off` | What a built-in service does about new releases: show "Update available" (default), also apply patch-only updates when Flint starts, or show nothing |
| `flint versions <id>` | List the versions a built-in service can switch to: current, previous, installed (no download), and whether it keeps the data folder, copies it for a one-way upgrade (`copiesData`) or goes back to the data as it was before such an upgrade (`olderData`) |
| `flint switch <id> <version>[+<variant>] [--allow-data-copy]` | Switch a built-in service to another version, keeping its ID, port, settings and data, e.g. `flint switch mineru 4.0.12`. It stops the service, installs the version if needed, starts it and waits for the health check; if anything fails, Flint switches back by itself and the command exits 1 with the reason (`switch_rolled_back`). A service that was stopped is started for the check and stopped again. A version that upgrades a copy of the data one way (Open WebUI 0.14.3 after 0.14.0) needs `--allow-data-copy` (`switch_copies_data` otherwise): the current version keeps the original data, so switching back and rollback are safe, but changes made after switching don't carry back. |
| `flint remove <id>` | Unregister it, stopping it first. Add `--delete-data`, `--delete-environment` or `--delete-models` to delete files too. |
| `flint acknowledge <id>` | Clear the record left when Flint quit while it ran |
| `flint model <id> <path-or-repo>` | Choose the model a built-in service loads (llama.cpp): an absolute path to a `.gguf` file or a Hugging Face repository id; `--clear` removes it |
| `flint port <id> <port>` | Move a stopped service to another port. When a start fails because its port is taken, the error carries a free `suggestedPort` (in `--json` output under `error.params`) |
| `flint mcp-config <id>` | Print a paste-ready MCP client entry (`mcpServers` with the service URL) for an MCP service |
| `flint agent-guide` | Print a short guide for coding agents (find, install, start and call a tool; what each error code means), built from this command set. The same text, ready to save as a skill, is [AGENT-GUIDE.md](AGENT-GUIDE.md) |
| `flint connect <id> <other>` | Let a service use another, e.g. `flint connect open-webui llama-cpp` (`--uses <what>` when several fit, `--off` to disconnect). Used from its next start; the other service's current address is read at every start |
| `flint option <id> <name> on\|off` | Change one of a built-in service's settings (listed by `flint catalog`), e.g. `flint option open-webui keep-admin-settings on`. Used from its next start |
| `flint auto-start <id> on\|off` | Start it whenever Flint (the app or `flint serve`) starts, or stop doing so |
| `flint start --all`, `flint stop --all` | Start every installed service in Start all (services they use first) and wait until each runs; or stop every running service. Prints one line per service (`--json`: a list of `{id, outcome, reason}`, outcome `running`/`stopped`/`skipped`/`failed`); exits non-zero if any failed |
| `flint auto-restart <id> on\|off` | Restart it when it stops unexpectedly after it was running (on by default for catalog tools, off for your own apps). Waits 2, 4, 8, 16, then 32 s; after 6 unexpected stops within 10 minutes it gives up with `restart_gave_up` and the last error. Unset means the default (`restartOnFailure` absent) |
| `flint in-start-all <id> on\|off` | Put a service in Start all (the default) or leave it out; a service another one in Start all uses still starts |
| `flint events` | Print every change as it happens |
| `flint call <method> [json]` | Send a raw request (see below) |
| `flint serve` | Manage services without the app, until Ctrl-C or SIGTERM. Starts the services marked with `auto-start` (skip with `--no-auto-start`) and stops its services on exit. `--recipe-dir <folder or .recipe.yaml>` also offers local data recipes (`source: local`) and turns off online catalog checks. |
| `flint recipe init <id> --version <v> [--kind python-uv\|node\|binary] [--github owner/repo] [--mcp] [--port N]` | Write a new data recipe to start from in `registry/` (see [contributing](CONTRIBUTING.md)) |
| `flint recipe lock <id> [--check]` | Write (or check) a recipe's locks or archive pins for every release and platform, with the scripts of a Flint checkout |
| `flint recipe test <id\|folder\|file.recipe.yaml> [--version V] [--keep]` | What CI runs for each recipe: host a throwaway Flint with the recipe, register the release, run `scripts/smoke/<id>.setup.sh`, install, start until the health and API checks pass, run `scripts/smoke/<id>.py` for one real request, print `MEASURED` disk use, stop and remove. On failure it prints the service log and keeps the data folder. |

`start`, `stop`, `install` and `switch` wait by default. Pass `--no-wait` to return as soon as the request is accepted, or `--timeout <seconds>` to give up waiting.

Global options: `--json`, and `--data-dir <dir>` (or `FLINT_DATA_DIR`) to use another data folder.

## Output and exit codes

With `--json`, stdout carries exactly one JSON value per command (one per line for `events`). Errors are also printed to stdout as `{"error": {"code": "...", "message": "..."}}`. The code is stable and the message is in English.

| Exit code | Meaning |
|---|---|
| 0 | Success |
| 1 | Flint refused or the service failed, e.g. `port_in_use` or `startup_failed` |
| 2 | Invalid command line |
| 3 | No Flint is running for this data folder |
| 4 | `--timeout` passed before the service settled |

A typical agent loop:

```sh
id=$(flint --json add ./launcher.yaml | jq -r .id)
flint --json start "$id" --timeout 120 | jq -r .endpoint   # http://127.0.0.1:3000
flint logs "$id"
flint stop "$id"
```

## The local socket

`flint` is a thin client over a local socket. Any program can use the socket directly. On macOS and Linux it is `flint.sock` in the data folder, and only your user can open it. On Windows it is a named pipe whose name `flint` derives from the data folder path. Run `flint serve` to see the address.

Send one JSON object per line and read one reply per line:

```json
{"id": 1, "method": "start", "params": {"id": "my-app"}}
{"id": 1, "result": null}
```

The methods are `hello`, `snapshot`, `catalog`, `runtimes`, `doctor`, `get`, `save`, `add_release`, `versions`, `switch`, `runtime_get`, `runtime_update`, `runtime_repair`, `runtime_remove`, `updates`, `update`, `set_update_policy`, `read_manifest`, `install`, `start`, `stop`, `set_auto_start`, `acknowledge`, `removal_preview`, `remove`, `logs`, `log_path` and `subscribe`. Errors come back as `{"id": 1, "error": {"code", "params", "message"}}`. After `subscribe`, the reply carries a snapshot, and from then on the connection only carries events: `{"event": "service_changed", "service": {...}}` or `{"event": "service_removed", "id": "..."}`. Blank lines are keep-alives.

The socket is unauthenticated within your user account, like the files in your data folder. Anything that runs as you can start the commands you have registered.
