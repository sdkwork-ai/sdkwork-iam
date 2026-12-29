Map<String, dynamic>? _sdkworkAsMap(dynamic value) {
  if (value is Map<String, dynamic>) {
    return value;
  }
  if (value is Map) {
    return value.map((key, item) => MapEntry(key.toString(), item));
  }
  return null;
}

List<dynamic>? _sdkworkAsList(dynamic value) {
  return value is List ? value : null;
}

class SdkWorkApiResponse {
  final int? code;
  final dynamic data;
  final String? traceId;

  SdkWorkApiResponse({
    this.code,
    this.data,
    this.traceId
  });

  factory SdkWorkApiResponse.fromJson(Map<String, dynamic> json) {
    return SdkWorkApiResponse(
      code: json['code'] is int ? json['code'] : null,
      data: json['data'],
      traceId: json['traceId']?.toString()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'code': code,
      'data': data,
      'traceId': traceId,
    };
  }
}

class SdkWorkResourceData {
  final Map<String, dynamic>? item;

  SdkWorkResourceData({
    this.item
  });

  factory SdkWorkResourceData.fromJson(Map<String, dynamic> json) {
    return SdkWorkResourceData(
      item: _sdkworkAsMap(json['item'])
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'item': item,
    };
  }
}

class SdkWorkPageData {
  final List<Map<String, dynamic>>? items;
  final PageInfo? pageInfo;

  SdkWorkPageData({
    this.items,
    this.pageInfo
  });

  factory SdkWorkPageData.fromJson(Map<String, dynamic> json) {
    return SdkWorkPageData(
      items: (() {
        final list = _sdkworkAsList(json['items']);
        if (list == null) {
          return null;
        }
        return list
            .map((item) => _sdkworkAsMap(item))
            .whereType<Map<String, dynamic>>()
            .toList();
      })(),
      pageInfo: (() {
        final map = _sdkworkAsMap(json['pageInfo']);
        return map == null ? null : PageInfo.fromJson(map);
      })()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'items': items?.map((item) => item).toList(),
      'pageInfo': pageInfo?.toJson(),
    };
  }
}

class SdkWorkCommandData {
  final bool? accepted;
  final String? resourceId;
  final String? status;

  SdkWorkCommandData({
    this.accepted,
    this.resourceId,
    this.status
  });

  factory SdkWorkCommandData.fromJson(Map<String, dynamic> json) {
    return SdkWorkCommandData(
      accepted: json['accepted'] is bool ? json['accepted'] : null,
      resourceId: json['resourceId']?.toString(),
      status: json['status']?.toString()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'accepted': accepted,
      'resourceId': resourceId,
      'status': status,
    };
  }
}

class PageInfo {
  final String? mode;
  final int? page;
  final int? pageSize;
  final String? totalItems;
  final int? totalPages;
  final String? nextCursor;
  final bool? hasMore;

  PageInfo({
    this.mode,
    this.page,
    this.pageSize,
    this.totalItems,
    this.totalPages,
    this.nextCursor,
    this.hasMore
  });

  factory PageInfo.fromJson(Map<String, dynamic> json) {
    return PageInfo(
      mode: json['mode']?.toString(),
      page: json['page'] is int ? json['page'] : null,
      pageSize: json['pageSize'] is int ? json['pageSize'] : null,
      totalItems: json['totalItems']?.toString(),
      totalPages: json['totalPages'] is int ? json['totalPages'] : null,
      nextCursor: json['nextCursor']?.toString(),
      hasMore: json['hasMore'] is bool ? json['hasMore'] : null
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'mode': mode,
      'page': page,
      'pageSize': pageSize,
      'totalItems': totalItems,
      'totalPages': totalPages,
      'nextCursor': nextCursor,
      'hasMore': hasMore,
    };
  }
}

class ProblemDetail {
  final String? type;
  final String? title;
  final int? status;
  final String? detail;
  final String? instance;
  final int? code;
  final String? traceId;
  final String? i18nKey;
  final String? locale;
  final List<FieldError>? errors;

  ProblemDetail({
    this.type,
    this.title,
    this.status,
    this.detail,
    this.instance,
    this.code,
    this.traceId,
    this.i18nKey,
    this.locale,
    this.errors
  });

