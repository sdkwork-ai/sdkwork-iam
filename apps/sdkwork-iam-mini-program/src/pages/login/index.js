const {
  IAM_MP_PAGE_PATHS,
  getIamMpRuntime,
  resolveIamMpMessage,
} = require("../../runtime/iam-app");

Page({
  data: {
    account: "",
    accountLabel: "",
    accountPlaceholder: "",
    actionText: "",
    errorText: "",
    orText: "",
    password: "",
    passwordLabel: "",
    passwordPlaceholder: "",
    passwordVisible: false,
    passwordVisibilityText: "",
    showPasswordText: "",
    hidePasswordText: "",
    pending: false,
    pendingMode: "",
    pendingText: "",
    title: "",
    toForgot: "",
    toRegister: "",
    wechatText: "",
  },

  onLoad(options) {
    const app = getApp();
    let sessionKey = options && (options.session_key || options.sessionKey);
    let purpose = options && options.purpose;
    let scanToken = options && (options.scan_token || options.scanToken);
    let pollSecret = options && (options.poll_secret || options.pollSecret || "");
    // getwxacodeunlimit cannot put a query on `page`; the code's 32-char
    // scene carries `<L|R><sessionKey>` and the session key is the scanner
    // credential for this mode. URL Link mode still passes the query fields.
    let scene = options && options.scene ? String(options.scene) : "";
    if (scene) {
      try {
        scene = decodeURIComponent(scene);
      } catch (error) {
        // Keep the raw scene when it is not percent-encoded.
      }
      const prefix = scene.charAt(0);
      if (prefix === "L" || prefix === "R") {
        sessionKey = scene.slice(1);
        purpose = prefix === "R" ? "register" : "login";
        scanToken = sessionKey;
      }
    }
    this.scanLoginPurpose = purpose || "login";
    if (sessionKey) {
      this.scanLoginContext = {
        pollSecret,
        scanToken,
        sessionKey: decodeURIComponent(sessionKey),
      };
      // Keep the context for the context-selection page: that page completes
      // the login after the person chooses an organization.
      app.globalData.scanLoginContext = this.scanLoginContext;
    }
    const locale = app.globalData.runtimeReady ? getIamMpRuntime().locale : "zh-CN";
    const t = (key) => resolveIamMpMessage(locale, key);
    wx.setNavigationBarTitle({ title: t("login.title") });
    this.setData({
      accountLabel: t("login.account"),
      accountPlaceholder: t("login.account"),
      actionText: t("login.action"),
      orText: t("login.or"),
      passwordLabel: t("login.password"),
      passwordPlaceholder: t("login.password"),
      passwordVisibilityText: t("login.passwordVisible"),
      showPasswordText: t("login.passwordVisible"),
      hidePasswordText: t("login.passwordHidden"),
      pendingText: t("login.pending"),
      title: t("login.title"),
      toForgot: t("login.toForgot"),
      toRegister: t("login.toRegister"),
      wechatText: t("login.wechat"),
    });

    if (!app.globalData.runtimeReady) {
      this.setData({ errorText: app.globalData.runtimeError || t("common.runtimeUnavailable") });
    } else if (this.scanLoginContext) {
      if (this.scanLoginPurpose === "register") {
        getIamMpRuntime().navigation.navigateTo(IAM_MP_PAGE_PATHS.register);
        return;
      }
      void this.completeScanLoginIfNeeded();
    }
  },

  async completeScanLoginIfNeeded() {
    const context = this.scanLoginContext || getApp().globalData.scanLoginContext;
    if (!context) return;
    const runtime = getIamMpRuntime();
    if (!runtime.auth.isAuthenticated()) return;
    try {
      await runtime.auth.completeQrLogin({
        ...(context.pollSecret ? { pollSecret: context.pollSecret } : {}),
        ...(context.scanToken ? { scanToken: context.scanToken } : {}),
        sessionKey: context.sessionKey,
      });
      this.scanLoginContext = undefined;
      getApp().globalData.scanLoginContext = undefined;
      wx.showToast({ icon: "success", title: "登录成功" });
    } catch (error) {
      this.setData({
        errorText: (error && error.message) || "扫码授权失败，请重新扫码",
      });
    }
  },

  onAccountInput(event) {
    this.setData({ account: event.detail.value, errorText: "" });
  },

  onPasswordInput(event) {
    this.setData({ password: event.detail.value, errorText: "" });
  },

  onTogglePassword() {
    const visible = !this.data.passwordVisible;
    this.setData({
      passwordVisible: visible,
      passwordVisibilityText: this.data.passwordVisible ? this.data.hidePasswordText : this.data.showPasswordText,
    });
  },

  async completeLogin(result) {
    if (result.kind === "loginContextSelectionRequired") {
      getIamMpRuntime().navigation.navigateTo(IAM_MP_PAGE_PATHS.contextSelection);
      return;
    }
    await this.completeScanLoginIfNeeded();
    getIamMpRuntime().navigation.reLaunch(IAM_MP_PAGE_PATHS.tenantOverview);
  },

  async onSubmit() {
    if (this.data.pending) return;
    const t = (key) => resolveIamMpMessage(this.locale(), key);
    const account = this.data.account.trim();
    if (!account) {
      this.setData({ errorText: t("error.accountRequired") });
      return;
    }
    if (!this.data.password) {
      this.setData({ errorText: t("error.passwordRequired") });
      return;
    }
    this.setData({ errorText: "", pending: true, pendingMode: "password" });
    try {
      await this.completeLogin(await getIamMpRuntime().auth.loginPassword({
        password: this.data.password,
        username: account,
      }));
    } catch (error) {
      this.setData({ errorText: error?.message || t("error.signInFailed") });
    } finally {
      this.setData({ pending: false, pendingMode: "" });
    }
  },

  async onWechatLogin() {
    if (this.data.pending) return;
    const t = (key) => resolveIamMpMessage(this.locale(), key);
    this.setData({ errorText: "", pending: true, pendingMode: "wechat" });
    try {
      await this.completeLogin(await getIamMpRuntime().auth.loginWechat());
    } catch (error) {
      this.setData({ errorText: error?.message || t("error.signInFailed") });
    } finally {
      this.setData({ pending: false, pendingMode: "" });
    }
  },

  onRegister() {
    getIamMpRuntime().navigation.navigateTo(IAM_MP_PAGE_PATHS.register);
  },

  onForgot() {
    getIamMpRuntime().navigation.navigateTo(IAM_MP_PAGE_PATHS.forgotPassword);
  },

  locale() {
    return getApp().globalData.runtimeReady ? getIamMpRuntime().locale : "zh-CN";
  },
});
