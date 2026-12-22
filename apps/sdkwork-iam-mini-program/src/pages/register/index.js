/**
 * Registration page.
 *
 * Collects account, verification code, password and confirmation, validates the
 * two client-side rules that must never cost a round trip (the passwords match and
 * the length floor), then calls the runtime's auth port. The server owns the real
 * policy; its refusal is what the page shows when the two disagree.
 */

const {
  IAM_MP_PAGE_PATHS,
  getIamMpRuntime,
  resolveIamMpMessage,
} = require("../../runtime/iam-app");

const MIN_PASSWORD_LENGTH = 8;

Page({
  data: {
    account: "",
    accountLabel: "",
    accountPlaceholder: "",
    accountScopeConfigured: false,
    accountScopeUnavailable: false,
    accountType: "personal",
    accountTypeLocked: false,
    accountTypeEnterprise: "",
    accountTypeLabel: "",
    accountTypePersonal: "",
    code: "",
    codeLabel: "",
    codePlaceholder: "",
    confirm: "",
    confirmLabel: "",
    confirmPlaceholder: "",
    done: false,
    doneText: "",
    errorText: "",
    organizationName: "",
    organizationNameLabel: "",
    organizationNamePlaceholder: "",
    password: "",
    passwordLabel: "",
    passwordPlaceholder: "",
    pending: false,
    pendingText: "",
    policyReady: false,
    registerAgainText: "",
    sendCodeText: "",
    sending: false,
    showAccountTypeChoices: false,
    title: "",
    toLoginText: "",
  },

  onLoad(options) {
    const requestedAccountType = options && (options.accountType || options.account_type);
    const lockedAccountType = requestedAccountType === "personal" || requestedAccountType === "enterprise"
      ? requestedAccountType
      : "";
    this.lockedAccountType = lockedAccountType;
    const t = (key) => resolveIamMpMessage(this.locale(), key);
    wx.setNavigationBarTitle({ title: t("register.title") });
    this.setData({
      accountLabel: t("register.account"),
      accountPlaceholder: t("register.accountPlaceholder"),
      accountType: lockedAccountType || "personal",
      accountTypeLocked: Boolean(lockedAccountType),
      accountTypeEnterprise: t("register.accountTypeEnterprise"),
      accountTypeLabel: t("register.accountType"),
      accountTypePersonal: t("register.accountTypePersonal"),
      codeLabel: t("register.code"),
      codePlaceholder: t("register.codePlaceholder"),
      confirmLabel: t("register.confirm"),
      confirmPlaceholder: t("register.confirmPlaceholder"),
      doneText: t("register.done"),
      passwordLabel: t("register.password"),
      passwordPlaceholder: t("register.passwordPlaceholder"),
      organizationNameLabel: t("register.organizationName"),
      organizationNamePlaceholder: t("register.organizationNamePlaceholder"),
      pendingText: t("register.pending"),
      registerAgainText: t("register.registerAgain"),
      sendCodeText: t("register.sendCode"),
      title: t("register.title"),
      toLoginText: t("register.toLogin"),
    });
    if (!getApp().globalData.runtimeReady) {
      this.setData({ errorText: t("common.runtimeUnavailable"), policyReady: true });
      return;
    }
    void this.loadAccountScopePolicy();
  },

  async loadAccountScopePolicy() {
    const t = (key) => resolveIamMpMessage(this.locale(), key);
    try {
      const policy = await getIamMpRuntime().auth.getAccountScopePolicy();
      if (!policy) {
        this.setData({
          accountScopeConfigured: false,
          accountType: this.lockedAccountType || this.data.accountType,
          policyReady: true,
          showAccountTypeChoices: false,
        });
        return;
      }
      let allowed = [];
      if (policy.personalRegistrationEnabled) allowed.push("personal");
      if (policy.enterpriseRegistrationEnabled) allowed.push("enterprise");
      if (this.lockedAccountType) {
        allowed = allowed.filter((accountType) => accountType === this.lockedAccountType);
      }
      if (allowed.length === 0) {
        this.setData({
          accountScopeConfigured: true,
          accountScopeUnavailable: true,
          errorText: t("register.unavailable"),
          policyReady: true,
          showAccountTypeChoices: false,
        });
        return;
      }
      this.setData({
        accountScopeConfigured: true,
        accountScopeUnavailable: false,
        accountType: this.lockedAccountType || (allowed.includes(this.data.accountType) ? this.data.accountType : allowed[0]),
        policyReady: true,
        showAccountTypeChoices: !this.lockedAccountType && allowed.length > 1,
      });
    } catch {
      this.setData({
        accountScopeUnavailable: true,
        errorText: t("register.unavailable"),
        policyReady: true,
        showAccountTypeChoices: false,
      });
    }
  },

  locale() {
    return getApp().globalData.runtimeReady ? getIamMpRuntime().locale : "zh-CN";
  },

  onAccountInput(event) {
    this.setData({ account: event.detail.value });
  },
  onCodeInput(event) {
    this.setData({ code: event.detail.value });
  },
  onPasswordInput(event) {
    this.setData({ password: event.detail.value });
  },
  onOrganizationNameInput(event) {
    this.setData({ organizationName: event.detail.value });
  },
  onSelectAccountType(event) {
    if (this.lockedAccountType) return;
    const accountType = event.currentTarget.dataset.accountType;
    if (this.data.pending || (accountType !== "personal" && accountType !== "enterprise")) return;
    this.setData({ accountType, errorText: "" });
  },
  onConfirmInput(event) {
    this.setData({ confirm: event.detail.value });
  },

  async onSendCode() {
    if (this.data.sending || !this.data.account.trim()) return;
    const t = (key) => resolveIamMpMessage(this.locale(), key);
    this.setData({ errorText: "", sending: true });
    try {
      await getIamMpRuntime().auth.requestVerificationCode({
        account: this.data.account,
        scene: "REGISTER",
      });
    } catch (error) {
      this.setData({
        errorText: error && error.message ? error.message : t("error.sendCodeFailed"),
      });
    } finally {
      this.setData({ sending: false });
    }
  },

  async onSubmit() {
    if (this.data.pending || this.data.accountScopeUnavailable || !this.data.policyReady) return;
    const t = (key) => resolveIamMpMessage(this.locale(), key);
    if (!this.data.account.trim()) {
      this.setData({ errorText: t("error.accountRequired") });
      return;
    }
    if (!this.data.code.trim()) {
      this.setData({ errorText: t("error.codeRequired") });
      return;
    }
    if (this.data.password.length < MIN_PASSWORD_LENGTH) {
      this.setData({ errorText: t("error.passwordTooShort") });
      return;
    }
    if (this.data.password !== this.data.confirm) {
      this.setData({ errorText: t("error.passwordMismatch") });
      return;
    }
    if (this.data.accountScopeConfigured && this.data.accountType === "enterprise"
      && !this.data.organizationName.trim()) {
      this.setData({ errorText: t("error.organizationNameRequired") });
      return;
    }
    this.setData({ errorText: "", pending: true });
    try {
      const result = await getIamMpRuntime().auth.register({
        ...(this.data.accountScopeConfigured ? { accountType: this.data.accountType } : {}),
        ...(this.data.accountType === "enterprise"
          ? { organizationName: this.data.organizationName.trim() }
          : {}),
        password: this.data.password,
        username: this.data.account,
        verificationCode: this.data.code,
      });
      if (result.kind === "loginContextSelectionRequired") {
        getIamMpRuntime().navigation.navigateTo(IAM_MP_PAGE_PATHS.contextSelection);
        return;
      }
      const scanLoginContext = getApp().globalData.scanLoginContext;
      if (scanLoginContext) {
        await getIamMpRuntime().auth.completeQrLogin({
          ...(scanLoginContext.pollSecret ? { pollSecret: scanLoginContext.pollSecret } : {}),
          ...(scanLoginContext.scanToken ? { scanToken: scanLoginContext.scanToken } : {}),
          sessionKey: scanLoginContext.sessionKey,
        });
        getApp().globalData.scanLoginContext = undefined;
      }
      this.setData({ done: true });
    } catch (error) {
      this.setData({
        errorText: error && error.message ? error.message : t("error.registerFailed"),
      });
    } finally {
      this.setData({ pending: false });
    }
  },

  onRegisterAgain() {
    this.setData({ code: "", confirm: "", done: false, organizationName: "", password: "" });
  },

  onBackToLogin() {
    getIamMpRuntime().navigation.reLaunch(IAM_MP_PAGE_PATHS.login);
  },
});
