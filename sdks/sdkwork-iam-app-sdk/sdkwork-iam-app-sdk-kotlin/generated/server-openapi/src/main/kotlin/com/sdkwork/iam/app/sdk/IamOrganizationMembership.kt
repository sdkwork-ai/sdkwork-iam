package com.sdkwork.iam.app.sdk

data class IamOrganizationMembership(
    val id: String? = null,
    val userId: String,
    val membershipId: String,
    val organizationId: String,
    val tenantId: String? = null,
    val membershipKind: String,
    val status: String,
    val username: String? = null,
    val displayName: String? = null,
    val email: String? = null,
    val phone: String? = null
)
