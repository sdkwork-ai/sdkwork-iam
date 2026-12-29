package com.sdkwork.iam.app.sdk

data class WechatMiniProgramSessionCreateCommand(
    val jsCode: String,
    val phoneCode: String? = null,
    val providerCode: String? = null,
    val surfaceCode: String? = null,
    val deviceId: String? = null,
    val loginScope: String? = null
)
