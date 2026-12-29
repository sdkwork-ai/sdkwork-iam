package com.sdkwork.iam.app.sdk.api;

import com.fasterxml.jackson.core.type.TypeReference;
import com.sdkwork.iam.app.sdk.http.HttpClient;
import com.sdkwork.iam.app.sdk.model.*;
import java.util.List;
import java.util.Map;

public class IamApi {
    private final HttpClient client;

    public IamApi(HttpClient client) {
        this.client = client;
    }

    /** App Access Tokens create. */
    public IamAppAccessTokenResponse appAccessTokensCreate(IamAppAccessTokenCreateCommand body) throws Exception {
        Object raw = client.post(ApiPaths.appPath("/iam/app_access_tokens"), body, null, null, "application/json");
        return client.convertValue(raw, new TypeReference<IamAppAccessTokenResponse>() {});
    }

    /** Department Assignments list. */
    public SdkWorkListResponse departmentAssignmentsList(Integer page, Integer pageSize, String cursor, String sort, String q, String departmentId, Boolean includeDescendants) throws Exception {
        String query = buildQueryString(List.of(
            new QueryParameterSpec("page", page, "form", true, false, null),
            new QueryParameterSpec("page_size", pageSize, "form", true, false, null),
            new QueryParameterSpec("cursor", cursor, "form", true, false, null),
            new QueryParameterSpec("sort", sort, "form", true, false, null),
            new QueryParameterSpec("q", q, "form", true, false, null),
            new QueryParameterSpec("department_id", departmentId, "form", true, false, null),
            new QueryParameterSpec("include_descendants", includeDescendants, "form", true, false, null)
        ));
        Object raw = client.get(ApiPaths.appendQueryString(ApiPaths.appPath("/iam/department_assignments"), query));
        return client.convertValue(raw, new TypeReference<SdkWorkListResponse>() {});
    }

    /** Departments list. */
    public SdkWorkListResponse departmentsList(Integer page, Integer pageSize, String cursor, String sort, String q) throws Exception {
        String query = buildQueryString(List.of(
            new QueryParameterSpec("page", page, "form", true, false, null),
            new QueryParameterSpec("page_size", pageSize, "form", true, false, null),
            new QueryParameterSpec("cursor", cursor, "form", true, false, null),
            new QueryParameterSpec("sort", sort, "form", true, false, null),
            new QueryParameterSpec("q", q, "form", true, false, null)
        ));
        Object raw = client.get(ApiPaths.appendQueryString(ApiPaths.appPath("/iam/departments"), query));
        return client.convertValue(raw, new TypeReference<SdkWorkListResponse>() {});
    }

    /** Departments tree retrieve. */
    public SdkWorkResourceResponse departmentsTreeRetrieve() throws Exception {
        Object raw = client.get(ApiPaths.appPath("/iam/departments/tree"));
        return client.convertValue(raw, new TypeReference<SdkWorkResourceResponse>() {});
    }

    /** Enterprise Certification Profiles list. */
    public SdkWorkListResponse enterpriseCertificationProfilesList(Integer page, Integer pageSize, String cursor, String sort, String q) throws Exception {
        String query = buildQueryString(List.of(
            new QueryParameterSpec("page", page, "form", true, false, null),
            new QueryParameterSpec("page_size", pageSize, "form", true, false, null),
            new QueryParameterSpec("cursor", cursor, "form", true, false, null),
            new QueryParameterSpec("sort", sort, "form", true, false, null),
            new QueryParameterSpec("q", q, "form", true, false, null)
        ));
        Object raw = client.get(ApiPaths.appendQueryString(ApiPaths.appPath("/iam/enterprise_certification_profiles"), query));
        return client.convertValue(raw, new TypeReference<SdkWorkListResponse>() {});
    }

    /** Enterprise Certification Evidence create. */
    public SdkWorkResourceResponse enterpriseCertificationEvidenceCreate(Map<String, Object> body) throws Exception {
        Object raw = client.post(ApiPaths.appPath("/iam/enterprise_certifications/evidence"), body, null, null, "application/json");
        return client.convertValue(raw, new TypeReference<SdkWorkResourceResponse>() {});
    }

