package com.sdkwork.iam.app.sdk

data class IamPersonaCatalog(
    val version: String,
    val roles: List<IamPersonaRole>,
    val interests: List<IamPersonaInterest>
)
