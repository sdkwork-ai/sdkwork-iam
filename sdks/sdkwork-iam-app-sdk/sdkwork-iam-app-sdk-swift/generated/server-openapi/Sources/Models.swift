import Foundation

public struct SdkWorkApiResponse: Codable {
    public let code: Int?
    public let data: Any?
    public let traceId: String?


    public init(code: Int? = nil, data: Any? = nil, traceId: String? = nil) {
        self.code = code
        self.data = data
        self.traceId = traceId
    }
}

public struct SdkWorkResourceData: Codable {
    public let item: [String: Any]?


    public init(item: [String: Any]? = nil) {
        self.item = item
    }
}

public struct SdkWorkPageData: Codable {
    public let items: [[String: Any]]?
    public let pageInfo: PageInfo?


    public init(items: [[String: Any]]? = nil, pageInfo: PageInfo? = nil) {
        self.items = items
        self.pageInfo = pageInfo
    }
}

public struct SdkWorkCommandData: Codable {
    public let accepted: Bool?
    public let resourceId: String?
    public let status: String?


    public init(accepted: Bool? = nil, resourceId: String? = nil, status: String? = nil) {
        self.accepted = accepted
        self.resourceId = resourceId
        self.status = status
    }
}

public struct PageInfo: Codable {
    public let mode: String?
    public let page: Int?
    public let pageSize: Int?
    public let totalItems: String?
    public let totalPages: Int?
    public let nextCursor: String?
    public let hasMore: Bool?


    public init(mode: String? = nil, page: Int? = nil, pageSize: Int? = nil, totalItems: String? = nil, totalPages: Int? = nil, nextCursor: String? = nil, hasMore: Bool? = nil) {
        self.mode = mode
        self.page = page
        self.pageSize = pageSize
        self.totalItems = totalItems
        self.totalPages = totalPages
        self.nextCursor = nextCursor
        self.hasMore = hasMore
    }
}

public struct ProblemDetail: Codable {
    public let type: String?
    public let title: String?
    public let status: Int?
    public let detail: String?
    public let instance: String?
    public let code: Int?
    public let traceId: String?
    public let i18nKey: String?
    public let locale: String?
    public let errors: [FieldError]?


    public init(type: String? = nil, title: String? = nil, status: Int? = nil, detail: String? = nil, instance: String? = nil, code: Int? = nil, traceId: String? = nil, i18nKey: String? = nil, locale: String? = nil, errors: [FieldError]? = nil) {
        self.type = type
        self.title = title
        self.status = status
        self.detail = detail
        self.instance = instance
        self.code = code
        self.traceId = traceId
        self.i18nKey = i18nKey
        self.locale = locale
        self.errors = errors
    }
}

public struct FieldError: Codable {
    public let field: String?
    public let message: String?
    public let code: Int?
    public let i18nKey: String?
    public let params: [String: String]?


    public init(field: String? = nil, message: String? = nil, code: Int? = nil, i18nKey: String? = nil, params: [String: String]? = nil) {
        self.field = field
        self.message = message
        self.code = code
        self.i18nKey = i18nKey
        self.params = params
    }
}

public struct SdkWorkResourceResponse: Codable {
    public let code: Int?
    public let data: Any?
    public let traceId: String?


    public init(code: Int? = nil, data: Any? = nil, traceId: String? = nil) {
        self.code = code
        self.data = data
        self.traceId = traceId
    }
}

public struct SdkWorkListResponse: Codable {
    public let code: Int?
    public let data: Any?
    public let traceId: String?


    public init(code: Int? = nil, data: Any? = nil, traceId: String? = nil) {
        self.code = code
        self.data = data
        self.traceId = traceId
    }
}

public struct SdkWorkCommandResponse: Codable {
    public let code: Int?
    public let data: Any?
    public let traceId: String?


    public init(code: Int? = nil, data: Any? = nil, traceId: String? = nil) {
        self.code = code
        self.data = data
        self.traceId = traceId
    }
}

public struct IamAppAccessTokenCreateCommand: Codable {
    public let appId: String?
    public let installationId: String?
    public let instanceKey: String?
    public let environment: String?
    public let ownershipScope: String?


    public init(appId: String? = nil, installationId: String? = nil, instanceKey: String? = nil, environment: String? = nil, ownershipScope: String? = nil) {
        self.appId = appId
        self.installationId = installationId
        self.instanceKey = instanceKey
        self.environment = environment
        self.ownershipScope = ownershipScope
    }
}

