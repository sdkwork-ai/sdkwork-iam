#!/usr/bin/env node

/**
 * Server-side IAM account operations.
 *
 * Authority: `sdkwork-specs/IAM_ACCOUNT_OPERATIONS_SPEC.md`.
 *
 * Command contract:
 *   iam-account register       --actor <admin> --user <name> --account-type <type> --password-stdin <path>
 *   iam-account reset-password --actor <admin> --user <account-or-email> --password-stdin <path>
 *   iam-account assign-role    --actor <admin> --user <account-or-email> --role <code>
 *   iam-account list-account-types
 *
 * The command uses the IAM app-api and backend-api HTTP authorities only. It
 * has no listener and never writes users, credentials, memberships, or role
 * bindings with SQL.
 */

import { readFileSync, statSync } from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

import {
  AccountTypeCatalogError,
  isValidRoleCode,
  loadAccountTypeCatalog,
  resolveAccountTypeRoles,
} from './account-types.mjs';
import {
  IamApiError,
  createIamClient,
  resolveIamOrigin,
} from './iam-client.mjs';

const DEFAULT_TENANT_ID = '100001';
const DEFAULT_ORGANIZATION_ID = '0';
const DEFAULT_APP_ID = 'sdkwork-iam';
const DEFAULT_TIMEOUT_MS = 10_000;
const ACTOR_DEVICE_ID = 'sdkwork-iam-account-actor';
const PASSWORD_MIN_LENGTH = 8;
const PASSWORD_MAX_LENGTH = 64;
const ORG_ROLE_PREFIX = 'org_';
const ADMINISTRATIVE_ROLE_CODES = new Set([
  'platform_super_admin',
  'platform_system_admin',
  'org_admin',
]);

export class IamAccountCliError extends Error {
  constructor(message, options = {}) {
    super(message);
    this.name = 'IamAccountCliError';
    this.code = options.code ?? 'IAM_ACCOUNT_CLI_ERROR';
    this.exitCode = options.exitCode ?? 1;
  }
}

function trim(value) {
  return String(value ?? '').trim();
}

function isOrgScopedRole(roleCode) {
  return trim(roleCode).startsWith(ORG_ROLE_PREFIX);
}

function dedupe(values) {
  const result = [];
  for (const value of values) {
    if (value && !result.includes(value)) result.push(value);
  }
  return result;
}

const VALUE_FLAGS = new Map([
  ['--profile', 'profile'],
  ['--environment', 'environment'],
  ['--database-name', 'databaseName'],
  ['--iam-base-url', 'iamBaseUrl'],
  ['--app-id', 'appId'],
  ['--tenant-id', 'tenantId'],
  ['--organization-id', 'organizationId'],
  ['--public-host', 'publicHost'],
  ['--oem', 'oem'],
  ['--oem-domain', 'oem'],
  ['--actor', 'actor'],
  ['--actor-password-stdin', 'actorPasswordStdin'],
  ['--user', 'user'],
  ['--username', 'user'],
  ['--name', 'displayName'],
  ['--display-name', 'displayName'],
  ['--email', 'email'],
  ['--account-type', 'accountType'],
  ['--account-types-overlay', 'accountTypesOverlay'],
  ['--password-stdin', 'passwordStdin'],
  ['--timeout-ms', 'timeoutMs'],
]);

const BOOLEAN_FLAGS = new Map([
  ['--skip-login-verification', 'skipLoginVerification'],
  ['--json', 'json'],
  ['--help', 'help'],
  ['-h', 'help'],
]);

function rejectSecretInArgv(token) {
  if (token === '--password-stdin' || token === '--actor-password-stdin') return;
  const flag = token.includes('=') ? token.slice(0, token.indexOf('=')) : token;
  if (/^--[a-z0-9-]*password[a-z0-9-]*$/u.test(flag)) {
    throw new IamAccountCliError(
      `Passwords must not be passed in argv (${flag}); use --password-stdin <protected-file> `
        + 'or --actor-password-stdin <protected-file> or the hidden interactive prompt.',
      { code: 'IAM_PASSWORD_IN_ARGV', exitCode: 2 },
    );
  }
  if (/^--(?:access-?|auth-?)?token(?:$|-)/u.test(flag)) {
    throw new IamAccountCliError(
      `Tokens must not be passed in argv (${flag}).`,
      { code: 'IAM_TOKEN_IN_ARGV', exitCode: 2 },
    );
  }
}

/**
 * Parse command-line arguments.
 * @param {string[]} argv
 */
