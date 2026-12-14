import type { SdkworkIamService } from "@sdkwork/iam-service";

export interface SdkworkIamContactBindingPolicy {
  enabled: boolean;
  emailEnabled: boolean;
  phoneEnabled: boolean;
  emailChangeEnabled: boolean;
  phoneChangeEnabled: boolean;
  emailUnbindEnabled: boolean;
  phoneUnbindEnabled: boolean;
  requireVerification: boolean;
}

export interface SdkworkIamOauthLoginPhoneAssociationPolicy {
  /** Allow the provider phone to associate an external identity with an
   * existing IAM account. */
  enabled: boolean;
  /** Link (and sign in) directly when the provider asserts a verified phone
   * that already owns an account. Off means the person proves ownership with a
   * verification code first. */
  autoLinkVerifiedPhone: boolean;
  /** Require a phone-binding step for OAuth identities that carry no trusted
   * phone, so every account ends up with a verified phone. */
  requirePhoneBinding: boolean;
}

/** Phone/email ownership-proof policy for inbound OAuth account association. */
export interface SdkworkIamOauthLoginAccountAssociationPolicy {
  enabled: boolean;
  channel: "email" | "phone";
  autoLinkVerifiedContact: boolean;
  requireContactBinding: boolean;
}

export interface SdkworkIamOauthLoginPolicy {
  allowedProviders: readonly string[];
  autoRegistrationEnabled: boolean;
  enabled: boolean;
  /** Tenant-level switch for WeChat official-account web authorization. */
  wechatOfficialAccountEnabled: boolean;
  /** @deprecated Compatibility mirror; new writes use `accountAssociation`. */
  phoneAssociation: SdkworkIamOauthLoginPhoneAssociationPolicy;
  accountAssociation: SdkworkIamOauthLoginAccountAssociationPolicy;
}

export interface SdkworkIamOauthBindingPolicy {
  allowedProviders: readonly string[];
  enabled: boolean;
  selfServiceLinkEnabled: boolean;
  selfServiceUnlinkEnabled: boolean;
}

/**
 * One required binding for a credential-entry phase.
 *
 * The channel is extensible: `phone`, `email`, `wechat`, or an
 * `oauth:<provider>` provider code. The phase is open (`login`, `register`)
 * so a future credential-entry phase can use the same policy shape.
 */
export interface SdkworkIamLoginBindingRule {
  phase: string;
  channel: string;
}

export interface SdkworkIamLoginBindingPolicy {
  rules: SdkworkIamLoginBindingRule[];
}

export interface SdkworkIamAccountBindingPolicy {
  contactBinding: SdkworkIamContactBindingPolicy;
  loginBinding: SdkworkIamLoginBindingPolicy;
  oauthLogin: SdkworkIamOauthLoginPolicy;
  oauthBinding: SdkworkIamOauthBindingPolicy;
}

export interface SdkworkIamAccountBindingPolicyState {
  policy: SdkworkIamAccountBindingPolicy;
  status: "idle" | "loading" | "ready" | "saving" | "error";
  lastError?: string;
}

export interface CreateSdkworkIamAccountBindingControllerInput {
  service: SdkworkIamService;
}

export interface SdkworkIamAccountBindingController {
  getState(): SdkworkIamAccountBindingPolicyState;
  load(): Promise<SdkworkIamAccountBindingPolicy>;
  save(policy: SdkworkIamAccountBindingPolicy): Promise<SdkworkIamAccountBindingPolicy>;
}

export interface SdkworkIamAccountBindingSettingsProps {
  controller: SdkworkIamAccountBindingController;
  /** Absent defaults to true: callers that do not model permissions keep the
   * current behavior, and the server still enforces the update permission. */
  canUpdate?: boolean;
}

export const DEFAULT_ACCOUNT_BINDING_POLICY: SdkworkIamAccountBindingPolicy = {
  contactBinding: {
    enabled: true,
    emailEnabled: true,
    phoneEnabled: true,
    emailChangeEnabled: true,
    phoneChangeEnabled: true,
    emailUnbindEnabled: false,
    phoneUnbindEnabled: false,
    requireVerification: true,
  },
  loginBinding: {
    rules: [],
  },
  oauthLogin: {
    allowedProviders: [],
    autoRegistrationEnabled: true,
    enabled: false,
    wechatOfficialAccountEnabled: true,
    phoneAssociation: {
      enabled: false,
      autoLinkVerifiedPhone: true,
      requirePhoneBinding: false,
    },
    accountAssociation: {
      enabled: false,
      channel: "phone",
      autoLinkVerifiedContact: true,
      requireContactBinding: false,
    },
  },
  oauthBinding: {
    allowedProviders: [],
    enabled: false,
    selfServiceLinkEnabled: false,
    selfServiceUnlinkEnabled: false,
  },
};
