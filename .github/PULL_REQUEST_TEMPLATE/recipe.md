## 变更

New app in the catalog (or a new release of one): **<name>** `<id>` `<version>`

- Upstream: <official repository or package page>
- License: <SPDX id> (<link>)
- What it does for the user, in one sentence:
- Kind: python-uv / node / binary; protocol: http-api / mcp-http

## 验证

- [ ] `flint recipe lock <id> --check` passes (or the CI `locks` job output is committed)
- [ ] `flint recipe test <id>` passes on: macOS / Linux / Windows (CI runs it on all three)
- [ ] `healthPath` answers only once the app is ready; `check` proves the right version where possible
- [ ] `scripts/smoke/<id>.py` makes one real request (recommended)
- [ ] `support` lists only platforms where the test passes; `tier` stays `community`
- [ ] No secrets, models or personal data in the recipe or locks
