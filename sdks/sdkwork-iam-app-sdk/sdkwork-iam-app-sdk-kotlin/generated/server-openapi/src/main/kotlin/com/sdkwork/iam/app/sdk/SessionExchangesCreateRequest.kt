package com.sdkwork.iam.app.sdk

data class SessionExchangesCreateRequest(
    val clientId: String,
    val authorizationCode: String,
    val codeVerifier: String? = null,
    val redirectUri: String,
    val surface: String? = null,
    val clientSecret: String? = null,
    val deviceId: String? = null
)
