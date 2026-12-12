import 'dart:convert';
import '../http/client.dart';
import '../models.dart';

import 'paths.dart';
import 'response_helpers.dart';


class IamApi {
  final HttpClient _client;

  IamApi(this._client);

  /// App Access Tokens create.
  Future<IamAppAccessTokenResponse?> appAccessTokensCreate(IamAppAccessTokenCreateCommand body) async {
    final payload = body.toJson();
    final response = await _client.post(ApiPaths.appPath('/iam/app_access_tokens'), body: payload, contentType: 'application/json');
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : IamAppAccessTokenResponse.fromJson(map);
    })();
  }

  /// Department Assignments list.
  Future<SdkWorkListResponse?> departmentAssignmentsList([int? page, int? pageSize, String? cursor, String? sort, String? q, String? departmentId, bool? includeDescendants]) async {
    final query = buildQueryString([
      QueryParameterSpec('page', page, 'form', true, false, null),
      QueryParameterSpec('page_size', pageSize, 'form', true, false, null),
      QueryParameterSpec('cursor', cursor, 'form', true, false, null),
      QueryParameterSpec('sort', sort, 'form', true, false, null),
      QueryParameterSpec('q', q, 'form', true, false, null),
      QueryParameterSpec('department_id', departmentId, 'form', true, false, null),
      QueryParameterSpec('include_descendants', includeDescendants, 'form', true, false, null)
    ]);
    final response = await _client.get(ApiPaths.appendQueryString(ApiPaths.appPath('/iam/department_assignments'), query));
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkListResponse.fromJson(map);
    })();
  }

  /// Departments list.
  Future<SdkWorkListResponse?> departmentsList([int? page, int? pageSize, String? cursor, String? sort, String? q]) async {
    final query = buildQueryString([
      QueryParameterSpec('page', page, 'form', true, false, null),
      QueryParameterSpec('page_size', pageSize, 'form', true, false, null),
      QueryParameterSpec('cursor', cursor, 'form', true, false, null),
      QueryParameterSpec('sort', sort, 'form', true, false, null),
      QueryParameterSpec('q', q, 'form', true, false, null)
    ]);
    final response = await _client.get(ApiPaths.appendQueryString(ApiPaths.appPath('/iam/departments'), query));
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkListResponse.fromJson(map);
    })();
  }

  /// Departments tree retrieve.
  Future<SdkWorkResourceResponse?> departmentsTreeRetrieve() async {
    final response = await _client.get(ApiPaths.appPath('/iam/departments/tree'));
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkResourceResponse.fromJson(map);
    })();
  }

  /// Enterprise Certification Profiles list.
  Future<SdkWorkListResponse?> enterpriseCertificationProfilesList([int? page, int? pageSize, String? cursor, String? sort, String? q]) async {
    final query = buildQueryString([
      QueryParameterSpec('page', page, 'form', true, false, null),
      QueryParameterSpec('page_size', pageSize, 'form', true, false, null),
      QueryParameterSpec('cursor', cursor, 'form', true, false, null),
      QueryParameterSpec('sort', sort, 'form', true, false, null),
      QueryParameterSpec('q', q, 'form', true, false, null)
    ]);
    final response = await _client.get(ApiPaths.appendQueryString(ApiPaths.appPath('/iam/enterprise_certification_profiles'), query));
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkListResponse.fromJson(map);
    })();
  }

  /// Enterprise Certification Evidence create.
  Future<SdkWorkResourceResponse?> enterpriseCertificationEvidenceCreate(Map<String, dynamic> body) async {
    final payload = body;
    final response = await _client.post(ApiPaths.appPath('/iam/enterprise_certifications/evidence'), body: payload, contentType: 'application/json');
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkResourceResponse.fromJson(map);
    })();
  }

  /// Invite policy retrieve.
  Future<SdkWorkResourceResponse?> invitePolicyRetrieve() async {
    final response = await _client.request('GET', ApiPaths.appPath('/iam/invite/policy'), accessTokenOnly: true);
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkResourceResponse.fromJson(map);
    })();
  }

  /// Invites claim create.
  Future<SdkWorkResourceResponse?> invitesClaimCreate(Map<String, dynamic> body) async {
    final payload = body;
    final response = await _client.post(ApiPaths.appPath('/iam/invites/claim'), body: payload, contentType: 'application/json');
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkResourceResponse.fromJson(map);
    })();
  }

  /// Invites me retrieve.
  Future<SdkWorkResourceResponse?> invitesMeRetrieve() async {
    final response = await _client.get(ApiPaths.appPath('/iam/invites/me'));
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkResourceResponse.fromJson(map);
    })();
  }

  /// Invites records list.
  Future<SdkWorkListResponse?> invitesRecordsList([int? page, int? pageSize, String? cursor, String? sort, String? q]) async {
    final query = buildQueryString([
      QueryParameterSpec('page', page, 'form', true, false, null),
      QueryParameterSpec('page_size', pageSize, 'form', true, false, null),
      QueryParameterSpec('cursor', cursor, 'form', true, false, null),
      QueryParameterSpec('sort', sort, 'form', true, false, null),
      QueryParameterSpec('q', q, 'form', true, false, null)
    ]);
    final response = await _client.get(ApiPaths.appendQueryString(ApiPaths.appPath('/iam/invites/records'), query));
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkListResponse.fromJson(map);
    })();
  }

  /// Invites rewards list.
  Future<SdkWorkListResponse?> invitesRewardsList([int? page, int? pageSize, String? cursor, String? sort, String? q]) async {
    final query = buildQueryString([
      QueryParameterSpec('page', page, 'form', true, false, null),
      QueryParameterSpec('page_size', pageSize, 'form', true, false, null),
      QueryParameterSpec('cursor', cursor, 'form', true, false, null),
      QueryParameterSpec('sort', sort, 'form', true, false, null),
      QueryParameterSpec('q', q, 'form', true, false, null)
    ]);
    final response = await _client.get(ApiPaths.appendQueryString(ApiPaths.appPath('/iam/invites/rewards'), query));
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkListResponse.fromJson(map);
    })();
  }

  /// Invites statistics retrieve.
  Future<SdkWorkResourceResponse?> invitesStatisticsRetrieve() async {
    final response = await _client.get(ApiPaths.appPath('/iam/invites/statistics'));
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkResourceResponse.fromJson(map);
    })();
  }

  /// Invites validate create.
  Future<SdkWorkResourceResponse?> invitesValidateCreate(Map<String, dynamic> body) async {
    final payload = body;
    final response = await _client.request('POST', ApiPaths.appPath('/iam/invites/validate'), body: payload, contentType: 'application/json', accessTokenOnly: true);
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkResourceResponse.fromJson(map);
    })();
  }

  /// Oauth official Account Settings retrieve.
  Future<SdkWorkResourceResponse?> oauthOfficialAccountSettingsRetrieve() async {
    final response = await _client.get(ApiPaths.appPath('/iam/oauth/official_account_settings'));
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkResourceResponse.fromJson(map);
    })();
  }

  /// Oauth official Accounts list.
  Future<SdkWorkListResponse?> oauthOfficialAccountsList([int? page, int? pageSize, String? cursor, String? sort, String? q]) async {
    final query = buildQueryString([
      QueryParameterSpec('page', page, 'form', true, false, null),
      QueryParameterSpec('page_size', pageSize, 'form', true, false, null),
      QueryParameterSpec('cursor', cursor, 'form', true, false, null),
      QueryParameterSpec('sort', sort, 'form', true, false, null),
      QueryParameterSpec('q', q, 'form', true, false, null)
    ]);
    final response = await _client.get(ApiPaths.appendQueryString(ApiPaths.appPath('/iam/oauth/official_accounts'), query));
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkListResponse.fromJson(map);
    })();
  }

  /// Oauth official Accounts create.
  Future<SdkWorkResourceResponse?> oauthOfficialAccountsCreate(Map<String, dynamic> body) async {
    final payload = body;
    final response = await _client.post(ApiPaths.appPath('/iam/oauth/official_accounts'), body: payload, contentType: 'application/json');
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkResourceResponse.fromJson(map);
    })();
  }

  /// Oauth official Accounts delete.
  Future<void> oauthOfficialAccountsDelete(String officialAccountId) async {
    await _client.delete(ApiPaths.appPath('/iam/oauth/official_accounts/${serializePathParameter(officialAccountId, const PathParameterSpec('officialAccountId', 'simple', false))}'));
  }

  /// Oauth official Accounts retrieve.
  Future<SdkWorkResourceResponse?> oauthOfficialAccountsRetrieve(String officialAccountId) async {
    final response = await _client.get(ApiPaths.appPath('/iam/oauth/official_accounts/${serializePathParameter(officialAccountId, const PathParameterSpec('officialAccountId', 'simple', false))}'));
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkResourceResponse.fromJson(map);
    })();
  }

  /// Oauth official Accounts update.
  Future<SdkWorkResourceResponse?> oauthOfficialAccountsUpdate(String officialAccountId, [Map<String, dynamic>? body]) async {
    final payload = body;
    final response = await _client.patch(ApiPaths.appPath('/iam/oauth/official_accounts/${serializePathParameter(officialAccountId, const PathParameterSpec('officialAccountId', 'simple', false))}'), body: payload, contentType: 'application/json');
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkResourceResponse.fromJson(map);
    })();
  }

  /// Oauth official Accounts custom Menus publish.
  Future<SdkWorkResourceResponse?> oauthOfficialAccountsCustomMenusPublish(String officialAccountId, Map<String, dynamic> body) async {
    final payload = body;
    final response = await _client.post(ApiPaths.appPath('/iam/oauth/official_accounts/${serializePathParameter(officialAccountId, const PathParameterSpec('officialAccountId', 'simple', false))}/custom_menus/publish'), body: payload, contentType: 'application/json');
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkResourceResponse.fromJson(map);
    })();
  }

  /// Oauth official Accounts custom Menus rollback.
  Future<SdkWorkResourceResponse?> oauthOfficialAccountsCustomMenusRollback(String officialAccountId, Map<String, dynamic> body) async {
    final payload = body;
    final response = await _client.post(ApiPaths.appPath('/iam/oauth/official_accounts/${serializePathParameter(officialAccountId, const PathParameterSpec('officialAccountId', 'simple', false))}/custom_menus/rollback'), body: payload, contentType: 'application/json');
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkResourceResponse.fromJson(map);
    })();
  }

  /// Oauth official Accounts custom Menus sync.
  Future<SdkWorkResourceResponse?> oauthOfficialAccountsCustomMenusSync(String officialAccountId, Map<String, dynamic> body) async {
    final payload = body;
    final response = await _client.post(ApiPaths.appPath('/iam/oauth/official_accounts/${serializePathParameter(officialAccountId, const PathParameterSpec('officialAccountId', 'simple', false))}/custom_menus/sync'), body: payload, contentType: 'application/json');
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkResourceResponse.fromJson(map);
    })();
  }

  /// Organization Memberships list.
  Future<IamOrganizationMembershipListResponse?> organizationMembershipsList([int? page, int? pageSize, String? cursor, String? sort, String? q, String? departmentId]) async {
    final query = buildQueryString([
      QueryParameterSpec('page', page, 'form', true, false, null),
      QueryParameterSpec('page_size', pageSize, 'form', true, false, null),
      QueryParameterSpec('cursor', cursor, 'form', true, false, null),
      QueryParameterSpec('sort', sort, 'form', true, false, null),
      QueryParameterSpec('q', q, 'form', true, false, null),
      QueryParameterSpec('department_id', departmentId, 'form', true, false, null)
    ]);
    final response = await _client.get(ApiPaths.appendQueryString(ApiPaths.appPath('/iam/organization_memberships'), query));
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : IamOrganizationMembershipListResponse.fromJson(map);
    })();
  }

  /// Organizations list.
  Future<SdkWorkListResponse?> organizationsList([int? page, int? pageSize, String? cursor, String? sort, String? q]) async {
    final query = buildQueryString([
      QueryParameterSpec('page', page, 'form', true, false, null),
      QueryParameterSpec('page_size', pageSize, 'form', true, false, null),
      QueryParameterSpec('cursor', cursor, 'form', true, false, null),
      QueryParameterSpec('sort', sort, 'form', true, false, null),
      QueryParameterSpec('q', q, 'form', true, false, null)
    ]);
    final response = await _client.get(ApiPaths.appendQueryString(ApiPaths.appPath('/iam/organizations'), query));
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkListResponse.fromJson(map);
    })();
  }

  /// Organizations enterprise Certification retrieve.
  Future<SdkWorkResourceResponse?> organizationsEnterpriseCertificationRetrieve(String organizationId) async {
    final response = await _client.get(ApiPaths.appPath('/iam/organizations/${serializePathParameter(organizationId, const PathParameterSpec('organizationId', 'simple', false))}/enterprise_certification'));
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkResourceResponse.fromJson(map);
    })();
  }

  /// Organizations enterprise Certification create.
  Future<SdkWorkResourceResponse?> organizationsEnterpriseCertificationCreate(String organizationId, Map<String, dynamic> body) async {
    final payload = body;
    final response = await _client.post(ApiPaths.appPath('/iam/organizations/${serializePathParameter(organizationId, const PathParameterSpec('organizationId', 'simple', false))}/enterprise_certification'), body: payload, contentType: 'application/json');
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkResourceResponse.fromJson(map);
    })();
  }

  /// Organizations enterprise Certification resubmissions create.
  Future<SdkWorkResourceResponse?> organizationsEnterpriseCertificationResubmissionsCreate(String organizationId, Map<String, dynamic> body) async {
    final payload = body;
    final response = await _client.post(ApiPaths.appPath('/iam/organizations/${serializePathParameter(organizationId, const PathParameterSpec('organizationId', 'simple', false))}/enterprise_certification/resubmissions'), body: payload, contentType: 'application/json');
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkResourceResponse.fromJson(map);
    })();
  }

  /// Organizations members list.
  Future<IamOrganizationMemberListResponse?> organizationsMembersList(String organizationId, [int? page, int? pageSize, String? cursor, String? sort, String? q, String? role]) async {
    final query = buildQueryString([
      QueryParameterSpec('page', page, 'form', true, false, null),
      QueryParameterSpec('page_size', pageSize, 'form', true, false, null),
      QueryParameterSpec('cursor', cursor, 'form', true, false, null),
      QueryParameterSpec('sort', sort, 'form', true, false, null),
      QueryParameterSpec('q', q, 'form', true, false, null),
      QueryParameterSpec('role', role, 'form', true, false, null)
    ]);
    final response = await _client.get(ApiPaths.appendQueryString(ApiPaths.appPath('/iam/organizations/${serializePathParameter(organizationId, const PathParameterSpec('organizationId', 'simple', false))}/members'), query));
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : IamOrganizationMemberListResponse.fromJson(map);
    })();
  }

  /// Organizations tree retrieve.
  Future<SdkWorkResourceResponse?> organizationsTreeRetrieve() async {
    final response = await _client.get(ApiPaths.appPath('/iam/organizations/tree'));
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkResourceResponse.fromJson(map);
    })();
  }

  /// Persona Catalog retrieve.
  Future<IamPersonaCatalogResponse?> personaCatalogRetrieve() async {
    final response = await _client.get(ApiPaths.appPath('/iam/persona_catalog'));
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : IamPersonaCatalogResponse.fromJson(map);
    })();
  }

  /// Position Assignments list.
  Future<SdkWorkListResponse?> positionAssignmentsList([int? page, int? pageSize, String? cursor, String? sort, String? q]) async {
    final query = buildQueryString([
      QueryParameterSpec('page', page, 'form', true, false, null),
      QueryParameterSpec('page_size', pageSize, 'form', true, false, null),
      QueryParameterSpec('cursor', cursor, 'form', true, false, null),
      QueryParameterSpec('sort', sort, 'form', true, false, null),
      QueryParameterSpec('q', q, 'form', true, false, null)
    ]);
    final response = await _client.get(ApiPaths.appendQueryString(ApiPaths.appPath('/iam/position_assignments'), query));
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkListResponse.fromJson(map);
    })();
  }

  /// Positions list.
  Future<SdkWorkListResponse?> positionsList([int? page, int? pageSize, String? cursor, String? sort, String? q]) async {
    final query = buildQueryString([
      QueryParameterSpec('page', page, 'form', true, false, null),
      QueryParameterSpec('page_size', pageSize, 'form', true, false, null),
      QueryParameterSpec('cursor', cursor, 'form', true, false, null),
      QueryParameterSpec('sort', sort, 'form', true, false, null),
      QueryParameterSpec('q', q, 'form', true, false, null)
    ]);
    final response = await _client.get(ApiPaths.appendQueryString(ApiPaths.appPath('/iam/positions'), query));
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkListResponse.fromJson(map);
    })();
  }

  /// Role Bindings list.
  Future<IamRoleBindingListResponse?> roleBindingsList([int? page, int? pageSize, String? cursor, String? sort, String? q, String? roleId, String? principalKind, String? principalId, String? scopeKind, String? scopeId]) async {
    final query = buildQueryString([
      QueryParameterSpec('page', page, 'form', true, false, null),
      QueryParameterSpec('page_size', pageSize, 'form', true, false, null),
      QueryParameterSpec('cursor', cursor, 'form', true, false, null),
      QueryParameterSpec('sort', sort, 'form', true, false, null),
      QueryParameterSpec('q', q, 'form', true, false, null),
      QueryParameterSpec('role_id', roleId, 'form', true, false, null),
      QueryParameterSpec('principal_kind', principalKind, 'form', true, false, null),
      QueryParameterSpec('principal_id', principalId, 'form', true, false, null),
      QueryParameterSpec('scope_kind', scopeKind, 'form', true, false, null),
      QueryParameterSpec('scope_id', scopeId, 'form', true, false, null)
    ]);
    final response = await _client.get(ApiPaths.appendQueryString(ApiPaths.appPath('/iam/role_bindings'), query));
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : IamRoleBindingListResponse.fromJson(map);
    })();
  }

  /// Users current retrieve.
  Future<SdkWorkResourceResponse?> usersCurrentRetrieve() async {
    final response = await _client.get(ApiPaths.appPath('/iam/users/current'));
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkResourceResponse.fromJson(map);
    })();
  }

  /// Users current update.
  Future<SdkWorkResourceResponse?> usersCurrentUpdate([Map<String, dynamic>? body]) async {
    final payload = body;
    final response = await _client.patch(ApiPaths.appPath('/iam/users/current'), body: payload, contentType: 'application/json');
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkResourceResponse.fromJson(map);
    })();
  }

  /// Users current email Bindings delete.
  Future<void> usersCurrentEmailBindingsDelete() async {
    await _client.delete(ApiPaths.appPath('/iam/users/current/email_bindings'));
  }

  /// Users current email Bindings create.
  Future<SdkWorkResourceResponse?> usersCurrentEmailBindingsCreate(Map<String, dynamic> body) async {
    final payload = body;
    final response = await _client.post(ApiPaths.appPath('/iam/users/current/email_bindings'), body: payload, contentType: 'application/json');
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkResourceResponse.fromJson(map);
    })();
  }

  /// Users current password update.
  Future<SdkWorkResourceResponse?> usersCurrentPasswordUpdate([Map<String, dynamic>? body]) async {
    final payload = body;
    final response = await _client.patch(ApiPaths.appPath('/iam/users/current/password'), body: payload, contentType: 'application/json');
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkResourceResponse.fromJson(map);
    })();
  }

  /// Users current persona delete.
  Future<void> usersCurrentPersonaDelete() async {
    await _client.delete(ApiPaths.appPath('/iam/users/current/persona'));
  }

  /// Users current persona retrieve.
  Future<IamUserPersonaResponse?> usersCurrentPersonaRetrieve() async {
    final response = await _client.get(ApiPaths.appPath('/iam/users/current/persona'));
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : IamUserPersonaResponse.fromJson(map);
    })();
  }

  /// Users current persona update.
  Future<IamUserPersonaResponse?> usersCurrentPersonaUpdate(IamUserPersonaUpdateCommand body) async {
    final payload = body.toJson();
    final response = await _client.put(ApiPaths.appPath('/iam/users/current/persona'), body: payload, contentType: 'application/json');
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : IamUserPersonaResponse.fromJson(map);
    })();
  }

  /// Users current phone Bindings delete.
  Future<void> usersCurrentPhoneBindingsDelete() async {
    await _client.delete(ApiPaths.appPath('/iam/users/current/phone_bindings'));
  }

  /// Users current phone Bindings create.
  Future<SdkWorkResourceResponse?> usersCurrentPhoneBindingsCreate(Map<String, dynamic> body) async {
    final payload = body;
    final response = await _client.post(ApiPaths.appPath('/iam/users/current/phone_bindings'), body: payload, contentType: 'application/json');
    return (() {
      final map = sdkworkResponseAsMap(response);
      return map == null ? null : SdkWorkResourceResponse.fromJson(map);
    })();
  }
}