export function parseCliArgs(argv) {
  const args = [...argv];
  const options = {
    command: '',
    roles: [],
    skipLoginVerification: false,
    json: false,
    help: false,
  };
  let index = 0;
  while (index < args.length) {
    const token = args[index];
    if (token === '--') {
      index += 1;
      continue;
    }
    rejectSecretInArgv(token);
    if (!token.startsWith('-')) {
      if (!options.command) {
        options.command = token;
        index += 1;
        continue;
      }
      throw new IamAccountCliError(
        `Unexpected positional argument "${token}".`,
        { code: 'IAM_ACCOUNT_ARGUMENT_INVALID', exitCode: 2 },
      );
    }
    const equalIndex = token.indexOf('=');
    const flag = equalIndex > 0 ? token.slice(0, equalIndex) : token;
    const inlineValue = equalIndex > 0 ? token.slice(equalIndex + 1) : undefined;
    if (BOOLEAN_FLAGS.has(flag)) {
      if (inlineValue !== undefined) {
        throw new IamAccountCliError(
          `Option ${flag} does not take a value.`,
          { code: 'IAM_ACCOUNT_ARGUMENT_INVALID', exitCode: 2 },
        );
      }
      options[BOOLEAN_FLAGS.get(flag)] = true;
      index += 1;
      continue;
    }
    if (VALUE_FLAGS.has(flag)) {
      const value = inlineValue !== undefined ? inlineValue : args[index + 1];
      if (value === undefined || (inlineValue === undefined && value.startsWith('--'))) {
        throw new IamAccountCliError(
          `Option ${flag} requires a value.`,
          { code: 'IAM_ACCOUNT_ARGUMENT_INVALID', exitCode: 2 },
        );
      }
      if (inlineValue === undefined) index += 1;
      const key = VALUE_FLAGS.get(flag);
      if (key === 'roles' || flag === '--role') {
        options.roles.push(...value.split(',').map(trim).filter(Boolean));
      } else {
        options[key] = trim(value);
      }
      index += 1;
      continue;
    }
    if (flag === '--role') {
      const value = inlineValue !== undefined ? inlineValue : args[index + 1];
      if (!value) {
        throw new IamAccountCliError('Option --role requires a role code.', {
          code: 'IAM_ACCOUNT_ARGUMENT_INVALID',
          exitCode: 2,
        });
      }
      if (inlineValue === undefined) index += 1;
      options.roles.push(...value.split(',').map(trim).filter(Boolean));
      index += 1;
      continue;
    }
    throw new IamAccountCliError(
      `Unsupported option: ${flag}`,
      { code: 'IAM_ACCOUNT_ARGUMENT_INVALID', exitCode: 2 },
    );
  }
  if (options.help && !options.command) options.command = 'help';
  return options;
}

function readJsonObject(filePath, label) {
  let text;
  try {
    text = readFileSync(filePath, 'utf8');
  } catch (error) {
    throw new IamAccountCliError(
      `Unable to read ${label} at ${filePath}: `
        + `${error instanceof Error ? error.message : String(error)}`,
      { code: 'IAM_ACCOUNT_PROFILE_UNREADABLE', exitCode: 2 },
    );
  }
  try {
    const parsed = JSON.parse(text);
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
      throw new Error('the document must be a JSON object');
    }
    return parsed;
  } catch (error) {
    throw new IamAccountCliError(
      `${label} at ${filePath} is not a valid JSON object: `
        + `${error instanceof Error ? error.message : String(error)}`,
      { code: 'IAM_ACCOUNT_PROFILE_INVALID', exitCode: 2 },
    );
  }
}

function normalizeOemDomain(profile) {
  if (typeof profile.oem === 'string') return trim(profile.oem);
  if (profile.oem && typeof profile.oem === 'object') {
    return trim(profile.oem.domain ?? profile.oem.key ?? '');
  }
  return '';
}

/**
 * Resolve the non-secret operation profile. Mutating commands require the
 * deployment environment and database name as evidence, plus the IAM endpoint.
 * @param {ReturnType<typeof parseCliArgs>} options
 * @param {NodeJS.ProcessEnv} env
 */
export function resolveOperationProfile(options, env = process.env) {
  const profilePath = trim(options.profile) || trim(env.SDKWORK_IAM_ACCOUNT_PROFILE);
  let fileProfile = {};
  if (profilePath) {
    fileProfile = readJsonObject(profilePath, 'IAM account operation profile');
    if (
      fileProfile.schemaVersion !== undefined
      && fileProfile.schemaVersion !== 1
    ) {
      throw new IamAccountCliError(
        'IAM account operation profile must declare schemaVersion: 1.',
        { code: 'IAM_ACCOUNT_PROFILE_INVALID', exitCode: 2 },
      );
    }
  }
  const pick = (key, fallback = '') => {
    if (options[key] !== undefined && trim(options[key]) !== '') return trim(options[key]);
    if (fileProfile[key] !== undefined && trim(fileProfile[key]) !== '') {
      return trim(fileProfile[key]);
    }
    return trim(fallback);
  };
  const environment = pick('environment', env.SDKWORK_IAM_ACCOUNT_ENVIRONMENT);
  if (options.environment && fileProfile.environment
    && trim(options.environment) !== trim(fileProfile.environment)) {
    throw new IamAccountCliError(
      `--environment ${options.environment} does not match the operation profile `
        + `environment ${fileProfile.environment}.`,
      { code: 'IAM_ACCOUNT_PROFILE_MISMATCH', exitCode: 2 },
    );
  }
  const iamBaseUrl = pick('iamBaseUrl');
  if (!iamBaseUrl) {
    throw new IamAccountCliError(
      'The IAM operation profile must name the IAM endpoint (iamBaseUrl or --iam-base-url).',
      { code: 'IAM_ACCOUNT_PROFILE_INCOMPLETE', exitCode: 2 },
    );
  }
  let origin;
  try {
    origin = resolveIamOrigin(iamBaseUrl);
  } catch (error) {
    throw new IamAccountCliError(
      error instanceof Error ? error.message : String(error),
      { code: 'IAM_ACCOUNT_PROFILE_INVALID', exitCode: 2 },
    );
  }
  const profile = {
    profilePath,
    environment,
    databaseName: pick('databaseName'),
    iamBaseUrl,
    origin,
    appId: pick('appId', DEFAULT_APP_ID),
    tenantId: pick('tenantId', DEFAULT_TENANT_ID),
    organizationId: pick('organizationId', DEFAULT_ORGANIZATION_ID),
    publicHost: pick('publicHost', fileProfile.publicHost ?? ''),
    oemDomain: trim(options.oem) || normalizeOemDomain(fileProfile),
    timeoutMs: Number(options.timeoutMs) > 0
      ? Number(options.timeoutMs)
      : Number(fileProfile.timeoutMs) > 0
        ? Number(fileProfile.timeoutMs)
        : DEFAULT_TIMEOUT_MS,
  };
  profile.evidence = {
    ...(profile.environment ? { environment: profile.environment } : {}),
    ...(profile.databaseName ? { databaseName: profile.databaseName } : {}),
    iamBaseUrl: profile.iamBaseUrl,
    ...(profile.publicHost ? { publicHost: profile.publicHost } : {}),
    ...(profile.oemDomain ? { oemDomain: profile.oemDomain } : {}),
  };
  return profile;
}

