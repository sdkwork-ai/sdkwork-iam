package com.sdkwork.iam.app.sdk

data class IamPersonaInterest(
    val code: String,
    val sortOrder: Int,
    val labels: Map<String, String>
)
