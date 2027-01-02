pub mod bootstrap_subject;
pub mod discover;
pub mod manifest;
pub mod materialize;
pub mod merge;
pub mod validate;

pub use bootstrap_subject::{
    DEFAULT_BOOTSTRAP_ADMIN_DISPLAY_NAME, DEFAULT_BOOTSTRAP_ADMIN_EMAIL,
    DEFAULT_BOOTSTRAP_ADMIN_ORGANIZATION_CODE, DEFAULT_BOOTSTRAP_ADMIN_ORGANIZATION_ID,
    DEFAULT_BOOTSTRAP_ADMIN_ORGANIZATION_MEMBERSHIP_ID, DEFAULT_BOOTSTRAP_ADMIN_ORGANIZATION_NAME,
    DEFAULT_BOOTSTRAP_ADMIN_ORGANIZATION_PATH,
    DEFAULT_BOOTSTRAP_ADMIN_ORGANIZATION_ROOT_CLOSURE_ID,
    DEFAULT_BOOTSTRAP_ADMIN_ORGANIZATION_SELF_CLOSURE_ID, DEFAULT_BOOTSTRAP_ADMIN_USERNAME,
    DEFAULT_BOOTSTRAP_ADMIN_USER_ID, DEFAULT_BOOTSTRAP_MANAGER_DISPLAY_NAME,
    DEFAULT_BOOTSTRAP_MANAGER_EMAIL, DEFAULT_BOOTSTRAP_MANAGER_ORGANIZATION_MEMBERSHIP_ID,
    DEFAULT_BOOTSTRAP_MANAGER_USERNAME, DEFAULT_BOOTSTRAP_MANAGER_USER_ID,
    DEFAULT_IAM_ORGANIZATION_CODE, DEFAULT_IAM_ORGANIZATION_DATA_BOUNDARY_KIND,
    DEFAULT_IAM_ORGANIZATION_ID, DEFAULT_IAM_ORGANIZATION_KIND, DEFAULT_IAM_ORGANIZATION_NAME,
    DEFAULT_IAM_ORGANIZATION_PATH, DEFAULT_IAM_ORGANIZATION_SQL_ID,
    DEFAULT_IAM_ORGANIZATION_TENANT_BOUNDARY_KIND, DEFAULT_IAM_ORGANIZATION_VERIFICATION_STATUS,
    DEFAULT_IAM_TENANT_CODE, DEFAULT_IAM_TENANT_ID, DEFAULT_IAM_TENANT_NAME,
    DEFAULT_IAM_TENANT_SQL_ID,
};
pub use discover::{
    discover_modules, discover_modules_with_manifests,
    discover_registry_modules_with_manifests_and_capabilities, enabled_module_ids_for_capabilities,
    load_registry_config, merge_discovered, DiscoveredModule,
};
pub use manifest::IamModuleManifest;
pub use materialize::{
    ensure_department_closure_postgres, ensure_department_closure_postgres_tx,
    materialize_postgres_catalog, materialize_postgres_catalog_for_capabilities,
    materialize_postgres_catalog_for_oem, materialize_postgres_catalog_with_manifests,
    materialize_postgres_catalog_with_manifests_and_capabilities,
    materialize_postgres_catalog_with_manifests_for_oem, upsert_tenant_roles_postgres,
    upsert_tenant_roles_postgres_for_capabilities, MaterializeReport,
};
#[cfg(feature = "sqlite")]
pub use materialize::{
    materialize_sqlite_catalog, materialize_sqlite_catalog_with_manifests,
    upsert_tenant_roles_sqlite, upsert_tenant_roles_sqlite_for_capabilities,
};
pub use merge::MergedIamCatalog;
pub use validate::validate_catalog;

#[cfg(test)]
mod federation_tests {
    use std::path::PathBuf;

    use crate::discover::{
        discover_registry_modules, load_registry_config, merge_discovered, DiscoveredModule,
    };
    use crate::validate::validate_catalog;

