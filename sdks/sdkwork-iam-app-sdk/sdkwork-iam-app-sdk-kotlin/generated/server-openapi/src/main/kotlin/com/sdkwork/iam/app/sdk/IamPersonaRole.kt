package com.sdkwork.iam.app.sdk

data class IamPersonaRole(
    val code: String,
    val iamRoleCode: String? = null,
    val sortOrder: Int,
    val labels: Map<String, String>,
    val descriptions: Map<String, String>
)
