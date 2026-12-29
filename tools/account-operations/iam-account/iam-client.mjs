/**
 * Minimal IAM HTTP client used by the server-side `iam-account` command.
 *
 * Authority: `sdkwork-specs/IAM_ACCOUNT_OPERATIONS_SPEC.md` §1, §2, §4, §5.
 *
 * The command uses the published IAM app-api and backend-api authorities only:
 * no raw SQL, no database topology, and no direct database connection. All
 * secrets stay in request bodies or headers; request bodies are never echoed
 * in errors.
 */

import { createHash } from 'node:crypto';

export const IAM_ACCESS_CREDENTIALS_PATH = '/backend/v3/api/iam/access_credentials';
export const IAM_SESSION_LOGIN_PATH = '/app/v3/api/auth/sessions';
export const IAM_USERS_PATH = '/backend/v3/api/iam/users';
export const IAM_ROLES_PATH = '/backend/v3/api/iam/roles';
export const IAM_ROLE_BINDINGS_PATH = '/backend/v3/api/iam/role_bindings';
export const IAM_ORGANIZATION_MEMBERSHIPS_PATH = '/backend/v3/api/iam/organization_memberships';

export class IamApiError extends Error {
  constructor(message, options = {}) {
    super(message);
    this.name = 'IamApiError';
    this.status = options.status ?? 0;
    this.code = options.code ?? '';
    this.detail = options.detail ?? '';
    this.path = options.path ?? '';
    this.retryable = Boolean(options.retryable);
  }
}

function trim(value) {
  return String(value ?? '').trim();
}

/**
 * Normalize an IAM base URL to its origin or deployment prefix.
 * Strips a trailing `/backend/v3/api`, `/app/v3/api`, or slash so route paths
 * can be appended consistently.
 * @param {string} baseUrl
 * @returns {string}
 */
export function resolveIamOrigin(baseUrl) {
  const raw = trim(baseUrl);
  if (!raw) {
    throw new IamApiError('IAM base URL is required.', { code: 'IAM_PROFILE_INVALID' });
  }
  let parsed;
  try {
    parsed = new URL(raw);
  } catch {
    throw new IamApiError(`IAM base URL "${raw}" is not a valid URL.`, {
      code: 'IAM_PROFILE_INVALID',
    });
  }
  let pathname = parsed.pathname.replace(/\/+$/u, '');
  for (const suffix of ['/backend/v3/api', '/app/v3/api']) {
    if (pathname.endsWith(suffix)) {
      pathname = pathname.slice(0, -suffix.length);
      break;
    }
  }
  const origin = `${parsed.protocol}//${parsed.host}`;
  return pathname && pathname !== '/' ? `${origin}${pathname}` : origin;
}

function sha256Hex(value) {
  return createHash('sha256').update(Buffer.from(String(value), 'utf8')).digest('hex');
}

function retryAfterMs(rawValue) {
  const value = trim(rawValue);
  if (!value) return 0;
  if (/^[0-9]+$/u.test(value)) return Number(value) * 1000;
  const timestamp = Date.parse(value);
  return Number.isFinite(timestamp) ? Math.max(0, timestamp - Date.now()) : 0;
}

function problemCode(payload) {
  if (!payload || typeof payload !== 'object') return '';
  const value = payload.code;
  return value === undefined || value === null ? '' : String(value);
}

function problemDetail(payload) {
  if (!payload || typeof payload !== 'object') return '';
  for (const key of ['detail', 'title', 'message']) {
    const value = trim(payload[key]);
    if (value) return value.slice(0, 500);
  }
  return '';
}

function unwrapSingle(payload) {
  const data = payload && typeof payload === 'object' && 'data' in payload
    ? payload.data
    : payload;
  if (data && typeof data === 'object' && !Array.isArray(data) && 'item' in data) {
    return data.item ?? data;
  }
  return data;
}

