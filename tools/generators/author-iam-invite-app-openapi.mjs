// One-off authoring tool: inserts the IAM App API invite operations into the
// authored OpenAPI authority, wrapped in the documented SDKWork envelope.
//
// The file is edited as *text*, not re-serialized, so a review of the contract
// shows only the inserted operations. The script is idempotent: it removes any
// previously inserted invite members and their schemas before re-inserting them.
import { readFileSync, writeFileSync } from 'node:fs';

const PATH = 'apis/app-api/iam/sdkwork-iam-app-api.openapi.yaml';
const ENVELOPE = '#/components/schemas/SdkWorkApiResponse';

const problemResponses = (codes) => {
  const map = {};
  for (const code of codes) {
    map[String(code)] = {
      description: {
        400: 'Bad request',
        401: 'Unauthorized',
        403: 'Forbidden',
        404: 'Not found',
        409: 'Conflict',
        429: 'Too many requests',
        500: 'Internal server error',
        503: 'Service unavailable',
      }[code],
      content: {
        'application/problem+json': {
          schema: { $ref: '#/components/schemas/ProblemDetail' },
        },
      },
    };
  }
  return map;
};

const okJson = (schemaRef, status = 200) => ({
  [String(status)]: {
    description: status === 201 ? 'Created' : 'Success',
    content: { 'application/json': { schema: { $ref: schemaRef } } },
  },
});

const common = {
  'x-sdkwork-owner': 'sdkwork-iam',
  'x-sdkwork-api-authority': 'sdkwork-iam-app-api',
  'x-sdkwork-domain': 'iam',
  'x-sdkwork-request-context': 'WebRequestContext',
  'x-sdkwork-api-surface': 'app-api',
  'x-sdkwork-server-request-id': true,
};

const entrySecurity = {
  security: [{ AccessToken: [] }],
  'x-sdkwork-auth-mode': 'credential-entry-bootstrap',
  'x-sdkwork-forbid-credential-headers': true,
};
const sessionSecurity = {
  security: [{ Authorization: [], AccessToken: [] }],
  'x-sdkwork-auth-mode': 'dual-token',
};

const listParams = [
  {
    name: 'page',
    in: 'query',
    required: false,
    schema: { type: 'integer', minimum: 1, default: 1 },
  },
  {
    name: 'page_size',
    in: 'query',
    required: false,
    schema: { type: 'integer', minimum: 1, maximum: 200, default: 20 },
  },
];

