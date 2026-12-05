// One-off authoring tool: inserts the IAM Backend API invite administration
// operations into the authored OpenAPI authority.
//
// The file is edited as *text*, not re-serialized: the authored contract is
// reviewed line by line, and a JSON round-trip would reorder every key and bury
// the change in noise. The script is idempotent — it first removes any previously
// inserted invite members, then re-inserts them — so re-running it after an edit
// never duplicates a block.
import { readFileSync, writeFileSync } from 'node:fs';

const PATH = 'apis/backend-api/iam/sdkwork-iam-backend-api.openapi.yaml';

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
  'x-sdkwork-api-authority': 'sdkwork-iam-backend-api',
  'x-sdkwork-domain': 'iam',
  'x-sdkwork-request-context': 'WebRequestContext',
  'x-sdkwork-api-surface': 'backend-api',
  'x-sdkwork-server-request-id': true,
  security: [{ Authorization: [], AccessToken: [] }],
  'x-sdkwork-auth-mode': 'dual-token',
};

const READ = 'iam.invite_program.read';
const MANAGE = 'iam.invite_program.manage';
const ENVELOPE = '#/components/schemas/SdkWorkApiResponse';
const ITEM_ENVELOPE = '#/components/schemas/IamInviteSettingsResponse';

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
const queryParam = (name, description) => ({
  name,
  in: 'query',
  required: false,
  schema: { type: 'string', description },
});
const pathParam = (name) => ({
  name,
  in: 'path',
  required: true,
  schema: { type: 'string', minLength: 1, maxLength: 64 },
});

const codeIdParam = [pathParam('inviteCodeId')];
const ruleIdParam = [pathParam('ruleId')];
const grantIdParam = [pathParam('grantId')];

const codeTransition = (operationId, summary, description) => ({
  post: {
    tags: ['iam'],
    summary,
    description,
    operationId,
    parameters: codeIdParam,
    responses: {
      ...okJson('#/components/schemas/IamInviteCodeResponse'),
      ...problemResponses([400, 401, 403, 404, 409, 429, 503]),
    },
    ...common,
    'x-sdkwork-resource': 'inviteCodes',
    'x-sdkwork-permission': MANAGE,
  },
});