function unwrapPage(payload) {
  const data = payload && typeof payload === 'object' && 'data' in payload
    ? payload.data
    : payload;
  if (Array.isArray(data)) return { items: data, pageInfo: null };
  if (!data || typeof data !== 'object') return { items: [], pageInfo: null };
  const items = Array.isArray(data.items)
    ? data.items
    : Array.isArray(data.list)
      ? data.list
      : [];
  return { items, pageInfo: data.pageInfo ?? null };
}

export function createIamClient(options = {}) {
  const origin = resolveIamOrigin(options.iamBaseUrl);
  const fetchImpl = options.fetchImpl ?? globalThis.fetch.bind(globalThis);
  const sleep = options.sleep
    ?? ((ms) => new Promise((resolve) => setTimeout(resolve, ms)));
  const timeoutMs = Number(options.timeoutMs) > 0 ? Number(options.timeoutMs) : 10_000;
  const maxAttempts = Number(options.maxAttempts) > 0 ? Number(options.maxAttempts) : 4;
  const retryDelayMs = Number(options.retryDelayMs) >= 0 ? Number(options.retryDelayMs) : 500;
  const requests = [];

  async function request(method, routePath, config = {}) {
    const url = `${origin}${routePath}`;
    const headers = {
      accept: 'application/json',
      ...(config.headers ?? {}),
    };
    let serialized;
    if (config.body !== undefined) {
      serialized = JSON.stringify(config.body);
      headers['content-type'] = 'application/json';
      headers['x-content-sha256'] = sha256Hex(serialized);
    }
    for (let attempt = 1; ; attempt += 1) {
      const signal = typeof AbortSignal !== 'undefined'
        && typeof AbortSignal.timeout === 'function'
        ? AbortSignal.timeout(timeoutMs)
        : undefined;
      let response;
      try {
        response = await fetchImpl(url, {
          method,
          headers,
          ...(serialized !== undefined ? { body: serialized } : {}),
          ...(signal ? { signal } : {}),
        });
      } catch (error) {
        if (attempt < maxAttempts) {
          await sleep(Math.min(retryDelayMs * attempt, 5_000));
          continue;
        }
        throw new IamApiError(
          `${method} ${routePath} is unreachable at ${origin}: `
            + `${error instanceof Error ? error.message : String(error)}`,
          { path: routePath, retryable: true },
        );
      }
      requests.push({ method, path: routePath, status: response.status, attempt });
      const text = await response.text().catch(() => '');
      let payload = {};
      if (text.trim()) {
        try {
          payload = JSON.parse(text);
        } catch {
          throw new IamApiError(
            `${method} ${routePath} answered HTTP ${response.status} with a non-JSON body.`,
            { status: response.status, path: routePath },
          );
        }
      }
      if (response.ok) return payload;
      const retryable = response.status === 429 || response.status >= 500;
      if (retryable && attempt < maxAttempts) {
        const announced = retryAfterMs(response.headers?.get?.('retry-after'));
        const backoff = Math.min(retryDelayMs * (2 ** (attempt - 1)), 10_000);
        await sleep(Math.min(Math.max(announced, backoff), 10_000));
        continue;
      }
      const detail = problemDetail(payload);
      const code = problemCode(payload);
      throw new IamApiError(
        `${method} ${routePath} was rejected with HTTP ${response.status}`
          + `${code ? ` (code ${code})` : ''}${detail ? `: ${detail}` : ''}`,
        {
          status: response.status,
          code,
          detail,
          path: routePath,
          retryable,
        },
      );
    }
  }

  function authHeaders(session) {
    return {
      authorization: `Bearer ${session.authToken}`,
      'access-token': session.accessToken,
    };
  }

  async function listAll(routePath, query, session) {
    const items = [];
    const pageSize = 200;
    for (let page = 1; page <= 50; page += 1) {
      const params = new URLSearchParams({
        page_size: String(pageSize),
        page: String(page),
        ...Object.fromEntries(
          Object.entries(query ?? {})
            .filter(([, value]) => value !== undefined && value !== null && trim(value) !== '')
            .map(([key, value]) => [key, trim(value)]),
        ),
      });
      const payload = await request('GET', `${routePath}?${params.toString()}`, {
        headers: authHeaders(session),
      });
      const { items: pageItems, pageInfo } = unwrapPage(payload);
      items.push(...pageItems);
      const total = Number(pageInfo?.total ?? pageInfo?.totalItems ?? NaN);
      if (pageItems.length < pageSize) break;
      if (Number.isFinite(total) && items.length >= total) break;
    }
    return items;
  }

  return {
    origin,
    requests,

    /**
     * Mint the deploy application credential that app-api credential-entry
     * routes require as `Access-Token`.
     */
    async mintDeployCredential({ appId, tenantId, organizationId, username, password }) {
      const payload = await request('POST', IAM_ACCESS_CREDENTIALS_PATH, {
        body: {
          appId: trim(appId) || 'sdkwork-iam',
          tenantId: trim(tenantId) || '100001',
          organizationId: trim(organizationId) || '0',
          username: trim(username),
          password,
        },
      });
      const data = unwrapSingle(payload) ?? {};
      const accessToken = trim(data.accessToken ?? data.access_token ?? data.accessCredential);
      const authToken = trim(data.authToken ?? data.auth_token);
      if (!accessToken || !authToken) {
        throw new IamApiError(
          `${IAM_ACCESS_CREDENTIALS_PATH} returned no accessToken/authToken pair.`,
          { path: IAM_ACCESS_CREDENTIALS_PATH },
        );
      }
      return { accessToken, authToken };
    },

    /**
     * Authenticate a real IAM session through credential-entry bootstrap.
     */
    async login({ accessToken, username, password, deviceId }) {
      const payload = await request('POST', IAM_SESSION_LOGIN_PATH, {
        headers: { 'access-token': accessToken },
        body: {
          grantType: 'password',
          username: trim(username),
          password,
          deviceId: trim(deviceId) || 'sdkwork-iam-account',
        },
      });
      const data = unwrapSingle(payload) ?? {};
      const sessionAccessToken = trim(data.accessToken ?? data.access_token);
      const authToken = trim(data.authToken ?? data.auth_token);
      if (!sessionAccessToken || !authToken) {
        throw new IamApiError(
          `${IAM_SESSION_LOGIN_PATH} returned no session accessToken/authToken pair.`,
          { path: IAM_SESSION_LOGIN_PATH },
        );
      }
      return {
        accessToken: sessionAccessToken,
        authToken,
        sessionId: trim(data.sessionId ?? data.session_id),
        user: data.user ?? null,
        context: data.context ?? data.sessionContext ?? {},
      };
    },

    async listUsers(session, { query, status } = {}) {
      return listAll(IAM_USERS_PATH, { q: query, status }, session);
    },

    async createUser(session, body) {
      const payload = await request('POST', IAM_USERS_PATH, {
        headers: authHeaders(session),
        body,
      });
      return unwrapSingle(payload);
    },

    async updateUser(session, userId, body) {
      const payload = await request('PATCH', `${IAM_USERS_PATH}/${encodeURIComponent(userId)}`, {
        headers: authHeaders(session),
        body,
      });
      return unwrapSingle(payload);
    },

    async listRoles(session) {
      return listAll(IAM_ROLES_PATH, { organization_scope: 'system' }, session);
    },

    async listOrganizationMemberships(session, { organizationId, userId }) {
      return listAll(
        IAM_ORGANIZATION_MEMBERSHIPS_PATH,
        { organization_id: organizationId, user_id: userId },
        session,
      );
    },

    async createOrganizationMembership(session, body) {
      const payload = await request('POST', IAM_ORGANIZATION_MEMBERSHIPS_PATH, {
        headers: authHeaders(session),
        body,
      });
      return unwrapSingle(payload);
    },

    async listRoleBindings(session, { query } = {}) {
      return listAll(IAM_ROLE_BINDINGS_PATH, { q: query }, session);
    },

    async createRoleBinding(session, body) {
      const payload = await request('POST', IAM_ROLE_BINDINGS_PATH, {
        headers: authHeaders(session),
        body,
      });
      return unwrapSingle(payload);
    },
  };
}
