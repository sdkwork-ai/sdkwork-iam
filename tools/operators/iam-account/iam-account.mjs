#!/usr/bin/env node

/**
 * Server-side IAM account operations.
 *
 * This tool deliberately uses the IAM HTTP authorities through a local or
 * private control-plane endpoint. It never opens a listener and never writes
 * IAM tables directly, so the same implementation works for standalone and
 * cloud deployments regardless of where PostgreSQL is hosted.
 */

import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

export class IamAccountError extends Error {
  constructor(message, { exitCode = 1, status = 0, code = 0 } = {}) {
    super(message);
    this.name = 'IamAccountError';
    this.exitCode = exitCode;
    this.status = status;
    this.code = code;
  }
}

export function parseArguments(argv) {
  const [command, ...tokens] = argv;
  const options = {
    command,
    roles: [],
    accountTypes: [],
    passwordStdin: false,
    insecureHttp: false,
    skipLoginVerification: false,
  };
  if (command === '--help' || command === '-h') {
    options.help = true;
    return options;
  }
  const valueFlags = new Map([
    ['--profile', 'profile'],
    ['--api-base-url', 'apiBaseUrl'],
    ['--console-url', 'consoleUrl'],
    ['--bootstrap-token-file', 'bootstrapTokenFile'],
    ['--host', 'host'],
    ['--origin', 'origin'],
    ['--actor', 'actor'],
    ['--actor-password-file', 'actorPasswordFile'],
    ['--actor-login-scope', 'actorLoginScope'],
    ['--login-scope', 'loginScope'],
    ['--account-types-file', 'accountTypesFile'],
    ['--timeout-ms', 'timeoutMs'],
    ['--deployment-environment', 'deploymentEnvironment'],
    ['--database-name', 'databaseName'],
    ['--username', 'username'],
    ['--display-name', 'displayName'],
    ['--email', 'email'],
    ['--phone', 'phone'],
    ['--user', 'user'],
  ]);

  for (let index = 0; index < tokens.length; index += 1) {
    const token = tokens[index];
    if (token === '--help' || token === '-h') {
      options.help = true;
      continue;
    }
    if (token === '--role') {
      const value = tokens[index + 1];
      if (!value || value.startsWith('--')) {
        throw new IamAccountError('--role requires a role code', { exitCode: 2 });
      }
      options.roles.push(value);
      index += 1;
      continue;
    }
    if (token.startsWith('--role=')) {
      const value = token.slice('--role='.length);
      if (!value) {
        throw new IamAccountError('--role requires a role code', { exitCode: 2 });
      }
      options.roles.push(value);
      continue;
    }
    if (token === '--account-type') {
      const value = tokens[index + 1];
      if (!value || value.startsWith('--')) {
        throw new IamAccountError('--account-type requires a declared type', { exitCode: 2 });
      }
      options.accountTypes.push(value);
      index += 1;
      continue;
    }
    if (token.startsWith('--account-type=')) {
      const value = token.slice('--account-type='.length);
      if (!value) {
        throw new IamAccountError('--account-type requires a declared type', { exitCode: 2 });
      }
      options.accountTypes.push(value);
      continue;
    }
    if (token === '--password-stdin') {
      options.passwordStdin = true;
      continue;
    }
    if (token === '--allow-insecure-http') {
      options.insecureHttp = true;
      continue;
    }
    if (token === '--skip-login-verification') {
      options.skipLoginVerification = true;
      continue;
    }
    const [flag, inlineValue] = token.includes('=')
      ? [token.slice(0, token.indexOf('=')), token.slice(token.indexOf('=') + 1)]
      : [token, undefined];
    const key = valueFlags.get(flag);
    if (!key) {
      throw new IamAccountError(`unknown option: ${token}`, { exitCode: 2 });
    }
    const value = inlineValue ?? tokens[index + 1];
    if (value === undefined || (inlineValue === undefined && value.startsWith('--'))) {
      throw new IamAccountError(`${flag} requires a value`, { exitCode: 2 });
    }
    options[key] = value;
    if (inlineValue === undefined) index += 1;
  }
  return options;
}

