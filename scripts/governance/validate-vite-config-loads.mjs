import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { discoverViteAppRoots } from "./discover-vite-app-roots.mjs";

const workspaceRoot = path.resolve(import.meta.dirname, "../../..");
const skipLoadPattern = /[\\/]external[\\/]|[\\/]backup[\\/]|[\\/]_pc26-merge[\\/]/u;

export async function validateViteConfigLoads(workspaceRootPath = workspaceRoot) {
  const appRoots = discoverViteAppRoots(workspaceRootPath);
  const failures = [];
  const skipped = [];

  for (const appRoot of appRoots) {
    const configPath = appRoot.viteConfigPath;
    if (skipLoadPattern.test(configPath)) {
      skipped.push(path.relative(workspaceRootPath, configPath));
      continue;
    }

    const appDir = path.dirname(configPath);
    const nodeModulesPath = path.join(appDir, "node_modules");
    if (!fs.existsSync(nodeModulesPath)) {
      skipped.push(`${path.relative(workspaceRootPath, configPath)} (no node_modules)`);
      continue;
    }

    try {
      const moduleUrl = `${pathToFileURL(configPath).href}?t=${Date.now()}`;
      await import(moduleUrl);
    } catch (error) {
      failures.push({
        path: path.relative(workspaceRootPath, configPath),
        message: error instanceof Error ? error.message : String(error),
      });
    }
  }

  return { checked: appRoots.length - skipped.length, skipped, failures };
}

if (process.argv[1] && path.resolve(process.argv[1]) === path.resolve(import.meta.filename)) {
  validateViteConfigLoads()
    .then(({ checked, skipped, failures }) => {
      console.log(JSON.stringify({ checked, skippedCount: skipped.length, failureCount: failures.length, failures }, null, 2));
      process.exit(failures.length > 0 ? 1 : 0);
    })
    .catch((error) => {
      console.error(error);
      process.exit(1);
    });
}