function requireMutationEvidence(profile, command) {
  if (!profile.environment) {
    throw new IamAccountCliError(
      `${command} requires the deployment environment in the operation profile or --environment.`,
      { code: 'IAM_ACCOUNT_EVIDENCE_REQUIRED', exitCode: 2 },
    );
  }
  if (!profile.databaseName) {
    throw new IamAccountCliError(
      `${command} requires the deployed database name in the operation profile or --database-name.`,
      { code: 'IAM_ACCOUNT_EVIDENCE_REQUIRED', exitCode: 2 },
    );
  }
  return profile.evidence;
}

function stripTrailingNewline(value) {
  return String(value).replace(/\r?\n$/u, '');
}

async function readAllStdin(stdin) {
  const chunks = [];
  for await (const chunk of stdin) chunks.push(Buffer.from(chunk));
  return Buffer.concat(chunks).toString('utf8');
}

function validateSecretLength(secret, label) {
  const length = [...secret].length;
  if (length < PASSWORD_MIN_LENGTH || length > PASSWORD_MAX_LENGTH) {
    throw new IamAccountCliError(
      `${label} must be ${PASSWORD_MIN_LENGTH}-${PASSWORD_MAX_LENGTH} characters long.`,
      { code: 'IAM_PASSWORD_INVALID', exitCode: 2 },
    );
  }
}

async function readSecretFromProtectedFile(filePath, label, stdin) {
  const source = trim(filePath);
  if (!source) {
    throw new IamAccountCliError(`${label} input path is required.`, {
      code: 'IAM_PASSWORD_INPUT_REQUIRED',
      exitCode: 2,
    });
  }
  if (source === '-') {
    const value = stripTrailingNewline(await readAllStdin(stdin));
    if (/[\r\n]/u.test(value)) {
      throw new IamAccountCliError(`${label} input must contain a single line.`, {
        code: 'IAM_PASSWORD_INPUT_INVALID',
        exitCode: 2,
      });
    }
    return value;
  }
  const absolute = path.resolve(source);
  let stat;
  try {
    stat = statSync(absolute);
  } catch (error) {
    throw new IamAccountCliError(
      `Unable to read ${label} file ${absolute}: `
        + `${error instanceof Error ? error.message : String(error)}`,
      { code: 'IAM_PASSWORD_INPUT_UNREADABLE', exitCode: 2 },
    );
  }
  if (!stat.isFile()) {
    throw new IamAccountCliError(`${label} input ${absolute} must be a regular file.`, {
      code: 'IAM_PASSWORD_INPUT_INVALID',
      exitCode: 2,
    });
  }
  if (process.platform !== 'win32' && (stat.mode & 0o077) !== 0) {
    throw new IamAccountCliError(
      `${label} file ${absolute} must not be accessible by group or others (chmod 0600).`,
      { code: 'IAM_PASSWORD_INPUT_PERMISSIONS', exitCode: 2 },
    );
  }
  const value = stripTrailingNewline(readFileSync(absolute, 'utf8'));
  if (/[\r\n]/u.test(value)) {
    throw new IamAccountCliError(`${label} file ${absolute} must contain a single line.`, {
      code: 'IAM_PASSWORD_INPUT_INVALID',
      exitCode: 2,
    });
  }
  return value;
}

