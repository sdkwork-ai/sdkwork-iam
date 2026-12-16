// One-off authoring tool for the IAM Backend API environment-scoped
// application SSO login policy operations. The authored OpenAPI authority is
// edited as text so existing ordering and comments stay intact.
import { readFileSync, writeFileSync } from "node:fs";

const path = "apis/backend-api/iam/sdkwork-iam-backend-api.openapi.yaml";
const source = readFileSync(path, "utf8");
const marker = '    "/backend/v3/api/iam/application_login_policies": {';
if (!source.includes(marker)) {
  throw new Error("application_login_policies marker not found");
}
if (source.includes('"/backend/v3/api/iam/application_sso_login_policies/{applicationId}/{environment}": {')) {
  console.log("application_sso_login_policies paths already present");
  process.exit(0);
}

const error = (description) => ({
  description,
  content: {
    "application/problem+json": {
      schema: { $ref: "#/components/schemas/ProblemDetail" },
    },
  },
});

const common = {
  "x-sdkwork-auth-mode": "dual-token",
  "x-sdkwork-forbid-credential-headers": false,
  "x-sdkwork-owner": "sdkwork-iam",
  "x-sdkwork-api-authority": "sdkwork-iam-backend-api",
  "x-sdkwork-domain": "iam",
  "x-sdkwork-resource": "applicationSsoLoginPolicies",
  "x-sdkwork-request-context": "WebRequestContext",
  "x-sdkwork-api-surface": "backend-api",
  "x-sdkwork-server-request-id": true,
  "x-sdkwork-required-surface": "organizationMember",
};

const params = [
  {
    name: "applicationId",
    in: "path",
    required: true,
    description: "Deploy application anchor (never a product catalog id or slug).",
    schema: { type: "string" },
  },
  {
    name: "environment",
    in: "path",
    required: true,
    description: "Canonical deployment environment key (development, test, staging, production).",
    schema: { type: "string" },
  },
];

const operation = (operationId, summary, method) => ({
  tags: ["iam"],
  summary,
  operationId,
  parameters: params,
  responses: {
    "200": {
      description: "Success",
      content: {
        "application/json": {
          schema: { $ref: "#/components/schemas/SdkWorkResourceResponse" },
        },
      },
    },
    "400": error("Bad request"),
    "401": error("Unauthorized"),
    "403": error("Forbidden"),
    "404": error("Not found"),
    "409": error("Conflict"),
    "422": error("Unprocessable entity"),
    "429": error("Too many requests"),
    "500": error("Internal server error"),
    "503": error("Service unavailable"),
  },
  security: [{ AuthToken: [], AccessToken: [] }],
  ...common,
  ...(method === "put" || method === "post"
    ? {
        requestBody: {
          required: false,
          content: {
            "application/json": {
              schema: { $ref: "#/components/schemas/AppbaseOperationCommand" },
            },
          },
        },
      }
    : {}),
});

const paths = {
  "/backend/v3/api/iam/application_sso_login_policies/{applicationId}/{environment}": {
    get: operation(
      "applicationSsoLoginPolicies.retrieve",
      "Application SSO Login Policies retrieve.",
      "get",
    ),
    put: operation(
      "applicationSsoLoginPolicies.update",
      "Application SSO Login Policies update.",
      "put",
    ),
  },
  "/backend/v3/api/iam/application_sso_login_policies/{applicationId}/{environment}/reaccept": {
    post: operation(
      "applicationSsoLoginPolicies.reaccept",
      "Application SSO Login Policies reaccept.",
      "post",
    ),
  },
};

const raw = JSON.stringify(paths, null, 2);
const inner = raw.slice(2, raw.length - 2)
  .split("\n")
  .map((line) => (line.length > 0 ? `  ${line}` : line))
  .join("\n");
const next = source.replace(marker, `${inner},\n${marker}`);
writeFileSync(path, next);
console.log("inserted application_sso_login_policies OpenAPI paths");