export function loadProfile(filePath) {
  let parsed;
  try {
    parsed = JSON.parse(fs.readFileSync(filePath, 'utf8'));
  } catch (error) {
    throw new IamAccountError(`could not read profile ${filePath}: ${error.message}`, { exitCode: 2 });
  }
  if (parsed?.schemaVersion !== 1) {
    throw new IamAccountError('IAM account profile must use schemaVersion 1', { exitCode: 2 });
  }
  return parsed;
}

export function applyProfile(options) {
  if (!options.profile) return options;
  const profile = loadProfile(options.profile);
  const mappings = {
    apiBaseUrl: 'apiBaseUrl',
    consoleUrl: 'consoleUrl',
    host: 'host',
    origin: 'origin',
    actor: 'actor',
    deploymentEnvironment: 'deploymentEnvironment',
    databaseName: 'databaseName',
    accountTypesFile: 'accountTypesFile',
    timeoutMs: 'timeoutMs',
  };
  const merged = { ...options };
  for (const [optionKey, profileKey] of Object.entries(mappings)) {
    if (merged[optionKey] === undefined && profile[profileKey] !== undefined) {
      merged[optionKey] = profile[profileKey];
    }
  }
  return merged;
}

function validateAccountTypeCatalog(value, source) {
  if (value?.schemaVersion !== 1 || !value.accountTypes || typeof value.accountTypes !== 'object') {
    throw new IamAccountError(`${source} must use account-type catalog schemaVersion 1`, { exitCode: 2 });
  }
  const normalized = {};
  for (const [name, declaration] of Object.entries(value.accountTypes)) {
    if (!/^[a-z][a-z0-9_-]{1,63}$/u.test(name)) {
      throw new IamAccountError(`${source} has an invalid account type: ${name}`, { exitCode: 2 });
    }
    const roles = declaration?.roles;
    if (
      !Array.isArray(roles)
      || roles.length === 0
      || roles.some((role) => typeof role !== 'string' || !role.trim())
    ) {
      throw new IamAccountError(`${source} account type ${name} must declare one or more roles`, { exitCode: 2 });
    }
    normalized[name] = {
      displayName: String(declaration.displayName ?? name),
      description: String(declaration.description ?? ''),
      ...(declaration.organizationId
        ? { organizationId: String(declaration.organizationId).trim() }
        : {}),
      ...(declaration.membershipKind
        ? { membershipKind: String(declaration.membershipKind).trim() }
        : {}),
      roles: Array.from(new Set(roles.map((role) => role.trim()))),
    };
    if (
      normalized[name].organizationId
      && (!/^\d+$/u.test(normalized[name].organizationId)
        || !/^[a-z][a-z0-9_]{1,31}$/u.test(normalized[name].membershipKind ?? ''))
    ) {
      throw new IamAccountError(
        `${source} account type ${name} organizationId requires a valid membershipKind`,
        { exitCode: 2 },
      );
    }
  }
  return { schemaVersion: 1, accountTypes: normalized };
}

export function loadAccountTypeCatalog(overlayPath) {
  const builtIn = validateAccountTypeCatalog(
    JSON.parse(fs.readFileSync(new URL('./account-types.json', import.meta.url), 'utf8')),
    'built-in account-type catalog',
  );
  if (!overlayPath) return builtIn;
  const overlay = validateAccountTypeCatalog(
    JSON.parse(fs.readFileSync(overlayPath, 'utf8')),
    `account-type overlay ${overlayPath}`,
  );
  return {
    schemaVersion: 1,
    accountTypes: { ...builtIn.accountTypes, ...overlay.accountTypes },
  };
}

export function resolveAccountRoles(catalog, accountTypes, explicitRoles) {
  const roles = [...explicitRoles];
  for (const name of Array.from(new Set(accountTypes))) {
    const declaration = catalog.accountTypes[name];
    if (!declaration) {
      throw new IamAccountError(
        `unknown account type ${name}; available types: ${Object.keys(catalog.accountTypes).join(', ')}`,
        { exitCode: 2 },
      );
    }
    roles.push(...declaration.roles);
  }
  return Array.from(new Set(roles));
}