function readHiddenSecret(promptText, stdin, stderr) {
  return new Promise((resolve, reject) => {
    if (!stdin.isTTY || typeof stdin.setRawMode !== 'function') {
      reject(new IamAccountCliError(
        'A password is required. Provide --password-stdin <protected-file> (or '
          + '--actor-password-stdin <protected-file>) in non-interactive runs.',
        { code: 'IAM_PASSWORD_INPUT_REQUIRED', exitCode: 2 },
      ));
      return;
    }
    stderr.write(promptText);
    stdin.setRawMode(true);
    stdin.resume();
    stdin.setEncoding('utf8');
    let value = '';
    const cleanup = () => {
      stdin.removeListener('data', onData);
      stdin.setRawMode(false);
      stdin.pause();
      stderr.write('\n');
    };
    const onData = (chunk) => {
      for (const char of chunk) {
        if (char === '\u0003') {
          cleanup();
          reject(new IamAccountCliError('Password entry cancelled.', {
            code: 'IAM_PASSWORD_INPUT_CANCELLED',
            exitCode: 130,
          }));
          return;
        }
        if (char === '\r' || char === '\n') {
          cleanup();
          resolve(value);
          return;
        }
        if (char === '\u007f' || char === '\b') {
          value = value.slice(0, -1);
          continue;
        }
        value += char;
      }
    };
    stdin.on('data', onData);
  });
}

async function resolvePassword({
  fileFlag,
  label,
  promptText,
  stdin,
  stderr,
  validate,
}) {
  let value;
  if (trim(fileFlag)) {
    value = await readSecretFromProtectedFile(fileFlag, label, stdin);
  } else {
    value = await readHiddenSecret(promptText, stdin, stderr);
  }
  if (validate) validateSecretLength(value, label);
  return value;
}

function permissionMatches(granted, required) {
  const left = trim(granted).toLowerCase();
  const right = trim(required).toLowerCase();
  if (!left || !right) return false;
  if (left === '*' || left === right) return true;
  if (left.endsWith('.*')) return right.startsWith(left.slice(0, -1));
  if (left.startsWith('*.')) return right.endsWith(left.slice(1));
  return false;
}

function assertAdministrativeSession(session, requiredPermissions) {
  const context = session?.context ?? {};
  const roleCodes = Array.isArray(context.standardRoleCodes)
    ? context.standardRoleCodes.map(trim).filter(Boolean)
    : [];
  const permissionScope = Array.isArray(context.permissionScope)
    ? context.permissionScope.map(trim).filter(Boolean)
    : [];
  if (!roleCodes.some((code) => ADMINISTRATIVE_ROLE_CODES.has(code))) {
    throw new IamAccountCliError(
      'The actor session is not an administrative IAM session '
        + `(standard roles: ${roleCodes.join(', ') || 'none'}).`,
      { code: 'IAM_ACCOUNT_ACTOR_NOT_ADMIN' },
    );
  }
  for (const permission of requiredPermissions) {
    if (!permissionScope.some((granted) => permissionMatches(granted, permission))) {
      throw new IamAccountCliError(
        `The actor session lacks required IAM permission ${permission}.`,
        { code: 'IAM_ACCOUNT_ACTOR_FORBIDDEN' },
      );
    }
  }
  return { roleCodes, permissionScope };
}

function requiredPermissionsFor({ register = false, resetPassword = false, assignRole = false, orgRoles = false }) {
  const required = new Set();
  if (register) {
    required.add('iam.users.read');
    required.add('iam.users.create');
    required.add('iam.roles.read');
    required.add('iam.role_bindings.create');
  }
  if (resetPassword) {
    required.add('iam.users.read');
    required.add('iam.users.update');
  }
  if (assignRole) {
    required.add('iam.users.read');
    required.add('iam.roles.read');
    required.add('iam.role_bindings.create');
  }
  if (orgRoles) {
    required.add('iam.memberships.read');
    required.add('iam.memberships.create');
  }
  if (register || assignRole) required.add('iam.role_bindings.read');
  return [...required];
}

function findExactUser(users, identifier) {
  const needle = trim(identifier).toLowerCase();
  if (!needle) return null;
  const matches = users.filter((user) => (
    trim(user?.username).toLowerCase() === needle
    || trim(user?.email).toLowerCase() === needle
  ));
  if (matches.length === 0) return null;
  const usernameMatch = matches.find((user) => trim(user?.username).toLowerCase() === needle);
  return usernameMatch ?? matches[0];
}

function roleRecordFrom(roles, roleCode) {
  const code = trim(roleCode);
  const exact = roles.filter((role) => trim(role?.code).toLowerCase() === code.toLowerCase());
  if (exact.length === 0) {
    throw new IamAccountCliError(
      `IAM role "${code}" was not found in the active catalog.`,
      { code: 'IAM_ACCOUNT_ROLE_NOT_FOUND' },
    );
  }
  const active = exact.find((role) => trim(role?.status).toLowerCase() === 'active');
  if (!active) {
    throw new IamAccountCliError(
      `IAM role "${code}" is not active.`,
      { code: 'IAM_ACCOUNT_ROLE_INACTIVE' },
    );
  }
  const roleId = trim(active.id ?? active.roleId);
  if (!roleId) {
    throw new IamAccountCliError(
      `IAM role "${code}" resolved without an id.`,
      { code: 'IAM_ACCOUNT_ROLE_INVALID' },
    );
  }
  return { roleCode: trim(active.code) || code, roleId, raw: active };
}