const paths = {
  '/backend/v3/api/iam/invite_settings': {
    get: {
      tags: ['iam'],
      summary: 'Invite settings retrieve.',
      description: 'Returns the resolved invite program policy for the caller tenant.',
      operationId: 'inviteSettings.retrieve',
      parameters: [],
      responses: {
        ...okJson(ITEM_ENVELOPE),
        ...problemResponses([400, 401, 403, 429, 503]),
      },
      ...common,
      'x-sdkwork-resource': 'inviteSettings',
      'x-sdkwork-permission': READ,
    },
    put: {
      tags: ['iam'],
      summary: 'Invite settings update.',
      description:
        'Updates the invite policy. Only the supplied fields change; the rest keep their current value.',
      operationId: 'inviteSettings.update',
      parameters: [],
      requestBody: {
        required: true,
        content: {
          'application/json': {
            schema: { $ref: '#/components/schemas/IamInviteSettingsUpdateRequest' },
          },
        },
      },
      responses: {
        ...okJson(ITEM_ENVELOPE),
        ...problemResponses([400, 401, 403, 409, 429, 503]),
      },
      ...common,
      'x-sdkwork-resource': 'inviteSettings',
      'x-sdkwork-permission': MANAGE,
    },
  },
  '/backend/v3/api/iam/invite_codes': {
    get: {
      tags: ['iam'],
      summary: 'Invite codes list.',
      description: 'Returns a page of invite codes issued in the caller tenant.',
      operationId: 'inviteCodes.list',
      parameters: [
        ...listParams,
        queryParam('status', 'Exact status filter: active, disabled, or revoked.'),
        queryParam('q', 'Free-text match on code and label.'),
        queryParam('campaign_id', 'Exact campaign id filter.'),
        queryParam('owner_user_id', 'Exact owner user id filter.'),
      ],
      responses: {
        ...okJson('#/components/schemas/IamInviteCodeListResponse'),
        ...problemResponses([400, 401, 403, 429, 503]),
      },
      ...common,
      'x-sdkwork-resource': 'inviteCodes',
      'x-sdkwork-permission': READ,
    },
    post: {
      tags: ['iam'],
      summary: 'Invite codes create.',
      description: 'Issues a new invite code to a named owner.',
      operationId: 'inviteCodes.create',
      parameters: [],
      requestBody: {
        required: true,
        content: {
          'application/json': {
            schema: { $ref: '#/components/schemas/IamInviteCodeCreateRequest' },
          },
        },
      },
      responses: {
        ...okJson('#/components/schemas/IamInviteCodeResponse', 201),
        ...problemResponses([400, 401, 403, 409, 429, 503]),
      },
      ...common,
      'x-sdkwork-resource': 'inviteCodes',
      'x-sdkwork-permission': MANAGE,
    },
  },
  '/backend/v3/api/iam/invite_codes/{inviteCodeId}': {
    get: {
      tags: ['iam'],
      summary: 'Invite codes retrieve.',
      description: 'Returns one invite code.',
      operationId: 'inviteCodes.retrieve',
      parameters: codeIdParam,
      responses: {
        ...okJson('#/components/schemas/IamInviteCodeResponse'),
        ...problemResponses([400, 401, 403, 404, 429, 503]),
      },
      ...common,
      'x-sdkwork-resource': 'inviteCodes',
      'x-sdkwork-permission': READ,
    },
  },
  '/backend/v3/api/iam/invite_codes/{inviteCodeId}/disable': codeTransition(
    'inviteCodes.disable',
    'Invite codes disable.',
    'Disables a code without revoking it, so it can be re-enabled later.',
  ),
  '/backend/v3/api/iam/invite_codes/{inviteCodeId}/enable': codeTransition(
    'inviteCodes.enable',
    'Invite codes enable.',
    'Re-enables a disabled code. A revoked code stays revoked.',
  ),
  '/backend/v3/api/iam/invite_codes/{inviteCodeId}/revoke': codeTransition(
    'inviteCodes.revoke',
    'Invite codes revoke.',
    'Permanently revokes a code.',
  ),
  '/backend/v3/api/iam/invite_reward_rules': {
    get: {
      tags: ['iam'],
      summary: 'Invite reward rules list.',
      description: 'Returns a page of configured incentive rules.',
      operationId: 'inviteRewardRules.list',
      parameters: [
        ...listParams,
        queryParam('status', 'Exact status filter: active, disabled, or draft.'),
        queryParam('q', 'Free-text match on name and description.'),
      ],
      responses: {
        ...okJson('#/components/schemas/IamInviteRewardRuleListResponse'),
        ...problemResponses([400, 401, 403, 429, 503]),
      },
      ...common,
      'x-sdkwork-resource': 'inviteRewardRules',
      'x-sdkwork-permission': READ,
    },
    post: {
      tags: ['iam'],
      summary: 'Invite reward rules create.',
      description: 'Creates an incentive rule. A new rule starts as a draft.',
      operationId: 'inviteRewardRules.create',
      parameters: [],
      requestBody: {
        required: true,
        content: {
          'application/json': {
            schema: { $ref: '#/components/schemas/IamInviteRewardRuleWriteRequest' },
          },
        },
      },
      responses: {
        ...okJson('#/components/schemas/IamInviteRewardRuleResponse', 201),
        ...problemResponses([400, 401, 403, 409, 429, 503]),
      },
      ...common,
      'x-sdkwork-resource': 'inviteRewardRules',
      'x-sdkwork-permission': MANAGE,
    },
  },
  '/backend/v3/api/iam/invite_reward_rules/{ruleId}': {
    get: {
      tags: ['iam'],
      summary: 'Invite reward rules retrieve.',
      description: 'Returns one incentive rule.',
      operationId: 'inviteRewardRules.retrieve',
      parameters: ruleIdParam,
      responses: {
        ...okJson('#/components/schemas/IamInviteRewardRuleResponse'),
        ...problemResponses([400, 401, 403, 404, 429, 503]),
      },
      ...common,
      'x-sdkwork-resource': 'inviteRewardRules',
      'x-sdkwork-permission': READ,
    },
    patch: {
      tags: ['iam'],
      summary: 'Invite reward rules update.',
      description: 'Updates an incentive rule. Omitted fields keep their current value.',
      operationId: 'inviteRewardRules.update',
      parameters: ruleIdParam,
      requestBody: {
        required: true,
        content: {
          'application/json': {
            schema: { $ref: '#/components/schemas/IamInviteRewardRuleWriteRequest' },
          },
        },
      },
      responses: {
        ...okJson('#/components/schemas/IamInviteRewardRuleResponse'),
        ...problemResponses([400, 401, 403, 404, 409, 429, 503]),
      },
      ...common,
      'x-sdkwork-resource': 'inviteRewardRules',
      'x-sdkwork-permission': MANAGE,
    },
    delete: {
      tags: ['iam'],
      summary: 'Invite reward rules delete.',
      description: 'Deletes an incentive rule. Already-granted rewards are unaffected.',
      operationId: 'inviteRewardRules.delete',
      parameters: ruleIdParam,
      responses: {
        204: { description: 'Deleted' },
        ...problemResponses([400, 401, 403, 404, 429, 503]),
      },
      ...common,
      'x-sdkwork-resource': 'inviteRewardRules',
      'x-sdkwork-permission': MANAGE,
    },
  },
  '/backend/v3/api/iam/invite_reward_grants': {
    get: {
      tags: ['iam'],
      summary: 'Invite reward grants list.',
      description: 'Returns a page of the reward grant ledger.',
      operationId: 'inviteRewardGrants.list',
      parameters: [
        ...listParams,
        queryParam(
          'status',
          'Exact status filter: pending, processing, settled, held, failed, or reversed.',
        ),
        queryParam('beneficiary_user_id', 'Exact beneficiary user id filter.'),
        queryParam('binding_id', 'Exact binding id filter.'),
      ],
      responses: {
        ...okJson('#/components/schemas/IamInviteRewardGrantListResponse'),
        ...problemResponses([400, 401, 403, 429, 503]),
      },
      ...common,
      'x-sdkwork-resource': 'inviteRewardGrants',
      'x-sdkwork-permission': READ,
    },
  },
  '/backend/v3/api/iam/invite_reward_grants/{grantId}/hold': {
    post: {
      tags: ['iam'],
      summary: 'Invite reward grants hold.',
      description: 'Places a grant on hold so it is not fulfilled.',
      operationId: 'inviteRewardGrants.hold',
      parameters: grantIdParam,
      requestBody: {
        required: false,
        content: {
          'application/json': {
            schema: { $ref: '#/components/schemas/IamInviteGrantActionRequest' },
          },
        },
      },
      responses: {
        ...okJson('#/components/schemas/IamInviteRewardGrantResponse'),
        ...problemResponses([400, 401, 403, 404, 409, 429, 503]),
      },
      ...common,
      'x-sdkwork-resource': 'inviteRewardGrants',
      'x-sdkwork-permission': MANAGE,
    },
  },
  '/backend/v3/api/iam/invite_reward_grants/{grantId}/reverse': {
    post: {
      tags: ['iam'],
      summary: 'Invite reward grants reverse.',
      description: 'Reverses an already-settled grant.',
      operationId: 'inviteRewardGrants.reverse',
      parameters: grantIdParam,
      responses: {
        ...okJson('#/components/schemas/IamInviteRewardGrantResponse'),
        ...problemResponses([400, 401, 403, 404, 403, 429, 503]),
      },
      ...common,
      'x-sdkwork-resource': 'inviteRewardGrants',
      'x-sdkwork-permission': MANAGE,
    },
  },
};

