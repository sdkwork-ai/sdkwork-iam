package com.sdkwork.iam.app.sdk

data class AuthorizationsCreateRequest(
    val clientId: String,
    val responseType: String,
    val redirectUri: String,
    val scope: String,
    val state: String,
    val codeChallenge: String,
    val codeChallengeMethod: String,
    val tenantId: String? = null
)