async function resolveActiveRoles(client, session, roleCodes) {
  const roles = await client.listRoles(session);
  return roleCodes.map((roleCode) => roleRecordFrom(roles, roleCode));
}

function findBinding(bindings, expected) {
  return bindings.find((binding) => (
    trim(binding?.status).toLowerCase() === 'active'
    && trim(binding?.effect ?? 'allow').toLowerCase() === 'allow'
    && trim(binding?.roleCode).toLowerCase() === expected.roleCode.toLowerCase()
    && trim(binding?.principalKind) === expected.principalKind
    && trim(binding?.principalId) === expected.principalId
    && trim(binding?.scopeKind) === expected.scopeKind
    // Bootstrap tenant bindings historically stored scopeId=tenant_id while the
    // roleBindings API stores the tenant sentinel '0'; both are the same
    // tenant scope, so idempotency must treat them as one binding.
    && (expected.scopeKind === 'tenant' || trim(binding?.scopeId) === expected.scopeId)
  )) ?? null;
}

async function ensureOrganizationMembership(client, session, organizationId, userId) {
  const orgId = trim(organizationId) || DEFAULT_ORGANIZATION_ID;
  const memberships = await client.listOrganizationMemberships(session, {
    organizationId: orgId,
    userId,
  });
  const active = memberships.find((membership) => (
    trim(membership?.userId) === userId
    && trim(membership?.organizationId) === orgId
    && (trim(membership?.status).toLowerCase() === 'active' || !membership?.status)
  ));
  if (active) {
    return trim(active.id ?? active.membershipId);
  }
  try {
    const created = await client.createOrganizationMembership(session, {
      organizationId: orgId,
      userId,
      membershipKind: 'member',
    });
    const membershipId = trim(created?.membershipId ?? created?.id);
    if (membershipId) return membershipId;
  } catch (error) {
    if (!(error instanceof IamApiError) || error.status !== 409) throw error;
  }
  const refreshed = await client.listOrganizationMemberships(session, {
    organizationId: orgId,
    userId,
  });
  const matched = refreshed.find((membership) => (
    trim(membership?.userId) === userId
    && trim(membership?.organizationId) === orgId
    && (trim(membership?.status).toLowerCase() === 'active' || !membership?.status)
  ));
  const membershipId = trim(matched?.id ?? matched?.membershipId);
  if (!membershipId) {
    throw new IamAccountCliError(
      `No active organization membership could be resolved for user ${userId} in organization ${orgId}.`,
      { code: 'IAM_ACCOUNT_MEMBERSHIP_REQUIRED' },
    );
  }
  return membershipId;
}

async function bindRolesForUser({
  client,
  session,
  profile,
  userId,
  resolvedRoles,
}) {
  const bindings = await client.listRoleBindings(session);
  const results = [];
  for (const role of resolvedRoles) {
    const orgScoped = isOrgScopedRole(role.roleCode);
    let expected;
    if (orgScoped) {
      const membershipId = await ensureOrganizationMembership(
        client,
        session,
        profile.organizationId,
        userId,
      );
      expected = {
        roleCode: role.roleCode,
        principalKind: 'organization_membership',
        principalId: membershipId,
        scopeKind: 'organization',
        scopeId: trim(profile.organizationId) || DEFAULT_ORGANIZATION_ID,
      };
    } else {
      expected = {
        roleCode: role.roleCode,
        principalKind: 'user',
        principalId: userId,
        scopeKind: 'tenant',
        scopeId: '0',
      };
    }
    const existing = findBinding(bindings, expected);
    if (existing) {
      results.push({
        ...expected,
        scopeId: trim(existing.scopeId) || expected.scopeId,
        roleId: role.roleId,
        bindingId: trim(existing.id ?? existing.bindingId) || null,
        outcome: 'existing',
      });
      continue;
    }
    let created = null;
    try {
      created = await client.createRoleBinding(session, {
        roleId: role.roleId,
        roleCode: role.roleCode,
        principalKind: expected.principalKind,
        principalId: expected.principalId,
        scopeKind: expected.scopeKind,
        scopeId: expected.scopeId,
        effect: 'allow',
        dataScopeKind: 'scope',
      });
    } catch (error) {
      if (!(error instanceof IamApiError) || error.status !== 409) throw error;
      const refreshed = await client.listRoleBindings(session);
      const concurrent = findBinding(refreshed, expected);
      if (!concurrent) throw error;
      results.push({
        ...expected,
        roleId: role.roleId,
        bindingId: trim(concurrent.id ?? concurrent.bindingId) || null,
        outcome: 'existing',
      });
      continue;
    }
    const createdBinding = {
      ...expected,
      roleCode: role.roleCode,
    };
    bindings.push(createdBinding);
    results.push({
      ...expected,
      roleId: role.roleId,
      bindingId: trim(created?.id ?? created?.bindingId) || null,
      outcome: 'created',
    });
  }
  return results;
}