public struct IamAppAccessToken: Codable {
    public let accessToken: String?
    public let authToken: String?
    public let expiresAt: String?
    public let appId: String?
    public let installationId: String?
    public let organizationId: String?
    public let ownershipScope: String?
    public let sessionId: String?
    public let environment: String?


    public init(accessToken: String? = nil, authToken: String? = nil, expiresAt: String? = nil, appId: String? = nil, installationId: String? = nil, organizationId: String? = nil, ownershipScope: String? = nil, sessionId: String? = nil, environment: String? = nil) {
        self.accessToken = accessToken
        self.authToken = authToken
        self.expiresAt = expiresAt
        self.appId = appId
        self.installationId = installationId
        self.organizationId = organizationId
        self.ownershipScope = ownershipScope
        self.sessionId = sessionId
        self.environment = environment
    }
}

public struct IamAppAccessTokenResponse: Codable {
    public let code: Int?
    public let data: Any?
    public let traceId: String?


    public init(code: Int? = nil, data: Any? = nil, traceId: String? = nil) {
        self.code = code
        self.data = data
        self.traceId = traceId
    }
}

public struct IamPersonaRole: Codable {
    public let code: String?
    public let iamRoleCode: String?
    public let sortOrder: Int?
    public let labels: [String: String]?
    public let descriptions: [String: String]?


    public init(code: String? = nil, iamRoleCode: String? = nil, sortOrder: Int? = nil, labels: [String: String]? = nil, descriptions: [String: String]? = nil) {
        self.code = code
        self.iamRoleCode = iamRoleCode
        self.sortOrder = sortOrder
        self.labels = labels
        self.descriptions = descriptions
    }
}

public struct IamPersonaInterest: Codable {
    public let code: String?
    public let sortOrder: Int?
    public let labels: [String: String]?


    public init(code: String? = nil, sortOrder: Int? = nil, labels: [String: String]? = nil) {
        self.code = code
        self.sortOrder = sortOrder
        self.labels = labels
    }
}

public struct IamPersonaCatalog: Codable {
    public let version: String?
    public let roles: [IamPersonaRole]?
    public let interests: [IamPersonaInterest]?


    public init(version: String? = nil, roles: [IamPersonaRole]? = nil, interests: [IamPersonaInterest]? = nil) {
        self.version = version
        self.roles = roles
        self.interests = interests
    }
}

public struct IamUserPersona: Codable {
    public let role: String?
    public let interests: [String]?
    public let promptDismissed: Bool?
    public let hasSelection: Bool?
    public let catalogVersion: String?
    public let updatedAt: String?


    public init(role: String? = nil, interests: [String]? = nil, promptDismissed: Bool? = nil, hasSelection: Bool? = nil, catalogVersion: String? = nil, updatedAt: String? = nil) {
        self.role = role
        self.interests = interests
        self.promptDismissed = promptDismissed
        self.hasSelection = hasSelection
        self.catalogVersion = catalogVersion
        self.updatedAt = updatedAt
    }
}

public struct IamPersonaCatalogResponse: Codable {
    public let code: Int?
    public let data: Any?
    public let traceId: String?


    public init(code: Int? = nil, data: Any? = nil, traceId: String? = nil) {
        self.code = code
        self.data = data
        self.traceId = traceId
    }
}

public struct IamUserPersonaResponse: Codable {
    public let code: Int?
    public let data: Any?
    public let traceId: String?


    public init(code: Int? = nil, data: Any? = nil, traceId: String? = nil) {
        self.code = code
        self.data = data
        self.traceId = traceId
    }
}

public struct IamUserPersonaUpdateCommand: Codable {
    public let role: String?
    public let interests: [String]?
    public let promptDismissed: Bool?


    public init(role: String? = nil, interests: [String]? = nil, promptDismissed: Bool? = nil) {
        self.role = role
        self.interests = interests
        self.promptDismissed = promptDismissed
    }
}

public struct IamOrganizationMember: Codable {
    public let userId: String?
    public let membershipId: String?
    public let displayName: String?
    public let username: String?
    public let email: String?
    public let membershipKind: String?
    public let status: String?
    public let isPrimary: Bool?


    public init(userId: String? = nil, membershipId: String? = nil, displayName: String? = nil, username: String? = nil, email: String? = nil, membershipKind: String? = nil, status: String? = nil, isPrimary: Bool? = nil) {
        self.userId = userId
        self.membershipId = membershipId
        self.displayName = displayName
        self.username = username
        self.email = email
        self.membershipKind = membershipKind
        self.status = status
        self.isPrimary = isPrimary
    }
}