export function resolveAccountMemberships(catalog, accountTypes) {
  return Array.from(new Set(accountTypes)).flatMap((name) => {
    const declaration = catalog.accountTypes[name];
    if (!declaration?.organizationId) return [];
    return [{
      organizationId: declaration.organizationId,
      membershipKind: declaration.membershipKind,
      accountType: name,
    }];
  });
}

function normalizedHost(value) {
  return String(value).replace(/^\[|\]$/g, '').toLowerCase();
}

function isLoopbackHost(hostname) {
  const host = normalizedHost(hostname);
  return host === 'localhost' || host === '::1' || /^127(?:\.\d{1,3}){3}$/u.test(host);
}

export function assertSafeHttpEndpoint(rawUrl, label, allowInsecureHttp = false) {
  let url;
  try {
    url = new URL(rawUrl);
  } catch {
    throw new IamAccountError(`${label} must be an absolute URL`, { exitCode: 2 });
  }
  if (url.username || url.password) {
    throw new IamAccountError(`${label} must not embed credentials`, { exitCode: 2 });
  }
  if (url.protocol === 'https:') return url;
  if (url.protocol === 'http:' && (isLoopbackHost(url.hostname) || allowInsecureHttp)) return url;
  throw new IamAccountError(
    `${label} must use HTTPS; plain HTTP is limited to loopback or explicit --allow-insecure-http`,
    { exitCode: 2 },
  );
}

function stripLineEnding(value) {
  return String(value).replace(/\r?\n$/u, '');
}

export function readSecretFile(filePath, label) {
  let stat;
  try {
    stat = fs.statSync(filePath);
  } catch (error) {
    throw new IamAccountError(`could not stat ${label}: ${error.message}`, { exitCode: 2 });
  }
  if (!filePath.startsWith('/dev/fd/') && (stat.mode & 0o077) !== 0) {
    throw new IamAccountError(`${label} must not be readable by group or other users`, { exitCode: 2 });
  }
  try {
    return stripLineEnding(fs.readFileSync(filePath, 'utf8'));
  } catch (error) {
    throw new IamAccountError(`could not read ${label}: ${error.message}`, { exitCode: 2 });
  }
}

function readStdinLine() {
  return stripLineEnding(fs.readFileSync(0, 'utf8').split(/\r?\n/u, 1)[0] ?? '');
}

async function promptHidden(label) {
  if (!process.stdin.isTTY) {
    throw new IamAccountError(`${label} requires a terminal or a protected password source`, { exitCode: 2 });
  }
  process.stdout.write(label);
  process.stdin.setRawMode(true);
  process.stdin.resume();
  process.stdin.setEncoding('utf8');
  return new Promise((resolve, reject) => {
    let value = '';
    const cleanup = () => {
      process.stdin.removeListener('data', onData);
      process.stdin.setRawMode(false);
      process.stdin.pause();
      process.stdout.write('\n');
    };
    const onData = (chunk) => {
      for (const character of chunk) {
        if (character === '\u0003') {
          cleanup();
          reject(new IamAccountError('aborted', { exitCode: 130 }));
          return;
        }
        if (character === '\r' || character === '\n') {
          cleanup();
          resolve(value);
          return;
        }
        if (character === '\u007f' || character === '\b') {
          value = Array.from(value).slice(0, -1).join('');
          continue;
        }
        value += character;
      }
    };
    process.stdin.on('data', onData);
  });
}

function validatePassword(password, label) {
  const length = Array.from(password).length;
  if (length < 8 || length > 64) {
    throw new IamAccountError(`${label} must contain 8-64 characters`, { exitCode: 2 });
  }
}

async function readActorPassword(options) {
  if (options.actorPasswordFile) {
    return readSecretFile(options.actorPasswordFile, 'actor password file');
  }
  return promptHidden(`IAM actor password for ${options.actor}: `);
}

async function readTargetPassword(options) {
  const password = options.passwordStdin
    ? readStdinLine()
    : await promptHidden('New account password: ');
  validatePassword(password, 'account password');
  if (!options.passwordStdin) {
    const confirmation = await promptHidden('Confirm account password: ');
    if (password !== confirmation) {
      throw new IamAccountError('account password confirmation does not match', { exitCode: 2 });
    }
  }
  return password;
}