async function authenticateActor({
  client,
  profile,
  actor,
  actorPassword,
  requiredPermissions,
}) {
  if (!trim(actor)) {
    throw new IamAccountCliError(
      'An actor account is required (--actor <admin>).',
      { code: 'IAM_ACCOUNT_ACTOR_REQUIRED', exitCode: 2 },
    );
  }
  const deploy = await client.mintDeployCredential({
    appId: profile.appId,
    tenantId: profile.tenantId,
    organizationId: profile.organizationId,
    username: actor,
    password: actorPassword,
  });
  const session = await client.login({
    accessToken: deploy.accessToken,
    username: actor,
    password: actorPassword,
    deviceId: ACTOR_DEVICE_ID,
  });
  const authority = assertAdministrativeSession(session, requiredPermissions);
  return { deploy, session, authority };
}

async function verifyTargetLogin({
  client,
  deployAccessToken,
  username,
  password,
}) {
  const verification = await client.login({
    accessToken: deployAccessToken,
    username,
    password,
    deviceId: `sdkwork-iam-account-verify-${username}`,
  });
  const context = verification.context ?? {};
  const sessionStandardRoleCodes = Array.isArray(context.standardRoleCodes)
    ? context.standardRoleCodes.map(trim).filter(Boolean)
    : [];
  return {
    verified: true,
    sessionStandardRoleCodes,
  };
}

function resolveRoleList(options, catalog) {
  const explicitRoles = dedupe(options.roles.map(trim).filter(Boolean));
  for (const role of explicitRoles) {
    if (!isValidRoleCode(role)) {
      throw new IamAccountCliError(
        `Role "${role}" is not a valid IAM role code.`,
        { code: 'IAM_ACCOUNT_ROLE_INVALID', exitCode: 2 },
      );
    }
  }
  let catalogRoles = [];
  if (options.accountType) {
    try {
      catalogRoles = resolveAccountTypeRoles(catalog, options.accountType);
    } catch (error) {
      if (error instanceof AccountTypeCatalogError) {
        throw new IamAccountCliError(error.message, {
          code: error.code,
          exitCode: error.code === 'IAM_ACCOUNT_TYPE_UNKNOWN' || error.code === 'IAM_ACCOUNT_TYPE_RETIRED' ? 1 : 2,
        });
      }
      throw error;
    }
  }
  const roles = dedupe([...catalogRoles, ...explicitRoles]);
  if (roles.length === 0) {
    throw new IamAccountCliError(
      'At least one --account-type or --role must be provided.',
      { code: 'IAM_ACCOUNT_ROLE_REQUIRED', exitCode: 2 },
    );
  }
  return roles;
}

function accountOutput(user) {
  return {
    username: trim(user?.username),
    userId: trim(user?.id ?? user?.userId),
  };
}

async function createClient(profile, io) {
  return createIamClient({
    iamBaseUrl: profile.origin,
    timeoutMs: profile.timeoutMs,
    fetchImpl: io.fetchImpl,
    sleep: io.sleep,
  });
}

