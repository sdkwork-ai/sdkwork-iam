import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const EXTERNAL_SEGMENT = `${path.sep}external${path.sep}`;
const NODE_MODULES_SEGMENT = `${path.sep}node_modules${path.sep}`;

export const forbiddenEnvKeyPattern =
  /^(?:VITE_(?:[A-Z0-9_]*_)?(?:ACCESS|AUTH|REFRESH|API)_TOKEN|VITE_(?:[A-Z0-9_]+_)?API_KEY|VITE_[A-Z0-9_]*SECRET[A-Z0-9_]*|SDKWORK_(?:AUTH|REFRESH)_TOKEN|SDKWORK(?:_[A-Z0-9_]+)?_API_KEY|SDKWORK_[A-Z0-9_]+_(?:ACCESS|AUTH)_TOKEN)\s*=/imu;

const DOCUMENTED_SERVER_ENV_PREFIXES = [
  /^SDKWORK_CLOUDROUTER_TOOL_API_/u,
  /^SDKWORK_CLOUDROUTER_EDGE_/u,
];

export function isForbiddenCredentialEnvAssignment(line) {
  const trimmed = `${line ?? ""}`.trim();
  if (!trimmed || trimmed.startsWith("#") || !forbiddenEnvKeyPattern.test(trimmed)) {
    return false;
  }
  const key = trimmed.split("=")[0]?.trim() ?? "";
  return !DOCUMENTED_SERVER_ENV_PREFIXES.some((prefix) => prefix.test(key));
}

export function isFirstPartyViteAppPath(absolutePath) {
  const normalized = absolutePath.split(path.sep).join(path.sep);
  if (normalized.includes(EXTERNAL_SEGMENT) || normalized.includes(NODE_MODULES_SEGMENT)) {
    return false;
  }
  if (normalized.includes(`${path.sep}backup${path.sep}`)) {
    return false;
  }
  if (normalized.includes(`${path.sep}_pc26-merge${path.sep}`)) {
    return false;
  }
  return true;
}

function readJson(filePath) {
  try {
    return JSON.parse(fs.readFileSync(filePath, "utf8"));
  } catch {
    return null;
  }
}

function isViteApplicationManifest(manifest) {
  if (!manifest) {
    return false;
  }

  const kind = `${manifest.kind ?? ""}`;
  if (kind && kind !== "agent.app" && kind !== "agent.app.config") {
    return false;
  }

  const appType = `${manifest.app?.appType ?? ""}`;
  const topFramework = `${manifest.runtime?.framework ?? ""}`;
  const nestedFramework = `${manifest.app?.runtime?.framework ?? ""}`;
  const nestedFamily = `${manifest.app?.runtime?.family ?? manifest.runtime?.family ?? ""}`;
  const runtimes = manifest.runtime?.runtimes ?? [];

  if (appType.includes("REACT") || appType.includes("VITE")) {
    return true;
  }
  if (/vite|react/i.test(topFramework) || /vite|react/i.test(nestedFramework)) {
    return true;
  }
  if (/^(?:h5|pc|desktop|web)$/iu.test(nestedFamily)) {
    return true;
  }
  return runtimes.some((runtime) => `${runtime}`.toUpperCase() === "WEB");
}

const VITE_CONFIG_NAMES = ["vite.config.ts", "vite.config.js", "vite.config.mjs"];

function findViteConfigInDirectory(directory) {
  return VITE_CONFIG_NAMES.map((name) => path.join(directory, name)).find((candidate) =>
    fs.existsSync(candidate),
  );
}

function findNestedViteConfigs(manifestDir) {
  const nestedRoots = ["apps", "packages"];
  const matches = [];

  for (const nestedRoot of nestedRoots) {
    const nestedDir = path.join(manifestDir, nestedRoot);
    if (!fs.existsSync(nestedDir)) {
      continue;
    }

    for (const entry of fs.readdirSync(nestedDir, { withFileTypes: true })) {
      if (!entry.isDirectory() || entry.name.startsWith("_")) {
        continue;
      }
      const candidateDir = path.join(nestedDir, entry.name);
      const viteConfigPath = findViteConfigInDirectory(candidateDir);
      if (viteConfigPath) {
        matches.push({
          appRoot: candidateDir,
          viteConfigPath,
        });
      }
    }
  }

  return matches;
}