function responseMessage(payload, fallback) {
  if (payload && typeof payload === 'object') {
    const detail = payload.detail ?? payload.message ?? payload.title;
    if (typeof detail === 'string' && detail.trim()) return detail.trim();
  }
  return fallback;
}

export class ApiError extends IamAccountError {
  constructor(message, status, payload = {}) {
    super(message, { status, code: Number(payload.code ?? 0) });
    this.name = 'ApiError';
    this.payload = payload;
  }
}

async function fetchJson({
  fetchImpl = globalThis.fetch,
  url,
  method = 'GET',
  headers = {},
  body,
  timeoutMs = 15000,
}) {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), timeoutMs);
  let response;
  try {
    response = await fetchImpl(url, {
      method,
      headers: {
        Accept: 'application/json',
        ...(body === undefined ? {} : { 'Content-Type': 'application/json' }),
        ...headers,
      },
      ...(body === undefined ? {} : { body: JSON.stringify(body) }),
      signal: controller.signal,
    });
  } catch (error) {
    const suffix = error?.name === 'AbortError' ? ` after ${timeoutMs}ms` : '';
    throw new IamAccountError(`request failed${suffix}: ${url}`, { exitCode: 1 });
  } finally {
    clearTimeout(timer);
  }
  const text = await response.text();
  let payload = {};
  if (text.trim()) {
    try {
      payload = JSON.parse(text);
    } catch {
      throw new ApiError(`non-JSON response from ${method} ${url}`, response.status, {});
    }
  }
  if (!response.ok) {
    throw new ApiError(
      responseMessage(payload, `HTTP ${response.status} from ${method} ${url}`),
      response.status,
      payload,
    );
  }
  if (payload && typeof payload === 'object' && payload.code !== undefined && Number(payload.code) !== 0) {
    throw new ApiError(responseMessage(payload, `IAM API returned code ${payload.code}`), response.status, payload);
  }
  return payload;
}

export async function acquireBootstrapToken({
  consoleUrl,
  bootstrapTokenFile,
  fetchImpl = globalThis.fetch,
  timeoutMs = 15000,
  allowInsecureHttp = false,
}) {
  if (bootstrapTokenFile) {
    return readSecretFile(bootstrapTokenFile, 'bootstrap token file').trim();
  }
  if (!consoleUrl) {
    throw new IamAccountError('--console-url or --bootstrap-token-file is required', { exitCode: 2 });
  }
  const consoleRoot = assertSafeHttpEndpoint(consoleUrl, 'console URL', allowInsecureHttp).origin;
  const htmlResponse = await fetchImpl(consoleRoot, { signal: AbortSignal.timeout(timeoutMs) });
  if (!htmlResponse.ok) {
    throw new IamAccountError(`could not load console bootstrap document (HTTP ${htmlResponse.status})`);
  }
  const html = await htmlResponse.text();
  const assetPath = html.match(/src=["'](\/credential-entry-bootstrap-[a-f0-9]+\.js)["']/u)?.[1];
  if (!assetPath) {
    throw new IamAccountError('console did not publish a credential-entry bootstrap asset');
  }
  const assetUrl = new URL(assetPath, consoleRoot).href;
  const assetResponse = await fetchImpl(assetUrl, { signal: AbortSignal.timeout(timeoutMs) });
  if (!assetResponse.ok) {
    throw new IamAccountError(`could not load bootstrap asset (HTTP ${assetResponse.status})`);
  }
  const script = await assetResponse.text();
  const token = script.match(
    /globalThis\.__SDKWORK_CREDENTIAL_ENTRY_BOOTSTRAP_ACCESS_TOKEN__\s*=\s*"([^"]+)"/u,
  )?.[1];
  if (!token) {
    throw new IamAccountError('bootstrap asset did not contain an access token');
  }
  return token;
}

export class IamAccountClient {
  constructor({
    apiBaseUrl,
    host,
    origin,
    bootstrapToken,
    timeoutMs = 15000,
    fetchImpl = globalThis.fetch,
  }) {
    this.apiBaseUrl = apiBaseUrl.replace(/\/+$/u, '');
    this.host = host || new URL(apiBaseUrl).host;
    this.origin = origin || '';
    this.bootstrapToken = bootstrapToken;
    this.timeoutMs = timeoutMs;
    this.fetchImpl = fetchImpl;
    this.session = null;
  }