    /** Invite policy retrieve. */
    public SdkWorkResourceResponse invitePolicyRetrieve() throws Exception {
        Object raw = client.request("GET", ApiPaths.appPath("/iam/invite/policy"), null, null, null, null, false, true);
        return client.convertValue(raw, new TypeReference<SdkWorkResourceResponse>() {});
    }

    /** Invites claim create. */
    public SdkWorkResourceResponse invitesClaimCreate(Map<String, Object> body) throws Exception {
        Object raw = client.post(ApiPaths.appPath("/iam/invites/claim"), body, null, null, "application/json");
        return client.convertValue(raw, new TypeReference<SdkWorkResourceResponse>() {});
    }

    /** Invites me retrieve. */
    public SdkWorkResourceResponse invitesMeRetrieve() throws Exception {
        Object raw = client.get(ApiPaths.appPath("/iam/invites/me"));
        return client.convertValue(raw, new TypeReference<SdkWorkResourceResponse>() {});
    }

    /** Invites records list. */
    public SdkWorkListResponse invitesRecordsList(Integer page, Integer pageSize, String cursor, String sort, String q) throws Exception {
        String query = buildQueryString(List.of(
            new QueryParameterSpec("page", page, "form", true, false, null),
            new QueryParameterSpec("page_size", pageSize, "form", true, false, null),
            new QueryParameterSpec("cursor", cursor, "form", true, false, null),
            new QueryParameterSpec("sort", sort, "form", true, false, null),
            new QueryParameterSpec("q", q, "form", true, false, null)
        ));
        Object raw = client.get(ApiPaths.appendQueryString(ApiPaths.appPath("/iam/invites/records"), query));
        return client.convertValue(raw, new TypeReference<SdkWorkListResponse>() {});
    }

    /** Invites rewards list. */
    public SdkWorkListResponse invitesRewardsList(Integer page, Integer pageSize, String cursor, String sort, String q) throws Exception {
        String query = buildQueryString(List.of(
            new QueryParameterSpec("page", page, "form", true, false, null),
            new QueryParameterSpec("page_size", pageSize, "form", true, false, null),
            new QueryParameterSpec("cursor", cursor, "form", true, false, null),
            new QueryParameterSpec("sort", sort, "form", true, false, null),
            new QueryParameterSpec("q", q, "form", true, false, null)
        ));
        Object raw = client.get(ApiPaths.appendQueryString(ApiPaths.appPath("/iam/invites/rewards"), query));
        return client.convertValue(raw, new TypeReference<SdkWorkListResponse>() {});
    }

    /** Invites statistics retrieve. */
    public SdkWorkResourceResponse invitesStatisticsRetrieve() throws Exception {
        Object raw = client.get(ApiPaths.appPath("/iam/invites/statistics"));
        return client.convertValue(raw, new TypeReference<SdkWorkResourceResponse>() {});
    }

    /** Invites validate create. */
    public SdkWorkResourceResponse invitesValidateCreate(Map<String, Object> body) throws Exception {
        Object raw = client.request("POST", ApiPaths.appPath("/iam/invites/validate"), body, null, null, "application/json", false, true);
        return client.convertValue(raw, new TypeReference<SdkWorkResourceResponse>() {});
    }

    /** Oauth official Account Settings retrieve. */
    public SdkWorkResourceResponse oauthOfficialAccountSettingsRetrieve() throws Exception {
        Object raw = client.get(ApiPaths.appPath("/iam/oauth/official_account_settings"));
        return client.convertValue(raw, new TypeReference<SdkWorkResourceResponse>() {});
    }

    /** Oauth official Accounts list. */
    public SdkWorkListResponse oauthOfficialAccountsList(Integer page, Integer pageSize, String cursor, String sort, String q) throws Exception {
        String query = buildQueryString(List.of(
            new QueryParameterSpec("page", page, "form", true, false, null),
            new QueryParameterSpec("page_size", pageSize, "form", true, false, null),
            new QueryParameterSpec("cursor", cursor, "form", true, false, null),
            new QueryParameterSpec("sort", sort, "form", true, false, null),
            new QueryParameterSpec("q", q, "form", true, false, null)
        ));
        Object raw = client.get(ApiPaths.appendQueryString(ApiPaths.appPath("/iam/oauth/official_accounts"), query));
        return client.convertValue(raw, new TypeReference<SdkWorkListResponse>() {});
    }