  factory ProblemDetail.fromJson(Map<String, dynamic> json) {
    return ProblemDetail(
      type: json['type']?.toString(),
      title: json['title']?.toString(),
      status: json['status'] is int ? json['status'] : null,
      detail: json['detail']?.toString(),
      instance: json['instance']?.toString(),
      code: json['code'] is int ? json['code'] : null,
      traceId: json['traceId']?.toString(),
      i18nKey: json['i18nKey']?.toString(),
      locale: json['locale']?.toString(),
      errors: (() {
        final list = _sdkworkAsList(json['errors']);
        if (list == null) {
          return null;
        }
        return list
            .map((item) => (() {
        final map = _sdkworkAsMap(item);
        return map == null ? null : FieldError.fromJson(map);
      })())
            .whereType<FieldError>()
            .toList();
      })()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'type': type,
      'title': title,
      'status': status,
      'detail': detail,
      'instance': instance,
      'code': code,
      'traceId': traceId,
      'i18nKey': i18nKey,
      'locale': locale,
      'errors': errors?.map((item) => item.toJson()).toList(),
    };
  }
}

class FieldError {
  final String? field;
  final String? message;
  final int? code;
  final String? i18nKey;
  final Map<String, dynamic>? params;

  FieldError({
    this.field,
    this.message,
    this.code,
    this.i18nKey,
    this.params
  });

  factory FieldError.fromJson(Map<String, dynamic> json) {
    return FieldError(
      field: json['field']?.toString(),
      message: json['message']?.toString(),
      code: json['code'] is int ? json['code'] : null,
      i18nKey: json['i18nKey']?.toString(),
      params: (() {
        final map = _sdkworkAsMap(json['params']);
        if (map == null) {
          return null;
        }
        final result = <String, String>{};
        map.forEach((key, item) {
          final deserialized = item?.toString();
          if (deserialized is String) {
            result[key] = deserialized;
          }
        });
        return result;
      })()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'field': field,
      'message': message,
      'code': code,
      'i18nKey': i18nKey,
      'params': params?.map((key, item) => MapEntry(key, item)),
    };
  }
}

class SdkWorkResourceResponse {
  final int? code;
  final dynamic data;
  final String? traceId;

  SdkWorkResourceResponse({
    this.code,
    this.data,
    this.traceId
  });

  factory SdkWorkResourceResponse.fromJson(Map<String, dynamic> json) {
    return SdkWorkResourceResponse(
      code: json['code'] is int ? json['code'] : null,
      data: json['data'],
      traceId: json['traceId']?.toString()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'code': code,
      'data': data,
      'traceId': traceId,
    };
  }
}

class SdkWorkListResponse {
  final int? code;
  final dynamic data;
  final String? traceId;

  SdkWorkListResponse({
    this.code,
    this.data,
    this.traceId
  });

  factory SdkWorkListResponse.fromJson(Map<String, dynamic> json) {
    return SdkWorkListResponse(
      code: json['code'] is int ? json['code'] : null,
      data: json['data'],
      traceId: json['traceId']?.toString()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'code': code,
      'data': data,
      'traceId': traceId,
    };
  }
}

class SdkWorkCommandResponse {
  final int? code;
  final dynamic data;
  final String? traceId;

  SdkWorkCommandResponse({
    this.code,
    this.data,
    this.traceId
  });

  factory SdkWorkCommandResponse.fromJson(Map<String, dynamic> json) {
    return SdkWorkCommandResponse(
      code: json['code'] is int ? json['code'] : null,
      data: json['data'],
      traceId: json['traceId']?.toString()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'code': code,
      'data': data,
      'traceId': traceId,
    };
  }
}

class IamAppAccessTokenCreateCommand {
  final String? appId;
  final String? installationId;
  final String? instanceKey;
  final String? environment;
  final String? ownershipScope;

  IamAppAccessTokenCreateCommand({
    this.appId,
    this.installationId,
    this.instanceKey,
    this.environment,
    this.ownershipScope
  });