public struct IamOrganizationMemberListResponse: Codable {
    public let code: Int?
    public let data: Any?
    public let traceId: String?


    public init(code: Int? = nil, data: Any? = nil, traceId: String? = nil) {
        self.code = code
        self.data = data
        self.traceId = traceId
    }
}

public struct IamOrganizationMembership: Codable {
    public let id: String?
    public let userId: String?
    public let membershipId: String?
    public let organizationId: String?
    public let tenantId: String?
    public let membershipKind: String?
    public let status: String?
    public let username: String?
    public let displayName: String?
    public let email: String?
    public let phone: String?


    public init(id: String? = nil, userId: String? = nil, membershipId: String? = nil, organizationId: String? = nil, tenantId: String? = nil, membershipKind: String? = nil, status: String? = nil, username: String? = nil, displayName: String? = nil, email: String? = nil, phone: String? = nil) {
        self.id = id
        self.userId = userId
        self.membershipId = membershipId
        self.organizationId = organizationId
        self.tenantId = tenantId
        self.membershipKind = membershipKind
        self.status = status
        self.username = username
        self.displayName = displayName
        self.email = email
        self.phone = phone
    }
}

public struct IamOrganizationMembershipListResponse: Codable {
    public let code: Int?
    public let data: Any?
    public let traceId: String?


    public init(code: Int? = nil, data: Any? = nil, traceId: String? = nil) {
        self.code = code
        self.data = data
        self.traceId = traceId
    }
}

public struct IamRoleBinding: Codable {
    public let id: String?
    public let tenantId: String?
    public let organizationId: String?
    public let roleId: String?
    public let roleCode: String?
    public let principalKind: String?
    public let principalId: String?
    public let principalDisplayName: String?
    public let principalUsername: String?
    public let scopeKind: String?
    public let scopeId: String?
    public let effect: String?
    public let status: String?
    public let dataScopeKind: String?
    public let effectiveFrom: String?
    public let effectiveTo: String?


    public init(id: String? = nil, tenantId: String? = nil, organizationId: String? = nil, roleId: String? = nil, roleCode: String? = nil, principalKind: String? = nil, principalId: String? = nil, principalDisplayName: String? = nil, principalUsername: String? = nil, scopeKind: String? = nil, scopeId: String? = nil, effect: String? = nil, status: String? = nil, dataScopeKind: String? = nil, effectiveFrom: String? = nil, effectiveTo: String? = nil) {
        self.id = id
        self.tenantId = tenantId
        self.organizationId = organizationId
        self.roleId = roleId
        self.roleCode = roleCode
        self.principalKind = principalKind
        self.principalId = principalId
        self.principalDisplayName = principalDisplayName
        self.principalUsername = principalUsername
        self.scopeKind = scopeKind
        self.scopeId = scopeId
        self.effect = effect
        self.status = status
        self.dataScopeKind = dataScopeKind
        self.effectiveFrom = effectiveFrom
        self.effectiveTo = effectiveTo
    }
}

public struct IamRoleBindingListResponse: Codable {
    public let code: Int?
    public let data: Any?
    public let traceId: String?


    public init(code: Int? = nil, data: Any? = nil, traceId: String? = nil) {
        self.code = code
        self.data = data
        self.traceId = traceId
    }
}

public struct WechatMiniProgramSessionCreateCommand: Codable {
    public let jsCode: String?
    public let phoneCode: String?
    public let providerCode: String?
    public let surfaceCode: String?
    public let deviceId: String?
    public let loginScope: String?


    public init(jsCode: String? = nil, phoneCode: String? = nil, providerCode: String? = nil, surfaceCode: String? = nil, deviceId: String? = nil, loginScope: String? = nil) {
        self.jsCode = jsCode
        self.phoneCode = phoneCode
        self.providerCode = providerCode
        self.surfaceCode = surfaceCode
        self.deviceId = deviceId
        self.loginScope = loginScope
    }
}

public struct OauthPhoneBindingSessionCreateCommand: Codable {
    public let continuationToken: String?
    public let channel: String?
    public let phone: String?
    public let email: String?
    public let verificationCode: String?
    public let surfaceCode: String?
    public let deviceId: String?