    /** Oauth official Accounts create. */
    public SdkWorkResourceResponse oauthOfficialAccountsCreate(Map<String, Object> body) throws Exception {
        Object raw = client.post(ApiPaths.appPath("/iam/oauth/official_accounts"), body, null, null, "application/json");
        return client.convertValue(raw, new TypeReference<SdkWorkResourceResponse>() {});
    }

    /** Oauth official Accounts delete. */
    public Void oauthOfficialAccountsDelete(String officialAccountId) throws Exception {
        client.delete(ApiPaths.appPath("/iam/oauth/official_accounts/" + serializePathParameter(officialAccountId, new PathParameterSpec("officialAccountId", "simple", false)) + ""));
        return null;
    }

    /** Oauth official Accounts retrieve. */
    public SdkWorkResourceResponse oauthOfficialAccountsRetrieve(String officialAccountId) throws Exception {
        Object raw = client.get(ApiPaths.appPath("/iam/oauth/official_accounts/" + serializePathParameter(officialAccountId, new PathParameterSpec("officialAccountId", "simple", false)) + ""));
        return client.convertValue(raw, new TypeReference<SdkWorkResourceResponse>() {});
    }

    /** Oauth official Accounts update. */
    public SdkWorkResourceResponse oauthOfficialAccountsUpdate(String officialAccountId, Map<String, Object> body) throws Exception {
        Object raw = client.patch(ApiPaths.appPath("/iam/oauth/official_accounts/" + serializePathParameter(officialAccountId, new PathParameterSpec("officialAccountId", "simple", false)) + ""), body, null, null, "application/json");
        return client.convertValue(raw, new TypeReference<SdkWorkResourceResponse>() {});
    }

    /** Oauth official Accounts custom Menus publish. */
    public SdkWorkResourceResponse oauthOfficialAccountsCustomMenusPublish(String officialAccountId, Map<String, Object> body) throws Exception {
        Object raw = client.post(ApiPaths.appPath("/iam/oauth/official_accounts/" + serializePathParameter(officialAccountId, new PathParameterSpec("officialAccountId", "simple", false)) + "/custom_menus/publish"), body, null, null, "application/json");
        return client.convertValue(raw, new TypeReference<SdkWorkResourceResponse>() {});
    }

    /** Oauth official Accounts custom Menus rollback. */
    public SdkWorkResourceResponse oauthOfficialAccountsCustomMenusRollback(String officialAccountId, Map<String, Object> body) throws Exception {
        Object raw = client.post(ApiPaths.appPath("/iam/oauth/official_accounts/" + serializePathParameter(officialAccountId, new PathParameterSpec("officialAccountId", "simple", false)) + "/custom_menus/rollback"), body, null, null, "application/json");
        return client.convertValue(raw, new TypeReference<SdkWorkResourceResponse>() {});
    }

    /** Oauth official Accounts custom Menus sync. */
    public SdkWorkResourceResponse oauthOfficialAccountsCustomMenusSync(String officialAccountId, Map<String, Object> body) throws Exception {
        Object raw = client.post(ApiPaths.appPath("/iam/oauth/official_accounts/" + serializePathParameter(officialAccountId, new PathParameterSpec("officialAccountId", "simple", false)) + "/custom_menus/sync"), body, null, null, "application/json");
        return client.convertValue(raw, new TypeReference<SdkWorkResourceResponse>() {});
    }

    /** Organization Memberships list. */
    public IamOrganizationMembershipListResponse organizationMembershipsList(Integer page, Integer pageSize, String cursor, String sort, String q, String departmentId) throws Exception {
        String query = buildQueryString(List.of(
            new QueryParameterSpec("page", page, "form", true, false, null),
            new QueryParameterSpec("page_size", pageSize, "form", true, false, null),
            new QueryParameterSpec("cursor", cursor, "form", true, false, null),
            new QueryParameterSpec("sort", sort, "form", true, false, null),
            new QueryParameterSpec("q", q, "form", true, false, null),
            new QueryParameterSpec("department_id", departmentId, "form", true, false, null)
        ));
        Object raw = client.get(ApiPaths.appendQueryString(ApiPaths.appPath("/iam/organization_memberships"), query));
        return client.convertValue(raw, new TypeReference<IamOrganizationMembershipListResponse>() {});
    }

