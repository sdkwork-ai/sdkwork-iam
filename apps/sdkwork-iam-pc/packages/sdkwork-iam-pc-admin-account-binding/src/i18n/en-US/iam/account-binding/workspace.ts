import type { SdkworkIamAccountBindingAdminMessages } from "../../../../types/account-binding-admin-messages";

export const sdkworkIamAccountBindingAdminMessages: SdkworkIamAccountBindingAdminMessages = {
  common: {
    loadError: "The account binding policy could not be loaded.",
    saveError: "The account binding policy could not be saved.",
    savePolicy: "Save policy",
  },
  loginBinding: {
    customOauthHint: "Enter provider codes (for example google, github). Each becomes an independent OAuth binding channel and can be extended later; make sure OAuth login is enabled for that provider.",
    customOauthLabel: "Other OAuth binding channels",
    customOauthPlaceholder: "google, github (comma separated)",
    description:
      "Configure the identities that must be bound after login or registration. Until every requirement is met, no session is issued and the person completes the binding first.",
    email: "Require a verified email",
    loginHint: "Checked after every login; an existing binding is reused automatically.",
    loginTitle: "Required after login",
    phone: "Require a verified phone number",
    registerHint: "Checked after registration; a new account must complete these bindings before entering the application.",
    registerTitle: "Required after registration",
    title: "Login and registration required bindings",
    wechat: "Require binding by scanning WeChat QR",
  },
  contactBinding: {
    allowEmailBinding: "Allow email binding",
    allowEmailChange: "Allow email change",
    allowEmailUnbind: "Allow email unbind",
    allowPhoneBinding: "Allow phone binding",
    allowPhoneChange: "Allow phone change",
    allowPhoneUnbind: "Allow phone unbind",
    description: "Control whether end users can bind or unbind email and phone identities.",
    enableContactBinding: "Enable contact binding",
    requireVerification: "Require verification code for bind/change",
    title: "Contact binding",
  },
  oauthBinding: {
    allowSelfServiceLink: "Allow self-service OAuth link",
    allowSelfServiceUnlink: "Allow self-service OAuth unlink",
    allowedProvidersLabel: "Allowed provider codes",
    allowedProvidersPlaceholder: "github, wechat, google",
    description: "OAuth linking uses provider authorization flows. Users can list linked accounts when OAuth binding is enabled.",
    enableOauthBinding: "Enable OAuth account binding",
    title: "OAuth binding",
  },
  oauthLogin: {
    allowAutoRegistration: "Allow auto registration for new OAuth users",
    allowedProvidersLabel: "Allowed login provider codes",
    allowedProvidersPlaceholder: "wechat, google, twitter (empty = all configured providers)",
    description: "OAuth login exposes third-party sign-in buttons on the auth page. Providers must also be configured in IAM OAuth integrations or local OAuth env.",
    enableOauthLogin: "Enable OAuth login",
    enableWechatOfficialAccountLogin: "Enable official-account (WeChat) login",
    accountAssociation: {
      autoLinkVerifiedContact:
        "Link and sign in directly when the provider-verified contact owns an existing account (off requires proving ownership first)",
      channelEmail: "Email verification",
      channelLabel: "Association verification",
      channelPhone: "Phone verification",
      description:
        "When enabled, an official-account, mini-program, or other OAuth identity can associate with an existing account so every surface shares one user record. A provider may assert a verified phone; an email must be proven with a verification code. The App Center can override these tenant defaults per application.",
      enableAssociation: "Associate existing accounts",
      requireContactBinding:
        "Require ownership verification when no trusted contact is provided",
      title: "Account association",
    },
    title: "OAuth login",
  },
};
