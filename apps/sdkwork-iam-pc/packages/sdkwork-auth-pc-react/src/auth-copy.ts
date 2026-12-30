import {
  assertSdkworkCatalogLocaleParity,
  createSdkworkMessageCatalog,
  normalizeSdkworkLocale,
} from "@sdkwork/i18n-pc-react";

export type SdkworkAuthLocale = "en-US" | "zh-CN";

export interface SdkworkAuthMessages {
  accountType: {
    enterpriseDescription: string;
    enterpriseLabel: string;
    label: string;
    organizationNameLabel: string;
    organizationNamePlaceholder: string;
    personalDescription: string;
    personalLabel: string;
  };
  account: {
    currentContextLabel: string;
    menuLabel: string;
    personalContextLabel: string;
    signOut: string;
    signedInAs: string;
    signingOut: string;
    switchContextLabel: string;
  };
  accountChoice: {
    checking: string;
    continuing: string;
    personalAccount: string;
    switchAccount: string;
    title: string;
  };
  callback: {
    backToLogin: string;
    badge: string;
    failedTitle: string;
    genericProviderError: string;
    invalidProvider: string;
    missingCode: string;
    providerDenied: string;
    processingDescription: string;
    processingHint: string;
    processingTitle: string;
  };
  loginBinding: {
    codeSent: string;
    description: string;
    phaseLogin: string;
    phaseRegister: string;
    submit: string;
    title: string;
    unsupported: string;
    wechatAction: string;
    wechatDescription: string;
    wechatLabel: string;
  };
  oauthContactBinding: {
    codeSent: string;
    description: string;
    emailLabel: string;
    phoneLabel: string;
    submit: string;
    title: string;
    unsupported: string;
  };
  bindingError: {
    codeInvalid: string;
    contactBound: string;
    verificationUnavailable: string;
  };
  common: {
    accountLabel: string;
    accountPlaceholder: string;
    authErrorTitle: string;
    backToLogin: string;
    confirmPasswordLabel: string;
    confirmPasswordPlaceholder: string;
    emailLabel: string;
    emailPlaceholder: string;
    newPasswordLabel: string;
    newPasswordPlaceholder: string;
    capsLockOn?: string;
    hidePassword: string;
    passwordLabel: string;
    passwordPlaceholder: string;
    phoneLabel: string;
    phonePlaceholder: string;
    recoveryCodeLabel: string;
    recoveryCodePlaceholder: string;
    requestFailed: string;
    resendCode: string;
    sendCode: string;
    showPassword: string;
    usernameLabel: string;
    usernamePlaceholder: string;
    verificationCodeLabel: string;
    verificationCodePlaceholder: string;
  };
  desktop: {
    badge: string;
    browserLoginDescription: string;
    browserLoginMethod: string;
    browserLoginWaitingHint: string;
    cancelBrowserLogin: string;
    /** Template naming the product the visitor should return to (`{brand}`). */
    continueInApp: string;
    /** Caption under the operator-published official-account follow QR. */
    followQrCaption: string;
    followQrAlt: string;
    launchFailed: string;
    launchTitle: string;
    /** Clickable fallback link for a browser that blocked the automatic hand-off. */
    manualLink: string;
    missingRedirect: string;
    openApp: string;
    openAppRetryHint: string;
  };
  forgot: {
    badge: string;
    backHelper: string;
    description: string;
    emailMethod: string;
    highlights: string[];
    phoneMethod: string;
    startResetAction: string;
    submit: string;
    title: string;
  };
  login: {
    badge: string;
    createAccount: string;
    description: string;
    emailCodeMethod: string;
    forgotPassword: string;
    highlights: string[];
    needAccount: string;
    passwordOnlyDescription: string;
    passwordOnlyHighlight: string;
    passwordMethod: string;
    phoneCodeMethod: string;
    qrRailFormDescription: string;
    qrRailFormTitle: string;
    sessionBridgeDescription: string;
    sessionBridgeMethod: string;
    sessionBridgeSubmit: string;
    signIn: string;
    title: string;
  };
  oauth: {
    dividerLabel: string;
    providerContinueTemplate: string;
    providerHintFallback: string;
    providerHintTemplate: string;
  };
  organizationSelection: {
    administrationDescription: string;
    administrationLabel: string;
    cancel: string;
    certifiedLabel?: string;
    description: string;
    errorTitle: string;
    organizationDescription: string;
    organizationTitle: string;
    personalAccount: string;
    personalDescription: string;
    selecting: string;
    tenantLabel: string;
    title: string;
  };
  qr: {
    alt: string;
    defaultDescription: string;
    defaultTitle: string;
    entryUnavailable: string;
    errorHint: string;
    generateFailed: string;
    missingPayload: string;
    openAppHint: string;
    registerDescription: string;
    registerTitle: string;
    refresh: string;
    scannedHint: string;
    steps: string[];
    switchMode: string;
    status: {
      bindRequired: string;
      confirmed: string;
      error: string;
      expired: string;
      failed: string;
      loading: string;
      organizationSelectionRequired: string;
      passwordRequired: string;
      pending: string;
      scanned: string;
    };
    statusHint: {
      bindRequired: string;
      confirmed: string;
      expired: string;
      failed: string;
      organizationSelectionRequired: string;
      passwordRequired: string;
      scanned: string;
    };
    unavailable: string;
  };
  register: {
    administratorSectionTitle: string;
    badge: string;
    backHelper: string;
    description: string;
    emailMethod: string;
    enterpriseDescription: string;
    enterpriseSectionTitle: string;
    enterpriseTitle: string;
    highlights: string[];
    legalNotice: string;
    personalDescription: string;
    personalTitle: string;
    phoneMethod: string;
    submit: string;
    title: string;
    usernameMethod: string;
  };
  service: {
    accountAlreadyExists: string;
    accessTokenMissing: string;
    authTokenMissing: string;
    checkQrStatusFailed: string;
    confirmQrCodeFailed: string;
    completeEmailCodeLoginFailed: string;
    completeOAuthLoginFailed: string;
    completePhoneCodeLoginFailed: string;
    currentUserProfileLoadFailed: string;
    generateQrCodeFailed: string;
    iamRuntimeAuthMethodName: string;
    loginPolicyUnavailable: string;
    loginPolicyUnavailableHint: string;
    organizationLoginRequired: string;
    methodUnavailableTemplate: string;
    oauthAuthorizationUrlMissing: string;
    oauthProviderRequired: string;
    qrCodeKeyMissing: string;
    registerFailed: string;
    resetPasswordFailed: string;
    sendCodeFailed: string;
    signInFailed: string;
    startOAuthFailed: string;
    retry: string;
    verifyCodeFailed: string;
  };
  signOut: {
    backToHome: string;
    backToLogin: string;
    badge: string;
    description: string;
    signingOut: string;
    title: string;
    workingTitle: string;
  };
  toasts: {
    codeSent: string;
    passwordResetSuccess: string;
    registerSuccess: string;
    resetCodeSent: string;
  };
  validation: {
    accountRequired: string;
    confirmPasswordRequired: string;
    emailRequired: string;
    invalidEmail: string;
    invalidPhone: string;
    newPasswordRequired: string;
    oauthProviderNotConfigured: string;
    passwordRequired: string;
    passwordsDoNotMatch: string;
    phoneRequired: string;
    usernameRequired: string;
    verificationCodeRequired: string;
  };
}