class PathParameterSpec {
  final String name;
  final String style;
  final bool explode;

  const PathParameterSpec(this.name, this.style, this.explode);
}

String serializePathParameter(dynamic value, PathParameterSpec spec) {
  if (value == null) return '';
  final style = spec.style.trim().isEmpty ? 'simple' : spec.style;
  if (value is Iterable) {
    return serializePathArray(spec.name, value, style, spec.explode);
  }
  if (value is Map) {
    return serializePathObject(spec.name, value, style, spec.explode);
  }
  return pathPrimitivePrefix(spec.name, style) + Uri.encodeComponent(value.toString());
}

String serializePathArray(String name, Iterable values, String style, bool explode) {
  final serialized = values.where((item) => item != null).map((item) => Uri.encodeComponent(item.toString())).toList();
  if (serialized.isEmpty) return pathPrefix(name, style);
  if (style == 'matrix') {
    if (explode) {
      return serialized.map((item) => ';$name=$item').join();
    }
    return ';$name=${serialized.join(',')}';
  }
  final separator = explode ? '.' : ',';
  return pathPrefix(name, style) + serialized.join(separator);
}

String serializePathObject(String name, Map values, String style, bool explode) {
  final entries = <String>[];
  final exploded = <String>[];
  values.forEach((key, value) {
    if (value == null) return;
    final escapedKey = Uri.encodeComponent(key.toString());
    final escapedValue = Uri.encodeComponent(value.toString());
    if (explode) {
      if (style == 'matrix') {
        exploded.add(';$escapedKey=$escapedValue');
      } else {
        exploded.add('$escapedKey=$escapedValue');
      }
    } else {
      entries.add(escapedKey);
      entries.add(escapedValue);
    }
  });
  if (style == 'matrix') {
    if (explode) return exploded.join();
    return ';$name=${entries.join(',')}';
  }
  if (explode) {
    final separator = style == 'label' ? '.' : ',';
    return pathPrefix(name, style) + exploded.join(separator);
  }
  return pathPrefix(name, style) + entries.join(',');
}

