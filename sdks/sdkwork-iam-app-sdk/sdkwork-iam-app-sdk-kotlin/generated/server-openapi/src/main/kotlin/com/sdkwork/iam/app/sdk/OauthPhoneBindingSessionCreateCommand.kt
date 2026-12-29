package com.sdkwork.iam.app.sdk

data class OauthPhoneBindingSessionCreateCommand(
    val continuationToken: String,
    val channel: String? = null,
    val phone: String? = null,
    val email: String? = null,
    val verificationCode: String,
    val surfaceCode: String? = null,
    val deviceId: String? = null
)
