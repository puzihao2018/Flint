# Contributing

[简体中文](../CN/CONTRIBUTING.md)

Start with the development commands in the [README](../../README.md) and the [user guide](USER-GUIDE.md). In a pull request, describe the problem, the resulting behavior, and the checks you actually ran. For service lifecycle changes run npm test. For UI changes run npm run build and check the affected interface. CI also drives the built app through its main screens (`scripts/ui-smoke/smoke.py`, the `ui-smoke` job) and fails on dropped CSS rules, missing or covered controls, sideways scrolling and unreadable text, in light and dark; its screenshots are in the job's `ui-smoke` artifact. Use the locked dependencies.

For a service recipe, include the official upstream source, exact version, installation and startup commands, port argument, shutdown behavior, health check, and tested platforms. Exercise generated recipes before listing them as supported. See [versioned releases](RELEASES.md) and the [command contract](COMMAND-CONTRACT.md). A built-in app that runs in a managed Python environment needs no Rust: see [writing a built-in recipe](RECIPES.md). Otherwise, in code, a built-in recipe is one file under `crates/flint-core/src/engine/recipes/` implementing the `Recipe` trait (catalog, install, run command, extra health checks, owned files), plus an entry in `recipes::all` and a registry/<package>.json catalog file. The engine itself never names a tool.

## Adding an app to the catalog

Most apps need no Rust: a data recipe is a few files in `registry/`, and once merged it reaches every Flint through the online catalog, without a Flint release. With a Flint checkout and the `flint` command:

1. `flint recipe init <id> --version <version>` writes `registry/<id>.recipe.yaml` and `registry/<id>.json`. Add `--kind node` for an npm package, `--kind binary --github owner/repo` for prebuilt archives, `--mcp` for an MCP server, `--port` for its usual port.
2. Fill in the TODOs: an English one-line description, upstream, license, categories, the platforms under `support`, the run command and a `healthPath` that answers once the app is ready. Add `check` entries if the health response can prove the right version runs. See [writing a built-in recipe](RECIPES.md).
3. `flint recipe lock <id>` writes the locks (or archive pins) for every release and platform. If a platform cannot be resolved on your machine, push anyway: the `locks` job in CI prints the missing locks; save its log and run `python3 scripts/locks-from-ci.py <log>` to write them.
4. `flint recipe test <id>` installs it in a throwaway Flint, starts it, waits for the health checks, makes one real request if `scripts/smoke/<id>.py` exists, prints the disk use (`MEASURED`), and removes it. CI runs the same command on macOS, Linux and Windows for every recipe a pull request touches.
5. Open a pull request with the recipe template (add `?template=recipe.md` to the compare URL).

Every Monday the Catalog upkeep workflow (`scripts/check-upstream.py`) checks each app's upstream (PyPI, npm or GitHub) and keeps one open `catalog-upkeep` issue listing the apps with a newer release; it never changes the registry, so each new release is still a pull request with locks and a recipe test. New recipes are `community`. Maintainers mark one `verified` once CI tests it every week on each platform it lists.

Keep environments, models, personal service configurations, API keys, documents, and private logs out of commits. Redact diagnostics. Generate installable packages through the release workflow. Verify installation, startup, parsing, stop, and tray behavior on each newly supported platform.

Contributions are provided under the project's MIT license. Retain the applicable notices and permissions for third-party code and assets.

Keep the matching English and Chinese documents under docs/EN and docs/CN up to date. For website changes run npm run site:build and inspect both languages on desktop and mobile. See [website maintenance](WEBSITE.md).
