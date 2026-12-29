package com.sdkwork.iam.app.sdk

data class SdkWorkCommandData(
    val accepted: Boolean,
    val resourceId: String? = null,
    val status: String? = null
)