    fn app_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    #[test]
    fn capability_module_filter_selects_declared_modules_and_dependency_closure() {
        use crate::discover::{enabled_module_ids_for_capabilities, load_registry_config};

        let root = app_root();
        let config = load_registry_config(&root).expect("registry config");
        let filtered = enabled_module_ids_for_capabilities(
            &root,
            &config,
            Some(&["iam-kernel".to_string(), "courses".to_string()]),
        )
        .expect("capability filter");
        assert!(filtered.contains(&"iam-kernel".to_string()));
        assert!(filtered.contains(&"courses".to_string()));
        assert!(!filtered.contains(&"ai".to_string()));
        assert!(!filtered.contains(&"iot".to_string()));

        let defaulted =
            enabled_module_ids_for_capabilities(&root, &config, None).expect("default modules");
        assert!(defaulted.len() > filtered.len());
    }

    /// Request-time role materialization (registration/login/bootstrap) must
    /// use the deployment OEM capability closure instead of every shipped
    /// manifest, and the scoped catalog must validate on its own.
    #[test]
    fn capability_scoped_discovery_validates_and_excludes_unowned_modules() {
        use crate::discover::discover_registry_modules_with_manifests_and_capabilities;

        let root = app_root();
        let config = load_registry_config(&root).expect("registry config");
        let capabilities = vec!["iam-kernel".to_string()];
        let modules = discover_registry_modules_with_manifests_and_capabilities(
            &root,
            &config,
            &[],
            Some(&capabilities),
        )
        .expect("discover capability-scoped modules");
        let ids: Vec<&str> = modules
            .iter()
            .map(|module| module.module_id.as_str())
            .collect();
        assert!(ids.contains(&"iam-kernel"));
        assert!(!ids.contains(&"cloudrouter"));
        assert!(!ids.contains(&"log"));
        validate_catalog(&modules).expect("validate capability-scoped catalog");
        let merged = merge_discovered(&modules);
        assert!(!merged.permissions.contains_key("log.tenant.read"));
    }

    /// `log.*` permissions are owned by the `log` domain module; another
    /// module declaring them fails catalog validation.
    #[test]
    fn log_permissions_belong_to_the_log_module() {
        let root = app_root();
        let config = load_registry_config(&root).expect("registry config");
        let modules = discover_registry_modules(&root, &config).expect("discover");
        validate_catalog(&modules).expect("validate");
        let log_module = modules
            .iter()
            .find(|module| module.module_id == "log")
            .expect("log module manifest");
        assert!(log_module
            .manifest
            .permissions
            .catalog
            .iter()
            .any(|permission| permission.code == "log.tenant.read"));
        assert!(log_module
            .manifest
            .permissions
            .catalog
            .iter()
            .any(|permission| permission.code == "log.platform.read"));
        let cloudrouter = modules
            .iter()
            .find(|module| module.module_id == "cloudrouter")
            .expect("cloudrouter module manifest");
        assert!(cloudrouter
            .manifest
            .permissions
            .catalog
            .iter()
            .all(|permission| !permission.code.starts_with("log.")));
    }

    #[test]
    fn discovers_and_validates_bundled_modules() {
        let root = app_root();
        let config = load_registry_config(&root).expect("registry config");
        let modules = discover_registry_modules(&root, &config).expect("discover");
        validate_catalog(&modules).expect("validate");
        let merged = merge_discovered(&modules);
        assert!(merged.permissions.len() >= 140);
        assert!(merged.role_patterns.contains_key("platform_super_admin"));
        assert!(merged.permissions.contains_key("ai.agents.use"));
        assert!(merged
            .role_patterns
            .get("app_user")
            .is_some_and(|patterns| patterns.contains("ai.agents.use")));
    }