  cloneWithoutSession() {
    return new IamAccountClient({
      apiBaseUrl: this.apiBaseUrl,
      host: this.host,
      origin: this.origin,
      bootstrapToken: this.bootstrapToken,
      timeoutMs: this.timeoutMs,
      fetchImpl: this.fetchImpl,
    });
  }

  async request(pathname, { method = 'GET', body, mode = 'bootstrap' } = {}) {
    const headers = { Host: this.host };
    if (this.origin) headers.Origin = this.origin;
    if (mode === 'session') {
      if (!this.session?.accessToken || !this.session?.authToken) {
        throw new IamAccountError('no authenticated IAM session is available');
      }
      headers['Access-Token'] = this.session.accessToken;
      headers.Authorization = `Bearer ${this.session.authToken}`;
    } else {
      headers['Access-Token'] = this.bootstrapToken;
    }
    return fetchJson({
      fetchImpl: this.fetchImpl,
      url: `${this.apiBaseUrl}${pathname}`,
      method,
      headers,
      body,
      timeoutMs: this.timeoutMs,
    });
  }

  async login(username, password, loginScope) {
    const body = { username, password };
    if (loginScope) body.loginScope = loginScope;
    const payload = await this.request('/app/v3/api/auth/sessions', {
      method: 'POST',
      body,
      mode: 'bootstrap',
    });
    const session = payload?.data;
    if (!session?.accessToken || !session?.authToken) {
      throw new IamAccountError('IAM login did not return a complete dual-token session');
    }
    this.session = session;
    return session;
  }

  async currentSession() {
    return this.request('/app/v3/api/auth/sessions/current', { mode: 'session' });
  }

  async listUsers(query) {
    const search = new URLSearchParams({ page_size: '200', q: query });
    return this.request(`/backend/v3/api/iam/users?${search}`, { mode: 'session' });
  }

  async findUser(identifier) {
    const payload = await this.listUsers(identifier);
    const wanted = identifier.toLowerCase();
    return (payload?.data?.items ?? []).find((item) =>
      String(item.username ?? '').toLowerCase() === wanted
      || String(item.email ?? '').toLowerCase() === wanted);
  }

  async createUser(fields) {
    return this.request('/backend/v3/api/iam/users', {
      method: 'POST',
      body: fields,
      mode: 'session',
    });
  }

  async updateUserPassword(userId, password) {
    return this.request(`/backend/v3/api/iam/users/${encodeURIComponent(userId)}`, {
      method: 'PATCH',
      body: { initialPassword: password },
      mode: 'session',
    });
  }

  async listRoles(query) {
    const search = new URLSearchParams({ page_size: '200', q: query });
    return this.request(`/backend/v3/api/iam/roles?${search}`, { mode: 'session' });
  }

  async findRole(code, preferredOrganizationId = '0') {
    const payload = await this.listRoles(code);
    const matches = (payload?.data?.items ?? []).filter((item) =>
      String(item.code ?? item.roleCode ?? '') === code
      && String(item.status ?? 'active') === 'active');
    const natural = matches.find((item) =>
      String(item.organizationId ?? item.organization_id ?? '0') === preferredOrganizationId);
    if (natural) return natural;
    if (matches.length === 1) return matches[0];
    if (matches.length === 0) {
      throw new IamAccountError(`active IAM role was not found: ${code}`);
    }
    throw new IamAccountError(`role code ${code} is ambiguous across organizations; use an organization-scoped role`);
  }

  async ensureOrganizationMembership(organizationId, userId, membershipKind = 'employee') {
    try {
      const payload = await this.request('/backend/v3/api/iam/organization_memberships', {
        method: 'POST',
        body: { organizationId, userId, membershipKind },
        mode: 'session',
      });
      const membership = payload?.data?.item ?? payload?.data;
      if (membership?.id) return membership;
      throw new IamAccountError('organization membership creation returned no membership id');
    } catch (error) {
      if (!(error instanceof ApiError) || error.status !== 409) throw error;
    }
    const search = new URLSearchParams({
      organization_id: organizationId,
      page_size: '200',
      q: userId,
    });
    const payload = await this.request(`/backend/v3/api/iam/organization_memberships?${search}`, {
      mode: 'session',
    });
    const membership = (payload?.data?.items ?? []).find((item) =>
      String(item.userId ?? item.user_id ?? '') === userId);
    if (!membership?.id) {
      throw new IamAccountError(`could not resolve organization membership for user ${userId}`);
    }
    return membership;
  }

