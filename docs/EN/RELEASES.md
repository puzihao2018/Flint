# Installing versioned service releases

[简体中文](../CN/RELEASES.md)

The catalog stores the recipe ID separately from the upstream software version. A service points at one runtime and can switch to another release (`flint switch`, or Version on the service page) while keeping its ID, port, settings and data. Adding a release from the catalog creates a separate service that runs alongside. Installation always uses the exact version stored on the service.

## Built-in catalog

- Each built-in package is one file in `registry/` (for example registry/mineru.json) with its ID, name, English description, upstream URL, protocol and `categories` (documents, llm, speech, image, search, browser, data, developer), plus a recipe in `crates/flint-core/src/engine/recipes/` listed in `recipes::all()`. `flint catalog --json` and the `catalog` socket method return every package; each release lists the services registered for it.
- `support` lists the platforms a package runs on (`macos-arm64`, `linux-x64`, `windows-x64`, ...) and `requires.glibc` an optional minimum glibc on Linux, `requires.macos` a minimum macOS. From these and the hardware probe, the catalog adds `availability` (`available`, the runtime `variant` it would install, and a `reason` message when it cannot run here). Packages that cannot run here stay listed but cannot be installed. Optional fields shown on the package page: `license`, `licenseUrl`, `exposes` (`http-api`, `mcp`, `web-ui`), `sizes` on each release (disk space measured by CI per platform: `environment` bytes, and `models` bytes per tier or, for packages without tiers, `downloads` bytes fetched by the install steps; `variant` when the numbers hold only for one runtime variant; the page shows "about X" only where a number exists, never a guess; mineru.yml prints `MEASURED` lines to update them) and `icon` (a `data:image/` URI; the first letter is shown otherwise).
- The releases array in registry/mineru.json records version, label, python, api, releaseUrl, notes and `dataCompat`.
- `dataCompat` names a release's data-compatibility group. Releases in the same group share a service's data folder when it switches between them; a release without one belongs to the package's default group. Switching across groups parks the data folder as `instances/<id>/data@<group>` and brings back the target group's parked folder (or starts empty), so switching back or a rollback finds the old data untouched. MinerU 4.0.12 is in group `4.0` and 4.1.2 in `4.1`.
- Each supported release has a full Python 3.12 dependency lock for macOS arm64, Linux x64 and Windows x64 (`registry/mineru[-<version>]-<platform>.lock`). The Linux and Windows locks are `uv pip compile mineru==<version> --python-version 3.12 --python-platform <platform>` with the macOS lock as constraints (`x86_64-manylinux_2_34` and `x86_64-pc-windows-msvc`). `.github/workflows/mineru.yml` installs and exercises them weekly.
- Each release installs into a runtime, `runtimes/<package>/<version>+<variant>/`, holding the environment, requirements.lock and runtime.json (version, variant, lock hash, install and last-use times). MinerU uses the `metal` variant on macOS, `directml` on Windows and `cpu` on Linux. Instance IDs, data, and models are isolated; models stay at their original paths.
- Environments installed by Flint 0.1.15 or earlier at `apps/<package>/<version>/` are moved into the store the first time a newer Flint starts. It is a rename: nothing is downloaded again and models do not move. A service that was left running keeps its old folder until a later launch. Flint runs a runtime's console scripts through its Python, so a moved environment keeps working.
- A new service receives its recipe's default port when free, else the next free one. Subsequent starts fail if its assigned port is busy and suggest a free one. A service keeps its ID when it switches version, so a later service of the version it left gets a suffixed ID (`mineru-4-0-12-2`).
- A switch stops the service, installs the target runtime if needed (a runtime another running service uses is reused as it is, never rewritten), repoints the service, starts it and waits for the health and API check. On failure it restores the previous runtime and data folder and restarts the service if it was running; the view's `switch` field (`from`, `to`, `state`: switching, switched, rolled_back or failed, `verified`, `freshData`, `error`) records the outcome. `previousRuntime` on the configuration remembers the version it came from. Old runtimes are never deleted by a switch.
- Runtimes are managed on their own with `flint runtime get|update|repair|rm` and the Runtimes card in Settings. runtime.json records the digest of the lock (or pinned archives) it was installed from, so `upToDate` turns false when a Flint update ships a newer lock for the same version. Repair and update delete the environment and reinstall it; they and removal are refused while a service using the runtime runs, and a service cannot start or install while its runtime is being changed (`runtime_busy`). Runtime operations log to `runtimes/<package>/<version>+<variant>/flint/service.log`.
- Stop before editing configuration. Editing cannot change a service's version; switching does. Health checks verify version, API characteristics, and model ID.
- Legacy MinerU registrations without a version load as 4.1.2, preserving installation state, settings, and port.

## Adding a supported release

1. Match the official tag to the package version. Record the exact version and protocol differences in the catalog.
2. Generate a dependency lock with the recipe's Python on the target platform. Perform an isolated installation and check system prerequisites and CLI options.
3. Register the embedded lock in the installer. Adapt the command, model settings, or API checks where they differ.
4. Verify installation, cancellation and recovery, startup, port configuration, shutdown, real document parsing, and an intended client's protocol before shipping the recipe.

The current installer accepts explicitly supported releases. It rejects unknown versions. It does not discover arbitrary GitHub releases, update recipes remotely, or select binary assets across platforms.

## MinerU compatibility

4.0.12 exposes /v1/uploads and /v1/parse/jobs with ZIP results, used by llm-for-zotero 3.9.15. Version 4.1.2 uses /v1/tasks. Both use a v1 prefix but their request formats differ. Changing a port or API key does not change that protocol.

Use scripts/verify-mineru-4.0.py or scripts/verify-mineru.py. Each submits only the explicitly supplied test file to the selected local service.