async function runRegister(options, io) {
  const catalog = loadAccountTypeCatalog({
    overlayPath: options.accountTypesOverlay
      ?? io.env.SDKWORK_IAM_ACCOUNT_TYPES_OVERLAY
      ?? '',
  });
  if (!options.accountType) {
    throw new IamAccountCliError(
      'register requires --account-type <type> (see list-account-types).',
      { code: 'IAM_ACCOUNT_TYPE_REQUIRED', exitCode: 2 },
    );
  }
  const roleCodes = resolveRoleList(options, catalog);
  if (!trim(options.user)) {
    throw new IamAccountCliError('register requires --user <username>.', {
      code: 'IAM_ACCOUNT_USER_REQUIRED',
      exitCode: 2,
    });
  }
  const profile = resolveOperationProfile(options, io.env);
  const evidence = requireMutationEvidence(profile, 'register');
  const orgRoles = roleCodes.some(isOrgScopedRole);
  const requiredPermissions = requiredPermissionsFor({ register: true, orgRoles });
  const actorPassword = await resolvePassword({
    fileFlag: options.actorPasswordStdin,
    label: 'Actor password',
    promptText: `IAM actor password for ${options.actor}: `,
    stdin: io.stdin,
    stderr: io.stderr,
    validate: false,
  });
  const newPassword = await resolvePassword({
    fileFlag: options.passwordStdin,
    label: 'Account password',
    promptText: `New password for ${options.user}: `,
    stdin: io.stdin,
    stderr: io.stderr,
    validate: true,
  });

  const client = await createClient(profile, io);
  const { deploy, session } = await authenticateActor({
    client,
    profile,
    actor: options.actor,
    actorPassword,
    requiredPermissions,
  });

  const resolvedRoles = await resolveActiveRoles(client, session, roleCodes);
  const users = await client.listUsers(session, { query: options.user });
  let target = findExactUser(users, options.user);
  let created = false;
  if (!target && options.email) {
    const byEmail = await client.listUsers(session, { query: options.email });
    target = findExactUser(byEmail, options.email);
  }
  if (!target) {
    try {
      const body = {
        username: trim(options.user),
        displayName: trim(options.displayName) || trim(options.user),
        initialPassword: newPassword,
        ...(trim(options.email) ? { email: trim(options.email) } : {}),
      };
      target = await client.createUser(session, body);
      created = true;
    } catch (error) {
      if (!(error instanceof IamApiError) || error.status !== 409) throw error;
      const refreshed = await client.listUsers(session, { query: options.user });
      target = findExactUser(refreshed, options.user);
      if (!target) throw error;
    }
  }
  const userId = trim(target?.id ?? target?.userId);
  const username = trim(target?.username ?? options.user);
  if (!userId) {
    throw new IamAccountCliError(
      `The IAM user directory returned no identity for ${options.user}.`,
      { code: 'IAM_ACCOUNT_USER_INVALID' },
    );
  }
  if (!created && trim(target?.status).toLowerCase() === 'disabled') {
    throw new IamAccountCliError(
      `The existing account ${username} is not active.`,
      { code: 'IAM_ACCOUNT_USER_INACTIVE' },
    );
  }

  const bindings = await bindRolesForUser({
    client,
    session,
    profile,
    userId,
    resolvedRoles,
  });

  let loginVerification = {
    verified: false,
    skipped: true,
    sessionStandardRoleCodes: [],
  };
  if (!options.skipLoginVerification) {
    try {
      loginVerification = {
        skipped: false,
        ...(await verifyTargetLogin({
          client,
          deployAccessToken: deploy.accessToken,
          username,
          password: newPassword,
        })),
      };
    } catch (error) {
      const reason = error instanceof Error ? error.message : String(error);
      if (!created) {
        throw new IamAccountCliError(
          `Existing account ${username} was not modified and its password was not replaced; `
            + `login verification with the supplied password failed. Use reset-password to set `
            + `a replacement password. (${reason})`,
          { code: 'IAM_ACCOUNT_LOGIN_VERIFICATION_FAILED' },
        );
      }
      throw new IamAccountCliError(
        `Account ${username} was created and roles were bound, but login verification failed: ${reason}`,
        { code: 'IAM_ACCOUNT_LOGIN_VERIFICATION_FAILED' },
      );
    }
  }

  return {
    ok: true,
    command: 'register',
    target: evidence,
    account: {
      username,
      userId,
      created,
      passwordChanged: created,
      passwordPreserved: !created,
      roles: resolvedRoles.map((role) => role.roleCode),
    },
    bindings,
    loginVerification,
  };
}

async function runResetPassword(options, io) {
  if (!trim(options.user)) {
    throw new IamAccountCliError('reset-password requires --user <account-or-email>.', {
      code: 'IAM_ACCOUNT_USER_REQUIRED',
      exitCode: 2,
    });
  }
  const profile = resolveOperationProfile(options, io.env);
  const evidence = requireMutationEvidence(profile, 'reset-password');
  const actorPassword = await resolvePassword({
    fileFlag: options.actorPasswordStdin,
    label: 'Actor password',
    promptText: `IAM actor password for ${options.actor}: `,
    stdin: io.stdin,
    stderr: io.stderr,
    validate: false,
  });
  const newPassword = await resolvePassword({
    fileFlag: options.passwordStdin,
    label: 'Replacement password',
    promptText: `Replacement password for ${options.user}: `,
    stdin: io.stdin,
    stderr: io.stderr,
    validate: true,
  });

  const client = await createClient(profile, io);
  const { deploy, session } = await authenticateActor({
    client,
    profile,
    actor: options.actor,
    actorPassword,
    requiredPermissions: requiredPermissionsFor({ resetPassword: true }),
  });
  const users = await client.listUsers(session, { query: options.user });
  const target = findExactUser(users, options.user);
  if (!target) {
    throw new IamAccountCliError(
      `IAM account "${options.user}" was not found.`,
      { code: 'IAM_ACCOUNT_USER_NOT_FOUND' },
    );
  }
  const userId = trim(target.id ?? target.userId);
  const username = trim(target.username) || options.user;
  await client.updateUser(session, userId, { initialPassword: newPassword });
  const loginVerification = {
    skipped: false,
    ...(await verifyTargetLogin({
      client,
      deployAccessToken: deploy.accessToken,
      username,
      password: newPassword,
    })),
  };
  return {
    ok: true,
    command: 'reset-password',
    target: evidence,
    account: {
      username,
      userId,
    },
    passwordChanged: true,
    loginVerification,
  };
}

