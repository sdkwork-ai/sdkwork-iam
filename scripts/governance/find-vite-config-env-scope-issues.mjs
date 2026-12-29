import fs from "node:fs";
import path from "node:path";

const workspaceRoot = path.resolve(import.meta.dirname, "../../..");
const skipPattern = /[\\/]external[\\/]|[\\/]node_modules[\\/]|[\\/]backup[\\/]|[\\/]_pc26-merge[\\/]/u;

function walkViteConfigs(dir, results = []) {
  if (!fs.existsSync(dir) || skipPattern.test(dir)) {
    return results;
  }

  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const absolutePath = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (["node_modules", ".git", "dist", "target"].includes(entry.name)) {
        continue;
      }
      walkViteConfigs(absolutePath, results);
      continue;
    }

    if (/^vite\.config\.(?:ts|js|mjs)$/u.test(entry.name)) {
      results.push(absolutePath);
    }
  }

  return results;
}

export function findViteConfigEnvScopeIssues(workspaceRootPath = workspaceRoot) {
  const issues = [];

  for (const configPath of walkViteConfigs(workspaceRootPath)) {
    const source = fs.readFileSync(configPath, "utf8");
    if (!source.includes("env.SDKWORK_ACCESS_TOKEN")) {
      continue;
    }

    const envUseIndex = source.indexOf("env.SDKWORK_ACCESS_TOKEN");
    const loadEnvIndex = source.indexOf("const env = loadEnv");
    const relativePath = path.relative(workspaceRootPath, configPath);

    if (loadEnvIndex === -1) {
      issues.push({ path: relativePath, reason: "missing const env = loadEnv" });
      continue;
    }

    if (loadEnvIndex > envUseIndex) {
      issues.push({ path: relativePath, reason: "env used before const env = loadEnv" });
      continue;
    }

    const beforeUse = source.slice(0, envUseIndex);
    const outerFunctionMatch = beforeUse.match(/function\s+(\w+)/gu);
    const defineConfigMatch = beforeUse.lastIndexOf("defineConfig");
    const lastFunctionBeforeUse = outerFunctionMatch
      ? beforeUse.lastIndexOf(`function ${outerFunctionMatch[outerFunctionMatch.length - 1]}`)
      : -1;

    if (
      lastFunctionBeforeUse > defineConfigMatch
      && beforeUse.slice(lastFunctionBeforeUse, envUseIndex).includes("env.SDKWORK_ACCESS_TOKEN")
    ) {
      const between = source.slice(lastFunctionBeforeUse, envUseIndex);
      if (!between.includes("const env = loadEnv")) {
        issues.push({ path: relativePath, reason: "env referenced in nested function without local loadEnv" });
      }
    }
  }

  return issues;
}

if (process.argv[1] && path.resolve(process.argv[1]) === path.resolve(import.meta.filename)) {
  const issues = findViteConfigEnvScopeIssues();
  console.log(JSON.stringify({ issueCount: issues.length, issues }, null, 2));
  process.exit(issues.length > 0 ? 1 : 0);
}