/** Wraps `item` in the documented single-resource envelope (`data.item`). */
const itemEnvelope = (itemRef, extraDataProperties = {}) => ({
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
          properties: { item: { $ref: itemRef }, ...extraDataProperties },
        },
      },
    },
  ],
});

/** Wraps `items` in the documented list envelope (`data.items` + `data.pageInfo`). */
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
  IamInviteSettings: {
    type: 'object',
    additionalProperties: false,
    required: [
      'enabled',
      'registerRequired',
      'loginRequired',
      'oauthSignupRequired',
      'rejectInvalidSuppliedCode',
      'selfServiceCodes',
      'maxActiveCodesPerUser',
      'defaultCodeMaxUses',
      'bindInvitee',
      'rewardsEnabled',
    ],
    properties: {
      enabled: {
        type: 'boolean',
        description:
          'Master switch. When off no code is required, generated, or rewarded, and every surface stays reachable.',
      },
      registerRequired: {
        type: 'boolean',
        description: 'Registration without an invite code is rejected.',
      },
      loginRequired: {
        type: 'boolean',
        description:
          'Login is rejected for an account that was never bound to an inviter. An already-bound account logs in normally.',
      },
      oauthSignupRequired: {
        type: 'boolean',
        description: 'Provider sign-up without an invite code is rejected.',
      },
      rejectInvalidSuppliedCode: {
        type: 'boolean',
        description:
          'Reject a supplied-but-invalid code even on a surface that does not require one. Required surfaces reject invalid codes regardless.',
      },
      selfServiceCodes: {
        type: 'boolean',
        description: 'A signed-in user may mint their own personal invite code.',
      },
      maxActiveCodesPerUser: {
        type: 'integer',
        minimum: 0,
        description: 'Active personal codes one user may hold; 0 means unlimited.',
      },
      defaultCodeMaxUses: {
        type: 'integer',
        minimum: 0,
        description: 'Default acceptance limit for a personal code; 0 means unlimited.',
      },
      bindInvitee: {
        type: 'boolean',
        description: 'A successful acceptance binds the invitee to the inviter.',
      },
      rewardsEnabled: {
        type: 'boolean',
        description: 'Whether accepted invitations earn rewards.',
      },
    },
  },
  IamInviteSettingsResponse: itemEnvelope('#/components/schemas/IamInviteSettings', {
    revision: { type: 'integer', description: 'Monotonic policy revision.' },
    updatedAt: { type: ['string', 'null'], format: 'date-time' },
  }),
  IamInviteSettingsUpdateRequest: {
    type: 'object',
    additionalProperties: false,
    properties: {
      enabled: { type: 'boolean' },
      registerRequired: { type: 'boolean' },
      loginRequired: { type: 'boolean' },
      oauthSignupRequired: { type: 'boolean' },
      rejectInvalidSuppliedCode: { type: 'boolean' },
      selfServiceCodes: { type: 'boolean' },
      maxActiveCodesPerUser: { type: 'integer', minimum: 0 },
      defaultCodeMaxUses: { type: 'integer', minimum: 0 },
      bindInvitee: { type: 'boolean' },
      rewardsEnabled: { type: 'boolean' },
    },
  },
  IamInviteCode: {
    type: 'object',
    additionalProperties: false,
    required: [
      'inviteCodeId',
      'inviteCode',
      'ownerUserId',
      'issuer',
      'status',
      'maxUses',
      'usedCount',
      'label',
      'createdAt',
      'updatedAt',
    ],
    properties: {
      inviteCodeId: { type: 'string' },
      inviteCode: { type: 'string' },
      ownerUserId: { type: 'string' },
      campaignId: { type: ['string', 'null'] },
      issuer: { type: 'string', enum: ['user', 'operator', 'integration'] },
      status: { type: 'string', enum: ['active', 'disabled', 'revoked'] },
      maxUses: { type: 'integer', description: '0 means unlimited.' },
      usedCount: { type: 'integer' },
      remainingUses: { type: ['integer', 'null'] },
      expiresAt: { type: ['string', 'null'], format: 'date-time' },
      label: { type: 'string' },
      createdAt: { type: 'string', format: 'date-time' },
      updatedAt: { type: 'string', format: 'date-time' },
    },
  },
  IamInviteCodeResponse: itemEnvelope('#/components/schemas/IamInviteCode'),
  IamInviteCodeCreateRequest: {
    type: 'object',
    additionalProperties: false,
    required: ['ownerUserId'],
    properties: {
      ownerUserId: { type: 'string', minLength: 1, maxLength: 64 },
      campaignId: { type: ['string', 'null'] },
      maxUses: { type: 'integer', minimum: 0, description: '0 or omitted means unlimited.' },
      expiresAt: { type: ['string', 'null'], format: 'date-time' },
      label: { type: ['string', 'null'] },
    },
  },
  IamInviteCodeListResponse: listEnvelope('#/components/schemas/IamInviteCode'),
  IamInviteRewardRuleWriteRequest: {
    type: 'object',
    additionalProperties: false,
    properties: {
      name: { type: 'string', minLength: 1, maxLength: 128 },
      description: { type: ['string', 'null'], maxLength: 512 },
      status: { type: 'string', enum: ['active', 'disabled', 'draft'] },
      rewardType: {
        type: 'string',
        description: 'points, cash, credit, coupon, membership, or a product-defined token.',
      },
      amount: {
        type: 'string',
        description: 'Positive decimal string in the smallest unit; at most 6 fraction digits.',
      },
      target: { type: 'string', enum: ['inviter', 'invitee', 'both'] },
      trigger: {
        type: 'string',
        enum: ['registration', 'verification', 'first_order', 'usage_milestone'],
      },
      maxGrantsPerInviter: { type: 'integer', minimum: 0 },
      startsAt: { type: ['string', 'null'], format: 'date-time' },
      endsAt: { type: ['string', 'null'], format: 'date-time' },
      metadata: { description: 'Product-defined payload forwarded to the reward dispatcher.' },
    },
  },
  IamInviteRewardRule: {
    type: 'object',
    additionalProperties: false,
    required: [
      'rewardRuleId',
      'name',
      'description',
      'status',
      'rewardType',
      'amount',
      'target',
      'trigger',
      'maxGrantsPerInviter',
      'createdAt',
      'updatedAt',
    ],
    properties: {
      rewardRuleId: { type: 'string' },
      name: { type: 'string' },
      description: { type: 'string' },
      status: { type: 'string', enum: ['active', 'disabled', 'draft'] },
      rewardType: { type: 'string' },
      amount: { type: 'string' },
      target: { type: 'string', enum: ['inviter', 'invitee', 'both'] },
      trigger: {
        type: 'string',
        enum: ['registration', 'verification', 'first_order', 'usage_milestone'],
      },
      maxGrantsPerInviter: { type: 'integer' },
      startsAt: { type: ['string', 'null'], format: 'date-time' },
      endsAt: { type: ['string', 'null'], format: 'date-time' },
      metadata: { description: 'Product-defined payload forwarded to the reward dispatcher.' },
      createdAt: { type: 'string', format: 'date-time' },
      updatedAt: { type: 'string', format: 'date-time' },
    },
  },
  IamInviteRewardRuleResponse: itemEnvelope('#/components/schemas/IamInviteRewardRule'),
  IamInviteRewardRuleListResponse: listEnvelope('#/components/schemas/IamInviteRewardRule'),
  IamInviteRewardGrant: {
    type: 'object',
    additionalProperties: false,
    required: [
      'rewardGrantId',
      'bindingId',
      'rewardRuleId',
      'beneficiaryUserId',
      'target',
      'rewardType',
      'amount',
      'status',
      'attemptCount',
      'createdAt',
      'updatedAt',
    ],
    properties: {
      rewardGrantId: { type: 'string' },
      bindingId: { type: 'string' },
      rewardRuleId: { type: 'string' },
      beneficiaryUserId: { type: 'string' },
      target: { type: 'string', enum: ['inviter', 'invitee', 'both'] },
      rewardType: { type: 'string' },
      amount: { type: 'string' },
      status: {
        type: 'string',
        enum: ['pending', 'processing', 'settled', 'held', 'failed', 'reversed'],
      },
      attemptCount: { type: 'integer' },
      externalReference: { type: ['string', 'null'] },
      lastError: { type: ['string', 'null'] },
      settledAt: { type: ['string', 'null'], format: 'date-time' },
      createdAt: { type: 'string', format: 'date-time' },
      updatedAt: { type: 'string', format: 'date-time' },
    },
  },
  IamInviteRewardGrantResponse: itemEnvelope('#/components/schemas/IamInviteRewardGrant'),
  IamInviteRewardGrantListResponse: listEnvelope('#/components/schemas/IamInviteRewardGrant'),
  IamInviteGrantActionRequest: {
    type: 'object',
    additionalProperties: false,
    properties: {
      reason: { type: ['string', 'null'], maxLength: 512 },
    },
  },
};

