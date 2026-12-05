/**
 * Captures the enterprise certification component in every reviewable state.
 *
 * Each scenario is a URL the harness understands; this script opens it, waits for
 * the component to leave its loading state, and writes a PNG. Run it with the
 * harness server already listening:
 *
 *   pnpm exec vite --port 5199   # in ./tools/enterprise-certification-harness
 *   node tools/enterprise-certification-harness/capture.mjs
 *
 * Output: `.screenshots/enterprise-certification/<scenario>.png`.
 */

import fs from 'node:fs/promises';
import path from 'node:path';
import process from 'node:process';
import { createRequire } from 'node:module';
import { fileURLToPath, pathToFileURL as urlPathToFileURL } from 'node:url';

/**
 * Resolves `playwright` from the sibling Cloud Router checkout.
 *
 * This harness lives in `sdkwork-iam`, which does not depend on Playwright: the
 * browser tooling is already installed next to the app whose UI this reviews, so
 * importing it across the workspace boundary avoids adding a dev dependency to
 * the IAM package graph just for screenshots.
 */
async function loadChromium() {
  const require = createRequire(import.meta.url);
  const here = path.dirname(fileURLToPath(import.meta.url));
  const candidates = [
    path.resolve(here, '../../node_modules/playwright'),
    path.resolve(here, '../../../sdkwork-cloudrouter/node_modules/.pnpm/playwright@1.61.1/node_modules/playwright'),
    path.resolve(process.env.PLAYWRIGHT_MODULE ?? '', 'index.js'),
  ];
  for (const candidate of candidates) {
    if (!candidate) {
      continue;
    }
    try {
      // `createRequire` resolves both the directory (through `main`) and a bare
      // specifier, which `import()` cannot do for an absolute Windows path.
      const resolved = require.resolve(path.join(candidate, 'index.js'));
      const module = await import(pathToFileURL(resolved).href);
      // The package is CommonJS: a dynamic `import()` of it exposes the API on
      // `default`, and only some bundlers mirror the named exports.
      const chromium = module.chromium ?? module.default?.chromium;
      if (chromium) {
        return chromium;
      }
    } catch {
      // Try the next candidate; only a total miss is fatal.
    }
  }
  throw new Error(
    'Playwright is not resolvable. Install it next to this repository or set PLAYWRIGHT_MODULE to the playwright package directory.',
  );
}

function pathToFileURL(target) {
  return urlPathToFileURL(target);
}

const BASE_URL = process.env.HARNESS_BASE_URL ?? 'http://127.0.0.1:5199';
const OUTPUT_DIR = path.resolve(
  process.cwd(),
  '.screenshots/enterprise-certification',
);

/** Screens worth reviewing, in the order the applicant meets them. */
const SCENARIOS = [
  ['wizard-jurisdiction', 'wizard_jurisdiction'],
  ['wizard-entity', 'wizard_entity'],
  ['wizard-subject', 'wizard_subject'],
  ['wizard-evidence', 'wizard_evidence'],
  ['wizard-representatives', 'wizard_representatives'],
  ['wizard-review', 'wizard_review'],
  ['wizard-pending', 'wizard_pending'],
  ['wizard-verified', 'wizard_verified'],
  ['wizard-rejected', 'wizard_rejected'],
  ['wizard-expired', 'wizard_expired'],
  ['wizard-forbidden', 'wizard_forbidden'],
  ['card-unverified', 'card_unverified'],
  ['card-pending', 'card_pending'],
  ['card-verified', 'card_verified'],
  ['card-rejected', 'card_rejected'],
];

async function main() {
  await fs.mkdir(OUTPUT_DIR, { recursive: true });
  const chromium = await loadChromium();
  const browser = await chromium.launch();
  const page = await browser.newPage({
    deviceScaleFactor: 2,
    viewport: { width: 1100, height: 900 },
  });

  const consoleErrors = [];
  page.on('console', (message) => {
    if (message.type() === 'error') {
      consoleErrors.push(message.text());
    }
  });
  page.on('pageerror', (error) => consoleErrors.push(String(error)));

  for (const [name, scenario] of SCENARIOS) {
    await page.goto(`${BASE_URL}/?scenario=${scenario}`, { waitUntil: 'networkidle' });
    // The harness renders a loading line until `open()` resolves; waiting for
    // the rendered root is what guarantees the screenshot is of a settled UI.
    // The wizard and the status card carry different roots, so either settles.
    const root = page.locator('[data-enterprise-certification], [data-enterprise-certification-status]').first();
    await root.waitFor({ state: 'visible', timeout: 20_000 });
    await page.waitForLoadState('networkidle');
    const file = path.join(OUTPUT_DIR, `${name}.png`);
    await root.screenshot({ path: file });
    process.stdout.write(`captured ${path.relative(process.cwd(), file)}\n`);
  }

  await browser.close();
  if (consoleErrors.length > 0) {
    process.stderr.write(`\nconsole errors during capture:\n${consoleErrors.join('\n')}\n`);
    process.exitCode = 1;
    return;
  }
  process.stdout.write(`\n${SCENARIOS.length} screenshots in ${path.relative(process.cwd(), OUTPUT_DIR)}\n`);
}

await main();