  async assignRole({ user, role, tenantId }) {
    const organizationId = String(role.organizationId ?? role.organization_id ?? '0');
    const roleId = String(role.id ?? role.roleId ?? '');
    if (!roleId) throw new IamAccountError('resolved IAM role has no id');
    let principalKind = 'user';
    let principalId = String(user.id);
    let scopeKind = 'tenant';
    // Backend role-binding resources use the tenant sentinel: the tenant ID
    // remains the authorization boundary, while scope_id = "0" identifies that
    // tenant-level scope on the wire.
    let scopeId = '0';
    if (organizationId !== '0') {
      const membership = await this.ensureOrganizationMembership(organizationId, String(user.id));
      principalKind = 'organization_membership';
      principalId = String(membership.id);
      scopeKind = 'organization';
      scopeId = organizationId;
    }
    try {
      const payload = await this.request('/backend/v3/api/iam/role_bindings', {
        method: 'POST',
        body: {
          roleId,
          principalKind,
          principalId,
          scopeKind,
          scopeId,
          effect: 'allow',
        },
        mode: 'session',
      });
      return {
        code: String(role.code ?? role.roleCode),
        bindingId: String(payload?.data?.item?.id ?? payload?.data?.id ?? ''),
        alreadyAssigned: false,
        scopeKind,
        scopeId,
      };
    } catch (error) {
      const reason = String(error?.payload?.reason ?? '');
      const detail = String(error?.payload?.detail ?? '');
      if (
        error instanceof ApiError
        && error.status === 409
        && (
          reason === 'iam_role_binding_conflict'
          || detail.toLowerCase().includes('existing binding')
        )
      ) {
        return {
          code: String(role.code ?? role.roleCode),
          bindingId: '',
          alreadyAssigned: true,
          scopeKind,
          scopeId,
        };
      }
      throw error;
    }
  }
}

function resourceItem(payload) {
  return payload?.data?.item ?? payload?.data ?? null;
}

async function verifyTargetLogin(client, username, password, loginScope) {
  const verifier = client.cloneWithoutSession();
  const session = await verifier.login(username, password, loginScope);
  const current = await verifier.currentSession();
  const context = current?.data?.context ?? session.context ?? {};
  return {
    verified: true,
    roleCodes: Array.from(new Set(context.standardRoleCodes ?? context.roleCodes ?? [])),
    permissionCount: Array.isArray(context.permissionScope) ? context.permissionScope.length : 0,
  };
}

function roleIdentifier(role) {
  return String(role.code ?? role.roleCode ?? '');
}

export async function provisionAccount(client, {
  username,
  displayName,
  email,
  phone,
  password,
  roles = [],
  memberships = [],
  tenantId,
  loginScope,
  skipLoginVerification = false,
}) {
  if (!username || !displayName) {
    throw new IamAccountError('--username and --display-name are required', { exitCode: 2 });
  }
  validatePassword(password, 'account password');
  const fields = {
    username,
    displayName,
    ...(email ? { email } : {}),
    ...(phone ? { phone } : {}),
    initialPassword: password,
  };
  let created = false;
  let user;
  try {
    user = resourceItem(await client.createUser(fields));
    created = true;
  } catch (error) {
    if (!(error instanceof ApiError) || error.status !== 409) throw error;
    user = await client.findUser(email || username);
    if (!user) {
      user = await client.findUser(username);
    }
    if (!user) {
      throw new IamAccountError(`account already exists but could not be resolved: ${email || username}`);
    }
  }
  if (!user?.id) throw new IamAccountError('IAM user response did not contain an id');

  const membershipResults = [];
  for (const membershipSpec of memberships) {
    const membership = await client.ensureOrganizationMembership(
      membershipSpec.organizationId,
      String(user.id),
      membershipSpec.membershipKind,
    );
    membershipResults.push({
      accountType: membershipSpec.accountType,
      organizationId: membershipSpec.organizationId,
      membershipId: String(membership.id),
    });
  }

  const roleBindings = [];
  for (const code of roles) {
    const role = await client.findRole(code);
    roleBindings.push(await client.assignRole({ user, role, tenantId }));
  }

  const summary = {
    created,
    passwordChanged: created,
    userId: String(user.id),
    username: String(user.username ?? username),
    email: user.email ?? email ?? null,
    tenantId: String(tenantId),
    memberships: membershipResults,
    roles: roleBindings,
  };
  if (!skipLoginVerification) {
    summary.login = await verifyTargetLogin(client, summary.username, password, loginScope);
  }
  return summary;
}