  factory IamAppAccessTokenCreateCommand.fromJson(Map<String, dynamic> json) {
    return IamAppAccessTokenCreateCommand(
      appId: json['appId']?.toString(),
      installationId: json['installationId']?.toString(),
      instanceKey: json['instanceKey']?.toString(),
      environment: json['environment']?.toString(),
      ownershipScope: json['ownershipScope']?.toString()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'appId': appId,
      'installationId': installationId,
      'instanceKey': instanceKey,
      'environment': environment,
      'ownershipScope': ownershipScope,
    };
  }
}

class IamAppAccessToken {
  final String? accessToken;
  final String? authToken;
  final String? expiresAt;
  final String? appId;
  final String? installationId;
  final String? organizationId;
  final String? ownershipScope;
  final String? sessionId;
  final String? environment;

  IamAppAccessToken({
    this.accessToken,
    this.authToken,
    this.expiresAt,
    this.appId,
    this.installationId,
    this.organizationId,
    this.ownershipScope,
    this.sessionId,
    this.environment
  });

  factory IamAppAccessToken.fromJson(Map<String, dynamic> json) {
    return IamAppAccessToken(
      accessToken: json['accessToken']?.toString(),
      authToken: json['authToken']?.toString(),
      expiresAt: json['expiresAt']?.toString(),
      appId: json['appId']?.toString(),
      installationId: json['installationId']?.toString(),
      organizationId: json['organizationId']?.toString(),
      ownershipScope: json['ownershipScope']?.toString(),
      sessionId: json['sessionId']?.toString(),
      environment: json['environment']?.toString()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'accessToken': accessToken,
      'authToken': authToken,
      'expiresAt': expiresAt,
      'appId': appId,
      'installationId': installationId,
      'organizationId': organizationId,
      'ownershipScope': ownershipScope,
      'sessionId': sessionId,
      'environment': environment,
    };
  }
}

class IamAppAccessTokenResponse {
  final int? code;
  final dynamic data;
  final String? traceId;

  IamAppAccessTokenResponse({
    this.code,
    this.data,
    this.traceId
  });

  factory IamAppAccessTokenResponse.fromJson(Map<String, dynamic> json) {
    return IamAppAccessTokenResponse(
      code: json['code'] is int ? json['code'] : null,
      data: _sdkworkAsMap(json['data']),
      traceId: json['traceId']?.toString()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'code': code,
      'data': data,
      'traceId': traceId,
    };
  }
}

class IamPersonaRole {
  final String? code;
  final String? iamRoleCode;
  final int? sortOrder;
  final Map<String, String>? labels;
  final Map<String, String>? descriptions;

  IamPersonaRole({
    this.code,
    this.iamRoleCode,
    this.sortOrder,
    this.labels,
    this.descriptions
  });

  factory IamPersonaRole.fromJson(Map<String, dynamic> json) {
    return IamPersonaRole(
      code: json['code']?.toString(),
      iamRoleCode: json['iamRoleCode']?.toString(),
      sortOrder: json['sortOrder'] is int ? json['sortOrder'] : null,
      labels: (() {
        final map = _sdkworkAsMap(json['labels']);
        if (map == null) {
          return null;
        }
        final result = <String, String>{};
        map.forEach((key, item) {
          final deserialized = item?.toString();
          if (deserialized is String) {
            result[key] = deserialized;
          }
        });
        return result;
      })(),
      descriptions: (() {
        final map = _sdkworkAsMap(json['descriptions']);
        if (map == null) {
          return null;
        }
        final result = <String, String>{};
        map.forEach((key, item) {
          final deserialized = item?.toString();
          if (deserialized is String) {
            result[key] = deserialized;
          }
        });
        return result;
      })()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'code': code,
      'iamRoleCode': iamRoleCode,
      'sortOrder': sortOrder,
      'labels': labels?.map((key, item) => MapEntry(key, item)),
      'descriptions': descriptions?.map((key, item) => MapEntry(key, item)),
    };
  }
}

class IamPersonaInterest {
  final String? code;
  final int? sortOrder;
  final Map<String, String>? labels;

  IamPersonaInterest({
    this.code,
    this.sortOrder,
    this.labels
  });