    /// The `app_publisher` role materializes from the appstore manifest, scoped to
    /// the tenant and carrying exactly the minimum permissions a release workflow
    /// needs to publish download-catalog data and maintain listings.
    #[test]
    fn app_publisher_role_materializes_with_minimum_publisher_permissions() {
        use sdkwork_iam_context_service::expand_permission_patterns;
        use std::collections::BTreeSet;

        let root = app_root();
        let config = load_registry_config(&root).expect("registry config");
        let modules = discover_registry_modules(&root, &config).expect("discover");
        validate_catalog(&modules).expect("validate");
        let merged = merge_discovered(&modules);

        let (role, module_id) = merged
            .domain_roles
            .iter()
            .find(|(role, _)| role.code == "app_publisher")
            .expect("app_publisher domain standard role is declared");
        assert_eq!(module_id, "appstore");
        assert_eq!(role.name, "App Publisher");
        assert_eq!(role.surface, "application");
        assert_eq!(role.scope, "tenant");
        assert!(role.standard);
        assert!(role.assignable);
        assert_eq!(role.binding_principal_kind, "user");

        let patterns = merged
            .role_patterns
            .get("app_publisher")
            .expect("app_publisher has materialized grant patterns");
        let pattern_refs: Vec<&str> = patterns.iter().map(String::as_str).collect();
        let catalog_codes = merged.permission_code_refs();
        let expanded: BTreeSet<String> = expand_permission_patterns(&pattern_refs, &catalog_codes)
            .into_iter()
            .collect();
        let expected: BTreeSet<String> = [
            "appstore.listings.write",
            "appstore.moderation.appeal",
            "appstore.analytics.publisher",
            "deploy.downloads.read",
            "deploy.downloads.write",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        assert_eq!(expanded, expected);
        for code in &expected {
            assert!(
                merged.permissions.contains_key(code),
                "{code} must exist in the merged IAM catalog"
            );
        }
    }

    /// AUTHORIZATION_STATE_SPEC 3.8: a shipped module manifest is materialized
    /// without editing a hand-maintained enable list, so a new module reaches
    /// existing sessions through the authorization epoch. Optional modules stay
    /// opt-in.
    #[test]
    fn shipped_modules_auto_enable_unless_optional() {
        use crate::discover::enabled_module_ids;
        use crate::manifest::IamRegistryConfig;

        let root = std::env::temp_dir().join(format!(
            "sdkwork-iam-registry-auto-discovery-{}",
            std::process::id()
        ));
        let modules = root.join("iam/modules");
        for module_id in ["alpha", "beta", "gamma"] {
            std::fs::create_dir_all(modules.join(module_id)).expect("module dir");
            std::fs::write(
                modules.join(module_id).join("iam.module.manifest.json"),
                "{}",
            )
            .expect("manifest placeholder");
        }
        let config = IamRegistryConfig {
            schema_version: 1,
            kind: "sdkwork.iam.registry.config".to_string(),
            default_profile: "operational".to_string(),
            enabled_modules: Vec::new(),
            optional_modules: vec!["gamma".to_string()],
        };
        let ids = enabled_module_ids(&root, &config).expect("enabled ids");
        assert_eq!(ids, vec!["alpha".to_string(), "beta".to_string()]);

        let opt_in = IamRegistryConfig {
            enabled_modules: vec!["gamma".to_string()],
            ..config
        };
        let ids = enabled_module_ids(&root, &opt_in).expect("enabled ids");
        assert!(ids.contains(&"gamma".to_string()), "explicit opt-in wins");

        std::fs::remove_dir_all(&root).expect("remove temp registry root");
    }

    fn manifest_with_groups(value: serde_json::Value) -> DiscoveredModule {
        let manifest =
            crate::manifest::IamModuleManifest::from_json(&value.to_string()).expect("manifest");
        DiscoveredModule {
            module_id: manifest.module_id.clone(),
            manifest_path: PathBuf::from("iam/modules/iot/iam.module.manifest.json"),
            manifest,
            manifest_sha256: "test-manifest".to_string(),
        }
    }

    fn grouped_manifest() -> serde_json::Value {
        use sdkwork_iam_context_service::IAM_STANDARD_ROLE_DEFINITIONS;

        let mut grants: Vec<serde_json::Value> = IAM_STANDARD_ROLE_DEFINITIONS
            .iter()
            .map(|role| serde_json::json!({ "roleCode": role.code, "patterns": ["*"] }))
            .collect();
        grants.push(serde_json::json!({
            "roleCode": "iot_operator",
            "patterns": [],
            "permissionGroups": ["iot.devices"]
        }));
        serde_json::json!({
            "schemaVersion": 1,
            "kind": "sdkwork.iam.module",
            "moduleId": "iot",
            "catalogVersion": "1.0.0",
            "domain": "iot",
            "owner": "test-iot",
            "displayName": "IoT",
            "permissions": {
                "groups": [{
                    "code": "iot.devices",
                    "name": "IoT devices",
                    "kind": "feature",
                    "status": "active",
                    "since": "1.0.0"
                }],
                "catalog": [{
                    "code": "iot.devices.read",
                    "name": "Read devices",
                    "resource": "iot.devices",
                    "action": "read",
                    "status": "active",
                    "since": "1.0.0",
                    "group": "iot.devices"
                }]
            },
            "roles": {
                "domainStandardRoles": [{
                    "code": "iot_operator",
                    "name": "IoT Operator",
                    "surface": "organization",
                    "scope": "organization",
                    "standard": true,
                    "assignable": true,
                    "bindingPrincipalKind": "organization_membership",
                    "permissionPatterns": [],
                    "permissionGroups": ["iot.devices"]
                }],
                "roleGrantExtensions": grants
            },
            "directory": {
                "organizationTemplates": [],
                "departmentTemplates": [],
                "positionTemplates": [],
                "membershipTemplates": []
            },
            "dependencies": { "requiresModules": [] }
        })
    }

    #[test]
    fn permission_group_roles_expand_to_current_members() {
        let module = manifest_with_groups(grouped_manifest());
        validate_catalog(&[module]).expect("grouped catalog validates");
        let merged = merge_discovered(&[manifest_with_groups(grouped_manifest())]);
        assert!(merged.permission_groups.contains_key("iot.devices"));
        assert!(merged
            .role_patterns
            .get("iot_operator")
            .is_some_and(|patterns| patterns.contains("iot.devices.read")));
        assert_eq!(
            merged
                .permissions
                .get("iot.devices.read")
                .and_then(|(permission, _)| permission.group.as_deref()),
            Some("iot.devices")
        );
    }

    #[test]
    fn permission_group_validation_rejects_incomplete_and_platform_misuse() {
        let mut missing_group = grouped_manifest();
        missing_group["permissions"]["catalog"][0]
            .as_object_mut()
            .expect("permission object")
            .remove("group");
        let error = validate_catalog(&[manifest_with_groups(missing_group)])
            .expect_err("active permission must declare its group");
        assert!(error.contains("must declare group"), "{error}");

        let mut platform = grouped_manifest();
        platform["permissions"]["groups"]
            .as_array_mut()
            .expect("groups array")
            .push(serde_json::json!({
                "code": "iot.platform_ops",
                "name": "Platform operations",
                "kind": "platform",
                "status": "active",
                "since": "1.0.0"
            }));
        platform["permissions"]["catalog"]
            .as_array_mut()
            .expect("catalog array")
            .push(serde_json::json!({
                "code": "iot.platform_ops.manage",
                "name": "Manage platform operations",
                "resource": "iot.platform_ops",
                "action": "manage",
                "status": "active",
                "since": "1.0.0",
                "group": "iot.platform_ops"
            }));
        platform["roles"]["roleGrantExtensions"]
            .as_array_mut()
            .expect("grants array")
            .push(serde_json::json!({
                "roleCode": "org_operations",
                "patterns": [],
                "permissionGroups": ["iot.platform_ops"]
            }));
        let error = validate_catalog(&[manifest_with_groups(platform)])
            .expect_err("organization role must not reference a platform group");
        assert!(error.contains("platform-only permission group"), "{error}");
    }
}