export async function resetAccountPassword(client, { identifier, password }) {
  if (!identifier) throw new IamAccountError('--user is required', { exitCode: 2 });
  validatePassword(password, 'account password');
  const user = await client.findUser(identifier);
  if (!user?.id) throw new IamAccountError(`IAM user was not found: ${identifier}`);
  await client.updateUserPassword(String(user.id), password);
  return {
    passwordChanged: true,
    userId: String(user.id),
    username: String(user.username),
    email: user.email ?? null,
    login: await verifyTargetLogin(client, String(user.username ?? identifier), password),
  };
}

export async function assignExistingRole(client, { identifier, roles, tenantId }) {
  if (!identifier) throw new IamAccountError('--user is required', { exitCode: 2 });
  if (roles.length === 0) throw new IamAccountError('at least one --role is required', { exitCode: 2 });
  const user = await client.findUser(identifier);
  if (!user?.id) throw new IamAccountError(`IAM user was not found: ${identifier}`);
  const bindings = [];
  for (const code of roles) {
    const role = await client.findRole(code);
    bindings.push(await client.assignRole({ user, role, tenantId }));
  }
  return { userId: String(user.id), username: String(user.username), tenantId: String(tenantId), roles: bindings };
}

const USAGE = `Usage:
  iam-account register --actor <admin> --username <user> --display-name <name>
      [--email <email>] [--phone <phone>] [--account-type <type>]... [--role <role-code>]...
      (--password-stdin | interactive password prompt)
  iam-account reset-password --actor <admin> --user <username-or-email>
      (--password-stdin | interactive password prompt)
  iam-account assign-role --actor <admin> --user <username-or-email> --role <role-code>...
  iam-account list-account-types [--account-types-file <json>]

Connection flags:
  --profile <json>              Generic deployment profile, schemaVersion 1
  --api-base-url <url>          IAM/gateway API, normally localhost or private HTTPS
  --console-url <url>           Console issuing the bootstrap Access-Token
  --bootstrap-token-file <path> Pre-issued bootstrap token (0600)
  --host <host>                 Virtual Host header
  --origin <url>                Browser Origin used by the IAM authority
  --database-name <name>        Informational deployment target (never used for SQL)
  --account-types-file <path>   Extend or override account types without code changes
  --actor-password-file <path>  Protected actor password file (0600)
  --actor-login-scope <scope>   personal | enterprise (otherwise deployment policy)
  --login-scope <scope>         Scope used to verify the target account
  --allow-insecure-http         Explicitly allow non-loopback plain HTTP
  --skip-login-verification     Create/reset without the final target login proof
`;

function requiredConnectionOptions(options) {
  const merged = applyProfile(options);
  if (!merged.apiBaseUrl) throw new IamAccountError('--api-base-url or profile.apiBaseUrl is required', { exitCode: 2 });
  if (!merged.actor) throw new IamAccountError('--actor or profile.actor is required', { exitCode: 2 });
  const api = assertSafeHttpEndpoint(merged.apiBaseUrl, 'API base URL', merged.insecureHttp);
  if (merged.consoleUrl) {
    assertSafeHttpEndpoint(merged.consoleUrl, 'console URL', merged.insecureHttp);
  }
  if (merged.timeoutMs !== undefined) {
    merged.timeoutMs = Number(merged.timeoutMs);
    if (!Number.isFinite(merged.timeoutMs) || merged.timeoutMs <= 0) {
      throw new IamAccountError('--timeout-ms must be a positive number', { exitCode: 2 });
    }
  }
  return { ...merged, apiBaseUrl: api.href.replace(/\/+$/u, '') };
}