  factory IamPersonaInterest.fromJson(Map<String, dynamic> json) {
    return IamPersonaInterest(
      code: json['code']?.toString(),
      sortOrder: json['sortOrder'] is int ? json['sortOrder'] : null,
      labels: (() {
        final map = _sdkworkAsMap(json['labels']);
        if (map == null) {
          return null;
        }
        final result = <String, String>{};
        map.forEach((key, item) {
          final deserialized = item?.toString();
          if (deserialized is String) {
            result[key] = deserialized;
          }
        });
        return result;
      })()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'code': code,
      'sortOrder': sortOrder,
      'labels': labels?.map((key, item) => MapEntry(key, item)),
    };
  }
}

class IamPersonaCatalog {
  final String? version;
  final List<IamPersonaRole>? roles;
  final List<IamPersonaInterest>? interests;

  IamPersonaCatalog({
    this.version,
    this.roles,
    this.interests
  });

  factory IamPersonaCatalog.fromJson(Map<String, dynamic> json) {
    return IamPersonaCatalog(
      version: json['version']?.toString(),
      roles: (() {
        final list = _sdkworkAsList(json['roles']);
        if (list == null) {
          return null;
        }
        return list
            .map((item) => (() {
        final map = _sdkworkAsMap(item);
        return map == null ? null : IamPersonaRole.fromJson(map);
      })())
            .whereType<IamPersonaRole>()
            .toList();
      })(),
      interests: (() {
        final list = _sdkworkAsList(json['interests']);
        if (list == null) {
          return null;
        }
        return list
            .map((item) => (() {
        final map = _sdkworkAsMap(item);
        return map == null ? null : IamPersonaInterest.fromJson(map);
      })())
            .whereType<IamPersonaInterest>()
            .toList();
      })()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'version': version,
      'roles': roles?.map((item) => item.toJson()).toList(),
      'interests': interests?.map((item) => item.toJson()).toList(),
    };
  }
}

class IamUserPersona {
  final String? role;
  final List<String>? interests;
  final bool? promptDismissed;
  final bool? hasSelection;
  final String? catalogVersion;
  final String? updatedAt;

  IamUserPersona({
    this.role,
    this.interests,
    this.promptDismissed,
    this.hasSelection,
    this.catalogVersion,
    this.updatedAt
  });

  factory IamUserPersona.fromJson(Map<String, dynamic> json) {
    return IamUserPersona(
      role: json['role']?.toString(),
      interests: (() {
        final list = _sdkworkAsList(json['interests']);
        if (list == null) {
          return null;
        }
        return list
            .map((item) => item?.toString())
            .whereType<String>()
            .toList();
      })(),
      promptDismissed: json['promptDismissed'] is bool ? json['promptDismissed'] : null,
      hasSelection: json['hasSelection'] is bool ? json['hasSelection'] : null,
      catalogVersion: json['catalogVersion']?.toString(),
      updatedAt: json['updatedAt']?.toString()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'role': role,
      'interests': interests?.map((item) => item).toList(),
      'promptDismissed': promptDismissed,
      'hasSelection': hasSelection,
      'catalogVersion': catalogVersion,
      'updatedAt': updatedAt,
    };
  }
}

class IamPersonaCatalogResponse {
  final int? code;
  final dynamic data;
  final String? traceId;

  IamPersonaCatalogResponse({
    this.code,
    this.data,
    this.traceId
  });

  factory IamPersonaCatalogResponse.fromJson(Map<String, dynamic> json) {
    return IamPersonaCatalogResponse(
      code: json['code'] is int ? json['code'] : null,
      data: _sdkworkAsMap(json['data']),
      traceId: json['traceId']?.toString()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'code': code,
      'data': data,
      'traceId': traceId,
    };
  }
}

class IamUserPersonaResponse {
  final int? code;
  final dynamic data;
  final String? traceId;

  IamUserPersonaResponse({
    this.code,
    this.data,
    this.traceId
  });

  factory IamUserPersonaResponse.fromJson(Map<String, dynamic> json) {
    return IamUserPersonaResponse(
      code: json['code'] is int ? json['code'] : null,
      data: _sdkworkAsMap(json['data']),
      traceId: json['traceId']?.toString()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'code': code,
      'data': data,
      'traceId': traceId,
    };
  }
}

class IamUserPersonaUpdateCommand {
  final String? role;
  final List<String>? interests;
  final bool? promptDismissed;

  IamUserPersonaUpdateCommand({
    this.role,
    this.interests,
    this.promptDismissed
  });