String pathPrefix(String name, String style) {
  if (style == 'label') return '.';
  if (style == 'matrix') return ';$name';
  return '';
}

String pathPrimitivePrefix(String name, String style) {
  return style == 'matrix' ? ';$name=' : pathPrefix(name, style);
}
class QueryParameterSpec {
  final String name;
  final dynamic value;
  final String style;
  final bool explode;
  final bool allowReserved;
  final String? contentType;

  const QueryParameterSpec(
    this.name,
    this.value,
    this.style,
    this.explode,
    this.allowReserved,
    this.contentType,
  );
}

String buildQueryString(List<QueryParameterSpec> parameters) {
  final pairs = <String>[];
  for (final parameter in parameters) {
    appendSerializedParameter(pairs, parameter);
  }
  return pairs.join('&');
}

void appendSerializedParameter(List<String> pairs, QueryParameterSpec parameter) {
  final value = parameter.value;
  if (value == null) return;

  final contentType = parameter.contentType;
  if (contentType != null && contentType.trim().isNotEmpty) {
    pairs.add('${urlEncode(parameter.name)}=${encodeQueryValue(jsonEncode(value), parameter.allowReserved)}');
    return;
  }

  final style = parameter.style.trim().isEmpty ? 'form' : parameter.style;
  if (style == 'deepObject' && value is Map) {
    appendDeepObjectParameter(pairs, parameter.name, value, parameter.allowReserved);
    return;
  }
  if (value is Iterable) {
    appendArrayParameter(pairs, parameter.name, value, style, parameter.explode, parameter.allowReserved);
    return;
  }
  if (value is Map) {
    appendObjectParameter(pairs, parameter.name, value, style, parameter.explode, parameter.allowReserved);
    return;
  }
  pairs.add('${urlEncode(parameter.name)}=${encodeQueryValue(value.toString(), parameter.allowReserved)}');
}

