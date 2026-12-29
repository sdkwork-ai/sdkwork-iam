package com.sdkwork.iam.app.sdk

data class OauthPhoneBindingVerificationCodeRequestCommand(
    val continuationToken: String,
    val channel: String? = null,
    val phone: String? = null,
    val email: String? = null
)
