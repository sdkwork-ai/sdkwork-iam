import { describe, expect, it } from "vitest";

import {
  createSdkworkIamAccountBindingController,
  type SdkworkIamAccountBindingPolicy,
} from "../src/index.tsx";

const samplePolicy: SdkworkIamAccountBindingPolicy = {
  contactBinding: {
    enabled: true,
    emailEnabled: true,
    phoneEnabled: false,
    emailChangeEnabled: true,
    phoneChangeEnabled: true,
    emailUnbindEnabled: false,
    phoneUnbindEnabled: false,
    requireVerification: true,
  },
  loginBinding: {
    rules: [{ phase: "login", channel: "phone" }],
  },
  oauthLogin: {
    allowedProviders: ["wechat", "google"],
    autoRegistrationEnabled: true,
    enabled: true,
    wechatOfficialAccountEnabled: false,
    phoneAssociation: {
      autoLinkVerifiedPhone: true,
      enabled: false,
      requirePhoneBinding: false,
    },
    accountAssociation: {
      autoLinkVerifiedContact: false,
      channel: "email",
      enabled: true,
      requireContactBinding: true,
    },
  },
  oauthBinding: {
    allowedProviders: ["github"],
    enabled: true,
    selfServiceLinkEnabled: true,
    selfServiceUnlinkEnabled: false,
  },
};

describe("@sdkwork/iam-pc-admin-account-binding", () => {
  it("loads and saves account binding policy through iam service", async () => {
    const service = {
      iam: {
        accountBindingPolicy: {
          retrieve: async () => samplePolicy,
          update: async (body: Record<string, unknown>) => body,
        },
      },
    };

    const controller = createSdkworkIamAccountBindingController(service as never);
    const loaded = await controller.load();

    expect(loaded.contactBinding.phoneEnabled).toBe(false);
    expect(loaded.oauthBinding.allowedProviders).toEqual(["github"]);
    expect(loaded.oauthLogin.accountAssociation.channel).toBe("email");
    expect(loaded.oauthLogin.accountAssociation.requireContactBinding).toBe(true);
    expect(loaded.loginBinding.rules).toEqual([
      { phase: "login", channel: "phone" },
    ]);

    const saved = await controller.save({
      ...loaded,
      contactBinding: {
        ...loaded.contactBinding,
        phoneEnabled: true,
      },
    });

    expect(saved.contactBinding.phoneEnabled).toBe(true);
    expect(saved.loginBinding.rules).toEqual([
      { phase: "login", channel: "phone" },
    ]);
    expect(controller.getState().status).toBe("ready");
  });
});