function collectAppRoot(workspaceRoot, relativeDir, manifestPath, manifestDir) {
  const localViteConfigPath = findViteConfigInDirectory(manifestDir);
  if (localViteConfigPath) {
    return [
      {
        appRoot: manifestDir,
        relativeRoot: relativeDir.split(path.sep).join("/"),
        manifestPath,
        viteConfigPath: localViteConfigPath,
        envFiles: listEnvFiles(manifestDir),
      },
    ];
  }

  return findNestedViteConfigs(manifestDir).map((match) => ({
    appRoot: match.appRoot,
    relativeRoot: path.relative(workspaceRoot, match.appRoot).split(path.sep).join("/"),
    manifestPath,
    viteConfigPath: match.viteConfigPath,
    envFiles: listEnvFiles(match.appRoot),
  }));
}

function listEnvFiles(rootDir) {
  if (!fs.existsSync(rootDir)) {
    return [];
  }

  return fs
    .readdirSync(rootDir, { withFileTypes: true })
    .filter((entry) => entry.isFile() && entry.name.startsWith(".env"))
    .map((entry) => path.join(rootDir, entry.name));
}

function isGitIgnored(repoRoot, absolutePath) {
  try {
    execFileSync("git", ["check-ignore", "-q", "--", absolutePath], {
      cwd: repoRoot,
      stdio: "ignore",
    });
    return true;
  } catch {
    return false;
  }
}

function shouldScanEnvTemplateFile(repoRoot, envFile) {
  if (envFile.includes(".bootstrap.local")) {
    return false;
  }
  if (envFile.endsWith(".example")) {
    return true;
  }
  return !isGitIgnored(repoRoot, envFile);
}

const CONVENTIONAL_VITE_APP_DIR_PATTERN = /-(?:pc|h5|desktop)$/iu;

function discoverConventionalViteAppRoots(workspaceRoot) {
  const results = [];

  if (!fs.existsSync(workspaceRoot)) {
    return results;
  }

  for (const repoEntry of fs.readdirSync(workspaceRoot, { withFileTypes: true })) {
    if (!repoEntry.isDirectory() || repoEntry.name.startsWith(".")) {
      continue;
    }

    const repoDir = path.join(workspaceRoot, repoEntry.name);
    const appsDir = path.join(repoDir, "apps");
    if (!fs.existsSync(appsDir)) {
      continue;
    }

    for (const appEntry of fs.readdirSync(appsDir, { withFileTypes: true })) {
      if (!appEntry.isDirectory() || appEntry.name.startsWith("_")) {
        continue;
      }
      if (!CONVENTIONAL_VITE_APP_DIR_PATTERN.test(appEntry.name)) {
        continue;
      }

      const appDir = path.join(appsDir, appEntry.name);
      const viteConfigPath = findViteConfigInDirectory(appDir);
      if (!viteConfigPath || !isFirstPartyViteAppPath(viteConfigPath)) {
        continue;
      }

      const manifestPath = path.join(appDir, "agent.app.config.json");
      results.push({
        appRoot: appDir,
        relativeRoot: path.relative(workspaceRoot, appDir).split(path.sep).join("/"),
        manifestPath: fs.existsSync(manifestPath) ? manifestPath : path.join(repoDir, "agent.app.config.json"),
        viteConfigPath,
        envFiles: listEnvFiles(appDir),
      });
    }

    const packagesDir = path.join(repoDir, "packages");
    if (fs.existsSync(packagesDir)) {
      for (const packageEntry of fs.readdirSync(packagesDir, { withFileTypes: true })) {
        if (!packageEntry.isDirectory() || packageEntry.name.startsWith("_")) {
          continue;
        }
        if (!/-desktop$/iu.test(packageEntry.name)) {
          continue;
        }
        const packageDir = path.join(packagesDir, packageEntry.name);
        const viteConfigPath = findViteConfigInDirectory(packageDir);
        if (!viteConfigPath || !isFirstPartyViteAppPath(viteConfigPath)) {
          continue;
        }
        results.push({
          appRoot: packageDir,
          relativeRoot: path.relative(workspaceRoot, packageDir).split(path.sep).join("/"),
          manifestPath: path.join(repoDir, "agent.app.config.json"),
          viteConfigPath,
          envFiles: listEnvFiles(packageDir),
        });
      }
    }
  }

  return results;
}

