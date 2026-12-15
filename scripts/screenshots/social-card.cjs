// Render website/assets/social.png (1280x640) from social-card.html and the
// current catalog screenshot. Run after capture.py, with Playwright available
// (for example: NODE_PATH="$(npm root -g)" node scripts/screenshots/social-card.cjs).
const { chromium } = require("playwright");
const path = require("node:path");

(async () => {
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 1280, height: 640 } });
  await page.goto("file://" + path.join(__dirname, "social-card.html"));
  await page.waitForLoadState("networkidle");
  await page.screenshot({ path: path.join(__dirname, "../../website/assets/social.png") });
  await browser.close();
})();
