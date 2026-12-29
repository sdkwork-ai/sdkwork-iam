import fs from "node:fs";
import path from "node:path";

const EXTERNAL_SEGMENT = `${path.sep}external${path.sep}`;
const BACKUP_SEGMENT = `${path.sep}backup${path.sep}`;
const TEST_FILE_PATTERN = /(?:\.test\.|\.spec\.|__tests__|tests[\\/]fixtures[\\/]|tests[\\/].*_test\.rs$|tests[\\/].*\.rs$|_test\.dart$)/iu;
const SOURCE_FILE_PATTERN = /\.(?:rs|ts|tsx|js|mjs|dart|d\.ts)$/iu;

const RUNTIME_SCOPED_CREDENTIAL_ENV_PATTERNS = [
  /std::env::var\(\s*["']SDKWORK_(?!ACCESS_TOKEN["'])[A-Z0-9_]+_(?:ACCESS|AUTH)_TOKEN["']\s*\)/gu,
  /env::var\(\s*["']SDKWORK_(?!ACCESS_TOKEN["'])[A-Z0-9_]+_(?:ACCESS|AUTH)_TOKEN["']\s*\)/gu,
  /std::env::var\(\s*["']SDKWORK_RUNTIME_NODE_AUTH_TOKEN["']\s*\)/gu,
  /env::var\(\s*["']SDKWORK_RUNTIME_NODE_AUTH_TOKEN["']\s*\)/gu,
  /process\.env\.SDKWORK_(?!ACCESS_TOKEN\b)[A-Z0-9_]+_(?:ACCESS|AUTH)_TOKEN/gu,
  /process\.env\.SDKWORK_(?:AUTH|REFRESH)_TOKEN\b/gu,
  /env\.SDKWORK_(?:AUTH|REFRESH)_TOKEN\b/gu,
  /import\.meta\.env\.VITE_(?:[A-Z0-9_]*_)?(?:ACCESS|AUTH|REFRESH|API)_TOKEN/gu,
  /String\.fromEnvironment\(\s*['"]SDKWORK_(?!ACCESS_TOKEN['"])[A-Z0-9_]+_(?:ACCESS|AUTH|REFRESH)_TOKEN['"]\s*\)/gu,
  /String\.fromEnvironment\(\s*['"]SDKWORK_(?:AUTH|REFRESH)_TOKEN['"]\s*\)/gu,
];

const FORBIDDEN_VITE_ENV_TYPING_PATTERN =
  /readonly\s+VITE_(?:[A-Z0-9_]*_)?(?:ACCESS|AUTH|REFRESH|API)_TOKEN\??/gu;

const TRACKED_PRIVATE_SECRET_VALUE_PATTERN =
  /^(?:GEMINI_API_KEY|OPENAI_API_KEY|AWS_SECRET_ACCESS_KEY)=\s*\S+/u;

function isFirstPartySourcePath(absolutePath) {
  const normalized = absolutePath.split(path.sep).join(path.sep);
  if (
    normalized.includes(EXTERNAL_SEGMENT)
    || normalized.includes(`${path.sep}node_modules${path.sep}`)
    || normalized.includes(BACKUP_SEGMENT)
    || normalized.includes(`${path.sep}_pc26-merge${path.sep}`)
  ) {
    return false;
  }
  return true;
}

function isTestLikeSourcePath(absolutePath) {
  return TEST_FILE_PATTERN.test(absolutePath);
}

function walkSourceFiles(workspaceRoot, relativeDir = "", results = []) {
  const absoluteDir = path.join(workspaceRoot, relativeDir);
  if (!fs.existsSync(absoluteDir)) {
    return results;
  }

  for (const entry of fs.readdirSync(absoluteDir, { withFileTypes: true })) {
    if (entry.isDirectory()) {
      if (["node_modules", ".git", "dist", "target", "bak"].includes(entry.name)) {
        continue;
      }
      walkSourceFiles(workspaceRoot, path.join(relativeDir, entry.name), results);
      continue;
    }

    if (!SOURCE_FILE_PATTERN.test(entry.name)) {
      continue;
    }

    const absolutePath = path.join(absoluteDir, entry.name);
    if (!isFirstPartySourcePath(absolutePath) || isTestLikeSourcePath(absolutePath)) {
      continue;
    }

    results.push(absolutePath);
  }

  return results;
}

export function listRuntimeScopedCredentialEnvOffenders(workspaceRoot) {
  const offenders = [];

  for (const sourcePath of walkSourceFiles(workspaceRoot)) {
    const contents = fs.readFileSync(sourcePath, "utf8");
    for (const pattern of RUNTIME_SCOPED_CREDENTIAL_ENV_PATTERNS) {
      pattern.lastIndex = 0;
      const match = pattern.exec(contents);
      if (match) {
        offenders.push(`${path.relative(workspaceRoot, sourcePath)}: ${match[0]}`);
        break;
      }
    }

    if (sourcePath.endsWith("vite-env.d.ts")) {
      FORBIDDEN_VITE_ENV_TYPING_PATTERN.lastIndex = 0;
      const typingMatch = FORBIDDEN_VITE_ENV_TYPING_PATTERN.exec(contents);
      if (typingMatch) {
        offenders.push(`${path.relative(workspaceRoot, sourcePath)}: ${typingMatch[0]}`);
      }
    }
  }

  return offenders;
}

export function listTrackedPrivateSecretPlaceholderOffenders(workspaceRoot, repoRoots) {
  const offenders = [];

  for (const repoRoot of repoRoots) {
    const envFiles = [];
    function walkEnv(dir) {
      if (!fs.existsSync(dir)) {
        return;
      }
      if (dir.includes(`${path.sep}backup${path.sep}`) || dir.includes(`${path.sep}_pc26-merge${path.sep}`)) {
        return;
      }
      for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
        const entryPath = path.join(dir, entry.name);
        if (entry.isDirectory()) {
          if (entry.name === "node_modules" || entry.name === "external" || entry.name.startsWith("_")) {
            continue;
          }
          walkEnv(entryPath);
        } else if (entry.isFile() && entry.name.startsWith(".env") && !entry.name.includes(".bootstrap.local")) {
          envFiles.push(entryPath);
        }
      }
    }
    walkEnv(repoRoot);

    for (const envFile of envFiles) {
      const contents = fs.readFileSync(envFile, "utf8");
      for (const line of contents.split(/\r?\n/u)) {
        const trimmed = line.trim();
        if (!trimmed || trimmed.startsWith("#")) {
          continue;
        }
        if (TRACKED_PRIVATE_SECRET_VALUE_PATTERN.test(trimmed)) {
          offenders.push(`${path.relative(workspaceRoot, envFile)}: ${trimmed}`);
        }
      }
    }
  }

  return offenders;
}