export function formatSdkworkAuthTemplate(
  template: string,
  replacements: Record<string, string>,
): string {
  return Object.entries(replacements).reduce(
    (current, [key, value]) => current.replaceAll(`{${key}}`, value),
    template,
  );
}

const EN_US_MESSAGES: SdkworkAuthMessages = {
  accountType: {
    enterpriseDescription: "Sign in as a member of your organization.",
    enterpriseLabel: "Enterprise",
    label: "Account type",
    organizationNameLabel: "Organization name",
    organizationNamePlaceholder: "Your company or team name",
    personalDescription: "Sign in with your personal account.",
    personalLabel: "Personal",
  },
  account: {
    currentContextLabel: "Current context",
    menuLabel: "Account menu",
    personalContextLabel: "Personal account",
    signOut: "Sign out",
    signedInAs: "Signed in as",
    signingOut: "Signing out\u2026",
    switchContextLabel: "Switch context",
  },
  accountChoice: {
    checking: "Checking your sign-in status\u2026",
    continuing: "Completing sign-in\u2026",
    personalAccount: "Personal user",
    switchAccount: "Sign in with another account",
    title: "Choose an account",
  },
  callback: {
    backToLogin: "Back to login",
    badge: "Identity",
    failedTitle: "Third-party login failed",
    genericProviderError: "Third-party login could not be completed.",
    invalidProvider: "This third-party login method is not available for the current workspace.",
    missingCode: "The third-party login authorization is incomplete.",
    providerDenied: "Third-party login was canceled or denied.",
    processingDescription: "Completing third-party login. This usually takes a moment.",
    processingHint: "Keep this window open while we finish signing you in.",
    processingTitle: "Completing third-party login",
  },
  loginBinding: {
    codeSent: "Verification code sent.",
    description:
      "This account must finish the required bindings before a session is issued.",
    phaseLogin: "Required before signing in",
    phaseRegister: "Required after registration",
    submit: "Bind and continue",
    title: "Finish account binding",
    unsupported:
      "This binding channel is not available in the current sign-in client.",
    wechatAction: "Bind with WeChat QR",
    wechatDescription:
      "Scan with WeChat to authorize and link your WeChat identity, then continue.",
    wechatLabel: "WeChat",
  },
  oauthContactBinding: {
    codeSent: "Verification code sent.",
    description:
      "Verify ownership of the configured email or phone to link this sign-in with your account.",
    emailLabel: "Email address",
    phoneLabel: "Phone number",
    submit: "Verify and continue",
    title: "Verify your account",
    unsupported:
      "This contact verification channel is not available in the current sign-in client.",
  },
  bindingError: {
    codeInvalid: "The verification code is invalid or expired. Request a new code and try again.",
    contactBound: "This phone number or email is already linked to another account.",
    verificationUnavailable:
      "Verification code delivery is temporarily unavailable. Try again later.",
  },
  common: {
    accountLabel: "Account",
    accountPlaceholder: "Username, phone, or email",
    authErrorTitle: "Request failed",
    backToLogin: "Back to login",
    confirmPasswordLabel: "Confirm password",
    confirmPasswordPlaceholder: "Confirm your password",
    emailLabel: "Email address",
    emailPlaceholder: "you@example.com",
    newPasswordLabel: "New password",
    newPasswordPlaceholder: "Enter your new password",
    capsLockOn: "Caps Lock is on",
    hidePassword: "Hide password",
    passwordLabel: "Password",
    passwordPlaceholder: "Enter your password",
    phoneLabel: "Phone number",
    phonePlaceholder: "Enter your phone number",
    recoveryCodeLabel: "Verification code",
    recoveryCodePlaceholder: "Enter verification code",
    requestFailed: "Authentication failed.",
    resendCode: "Resend code",
    sendCode: "Send code",
    showPassword: "Show password",
    usernameLabel: "Username",
    usernamePlaceholder: "Choose a username",
    verificationCodeLabel: "Verification code",
    verificationCodePlaceholder: "Enter verification code",
  },
  desktop: {
    badge: "Desktop",
    browserLoginDescription:
      "Finish sign-in in your system browser instead — the full login, registration, and password-reset experience, returning here automatically.",
    browserLoginMethod: "Sign in with browser",
    browserLoginWaitingHint:
      "Finish signing in from your default browser. This app opens automatically once login succeeds.",
    cancelBrowserLogin: "Cancel browser sign-in",
    continueInApp: "Return to {brand} to keep using it.",
    followQrAlt: "Official account follow QR code",
    followQrCaption: "Follow our official account for the latest updates",
    launchFailed: "The desktop app could not be opened automatically.",
    launchTitle: "Login successful",
    manualLink: "Open the sign-in link manually",
    missingRedirect:
      "The desktop hand-off link is missing or invalid. Please start the login again from the app.",
    openApp: "Open desktop app",
    openAppRetryHint:
      "If nothing opened, click the button above, or confirm the app is installed and its deep link is registered.",
  },
  forgot: {
    badge: "Recovery",
    backHelper: "Back to sign in when you are ready.",
    description: "Use your email or phone to request a reset code and set a new password.",
    emailMethod: "Recover with email",
    highlights: [
      "Send a reset code through the verified email channel.",
      "Send a reset code through the verified phone channel.",
      "Finish the reset by confirming a brand-new password.",
    ],
    phoneMethod: "Recover with phone",
    startResetAction: "Send reset code",
    submit: "Reset password",
    title: "Reset password",
  },
  login: {
    badge: "Identity",
    createAccount: "Create an account",
    description: "Sign in with the method configured for your account.",
    emailCodeMethod: "Email code",
    forgotPassword: "Forgot password?",
    highlights: [
      "Password, verification code, or third-party sign-in.",
      "Scan the QR code from your mobile app.",
    ],
    needAccount: "Don't have an account?",
    passwordOnlyDescription: "Enter your account and password to continue.",
    passwordOnlyHighlight: "Password sign-in",
    passwordMethod: "Password",
    phoneCodeMethod: "Phone code",
    qrRailFormDescription: "",
    qrRailFormTitle: "Account sign-in",
    sessionBridgeDescription: "Sign in with your organization account.",
    sessionBridgeMethod: "SSO",
    sessionBridgeSubmit: "Continue sign in",
    signIn: "Sign in",
    title: "Welcome back",
  },
  oauth: {
    dividerLabel: "Third-party login",
    providerContinueTemplate: "Sign in with {provider}",
    providerHintFallback: "Third-party login",
    providerHintTemplate: "",
  },
  organizationSelection: {
    administrationDescription: "Manage organizations, departments and members in the current tenant workspace",
    administrationLabel: "Tenant administration",
    cancel: "Cancel",
    certifiedLabel: "Certified",
    description: "Choose whether to continue with your personal account or an organization workspace.",
    errorTitle: "Selection failed.",
    organizationDescription: "Choose an organization workspace to continue. Personal accounts cannot access this application.",
    organizationTitle: "Choose organization",
    personalAccount: "Personal account",
    personalDescription: "Access your personal data and apps",
    selecting: "Signing in...",
    tenantLabel: "Tenant",
    title: "Choose login context",
  },
  qr: {
    alt: "Login QR code",
    defaultDescription: "",
    defaultTitle: "Scan to sign in",
    entryUnavailable: "This QR code is no longer available. Refresh the desktop QR code and scan again.",
    errorHint: "QR login is currently unavailable.",
    generateFailed: "Failed to load the login QR code.",
    missingPayload: "The QR code content is invalid.",
    openAppHint: "",
    registerDescription: "Scan with your phone to continue.",
    registerTitle: "Continue on your phone",
    refresh: "Refresh QR code",
    scannedHint: "QR scanned. Complete login on your phone.",
    steps: [
      "Open the app on your phone",
      "Scan this QR code",
      "Confirm sign-in on your phone",
    ],
    switchMode: "Try another scan method",
    status: {
      bindRequired: "Account binding required",
      confirmed: "Login confirmed",
      error: "QR status unavailable",
      expired: "QR code expired",
      failed: "QR login failed",
      loading: "Preparing QR code...",
      organizationSelectionRequired: "Organization selection required",
      passwordRequired: "Password required on scanned device",
      pending: "Scan the QR code to continue",
      scanned: "QR code scanned",
    },
    statusHint: {
      bindRequired: "Bind or create the account on the scanned device to finish this desktop login.",
      confirmed: "Desktop login confirmed. Redirecting...",
      expired: "This QR code expired. Refresh to create a new one.",
      failed: "The scanned login was canceled or rejected. Refresh to try again.",
      organizationSelectionRequired: "Select an organization on the scanned device to finish this desktop login.",
      passwordRequired: "Enter the password on the scanned device to finish this desktop login.",
      scanned: "QR scanned. Complete login on your phone.",
    },
    unavailable: "QR login is currently unavailable.",
  },
  register: {
    administratorSectionTitle: "Administrator account",
    badge: "Workspace access",
    backHelper: "Already have an account?",
    description: "Create your account with a verified email or phone number.",
    emailMethod: "Register with email",
    enterpriseDescription: "Create an organization workspace. Enterprise certification follows after sign-up.",
    enterpriseSectionTitle: "Enterprise details",
    enterpriseTitle: "Create an enterprise account",
    highlights: [
      "Verify your email with a one-time code.",
      "Verify your phone with an SMS code.",
      "Choose a password to secure your account.",
    ],
    legalNotice: "By creating an account you agree to the Service Terms and Privacy Policy.",
    personalDescription: "Create your personal account with an email or phone number.",
    personalTitle: "Create an account",
    phoneMethod: "Register with phone",
    submit: "Sign up",
    title: "Create an account",
    usernameMethod: "Register with username",
  },
  service: {
    accountAlreadyExists: "This account already exists. Sign in or use a different account.",
    accessTokenMissing: "Access token is missing.",
    authTokenMissing: "Auth token is missing.",
    checkQrStatusFailed: "Failed to refresh QR login status.",
    confirmQrCodeFailed: "Failed to confirm QR login.",
    completeEmailCodeLoginFailed: "Failed to complete email code login.",
    completeOAuthLoginFailed: "Failed to complete third-party login.",
    completePhoneCodeLoginFailed: "Failed to complete phone code login.",
    currentUserProfileLoadFailed: "Failed to load current user profile.",
    generateQrCodeFailed: "Failed to generate the login QR code.",
    iamRuntimeAuthMethodName: "Identity service",
    loginPolicyUnavailable: "Login is unavailable for this application.",
    loginPolicyUnavailableHint: "The application login policy is disabled or could not be read. Contact your administrator, then retry.",
    organizationLoginRequired: "Signed in with a personal account, but this application requires an organization session. If you belong to an organization, sign in again or contact your administrator. If you do not, ask an administrator to add you to an active organization.",
    methodUnavailableTemplate: "{name} is unavailable on the current app client.",
    oauthAuthorizationUrlMissing: "Third-party login link is unavailable.",
    oauthProviderRequired: "Third-party login method is required.",
    qrCodeKeyMissing: "QR code key is missing.",
    registerFailed: "Failed to complete registration.",
    resetPasswordFailed: "Failed to reset password.",
    sendCodeFailed: "Failed to send verification code.",
    signInFailed: "Failed to sign in.",
    startOAuthFailed: "Third-party login is temporarily unavailable.",
    retry: "Retry",
    verifyCodeFailed: "Failed to verify code.",
  },
  signOut: {
    backToHome: "Back to home",
    backToLogin: "Sign in again",
    badge: "Account security",
    description: "This browser session has ended. Sign in again to continue.",
    signingOut: "Signing out of this account\u2026",
    title: "Signed out",
    workingTitle: "Signing out",
  },
  toasts: {
    codeSent: "Verification code sent.",
    passwordResetSuccess: "Password reset successful.",
    registerSuccess: "Registration successful.",
    resetCodeSent: "Password reset code sent.",
  },
  validation: {
    accountRequired: "Enter your account.",
    confirmPasswordRequired: "Confirm your password.",
    emailRequired: "Enter your email address.",
    invalidEmail: "Enter a valid email address.",
    invalidPhone: "Enter a valid phone number.",
    newPasswordRequired: "Enter your new password.",
    oauthProviderNotConfigured: "This third-party login method is not available.",
    passwordRequired: "Enter your password.",
    passwordsDoNotMatch: "Passwords do not match.",
    phoneRequired: "Enter your phone number.",
    usernameRequired: "Enter your username.",
    verificationCodeRequired: "Enter the verification code.",
  },
};