void appendArrayParameter(
  List<String> pairs,
  String name,
  Iterable values,
  String style,
  bool explode,
  bool allowReserved,
) {
  final serialized = values.where((item) => item != null).map((item) => item.toString()).toList();
  if (serialized.isEmpty) return;
  if (style == 'form' && explode) {
    for (final item in serialized) {
      pairs.add('${urlEncode(name)}=${encodeQueryValue(item, allowReserved)}');
    }
    return;
  }
  pairs.add('${urlEncode(name)}=${encodeQueryValue(serialized.join(','), allowReserved)}');
}

void appendObjectParameter(
  List<String> pairs,
  String name,
  Map values,
  String style,
  bool explode,
  bool allowReserved,
) {
  final serialized = <String>[];
  values.forEach((key, value) {
    if (value == null) return;
    if (style == 'form' && explode) {
      pairs.add('${urlEncode(key.toString())}=${encodeQueryValue(value.toString(), allowReserved)}');
      return;
    }
    serialized.add(key.toString());
    serialized.add(value.toString());
  });
  if (serialized.isNotEmpty) {
    pairs.add('${urlEncode(name)}=${encodeQueryValue(serialized.join(','), allowReserved)}');
  }
}

void appendDeepObjectParameter(List<String> pairs, String name, Map values, bool allowReserved) {
  values.forEach((key, value) {
    if (value != null) {
      pairs.add('${urlEncode('$name[$key]')}=${encodeQueryValue(value.toString(), allowReserved)}');
    }
  });
}

String encodeQueryValue(String value, bool allowReserved) {
  var encoded = urlEncode(value);
  if (!allowReserved) return encoded;
  const replacements = <String, String>{
    '%3A': ':',
    '%2F': '/',
    '%3F': '?',
    '%23': '#',
    '%5B': '[',
    '%5D': ']',
    '%40': '@',
    '%21': '!',
    '%24': r'$',
    '%26': '&',
    '%27': "'",
    '%28': '(',
    '%29': ')',
    '%2A': '*',
    '%2B': '+',
    '%2C': ',',
    '%3B': ';',
    '%3D': '=',
  };
  replacements.forEach((escaped, reserved) {
    encoded = encoded.replaceAll(escaped, reserved);
  });
  return encoded;
}

String urlEncode(String value) => Uri.encodeQueryComponent(value);
