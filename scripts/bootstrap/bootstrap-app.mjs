#!/usr/bin/env node

import { readFile } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import {
  createFetchIamApplicationBootstrapClient,
  createIamApplicationBootstrap,
  hashManifestContent,
  loadBootstrapAuthProfileFromHome,
  resolveBootstrapAuth,
  resolveBootstrapAuthProfileCandidates,
  resolveBootstrapAuthProfileDir,
  resolveBootstrapAuthProfilePaths,
  resolveBootstrapEnvironmentFromEnv,
  writeRegisteredBootstrapCredential,
} from "@sdkwork/iam-application-bootstrap";

const scriptDir = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(scriptDir, "../..");

function parseArgs(argv) {
  const options = {
    configPath: "",
    backendBaseUrl: "",
    tenantId: "",
    organizationId: "",
    instanceKey: "",
    environment: "",
    primaryDomain: "",
    deployApplicationId: "",
    applicationType: "",
    accessPermissions: "",
    runtimeConfig: "",
    provisioningIdempotencyKey: "",
    authToken: "",
    username: "",
    password: "",
    bootstrapProfile: "",
  };

  for (let index = 0; index < argv.length; index += 1) {
    const arg = argv[index];
    if (arg === "--config" && argv[index + 1]) {
      options.configPath = argv[++index];
    } else if (arg === "--backend-base-url" && argv[index + 1]) {
      options.backendBaseUrl = argv[++index];
    } else if (arg === "--tenant-id" && argv[index + 1]) {
      options.tenantId = argv[++index];
    } else if (arg === "--organization-id" && argv[index + 1]) {
      options.organizationId = argv[++index];
    } else if (arg === "--instance-key" && argv[index + 1]) {
      options.instanceKey = argv[++index];
    } else if (arg === "--environment" && argv[index + 1]) {
      options.environment = argv[++index];
    } else if (arg === "--domain" && argv[index + 1]) {
      options.primaryDomain = argv[++index];
    } else if (arg === "--deploy-application-id" && argv[index + 1]) {
      options.deployApplicationId = argv[++index];
    } else if (arg === "--application-type" && argv[index + 1]) {
      options.applicationType = argv[++index];
    } else if (arg === "--access-permissions" && argv[index + 1]) {
      options.accessPermissions = argv[++index];
    } else if (arg === "--runtime-config" && argv[index + 1]) {
      options.runtimeConfig = argv[++index];
    } else if (arg === "--provisioning-idempotency-key" && argv[index + 1]) {
      options.provisioningIdempotencyKey = argv[++index];
    } else if (arg === "--auth-token" && argv[index + 1]) {
      options.authToken = argv[++index];
    } else if (arg === "--username" && argv[index + 1]) {
      options.username = argv[++index];
    } else if (arg === "--password" && argv[index + 1]) {
      options.password = argv[++index];
    } else if (
      (arg === "--bootstrap-profile" || arg === "--developer-profile" || arg === "--super-admin-profile")
      && argv[index + 1]
    ) {
      options.bootstrapProfile = argv[++index];
    }
  }

  return options;
}

function mapLifecycleForProfile(environment) {
  const normalized = `${environment ?? ""}`.trim().toLowerCase();
  if (normalized === "dev" || normalized === "local") return "development";
  if (normalized === "prod") return "production";
  if (normalized === "development" || normalized === "test" || normalized === "staging" || normalized === "production") {
    return normalized;
  }
  return undefined;
}

function hasBootstrapAuthCredentials(auth) {
  if (auth.authToken?.trim()) return true;
  const username = auth.username ?? auth.email;
  return Boolean(username?.trim() && auth.password?.trim());
}

function parseAccessPermissions(raw) {
  if (!raw) return undefined;
  return `${raw}`
    .split(",")
    .map((value) => value.trim())
    .filter((value) => value.length > 0);
}

function parseRuntimeConfig(raw) {
  if (!raw) return undefined;
  let parsed;
  try {
    parsed = JSON.parse(raw);
  } catch {
    throw new Error("--runtime-config must be a JSON object");
  }
  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
    throw new Error("--runtime-config must be a JSON object");
  }
  return parsed;
}

function buildProvisionInput(options) {
  const accessPermissions = parseAccessPermissions(options.accessPermissions);
  const runtimeConfig = parseRuntimeConfig(options.runtimeConfig);
  const provision = {
    ...(options.deployApplicationId ? { deployApplicationId: options.deployApplicationId } : {}),
    ...(options.applicationType ? { applicationType: options.applicationType } : {}),
    ...(accessPermissions !== undefined ? { accessPermissions } : {}),
    ...(runtimeConfig !== undefined ? { runtimeConfig } : {}),
    ...(options.provisioningIdempotencyKey
      ? { provisioningIdempotencyKey: options.provisioningIdempotencyKey }
      : {}),
  };
  return Object.keys(provision).length > 0 ? provision : undefined;
}