const ZH_CN_MESSAGES: SdkworkAuthMessages = {
  accountType: {
    enterpriseDescription: "\u4ee5\u4f01\u4e1a\u6210\u5458\u8eab\u4efd\u767b\u5f55\u6240\u5c5e\u7ec4\u7ec7\u3002",
    enterpriseLabel: "\u4f01\u4e1a",
    label: "\u8d26\u53f7\u7c7b\u578b",
    organizationNameLabel: "\u4f01\u4e1a\u540d\u79f0",
    organizationNamePlaceholder: "\u516c\u53f8\u6216\u56e2\u961f\u540d\u79f0",
    personalDescription: "\u4f7f\u7528\u4e2a\u4eba\u8d26\u53f7\u767b\u5f55\u3002",
    personalLabel: "\u4e2a\u4eba",
  },
  account: {
    currentContextLabel: "\u5f53\u524d\u4e0a\u4e0b\u6587",
    menuLabel: "\u8d26\u6237\u83dc\u5355",
    personalContextLabel: "\u4e2a\u4eba\u8d26\u53f7",
    signOut: "\u9000\u51fa\u767b\u5f55",
    signedInAs: "\u5df2\u767b\u5f55\u4e3a",
    signingOut: "\u6b63\u5728\u9000\u51fa\u2026",
    switchContextLabel: "\u5207\u6362\u4e0a\u4e0b\u6587",
  },
  accountChoice: {
    checking: "\u6b63\u5728\u786e\u8ba4\u767b\u5f55\u72b6\u6001\u2026",
    continuing: "\u6b63\u5728\u5b8c\u6210\u767b\u5f55\u2026",
    personalAccount: "\u4e2a\u4eba\u7528\u6237",
    switchAccount: "\u767b\u5f55\u5176\u5b83\u8d26\u53f7",
    title: "\u9009\u62e9\u767b\u5f55\u8d26\u53f7",
  },
  callback: {
    backToLogin: "\u8fd4\u56de\u767b\u5f55",
    badge: "\u8eab\u4efd\u8ba4\u8bc1",
    failedTitle: "\u7b2c\u4e09\u65b9\u767b\u5f55\u5931\u8d25",
    genericProviderError: "\u7b2c\u4e09\u65b9\u767b\u5f55\u672a\u80fd\u5b8c\u6210\u3002",
    invalidProvider: "\u5f53\u524d\u5de5\u4f5c\u533a\u6682\u672a\u5f00\u542f\u8be5\u7b2c\u4e09\u65b9\u767b\u5f55\u65b9\u5f0f\u3002",
    missingCode: "\u7b2c\u4e09\u65b9\u767b\u5f55\u6388\u6743\u4fe1\u606f\u4e0d\u5b8c\u6574\u3002",
    providerDenied: "\u7b2c\u4e09\u65b9\u767b\u5f55\u5df2\u53d6\u6d88\u6216\u672a\u6388\u6743\u3002",
    processingDescription: "\u6b63\u5728\u5b8c\u6210\u7b2c\u4e09\u65b9\u767b\u5f55\uff0c\u8bf7\u7a0d\u5019\u3002",
    processingHint: "\u8bf7\u4fdd\u6301\u5f53\u524d\u7a97\u53e3\u6253\u5f00\uff0c\u5373\u5c06\u8fd4\u56de\u5e94\u7528\u3002",
    processingTitle: "\u6b63\u5728\u5b8c\u6210\u7b2c\u4e09\u65b9\u767b\u5f55",
  },
  loginBinding: {
    codeSent: "\u9a8c\u8bc1\u7801\u5df2\u53d1\u9001\u3002",
    description: "\u5f53\u524d\u8d26\u53f7\u9700\u8981\u5148\u5b8c\u6210\u4ee5\u4e0b\u5fc5\u9009\u7ed1\u5b9a\uff0c\u624d\u80fd\u7ee7\u7eed\u767b\u5f55\u6216\u8fdb\u5165\u5e94\u7528\u3002",
    phaseLogin: "\u767b\u5f55\u524d\u5fc5\u9009",
    phaseRegister: "\u6ce8\u518c\u540e\u5fc5\u9009",
    submit: "\u7ed1\u5b9a\u5e76\u7ee7\u7eed",
    title: "\u5b8c\u6210\u8d26\u53f7\u7ed1\u5b9a",
    unsupported: "\u5f53\u524d\u767b\u5f55\u5ba2\u6237\u7aef\u6682\u4e0d\u652f\u6301\u8be5\u7ed1\u5b9a\u6e20\u9053\u3002",
    wechatAction: "\u4f7f\u7528\u5fae\u4fe1\u626b\u7801\u7ed1\u5b9a",
    wechatDescription: "\u4f7f\u7528\u5fae\u4fe1\u626b\u7801\u5e76\u6388\u6743\uff0c\u5b8c\u6210\u5fae\u4fe1\u8eab\u4efd\u7ed1\u5b9a\u540e\u7ee7\u7eed\u3002",
    wechatLabel: "\u5fae\u4fe1",
  },
  oauthContactBinding: {
    codeSent: "\u9a8c\u8bc1\u7801\u5df2\u53d1\u9001\u3002",
    description: "\u8bf7\u9a8c\u8bc1\u5df2\u914d\u7f6e\u7684\u90ae\u7bb1\u6216\u624b\u673a\u53f7\uff0c\u4ee5\u4fbf\u5c06\u6b64\u767b\u5f55\u8eab\u4efd\u5173\u8054\u5230\u60a8\u7684\u8d26\u53f7\u3002",
    emailLabel: "\u90ae\u7bb1",
    phoneLabel: "\u624b\u673a\u53f7",
    submit: "\u9a8c\u8bc1\u5e76\u7ee7\u7eed",
    title: "\u9a8c\u8bc1\u5df2\u6709\u8d26\u53f7",
    unsupported: "\u5f53\u524d\u767b\u5f55\u5ba2\u6237\u7aef\u6682\u4e0d\u652f\u6301\u8be5\u8054\u7cfb\u65b9\u5f0f\u9a8c\u8bc1\u3002",
  },
  bindingError: {
    codeInvalid: "\u9a8c\u8bc1\u7801\u65e0\u6548\u6216\u5df2\u8fc7\u671f\uff0c\u8bf7\u91cd\u65b0\u83b7\u53d6\u9a8c\u8bc1\u7801\u540e\u91cd\u8bd5\u3002",
    contactBound: "\u8be5\u624b\u673a\u53f7\u6216\u90ae\u7bb1\u5df2\u7ed1\u5b9a\u5230\u5176\u4ed6\u8d26\u53f7\u3002",
    verificationUnavailable: "\u9a8c\u8bc1\u7801\u53d1\u9001\u670d\u52a1\u6682\u65f6\u4e0d\u53ef\u7528\uff0c\u8bf7\u7a0d\u540e\u91cd\u8bd5\u3002",
  },
  common: {
    accountLabel: "\u8d26\u53f7",
    accountPlaceholder: "\u7528\u6237\u540d\u3001\u624b\u673a\u53f7\u6216\u90ae\u7bb1",
    authErrorTitle: "\u8bf7\u6c42\u5931\u8d25",
    backToLogin: "\u8fd4\u56de\u767b\u5f55",
    confirmPasswordLabel: "\u786e\u8ba4\u5bc6\u7801",
    confirmPasswordPlaceholder: "\u8bf7\u518d\u6b21\u8f93\u5165\u5bc6\u7801",
    emailLabel: "\u90ae\u7bb1",
    emailPlaceholder: "name@example.com",
    newPasswordLabel: "\u65b0\u5bc6\u7801",
    newPasswordPlaceholder: "\u8bf7\u8f93\u5165\u65b0\u5bc6\u7801",
    capsLockOn: "\u5927\u5199\u9501\u5b9a\u5df2\u5f00\u542f",
    hidePassword: "\u9690\u85cf\u5bc6\u7801",
    passwordLabel: "\u5bc6\u7801",
    passwordPlaceholder: "\u8bf7\u8f93\u5165\u5bc6\u7801",
    phoneLabel: "\u624b\u673a\u53f7",
    phonePlaceholder: "+86 138 0000 0000",
    recoveryCodeLabel: "\u9a8c\u8bc1\u7801",
    recoveryCodePlaceholder: "\u8bf7\u8f93\u5165\u9a8c\u8bc1\u7801",
    requestFailed: "\u8ba4\u8bc1\u8bf7\u6c42\u5931\u8d25\u3002",
    resendCode: "\u91cd\u65b0\u53d1\u9001",
    sendCode: "\u53d1\u9001\u9a8c\u8bc1\u7801",
    showPassword: "\u663e\u793a\u5bc6\u7801",
    usernameLabel: "\u7528\u6237\u540d",
    usernamePlaceholder: "\u8bf7\u8f93\u5165\u7528\u6237\u540d",
    verificationCodeLabel: "\u9a8c\u8bc1\u7801",
    verificationCodePlaceholder: "\u8bf7\u8f93\u5165\u9a8c\u8bc1\u7801",
  },
  desktop: {
    badge: "\u684c\u9762\u767b\u5f55",
    browserLoginDescription:
      "\u6539\u7528\u7cfb\u7edf\u6d4f\u89c8\u5668\u5b8c\u6210\u767b\u5f55\uff0c\u767b\u5f55\u3001\u6ce8\u518c\u3001\u627e\u56de\u5bc6\u7801\u5168\u6d41\u7a0b\u5b8c\u6210\u540e\u4f1a\u81ea\u52a8\u8fd4\u56de\u5e94\u7528\u3002",
    browserLoginMethod: "\u4f7f\u7528\u6d4f\u89c8\u5668\u767b\u5f55",
    browserLoginWaitingHint:
      "\u8bf7\u5728\u9ed8\u8ba4\u6d4f\u89c8\u5668\u4e2d\u5b8c\u6210\u767b\u5f55\uff0c\u767b\u5f55\u6210\u529f\u540e\u5e94\u7528\u4f1a\u81ea\u52a8\u6253\u5f00\u3002",
    cancelBrowserLogin: "\u53d6\u6d88\u6d4f\u89c8\u5668\u767b\u5f55",
    continueInApp: "\u8bf7\u8fd4\u56de {brand} \u7ee7\u7eed\u4f7f\u7528",
    followQrAlt: "\u5173\u6ce8\u516c\u4f17\u53f7\u4e8c\u7ef4\u7801",
    followQrCaption: "\u5173\u6ce8\u516c\u4f17\u53f7\uff0c\u83b7\u53d6\u6700\u65b0\u6d88\u606f",
    launchFailed: "\u65e0\u6cd5\u81ea\u52a8\u6253\u5f00\u684c\u9762\u5e94\u7528\u3002",
    launchTitle: "\u767b\u5f55\u6210\u529f",
    manualLink: "\u624b\u52a8\u6253\u5f00\u767b\u5f55\u94fe\u63a5",
    missingRedirect:
      "\u684c\u9762\u56de\u8df3\u94fe\u63a5\u7f3a\u5931\u6216\u65e0\u6548\uff0c\u8bf7\u4ece\u5e94\u7528\u91cd\u65b0\u53d1\u8d77\u767b\u5f55\u3002",
    openApp: "\u6253\u5f00\u684c\u9762\u5e94\u7528",
    openAppRetryHint:
      "\u5982\u679c\u5e94\u7528\u672a\u81ea\u52a8\u6253\u5f00\uff0c\u8bf7\u70b9\u51fb\u4e0a\u65b9\u6309\u94ae\uff0c\u6216\u786e\u8ba4\u5e94\u7528\u5df2\u5b89\u88c5\u4e14\u5df2\u6ce8\u518c\u94fe\u63a5\u534f\u8bae\u3002",
  },
  forgot: {
    badge: "\u8d26\u53f7\u6062\u590d",
    backHelper: "\u51c6\u5907\u597d\u540e\u53ef\u8fd4\u56de\u767b\u5f55\u3002",
    description: "\u4f7f\u7528\u90ae\u7bb1\u6216\u624b\u673a\u53f7\u7533\u8bf7\u91cd\u7f6e\u9a8c\u8bc1\u7801\uff0c\u5e76\u8bbe\u7f6e\u65b0\u5bc6\u7801\u3002",
    emailMethod: "\u90ae\u7bb1\u627e\u56de",
    highlights: [
      "\u901a\u8fc7\u5df2\u9a8c\u8bc1\u90ae\u7bb1\u63a5\u6536\u91cd\u7f6e\u9a8c\u8bc1\u7801\u3002",
      "\u901a\u8fc7\u5df2\u9a8c\u8bc1\u624b\u673a\u53f7\u63a5\u6536\u91cd\u7f6e\u9a8c\u8bc1\u7801\u3002",
      "\u901a\u8fc7\u786e\u8ba4\u4e00\u4e2a\u5168\u65b0\u5bc6\u7801\u5b8c\u6210\u91cd\u7f6e\u3002",
    ],
    phoneMethod: "\u624b\u673a\u627e\u56de",
    startResetAction: "\u53d1\u9001\u91cd\u7f6e\u9a8c\u8bc1\u7801",
    submit: "\u91cd\u7f6e\u5bc6\u7801",
    title: "\u91cd\u7f6e\u5bc6\u7801",
  },
  login: {
    badge: "\u8eab\u4efd\u8ba4\u8bc1",
    createAccount: "\u521b\u5efa\u8d26\u53f7",
    description: "\u4f7f\u7528\u5df2\u4e3a\u8d26\u53f7\u542f\u7528\u7684\u65b9\u5f0f\u767b\u5f55\u3002",
    emailCodeMethod: "\u90ae\u7bb1\u9a8c\u8bc1\u7801",
    forgotPassword: "\u5fd8\u8bb0\u5bc6\u7801\uff1f",
    highlights: [
      "\u652f\u6301\u5bc6\u7801\u3001\u9a8c\u8bc1\u7801\u6216\u7b2c\u4e09\u65b9\u767b\u5f55\u3002",
      "\u4e5f\u53ef\u4f7f\u7528\u624b\u673a\u626b\u63cf\u4e8c\u7ef4\u7801\u767b\u5f55\u3002",
    ],
    needAccount: "\u8fd8\u6ca1\u6709\u8d26\u53f7\uff1f",
    passwordOnlyDescription: "\u8f93\u5165\u8d26\u53f7\u548c\u5bc6\u7801\u7ee7\u7eed\u3002",
    passwordOnlyHighlight: "\u5bc6\u7801\u767b\u5f55",
    passwordMethod: "\u5bc6\u7801",
    phoneCodeMethod: "\u624b\u673a\u9a8c\u8bc1\u7801",
    qrRailFormDescription: "",
    qrRailFormTitle: "\u8d26\u53f7\u767b\u5f55",
    sessionBridgeDescription: "\u4f7f\u7528\u7ec4\u7ec7\u8d26\u53f7\u767b\u5f55\u3002",
    sessionBridgeMethod: "\u5355\u70b9\u767b\u5f55",
    sessionBridgeSubmit: "\u7ee7\u7eed\u767b\u5f55",
    signIn: "\u767b\u5f55",
    title: "\u6b22\u8fce\u56de\u6765",
  },
  oauth: {
    dividerLabel: "\u7b2c\u4e09\u65b9\u767b\u5f55",
    providerContinueTemplate: "\u4f7f\u7528{provider}\u767b\u5f55",
    providerHintFallback: "\u7b2c\u4e09\u65b9\u767b\u5f55",
    providerHintTemplate: "",
  },
  organizationSelection: {
    administrationDescription: "\u7ba1\u7406\u5f53\u524d\u79df\u6237\u5de5\u4f5c\u7a7a\u95f4\u7684\u7ec4\u7ec7\u3001\u90e8\u95e8\u4e0e\u6210\u5458",
    administrationLabel: "\u79df\u6237\u7ba1\u7406",
    cancel: "\u53d6\u6d88",
    certifiedLabel: "\u5df2\u8ba4\u8bc1",
    description: "\u8bf7\u9009\u62e9\u4ee5\u4e2a\u4eba\u8d26\u53f7\u8fd8\u662f\u7ec4\u7ec7\u5de5\u4f5c\u7a7a\u95f4\u767b\u5f55\u3002",
    errorTitle: "\u9009\u62e9\u5931\u8d25\u3002",
    organizationDescription: "\u8bf7\u9009\u62e9\u7ec4\u7ec7\u5de5\u4f5c\u7a7a\u95f4\u767b\u5f55\uff0c\u4e2a\u4eba\u8d26\u53f7\u65e0\u6cd5\u8bbf\u95ee\u6b64\u5e94\u7528\u3002",
    organizationTitle: "\u9009\u62e9\u7ec4\u7ec7\u767b\u5f55",
    personalAccount: "\u4e2a\u4eba\u8d26\u53f7",
    personalDescription: "\u8bbf\u95ee\u4e2a\u4eba\u6570\u636e\u4e0e\u5e94\u7528",
    selecting: "\u6b63\u5728\u767b\u5f55...",
    tenantLabel: "\u79df\u6237",
    title: "\u9009\u62e9\u767b\u5f55\u65b9\u5f0f",
  },
  qr: {
    alt: "\u767b\u5f55\u4e8c\u7ef4\u7801",
    defaultDescription: "",
    defaultTitle: "\u626b\u7801\u767b\u5f55",
    entryUnavailable: "\u8be5\u4e8c\u7ef4\u7801\u5df2\u4e0d\u53ef\u7528\uff0c\u8bf7\u5237\u65b0\u684c\u9762\u7aef\u4e8c\u7ef4\u7801\u540e\u91cd\u65b0\u626b\u7801\u3002",
    errorHint: "\u5f53\u524d\u6682\u65f6\u65e0\u6cd5\u4f7f\u7528\u626b\u7801\u767b\u5f55\u3002",
    generateFailed: "\u52a0\u8f7d\u767b\u5f55\u4e8c\u7ef4\u7801\u5931\u8d25\u3002",
    missingPayload: "\u4e8c\u7ef4\u7801\u5185\u5bb9\u65e0\u6548\u3002",
    openAppHint: "",
    registerDescription: "\u4f7f\u7528\u624b\u673a\u626b\u7801\uff0c\u6309\u63d0\u793a\u7ee7\u7eed\u3002",
    registerTitle: "\u5728\u624b\u673a\u4e0a\u7ee7\u7eed",
    refresh: "\u5237\u65b0\u4e8c\u7ef4\u7801",
    scannedHint: "\u5df2\u626b\u7801\uff0c\u8bf7\u5728\u624b\u673a\u7aef\u5b8c\u6210\u767b\u5f55\u3002",
    steps: [
      "\u6253\u5f00\u624b\u673a\u4e0a\u7684\u5e94\u7528",
      "\u626b\u63cf\u5f53\u524d\u4e8c\u7ef4\u7801",
      "\u5728\u624b\u673a\u4e0a\u786e\u8ba4\u767b\u5f55",
    ],
    switchMode: "换一种扫码方式",
    status: {
      bindRequired: "\u9700\u8981\u7ed1\u5b9a\u8d26\u53f7",
      confirmed: "\u767b\u5f55\u5df2\u786e\u8ba4",
      error: "\u65e0\u6cd5\u83b7\u53d6\u4e8c\u7ef4\u7801\u72b6\u6001",
      expired: "\u4e8c\u7ef4\u7801\u5df2\u8fc7\u671f",
      failed: "\u626b\u7801\u767b\u5f55\u5931\u8d25",
      loading: "\u6b63\u5728\u51c6\u5907\u4e8c\u7ef4\u7801...",
      organizationSelectionRequired: "\u9700\u8981\u9009\u62e9\u7ec4\u7ec7",
      passwordRequired: "\u8bf7\u5728\u626b\u7801\u8bbe\u5907\u4e0a\u8f93\u5165\u5bc6\u7801",
      pending: "\u8bf7\u626b\u7801\u4ee5\u7ee7\u7eed",
      scanned: "\u4e8c\u7ef4\u7801\u5df2\u88ab\u626b\u63cf",
    },
    statusHint: {
      bindRequired: "\u8bf7\u5728\u626b\u7801\u8bbe\u5907\u4e0a\u7ed1\u5b9a\u6216\u521b\u5efa\u8d26\u53f7\uff0c\u4ee5\u5b8c\u6210\u684c\u9762\u7aef\u767b\u5f55\u3002",
      confirmed: "\u684c\u9762\u7aef\u767b\u5f55\u5df2\u786e\u8ba4\uff0c\u6b63\u5728\u8df3\u8f6c\u3002",
      expired: "\u4e8c\u7ef4\u7801\u5df2\u8fc7\u671f\uff0c\u8bf7\u5237\u65b0\u540e\u91cd\u8bd5\u3002",
      failed: "\u626b\u7801\u767b\u5f55\u5df2\u53d6\u6d88\u6216\u88ab\u62d2\u7edd\uff0c\u8bf7\u5237\u65b0\u540e\u91cd\u8bd5\u3002",
      organizationSelectionRequired: "\u8bf7\u5728\u626b\u7801\u8bbe\u5907\u4e0a\u9009\u62e9\u7ec4\u7ec7\uff0c\u4ee5\u5b8c\u6210\u684c\u9762\u7aef\u767b\u5f55\u3002",
      passwordRequired: "\u8bf7\u5728\u626b\u7801\u8bbe\u5907\u4e0a\u8f93\u5165\u5bc6\u7801\uff0c\u4ee5\u5b8c\u6210\u684c\u9762\u7aef\u767b\u5f55\u3002",
      scanned: "\u5df2\u626b\u7801\uff0c\u8bf7\u5728\u626b\u7801\u8bbe\u5907\u4e0a\u7ee7\u7eed\u64cd\u4f5c\u3002",
    },
    unavailable: "\u5f53\u524d\u6682\u65f6\u65e0\u6cd5\u4f7f\u7528\u626b\u7801\u767b\u5f55\u3002",
  },
  register: {
    administratorSectionTitle: "\u7ba1\u7406\u5458\u8d26\u53f7",
    badge: "\u521b\u5efa\u8d26\u53f7",
    backHelper: "\u5df2\u6709\u8d26\u53f7\uff1f",
    description: "\u4f7f\u7528\u5df2\u9a8c\u8bc1\u7684\u90ae\u7bb1\u6216\u624b\u673a\u53f7\u521b\u5efa\u8d26\u53f7\u3002",
    emailMethod: "\u90ae\u7bb1\u6ce8\u518c",
    enterpriseDescription: "\u521b\u5efa\u4f01\u4e1a\u5de5\u4f5c\u7a7a\u95f4\uff0c\u6ce8\u518c\u540e\u9700\u5b8c\u6210\u4f01\u4e1a\u8ba4\u8bc1\u3002",
    enterpriseSectionTitle: "\u4f01\u4e1a\u4fe1\u606f",
    enterpriseTitle: "\u521b\u5efa\u4f01\u4e1a\u8d26\u53f7",
    highlights: [
      "\u901a\u8fc7\u90ae\u7bb1\u9a8c\u8bc1\u7801\u786e\u8ba4\u5f52\u5c5e\u3002",
      "\u901a\u8fc7\u77ed\u4fe1\u9a8c\u8bc1\u7801\u786e\u8ba4\u624b\u673a\u53f7\u3002",
      "\u8bbe\u7f6e\u5bc6\u7801\u4ee5\u4fdd\u62a4\u8d26\u53f7\u5b89\u5168\u3002",
    ],
    legalNotice: "\u6ce8\u518c\u5373\u8868\u793a\u4f60\u540c\u610f\u300a\u670d\u52a1\u6761\u6b3e\u300b\u4e0e\u300a\u9690\u79c1\u653f\u7b56\u300b\u3002",
    personalDescription: "\u4f7f\u7528\u90ae\u7bb1\u6216\u624b\u673a\u53f7\u521b\u5efa\u4e2a\u4eba\u8d26\u53f7\u3002",
    personalTitle: "\u521b\u5efa\u8d26\u53f7",
    phoneMethod: "\u624b\u673a\u6ce8\u518c",
    submit: "\u6ce8\u518c",
    title: "\u521b\u5efa\u8d26\u53f7",
    usernameMethod: "\u7528\u6237\u540d\u6ce8\u518c",
  },
  service: {
    accountAlreadyExists: "\u8d26\u53f7\u5df2\u5b58\u5728\uff0c\u8bf7\u76f4\u63a5\u767b\u5f55\u6216\u66f4\u6362\u8d26\u53f7\u3002",
    accessTokenMissing: "\u7f3a\u5c11 Access Token\u3002",
    authTokenMissing: "\u7f3a\u5c11 Auth Token\u3002",
    checkQrStatusFailed: "\u5237\u65b0\u626b\u7801\u767b\u5f55\u72b6\u6001\u5931\u8d25\u3002",
    confirmQrCodeFailed: "\u786e\u8ba4\u626b\u7801\u767b\u5f55\u5931\u8d25\u3002",
    completeEmailCodeLoginFailed: "\u90ae\u7bb1\u9a8c\u8bc1\u7801\u767b\u5f55\u5931\u8d25\u3002",
    completeOAuthLoginFailed: "\u7b2c\u4e09\u65b9\u767b\u5f55\u5931\u8d25\u3002",
    completePhoneCodeLoginFailed: "\u624b\u673a\u9a8c\u8bc1\u7801\u767b\u5f55\u5931\u8d25\u3002",
    currentUserProfileLoadFailed: "\u52a0\u8f7d\u5f53\u524d\u7528\u6237\u4fe1\u606f\u5931\u8d25\u3002",
    generateQrCodeFailed: "\u751f\u6210\u767b\u5f55\u4e8c\u7ef4\u7801\u5931\u8d25\u3002",
    iamRuntimeAuthMethodName: "\u8eab\u4efd\u8ba4\u8bc1\u670d\u52a1",
    loginPolicyUnavailable: "\u5f53\u524d\u5e94\u7528\u6682\u4e0d\u53ef\u767b\u5f55\u3002",
    loginPolicyUnavailableHint: "\u5e94\u7528\u7684\u767b\u5f55\u7b56\u7565\u672a\u5f00\u542f\u6216\u65e0\u6cd5\u8bfb\u53d6\u3002\u8bf7\u8054\u7cfb\u7ba1\u7406\u5458\u540e\u91cd\u8bd5\u3002",
    organizationLoginRequired: "\u4f60\u767b\u5f55\u7684\u662f\u4e2a\u4eba\u8d26\u53f7\u4f1a\u8bdd\uff0c\u4f46\u6b64\u5e94\u7528\u9700\u8981\u7ec4\u7ec7\u8d26\u53f7\u4f1a\u8bdd\u3002\u82e5\u4f60\u5df2\u52a0\u5165\u7ec4\u7ec7\uff0c\u8bf7\u91cd\u65b0\u767b\u5f55\u6216\u8054\u7cfb\u7ba1\u7406\u5458\uff1b\u82e5\u5c1a\u672a\u52a0\u5165\uff0c\u8bf7\u8054\u7cfb\u7ba1\u7406\u5458\u5c06\u4f60\u52a0\u5165\u4e00\u4e2a\u5df2\u5f00\u901a\u7684\u7ec4\u7ec7\u3002",
    methodUnavailableTemplate: "\u5f53\u524d\u5e94\u7528\u5ba2\u6237\u7aef\u4e0d\u652f\u6301{name}\u3002",
    oauthAuthorizationUrlMissing: "\u7b2c\u4e09\u65b9\u767b\u5f55\u94fe\u63a5\u6682\u4e0d\u53ef\u7528\u3002",
    oauthProviderRequired: "\u8bf7\u9009\u62e9\u7b2c\u4e09\u65b9\u767b\u5f55\u65b9\u5f0f\u3002",
    qrCodeKeyMissing: "\u7f3a\u5c11\u4e8c\u7ef4\u7801 Key\u3002",
    registerFailed: "\u6ce8\u518c\u5931\u8d25\u3002",
    resetPasswordFailed: "\u91cd\u7f6e\u5bc6\u7801\u5931\u8d25\u3002",
    sendCodeFailed: "\u53d1\u9001\u9a8c\u8bc1\u7801\u5931\u8d25\u3002",
    signInFailed: "\u767b\u5f55\u5931\u8d25\u3002",
    startOAuthFailed: "\u7b2c\u4e09\u65b9\u767b\u5f55\u6682\u65f6\u65e0\u6cd5\u542f\u52a8\u3002",
    retry: "\u91cd\u8bd5",
    verifyCodeFailed: "\u6821\u9a8c\u9a8c\u8bc1\u7801\u5931\u8d25\u3002",
  },
  signOut: {
    backToHome: "\u8fd4\u56de\u9996\u9875",
    backToLogin: "\u91cd\u65b0\u767b\u5f55",
    badge: "\u8d26\u53f7\u5b89\u5168",
    description: "\u5f53\u524d\u6d4f\u89c8\u5668\u7684\u767b\u5f55\u4f1a\u8bdd\u5df2\u7ed3\u675f\uff0c\u8bf7\u91cd\u65b0\u767b\u5f55\u3002",
    signingOut: "\u6b63\u5728\u9000\u51fa\u5f53\u524d\u8d26\u53f7\u2026",
    title: "\u5df2\u9000\u51fa\u767b\u5f55",
    workingTitle: "\u6b63\u5728\u9000\u51fa\u767b\u5f55",
  },
  toasts: {
    codeSent: "\u9a8c\u8bc1\u7801\u5df2\u53d1\u9001\u3002",
    passwordResetSuccess: "\u5bc6\u7801\u91cd\u7f6e\u6210\u529f\u3002",
    registerSuccess: "\u6ce8\u518c\u6210\u529f\u3002",
    resetCodeSent: "\u91cd\u7f6e\u9a8c\u8bc1\u7801\u5df2\u53d1\u9001\u3002",
  },
  validation: {
    accountRequired: "\u8bf7\u8f93\u5165\u8d26\u53f7\u3002",
    confirmPasswordRequired: "\u8bf7\u518d\u6b21\u8f93\u5165\u5bc6\u7801\u3002",
    emailRequired: "\u8bf7\u8f93\u5165\u90ae\u7bb1\u3002",
    invalidEmail: "\u8bf7\u8f93\u5165\u6709\u6548\u7684\u90ae\u7bb1\u5730\u5740\u3002",
    invalidPhone: "\u8bf7\u8f93\u5165\u6709\u6548\u7684\u624b\u673a\u53f7\u7801\u3002",
    newPasswordRequired: "\u8bf7\u8f93\u5165\u65b0\u5bc6\u7801\u3002",
    oauthProviderNotConfigured: "\u8be5\u7b2c\u4e09\u65b9\u767b\u5f55\u65b9\u5f0f\u6682\u4e0d\u53ef\u7528\u3002",
    passwordRequired: "\u8bf7\u8f93\u5165\u5bc6\u7801\u3002",
    passwordsDoNotMatch: "\u4e24\u6b21\u8f93\u5165\u7684\u5bc6\u7801\u4e0d\u4e00\u81f4\u3002",
    phoneRequired: "\u8bf7\u8f93\u5165\u624b\u673a\u53f7\u3002",
    usernameRequired: "\u8bf7\u8f93\u5165\u7528\u6237\u540d\u3002",
    verificationCodeRequired: "\u8bf7\u8f93\u5165\u9a8c\u8bc1\u7801\u3002",
  },
};

export const SDKWORK_AUTH_I18N_NAMESPACE = "iam.auth";

const SDKWORK_AUTH_MESSAGES: Record<SdkworkAuthLocale, SdkworkAuthMessages> = {
  "en-US": EN_US_MESSAGES,
  "zh-CN": ZH_CN_MESSAGES,
};

export function normalizeSdkworkAuthLocale(locale?: string | null): SdkworkAuthLocale {
  return normalizeSdkworkLocale(locale);
}

export const SDKWORK_AUTH_I18N_CATALOG = createSdkworkMessageCatalog<SdkworkAuthMessages>({
  defaultLocale: "en-US",
  locales: SDKWORK_AUTH_MESSAGES,
  namespace: SDKWORK_AUTH_I18N_NAMESPACE,
});

export function assertSdkworkAuthI18nCatalogParity(): void {
  assertSdkworkCatalogLocaleParity(SDKWORK_AUTH_I18N_CATALOG);
}

export function createSdkworkAuthMessages(
  locale?: string | null,
): SdkworkAuthMessages {
  return SDKWORK_AUTH_I18N_CATALOG.resolveMessages(locale);
}
