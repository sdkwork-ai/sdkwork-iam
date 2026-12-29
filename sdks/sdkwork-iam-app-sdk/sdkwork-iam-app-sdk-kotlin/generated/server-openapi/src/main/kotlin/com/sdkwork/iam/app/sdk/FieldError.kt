package com.sdkwork.iam.app.sdk

data class FieldError(
    val field_: String,
    val message: String,
    val code: Int? = null,
    val i18nKey: String? = null,
    val params: Map<String, String>? = null
)
