/**
 * Reports every copy key a certification surface asks for that the canonical
 * bundle does not define.
 *
 * The screenshot review caught a raw `enterprise_certification.field.subject_id_type`
 * heading, which means a renderer can reference a key that no unit test exercised.
 * This check reads the actual source of every surface and the actual runtime
 * bundle, so a new label cannot ship without its string.
 *
 * Run: `pnpm exec tsx tools/enterprise-certification-harness/check-copy.ts`
 */

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { sdkworkEnterpriseCertificationEnUsMessages as en } from '../../apps/sdkwork-iam-common/packages/sdkwork-iam-enterprise-certification-core/src/i18n/en-US.ts';
import { sdkworkEnterpriseCertificationZhCnMessages as zh } from '../../apps/sdkwork-iam-common/packages/sdkwork-iam-enterprise-certification-core/src/i18n/zh-CN.ts';

const HERE = path.dirname(fileURLToPath(import.meta.url));

/**
 * Every surface that renders this flow. A key referenced by any of them must
 * exist in the bundle the user's client actually ships, so the check spans all
 * three rather than only the surface that happened to be screenshotted.
 */
const SURFACE_DIRS = [
  '../../apps/sdkwork-iam-pc/packages/sdkwork-iam-pc-enterprise-certification/src',
  '../../apps/sdkwork-iam-h5/packages/sdkwork-iam-h5-enterprise-certification/src',
  '../../apps/sdkwork-iam-mini-program/packages/sdkwork-iam-mp-enterprise-certification/src',
].map((relative) => path.resolve(HERE, relative));

const keys = new Set<string>();
for (const dir of SURFACE_DIRS) {
  if (!fs.existsSync(dir)) {
    continue;
  }
  for (const entry of fs.readdirSync(dir, { recursive: true, withFileTypes: true })) {
    if (!entry.isFile() || !/\.(?:ts|tsx)$/u.test(entry.name)) {
      continue;
    }
    const full = path.join(entry.parentPath ?? dir, entry.name);
    const source = fs.readFileSync(full, 'utf8');
    for (const match of source.matchAll(/'(enterprise_certification\.[a-z_.]+)'/g)) {
      const key = match[1];
      if (key !== undefined) {
        keys.add(key);
      }
    }
  }
}

const missingZh = [...keys].filter((key) => !(key in zh));
const missingEn = [...keys].filter((key) => !(key in en));

if (missingZh.length === 0 && missingEn.length === 0) {
  process.stdout.write(`all ${keys.size} renderer copy keys are defined in both locales\n`);
  process.exit(0);
}

process.stderr.write(
  `missing copy keys\n  zh-CN: ${missingZh.length === 0 ? 'none' : missingZh.join(', ')}\n`
  + `  en-US: ${missingEn.length === 0 ? 'none' : missingEn.join(', ')}\n`,
);
process.exit(1);
