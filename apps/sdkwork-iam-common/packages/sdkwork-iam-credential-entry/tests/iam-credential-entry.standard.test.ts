import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

import { describe, expect, it, vi } from 'vitest';
import type { AuthTokenManager } from '@sdkwork/sdk-common';

import {
  initializeCredentialEntryTokenManager,
  prepareCredentialEntryTokens,
  readBootstrapAccessTokenFromProcessEnv,
  resolveAppIdFromManifest,
  resolveOrganizationIdFromManifest,
  resolveTenantIdFromManifest,
  buildBootstrapAccessTokenEnvRecord,
  createDevBootstrapAccessTokenJwt,
  inspectBootstrapAccessToken,
  mergeBootstrapAccessTokenEnv,
  wrapCredentialEntryClient,
  SDKWORK_ACCESS_TOKEN_ENV_KEY,
  SDKWORK_CREDENTIAL_ENTRY_BOOTSTRAP_ACCESS_TOKEN_GLOBAL_KEY,
} from '../src/index.ts';
import {
  mergeRepoBootstrapAccessTokenEnv,
  readRepoBootstrapAccessToken,
  resolveRepoBootstrapAccessTokenPaths,
} from '../src/node-bootstrap.mjs';
import { createSdkworkCredentialEntryBootstrapVitePlugin, createSdkworkPublicApplicationAccessTokenVitePlugin } from '../src/vite.ts';

function createFixtureRepo() {
  const repoRoot = mkdtempSync(join(tmpdir(), 'sdkwork-credential-entry-'));
  writeFileSync(join(repoRoot, 'agent.app.config.json'), JSON.stringify({
    app: { key: 'sdkwork-example-pc' },
    backend: {
      accessTokenPermissionScope: ['example.read'],
      appId: 'sdkwork-example-pc',
      organizationId: '0',
      tenantId: '100001',
    },
  }));
  return repoRoot;
}

