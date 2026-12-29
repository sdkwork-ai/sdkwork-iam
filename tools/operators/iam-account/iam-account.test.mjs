import assert from 'node:assert/strict';
import { mkdtempSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';

import {
  ApiError,
  IamAccountClient,
  IamAccountError,
  acquireBootstrapToken,
  applyProfile,
  assertSafeHttpEndpoint,
  loadAccountTypeCatalog,
  parseArguments,
  provisionAccount,
  resolveAccountMemberships,
  resolveAccountRoles,
  resetAccountPassword,
} from './iam-account.mjs';

function jsonResponse(status, payload) {
  return {
    ok: status >= 200 && status < 300,
    status,
    async text() {
      return JSON.stringify(payload);
    },
  };
}

function authenticatedClient(handler) {
  const calls = [];
  const fetchImpl = async (url, init) => {
    const parsed = new URL(url);
    const call = {
      method: init.method ?? 'GET',
      path: `${parsed.pathname}${parsed.search}`,
      body: init.body ? JSON.parse(init.body) : undefined,
      headers: init.headers,
    };
    calls.push(call);
    return handler(call);
  };
  const client = new IamAccountClient({
    apiBaseUrl: 'http://127.0.0.1:3913',
    host: 'api.example.test',
    origin: 'https://platform.example.test',
    bootstrapToken: 'bootstrap-access-token',
    fetchImpl,
  });
  client.session = {
    accessToken: 'operator-access-token',
    authToken: 'operator-auth-token',
  };
  return { client, calls };
}

test('parseArguments supports repeatable roles and rejects secret-bearing CLI flags', () => {
  const parsed = parseArguments([
    'register',
    '--actor', 'admin@example.test',
    '--username', 'operator@example.test',
    '--display-name', 'Operator',
    '--password-stdin',
    '--role', 'app_user',
    '--role=operator',
  ]);
  assert.deepEqual(parsed.roles, ['app_user', 'operator']);
  assert.equal(parsed.passwordStdin, true);
  assert.throws(
    () => parseArguments(['register', '--password', 'secret']),
    /unknown option: --password/u,
  );
});

test('applyProfile fills generic deployment endpoints without coupling to a gateway', () => {
  const directory = mkdtempSync(path.join(os.tmpdir(), 'iam-account-profile-'));
  const profilePath = path.join(directory, 'production.json');
  writeFileSync(profilePath, JSON.stringify({
    schemaVersion: 1,
    deploymentEnvironment: 'production',
    databaseName: 'example_prod',
    apiBaseUrl: 'http://127.0.0.1:3913',
    consoleUrl: 'https://platform.example.test/auth',
    host: 'api.example.test',
    actor: 'admin@example.test',
  }));
  const merged = applyProfile(parseArguments(['reset-password', '--profile', profilePath, '--user', 'u']));
  assert.equal(merged.apiBaseUrl, 'http://127.0.0.1:3913');
  assert.equal(merged.databaseName, 'example_prod');
  assert.equal(merged.actor, 'admin@example.test');
});

test('account types are data-driven and future types can be added by overlay without code changes', () => {
  const builtIn = loadAccountTypeCatalog();
  assert.deepEqual(builtIn.accountTypes.admin.roles, ['platform_super_admin', 'app_user']);
  assert.deepEqual(builtIn.accountTypes.operator.roles, ['platform_system_admin', 'app_user']);
  assert.deepEqual(builtIn.accountTypes.ops.roles, ['ops_support_agent', 'app_user']);
  assert.deepEqual(resolveAccountMemberships(builtIn, ['admin', 'operator']), []);

  const directory = mkdtempSync(path.join(os.tmpdir(), 'iam-account-types-'));
  const overlayPath = path.join(directory, 'account-types.json');
  writeFileSync(overlayPath, JSON.stringify({
    schemaVersion: 1,
    accountTypes: {
      support_lead: {
        displayName: 'Support lead',
        organizationId: '100001',
        membershipKind: 'member',
        roles: ['ops_support_agent', 'ops_content_moderator'],
      },
    },
  }));
  const catalog = loadAccountTypeCatalog(overlayPath);
  assert.deepEqual(
    resolveAccountRoles(catalog, ['ops', 'support_lead'], ['app_publisher']),
    ['app_publisher', 'ops_support_agent', 'app_user', 'ops_content_moderator'],
  );
  assert.deepEqual(resolveAccountMemberships(catalog, ['support_lead']), [
    { organizationId: '100001', membershipKind: 'member', accountType: 'support_lead' },
  ]);
  assert.throws(
    () => resolveAccountRoles(catalog, ['not_declared'], []),
    /unknown account type/u,
  );
});

test('plain HTTP is limited to loopback unless explicitly allowed', () => {
  assert.equal(assertSafeHttpEndpoint('http://127.0.0.1:3913', 'API').hostname, '127.0.0.1');
  assert.throws(
    () => assertSafeHttpEndpoint('http://api.example.test', 'API'),
    IamAccountError,
  );
  assert.equal(
    assertSafeHttpEndpoint('http://iam.internal:3900', 'API', true).hostname,
    'iam.internal',
  );
});

test('bootstrap token acquisition follows the console-issued credential-entry contract', async () => {
  const requests = [];
  const fetchImpl = async (url) => {
    requests.push(String(url));
    if (String(url) === 'https://platform.example.test') {
      return {
        ok: true,
        status: 200,
        async text() {
          return '<script src="/credential-entry-bootstrap-abc123.js"></script>';
        },
      };
    }
    if (String(url).endsWith('/credential-entry-bootstrap-abc123.js')) {
      return {
        ok: true,
        status: 200,
        async text() {
          return 'globalThis.__SDKWORK_CREDENTIAL_ENTRY_BOOTSTRAP_ACCESS_TOKEN__ = "entry-token";';
        },
      };
    }
    throw new Error(`unexpected URL: ${url}`);
  };
  const token = await acquireBootstrapToken({
    consoleUrl: 'https://platform.example.test/auth',
    fetchImpl,
  });
  assert.equal(token, 'entry-token');
  assert.deepEqual(requests, [
    'https://platform.example.test',
    'https://platform.example.test/credential-entry-bootstrap-abc123.js',
  ]);
});

test('register creates the account, binds tenant roles, and proves login without returning secrets', async () => {
  const { client, calls } = authenticatedClient((call) => {
    if (call.method === 'POST' && call.path === '/backend/v3/api/iam/users') {
      assert.equal(call.body.initialPassword, 'StrongPass!2026');
      return jsonResponse(201, {
        code: 0,
        data: { item: { id: 'user-1', username: 'operator@example.test', email: 'operator@example.test' } },
      });
    }
    if (call.method === 'GET' && call.path.startsWith('/backend/v3/api/iam/roles?')) {
      return jsonResponse(200, {
        code: 0,
        data: { items: [{ id: 'role-1', code: 'platform_system_admin', organizationId: '0', status: 'active' }] },
      });
    }
    if (call.method === 'POST' && call.path === '/backend/v3/api/iam/role_bindings') {
      assert.deepEqual(call.body, {
        roleId: 'role-1',
        principalKind: 'user',
        principalId: 'user-1',
        scopeKind: 'tenant',
        scopeId: '0',
        effect: 'allow',
      });
      return jsonResponse(201, { code: 0, data: { item: { id: 'binding-1' } } });
    }
    if (call.method === 'POST' && call.path === '/backend/v3/api/iam/organization_memberships') {
      assert.deepEqual(call.body, {
        organizationId: '100001',
        userId: 'user-1',
        membershipKind: 'owner',
      });
      return jsonResponse(201, { code: 0, data: { item: { id: 'membership-1' } } });
    }
    if (call.method === 'POST' && call.path === '/app/v3/api/auth/sessions') {
      return jsonResponse(200, {
        code: 0,
        data: {
          accessToken: 'target-access',
          authToken: 'target-auth',
          context: { tenantId: '100001' },
        },
      });
    }
    if (call.method === 'GET' && call.path === '/app/v3/api/auth/sessions/current') {
      return jsonResponse(200, {
        code: 0,
        data: { context: { standardRoleCodes: ['app_user', 'platform_system_admin'], permissionScope: ['*'] } },
      });
    }
    throw new Error(`unexpected call: ${call.method} ${call.path}`);
  });

  const summary = await provisionAccount(client, {
    username: 'operator@example.test',
    displayName: 'Platform Operator',
    email: 'operator@example.test',
    password: 'StrongPass!2026',
    roles: ['platform_system_admin'],
    memberships: [{ organizationId: '100001', membershipKind: 'owner', accountType: 'admin' }],
    tenantId: '100001',
  });
  assert.equal(summary.created, true);
  assert.equal(summary.memberships[0].membershipId, 'membership-1');
  assert.equal(summary.roles[0].alreadyAssigned, false);
  assert.equal(summary.login.verified, true);
  assert.ok(!JSON.stringify(summary).includes('StrongPass!2026'));
  assert.ok(!JSON.stringify(summary).includes('target-auth'));
  assert.equal(calls.filter((call) => call.path === '/backend/v3/api/iam/users').length, 1);
});

test('register is idempotent for an existing account and does not overwrite its password', async () => {
  const { client } = authenticatedClient((call) => {
    if (call.method === 'POST' && call.path === '/backend/v3/api/iam/users') {
      return jsonResponse(409, { code: 40901, detail: 'a user with this email already exists' });
    }
    if (call.method === 'GET' && call.path.startsWith('/backend/v3/api/iam/users?')) {
      return jsonResponse(200, {
        code: 0,
        data: { items: [{ id: 'existing-1', username: 'operator@example.test', email: 'operator@example.test' }] },
      });
    }
    if (call.method === 'GET' && call.path.startsWith('/backend/v3/api/iam/roles?')) {
      return jsonResponse(200, {
        code: 0,
        data: { items: [{ id: 'role-1', code: 'app_user', organizationId: '0', status: 'active' }] },
      });
    }
    if (call.method === 'POST' && call.path === '/backend/v3/api/iam/role_bindings') {
      return jsonResponse(409, {
        code: 40901,
        reason: 'iam_role_binding_conflict',
        detail: 'role binding conflicts with an existing binding',
      });
    }
    if (call.method === 'POST' && call.path === '/app/v3/api/auth/sessions') {
      return jsonResponse(200, {
        code: 0,
        data: { accessToken: 'a', authToken: 'b', context: { tenantId: '100001' } },
      });
    }
    if (call.method === 'GET' && call.path === '/app/v3/api/auth/sessions/current') {
      return jsonResponse(200, { code: 0, data: { context: { standardRoleCodes: ['app_user'], permissionScope: [] } } });
    }
    throw new Error(`unexpected call: ${call.method} ${call.path}`);
  });
  const summary = await provisionAccount(client, {
    username: 'operator@example.test',
    displayName: 'Operator',
    password: 'ExistingPass!2026',
    roles: ['app_user'],
    tenantId: '100001',
  });
  assert.equal(summary.created, false);
  assert.equal(summary.passwordChanged, false);
  assert.equal(summary.roles[0].alreadyAssigned, true);
});

test('reset-password uses the official user update endpoint and verifies the replacement password', async () => {
  const { client, calls } = authenticatedClient((call) => {
    if (call.method === 'GET' && call.path.startsWith('/backend/v3/api/iam/users?')) {
      return jsonResponse(200, {
        code: 0,
        data: { items: [{ id: 'user-7', username: 'operator', email: 'operator@example.test' }] },
      });
    }
    if (call.method === 'PATCH' && call.path === '/backend/v3/api/iam/users/user-7') {
      assert.deepEqual(call.body, { initialPassword: 'ResetPass!2026' });
      return jsonResponse(200, { code: 0, data: { item: { id: 'user-7', username: 'operator' } } });
    }
    if (call.method === 'POST' && call.path === '/app/v3/api/auth/sessions') {
      return jsonResponse(200, {
        code: 0,
        data: { accessToken: 'a', authToken: 'b', context: { tenantId: '100001' } },
      });
    }
    if (call.method === 'GET' && call.path === '/app/v3/api/auth/sessions/current') {
      return jsonResponse(200, { code: 0, data: { context: { standardRoleCodes: ['app_user'], permissionScope: [] } } });
    }
    throw new Error(`unexpected call: ${call.method} ${call.path}`);
  });
  const result = await resetAccountPassword(client, {
    identifier: 'operator@example.test',
    password: 'ResetPass!2026',
  });
  assert.equal(result.passwordChanged, true);
  assert.equal(result.login.verified, true);
  assert.equal(calls.some((call) => call.method === 'PATCH'), true);
});

test('role binding safety conflicts are not mistaken for idempotent repeats', async () => {
  const { client } = authenticatedClient((call) => {
    if (call.method === 'POST' && call.path === '/backend/v3/api/iam/role_bindings') {
      return jsonResponse(409, {
        code: 40901,
        reason: 'iam_role_binding_sod_violation',
        detail: 'separation of duties forbids this assignment',
      });
    }
    throw new Error(`unexpected call: ${call.method} ${call.path}`);
  });
  await assert.rejects(
    () => client.assignRole({
      user: { id: 'user-1' },
      role: { id: 'role-1', code: 'finance_approver', organizationId: '0' },
      tenantId: '100001',
    }),
    ApiError,
  );
});
