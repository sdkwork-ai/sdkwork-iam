// One-off authoring tool: inserts the IAM Backend API per-application login
// policy operations into the authored OpenAPI authority.
//
// The file is edited as *text*, not re-serialized: the authored contract is
// reviewed line by line, and a JSON round-trip would reorder every key and bury
// the change in noise. The script is idempotent — it first removes any
// previously inserted application-login-policy members, then re-inserts them —
// so re-running it after an edit never duplicates a block.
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

const READ = 'iam.application_login_policies.read';
const MANAGE = 'iam.application_login_policies.manage';
const ENVELOPE = '#/components/schemas/SdkWorkApiResponse';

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
const appIdParam = [
  {
    name: 'applicationId',
    in: 'path',
    required: true,
    schema: { type: 'string', minLength: 1, maxLength: 128 },
  },
];

const paths = {
  '/backend/v3/api/iam/application_login_policies': {
    get: {
      tags: ['iam'],
      summary: 'Application login policies list.',
      description:
        'Returns a page of saved per-application login policies in the caller tenant. Applications without a saved row are not listed; their retrieve still answers with the deployment defaults.',
      operationId: 'applicationLoginPolicies.list',
      parameters: [...listParams, queryParam('q', 'Free-text match on application id.')],
      responses: {
        ...okJson('#/components/schemas/IamApplicationLoginPolicyListResponse'),
        ...problemResponses([400, 401, 403, 429, 503]),
      },
      ...common,
      'x-sdkwork-resource': 'applicationLoginPolicies',
      'x-sdkwork-permission': READ,
    },
  },
  '/backend/v3/api/iam/application_login_policies/{applicationId}': {
    get: {
      tags: ['iam'],
      summary: 'Application login policy retrieve.',
      description:
        'Returns the resolved login verification configuration for one deployed application. When the operator never saved a row, the deployment defaults are returned with configured=false and revision=0.',
      operationId: 'applicationLoginPolicies.retrieve',
      parameters: appIdParam,
      responses: {
        ...okJson('#/components/schemas/IamApplicationLoginPolicyResponse'),
        ...problemResponses([400, 401, 403, 429, 503]),
      },
      ...common,
      'x-sdkwork-resource': 'applicationLoginPolicies',
      'x-sdkwork-permission': READ,
    },
    put: {
      tags: ['iam'],
      summary: 'Application login policy update.',
      description:
        'Saves the per-application channel switches. Only the supplied fields change; the rest keep their current value. At least one login channel must stay enabled. When expectedRevision is supplied and no longer matches, the write is refused with 409.',
      operationId: 'applicationLoginPolicies.update',
      parameters: appIdParam,
      requestBody: {
        required: true,
        content: {
          'application/json': {
            schema: { $ref: '#/components/schemas/IamApplicationLoginPolicyUpdateRequest' },
          },
        },
      },
      responses: {
        ...okJson('#/components/schemas/IamApplicationLoginPolicyResponse'),
        ...problemResponses([400, 401, 403, 409, 429, 503]),
      },
      ...common,
      'x-sdkwork-resource': 'applicationLoginPolicies',
      'x-sdkwork-permission': MANAGE,
    },
  },
};

/** Wraps `item` in the documented single-resource envelope (`data.item`). */
const itemEnvelope = (itemRef) => ({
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
  IamApplicationLoginPolicy: {
    type: 'object',
    additionalProperties: false,
    required: [
      'applicationId',
      'personalLoginEnabled',
      'enterpriseLoginEnabled',
      'personalRegistrationEnabled',
      'enterpriseRegistrationEnabled',
      'extensions',
      'revision',
      'configured',
    ],
    properties: {
      applicationId: {
        type: 'string',
        description:
          'Deploy application anchor (the wire appId credential entry resolves), shared by every installation of that application.',
      },
      personalLoginEnabled: {
        type: 'boolean',
        description: 'Whether this application offers personal (tenant-context) login.',
      },
      enterpriseLoginEnabled: {
        type: 'boolean',
        description: 'Whether this application offers enterprise (organization-context) login.',
      },
      personalRegistrationEnabled: {
        type: 'boolean',
        description: 'Whether this application offers personal registration.',
      },
      enterpriseRegistrationEnabled: {
        type: 'boolean',
        description: 'Whether this application offers enterprise registration.',
      },
      extensions: {
        type: 'object',
        additionalProperties: true,
        description:
          'Reserved namespaced extensions for future application-configuration sections. Unknown keys are preserved verbatim.',
      },
      revision: {
        type: 'integer',
        minimum: 0,
        description:
          'Optimistic-concurrency revision; 0 means no row is saved yet (deployment defaults).',
      },
      configured: {
        type: 'boolean',
        description: 'False when no row is saved and the values are the deployment defaults.',
      },
      updatedBy: { type: ['string', 'null'] },
      updatedAt: { type: ['string', 'null'], format: 'date-time' },
    },
  },
  IamApplicationLoginPolicyResponse: itemEnvelope(
    '#/components/schemas/IamApplicationLoginPolicy',
  ),
  IamApplicationLoginPolicyListResponse: listEnvelope(
    '#/components/schemas/IamApplicationLoginPolicy',
  ),
  IamApplicationLoginPolicyUpdateRequest: {
    type: 'object',
    additionalProperties: false,
    properties: {
      personalLoginEnabled: { type: 'boolean' },
      enterpriseLoginEnabled: { type: 'boolean' },
      personalRegistrationEnabled: { type: 'boolean' },
      enterpriseRegistrationEnabled: { type: 'boolean' },
      extensions: {
        type: 'object',
        additionalProperties: true,
        description: 'Replaces the extensions object wholesale; omitted keeps the current value.',
      },
      expectedRevision: {
        type: 'integer',
        minimum: 0,
        description:
          'When supplied, the write is refused with 409 unless the stored revision still matches. 0 means "no row saved yet".',
      },
    },
  },
};

/** Removes any previously inserted application-login-policy path members. */
function stripExistingPaths(lines) {
  const output = [];
  for (let index = 0; index < lines.length; index += 1) {
    const match =
      /^ {2}"(\/backend\/v3\/api\/iam\/application_login_policies[^"]*)": \{$/.exec(lines[index]);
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

/** Removes any previously inserted application-login-policy schemas. */
function stripExistingSchemas(lines) {
  const output = [];
  for (let index = 0; index < lines.length; index += 1) {
    const match = /^ {4}"(IamApplicationLoginPolicy[A-Za-z]*)": \{$/.exec(lines[index]);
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
  `application login policy backend-api operations: ${Object.keys(paths).length}, schemas: ${
    Object.keys(schemas).length
  }`,
);