    /** Organizations list. */
    public SdkWorkListResponse organizationsList(Integer page, Integer pageSize, String cursor, String sort, String q) throws Exception {
        String query = buildQueryString(List.of(
            new QueryParameterSpec("page", page, "form", true, false, null),
            new QueryParameterSpec("page_size", pageSize, "form", true, false, null),
            new QueryParameterSpec("cursor", cursor, "form", true, false, null),
            new QueryParameterSpec("sort", sort, "form", true, false, null),
            new QueryParameterSpec("q", q, "form", true, false, null)
        ));
        Object raw = client.get(ApiPaths.appendQueryString(ApiPaths.appPath("/iam/organizations"), query));
        return client.convertValue(raw, new TypeReference<SdkWorkListResponse>() {});
    }

    /** Organizations enterprise Certification retrieve. */
    public SdkWorkResourceResponse organizationsEnterpriseCertificationRetrieve(String organizationId) throws Exception {
        Object raw = client.get(ApiPaths.appPath("/iam/organizations/" + serializePathParameter(organizationId, new PathParameterSpec("organizationId", "simple", false)) + "/enterprise_certification"));
        return client.convertValue(raw, new TypeReference<SdkWorkResourceResponse>() {});
    }

    /** Organizations enterprise Certification create. */
    public SdkWorkResourceResponse organizationsEnterpriseCertificationCreate(String organizationId, Map<String, Object> body) throws Exception {
        Object raw = client.post(ApiPaths.appPath("/iam/organizations/" + serializePathParameter(organizationId, new PathParameterSpec("organizationId", "simple", false)) + "/enterprise_certification"), body, null, null, "application/json");
        return client.convertValue(raw, new TypeReference<SdkWorkResourceResponse>() {});
    }

    /** Organizations enterprise Certification resubmissions create. */
    public SdkWorkResourceResponse organizationsEnterpriseCertificationResubmissionsCreate(String organizationId, Map<String, Object> body) throws Exception {
        Object raw = client.post(ApiPaths.appPath("/iam/organizations/" + serializePathParameter(organizationId, new PathParameterSpec("organizationId", "simple", false)) + "/enterprise_certification/resubmissions"), body, null, null, "application/json");
        return client.convertValue(raw, new TypeReference<SdkWorkResourceResponse>() {});
    }

    /** Organizations members list. */
    public IamOrganizationMemberListResponse organizationsMembersList(String organizationId, Integer page, Integer pageSize, String cursor, String sort, String q, String role) throws Exception {
        String query = buildQueryString(List.of(
            new QueryParameterSpec("page", page, "form", true, false, null),
            new QueryParameterSpec("page_size", pageSize, "form", true, false, null),
            new QueryParameterSpec("cursor", cursor, "form", true, false, null),
            new QueryParameterSpec("sort", sort, "form", true, false, null),
            new QueryParameterSpec("q", q, "form", true, false, null),
            new QueryParameterSpec("role", role, "form", true, false, null)
        ));
        Object raw = client.get(ApiPaths.appendQueryString(ApiPaths.appPath("/iam/organizations/" + serializePathParameter(organizationId, new PathParameterSpec("organizationId", "simple", false)) + "/members"), query));
        return client.convertValue(raw, new TypeReference<IamOrganizationMemberListResponse>() {});
    }

    /** Organizations tree retrieve. */
    public SdkWorkResourceResponse organizationsTreeRetrieve() throws Exception {
        Object raw = client.get(ApiPaths.appPath("/iam/organizations/tree"));
        return client.convertValue(raw, new TypeReference<SdkWorkResourceResponse>() {});
    }

    /** Persona Catalog retrieve. */
    public IamPersonaCatalogResponse personaCatalogRetrieve() throws Exception {
        Object raw = client.get(ApiPaths.appPath("/iam/persona_catalog"));
        return client.convertValue(raw, new TypeReference<IamPersonaCatalogResponse>() {});
    }

    /** Position Assignments list. */
    public SdkWorkListResponse positionAssignmentsList(Integer page, Integer pageSize, String cursor, String sort, String q) throws Exception {
        String query = buildQueryString(List.of(
            new QueryParameterSpec("page", page, "form", true, false, null),
            new QueryParameterSpec("page_size", pageSize, "form", true, false, null),
            new QueryParameterSpec("cursor", cursor, "form", true, false, null),
            new QueryParameterSpec("sort", sort, "form", true, false, null),
            new QueryParameterSpec("q", q, "form", true, false, null)
        ));
        Object raw = client.get(ApiPaths.appendQueryString(ApiPaths.appPath("/iam/position_assignments"), query));
        return client.convertValue(raw, new TypeReference<SdkWorkListResponse>() {});
    }

