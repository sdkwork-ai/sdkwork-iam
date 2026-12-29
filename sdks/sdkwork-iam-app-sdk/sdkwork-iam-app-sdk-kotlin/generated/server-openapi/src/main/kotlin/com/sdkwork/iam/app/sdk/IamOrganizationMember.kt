package com.sdkwork.iam.app.sdk

data class IamOrganizationMember(
    val userId: String,
    val membershipId: String,
    val displayName: String? = null,
    val username: String? = null,
    val email: String? = null,
    val membershipKind: String,
    val status: String,
    val isPrimary: Boolean
)
