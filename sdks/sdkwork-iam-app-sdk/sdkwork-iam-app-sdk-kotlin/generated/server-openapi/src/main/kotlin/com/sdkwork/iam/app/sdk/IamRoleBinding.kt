package com.sdkwork.iam.app.sdk

data class IamRoleBinding(
    val id: String,
    val tenantId: String,
    val organizationId: String,
    val roleId: String,
    val roleCode: String,
    val principalKind: String,
    val principalId: String,
    val principalDisplayName: String? = null,
    val principalUsername: String? = null,
    val scopeKind: String,
    val scopeId: String,
    val effect: String,
    val status: String,
    val dataScopeKind: String,
    val effectiveFrom: String,
    val effectiveTo: String
)