  factory IamUserPersonaUpdateCommand.fromJson(Map<String, dynamic> json) {
    return IamUserPersonaUpdateCommand(
      role: json['role']?.toString(),
      interests: (() {
        final list = _sdkworkAsList(json['interests']);
        if (list == null) {
          return null;
        }
        return list
            .map((item) => item?.toString())
            .whereType<String>()
            .toList();
      })(),
      promptDismissed: json['promptDismissed'] is bool ? json['promptDismissed'] : null
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'role': role,
      'interests': interests?.map((item) => item).toList(),
      'promptDismissed': promptDismissed,
    };
  }
}

class IamOrganizationMember {
  final String? userId;
  final String? membershipId;
  final String? displayName;
  final String? username;
  final String? email;
  final String? membershipKind;
  final String? status;
  final bool? isPrimary;

  IamOrganizationMember({
    this.userId,
    this.membershipId,
    this.displayName,
    this.username,
    this.email,
    this.membershipKind,
    this.status,
    this.isPrimary
  });

  factory IamOrganizationMember.fromJson(Map<String, dynamic> json) {
    return IamOrganizationMember(
      userId: json['userId']?.toString(),
      membershipId: json['membershipId']?.toString(),
      displayName: json['displayName']?.toString(),
      username: json['username']?.toString(),
      email: json['email']?.toString(),
      membershipKind: json['membershipKind']?.toString(),
      status: json['status']?.toString(),
      isPrimary: json['isPrimary'] is bool ? json['isPrimary'] : null
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'userId': userId,
      'membershipId': membershipId,
      'displayName': displayName,
      'username': username,
      'email': email,
      'membershipKind': membershipKind,
      'status': status,
      'isPrimary': isPrimary,
    };
  }
}

class IamOrganizationMemberListResponse {
  final int? code;
  final dynamic data;
  final String? traceId;

  IamOrganizationMemberListResponse({
    this.code,
    this.data,
    this.traceId
  });

  factory IamOrganizationMemberListResponse.fromJson(Map<String, dynamic> json) {
    return IamOrganizationMemberListResponse(
      code: json['code'] is int ? json['code'] : null,
      data: _sdkworkAsMap(json['data']),
      traceId: json['traceId']?.toString()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'code': code,
      'data': data,
      'traceId': traceId,
    };
  }
}

class IamOrganizationMembership {
  final String? id;
  final String? userId;
  final String? membershipId;
  final String? organizationId;
  final String? tenantId;
  final String? membershipKind;
  final String? status;
  final String? username;
  final String? displayName;
  final String? email;
  final String? phone;

  IamOrganizationMembership({
    this.id,
    this.userId,
    this.membershipId,
    this.organizationId,
    this.tenantId,
    this.membershipKind,
    this.status,
    this.username,
    this.displayName,
    this.email,
    this.phone
  });

  factory IamOrganizationMembership.fromJson(Map<String, dynamic> json) {
    return IamOrganizationMembership(
      id: json['id']?.toString(),
      userId: json['userId']?.toString(),
      membershipId: json['membershipId']?.toString(),
      organizationId: json['organizationId']?.toString(),
      tenantId: json['tenantId']?.toString(),
      membershipKind: json['membershipKind']?.toString(),
      status: json['status']?.toString(),
      username: json['username']?.toString(),
      displayName: json['displayName']?.toString(),
      email: json['email']?.toString(),
      phone: json['phone']?.toString()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'id': id,
      'userId': userId,
      'membershipId': membershipId,
      'organizationId': organizationId,
      'tenantId': tenantId,
      'membershipKind': membershipKind,
      'status': status,
      'username': username,
      'displayName': displayName,
      'email': email,
      'phone': phone,
    };
  }
}

class IamOrganizationMembershipListResponse {
  final int? code;
  final dynamic data;
  final String? traceId;

  IamOrganizationMembershipListResponse({
    this.code,
    this.data,
    this.traceId
  });

  factory IamOrganizationMembershipListResponse.fromJson(Map<String, dynamic> json) {
    return IamOrganizationMembershipListResponse(
      code: json['code'] is int ? json['code'] : null,
      data: _sdkworkAsMap(json['data']),
      traceId: json['traceId']?.toString()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'code': code,
      'data': data,
      'traceId': traceId,
    };
  }
}