async function main() {
  const options = parseArgs(process.argv.slice(2));
  if (!options.configPath) {
    throw new Error("--config <path-to-agent.app.config.json> is required");
  }

  const configPath = resolve(options.configPath);
  const manifestRaw = await readFile(configPath, "utf8");
  const manifest = JSON.parse(manifestRaw);
  const manifestHash = hashManifestContent(manifestRaw);
  const envRecord = {
    ...process.env,
    ...(options.authToken ? { SDKWORK_IAM_BOOTSTRAP_DEVELOPER_AUTH_TOKEN: options.authToken } : {}),
    ...(options.username ? { SDKWORK_IAM_BOOTSTRAP_DEVELOPER_USERNAME: options.username } : {}),
    ...(options.password ? { SDKWORK_IAM_BOOTSTRAP_DEVELOPER_PASSWORD: options.password } : {}),
  };
  const lifecycleEnvironment = mapLifecycleForProfile(options.environment ?? envRecord.SDKWORK_ENV);
  const loadedProfile = await loadBootstrapAuthProfileFromHome({
    env: envRecord,
    profileName: options.bootstrapProfile || undefined,
    lifecycleEnvironment,
  });

  const environment = resolveBootstrapEnvironmentFromEnv(envRecord, {
    backendApiBaseUrl: options.backendBaseUrl || undefined,
    tenantId: options.tenantId || undefined,
    organizationId: options.organizationId || undefined,
    instanceKey: options.instanceKey || undefined,
    environment: options.environment || undefined,
    primaryDomain: options.primaryDomain || undefined,
  });

  const auth = resolveBootstrapAuth({
    env: envRecord,
    profile: loadedProfile?.profile ?? null,
  });
  if (!hasBootstrapAuthCredentials(auth)) {
    const candidates = resolveBootstrapAuthProfileCandidates({
      env: envRecord,
      profileName: options.bootstrapProfile || undefined,
      lifecycleEnvironment,
    });
    const profileDir = resolveBootstrapAuthProfileDir(envRecord);
    const expectedPaths = resolveBootstrapAuthProfilePaths({
      env: envRecord,
      profileName: options.bootstrapProfile || undefined,
      lifecycleEnvironment,
    });
    throw new Error(
      `no IAM bootstrap auth credentials — write ${expectedPaths[0] ?? join(profileDir, `${candidates[0] ?? "development"}.json`)} `
      + `(candidates: ${candidates.join(", ")}) or export SDKWORK_IAM_BOOTSTRAP_DEVELOPER_USERNAME/`
      + "SDKWORK_IAM_BOOTSTRAP_DEVELOPER_PASSWORD",
    );
  }

  const provision = buildProvisionInput({
    ...options,
    deployApplicationId: options.deployApplicationId || envRecord.SDKWORK_DEPLOY_APPLICATION_ID || "",
  });
  const client = createFetchIamApplicationBootstrapClient({
    baseUrl: environment.backendApiBaseUrl,
  });
  const bootstrap = createIamApplicationBootstrap({ client });
  const result = await bootstrap.bootstrapFromManifest({
    client,
    manifest,
    manifestHash,
    auth,
    profile: loadedProfile?.profile ?? null,
    environment,
    ...(provision ? { provision } : {}),
  });

  const token = result.env.SDKWORK_ACCESS_TOKEN?.trim();
  if (!token) {
    throw new Error("IAM application bootstrap did not return SDKWORK_ACCESS_TOKEN");
  }
  const credentialPaths = await writeRegisteredBootstrapCredential(
    dirname(configPath),
    {
      token,
      ...(result.appId ? { appId: result.appId } : {}),
      metadata: {
        environment: environment.environment,
        deploymentProfile: "standalone",
        source: "iam-application-bootstrap",
        ...(environment.backendApiBaseUrl ? { backend: environment.backendApiBaseUrl } : {}),
      },
    },
    { environment: environment.environment },
  );

  console.log(
    JSON.stringify(
      {
        deployApplicationId: result.deployApplicationId,
        applicationType: result.applicationType,
        provisioningIdempotencyKey: result.provisioningIdempotencyKey,
        tenantApplicationId: result.tenantApplicationId,
        appId: result.appId,
        version: result.version,
        credentialPath: credentialPaths[0],
        bootstrapAuthProfilePath: loadedProfile?.profilePath,
      },
      null,
      2,
    ),
  );
}

main().catch((error) => {
  console.error(error instanceof Error ? error.message : String(error));
  process.exitCode = 1;
});
