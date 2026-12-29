package com.sdkwork.iam.app.sdk

data class IamUserPersona(
    val role: String,
    val interests: List<String>,
    val promptDismissed: Boolean,
    val hasSelection: Boolean,
    val catalogVersion: String,
    val updatedAt: String
)