class IamRoleBinding {
  final String? id;
  final String? tenantId;
  final String? organizationId;
  final String? roleId;
  final String? roleCode;
  final String? principalKind;
  final String? principalId;
  final String? principalDisplayName;
  final String? principalUsername;
  final String? scopeKind;
  final String? scopeId;
  final String? effect;
  final String? status;
  final String? dataScopeKind;
  final String? effectiveFrom;
  final String? effectiveTo;

  IamRoleBinding({
    this.id,
    this.tenantId,
    this.organizationId,
    this.roleId,
    this.roleCode,
    this.principalKind,
    this.principalId,
    this.principalDisplayName,
    this.principalUsername,
    this.scopeKind,
    this.scopeId,
    this.effect,
    this.status,
    this.dataScopeKind,
    this.effectiveFrom,
    this.effectiveTo
  });

  factory IamRoleBinding.fromJson(Map<String, dynamic> json) {
    return IamRoleBinding(
      id: json['id']?.toString(),
      tenantId: json['tenantId']?.toString(),
      organizationId: json['organizationId']?.toString(),
      roleId: json['roleId']?.toString(),
      roleCode: json['roleCode']?.toString(),
      principalKind: json['principalKind']?.toString(),
      principalId: json['principalId']?.toString(),
      principalDisplayName: json['principalDisplayName']?.toString(),
      principalUsername: json['principalUsername']?.toString(),
      scopeKind: json['scopeKind']?.toString(),
      scopeId: json['scopeId']?.toString(),
      effect: json['effect']?.toString(),
      status: json['status']?.toString(),
      dataScopeKind: json['dataScopeKind']?.toString(),
      effectiveFrom: json['effectiveFrom']?.toString(),
      effectiveTo: json['effectiveTo']?.toString()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'id': id,
      'tenantId': tenantId,
      'organizationId': organizationId,
      'roleId': roleId,
      'roleCode': roleCode,
      'principalKind': principalKind,
      'principalId': principalId,
      'principalDisplayName': principalDisplayName,
      'principalUsername': principalUsername,
      'scopeKind': scopeKind,
      'scopeId': scopeId,
      'effect': effect,
      'status': status,
      'dataScopeKind': dataScopeKind,
      'effectiveFrom': effectiveFrom,
      'effectiveTo': effectiveTo,
    };
  }
}

class IamRoleBindingListResponse {
  final int? code;
  final dynamic data;
  final String? traceId;

  IamRoleBindingListResponse({
    this.code,
    this.data,
    this.traceId
  });

  factory IamRoleBindingListResponse.fromJson(Map<String, dynamic> json) {
    return IamRoleBindingListResponse(
      code: json['code'] is int ? json['code'] : null,
      data: _sdkworkAsMap(json['data']),
      traceId: json['traceId']?.toString()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'code': code,
      'data': data,
      'traceId': traceId,
    };
  }
}

class WechatMiniProgramSessionCreateCommand {
  final String? jsCode;
  final String? phoneCode;
  final String? providerCode;
  final String? surfaceCode;
  final String? deviceId;
  final String? loginScope;

  WechatMiniProgramSessionCreateCommand({
    this.jsCode,
    this.phoneCode,
    this.providerCode,
    this.surfaceCode,
    this.deviceId,
    this.loginScope
  });

  factory WechatMiniProgramSessionCreateCommand.fromJson(Map<String, dynamic> json) {
    return WechatMiniProgramSessionCreateCommand(
      jsCode: json['jsCode']?.toString(),
      phoneCode: json['phoneCode']?.toString(),
      providerCode: json['providerCode']?.toString(),
      surfaceCode: json['surfaceCode']?.toString(),
      deviceId: json['deviceId']?.toString(),
      loginScope: json['loginScope']?.toString()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'jsCode': jsCode,
      'phoneCode': phoneCode,
      'providerCode': providerCode,
      'surfaceCode': surfaceCode,
      'deviceId': deviceId,
      'loginScope': loginScope,
    };
  }
}

class OauthPhoneBindingSessionCreateCommand {
  final String? continuationToken;
  final String? channel;
  final String? phone;
  final String? email;
  final String? verificationCode;
  final String? surfaceCode;
  final String? deviceId;

