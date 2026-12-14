# Installing versioned service releases

[简体中文](../CN/RELEASES.md)

The catalog stores the recipe ID separately from the upstream software version. Selecting an existing release opens its instance. Selecting a new release creates an independent instance. Installation always uses the exact version stored on that instance.

## Built-in catalog

- Each built-in package is one file in `registry/` (for example registry/mineru.json) with its ID, name, English description, upstream URL, protocol and `categories` (documents, llm, speech, image, search, browser, data, developer), plus a recipe in `crates/flint-core/src/engine/recipes/` listed in `recipes::all()`. `flint catalog --json` and the `catalog` socket method return every package; each release lists the services registered for it.
- `support` lists the platforms a package runs on (`macos-arm64`, `linux-x64`, `windows-x64`, ...) and `requires.glibc` an optional minimum glibc on Linux, `requires.macos` a minimum macOS. From these and the hardware probe, the catalog adds `availability` (`available`, the runtime `variant` it would install, and a `reason` message when it cannot run here). Packages that cannot run here stay listed but cannot be installed. Optional fields shown on the package page: `license`, `licenseUrl`, `exposes` (`http-api`, `mcp`, `web-ui`), `sizes` on each release (disk space measured by CI per platform: `environment` bytes, and `models` bytes per tier or, for packages without tiers, `downloads` bytes fetched by the install steps; `variant` when the numbers hold only for one runtime variant; the page shows "about X" only where a number exists, never a guess; mineru.yml prints `MEASURED` lines to update them) and `icon` (a `data:image/` URI; the first letter is shown otherwise).
- The releases array in registry/mineru.json records version, label, python, api, releaseUrl, and notes.
- Each supported release has a full Python 3.12 dependency lock for macOS arm64, Linux x64 and Windows x64 (`registry/mineru[-<version>]-<platform>.lock`). The Linux and Windows locks are `uv pip compile mineru==<version> --python-version 3.12 --python-platform <platform>` with the macOS lock as constraints (`x86_64-manylinux_2_34` and `x86_64-pc-windows-msvc`). `.github/workflows/mineru.yml` installs and exercises them weekly.
- Each release installs into a runtime, `runtimes/<package>/<version>+<variant>/`, holding the environment, requirements.lock and runtime.json (version, variant, lock hash, install and last-use times). MinerU uses the `metal` variant on macOS, `directml` on Windows and `cpu` on Linux. Instance IDs, data, and models are isolated; models stay at their original paths.
- Environments installed by Flint 0.1.15 or earlier at `apps/<package>/<version>/` are moved into the store the first time a newer Flint starts. It is a rename: nothing is downloaded again and models do not move. A service that was left running keeps its old folder until a later launch. Flint runs a runtime's console scripts through its Python, so a moved environment keeps working.
- Each catalog release has one instance. A new instance receives an available port. Subsequent starts fail if its assigned port is busy.
- Stop before editing configuration. Versions cannot overwrite each other in place. Health checks verify version, API characteristics, and model ID.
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
