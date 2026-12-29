# Writing a built-in recipe

[简体中文](../CN/RECIPES.md)

A built-in app that installs into a Python environment Flint manages, or that ships prebuilt binaries, needs no Rust; neither does an npm package. It is three kinds of files in `registry/`, picked up when Flint is built:

| File | What it holds |
|---|---|
| `<id>.recipe.yaml` | How to install and run it: launcher.yaml schema 0.3 with `environment.mode: managed` |
| `<id>.json` | Its catalog entry: name, English description, upstream, license, `exposes`, categories, `support` platforms, releases (see [releases](RELEASES.md)), each with an optional `dataCompat` group when a release cannot read an older release's data folder, and `change` (patch, minor or breaking) relative to the release before it. Optional `licenseNote` states unusual licence terms in one plain sentence (shown under the licence; translate it in `translations`). Optional `provides` lists what other services can use from it (`["openai-api"]`, see `uses` below). Optional `translations` (`{"zh-CN": {"<English description or notes>": "<translation>"}}`) translate the entry without a Flint update. Optional `usage` says how to use a running service: `open` pages on the service (`[{"label": "API docs", "path": "/docs"}]`) and copyable `examples` (`[{"title": "…", "text": "curl ${baseUrl}/…"}]`, with `${baseUrl}`, `${endpoint}` and `${port}` filled in). MCP services get a client entry automatically |
| `<id>-<version>-<platform>[-<variant>].lock` | Pinned dependencies for each release and platform (`macos-arm64`, `linux-x64`, `windows-x64`), optionally per runtime variant |

## recipe.yaml

```yaml
schemaVersion: "0.3"
id: example
environment:
  mode: managed
  kind: python-uv
  python: "3.12"
  # What the locks are compiled from, and the cut-off that makes it reproducible.
  packages: ["example-server==${version}"]
  lockedAt: "2026-12-14T00:00:00Z"
  # Extra indexes per platform, used for locking and installing.
  indexes:
    linux-x64: ["https://download.pytorch.org/whl/cpu"]
# Runtime variants in order of preference. Flint installs the first one this
# machine supports (see `flint doctor`). Lists normally end with cpu.
variants: [cuda12, cpu]
parameters:
  port:
    default: 5001
# Extra environment for every process of the app.
env:
  EXAMPLE_HOME: "${dataDir}"
# Steps after the dependencies are installed; shown on the package page.
install:
  - script: example-tools
    args: [models, download, --to, "${cacheDir}"]
    label: Download models
service:
  protocol: http-api          # or mcp-http
  run:
    script: example-serve     # a console-script entry point of the environment
    args: [--host, "${host}", --port, "${port}"]
  healthPath: /health
  # Checks on the JSON body of the health response; all must hold.
  check:
    - path: status
      equals: ok
    - path: version
      equals: "${version}"
    - path: models.0.id
      exists: true
```

A command (`run` or an install step) names exactly one of:

- `script`: a console-script entry point of the managed environment. Flint runs it through the environment's own Python, so a runtime keeps working after it moves or is shared. Never name a path inside the environment.
- `module`: runs `python -m <module>`.
- `program`: another program, found like your terminal finds it.

