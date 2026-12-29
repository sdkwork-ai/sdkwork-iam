import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { discoverViteAppRoots } from "./discover-vite-app-roots.mjs";

// Detects a generated Vite config that still hardcodes an absolute checkout
// root. Written as a pattern instead of a literal needle so it keeps matching
// after the workspace moves to another drive — the previous literal stopped
// matching after relocation and read as a machine binding of its own.
const ABSOLUTE_CHECKOUT_ROOT_RE = /[A-Za-z]:[\\/]{1,2}sdkwork-space[\\/]{1,2}/i;

function ensureNodePathImports(source) {
  let next = source;
  if (!next.includes("from 'node:path'") && !next.includes('from "node:path"')) {
    next = `import path from 'node:path';\n${next}`;
  }
  if (!next.includes("fileURLToPath")) {
    next = `import { fileURLToPath } from 'node:url';\n${next}`;
  }
  return next;
}

function repairMissingDefineConfigReturnClose(source) {
  if (!/export default defineConfig\(\(\{/u.test(source)) {
    return null;
  }
  if (!/return\s*\{/u.test(source)) {
    return null;
  }
  if (/\n\s*\};\s*\n\}\);?\s*$/u.test(source.trimEnd())) {
    return null;
  }
  if (!/\n\}\);?\s*$/u.test(source.trimEnd())) {
    return null;
  }

  return source.replace(/\n\}\);?\s*$/u, "\n  };\n});");
}

export function findViteConfigsWithBrokenReturnClose(workspaceRoot) {
  const issues = [];

  for (const appRoot of discoverViteAppRoots(workspaceRoot)) {
    const source = fs.readFileSync(appRoot.viteConfigPath, "utf8");
    if (repairMissingDefineConfigReturnClose(source)) {
      issues.push(path.relative(workspaceRoot, appRoot.viteConfigPath));
    }
  }

  return issues;
}

function repairBrokenViteConfig(source, configPath) {
  let next = source;
  let changed = false;

  const returnCloseFix = repairMissingDefineConfigReturnClose(next);
  if (returnCloseFix) {
    next = returnCloseFix;
    changed = true;
  }

  if (ABSOLUTE_CHECKOUT_ROOT_RE.test(next)) {
    next = ensureNodePathImports(next);
    next = next.replace(
      /const env = loadEnv\(mode,\s*['"][^'"]+['"],\s*['"]['"]\s*\);/u,
      "const env = loadEnv(mode, path.dirname(fileURLToPath(import.meta.url)), '');",
    );
    changed = true;
  }

  return changed ? next : null;
}

export function repairWorkspaceViteCredentialPatches(workspaceRoot, { dryRun = false } = {}) {
  const repaired = [];
  const appRoots = discoverViteAppRoots(workspaceRoot);

  for (const appRoot of appRoots) {
    const original = fs.readFileSync(appRoot.viteConfigPath, "utf8");
    const fixed = repairBrokenViteConfig(original, appRoot.viteConfigPath);
    if (fixed) {
      repaired.push(path.relative(workspaceRoot, appRoot.viteConfigPath));
      if (!dryRun) {
        fs.writeFileSync(appRoot.viteConfigPath, fixed, "utf8");
      }
    }
  }

  return repaired;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const workspaceRoot = path.resolve(import.meta.dirname, "../../..");
  const dryRun = process.argv.includes("--dry-run");
  const repaired = repairWorkspaceViteCredentialPatches(workspaceRoot, { dryRun });
  console.log(JSON.stringify({ repaired }, null, 2));
}