const paths = {
  '/app/v3/api/iam/invite/policy': {
    get: {
      tags: ['iam'],
      summary: 'Invite policy retrieve.',
      description:
        'Resolves the invite program policy for the caller tenant so a registration or login form knows whether it must ask for an invite code.',
      operationId: 'invite.policy.retrieve',
      parameters: [],
      responses: {
        ...okJson('#/components/schemas/IamInvitePolicyResponse'),
        ...problemResponses([400, 401, 403, 503]),
      },
      ...entrySecurity,
      ...common,
      'x-sdkwork-resource': 'invite',
    },
  },
  '/app/v3/api/iam/invites/validate': {
    post: {
      tags: ['iam'],
      summary: 'Invites validate create.',
      description:
        'Validates an invite code without binding the caller. Safe to call while the visitor is still filling the registration form: a rejected code is reported as data (valid=false plus a stable reason), not as an error.',
      operationId: 'invites.validate.create',
      parameters: [],
      requestBody: {
        required: true,
        content: {
          'application/json': {
            schema: { $ref: '#/components/schemas/IamInviteValidateRequest' },
          },
        },
      },
      responses: {
        ...okJson('#/components/schemas/IamInviteValidateResponse', 201),
        ...problemResponses([400, 401, 403, 429, 503]),
      },
      ...entrySecurity,
      ...common,
      'x-sdkwork-resource': 'invites',
    },
  },
  '/app/v3/api/iam/invites/me': {
    get: {
      tags: ['iam'],
      summary: 'Invites me retrieve.',
      description:
        'Returns the caller personal invite code, minting one on demand when self-service codes are enabled.',
      operationId: 'invites.me.retrieve',
      parameters: [],
      responses: {
        ...okJson('#/components/schemas/IamMyInviteCodeResponse'),
        ...problemResponses([400, 401, 403, 409, 429, 503]),
      },
      ...sessionSecurity,
      ...common,
      'x-sdkwork-resource': 'invites',
    },
  },
  '/app/v3/api/iam/invites/claim': {
    post: {
      tags: ['iam'],
      summary: 'Invites claim create.',
      description:
        'Binds the caller to the inviter who owns the supplied code and records the rewards it earns. Idempotent for the same inviter; a different inviter is rejected.',
      operationId: 'invites.claim.create',
      parameters: [],
      requestBody: {
        required: true,
        content: {
          'application/json': {
            schema: { $ref: '#/components/schemas/IamInviteClaimRequest' },
          },
        },
      },
      responses: {
        ...okJson('#/components/schemas/IamInviteClaimResponse', 201),
        ...problemResponses([400, 401, 403, 404, 409, 429, 503]),
      },
      ...sessionSecurity,
      ...common,
      'x-sdkwork-resource': 'invites',
    },
  },
  '/app/v3/api/iam/invites/statistics': {
    get: {
      tags: ['iam'],
      summary: 'Invites statistics retrieve.',
      description: 'Aggregated invitation and reward counters for the caller as inviter.',
      operationId: 'invites.statistics.retrieve',
      parameters: [],
      responses: {
        ...okJson('#/components/schemas/IamInviterStatisticsResponse'),
        ...problemResponses([400, 401, 403, 503]),
      },
      ...sessionSecurity,
      ...common,
      'x-sdkwork-resource': 'invites',
    },
  },
  '/app/v3/api/iam/invites/records': {
    get: {
      tags: ['iam'],
      summary: 'Invites records list.',
      description: 'Returns a page of users the caller successfully invited, newest first.',
      operationId: 'invites.records.list',
      parameters: listParams,
      responses: {
        ...okJson('#/components/schemas/IamInviteRecordListResponse'),
        ...problemResponses([400, 401, 403, 429, 503]),
      },
      ...sessionSecurity,
      ...common,
      'x-sdkwork-resource': 'invites',
    },
  },
  '/app/v3/api/iam/invites/rewards': {
    get: {
      tags: ['iam'],
      summary: 'Invites rewards list.',
      description: 'Returns a page of reward grants credited to the caller, newest first.',
      operationId: 'invites.rewards.list',
      parameters: listParams,
      responses: {
        ...okJson('#/components/schemas/IamInviteRewardListResponse'),
        ...problemResponses([400, 401, 403, 429, 503]),
      },
      ...sessionSecurity,
      ...common,
      'x-sdkwork-resource': 'invites',
    },
  },
};

/** Single-resource envelope (`data.item`). */
const itemEnvelope = (itemRef, description) => ({
  allOf: [
    { $ref: ENVELOPE },
    {
      type: 'object',
      required: ['data'],
      properties: {
        data: {
          type: 'object',
          additionalProperties: false,
          required: ['item'],
          properties: { item: { $ref: itemRef } },
        },
      },
    },
  ],
  ...(description ? { description } : {}),
});

/** List envelope (`data.items` + `data.pageInfo`). */
const listEnvelope = (itemRef) => ({
  allOf: [
    { $ref: ENVELOPE },
    {
      type: 'object',
      required: ['data'],
      properties: {
        data: {
          type: 'object',
          additionalProperties: false,
          required: ['items', 'pageInfo'],
          properties: {
            items: { type: 'array', items: { $ref: itemRef } },
            pageInfo: { $ref: '#/components/schemas/PageInfo' },
          },
        },
      },
    },
  ],
});

