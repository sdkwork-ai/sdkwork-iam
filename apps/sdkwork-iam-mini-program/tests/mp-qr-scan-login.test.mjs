/**
 * Build-contract test for WeChat QR scan login in the IAM mini program.
 *
 * getwxacodeunlimit cannot carry a query string on `page`; its 32-char `scene`
 * is the only per-code parameter channel. URL Link mode instead passes
 * session_key/scan_token/purpose as page query. The shipped login page must
 * accept both shapes and complete the QR session after authentication.
 */

import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const appRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');

function read(relativePath) {
  return fs.readFileSync(path.join(appRoot, relativePath), 'utf8');
}

test('the shipped login page decodes the mini program scene into the QR scan context', () => {
  const relativePath = 'src/pages/login/index.js';
  const source = read(relativePath);
  {
    assert.match(source, /options\.scene/, `${relativePath} must read the mini program scene option`);
    assert.match(
      source,
      /prefix === "L" \|\| prefix === "R"/,
      `${relativePath} must distinguish login and registration scene prefixes`,
    );
    assert.match(
      source,
      /purpose = prefix === "R" \? "register" : "login"/,
      `${relativePath} must map scene prefix to the QR session purpose`,
    );
    assert.match(
      source,
      /scanToken = sessionKey/,
      `${relativePath} must present the scene session key as the scanner credential`,
    );
    assert.match(
      source,
      /completeQrLogin/,
      `${relativePath} must complete the QR session after authentication`,
    );
  }
});

test('registration from a mini program QR scene routes through the register page before completing', () => {
  const loginSource = read('src/pages/login/index.js');
  assert.match(loginSource, /this\.scanLoginPurpose === "register"/);
  assert.match(loginSource, /navigateTo\(IAM_MP_PAGE_PATHS\.register\)/);

  const registerSource = read('src/pages/register/index.js');
  assert.match(registerSource, /globalData\.scanLoginContext/);
  assert.match(registerSource, /completeQrLogin/);
});
