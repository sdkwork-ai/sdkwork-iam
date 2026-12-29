import assert from 'node:assert/strict';
import { chmodSync, mkdtempSync, readFileSync, unlinkSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { Readable } from 'node:stream';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

import {
  AccountTypeCatalogError,
  loadAccountTypeCatalog,
  resolveAccountTypeRoles,
} from './account-types.mjs';
import { main, parseCliArgs, resolveOperationProfile } from './iam-account.mjs';

const MODULE_DIR = path.dirname(fileURLToPath(import.meta.url));

function startFakeIam() {
  const state = {
    users: [
      {
        id: '1',
        username: 'admin',
        displayName: 'Administrator',
        email: 'admin@sdkwork.com',
        status: 'active',
        password: 'admin-password-123',
      },
      {
        id: '2',
        username: 'limited',
        displayName: 'Limited User',
        email: 'limited@sdkwork.com',
        status: 'active',
        password: 'limited-password-123',
      },
    ],
    roles: [
      { id: 'role-platform-super-admin', code: 'platform_super_admin', name: 'Platform Super Admin', status: 'active' },
      { id: 'role-org-admin', code: 'org_admin', name: 'Organization Admin', status: 'active' },
      { id: 'role-app-user', code: 'app_user', name: 'App User', status: 'active' },
      { id: 'role-platform-developer', code: 'platform_developer', name: 'System Developer', status: 'active' },
      { id: 'role-open-platform-developer', code: 'open_platform_developer', name: 'Open Platform Developer', status: 'active' },
      { id: 'role-platform-ops', code: 'platform_ops', name: 'System Operations', status: 'active' },
      { id: 'role-platform-finance', code: 'platform_finance', name: 'Finance Operator', status: 'active' },
      { id: 'role-platform-content-operator', code: 'platform_content_operator', name: 'Content Operator', status: 'active' },
      { id: 'role-app-publisher', code: 'app_publisher', name: 'App Publisher', status: 'active' },
      { id: 'role-org-auditor', code: 'org_auditor', name: 'Organization Auditor', status: 'active' },
      { id: 'role-org-finance', code: 'org_finance', name: 'Organization Finance', status: 'active' },
      { id: 'role-custom-read', code: 'custom_analytics_read', name: 'Custom Analytics Read', status: 'active' },
      { id: 'role-sod-conflict', code: 'sod_conflict_role', name: 'SoD Conflict Role', status: 'active' },
      { id: 'role-inactive', code: 'feature_inactive', name: 'Inactive Feature Role', status: 'inactive' },
    ],
    memberships: [
      {
        id: 'membership-1',
        organizationId: '0',
        userId: '1',
        membershipKind: 'owner',
        status: 'active',
      },
    ],
    bindings: [
      {
        id: 'binding-seed-1',
        roleId: 'role-platform-super-admin',
        roleCode: 'platform_super_admin',
        principalKind: 'user',
        principalId: '1',
        scopeKind: 'tenant',
        scopeId: '0',
        effect: 'allow',
        status: 'active',
      },
      {
        id: 'binding-seed-2',
        roleId: 'role-app-user',
        roleCode: 'app_user',
        principalKind: 'user',
        principalId: '1',
        scopeKind: 'tenant',
        scopeId: '0',
        effect: 'allow',
        status: 'active',
      },
      {
        id: 'binding-seed-3',
        roleId: 'role-org-admin',
        roleCode: 'org_admin',
        principalKind: 'organization_membership',
        principalId: 'membership-1',
        scopeKind: 'organization',
        scopeId: '0',
        effect: 'allow',
        status: 'active',
      },
    ],
    requests: [],
    conflictRoles: new Set(['sod_conflict_role']),
    nextUserId: 10,
    nextMembershipId: 100,
    nextBindingId: 1000,
  };

  function roleCodesForUser(userId) {
    const membershipIds = state.memberships
      .filter((membership) => membership.userId === userId && membership.status === 'active')
      .map((membership) => membership.id);
    return [...new Set(
      state.bindings
        .filter((binding) => binding.status === 'active' && (
          (binding.principalKind === 'user' && binding.principalId === userId)
          || (binding.principalKind === 'organization_membership' && membershipIds.includes(binding.principalId))
        ))
        .map((binding) => binding.roleCode),
    )];
  }

  function permissionScopeForUser(username, roleCodes) {
    if (username === 'limited') return ['iam:self'];
    if (roleCodes.includes('platform_super_admin') || roleCodes.includes('org_admin')) return ['*'];
    return [];
  }

  function sendJson(res, status, payload) {
    const body = JSON.stringify(payload);
    res.writeHead(status, { 'content-type': 'application/json', 'content-length': Buffer.byteLength(body) });
    res.end(body);
  }

  function sendProblem(res, status, code, detail) {
    sendJson(res, status, { code, title: detail, detail });
  }

  function page(items) {
    return {
      code: 0,
      data: {
        items,
        pageInfo: { mode: 'offset', page: 1, pageSize: 200, total: items.length, totalPages: 1 },
      },
    };
  }

  function requireDualToken(req, res) {
    const authorization = String(req.headers.authorization ?? '');
    const accessToken = String(req.headers['access-token'] ?? '');
    if (!authorization.startsWith('Bearer session-auth-') || !accessToken.startsWith('session-access-')) {
      sendProblem(res, 401, 40101, 'missing dual-token session');
      return false;
    }
    return true;
  }

  const server = http.createServer(async (req, res) => {
    const url = new URL(req.url, 'http://127.0.0.1');
    const chunks = [];
    for await (const chunk of req) chunks.push(chunk);
    const raw = Buffer.concat(chunks).toString('utf8');
    let body = {};
    if (raw.trim()) {
      try {
        body = JSON.parse(raw);
      } catch {
        sendProblem(res, 400, 40001, 'invalid JSON');
        return;
      }
    }
    state.requests.push({
      method: req.method,
      pathname: url.pathname,
      query: Object.fromEntries(url.searchParams.entries()),
      headers: { ...req.headers },
      body: JSON.parse(JSON.stringify(body)),
    });

    if (req.method === 'POST' && url.pathname === '/backend/v3/api/iam/access_credentials') {
      const user = state.users.find((entry) => entry.username === body.username);
      if (!user || user.password !== body.password) {
        sendProblem(res, 401, 40101, 'invalid credentials');
        return;
      }
      sendJson(res, 200, {
        code: 0,
        data: { accessToken: 'deploy-access-token', authToken: 'deploy-auth-token' },
      });
      return;
    }

    if (req.method === 'POST' && url.pathname === '/app/v3/api/auth/sessions') {
      if (req.headers['access-token'] !== 'deploy-access-token') {
        sendProblem(res, 401, 40101, 'invalid credential-entry access token');
        return;
      }
      const user = state.users.find((entry) => (
        entry.username === body.username || entry.email === body.username
      ));
      if (!user || user.password !== body.password) {
        sendProblem(res, 401, 40101, 'invalid username or password');
        return;
      }
      const roleCodes = roleCodesForUser(user.id);
      const permissionScope = permissionScopeForUser(user.username, roleCodes);
      sendJson(res, 200, {
        code: 0,
        data: {
          accessToken: `session-access-${user.username}`,
          authToken: `session-auth-${user.username}`,
          sessionId: `session-${user.username}`,
          user: {
            id: user.id,
            userId: user.id,
            username: user.username,
            displayName: user.displayName,
          },
          context: {
            standardRoleCodes: roleCodes,
            permissionScope,
            userId: user.id,
            username: user.username,
          },
        },
      });
      return;
    }

    if (url.pathname.startsWith('/backend/v3/api/iam/')) {
      if (!requireDualToken(req, res)) return;
    }

    if (req.method === 'GET' && url.pathname === '/backend/v3/api/iam/users') {
      const q = (url.searchParams.get('q') ?? '').trim().toLowerCase();
      const status = (url.searchParams.get('status') ?? '').trim().toLowerCase();
      const items = state.users
        .filter((user) => !status || user.status === status)
        .filter((user) => !q || [user.username, user.displayName, user.email]
          .some((value) => String(value ?? '').toLowerCase().includes(q)))
        .map(({ password: _password, ...user }) => user);
      sendJson(res, 200, page(items));
      return;
    }

    if (req.method === 'POST' && url.pathname === '/backend/v3/api/iam/users') {
      const clash = state.users.find((user) => (
        user.username.toLowerCase() === String(body.username ?? '').toLowerCase()
        || (body.email && String(user.email ?? '').toLowerCase() === String(body.email).toLowerCase())
      ));
      if (clash) {
        sendProblem(res, 409, 40901, 'a user with this identity already exists');
        return;
      }
      const user = {
        id: `user-${state.nextUserId++}`,
        username: body.username,
        displayName: body.displayName ?? body.username,
        email: body.email ?? null,
        status: 'active',
        password: body.initialPassword ?? null,
      };
      state.users.push(user);
      const { password: _password, ...safe } = user;
      sendJson(res, 200, { code: 0, data: safe });
      return;
    }

    const userMatch = url.pathname.match(/^\/backend\/v3\/api\/iam\/users\/([^/]+)$/u);
    if (userMatch && req.method === 'PATCH') {
      const user = state.users.find((entry) => entry.id === decodeURIComponent(userMatch[1]));
      if (!user) {
        sendProblem(res, 404, 40401, 'user not found');
        return;
      }
      if (body.initialPassword !== undefined) user.password = body.initialPassword;
      if (body.displayName !== undefined) user.displayName = body.displayName;
      if (body.status !== undefined) user.status = body.status;
      const { password: _password, ...safe } = user;
      sendJson(res, 200, { code: 0, data: safe });
      return;
    }

    if (req.method === 'GET' && url.pathname === '/backend/v3/api/iam/roles') {
      sendJson(res, 200, page(state.roles));
      return;
    }

    if (req.method === 'GET' && url.pathname === '/backend/v3/api/iam/organization_memberships') {
      const organizationId = url.searchParams.get('organization_id');
      const userId = url.searchParams.get('user_id');
      const items = state.memberships.filter((membership) => (
        (!organizationId || membership.organizationId === organizationId)
        && (!userId || membership.userId === userId)
      ));
      sendJson(res, 200, page(items));
      return;
    }

    if (req.method === 'POST' && url.pathname === '/backend/v3/api/iam/organization_memberships') {
      const existing = state.memberships.find((membership) => (
        membership.organizationId === body.organizationId
        && membership.userId === body.userId
        && membership.status === 'active'
      ));
      if (existing) {
        sendProblem(res, 409, 40902, `already a member (${existing.id})`);
        return;
      }
      const membership = {
        id: `membership-${state.nextMembershipId++}`,
        organizationId: body.organizationId,
        userId: body.userId,
        membershipKind: body.membershipKind ?? 'member',
        status: 'active',
      };
      state.memberships.push(membership);
      sendJson(res, 200, { code: 0, data: { membershipId: membership.id } });
      return;
    }

    if (req.method === 'GET' && url.pathname === '/backend/v3/api/iam/role_bindings') {
      const q = (url.searchParams.get('q') ?? '').trim().toLowerCase();
      const items = state.bindings.filter((binding) => (
        !q || String(binding.roleCode ?? '').toLowerCase().includes(q)
        || String(binding.principalId ?? '').toLowerCase().includes(q)
      ));
      sendJson(res, 200, page(items));
      return;
    }

    if (req.method === 'POST' && url.pathname === '/backend/v3/api/iam/role_bindings') {
      if (state.conflictRoles.has(body.roleCode)) {
        sendProblem(res, 409, 40903, 'separation-of-duties conflict');
        return;
      }
      const duplicate = state.bindings.find((binding) => (
        binding.status === 'active'
        && binding.roleId === body.roleId
        && binding.principalKind === body.principalKind
        && binding.principalId === body.principalId
        && binding.scopeKind === body.scopeKind
        && binding.scopeId === body.scopeId
      ));
      if (duplicate) {
        sendProblem(res, 409, 40904, 'role binding conflicts with an existing binding');
        return;
      }
      const binding = {
        id: `binding-${state.nextBindingId++}`,
        roleId: body.roleId,
        roleCode: state.roles.find((role) => role.id === body.roleId)?.code ?? body.roleCode,
        principalKind: body.principalKind,
        principalId: body.principalId,
        scopeKind: body.scopeKind,
        scopeId: body.scopeId,
        effect: body.effect ?? 'allow',
        status: 'active',
      };
      state.bindings.push(binding);
      sendJson(res, 200, { code: 0, data: { item: binding } });
      return;
    }

    sendProblem(res, 404, 40401, `unhandled route ${req.method} ${url.pathname}`);
  });

  return new Promise((resolve) => {
    server.listen(0, '127.0.0.1', () => {
      const address = server.address();
      resolve({
        baseUrl: `http://127.0.0.1:${address.port}`,
        state,
        close: () => new Promise((done) => server.close(done)),
      });
    });
  });
}

function createTempFiles() {
  const dir = mkdtempSync(path.join(os.tmpdir(), 'iam-account-test-'));
  const files = [];
  return {
    dir,
    write(name, content) {
      const filePath = path.join(dir, name);
      writeFileSync(filePath, content, { encoding: 'utf8', mode: 0o600 });
      try {
        chmodSync(filePath, 0o600);
      } catch {
        // Windows has no POSIX mode bits.
      }
      files.push(filePath);
      return filePath;
    },
    cleanup() {
      for (const filePath of files) {
        try {
          unlinkSync(filePath);
        } catch {
          // Best-effort temp cleanup.
        }
      }
      try {
        unlinkSync(dir);
      } catch {
        // Directory removal is best-effort on Windows after files are gone.
      }
    },
  };
}

function writeProfile(temp, baseUrl, overrides = {}) {
  const profile = {
    schemaVersion: 1,
    kind: 'sdkwork.iam.account-operation-profile',
    environment: 'production',
    databaseName: 'sdkwork_ai_prod',
    iamBaseUrl: baseUrl,
    publicHost: 'api.example.com',
    oem: { domain: 'example.com' },
    appId: 'sdkwork-iam',
    tenantId: '100001',
    organizationId: '0',
    ...overrides,
  };
  return temp.write(`profile-${Math.random().toString(16).slice(2)}.json`, JSON.stringify(profile));
}

async function runCli(args, options = {}) {
  let stdout = '';
  let stderr = '';
  const code = await main(args, {
    env: options.env ?? {},
    stdin: options.stdin ?? Readable.from([]),
    stdout: { write: (chunk) => { stdout += chunk; return true; } },
    stderr: { write: (chunk) => { stderr += chunk; return true; } },
    ...(options.fetchImpl ? { fetchImpl: options.fetchImpl } : {}),
    ...(options.sleep ? { sleep: options.sleep } : {}),
  });
  let json = null;
  try {
    json = stdout.trim() ? JSON.parse(stdout) : null;
  } catch {
    json = null;
  }
  return { code, stdout, stderr, json };
}

test('built-in catalog covers shipped account types and retires operator', () => {
  const catalog = loadAccountTypeCatalog();
  assert.equal(catalog.schemaVersion, 1);
  for (const type of [
    'admin', 'manager', 'developer', 'open_developer', 'ops',
    'finance', 'content_operator', 'publisher',
    'security_admin', 'auditor', 'support', 'commerce_operator',
    'media_operator', 'moderator', 'ai_operator', 'analyst', 'creator',
  ]) {
    assert.ok(Array.isArray(catalog.accountTypes[type]) && catalog.accountTypes[type].length > 0, type);
  }
  assert.deepEqual(resolveAccountTypeRoles(catalog, 'developer'), ['platform_developer', 'app_user']);
  assert.deepEqual(resolveAccountTypeRoles(catalog, 'ops'), ['platform_ops', 'app_user']);
  assert.deepEqual(resolveAccountTypeRoles(catalog, 'security_admin'), ['platform_security_admin', 'app_user']);
  assert.deepEqual(resolveAccountTypeRoles(catalog, 'auditor'), ['platform_auditor', 'app_user']);
  assert.deepEqual(resolveAccountTypeRoles(catalog, 'commerce_operator'), ['platform_commerce_operator', 'app_user']);
  assert.deepEqual(resolveAccountTypeRoles(catalog, 'media_operator'), ['platform_media_operator', 'app_user']);
  assert.deepEqual(resolveAccountTypeRoles(catalog, 'moderator'), ['platform_moderator', 'app_user']);
  assert.deepEqual(resolveAccountTypeRoles(catalog, 'ai_operator'), ['platform_ai_operator', 'app_user']);
  assert.deepEqual(resolveAccountTypeRoles(catalog, 'analyst'), ['platform_data_analyst', 'app_user']);
  assert.deepEqual(resolveAccountTypeRoles(catalog, 'creator'), ['app_creator', 'app_user']);
  assert.throws(
    () => resolveAccountTypeRoles(catalog, 'operator'),
    (error) => error instanceof AccountTypeCatalogError
      && error.code === 'IAM_ACCOUNT_TYPE_RETIRED' && /developer/u.test(error.message),
  );
  assert.throws(
    () => resolveAccountTypeRoles(catalog, 'future_type'),
    (error) => error instanceof AccountTypeCatalogError && error.code === 'IAM_ACCOUNT_TYPE_UNKNOWN',
  );
});

test('catalog overlay adds a new account type and rejects malformed catalogs', () => {
  const temp = createTempFiles();
  try {
    const overlay = temp.write('overlay.json', JSON.stringify({
      schemaVersion: 1,
      accountTypes: {
        organization_auditor: ['org_auditor', 'app_user'],
      },
    }));
    const catalog = loadAccountTypeCatalog({ overlayPath: overlay });
    assert.deepEqual(resolveAccountTypeRoles(catalog, 'organization_auditor'), ['org_auditor', 'app_user']);
    assert.deepEqual(resolveAccountTypeRoles(catalog, 'auditor'), ['platform_auditor', 'app_user']);
    assert.ok(catalog.accountTypes.developer);

    const cases = [
      [{ schemaVersion: 2, accountTypes: { x: ['app_user'] } }, /schemaVersion/u],
      [{ schemaVersion: 1, accountTypes: { BadName: ['app_user'] } }, /valid name/u],
      [{ schemaVersion: 1, accountTypes: { empty: [] } }, /non-empty/u],
      [{ schemaVersion: 1, accountTypes: { bad: [42] } }, /must be a string/u],
      [{ schemaVersion: 1, accountTypes: { operator: ['app_user'] } }, /retired/u],
    ];
    for (const [index, [document, pattern]] of cases.entries()) {
      const file = temp.write(`invalid-${index}.json`, JSON.stringify(document));
      assert.throws(() => loadAccountTypeCatalog({ overlayPath: file }), pattern);
    }
  } finally {
    temp.cleanup();
  }
});

test('list-account-types prints the effective catalog including overlays', async () => {
  const temp = createTempFiles();
  try {
    const overlay = temp.write('overlay.json', JSON.stringify({
      schemaVersion: 1,
      accountTypes: { compliance_reviewer: ['org_auditor'] },
    }));
    const result = await runCli(['list-account-types', '--account-types-overlay', overlay]);
    assert.equal(result.code, 0, result.stderr);
    assert.equal(result.json.ok, true);
    assert.deepEqual(result.json.accountTypes.compliance_reviewer, ['org_auditor']);
    assert.equal(result.json.accountTypes.operator, undefined);
  } finally {
    temp.cleanup();
  }
});

test('password and token values are rejected in argv', () => {
  assert.throws(
    () => parseCliArgs(['register', '--password', 'secret']),
    (error) => error.code === 'IAM_PASSWORD_IN_ARGV',
  );
  assert.throws(
    () => parseCliArgs(['register', '--password=secret']),
    (error) => error.code === 'IAM_PASSWORD_IN_ARGV',
  );
  assert.throws(
    () => parseCliArgs(['register', '--access-token', 'token']),
    (error) => error.code === 'IAM_TOKEN_IN_ARGV',
  );
  const parsed = parseCliArgs([
    'register', '--password-stdin', '/run/secrets/password',
    '--actor-password-stdin', '/run/secrets/actor', '--role', 'a,b',
  ]);
  assert.equal(parsed.passwordStdin, '/run/secrets/password');
  assert.equal(parsed.actorPasswordStdin, '/run/secrets/actor');
  assert.deepEqual(parsed.roles, ['a', 'b']);
});

test('operation profile requires environment and database evidence for mutations', () => {
  const temp = createTempFiles();
  try {
    const missingEvidence = temp.write('missing-evidence.json', JSON.stringify({
      schemaVersion: 1,
      iamBaseUrl: 'http://127.0.0.1:3905',
    }));
    const profile = resolveOperationProfile({ profile: missingEvidence }, {});
    assert.equal(profile.environment, '');
    assert.equal(profile.databaseName, '');

    const full = writeProfile(temp, 'http://127.0.0.1:3905');
    assert.throws(
      () => resolveOperationProfile({ profile: full, environment: 'staging' }, {}),
      (error) => error.code === 'IAM_ACCOUNT_PROFILE_MISMATCH',
    );
  } finally {
    temp.cleanup();
  }
});

test('register creates an account, binds tenant roles, and verifies a real login', async () => {
  const temp = createTempFiles();
  const fake = await startFakeIam();
  try {
    const profile = writeProfile(temp, fake.baseUrl);
    const passwordFile = temp.write('developer.password', 'developer-pass-123\n');
    const actorFile = temp.write('admin.password', 'admin-password-123\n');
    const result = await runCli([
      'register',
      '--profile', profile,
      '--actor', 'admin',
      '--actor-password-stdin', actorFile,
      '--user', 'developer',
      '--display-name', 'System Developer',
      '--email', 'developer@sdkwork.com',
      '--account-type', 'developer',
      '--password-stdin', passwordFile,
    ]);
    assert.equal(result.code, 0, result.stderr);
    assert.equal(result.json.ok, true);
    assert.equal(result.json.command, 'register');
    assert.equal(result.json.target.environment, 'production');
    assert.equal(result.json.target.databaseName, 'sdkwork_ai_prod');
    assert.equal(result.json.target.publicHost, 'api.example.com');
    assert.equal(result.json.target.oemDomain, 'example.com');
    assert.equal(result.json.account.username, 'developer');
    assert.equal(result.json.account.created, true);
    assert.equal(result.json.account.passwordChanged, true);
    assert.equal(result.json.loginVerification.verified, true);
    assert.ok(result.json.loginVerification.sessionStandardRoleCodes.includes('platform_developer'));
    assert.deepEqual(result.json.account.roles, ['platform_developer', 'app_user']);
    assert.deepEqual(
      result.json.bindings.map((binding) => [binding.roleCode, binding.scopeKind, binding.scopeId, binding.outcome]),
      [
        ['platform_developer', 'tenant', '0', 'created'],
        ['app_user', 'tenant', '0', 'created'],
      ],
    );
    assert.doesNotMatch(result.stdout, /developer-pass-123/u);
    assert.doesNotMatch(result.stdout, /admin-password-123/u);
    assert.doesNotMatch(result.stdout, /deploy-access-token|session-access|session-auth/u);
    const created = fake.state.users.find((user) => user.username === 'developer');
    assert.equal(created.password, 'developer-pass-123');
    const createUserRequest = fake.state.requests.find((entry) => (
      entry.method === 'POST' && entry.pathname === '/backend/v3/api/iam/users'
    ));
    assert.equal(createUserRequest.body.initialPassword, 'developer-pass-123');
    assert.equal(createUserRequest.body.displayName, 'System Developer');
  } finally {
    await fake.close();
    temp.cleanup();
  }
});

test('repeated register is idempotent and never replaces an existing password', async () => {
  const temp = createTempFiles();
  const fake = await startFakeIam();
  try {
    const profile = writeProfile(temp, fake.baseUrl);
    const passwordFile = temp.write('developer.password', 'developer-pass-123\n');
    const actorFile = temp.write('admin.password', 'admin-password-123\n');
    const args = [
      'register', '--profile', profile,
      '--actor', 'admin', '--actor-password-stdin', actorFile,
      '--user', 'developer', '--account-type', 'developer',
      '--password-stdin', passwordFile,
    ];
    const first = await runCli(args);
    assert.equal(first.code, 0, first.stderr);
    const requestsAfterFirst = fake.state.requests.length;
    const bindingsAfterFirst = fake.state.bindings.length;
    const second = await runCli(args);
    assert.equal(second.code, 0, second.stderr);
    assert.equal(second.json.account.created, false);
    assert.equal(second.json.account.passwordChanged, false);
    assert.equal(second.json.account.passwordPreserved, true);
    assert.deepEqual(second.json.bindings.map((binding) => binding.outcome), ['existing', 'existing']);
    assert.equal(fake.state.bindings.length, bindingsAfterFirst);
    const newRequests = fake.state.requests.slice(requestsAfterFirst);
    assert.equal(newRequests.filter((entry) => entry.method === 'POST'
      && entry.pathname === '/backend/v3/api/iam/users').length, 0);
    assert.equal(newRequests.filter((entry) => entry.method === 'POST'
      && entry.pathname === '/backend/v3/api/iam/role_bindings').length, 0);
    assert.equal(newRequests.filter((entry) => entry.method === 'PATCH').length, 0);
    assert.equal(fake.state.users.find((user) => user.username === 'developer').password, 'developer-pass-123');

    const differentPasswordFile = temp.write('different.password', 'different-pass-456\n');
    const third = await runCli([
      'register', '--profile', profile,
      '--actor', 'admin', '--actor-password-stdin', actorFile,
      '--user', 'developer', '--account-type', 'developer',
      '--password-stdin', differentPasswordFile,
    ]);
    assert.notEqual(third.code, 0);
    assert.match(third.stderr, /password was not replaced/u);
    assert.doesNotMatch(third.stderr, /different-pass-456/u);
    assert.equal(fake.state.users.find((user) => user.username === 'developer').password, 'developer-pass-123');
    assert.equal(
      fake.state.requests.filter((entry) => entry.method === 'PATCH').length,
      0,
    );
  } finally {
    await fake.close();
    temp.cleanup();
  }
});

test('register binds organization roles through an active organization membership', async () => {
  const temp = createTempFiles();
  const fake = await startFakeIam();
  try {
    const profile = writeProfile(temp, fake.baseUrl, { organizationId: 'org-1' });
    const passwordFile = temp.write('ops.password', 'ops-password-123\n');
    const actorFile = temp.write('admin.password', 'admin-password-123\n');
    const result = await runCli([
      'register', '--profile', profile,
      '--actor', 'admin', '--actor-password-stdin', actorFile,
      '--user', 'ops_user', '--account-type', 'ops', '--role', 'org_auditor',
      '--password-stdin', passwordFile,
    ]);
    assert.equal(result.code, 0, result.stderr);
    const opsBinding = result.json.bindings.find((binding) => binding.roleCode === 'platform_ops');
    assert.equal(opsBinding.scopeKind, 'tenant');
    assert.equal(opsBinding.scopeId, '0');
    const orgBinding = result.json.bindings.find((binding) => binding.roleCode === 'org_auditor');
    assert.equal(orgBinding.scopeKind, 'organization');
    assert.equal(orgBinding.scopeId, 'org-1');
    assert.equal(orgBinding.principalKind, 'organization_membership');
    assert.match(orgBinding.principalId, /^membership-/u);
    const membership = fake.state.memberships.find((entry) => entry.organizationId === 'org-1');
    assert.ok(membership);
    assert.equal(orgBinding.principalId, membership.id);
  } finally {
    await fake.close();
    temp.cleanup();
  }
});

test('unknown and retired account types fail closed before any IAM request', async () => {
  const temp = createTempFiles();
  const fake = await startFakeIam();
  try {
    const profile = writeProfile(temp, fake.baseUrl);
    const passwordFile = temp.write('developer.password', 'developer-pass-123\n');
    const actorFile = temp.write('admin.password', 'admin-password-123\n');
    for (const [accountType, pattern] of [
      ['operator', /retired/u],
      ['future_type', /Unknown account type/u],
    ]) {
      const result = await runCli([
        'register', '--profile', profile,
        '--actor', 'admin', '--actor-password-stdin', actorFile,
        '--user', 'developer', '--account-type', accountType,
        '--password-stdin', passwordFile,
      ]);
      assert.notEqual(result.code, 0);
      assert.match(result.stderr, pattern);
    }
    assert.equal(fake.state.requests.length, 0);
  } finally {
    await fake.close();
    temp.cleanup();
  }
});

test('unknown or inactive roles fail closed before account mutation', async () => {
  const temp = createTempFiles();
  const fake = await startFakeIam();
  try {
    const profile = writeProfile(temp, fake.baseUrl);
    const passwordFile = temp.write('developer.password', 'developer-pass-123\n');
    const actorFile = temp.write('admin.password', 'admin-password-123\n');
    for (const [role, pattern] of [
      ['missing_role', /was not found in the active catalog/u],
      ['feature_inactive', /is not active/u],
    ]) {
      const result = await runCli([
        'register', '--profile', profile,
        '--actor', 'admin', '--actor-password-stdin', actorFile,
        '--user', `user_${role}`, '--account-type', 'developer', '--role', role,
        '--password-stdin', passwordFile,
      ]);
      assert.notEqual(result.code, 0);
      assert.match(result.stderr, pattern);
    }
    assert.equal(
      fake.state.requests.filter((entry) => entry.method === 'POST'
        && entry.pathname === '/backend/v3/api/iam/users').length,
      0,
    );
    assert.equal(fake.state.users.some((user) => String(user.username).startsWith('user_')), false);
  } finally {
    await fake.close();
    temp.cleanup();
  }
});

test('invalid passwords fail before any IAM request and are not accepted in argv', async () => {
  const temp = createTempFiles();
  const fake = await startFakeIam();
  try {
    const profile = writeProfile(temp, fake.baseUrl);
    const shortPassword = temp.write('short.password', 'short\n');
    const actorFile = temp.write('admin.password', 'admin-password-123\n');
    const result = await runCli([
      'register', '--profile', profile,
      '--actor', 'admin', '--actor-password-stdin', actorFile,
      '--user', 'developer', '--account-type', 'developer',
      '--password-stdin', shortPassword,
    ]);
    assert.notEqual(result.code, 0);
    assert.match(result.stderr, /8-64 characters/u);
    assert.equal(fake.state.requests.length, 0);
  } finally {
    await fake.close();
    temp.cleanup();
  }
});

test('non-administrative actor sessions are rejected before mutations', async () => {
  const temp = createTempFiles();
  const fake = await startFakeIam();
  try {
    const profile = writeProfile(temp, fake.baseUrl);
    const passwordFile = temp.write('developer.password', 'developer-pass-123\n');
    const actorFile = temp.write('limited.password', 'limited-password-123\n');
    const result = await runCli([
      'register', '--profile', profile,
      '--actor', 'limited', '--actor-password-stdin', actorFile,
      '--user', 'developer', '--account-type', 'developer',
      '--password-stdin', passwordFile,
    ]);
    assert.notEqual(result.code, 0);
    assert.match(result.stderr, /not an administrative IAM session/u);
    assert.equal(
      fake.state.requests.filter((entry) => entry.pathname.includes('/users')
        || entry.pathname.includes('/role_bindings')).length,
      0,
    );
  } finally {
    await fake.close();
    temp.cleanup();
  }
});

test('reset-password uses the user update authority, clears lockout, and verifies login', async () => {
  const temp = createTempFiles();
  const fake = await startFakeIam();
  try {
    fake.state.users.push({
      id: '3',
      username: 'locked_user',
      displayName: 'Locked User',
      email: 'locked@sdkwork.com',
      status: 'active',
      password: 'old-password-123',
    });
    const profile = writeProfile(temp, fake.baseUrl);
    const newPasswordFile = temp.write('new.password', 'new-password-456\n');
    const actorFile = temp.write('admin.password', 'admin-password-123\n');
    const result = await runCli([
      'reset-password', '--profile', profile,
      '--actor', 'admin', '--actor-password-stdin', actorFile,
      '--user', 'locked@sdkwork.com', '--password-stdin', newPasswordFile,
    ]);
    assert.equal(result.code, 0, result.stderr);
    assert.equal(result.json.passwordChanged, true);
    assert.equal(result.json.loginVerification.verified, true);
    assert.equal(result.json.account.username, 'locked_user');
    assert.equal(fake.state.users.find((user) => user.id === '3').password, 'new-password-456');
    const patch = fake.state.requests.find((entry) => entry.method === 'PATCH'
      && entry.pathname === '/backend/v3/api/iam/users/3');
    assert.deepEqual(patch.body, { initialPassword: 'new-password-456' });
    assert.doesNotMatch(result.stdout, /new-password-456|old-password-123|admin-password-123/u);
  } finally {
    await fake.close();
    temp.cleanup();
  }
});

test('assign-role resolves active role codes, binds idempotently, and preserves conflicts', async () => {
  const temp = createTempFiles();
  const fake = await startFakeIam();
  try {
    fake.state.users.push({
      id: '4',
      username: 'role_target',
      displayName: 'Role Target',
      email: 'role-target@sdkwork.com',
      status: 'active',
      password: 'role-target-pass-123',
    });
    const profile = writeProfile(temp, fake.baseUrl);
    const actorFile = temp.write('admin.password', 'admin-password-123\n');
    const first = await runCli([
      'assign-role', '--profile', profile,
      '--actor', 'admin', '--actor-password-stdin', actorFile,
      '--user', 'role_target', '--role', 'platform_finance',
    ]);
    assert.equal(first.code, 0, first.stderr);
    assert.deepEqual(first.json.bindings.map((binding) => [binding.roleCode, binding.outcome]), [
      ['platform_finance', 'created'],
    ]);
    const second = await runCli([
      'assign-role', '--profile', profile,
      '--actor', 'admin', '--actor-password-stdin', actorFile,
      '--user', 'role_target', '--role', 'platform_finance',
    ]);
    assert.equal(second.code, 0, second.stderr);
    assert.deepEqual(second.json.bindings.map((binding) => [binding.roleCode, binding.outcome]), [
      ['platform_finance', 'existing'],
    ]);
    assert.equal(fake.state.bindings.filter((binding) => binding.roleCode === 'platform_finance').length, 1);

    const conflict = await runCli([
      'assign-role', '--profile', profile,
      '--actor', 'admin', '--actor-password-stdin', actorFile,
      '--user', 'role_target', '--role', 'sod_conflict_role',
    ]);
    assert.notEqual(conflict.code, 0);
    assert.match(conflict.stderr, /separation-of-duties conflict/u);
  } finally {
    await fake.close();
    temp.cleanup();
  }
});

test('overlay account types work end-to-end without code changes', async () => {
  const temp = createTempFiles();
  const fake = await startFakeIam();
  try {
    const profile = writeProfile(temp, fake.baseUrl);
    const overlay = temp.write('overlay.json', JSON.stringify({
      schemaVersion: 1,
      accountTypes: {
        analyst: ['custom_analytics_read', 'app_user'],
      },
    }));
    const passwordFile = temp.write('analyst.password', 'analyst-pass-123\n');
    const actorFile = temp.write('admin.password', 'admin-password-123\n');
    const result = await runCli([
      'register', '--profile', profile,
      '--account-types-overlay', overlay,
      '--account-type', 'analyst',
      '--actor', 'admin', '--actor-password-stdin', actorFile,
      '--user', 'analyst', '--password-stdin', passwordFile,
    ]);
    assert.equal(result.code, 0, result.stderr);
    assert.deepEqual(result.json.account.roles, ['custom_analytics_read', 'app_user']);
    assert.equal(result.json.loginVerification.verified, true);
  } finally {
    await fake.close();
    temp.cleanup();
  }
});

test('canonical iam-account executable and module files are present', () => {
  const executable = path.join(MODULE_DIR, 'iam-account');
  const text = readFileSync(executable, 'utf8');
  assert.match(text, /^#!\/usr\/bin\/env node/u);
  assert.match(text, /iam-account\.mjs/u);
});