const schemas = {
  IamInvitePolicy: {
    type: 'object',
    additionalProperties: false,
    required: ['enabled', 'codeRequired', 'selfServiceCodes', 'rewardsEnabled'],
    properties: {
      enabled: {
        type: 'boolean',
        description: 'Whether the invite program is enabled for this tenant.',
      },
      codeRequired: {
        type: 'boolean',
        description: 'Whether the registration surface requires an invite code right now.',
      },
      selfServiceCodes: {
        type: 'boolean',
        description: 'Whether a signed-in user may mint a personal invite code.',
      },
      rewardsEnabled: {
        type: 'boolean',
        description: 'Whether accepted invitations earn rewards.',
      },
    },
  },
  IamInvitePolicyResponse: itemEnvelope('#/components/schemas/IamInvitePolicy'),
  IamInviteValidateRequest: {
    type: 'object',
    additionalProperties: false,
    required: ['inviteCode'],
    properties: {
      inviteCode: {
        type: 'string',
        minLength: 1,
        maxLength: 64,
        description: 'Invite code as entered; grouping separators and case are tolerated.',
      },
    },
  },
  IamInviteValidation: {
    type: 'object',
    additionalProperties: false,
    required: ['valid', 'normalizedCode', 'reason'],
    properties: {
      valid: {
        type: 'boolean',
        description: 'Whether the code may be accepted right now.',
      },
      normalizedCode: {
        type: 'string',
        description: 'Canonical upper-case form to display back to the user; empty when unusable.',
      },
      reason: {
        type: 'string',
        description:
          'Stable rejection token such as invite_code_not_found or invite_usage_limit_reached; empty when valid.',
      },
      remainingUses: {
        type: ['integer', 'null'],
        description: 'Remaining acceptances; null when unlimited.',
      },
      campaignId: {
        type: ['string', 'null'],
        description: 'Campaign the code was issued under, when any.',
      },
    },
  },
  IamInviteValidateResponse: itemEnvelope('#/components/schemas/IamInviteValidation'),
  IamMyInviteCode: {
    type: 'object',
    additionalProperties: false,
    required: ['inviteCode', 'status', 'maxUses', 'usedCount'],
    properties: {
      inviteCode: { type: 'string', description: 'Canonical invite code owned by the caller.' },
      status: { type: 'string', enum: ['active', 'disabled', 'revoked'] },
      maxUses: { type: 'integer', description: 'Maximum acceptances; 0 means unlimited.' },
      usedCount: { type: 'integer', description: 'Successful acceptances so far.' },
      remainingUses: {
        type: ['integer', 'null'],
        description: 'Remaining acceptances; null when unlimited.',
      },
      expiresAt: {
        type: ['string', 'null'],
        format: 'date-time',
        description: 'Instant after which the code is unusable.',
      },
    },
  },
  IamMyInviteCodeResponse: itemEnvelope('#/components/schemas/IamMyInviteCode'),
  IamInviteClaimRequest: {
    type: 'object',
    additionalProperties: false,
    required: ['inviteCode'],
    properties: {
      inviteCode: {
        type: 'string',
        minLength: 1,
        maxLength: 64,
        description: 'Invite code to bind to the signed-in caller.',
      },
    },
  },
  IamInviteRewardSummary: {
    type: 'object',
    additionalProperties: false,
    required: ['grantId', 'rewardType', 'amount', 'target', 'status'],
    properties: {
      grantId: { type: 'string', description: 'Opaque reward grant id.' },
      rewardType: {
        type: 'string',
        description: 'points, cash, credit, coupon, membership, or a product-defined token.',
      },
      amount: {
        type: 'string',
        description: 'Decimal amount in the smallest unit of the reward type.',
      },
      target: { type: 'string', enum: ['inviter', 'invitee', 'both'] },
      status: {
        type: 'string',
        enum: ['pending', 'processing', 'settled', 'held', 'failed', 'reversed'],
      },
    },
  },
  IamInviteClaimResult: {
    type: 'object',
    additionalProperties: false,
    required: ['bound', 'alreadyBound', 'grants'],
    properties: {
      bound: { type: 'boolean', description: 'Whether the caller is bound to an inviter.' },
      alreadyBound: {
        type: 'boolean',
        description:
          'Whether an equivalent binding already existed and this call was a no-op retry.',
      },
      grants: {
        type: 'array',
        items: { $ref: '#/components/schemas/IamInviteRewardSummary' },
      },
    },
  },
  IamInviteClaimResponse: itemEnvelope('#/components/schemas/IamInviteClaimResult'),
  IamInviterStatistics: {
    type: 'object',
    additionalProperties: false,
    required: ['invitedCount', 'grantCount', 'settledGrantCount'],
    properties: {
      invitedCount: { type: 'integer', description: 'Users successfully invited.' },
      grantCount: { type: 'integer', description: 'Reward grants recorded for the caller.' },
      settledGrantCount: { type: 'integer', description: 'Reward grants already settled.' },
    },
  },
  IamInviterStatisticsResponse: itemEnvelope('#/components/schemas/IamInviterStatistics'),
  IamInviteRecord: {
    type: 'object',
    additionalProperties: false,
    required: ['bindingId', 'inviteeUserId', 'channel', 'status', 'boundAt'],
    properties: {
      bindingId: { type: 'string', description: 'Opaque binding id.' },
      inviteeUserId: { type: 'string', description: 'Invited user id.' },
      channel: {
        type: 'string',
        enum: ['pc', 'h5', 'mini_program', 'manual', 'oauth', 'unknown'],
      },
      status: { type: 'string', enum: ['bound', 'suspended', 'revoked'] },
      boundAt: { type: 'string', format: 'date-time' },
    },
  },
  IamInviteRecordListResponse: listEnvelope('#/components/schemas/IamInviteRecord'),
  IamInviteRewardItem: {
    type: 'object',
    additionalProperties: false,
    required: ['grantId', 'rewardType', 'amount', 'status', 'createdAt'],
    properties: {
      grantId: { type: 'string' },
      rewardType: { type: 'string' },
      amount: { type: 'string' },
      status: {
        type: 'string',
        enum: ['pending', 'processing', 'settled', 'held', 'failed', 'reversed'],
      },
      createdAt: { type: 'string', format: 'date-time' },
      settledAt: { type: ['string', 'null'], format: 'date-time' },
    },
  },
  IamInviteRewardListResponse: listEnvelope('#/components/schemas/IamInviteRewardItem'),
};