    /** Positions list. */
    public SdkWorkListResponse positionsList(Integer page, Integer pageSize, String cursor, String sort, String q) throws Exception {
        String query = buildQueryString(List.of(
            new QueryParameterSpec("page", page, "form", true, false, null),
            new QueryParameterSpec("page_size", pageSize, "form", true, false, null),
            new QueryParameterSpec("cursor", cursor, "form", true, false, null),
            new QueryParameterSpec("sort", sort, "form", true, false, null),
            new QueryParameterSpec("q", q, "form", true, false, null)
        ));
        Object raw = client.get(ApiPaths.appendQueryString(ApiPaths.appPath("/iam/positions"), query));
        return client.convertValue(raw, new TypeReference<SdkWorkListResponse>() {});
    }

    /** Role Bindings list. */
    public IamRoleBindingListResponse roleBindingsList(Integer page, Integer pageSize, String cursor, String sort, String q, String roleId, String principalKind, String principalId, String scopeKind, String scopeId) throws Exception {
        String query = buildQueryString(List.of(
            new QueryParameterSpec("page", page, "form", true, false, null),
            new QueryParameterSpec("page_size", pageSize, "form", true, false, null),
            new QueryParameterSpec("cursor", cursor, "form", true, false, null),
            new QueryParameterSpec("sort", sort, "form", true, false, null),
            new QueryParameterSpec("q", q, "form", true, false, null),
            new QueryParameterSpec("role_id", roleId, "form", true, false, null),
            new QueryParameterSpec("principal_kind", principalKind, "form", true, false, null),
            new QueryParameterSpec("principal_id", principalId, "form", true, false, null),
            new QueryParameterSpec("scope_kind", scopeKind, "form", true, false, null),
            new QueryParameterSpec("scope_id", scopeId, "form", true, false, null)
        ));
        Object raw = client.get(ApiPaths.appendQueryString(ApiPaths.appPath("/iam/role_bindings"), query));
        return client.convertValue(raw, new TypeReference<IamRoleBindingListResponse>() {});
    }

    /** Users current retrieve. */
    public SdkWorkResourceResponse usersCurrentRetrieve() throws Exception {
        Object raw = client.get(ApiPaths.appPath("/iam/users/current"));
        return client.convertValue(raw, new TypeReference<SdkWorkResourceResponse>() {});
    }

    /** Users current update. */
    public SdkWorkResourceResponse usersCurrentUpdate(Map<String, Object> body) throws Exception {
        Object raw = client.patch(ApiPaths.appPath("/iam/users/current"), body, null, null, "application/json");
        return client.convertValue(raw, new TypeReference<SdkWorkResourceResponse>() {});
    }

    /** Users current email Bindings delete. */
    public Void usersCurrentEmailBindingsDelete() throws Exception {
        client.delete(ApiPaths.appPath("/iam/users/current/email_bindings"));
        return null;
    }

    /** Users current email Bindings create. */
    public SdkWorkResourceResponse usersCurrentEmailBindingsCreate(Map<String, Object> body) throws Exception {
        Object raw = client.post(ApiPaths.appPath("/iam/users/current/email_bindings"), body, null, null, "application/json");
        return client.convertValue(raw, new TypeReference<SdkWorkResourceResponse>() {});
    }

    /** Users current password update. */
    public SdkWorkResourceResponse usersCurrentPasswordUpdate(Map<String, Object> body) throws Exception {
        Object raw = client.patch(ApiPaths.appPath("/iam/users/current/password"), body, null, null, "application/json");
        return client.convertValue(raw, new TypeReference<SdkWorkResourceResponse>() {});
    }

    /** Users current persona delete. */
    public Void usersCurrentPersonaDelete() throws Exception {
        client.delete(ApiPaths.appPath("/iam/users/current/persona"));
        return null;
    }