function discoverExplicitAdditionalHosts(workspaceRoot) {
  const relativeRoots = [
    "sdkwork-kernel/sdkwork-kernel-ui",
    "sdkwork-notes/sdkwork-notes-pc-react/packages/sdkwork-notes-pc-desktop",
  ];
  const results = [];

  for (const relativeRoot of relativeRoots) {
    const appRoot = path.join(workspaceRoot, relativeRoot);
    const viteConfigPath = findViteConfigInDirectory(appRoot);
    if (!viteConfigPath || !isFirstPartyViteAppPath(viteConfigPath)) {
      continue;
    }
    const manifestPath = [
      path.join(appRoot, "agent.app.config.json"),
      path.join(appRoot, "../../agent.app.config.json"),
      path.join(appRoot, "../../../agent.app.config.json"),
    ].find((candidate) => fs.existsSync(candidate));
    results.push({
      appRoot,
      relativeRoot,
      manifestPath: manifestPath ?? path.join(appRoot, "agent.app.config.json"),
      viteConfigPath,
      envFiles: listEnvFiles(appRoot),
    });
  }

  return results;
}

export function listRepoRootsWithManifest(workspaceRoot) {
  const roots = [];

  function walk(relativeDir = "") {
    const absoluteDir = path.join(workspaceRoot, relativeDir);
    if (!fs.existsSync(absoluteDir)) {
      return;
    }

    const manifestPath = path.join(absoluteDir, "agent.app.config.json");
    if (fs.existsSync(manifestPath) && isFirstPartyViteAppPath(manifestPath)) {
      roots.push(absoluteDir);
    }

    for (const entry of fs.readdirSync(absoluteDir, { withFileTypes: true })) {
      if (!entry.isDirectory() || entry.name.startsWith(".") || entry.name === "node_modules") {
        continue;
      }
      if (entry.name === "external" || entry.name === "dist" || entry.name === "target") {
        continue;
      }
      walk(path.join(relativeDir, entry.name));
    }
  }

  walk();
  return roots;
}

export function listTrackedEnvTemplateOffenders(workspaceRoot) {
  const offenders = [];
  const repoRoots = listRepoRootsWithManifest(workspaceRoot);

  for (const repoRoot of repoRoots) {
    for (const envFile of listEnvFiles(repoRoot)) {
      if (!shouldScanEnvTemplateFile(repoRoot, envFile)) {
        continue;
      }
      const contents = fs.readFileSync(envFile, "utf8");
      for (const line of contents.split(/\r?\n/u)) {
        const trimmed = line.trim();
        if (!trimmed || trimmed.startsWith("#")) {
          continue;
        }
        if (isForbiddenCredentialEnvAssignment(trimmed)) {
          offenders.push(`${path.relative(workspaceRoot, envFile)}: ${trimmed}`);
        }
        if (/^SDKWORK_ACCESS_TOKEN=\s*\S+/u.test(trimmed) && !envFile.endsWith(".bootstrap.local")) {
          offenders.push(`${path.relative(workspaceRoot, envFile)}: ${trimmed}`);
        }
      }
    }

    const configsDir = path.join(repoRoot, "configs");
    if (fs.existsSync(configsDir)) {
      const nestedEnvFiles = [];
      function walkConfigs(dir) {
        for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
          const entryPath = path.join(dir, entry.name);
          if (entry.isDirectory()) {
            walkConfigs(entryPath);
          } else if (entry.isFile() && entry.name.startsWith(".env")) {
            nestedEnvFiles.push(entryPath);
          }
        }
      }
      walkConfigs(configsDir);
      for (const envFile of nestedEnvFiles) {
        const contents = fs.readFileSync(envFile, "utf8");
        for (const line of contents.split(/\r?\n/u)) {
          const trimmed = line.trim();
          if (!trimmed || trimmed.startsWith("#")) {
            continue;
          }
          if (isForbiddenCredentialEnvAssignment(trimmed)) {
            offenders.push(`${path.relative(workspaceRoot, envFile)}: ${trimmed}`);
          }
        }
      }
    }

    const appsDir = path.join(repoRoot, "apps");
    if (fs.existsSync(appsDir)) {
      for (const appEntry of fs.readdirSync(appsDir, { withFileTypes: true })) {
        if (!appEntry.isDirectory()) {
          continue;
        }
        for (const envFile of listEnvFiles(path.join(appsDir, appEntry.name))) {
          if (!shouldScanEnvTemplateFile(repoRoot, envFile)) {
            continue;
          }
          const contents = fs.readFileSync(envFile, "utf8");
          for (const line of contents.split(/\r?\n/u)) {
            const trimmed = line.trim();
            if (!trimmed || trimmed.startsWith("#")) {
              continue;
            }
            if (isForbiddenCredentialEnvAssignment(trimmed)) {
              offenders.push(`${path.relative(workspaceRoot, envFile)}: ${trimmed}`);
            }
            if (/^SDKWORK_ACCESS_TOKEN=\s*\S+/u.test(trimmed)) {
              offenders.push(`${path.relative(workspaceRoot, envFile)}: ${trimmed}`);
            }
          }
        }
      }
    }
  }

  return offenders;
}