async function runAssignRole(options, io) {
  const catalog = loadAccountTypeCatalog({
    overlayPath: options.accountTypesOverlay
      ?? io.env.SDKWORK_IAM_ACCOUNT_TYPES_OVERLAY
      ?? '',
  });
  const roleCodes = resolveRoleList(options, catalog);
  if (!trim(options.user)) {
    throw new IamAccountCliError('assign-role requires --user <account-or-email>.', {
      code: 'IAM_ACCOUNT_USER_REQUIRED',
      exitCode: 2,
    });
  }
  const profile = resolveOperationProfile(options, io.env);
  const evidence = requireMutationEvidence(profile, 'assign-role');
  const orgRoles = roleCodes.some(isOrgScopedRole);
  const actorPassword = await resolvePassword({
    fileFlag: options.actorPasswordStdin,
    label: 'Actor password',
    promptText: `IAM actor password for ${options.actor}: `,
    stdin: io.stdin,
    stderr: io.stderr,
    validate: false,
  });
  const client = await createClient(profile, io);
  const { session } = await authenticateActor({
    client,
    profile,
    actor: options.actor,
    actorPassword,
    requiredPermissions: requiredPermissionsFor({ assignRole: true, orgRoles }),
  });
  const resolvedRoles = await resolveActiveRoles(client, session, roleCodes);
  const users = await client.listUsers(session, { query: options.user });
  const target = findExactUser(users, options.user);
  if (!target) {
    throw new IamAccountCliError(
      `IAM account "${options.user}" was not found.`,
      { code: 'IAM_ACCOUNT_USER_NOT_FOUND' },
    );
  }
  const userId = trim(target.id ?? target.userId);
  const username = trim(target.username) || options.user;
  const bindings = await bindRolesForUser({
    client,
    session,
    profile,
    userId,
    resolvedRoles,
  });
  return {
    ok: true,
    command: 'assign-role',
    target: evidence,
    account: {
      username,
      userId,
    },
    roles: resolvedRoles.map((role) => role.roleCode),
    bindings,
  };
}

function runListAccountTypes(options, io) {
  const catalog = loadAccountTypeCatalog({
    overlayPath: options.accountTypesOverlay
      ?? io.env.SDKWORK_IAM_ACCOUNT_TYPES_OVERLAY
      ?? '',
  });
  return {
    ok: true,
    command: 'list-account-types',
    ...catalog,
  };
}

const HELP_TEXT = `iam-account - server-only IAM account operations

Usage:
  iam-account register --profile <file> --actor <admin> --user <username>
      --account-type <type> [--role <code> ...] --password-stdin <protected-file>
      [--actor-password-stdin <protected-file>] [--display-name <name>]
      [--email <email>] [--skip-login-verification]
  iam-account reset-password --profile <file> --actor <admin>
      --user <account-or-email> --password-stdin <protected-file>
      [--actor-password-stdin <protected-file>]
  iam-account assign-role --profile <file> --actor <admin>
      --user <account-or-email> --role <code> [--role <code> ...]
      [--actor-password-stdin <protected-file>]
  iam-account list-account-types [--account-types-overlay <file>]

Options:
  --profile <file>                Non-secret deployment operation profile
  --account-types-overlay <file>  Merge an external account-type catalog
  --environment <name>            Must match the profile when both are given
  --database-name <name>          Override profile database evidence
  --iam-base-url <url>            Override profile IAM endpoint
  --actor <admin>                 Administrative IAM actor account
  --actor-password-stdin <file>   Actor password file, or - for stdin
  --password-stdin <file>         Account password file, or - for stdin
  --skip-login-verification       Constrained register escape hatch
  --help                          Show this help

Passwords are never accepted in argv. Non-interactive runs read protected
files or stdin; interactive runs use a hidden prompt without echo.
`;

/**
 * Run the CLI.
 * @param {string[]} argv
 * @param {object} [io] - test seams: env, stdin, stdout, stderr, fetchImpl, sleep
 * @returns {Promise<number>} exit code
 */
export async function main(argv, io = {}) {
  const streams = {
    env: io.env ?? process.env,
    stdin: io.stdin ?? process.stdin,
    stdout: io.stdout ?? process.stdout,
    stderr: io.stderr ?? process.stderr,
    fetchImpl: io.fetchImpl,
    sleep: io.sleep,
  };
  try {
    const options = parseCliArgs(argv);
    if (options.help || options.command === 'help' || !options.command) {
      streams.stdout.write(HELP_TEXT);
      return options.command === 'help' || options.help ? 0 : 2;
    }
    let result;
    if (options.command === 'list-account-types') {
      result = runListAccountTypes(options, streams);
    } else if (options.command === 'register') {
      result = await runRegister(options, streams);
    } else if (options.command === 'reset-password') {
      result = await runResetPassword(options, streams);
    } else if (options.command === 'assign-role') {
      result = await runAssignRole(options, streams);
    } else {
      throw new IamAccountCliError(
        `Unknown command "${options.command}". Expected register, reset-password, `
          + 'assign-role, or list-account-types.',
        { code: 'IAM_ACCOUNT_COMMAND_UNKNOWN', exitCode: 2 },
      );
    }
    streams.stdout.write(`${JSON.stringify(result, null, 2)}\n`);
    return 0;
  } catch (error) {
    if (error instanceof AccountTypeCatalogError || error instanceof IamApiError
      || error instanceof IamAccountCliError) {
      streams.stderr.write(`iam-account: ${error.message}\n`);
      return error.exitCode ?? 1;
    }
    streams.stderr.write(
      `iam-account: ${error instanceof Error ? error.message : String(error)}\n`,
    );
    return 1;
  }
}

function isMainModule() {
  const entry = process.argv[1];
  if (!entry) return false;
  try {
    return path.resolve(entry) === path.resolve(fileURLToPath(import.meta.url));
  } catch {
    return false;
  }
}

if (isMainModule()) {
  process.exitCode = await main(process.argv.slice(2));
}