    /** Users current persona retrieve. */
    public IamUserPersonaResponse usersCurrentPersonaRetrieve() throws Exception {
        Object raw = client.get(ApiPaths.appPath("/iam/users/current/persona"));
        return client.convertValue(raw, new TypeReference<IamUserPersonaResponse>() {});
    }

    /** Users current persona update. */
    public IamUserPersonaResponse usersCurrentPersonaUpdate(IamUserPersonaUpdateCommand body) throws Exception {
        Object raw = client.put(ApiPaths.appPath("/iam/users/current/persona"), body, null, null, "application/json");
        return client.convertValue(raw, new TypeReference<IamUserPersonaResponse>() {});
    }

    /** Users current phone Bindings delete. */
    public Void usersCurrentPhoneBindingsDelete() throws Exception {
        client.delete(ApiPaths.appPath("/iam/users/current/phone_bindings"));
        return null;
    }

    /** Users current phone Bindings create. */
    public SdkWorkResourceResponse usersCurrentPhoneBindingsCreate(Map<String, Object> body) throws Exception {
        Object raw = client.post(ApiPaths.appPath("/iam/users/current/phone_bindings"), body, null, null, "application/json");
        return client.convertValue(raw, new TypeReference<SdkWorkResourceResponse>() {});
    }

    private record PathParameterSpec(String name, String style, boolean explode) {}

    private static String serializePathParameter(Object value, PathParameterSpec spec) {
        if (value == null) {
            return "";
        }
        String style = spec.style() == null || spec.style().isBlank() ? "simple" : spec.style();
        if (value instanceof Iterable<?> iterable) {
            return serializePathArray(spec.name(), iterable, style, spec.explode());
        }
        if (value instanceof Map<?, ?> map) {
            return serializePathObject(spec.name(), map, style, spec.explode());
        }
        return pathPrimitivePrefix(spec.name(), style) + pathEncode(String.valueOf(value));
    }

    private static String serializePathArray(String name, Iterable<?> values, String style, boolean explode) {
        List<String> serialized = new java.util.ArrayList<>();
        for (Object item : values) {
            if (item != null) {
                serialized.add(pathEncode(String.valueOf(item)));
            }
        }
        if (serialized.isEmpty()) {
            return pathPrefix(name, style);
        }
        if ("matrix".equals(style)) {
            if (explode) {
                List<String> parts = new java.util.ArrayList<>();
                for (String item : serialized) {
                    parts.add(";" + name + "=" + item);
                }
                return String.join("", parts);
            }
            return ";" + name + "=" + String.join(",", serialized);
        }
        String separator = explode ? "." : ",";
        return pathPrefix(name, style) + String.join(separator, serialized);
    }

    private static String serializePathObject(String name, Map<?, ?> values, String style, boolean explode) {
        List<String> entries = new java.util.ArrayList<>();
        List<String> exploded = new java.util.ArrayList<>();
        values.forEach((key, value) -> {
            if (value == null) {
                return;
            }
            String escapedKey = pathEncode(String.valueOf(key));
            String escapedValue = pathEncode(String.valueOf(value));
            if (explode) {
                if ("matrix".equals(style)) {
                    exploded.add(";" + escapedKey + "=" + escapedValue);
                } else {
                    exploded.add(escapedKey + "=" + escapedValue);
                }
            } else {
                entries.add(escapedKey);
                entries.add(escapedValue);
            }
        });
        if ("matrix".equals(style)) {
            if (explode) {
                return String.join("", exploded);
            }
            return ";" + name + "=" + String.join(",", entries);
        }
        if (explode) {
            String separator = "label".equals(style) ? "." : ",";
            return pathPrefix(name, style) + String.join(separator, exploded);
        }
        return pathPrefix(name, style) + String.join(",", entries);
    }

    private static String pathPrefix(String name, String style) {
        if ("label".equals(style)) {
            return ".";
        }
        if ("matrix".equals(style)) {
            return ";" + name;
        }
        return "";
    }

    private static String pathPrimitivePrefix(String name, String style) {
        if ("matrix".equals(style)) {
            return ";" + name + "=";
        }
        return pathPrefix(name, style);
    }

    private static String pathEncode(String value) {
        return java.net.URLEncoder.encode(value, java.nio.charset.StandardCharsets.UTF_8).replace("+", "%20");
    }

    private record QueryParameterSpec(String name, Object value, String style, boolean explode, boolean allowReserved, String contentType) {}