describe('@sdkwork/iam-credential-entry', () => {
  it('reads bootstrap access token from process env', () => {
    expect(
      readBootstrapAccessTokenFromProcessEnv({
        [SDKWORK_ACCESS_TOKEN_ENV_KEY]: ' bootstrap-token ',
      }),
    ).toBe('bootstrap-token');
  });

  it('prefers the development credential-entry handoff over a process env fallback', () => {
    const host = globalThis as Record<string, unknown>;
    const previousValue = host[SDKWORK_CREDENTIAL_ENTRY_BOOTSTRAP_ACCESS_TOKEN_GLOBAL_KEY];

    host[SDKWORK_CREDENTIAL_ENTRY_BOOTSTRAP_ACCESS_TOKEN_GLOBAL_KEY] = ' injected-bootstrap-token ';
    try {
      expect(
        readBootstrapAccessTokenFromProcessEnv({
          [SDKWORK_ACCESS_TOKEN_ENV_KEY]: 'process-bootstrap-token',
        }),
      ).toBe('injected-bootstrap-token');
    } finally {
      if (previousValue === undefined) {
        delete host[SDKWORK_CREDENTIAL_ENTRY_BOOTSTRAP_ACCESS_TOKEN_GLOBAL_KEY];
      } else {
        host[SDKWORK_CREDENTIAL_ENTRY_BOOTSTRAP_ACCESS_TOKEN_GLOBAL_KEY] = previousValue;
      }
    }
  });

  it('initializes an empty token manager from the bootstrap access token', () => {
    const tokenManager = {
      hasAccessToken: vi.fn(() => false),
      setTokens: vi.fn(),
    } as unknown as AuthTokenManager;

    initializeCredentialEntryTokenManager(tokenManager, () => 'bootstrap-token');

    expect(tokenManager.setTokens).toHaveBeenCalledWith({ accessToken: 'bootstrap-token' });
  });

  it('replaces stale session credentials with the bootstrap access token', () => {
    const readBootstrapToken = vi.fn(() => 'bootstrap-token');
    const tokenManager = {
      hasAccessToken: vi.fn(() => true),
      setTokens: vi.fn(),
    } as unknown as AuthTokenManager;

    prepareCredentialEntryTokens(tokenManager, readBootstrapToken);

    expect(readBootstrapToken).toHaveBeenCalledTimes(1);
    expect(tokenManager.setTokens).toHaveBeenCalledWith({ accessToken: 'bootstrap-token' });
  });

  it('keeps token state untouched when no bootstrap access token is available', () => {
    const tokenManager = {
      setTokens: vi.fn(),
    } as unknown as AuthTokenManager;

    prepareCredentialEntryTokens(tokenManager, () => undefined);

    expect(tokenManager.setTokens).not.toHaveBeenCalled();
  });

  it('wraps credential-entry methods and prepares bootstrap tokens before invocation', async () => {
    const prepareTokens = vi.fn();
    const create = vi.fn(async (_input: unknown) => ({ code: '2000' }));
    const client = {
      auth: {
        sessions: { create },
      },
    };

    wrapCredentialEntryClient(client as never, { prepareTokens });
    await client.auth.sessions.create({ grantType: 'password' });

    expect(prepareTokens).toHaveBeenCalledTimes(1);
    expect(create).toHaveBeenCalledTimes(1);
  });

  it('resolves manifest identity for IAM runtime bootstrap', () => {
    const manifest = {
      app: { key: 'sdkwork-iam-demo', name: 'SDKWork IAM Demo', appType: 'APP_HTML' },
      backend: {
        appId: 'sdkwork-iam-demo',
        tenantId: '100001',
        organizationId: '0',
        accessTokenPermissionScope: ['iam.users.read'],
      },
    };

    expect(resolveAppIdFromManifest(manifest)).toBe('sdkwork-iam-demo');
    expect(resolveTenantIdFromManifest(manifest)).toBe('100001');
    expect(resolveOrganizationIdFromManifest(manifest)).toBe('0');
  });

  it('resolves runtime app id exclusively from backend.appId', () => {
    const manifest = {
      app: { key: 'sdkwork-example' },
      backend: { appId: 'sdkwork-example-pc', tenantId: '100001', organizationId: '0' },
    };

    expect(resolveAppIdFromManifest(manifest)).toBe('sdkwork-example-pc');
    const token = createDevBootstrapAccessTokenJwt({ manifest });
    const payload = JSON.parse(Buffer.from(token.split('.')[1], 'base64url').toString('utf8'));
    expect(payload.app_id).toBe('sdkwork-example-pc');
  });

  it('rejects credential-entry manifests without backend.appId', () => {
    expect(() => resolveAppIdFromManifest({
      app: { key: 'sdkwork-example-pc' },
      backend: { tenantId: '100001', organizationId: '0' },
    })).toThrow(/backend\.appId is required/u);
    expect(() => createDevBootstrapAccessTokenJwt({
      manifest: {
        app: { key: 'sdkwork-example-pc' },
        backend: { tenantId: '100001', organizationId: '0' },
      },
    })).toThrow(/backend\.appId is required/u);
  });

  it('rejects appId overrides that contradict the selected surface manifest', () => {
    expect(() => createDevBootstrapAccessTokenJwt({
      appId: 'sdkwork-example-h5',
      manifest: {
        app: { key: 'sdkwork-example-pc' },
        backend: {
          appId: 'sdkwork-example-pc',
          tenantId: '100001',
          organizationId: '0',
        },
      },
    })).toThrow(/does not match manifest backend\.appId/u);
  });

  it('creates dev bootstrap access token JWT from manifest identity', () => {
    const token = createDevBootstrapAccessTokenJwt({
      manifest: {
        app: { key: 'sdkwork-im-pc' },
        backend: { appId: 'sdkwork-im-pc', tenantId: '100001', organizationId: '0' },
      },
    });

    expect(token.split('.')).toHaveLength(3);
    const payload = JSON.parse(Buffer.from(token.split('.')[1], 'base64url').toString('utf8'));
    expect(payload.token_type).toBe('access');
    expect(payload.token_kind).toBeUndefined();
    expect(mergeBootstrapAccessTokenEnv({}, {
      manifest: {
        app: { key: 'sdkwork-im-pc' },
        backend: { appId: 'sdkwork-im-pc', tenantId: '100001', organizationId: '0' },
      },
    }).SDKWORK_ACCESS_TOKEN).toBe(token);
  });

  it('reuses a valid configured token and regenerates only an expired or foreign one', () => {
    const manifest = {
      app: { key: 'sdkwork-example-pc' },
      backend: { appId: 'sdkwork-example-pc', tenantId: '100001', organizationId: '0' },
    };
    const token = createDevBootstrapAccessTokenJwt({ manifest });
    expect(buildBootstrapAccessTokenEnvRecord(token, {
      environment: 'development',
      manifest,
    })[SDKWORK_ACCESS_TOKEN_ENV_KEY]).toBe(token);

    const expired = [
      Buffer.from(JSON.stringify({ alg: 'none', typ: 'JWT' })).toString('base64url'),
      Buffer.from(JSON.stringify({
        app_id: 'sdkwork-example-pc',
        environment: 'development',
        exp: Math.floor(Date.now() / 1000) - 10,
        token_version: 1,
      })).toString('base64url'),
      'signature',
    ].join('.');
    expect(inspectBootstrapAccessToken(expired, {
      environment: 'development',
      manifest,
    }).reason).toBe('expired');
    expect(buildBootstrapAccessTokenEnvRecord(expired, {
      environment: 'development',
      manifest,
    })[SDKWORK_ACCESS_TOKEN_ENV_KEY]).not.toBe(expired);

    expect(inspectBootstrapAccessToken(token, {
      environment: 'test',
      manifest,
    }).reusable).toBe(false);
  });

  it('treats the app_id claim as opaque and keeps tenant identity as the isolation', () => {
    const manifest = {
      app: { key: 'sdkwork-example-pc' },
      backend: { appId: 'sdkwork-example-pc', tenantId: '100001', organizationId: '0' },
    };
    // The IAM backend issues credentials carrying the registration-assigned
    // runtime application id, which is never the manifest key; a mismatch
    // cannot prove the token belongs to another application, so reuse must not
    // reject on it. Tenant and organization claims keep that isolation.
    const runtimeIssued = [
      Buffer.from(JSON.stringify({ alg: 'HS256', kid: '100001:local-hs256:primary', typ: 'JWT' })).toString('base64url'),
      Buffer.from(JSON.stringify({
        app_id: 'app_01a18b4f-6f61-7ff1-b86c-75b54995883f',
        aud: 'app_01a18b4f-6f61-7ff1-b86c-75b54995883f',
        environment: 'production',
        exp: Math.floor(Date.now() / 1000) + 3600,
        iss: 'sdkwork-iam-local',
        organization_id: '0',
        tenant_id: '100001',
        token_type: 'access',
        token_version: 1,
      })).toString('base64url'),
      Buffer.from('signature-bytes').toString('base64url'),
    ].join('.');
    expect(inspectBootstrapAccessToken(runtimeIssued, {
      environment: 'production',
      manifest,
    })).toMatchObject({ reusable: true, reason: 'ok' });

    const foreignTenant = [
      Buffer.from(JSON.stringify({ alg: 'HS256', typ: 'JWT' })).toString('base64url'),
      Buffer.from(JSON.stringify({
        app_id: 'app_01a18b4f-6f61-7ff1-b86c-75b54995883f',
        environment: 'production',
        exp: Math.floor(Date.now() / 1000) + 3600,
        iss: 'sdkwork-iam-local',
        organization_id: '0',
        tenant_id: '100002',
        token_type: 'access',
        token_version: 1,
      })).toString('base64url'),
      Buffer.from('signature-bytes').toString('base64url'),
    ].join('.');
    expect(inspectBootstrapAccessToken(foreignTenant, {
      environment: 'production',
      manifest,
    })).toMatchObject({ reusable: false, reason: 'tenant-mismatch' });
  });

  it('persists one environment-scoped credential bundle and reuses it on the next start', () => {
    const repoRoot = createFixtureRepo();
    const home = mkdtempSync(join(tmpdir(), 'sdkwork-credential-home-'));
    try {
      const manifestPath = join(repoRoot, 'agent.app.config.json');
      const first = mergeRepoBootstrapAccessTokenEnv({
        repoRoot,
        env: {},
        environment: 'development',
        manifestPath,
        homeDir: home,
      });
      const { bundlePath, legacyPath } = resolveRepoBootstrapAccessTokenPaths(
        repoRoot,
        'development',
        'standalone',
        { homeDir: home },
      );
      expect(bundlePath.replace(/\\/gu, '/')).toContain('/.sdkwork/example-pc/credentials/standalone.development.json');
      const firstContents = readFileSync(bundlePath, 'utf8');
      expect(JSON.parse(firstContents)).toMatchObject({
        environment: 'development',
        deploymentProfile: 'standalone',
      });
      // No repository file is created: the store is outside every checkout.
      expect(existsSync(legacyPath)).toBe(false);
      expect(readRepoBootstrapAccessToken(repoRoot, 'test', {
        environment: 'test',
        allowTestTokenGeneration: true,
        homeDir: home,
      })).toBeUndefined();

      const second = mergeRepoBootstrapAccessTokenEnv({
        repoRoot,
        env: {},
        environment: 'development',
        manifestPath,
        homeDir: home,
      });
      expect(second[SDKWORK_ACCESS_TOKEN_ENV_KEY]).toBe(first[SDKWORK_ACCESS_TOKEN_ENV_KEY]);
      expect(readFileSync(bundlePath, 'utf8')).toBe(firstContents);
    } finally {
      rmSync(repoRoot, { recursive: true, force: true });
      rmSync(home, { recursive: true, force: true });
    }
  });

  it('injects a safely serialized development token through the canonical Vite handoff', () => {
    const plugin = createSdkworkCredentialEntryBootstrapVitePlugin({
      accessToken: 'token</script>&value',
      environment: 'development',
    });
    const transformed = plugin?.transformIndexHtml.handler('<html></html>');
    const script = transformed?.tags[0]?.children ?? '';

    expect(plugin?.apply).toBe('serve');
    expect(script).toContain(SDKWORK_CREDENTIAL_ENTRY_BOOTSTRAP_ACCESS_TOKEN_GLOBAL_KEY);
    expect(script).toContain('token\\u003c/script\\u003e\\u0026value');
    expect(script).not.toContain('</script>');
  });

  it('does not inject test tokens without explicit test opt-in', () => {
    expect(createSdkworkCredentialEntryBootstrapVitePlugin({
      accessToken: 'test-token',
      environment: 'test',
    })).toBeUndefined();
    expect(createSdkworkCredentialEntryBootstrapVitePlugin({
      accessToken: 'test-token',
      environment: 'test',
      allowTestInjection: true,
    })).toBeDefined();
  });

  for (const environment of ['staging', 'production'] as const) {
    it(`never injects bootstrap credentials into ${environment} HTML`, () => {
      expect(createSdkworkCredentialEntryBootstrapVitePlugin({
        accessToken: `${environment}-secret-token`,
        environment,
      })).toBeUndefined();
    });
  }

  it('emits the committed public application token as a same-origin external script for production builds', () => {
    const token = createPublicApplicationToken({ environment: 'production' });
    const plugin = createSdkworkPublicApplicationAccessTokenVitePlugin({
      accessToken: token,
      applicationId: 'sdkwork-example-pc',
      environment: 'production',
      profileId: 'cloud.production',
    });
    const emitted: Array<{ type: string; fileName: string; source: string }> = [];

    plugin.generateBundle.call({
      emitFile: (file) => {
        emitted.push(file);
        return file.fileName;
      },
    });

    expect(plugin.name).toBe('sdkwork-iam-public-application-access-token');
    expect('apply' in plugin).toBe(false);
    expect(emitted).toHaveLength(1);
    expect(emitted[0]?.fileName).toMatch(/^credential-entry-bootstrap-[0-9a-f]{12}\.js$/u);
    expect(emitted[0]?.source).toContain(SDKWORK_CREDENTIAL_ENTRY_BOOTSTRAP_ACCESS_TOKEN_GLOBAL_KEY);
    expect(emitted[0]?.source).toContain(token);

    const tag = plugin.transformIndexHtml.handler('<html></html>').tags[0];
    expect(tag?.attrs.src).toBe(`/${emitted[0]?.fileName}`);
    expect(tag).not.toHaveProperty('children');
  });

  it('serves the same bootstrap script from the dev server as an external asset', () => {
    const token = createPublicApplicationToken({ environment: 'production' });
    const plugin = createSdkworkPublicApplicationAccessTokenVitePlugin({
      accessToken: token,
      environment: 'production',
    });
    const emitted: Array<{ fileName: string; source: string }> = [];
    plugin.generateBundle.call({ emitFile: (file) => { emitted.push(file); return file.fileName; } });
    const assetUrl = `/${emitted[0]?.fileName}`;

    let handler: ((request: { url?: string }, response: {
      setHeader: (name: string, value: string) => void;
      end: (body: string) => void;
    }, next: () => void) => void) | undefined;
    plugin.configureServer({
      middlewares: {
        use: (candidate) => { handler = candidate; },
      },
    });

    let served = '';
    const headers: Record<string, string> = {};
    let nextCalled = false;
    handler?.(
      { url: `${assetUrl}?v=1` },
      { setHeader: (name, value) => { headers[name] = value; }, end: (body) => { served = body; } },
      () => { nextCalled = true; },
    );
    expect(nextCalled).toBe(false);
    expect(headers['Content-Type']).toContain('javascript');
    expect(served).toBe(emitted[0]?.source);

    handler?.({ url: '/other.js' }, { setHeader: () => {}, end: () => {} }, () => { nextCalled = true; });
    expect(nextCalled).toBe(true);
  });

  it.each(['test', 'staging', 'demo', 'production'] as const)(
    'fails closed instead of shipping %s H5/PC HTML without the public application token',
    (environment) => {
      const previousAccessToken = process.env.SDKWORK_ACCESS_TOKEN;
      delete process.env.SDKWORK_ACCESS_TOKEN;
      try {
        expect(() => createSdkworkPublicApplicationAccessTokenVitePlugin({
          accessToken: '',
          environment,
        })).toThrow(/public application access token is missing/u);
      } finally {
        if (previousAccessToken === undefined) {
          delete process.env.SDKWORK_ACCESS_TOKEN;
        } else {
          process.env.SDKWORK_ACCESS_TOKEN = previousAccessToken;
        }
      }
    },
  );

  it('rejects a private operator or session credential in a production artifact', () => {
    const signedSessionToken = [
      Buffer.from(JSON.stringify({ alg: 'HS256', typ: 'JWT' })).toString('base64url'),
      Buffer.from(JSON.stringify({
        app_id: 'sdkwork-example-pc',
        environment: 'production',
        token_class: 'session',
        token_type: 'access',
      })).toString('base64url'),
      'signed',
    ].join('.');

    expect(() => createSdkworkPublicApplicationAccessTokenVitePlugin({
      accessToken: signedSessionToken,
      environment: 'production',
    })).toThrow(/never be embedded in a browser artifact/u);
  });

  it('rejects a public token minted for another lifecycle or application', () => {
    expect(() => createSdkworkPublicApplicationAccessTokenVitePlugin({
      accessToken: createPublicApplicationToken({ environment: 'test' }),
      environment: 'production',
    })).toThrow(/declares environment "test"/u);
    expect(() => createSdkworkPublicApplicationAccessTokenVitePlugin({
      accessToken: createPublicApplicationToken({ environment: 'production', app_id: 'another-app' }),
      applicationId: 'sdkwork-example-pc',
      environment: 'production',
    })).toThrow(/does not match this application/u);
  });
});

function createPublicApplicationToken(overrides: Record<string, unknown> = {}): string {
  const encode = (value: Record<string, unknown>): string =>
    Buffer.from(JSON.stringify(value)).toString('base64url');
  const header = { alg: 'none', kid: 'public-app-token', typ: 'JWT' };
  const payload = {
    app_id: 'sdkwork-example-pc',
    environment: 'production',
    exp: 4102444800,
    token_class: 'application',
    token_type: 'access',
    ...overrides,
  };
  return `${encode(header)}.${encode(payload)}.public`;
}
