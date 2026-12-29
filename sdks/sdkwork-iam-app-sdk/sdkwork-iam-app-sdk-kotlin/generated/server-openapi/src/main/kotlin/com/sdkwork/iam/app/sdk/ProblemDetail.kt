package com.sdkwork.iam.app.sdk

data class ProblemDetail(
    val type: String,
    val title: String,
    val status: Int,
    val detail: String? = null,
    val instance: String? = null,
    val code: Int,
    val traceId: String,
    val i18nKey: String? = null,
    val locale: String? = null,
    val errors: List<FieldError>? = null
)
