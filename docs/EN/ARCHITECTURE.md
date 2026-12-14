# Architecture and storage

[简体中文](../CN/ARCHITECTURE.md)

The engine lives in `crates/flint-core` and has one entry point for every front end: a request such as `{"method":"start","params":{"id":"..."}}` goes to `Engine::handle` and comes back as JSON, and every later change to a service (status, stage, error, process) is pushed to subscribers as a `service_changed` or `service_removed` event. The React main window and menu bar WebView use exactly this: one Tauri command forwards requests, and the app relays events as `core-event` instead of polling. The `flint` command line and any program on the local socket use the same requests and events; see [command line and agent access](CLI.md). One process hosts a data folder at a time, the app or `flint serve`, enforced by a lock on `flint.lock`. The engine owns configuration, installation jobs, process groups, health checks, and logs. Closing a window keeps it running. Quitting Flint stops its managed services.

On macOS, the data root is `~/Library/Application Support/local.flint.services/`. Set FLINT_DATA_DIR to use a separate development directory.

| Path under the data root | Contents |
|---|---|
| services.json | Service configuration, written atomically |
| runtimes/&lt;package&gt;/&lt;version&gt;+&lt;variant&gt;/ | The runtime store: one environment (`env/`), its `requirements.lock` and `runtime.json` per package, version and hardware variant (cpu, metal, cuda12, directml, vulkan, rocm). Services point at one with `runtime` in services.json, so several can share it. `flint runtime ls` lists them. |
| runtimes/python/ | Python managed by uv |
| models/mineru/ and models/mineru-4.0.12/ | Models. The original 4.1 location is retained for compatibility. |
| instances/&lt;id&gt;/data/ | Application settings and persistent data |
| instances/&lt;id&gt;/service.log | Installation and runtime logs |
| cache/ | Reusable downloads |

Flint checks the selected port before startup and verifies that the listener belongs to the managed process tree (lsof on macOS, /proc on Linux, the TCP table on Windows). On macOS and Linux, each service runs in its own process group: Stop sends SIGINT, escalating to SIGTERM and SIGKILL after waiting. On Windows, each service runs in a Job Object: Stop ends the whole job at once, and the job also ends if Flint exits unexpectedly. An unexpected exit leaves an interruption record. Flint never uses a stale PID to take ownership of another process. On macOS and Linux, a daemon that leaves the group may escape cleanup.

Commands are resolved the way the user's terminal would resolve them: through the user's login shell (`$SHELL` when it is sh, bash, zsh, dash or ksh, otherwise zsh or sh) on macOS and Linux, and through PATH and PATHEXT on Windows, so `npm` finds `npm.cmd`. All operating-system specifics live in `crates/flint-platform`.

Custom commands run with the current user's permissions. In a legacy shell command, Flint substitutes only the validated integer port for `${port}`. The shell interprets the remaining syntax. Import previews the settings before execution.

There is no separate supervisor or automatic restart. Logs rotate on the next start if they exceed 8 MiB. The UI reads the final 64 KiB. Model sources are not pinned to immutable commits.

For 0.2 manifests, Flint stores the app ID and version separately from the instance ID, alongside the structured run command and install steps. Existing registrations retain their original shell-command behavior. Structured arguments and environment values expand four documented variables without constructing shell code. Installation uses process groups, logs, and cancellation. A failed installation keeps installed false. Changing the working directory or install steps invalidates the installation state. The importer and offline validator share a parser.