    public init(continuationToken: String? = nil, channel: String? = nil, phone: String? = nil, email: String? = nil, verificationCode: String? = nil, surfaceCode: String? = nil, deviceId: String? = nil) {
        self.continuationToken = continuationToken
        self.channel = channel
        self.phone = phone
        self.email = email
        self.verificationCode = verificationCode
        self.surfaceCode = surfaceCode
        self.deviceId = deviceId
    }
}

public struct OauthPhoneBindingVerificationCodeRequestCommand: Codable {
    public let continuationToken: String?
    public let channel: String?
    public let phone: String?
    public let email: String?


    public init(continuationToken: String? = nil, channel: String? = nil, phone: String? = nil, email: String? = nil) {
        self.continuationToken = continuationToken
        self.channel = channel
        self.phone = phone
        self.email = email
    }
}

public struct AppbaseSessionCreateCommand: Codable {
    public let grantType: String?
    public let account: String?
    public let email: String?
    public let username: String?
    public let phone: String?
    public let password: String?
    public let code: String?
    public let externalToken: String?
    public let providerKey: String?
    public let tenantId: String?
    public let organizationId: String?
    public let loginScope: String?
    public let deviceId: String?


    public init(grantType: String? = nil, account: String? = nil, email: String? = nil, username: String? = nil, phone: String? = nil, password: String? = nil, code: String? = nil, externalToken: String? = nil, providerKey: String? = nil, tenantId: String? = nil, organizationId: String? = nil, loginScope: String? = nil, deviceId: String? = nil) {
        self.grantType = grantType
        self.account = account
        self.email = email
        self.username = username
        self.phone = phone
        self.password = password
        self.code = code
        self.externalToken = externalToken
        self.providerKey = providerKey
        self.tenantId = tenantId
        self.organizationId = organizationId
        self.loginScope = loginScope
        self.deviceId = deviceId
    }
}

public struct SessionsCurrentLogoutRequest: Codable {
    public let refreshToken: String?


    public init(refreshToken: String? = nil) {
        self.refreshToken = refreshToken
    }
}

public struct AuthorizationsCreateRequest: Codable {
    public let clientId: String?
    public let responseType: String?
    public let redirectUri: String?
    public let scope: String?
    public let state: String?
    public let codeChallenge: String?
    public let codeChallengeMethod: String?
    public let tenantId: String?


    public init(clientId: String? = nil, responseType: String? = nil, redirectUri: String? = nil, scope: String? = nil, state: String? = nil, codeChallenge: String? = nil, codeChallengeMethod: String? = nil, tenantId: String? = nil) {
        self.clientId = clientId
        self.responseType = responseType
        self.redirectUri = redirectUri
        self.scope = scope
        self.state = state
        self.codeChallenge = codeChallenge
        self.codeChallengeMethod = codeChallengeMethod
        self.tenantId = tenantId
    }
}

public struct AuthorizationsCreateResponse201: Codable {
    public let code: Int?
    public let traceId: String?
    public let data: [String: Any]?


    public init(code: Int? = nil, traceId: String? = nil, data: [String: Any]? = nil) {
        self.code = code
        self.traceId = traceId
        self.data = data
    }
}

public struct AuthorizationsCompletionsCreateRequest: Codable {

    public init() {}
}

public struct AuthorizationsCompletionsCreateResponse201: Codable {
    public let code: Int?
    public let traceId: String?
    public let data: [String: Any]?


    public init(code: Int? = nil, traceId: String? = nil, data: [String: Any]? = nil) {
        self.code = code
        self.traceId = traceId
        self.data = data
    }
}

public struct SessionExchangesCreateRequest: Codable {
    public let clientId: String?
    public let authorizationCode: String?
    public let codeVerifier: String?
    public let redirectUri: String?
    public let surface: String?
    public let clientSecret: String?
    public let deviceId: String?


    public init(clientId: String? = nil, authorizationCode: String? = nil, codeVerifier: String? = nil, redirectUri: String? = nil, surface: String? = nil, clientSecret: String? = nil, deviceId: String? = nil) {
        self.clientId = clientId
        self.authorizationCode = authorizationCode
        self.codeVerifier = codeVerifier
        self.redirectUri = redirectUri
        self.surface = surface
        self.clientSecret = clientSecret
        self.deviceId = deviceId
    }
}

public struct SessionExchangesCreateResponse201: Codable {
    public let code: Int?
    public let traceId: String?
    public let data: [String: Any]?


    public init(code: Int? = nil, traceId: String? = nil, data: [String: Any]? = nil) {
        self.code = code
        self.traceId = traceId
        self.data = data
    }
}