    private static String buildQueryString(List<QueryParameterSpec> parameters) throws Exception {
        List<String> pairs = new java.util.ArrayList<>();
        for (QueryParameterSpec parameter : parameters) {
            appendSerializedParameter(pairs, parameter);
        }
        return String.join("&", pairs);
    }

    private static void appendSerializedParameter(List<String> pairs, QueryParameterSpec parameter) throws Exception {
        if (parameter.value() == null) {
            return;
        }
        if (parameter.contentType() != null && !parameter.contentType().isBlank()) {
            String json = clientObjectMapper().writeValueAsString(parameter.value());
            pairs.add(urlEncode(parameter.name()) + "=" + encodeQueryValue(json, parameter.allowReserved()));
            return;
        }

        String style = parameter.style() == null || parameter.style().isBlank() ? "form" : parameter.style();
        Object value = parameter.value();
        if ("deepObject".equals(style) && value instanceof Map<?, ?> map) {
            appendDeepObjectParameter(pairs, parameter.name(), map, parameter.allowReserved());
        } else if (value instanceof Iterable<?> iterable) {
            appendArrayParameter(pairs, parameter.name(), iterable, style, parameter.explode(), parameter.allowReserved());
        } else if (value instanceof Map<?, ?> map) {
            appendObjectParameter(pairs, parameter.name(), map, style, parameter.explode(), parameter.allowReserved());
        } else {
            pairs.add(urlEncode(parameter.name()) + "=" + encodeQueryValue(String.valueOf(value), parameter.allowReserved()));
        }
    }

    private static void appendArrayParameter(List<String> pairs, String name, Iterable<?> values, String style, boolean explode, boolean allowReserved) {
        List<String> serialized = new java.util.ArrayList<>();
        for (Object item : values) {
            if (item != null) {
                serialized.add(String.valueOf(item));
            }
        }
        if (serialized.isEmpty()) {
            return;
        }
        if ("form".equals(style) && explode) {
            for (String item : serialized) {
                pairs.add(urlEncode(name) + "=" + encodeQueryValue(item, allowReserved));
            }
            return;
        }
        pairs.add(urlEncode(name) + "=" + encodeQueryValue(String.join(",", serialized), allowReserved));
    }

    private static void appendObjectParameter(List<String> pairs, String name, Map<?, ?> values, String style, boolean explode, boolean allowReserved) {
        List<String> serialized = new java.util.ArrayList<>();
        values.forEach((key, value) -> {
            if (value == null) {
                return;
            }
            if ("form".equals(style) && explode) {
                pairs.add(urlEncode(String.valueOf(key)) + "=" + encodeQueryValue(String.valueOf(value), allowReserved));
            } else {
                serialized.add(String.valueOf(key));
                serialized.add(String.valueOf(value));
            }
        });
        if (!serialized.isEmpty()) {
            pairs.add(urlEncode(name) + "=" + encodeQueryValue(String.join(",", serialized), allowReserved));
        }
    }

    private static void appendDeepObjectParameter(List<String> pairs, String name, Map<?, ?> values, boolean allowReserved) {
        values.forEach((key, value) -> {
            if (value != null) {
                pairs.add(urlEncode(name + "[" + key + "]") + "=" + encodeQueryValue(String.valueOf(value), allowReserved));
            }
        });
    }

    private static String encodeQueryValue(String value, boolean allowReserved) {
        String encoded = urlEncode(value);
        if (!allowReserved) {
            return encoded;
        }
        return encoded
            .replace("%3A", ":").replace("%2F", "/").replace("%3F", "?").replace("%23", "#")
            .replace("%5B", "[").replace("%5D", "]").replace("%40", "@").replace("%21", "!")
            .replace("%24", "$").replace("%26", "&").replace("%27", "'").replace("%28", "(")
            .replace("%29", ")").replace("%2A", "*").replace("%2B", "+").replace("%2C", ",")
            .replace("%3B", ";").replace("%3D", "=");
    }

    private static com.fasterxml.jackson.databind.ObjectMapper clientObjectMapper() {
        return new com.fasterxml.jackson.databind.ObjectMapper();
    }


    private static String urlEncode(String value) {
        return java.net.URLEncoder.encode(value, java.nio.charset.StandardCharsets.UTF_8);
    }
}