/**
 * Finds the closing brace line of the object opened at `startLine`, tracking
 * string literals so braces inside descriptions are not counted.
 */
function objectBounds(lines, startLine) {
  let depth = 0;
  let opened = false;
  for (let index = startLine; index < lines.length; index += 1) {
    let inString = false;
    let escaped = false;
    for (const character of lines[index]) {
      if (escaped) {
        escaped = false;
        continue;
      }
      if (character === '\\') {
        escaped = true;
        continue;
      }
      if (character === '"') {
        inString = !inString;
        continue;
      }
      if (inString) {
        continue;
      }
      if (character === '{') {
        depth += 1;
        opened = true;
      } else if (character === '}') {
        depth -= 1;
        if (opened && depth === 0) {
          return index;
        }
      }
    }
  }
  throw new Error(`no matching brace after line ${startLine}`);
}

function stripExisting(lines, memberPattern) {
  const output = [];
  for (let index = 0; index < lines.length; index += 1) {
    if (!memberPattern.test(lines[index])) {
      output.push(lines[index]);
      continue;
    }
    index = objectBounds(lines, index);
    if (output.length > 0 && output[output.length - 1].trim().endsWith(',')) {
      output[output.length - 1] = output[output.length - 1].replace(/,\s*$/, '');
    }
  }
  return output;
}

const render = (entries, indent) =>
  Object.entries(entries)
    .map(([key, value]) => {
      const body = JSON.stringify(value, null, 2)
        .split('\n')
        .map((line) => `  ${line}`)
        .join('\n');
      return `${indent}${JSON.stringify(key)}: ${body}`;
    })
    .join(',\n');

const source = readFileSync(PATH, 'utf8');
const newline = source.includes('\r\n') ? '\r\n' : '\n';
let lines = source.split(/\r?\n/);

lines = stripExisting(lines, /^ {4}"\/app\/v3\/api\/iam\/invites?([^"]*)": \{$/);
lines = stripExisting(lines, /^ {6}"IamInvite[A-Za-z]+": \{$/);

const pathsLine = lines.findIndex((line) => line === '  "paths": {');
const schemasLine = lines.findIndex((line) => line === '    "schemas": {');
if (pathsLine < 0 || schemasLine < 0) {
  throw new Error('could not locate the paths or schemas object');
}

const schemasEnd = objectBounds(lines, schemasLine);
const withSchemas = [
  ...lines.slice(0, schemasEnd),
  render(schemas, '    '),
  ...lines.slice(schemasEnd),
];
if (!withSchemas[schemasEnd - 1].trim().endsWith(',')) {
  withSchemas[schemasEnd - 1] = `${withSchemas[schemasEnd - 1]},`;
}

const pathsEnd = objectBounds(withSchemas, pathsLine);
const withPaths = [
  ...withSchemas.slice(0, pathsEnd),
  render(paths, '  '),
  ...withSchemas.slice(pathsEnd),
];
if (!withPaths[pathsEnd - 1].trim().endsWith(',')) {
  withPaths[pathsEnd - 1] = `${withPaths[pathsEnd - 1]},`;
}

const rendered = withPaths.join(newline);
JSON.parse(rendered);
writeFileSync(PATH, rendered, 'utf8');
console.log(
  `invite app-api operations: ${Object.keys(paths).length}, schemas: ${Object.keys(schemas).length}`,
);