/** Removes any previously inserted invite path members. */
function stripExistingPaths(lines) {
  const output = [];
  for (let index = 0; index < lines.length; index += 1) {
    const match = /^ {2}"(\/backend\/v3\/api\/iam\/invite[^"]*)": \{$/.exec(lines[index]);
    if (!match) {
      output.push(lines[index]);
      continue;
    }
    index = objectBounds(lines, index);
    // The member line and its object both end with `},`; drop the trailing comma
    // on the previous member so the deletion is not a syntax error.
    if (output.length > 0 && output[output.length - 1].trim().endsWith(',')) {
      output[output.length - 1] = output[output.length - 1].replace(/,\s*$/, '');
    }
  }
  return output;
}

/** Removes any previously inserted invite schemas. */
function stripExistingSchemas(lines) {
  const output = [];
  for (let index = 0; index < lines.length; index += 1) {
    const match = /^ {4}"(IamInvite[A-Za-z]+)": \{$/.exec(lines[index]);
    if (!match) {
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

lines = stripExistingPaths(lines);
lines = stripExistingSchemas(lines);

const pathsLine = lines.findIndex((line) => line === '  "paths": {');
const schemasLine = lines.findIndex((line) => line === '    "schemas": {');
if (pathsLine < 0 || schemasLine < 0) {
  throw new Error('could not locate the paths or schemas object');
}

// Insert the later object first so the earlier index stays valid.
const schemasEnd = objectBounds(lines, schemasLine);
let withSchemas = [
  ...lines.slice(0, schemasEnd),
  render(schemas, '    '),
  ...lines.slice(schemasEnd),
];
if (!withSchemas[schemasEnd - 1].trim().endsWith(',')) {
  withSchemas[schemasEnd - 1] = `${withSchemas[schemasEnd - 1]},`;
}

const pathsEnd = objectBounds(withSchemas, pathsLine);
let withPaths = [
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
  `invite backend-api operations: ${Object.keys(paths).length}, schemas: ${
    Object.keys(schemas).length
  }`,
);