export async function run(options, {
  fetchImpl = globalThis.fetch,
  passwordReader = {
    actor: readActorPassword,
    target: readTargetPassword,
  },
} = {}) {
  const profileMerged = applyProfile(options);
  if (profileMerged.command === 'list-account-types') {
    return {
      operation: 'list-account-types',
      ...loadAccountTypeCatalog(profileMerged.accountTypesFile),
    };
  }
  const resolved = requiredConnectionOptions(options);
  const bootstrapToken = await acquireBootstrapToken({
    consoleUrl: resolved.consoleUrl,
    bootstrapTokenFile: resolved.bootstrapTokenFile,
    fetchImpl,
    timeoutMs: resolved.timeoutMs ?? 15000,
    allowInsecureHttp: resolved.insecureHttp,
  });
  const client = new IamAccountClient({
    apiBaseUrl: resolved.apiBaseUrl,
    host: resolved.host,
    origin: resolved.origin ?? (resolved.consoleUrl ? new URL(resolved.consoleUrl).origin : undefined),
    bootstrapToken,
    timeoutMs: resolved.timeoutMs,
    fetchImpl,
  });
  const actorSession = await client.login(
    resolved.actor,
    await passwordReader.actor(resolved),
    resolved.actorLoginScope,
  );
  const tenantId = String(actorSession.context?.tenantId ?? actorSession.tenantId ?? '');
  if (!tenantId) throw new IamAccountError('authenticated IAM session did not resolve a tenant');

  if (resolved.command === 'register') {
    const accountTypes = loadAccountTypeCatalog(resolved.accountTypesFile);
    const roles = resolveAccountRoles(accountTypes, resolved.accountTypes, resolved.roles);
    const memberships = resolveAccountMemberships(accountTypes, resolved.accountTypes);
    const summary = await provisionAccount(client, {
      username: resolved.username,
      displayName: resolved.displayName,
      email: resolved.email,
      phone: resolved.phone,
      password: await passwordReader.target(resolved),
      roles,
      memberships,
      tenantId,
      loginScope: resolved.loginScope,
      skipLoginVerification: resolved.skipLoginVerification,
    });
    return {
      operation: 'register',
      deploymentEnvironment: resolved.deploymentEnvironment ?? null,
      databaseName: resolved.databaseName ?? null,
      accountTypes: resolved.accountTypes,
      ...summary,
    };
  }
  if (resolved.command === 'reset-password') {
    return {
      operation: 'reset-password',
      deploymentEnvironment: resolved.deploymentEnvironment ?? null,
      databaseName: resolved.databaseName ?? null,
      ...(await resetAccountPassword(client, {
        identifier: resolved.user,
        password: await passwordReader.target(resolved),
      })),
    };
  }
  if (resolved.command === 'assign-role') {
    return {
      operation: 'assign-role',
      deploymentEnvironment: resolved.deploymentEnvironment ?? null,
      databaseName: resolved.databaseName ?? null,
      ...(await assignExistingRole(client, {
        identifier: resolved.user,
        roles: resolved.roles,
        tenantId,
      })),
    };
  }
  throw new IamAccountError(`unsupported command: ${resolved.command ?? '<missing>'}`, { exitCode: 2 });
}

async function main() {
  const options = parseArguments(process.argv.slice(2));
  if (options.help || !options.command) {
    process.stdout.write(USAGE);
    process.exitCode = options.help ? 0 : 2;
    return;
  }
  try {
    const result = await run(options);
    process.stdout.write(`${JSON.stringify(result, null, 2)}\n`);
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    process.stderr.write(`iam-account: ${message}\n`);
    process.exitCode = typeof error?.exitCode === 'number' ? error.exitCode : 1;
  }
}

const invokedPath = process.argv[1] ? path.resolve(process.argv[1]) : '';
if (invokedPath === fileURLToPath(import.meta.url)) {
  await main();
}
