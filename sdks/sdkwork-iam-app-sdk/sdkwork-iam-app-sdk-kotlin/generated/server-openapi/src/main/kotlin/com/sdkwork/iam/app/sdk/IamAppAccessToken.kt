package com.sdkwork.iam.app.sdk

data class IamAppAccessToken(
    val accessToken: String,
    val authToken: String,
    val expiresAt: String,
    val appId: String,
    val installationId: String,
    val organizationId: String? = null,
    val ownershipScope: String,
    val sessionId: String? = null,
    val environment: String? = null
)