  OauthPhoneBindingSessionCreateCommand({
    this.continuationToken,
    this.channel,
    this.phone,
    this.email,
    this.verificationCode,
    this.surfaceCode,
    this.deviceId
  });

  factory OauthPhoneBindingSessionCreateCommand.fromJson(Map<String, dynamic> json) {
    return OauthPhoneBindingSessionCreateCommand(
      continuationToken: json['continuationToken']?.toString(),
      channel: json['channel']?.toString(),
      phone: json['phone']?.toString(),
      email: json['email']?.toString(),
      verificationCode: json['verificationCode']?.toString(),
      surfaceCode: json['surfaceCode']?.toString(),
      deviceId: json['deviceId']?.toString()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'continuationToken': continuationToken,
      'channel': channel,
      'phone': phone,
      'email': email,
      'verificationCode': verificationCode,
      'surfaceCode': surfaceCode,
      'deviceId': deviceId,
    };
  }
}

class OauthPhoneBindingVerificationCodeRequestCommand {
  final String? continuationToken;
  final String? channel;
  final String? phone;
  final String? email;

  OauthPhoneBindingVerificationCodeRequestCommand({
    this.continuationToken,
    this.channel,
    this.phone,
    this.email
  });

  factory OauthPhoneBindingVerificationCodeRequestCommand.fromJson(Map<String, dynamic> json) {
    return OauthPhoneBindingVerificationCodeRequestCommand(
      continuationToken: json['continuationToken']?.toString(),
      channel: json['channel']?.toString(),
      phone: json['phone']?.toString(),
      email: json['email']?.toString()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'continuationToken': continuationToken,
      'channel': channel,
      'phone': phone,
      'email': email,
    };
  }
}

class AppbaseSessionCreateCommand {
  final String? grantType;
  final String? account;
  final String? email;
  final String? username;
  final String? phone;
  final String? password;
  final String? code;
  final String? externalToken;
  final String? providerKey;
  final String? tenantId;
  final String? organizationId;
  final String? loginScope;
  final String? deviceId;

  AppbaseSessionCreateCommand({
    this.grantType,
    this.account,
    this.email,
    this.username,
    this.phone,
    this.password,
    this.code,
    this.externalToken,
    this.providerKey,
    this.tenantId,
    this.organizationId,
    this.loginScope,
    this.deviceId
  });

  factory AppbaseSessionCreateCommand.fromJson(Map<String, dynamic> json) {
    return AppbaseSessionCreateCommand(
      grantType: json['grantType']?.toString(),
      account: json['account']?.toString(),
      email: json['email']?.toString(),
      username: json['username']?.toString(),
      phone: json['phone']?.toString(),
      password: json['password']?.toString(),
      code: json['code']?.toString(),
      externalToken: json['externalToken']?.toString(),
      providerKey: json['providerKey']?.toString(),
      tenantId: json['tenantId']?.toString(),
      organizationId: json['organizationId']?.toString(),
      loginScope: json['loginScope']?.toString(),
      deviceId: json['deviceId']?.toString()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'grantType': grantType,
      'account': account,
      'email': email,
      'username': username,
      'phone': phone,
      'password': password,
      'code': code,
      'externalToken': externalToken,
      'providerKey': providerKey,
      'tenantId': tenantId,
      'organizationId': organizationId,
      'loginScope': loginScope,
      'deviceId': deviceId,
    };
  }
}

class SessionsCurrentLogoutRequest {
  final String? refreshToken;

  SessionsCurrentLogoutRequest({
    this.refreshToken
  });

  factory SessionsCurrentLogoutRequest.fromJson(Map<String, dynamic> json) {
    return SessionsCurrentLogoutRequest(
      refreshToken: json['refreshToken']?.toString()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'refreshToken': refreshToken,
    };
  }
}

class AuthorizationsCreateRequest {
  final String? clientId;
  final String? responseType;
  final String? redirectUri;
  final String? scope;
  final String? state;
  final String? codeChallenge;
  final String? codeChallengeMethod;
  final String? tenantId;

  AuthorizationsCreateRequest({
    this.clientId,
    this.responseType,
    this.redirectUri,
    this.scope,
    this.state,
    this.codeChallenge,
    this.codeChallengeMethod,
    this.tenantId
  });

