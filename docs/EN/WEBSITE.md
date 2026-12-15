# Project website

[简体中文](../CN/WEBSITE.md)

The Flint website lives in `website/` and publishes to <https://zihaopu.cn/Flint/> through GitHub Pages. It uses plain HTML, CSS, and JavaScript with no runtime dependencies, tracking, remote fonts, or backend.

## Local preview

```sh
npm run site:build
python3 -m http.server 4173 --bind 127.0.0.1 --directory dist-site
```

Open `http://127.0.0.1:4173`. The build checks local assets, anchor targets, duplicate IDs, and Chinese translation coverage. It copies only the website files into `dist-site/`, which is ignored by Git. It also extracts the visible YAML example into `dist-site/launcher-example.yaml` for validation with `npm run manifest:check -- "$PWD/dist-site/launcher-example.yaml"`.

## Editing

- `index.html`: English copy, page structure, links, and accessible product demo markup.
- `site.js`: Chinese copy, persisted language choice, simulated service controls, menu bar preview, and clipboard interaction.
- `style.css`: responsive layouts, focus states, reduced-motion behavior, and Flint's existing green/cream/gold palette.
- `assets/`: Flint brand artwork and the social card (`social.png`, 1280×640); no third-party artwork.
- Screenshots and the hero GIF are not in `website/`: they live in `docs/images/`, shared with both READMEs, and the build copies the ones the page uses to `screens/`.

## Catalog, screenshots and social card

The catalog cards on the site and the "What you can run" tables in both READMEs are generated from `registry/*.json`. The pages describe a published release, so render them from its tag: `python3 scripts/render-catalog.py --ref v0.1.16`. The tag is recorded in the generated blocks, and CI's `--check` re-renders from it; without `--ref` the script uses `registry/` as it is. Chinese descriptions live in the script, and it refuses to run without one.

Screenshots come from a real build on a clean data folder: `scripts/screenshots/capture.py` drives the app through tauri-driver, installs Docling Serve, Playwright MCP and two MinerU versions for real, and writes English and Chinese screenshots, `hero.gif` (under 5 MB) and `agent-session.txt`, the transcript shown in the agent sections. Before each release, run **Actions → Screenshots → Run workflow**, download the `screenshots` artifact into `docs/images/` (or run `python3 scripts/screenshots/fetch.py <run-id>`, which reads the same files from the job log), paste `agent-session.txt` into the agent sections of the READMEs and the site, then regenerate the social card with `NODE_PATH="$(npm root -g)" node scripts/screenshots/social-card.cjs`. The app has no dark theme, so app screenshots are light; the site itself follows the visitor's light or dark setting.

The preview is explicitly a simulation. It does not connect to localhost services or present simulated status as a real service check. Keep supported features and planned work separate. No invented metrics, testimonials, star counts, or supported integrations.

The download buttons link to the macOS DMG, Windows installer, and Linux .deb and AppImage attached to the tagged GitHub release. The hero button points at the download for the visitor's system and names it. When publishing a new version, update the version and asset URLs in the website (`index.html`, including the JSON-LD block, and the Chinese version lines in `site.js`), both READMEs, and both user guides, after the release is published so the links never point at a draft.

## Deployment

Enable **Settings → Pages → Source → GitHub Actions** for the repository. `.github/workflows/pages.yml` validates site changes in pull requests and deploys them on pushes to `main`. Only `dist-site/` is uploaded. Repository visibility and GitHub Pages availability must be resolved before deployment; private-repository Pages depends on the account plan. Do not change source-repository visibility solely to fix a failed deployment without the owner's authorization.

Website changes do not require bumping or rebuilding the desktop app. CI's desktop workflow remains independent. The project homepage should be set to the Pages URL once deployment succeeds.

Before shipping, check English and Chinese, a narrow mobile viewport, keyboard navigation, the demo switches/tabs, menu preview, clipboard button, and local asset requests. Supporting documents remain in the repository under `docs/`.

## Design references

[Quay](https://abhi.am/quay) informed the emphasis on concrete local-service workflows and an interactive product preview. [Pinokio](https://desktop.pinokio.co/) informed the clear product/download/developer entry points. The layout, wording, and implementation are original; Flint retains its existing identity.
