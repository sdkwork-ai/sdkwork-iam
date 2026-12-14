import type { SdkworkIamAccountBindingAdminMessages } from "../../../../types/account-binding-admin-messages";

export const sdkworkIamAccountBindingAdminMessages: SdkworkIamAccountBindingAdminMessages = {
  common: {
    loadError: "账号绑定策略加载失败。",
    saveError: "账号绑定策略保存失败。",
    savePolicy: "保存策略",
  },
  loginBinding: {
    customOauthHint: "填写提供方编码（如 google、github），保存为独立 OAuth 绑定渠道，后续可随时增加；请确保该提供方已开启 OAuth 登录。",
    customOauthLabel: "其他 OAuth 绑定渠道",
    customOauthPlaceholder: "google、github（逗号分隔）",
    description:
      "配置登录或注册完成后必须补齐的身份绑定。未满足时不会签发会话，用户需先完成绑定再继续登录或注册。",
    email: "强制绑定邮箱（验证码验证）",
    loginHint: "以下渠道在每次登录完成后校验，已有绑定会自动跳过。",
    loginTitle: "登录时强制绑定",
    phone: "强制绑定手机号（验证码验证）",
    registerHint: "以下渠道在注册完成后校验，新账号需先补齐绑定才能进入应用。",
    registerTitle: "注册时强制绑定",
    title: "登录与注册强制绑定",
    wechat: "强制扫码绑定微信",
  },
  contactBinding: {
    allowEmailBinding: "允许绑定邮箱",
    allowEmailChange: "允许修改邮箱",
    allowEmailUnbind: "允许解绑邮箱",
    allowPhoneBinding: "允许绑定手机号",
    allowPhoneChange: "允许修改手机号",
    allowPhoneUnbind: "允许解绑手机号",
    description: "控制终端用户是否可以绑定或解绑邮箱和手机号身份。",
    enableContactBinding: "启用联系方式绑定",
    requireVerification: "绑定或修改时要求验证码",
    title: "联系方式绑定",
  },
  oauthBinding: {
    allowSelfServiceLink: "允许用户自助关联 OAuth 账号",
    allowSelfServiceUnlink: "允许用户自助解除 OAuth 关联",
    allowedProvidersLabel: "允许的提供方编码",
    allowedProvidersPlaceholder: "github、wechat、google",
    description: "OAuth 关联使用提供方授权流程。启用 OAuth 绑定后，用户可以查看已关联账号。",
    enableOauthBinding: "启用 OAuth 账号绑定",
    title: "OAuth 绑定",
  },
  oauthLogin: {
    allowAutoRegistration: "允许新 OAuth 用户自动注册",
    allowedProvidersLabel: "允许的登录提供方编码",
    allowedProvidersPlaceholder: "wechat、google、twitter（留空表示使用所有已配置提供方）",
    description: "OAuth 登录会在登录页展示第三方登录入口。提供方还需在 IAM OAuth 集成或本地 OAuth 环境变量中配置。",
    enableOauthLogin: "启用 OAuth 登录",
    enableWechatOfficialAccountLogin: "开启公众号授权登录",
    accountAssociation: {
      autoLinkVerifiedContact:
        "提供方已验证联系方式与现有账号一致时，直接关联并登录（关闭后需先验证联系方式归属）",
      channelEmail: "邮箱验证",
      channelLabel: "关联验证方式",
      channelPhone: "手机号验证",
      description:
        "开启后，公众号、小程序或其它 OAuth 登录可关联已有账号，保证多端共用同一套用户体系。手机号可由提供方直接断言；邮箱必须通过验证码证明归属。应用级配置可在应用中心覆盖本租户默认值。",
      enableAssociation: "启用关联已有账号",
      requireContactBinding: "未获取到可信联系方式时必须先验证后关联",
      title: "账号关联",
    },
    title: "OAuth 登录",
  },
};
