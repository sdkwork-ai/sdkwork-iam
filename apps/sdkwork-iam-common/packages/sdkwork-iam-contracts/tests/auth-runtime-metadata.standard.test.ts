import { describe, expect, it } from "vitest";

import {
  resolveSdkworkAuthAccountScopePolicy,
  resolveSdkworkAuthRuntimeConfigFromMetadata,
} from "../src/auth-runtime-metadata.ts";
import {
  resolveSdkworkAuthAccountTypesForAction as resolveSurfaceAccountTypes,
  resolveSdkworkAuthLoginMode as resolveSurfaceLoginMode,
  resolveSdkworkAuthSurfacePolicy,
} from "../src/auth-surface.ts";

describe("SDKWork IAM auth runtime metadata", () => {
  it("preserves OAuth provider region from canonical auth metadata", () => {
    expect(
      resolveSdkworkAuthRuntimeConfigFromMetadata({
        oauthLoginEnabled: true,
        oauthProviderRegion: "overseas",
        supportsLocalCredentials: true,
      }),
    ).toMatchObject({
      oauthLoginEnabled: true,
      oauthProviderRegion: "overseas",
      oauthProviders: [],
    });
  });

  it("derives login methods from supportsLocalCredentials and supportsSessionExchange", () => {
    expect(
      resolveSdkworkAuthRuntimeConfigFromMetadata({
        supportsLocalCredentials: false,
        supportsSessionExchange: true,
        oauthLoginEnabled: true,
      }),
    ).toMatchObject({
      loginMethods: ["sessionBridge"],
      oauthLoginEnabled: true,
      registerMethods: [],
    });
  });

  it("uses metadata verification policy to hide disabled verification-code login tabs", () => {
    expect(
      resolveSdkworkAuthRuntimeConfigFromMetadata({
        loginMethods: ["password", "emailCode", "phoneCode"],
        verificationPolicy: {
          emailCodeLoginEnabled: true,
          phoneCodeLoginEnabled: false,
        },
      }).loginMethods,
    ).toEqual([
      "password",
      "emailCode",
    ]);
  });

  it("exposes sdkwork OAuth provider enablement from relying-party metadata", () => {
    expect(
      resolveSdkworkAuthRuntimeConfigFromMetadata({
        sdkworkOAuthProviderEnabled: true,
        oauthLoginEnabled: false,
      }),
    ).toMatchObject({
      sdkworkOAuthProviderEnabled: true,
      oauthLoginEnabled: false,
    });
  });

  it("leaves the account scope policy absent when a product never configured one", () => {
    expect(
      resolveSdkworkAuthRuntimeConfigFromMetadata({
        supportsLocalCredentials: true,
      }).accountScopePolicy,
    ).toBeUndefined();
  });

  it("carries the configured personal and enterprise channels", () => {
    expect(
      resolveSdkworkAuthRuntimeConfigFromMetadata({
        accountScopePolicy: {
          personalLoginEnabled: false,
          enterpriseLoginEnabled: true,
          personalRegistrationEnabled: false,
          enterpriseRegistrationEnabled: true,
        },
        supportsLocalCredentials: true,
      }).accountScopePolicy,
    ).toEqual({
      personalLoginEnabled: false,
      enterpriseLoginEnabled: true,
      personalRegistrationEnabled: false,
      enterpriseRegistrationEnabled: true,
    });
  });

  it("preserves an explicitly both-disabled policy instead of self-healing", () => {
    expect(
      resolveSdkworkAuthAccountScopePolicy({
        personalLoginEnabled: false,
        enterpriseLoginEnabled: false,
      }),
    ).toEqual({
      personalLoginEnabled: false,
      enterpriseLoginEnabled: false,
      personalRegistrationEnabled: false,
      enterpriseRegistrationEnabled: false,
    });
  });

  it("derives PERSONAL_ONLY, ENTERPRISE_ONLY, BOTH and UNAVAILABLE modes", () => {
    expect(resolveSurfaceLoginMode({
      personalLoginEnabled: true,
      enterpriseLoginEnabled: false,
    })).toBe("PERSONAL_ONLY");
    expect(resolveSurfaceLoginMode({
      personalLoginEnabled: false,
      enterpriseLoginEnabled: true,
    })).toBe("ENTERPRISE_ONLY");
    expect(resolveSurfaceLoginMode({
      personalLoginEnabled: true,
      enterpriseLoginEnabled: true,
    })).toBe("BOTH");
    expect(resolveSurfaceLoginMode({
      personalLoginEnabled: false,
      enterpriseLoginEnabled: false,
    })).toBe("UNAVAILABLE");
  });

  it("aligns registration channels behind their login channel", () => {
    expect(resolveSdkworkAuthAccountScopePolicy({
      personalLoginEnabled: false,
      enterpriseLoginEnabled: true,
      personalRegistrationEnabled: true,
      enterpriseRegistrationEnabled: true,
    })).toEqual({
      personalLoginEnabled: false,
      enterpriseLoginEnabled: true,
      personalRegistrationEnabled: false,
      enterpriseRegistrationEnabled: true,
    });
    expect(resolveSurfaceAccountTypes({
      personalLoginEnabled: true,
      enterpriseLoginEnabled: false,
      personalRegistrationEnabled: true,
      enterpriseRegistrationEnabled: true,
    }, "register")).toEqual(["personal"]);
    expect(resolveSurfaceAccountTypes({
      personalLoginEnabled: true,
      enterpriseLoginEnabled: false,
    }, "login")).toEqual(["personal"]);
  });

  it("marks an unavailable surface as not renderable", () => {
    const surface = resolveSdkworkAuthSurfacePolicy({
      personalLoginEnabled: false,
      enterpriseLoginEnabled: false,
    });
    expect(surface).toMatchObject({
      loginMode: "UNAVAILABLE",
      available: false,
      personalLoginEnabled: false,
      enterpriseLoginEnabled: false,
    });
  });
});