Arguments are data and never shell source. Placeholders: `${port}`, `${host}`, `${dataDir}` (the instance's data folder), `${cacheDir}` (its cache folder), and `${sourceDir}` for apps that run from their source tree. `${secret}` is a random secret Flint makes once per service and keeps (owner-only) in its instance folder, so it survives restarts and version switches; it may only appear in `env`, never in arguments, and is never shown in previews or logs. In `check`, `equals` may use `${version}`, the release being run.

`files` (optional) maps a path inside the data folder to text that Flint writes there before the service first starts, such as a settings file the app reads through an `env` variable (`SEARXNG_SETTINGS_PATH: "${dataDir}/settings.yml"`). Flint never overwrites a file that already exists, so users can edit it; paths must stay inside the data folder.

`uses` (optional) lets a service use another service that the person connects to it, such as a chat app using a llama.cpp server. Each key is something another package lists in its catalog `provides` (today `openai-api`), and its `env` says which variables receive the address:

```yaml
uses:
  openai-api:
    env:
      OPENAI_API_BASE_URL: "${use.baseUrl}/v1"
```

`${use.baseUrl}` (`http://127.0.0.1:<port>`), `${use.endpoint}` and `${use.port}` are read from the other service each time this one starts, so a port change is picked up at the next start and noted in the log. Unconnected, these variables are not set and the app keeps its own defaults. People connect services on the service page or with `flint connect <id> <other>`.

`environment.variantIndexes` (optional, python-uv) gives a variant its own build, such as CUDA PyTorch for `cuda13`: per platform, the package indexes to use instead of `indexes`. That variant gets its own lock, `<id>-<version>-<platform>-<variant>.lock`, and is offered only on the platforms listed. List it in the catalog's `unverifiedVariants` until someone has run it on real hardware, and in `ciVariants` when CI installs it: CI runs `flint recipe test <id> --variant cuda13`, which installs that build on a runner without the hardware and runs `scripts/smoke/<id>-<variant>.py --runtime <folder>` instead of starting it. The package page then says "Installs in CI, but not yet tested on a real NVIDIA GPU", and every service offers **Use the CPU build instead**.

`smokeVariant` (optional, catalog) maps a platform to the variant CI's smoke test runs there when the runner cannot run the one Flint would pick: GitHub's macOS runners are VMs without a Metal device for PyTorch, so ComfyUI's macOS smoke test runs the `cpu` build (`{"macos-arm64": "cpu"}`), and `metal` stays in `unverifiedVariants`.

`service.variantArgs` (optional) adds plain arguments when the service runs on a given variant, e.g. `{cpu: [--cpu]}` for an app that otherwise expects a GPU.

`options` (optional) are on/off settings a person changes per service on its page or with `flint option <id> <name> on|off`. Each has a `label` (English, translated in the catalog's `translations`), an optional `help` line, a `default`, and the `env` it sets when `on` or `off`:

```yaml
options:
  keep-admin-settings:
    label: Keep changes made in Open WebUI's admin settings
    help: When this is on, a changed llama.cpp server address must be updated in Open WebUI's settings by hand.
    default: false
    env:
      on: {ENABLE_PERSISTENT_CONFIG: "True"}
      off: {ENABLE_PERSISTENT_CONFIG: "False"}
```

`dataUpgrades` (optional) names data groups (`dataCompat` in the catalog) whose releases upgrade older groups' data one way, such as a database migration. The first switch into such a group works on a copy of the data and keeps the original for the older releases; the person confirms it first (see [releases](RELEASES.md)). Use it, with a new `dataCompat` on the release, whenever an older release can't open the data after a newer one has run:

```yaml
dataUpgrades:
  "0.14.2": [default]
```

## Locks

`uv run --with pyyaml python scripts/lock-recipe.py <id>` writes `<id>-<version>-<platform>.lock` for every release and every platform in `support`, using `packages`, `python`, the platform's `indexes` and `lockedAt`. For python-uv, a release in `<id>.json` may set its own `lockedAt`, so adding a newer release (locked after it was published) leaves the older releases' locks unchanged. The Linux target follows `requires.glibc` in the catalog and macOS follows `requires.macos`. Add `--check` to verify committed locks; CI runs it.

## What Flint does with it

1. Picks the runtime variant and creates `runtimes/<id>/<version>+<variant>/` (see [architecture](ARCHITECTURE.md)).
2. Creates the environment with uv and the requested Python, then `uv pip sync` from the lock (with the platform's extra `indexes`): `<id>-<version>-<platform>-<variant>.lock` if present, otherwise `<id>-<version>-<platform>.lock`.
3. Runs the install steps in order, each shown as a stage with its label.
4. Starts `service.run`, waits for `healthPath` to answer with a 2xx status (MCP servers must complete an initialize handshake), and then applies every `check`.

Every process gets `HF_HOME` in Flint's shared cache, so Hugging Face downloads are reused across apps.

## Binary apps (kind: binary)

An app that ships prebuilt executables, such as llama.cpp, uses `kind: binary`. Flint downloads the release archives for this platform and variant, refuses any whose SHA-256 differs from the pin, and unpacks them into `runtimes/<id>/<version>+<variant>/files/`.

```yaml
environment:
  mode: managed
  kind: binary
  github: ggml-org/llama.cpp       # whose GitHub releases carry the archives
  tag: "v${version}"               # the release tag of a version
  assetsTagFile: nightly-tag.txt   # optional: names the release with the archives
  assets:                          # asset name patterns per platform and variant
    linux-x64:
      cpu: ["llama-${tag}-bin-ubuntu-x64.tar.gz"]
      vulkan: ["llama-${tag}-bin-ubuntu-vulkan-x64.tar.gz"]
    windows-x64:
      cuda12: ["llama-${tag}-bin-win-cuda-12*-x64.zip", "cudart-llama-bin-win-cuda-12*-x64.zip"]
parameters:
  port: {default: 8080}
  model:                           # optional: a model the user chooses
    required: true                 # "needs a model" until one is set
    pathFlag: "-m"                 # used for a local file
    huggingfaceFlag: "-hf"         # used for a Hugging Face repository id
    extensions: [".gguf"]
service:
  run:
    binary: llama-server           # an executable from the archives
    args: [--host, "${host}", --port, "${port}", "${model}"]
  startupTimeout: 3600             # seconds; default 300
```

- `binary` names an executable inside the unpacked archives (`.exe` is added on Windows); Flint finds it however deep the archive nests it. `script` and `module` are for `python-uv` only.
- `${model}` must be a whole argument. It becomes the matching flag and the model, or nothing when no model is set. Users set the model on the service's settings or with `flint model <id> <path-or-repo>`.
- `scripts/pin-binary.py <id> --write` resolves the patterns against each release in the catalog and records `artifacts` (name, https URL, size, SHA-256) under it; `--latest` adds the newest upstream release; `--check` verifies the pins (CI runs it).
- List variants nobody has run on real hardware under `unverifiedVariants` in the catalog. The package page and `flint catalog --json` (`availability.verified`) label them.

## Node apps (kind: node)

An app published on npm, such as Playwright MCP, uses `kind: node`:

```yaml
environment:
  mode: managed
  kind: node
  node: "26.15.0"                          # pinned in registry/node.json
  packages: ["@playwright/mcp@${version}"]
  lockedAt: "2026-12-14T00:00:00Z"
install:
  - script: playwright                     # a package bin, also of a dependency
    args: [install, chromium]
service:
  protocol: mcp-http
  run:
    script: playwright-mcp
    args: [--host, "${host}", --port, "${port}"]
  healthPath: /mcp
```

- Flint downloads that Node.js from nodejs.org, checks its SHA-256 against `registry/node.json` (update it with `scripts/pin-node.py <version>`), and keeps it in `runtimes/node/<version>/`, shared by every node app.
- Install runs `npm ci --ignore-scripts` from `registry/<id>-<version>.lock` (a package-lock.json, the same on every platform). Package install scripts never run; anything an app needs is a visible install step.
- `script` names a bin from the installed packages' package.json and runs it with the managed Node, which is also first on `PATH`.
- `scripts/lock-recipe.py <id>` writes the lock with `npm install --package-lock-only --before lockedAt` (or the release's own `lockedAt` in `<id>.json`, as for python-uv); run it with the recipe's Node version first on `PATH` (CI does).

## Apps that run from their source tree (environment.source)

Some apps only work from a checkout of their repository: they read files or serve folders relative to where they run. A `python-uv` recipe can name the release archive:

```yaml
environment:
  mode: managed
  kind: python-uv
  python: "3.12"
  source:
    url: "https://github.com/owner/app/archive/refs/tags/v${version}.tar.gz"
  packages: ["app @ https://github.com/owner/app/archive/refs/tags/v${version}.tar.gz"]
  lockedAt: "2025-10-20T00:00:00Z"
```

- `scripts/lock-recipe.py <id>` (or `flint recipe lock <id>`) downloads the archive for every release and pins its URL, size and SHA-256 under the release's `source` in `<id>.json`; `--check` hashes it again. Only pinned, release-specific archives are allowed: no git clones or branches.
- Flint downloads the archive, refuses it unless the SHA-256 matches, and unpacks it into `runtimes/<id>/<version>+<variant>/source/` (dropping the archive's single top folder). Like the environment, it is per version, switchable and removed with the runtime.
- Dependencies still come from the per-platform locks. The lock line that names the archive URL installs from the checked tree instead of downloading again. No upstream install script runs.
- The service and install steps run inside the tree; `${sourceDir}` names it in arguments and `env`. Treat the tree as read-only and point the app's writable files (data, caches, settings) at `${dataDir}` or `${cacheDir}` with its own options or environment variables.
- For older releases, set `lockedAt` near the release date so dependencies resolve as upstream tested them.
- Projects without release tags: use `${ref}` in the URL and give each catalog release a readable, sortable `version` (the commit date, e.g. `2026.12.12`), a label with the short commit, and `ref`, the full 40-character commit. The archive is pinned by that commit and its SHA-256.
- A package line `-r <file>` reads a requirements file from the release's tree (for apps that are run from source rather than installed as a package; add `PYTHONPATH: "${sourceDir}"` to `env`).

## Online catalog and tiers

Recipes also reach Flint without a Flint release. On every change to `registry/` on main, CI (`.github/workflows/pages.yml`) runs `scripts/build-catalog-index.py`, which packs every data recipe, its catalog entry and its locks into one JSON index, signs it with the release key (`tauri signer sign`), and publishes both on the project website at `catalog/v1/index.json`. A second job downloads it the way Flint does and checks that it verifies.

Flint fetches the index at launch and daily, verifies the signature with the public key in `src-tauri/tauri.conf.json`, refuses an index older than the one in use (`serial` is the publication time), and merges each entry with the built-in recipe of the same ID: the index's recipe and entry win, built-in releases it no longer lists stay. If anything fails, the current catalog stays. Limits that keep an index to data:

- It can add or update data recipes only. A recipe with code of its own (MinerU) is never replaced.
- Online recipes may not use `program` steps: they run only what their kind declares (a pinned Python environment, SHA-256-pinned archives, or pinned npm packages on the pinned Node).
- A Node version an online recipe names must already be pinned in this Flint's `registry/node.json`; otherwise the recipe is skipped.
- `minFlint` in the index makes older Flint versions keep their catalog.

Each catalog entry has a `tier`. `verified` means every platform under `support` is tested by CI each week (its note starts with `ci-`) or was checked on real hardware (`validated-`); `cargo test` rejects a verified entry that is not. Everything else is `community`, the default for new recipes.

A `validated-` platform needs a dated record in `validations`, one per release checked:

```json
"validations": [
  {"platform": "macos-arm64", "release": "4.1.2", "date": "2026-10-29", "hardware": "Apple M5 Max / 128 GB"}
]
```

The package page and `flint catalog --json` (`checked`) say for each release, on the user's platform, how it was checked: "Tested weekly in CI", "Validated by hand on <date>, <hardware>", or "Not recently checked" when the validation is more than six months old or was for another release. A verified entry whose newest release lacks a recent validation on any listed platform shows as Community, with `tierNote` saying why, until someone validates it again.

## Checklist

The short path is in [contributing](CONTRIBUTING.md): `flint recipe init`, `flint recipe lock`, `flint recipe test`.


- `flint catalog --json` shows the package, `availability` says it runs here, and `flint doctor` shows the variant it would use.
- `cargo test -p flint-core` passes: it parses every recipe, checks it against its catalog, and requires a lock for each release on each `support` platform.
- Install, start, health check and a real request work on every platform listed in `support`, preferably in CI like `.github/workflows/mineru.yml`, which also prints measured sizes for `sizes` in the catalog.

`flint add` does not accept schema 0.3 yet: managed environments are for built-in recipes. Use 0.2 for your own apps ([command contract](COMMAND-CONTRACT.md)).