  factory AuthorizationsCreateRequest.fromJson(Map<String, dynamic> json) {
    return AuthorizationsCreateRequest(
      clientId: json['clientId']?.toString(),
      responseType: json['responseType']?.toString(),
      redirectUri: json['redirectUri']?.toString(),
      scope: json['scope']?.toString(),
      state: json['state']?.toString(),
      codeChallenge: json['codeChallenge']?.toString(),
      codeChallengeMethod: json['codeChallengeMethod']?.toString(),
      tenantId: json['tenantId']?.toString()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'clientId': clientId,
      'responseType': responseType,
      'redirectUri': redirectUri,
      'scope': scope,
      'state': state,
      'codeChallenge': codeChallenge,
      'codeChallengeMethod': codeChallengeMethod,
      'tenantId': tenantId,
    };
  }
}

class AuthorizationsCreateResponse201 {
  final int? code;
  final String? traceId;
  final Map<String, dynamic>? data;

  AuthorizationsCreateResponse201({
    this.code,
    this.traceId,
    this.data
  });

  factory AuthorizationsCreateResponse201.fromJson(Map<String, dynamic> json) {
    return AuthorizationsCreateResponse201(
      code: json['code'] is int ? json['code'] : null,
      traceId: json['traceId']?.toString(),
      data: _sdkworkAsMap(json['data'])
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'code': code,
      'traceId': traceId,
      'data': data,
    };
  }
}

class AuthorizationsCompletionsCreateRequest {


  AuthorizationsCompletionsCreateRequest();

  factory AuthorizationsCompletionsCreateRequest.fromJson(Map<String, dynamic> json) {
    return AuthorizationsCompletionsCreateRequest();
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{};
  }
}

class AuthorizationsCompletionsCreateResponse201 {
  final int? code;
  final String? traceId;
  final Map<String, dynamic>? data;

  AuthorizationsCompletionsCreateResponse201({
    this.code,
    this.traceId,
    this.data
  });

  factory AuthorizationsCompletionsCreateResponse201.fromJson(Map<String, dynamic> json) {
    return AuthorizationsCompletionsCreateResponse201(
      code: json['code'] is int ? json['code'] : null,
      traceId: json['traceId']?.toString(),
      data: _sdkworkAsMap(json['data'])
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'code': code,
      'traceId': traceId,
      'data': data,
    };
  }
}

class SessionExchangesCreateRequest {
  final String? clientId;
  final String? authorizationCode;
  final String? codeVerifier;
  final String? redirectUri;
  final String? surface;
  final String? clientSecret;
  final String? deviceId;

  SessionExchangesCreateRequest({
    this.clientId,
    this.authorizationCode,
    this.codeVerifier,
    this.redirectUri,
    this.surface,
    this.clientSecret,
    this.deviceId
  });

  factory SessionExchangesCreateRequest.fromJson(Map<String, dynamic> json) {
    return SessionExchangesCreateRequest(
      clientId: json['clientId']?.toString(),
      authorizationCode: json['authorizationCode']?.toString(),
      codeVerifier: json['codeVerifier']?.toString(),
      redirectUri: json['redirectUri']?.toString(),
      surface: json['surface']?.toString(),
      clientSecret: json['clientSecret']?.toString(),
      deviceId: json['deviceId']?.toString()
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'clientId': clientId,
      'authorizationCode': authorizationCode,
      'codeVerifier': codeVerifier,
      'redirectUri': redirectUri,
      'surface': surface,
      'clientSecret': clientSecret,
      'deviceId': deviceId,
    };
  }
}

class SessionExchangesCreateResponse201 {
  final int? code;
  final String? traceId;
  final Map<String, dynamic>? data;

  SessionExchangesCreateResponse201({
    this.code,
    this.traceId,
    this.data
  });

  factory SessionExchangesCreateResponse201.fromJson(Map<String, dynamic> json) {
    return SessionExchangesCreateResponse201(
      code: json['code'] is int ? json['code'] : null,
      traceId: json['traceId']?.toString(),
      data: _sdkworkAsMap(json['data'])
    );
  }

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'code': code,
      'traceId': traceId,
      'data': data,
    };
  }
}
