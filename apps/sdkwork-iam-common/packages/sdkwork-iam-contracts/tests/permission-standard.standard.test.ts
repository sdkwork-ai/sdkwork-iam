import { describe, expect, it } from "vitest";

import {
  canAccessBackendApi,
  createIamAppContext,
  createIamUserSurface,
  resolveIamBackendOperationPermission,
  SDKWORK_STANDARD_ROLE_CODE_LIST,
  SDKWORK_STANDARD_ROLE_CODES,
} from "../src/index";

describe("SDKWork permission standard contracts", () => {
  it("defines the thirty-four immutable standard role codes", () => {
    expect(SDKWORK_STANDARD_ROLE_CODE_LIST).toHaveLength(34);
    expect(SDKWORK_STANDARD_ROLE_CODES.APP_USER).toBe("app_user");
    expect(SDKWORK_STANDARD_ROLE_CODES.ORG_ADMIN).toBe("org_admin");
    expect(SDKWORK_STANDARD_ROLE_CODES.ORG_SEAT_ADMIN).toBe("org_seat_admin");
    expect(SDKWORK_STANDARD_ROLE_CODES.ORG_TEAM_SEAT_ADMIN).toBe("org_team_seat_admin");
    expect(SDKWORK_STANDARD_ROLE_CODES.PLATFORM_SUPER_ADMIN).toBe("platform_super_admin");
    expect(SDKWORK_STANDARD_ROLE_CODES.PLATFORM_DEVELOPER).toBe("platform_developer");
    expect(SDKWORK_STANDARD_ROLE_CODES.OPEN_PLATFORM_DEVELOPER).toBe("open_platform_developer");
    expect(SDKWORK_STANDARD_ROLE_CODES.PLATFORM_OPS).toBe("platform_ops");
    expect(SDKWORK_STANDARD_ROLE_CODES.PLATFORM_FINANCE).toBe("platform_finance");
    expect(SDKWORK_STANDARD_ROLE_CODES.PLATFORM_CONTENT_OPERATOR).toBe("platform_content_operator");
    expect(SDKWORK_STANDARD_ROLE_CODES.PLATFORM_SECURITY_ADMIN).toBe("platform_security_admin");
    expect(SDKWORK_STANDARD_ROLE_CODES.PLATFORM_AUDITOR).toBe("platform_auditor");
    expect(SDKWORK_STANDARD_ROLE_CODES.PLATFORM_SUPPORT).toBe("platform_support");
    expect(SDKWORK_STANDARD_ROLE_CODES.PLATFORM_COMMERCE_OPERATOR).toBe("platform_commerce_operator");
    expect(SDKWORK_STANDARD_ROLE_CODES.PLATFORM_MEDIA_OPERATOR).toBe("platform_media_operator");
    expect(SDKWORK_STANDARD_ROLE_CODES.PLATFORM_MODERATOR).toBe("platform_moderator");
    expect(SDKWORK_STANDARD_ROLE_CODES.PLATFORM_AI_OPERATOR).toBe("platform_ai_operator");
    expect(SDKWORK_STANDARD_ROLE_CODES.PLATFORM_DATA_ANALYST).toBe("platform_data_analyst");
    expect(SDKWORK_STANDARD_ROLE_CODES.ORG_MERCHANT_ADMIN).toBe("org_merchant_admin");
    expect(SDKWORK_STANDARD_ROLE_CODES.ORG_COMMERCE_OPERATOR).toBe("org_commerce_operator");
    expect(SDKWORK_STANDARD_ROLE_CODES.ORG_MARKETING_OPERATOR).toBe("org_marketing_operator");
    expect(SDKWORK_STANDARD_ROLE_CODES.ORG_CUSTOMER_SERVICE).toBe("org_customer_service");
    expect(SDKWORK_STANDARD_ROLE_CODES.ORG_CONTENT_CREATOR).toBe("org_content_creator");
    expect(SDKWORK_STANDARD_ROLE_CODES.ORG_LIVE_HOST).toBe("org_live_host");
    expect(SDKWORK_STANDARD_ROLE_CODES.ORG_MODERATOR).toBe("org_moderator");
    expect(SDKWORK_STANDARD_ROLE_CODES.ORG_AI_OPERATOR).toBe("org_ai_operator");
    expect(SDKWORK_STANDARD_ROLE_CODES.ORG_DATA_ANALYST).toBe("org_data_analyst");
    expect(SDKWORK_STANDARD_ROLE_CODES.APP_CREATOR).toBe("app_creator");
    expect(SDKWORK_STANDARD_ROLE_CODES.APP_GUEST).toBe("app_guest");
  });

  it("models user surface and backend access gate", () => {
    const appOnly = createIamAppContext({
      appId: "app",
      authLevel: "password",
      dataScope: [],
      deploymentMode: "saas",
      environment: "dev",
      permissionScope: ["iam:self"],
      sessionId: "session",
      tenantId: "tenant",
      userId: "user",
      userSurface: createIamUserSurface({ app: true, organizationMember: false }),
    });
    expect(canAccessBackendApi(appOnly)).toBe(false);

    const admin = createIamAppContext({
      ...appOnly,
      organizationId: "org",
      userSurface: createIamUserSurface({ app: true, organizationMember: true }),
      standardRoleCodes: [SDKWORK_STANDARD_ROLE_CODES.ORG_ADMIN],
    });
    expect(canAccessBackendApi(admin)).toBe(true);
  });

  it("maps backend operations to permission codes", () => {
    expect(resolveIamBackendOperationPermission("users.list")).toBe("iam.users.read");
    expect(resolveIamBackendOperationPermission("organizationMemberships.delete")).toBe(
      "iam.memberships.deactivate",
    );
    // Tenant-owned OAuth account maintenance is open to every signed-in member.
    expect(resolveIamBackendOperationPermission("iam.oauth.resourceAccounts.list")).toBeUndefined();
    expect(resolveIamBackendOperationPermission("iam.oauth.integrations.create")).toBeUndefined();
    expect(resolveIamBackendOperationPermission("iam.oauth.integrations.update")).toBeUndefined();
    // Deleting a login integration is tenant-wide login plumbing.
    expect(resolveIamBackendOperationPermission("iam.oauth.integrations.delete")).toBe(
      "iam.oauth.manage",
    );
    // Enterprise OAuth configuration keeps its seeded codes.
    expect(resolveIamBackendOperationPermission("iam.oauth.policies.create")).toBe(
      "iam.oauth.manage",
    );
    expect(resolveIamBackendOperationPermission("iam.oauth.providerCatalog.list")).toBe(
      "iam.oauth.read",
    );
  });
});