function walkForManifests(workspaceRoot, relativeDir = "", results = []) {
  const absoluteDir = path.join(workspaceRoot, relativeDir);
  if (!fs.existsSync(absoluteDir)) {
    return results;
  }

  const manifestPath = path.join(absoluteDir, "agent.app.config.json");
  if (fs.existsSync(manifestPath) && isFirstPartyViteAppPath(manifestPath)) {
    const manifest = readJson(manifestPath);
    if (isViteApplicationManifest(manifest)) {
      results.push(...collectAppRoot(workspaceRoot, relativeDir, manifestPath, absoluteDir));
    }
  }

  for (const entry of fs.readdirSync(absoluteDir, { withFileTypes: true })) {
    if (!entry.isDirectory()) {
      continue;
    }
    if (entry.name === "node_modules" || entry.name === ".git" || entry.name === "dist") {
      continue;
    }
    if (entry.name.startsWith("_")) {
      continue;
    }
    walkForManifests(workspaceRoot, path.join(relativeDir, entry.name), results);
  }

  return results;
}

export function discoverViteAppRoots(workspaceRoot) {
  const roots = [
    ...walkForManifests(workspaceRoot),
    ...discoverConventionalViteAppRoots(workspaceRoot),
    ...discoverExplicitAdditionalHosts(workspaceRoot),
  ];
  const deduped = new Map();
  for (const root of roots) {
    deduped.set(root.viteConfigPath, root);
  }
  return [...deduped.values()].sort((left, right) =>
    left.relativeRoot.localeCompare(right.relativeRoot),
  );
}

export function listForbiddenEnvOffenders(workspaceRoot, appRoots = discoverViteAppRoots(workspaceRoot)) {
  const offenders = [];

  for (const appRoot of appRoots) {
    for (const envFilePath of appRoot.envFiles) {
      const contents = fs.readFileSync(envFilePath, "utf8");
      for (const line of contents.split(/\r?\n/u)) {
        const trimmed = line.trim();
        if (!trimmed || trimmed.startsWith("#")) {
          continue;
        }
        if (isForbiddenCredentialEnvAssignment(trimmed)) {
          offenders.push(`${path.relative(workspaceRoot, envFilePath)}: ${trimmed}`);
        }
      }
    }
  }

  return offenders;
}

export function viteConfigInjectsPrivateAccessToken(source) {
  return (
    source.includes("process.env.SDKWORK_ACCESS_TOKEN")
    || source.includes("buildSdkworkVitePrivateEnvDefine(")
    || source.includes("createTerminalAppViteConfig(")
    || source.includes("createBirdcoderVitePlugins(")
  );
}

export function listViteConfigsMissingPrivateEnvDefine(
  workspaceRoot,
  appRoots = discoverViteAppRoots(workspaceRoot),
) {
  const offenders = [];

  for (const appRoot of appRoots) {
    const contents = fs.readFileSync(appRoot.viteConfigPath, "utf8");
    if (!viteConfigInjectsPrivateAccessToken(contents)) {
      offenders.push(path.relative(workspaceRoot, appRoot.viteConfigPath));
    }
  }

  return offenders;
}
