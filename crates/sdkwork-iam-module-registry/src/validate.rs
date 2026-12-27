use std::collections::{BTreeMap, BTreeSet};

use sdkwork_iam_context_service::{
    expand_permission_patterns, IAM_STANDARD_ROLE_CODES, IAM_STANDARD_ROLE_DEFINITIONS,
};

use crate::discover::{merge_discovered, DiscoveredModule};

pub fn validate_catalog(modules: &[DiscoveredModule]) -> Result<(), String> {
    let merged = merge_discovered(modules);
    let catalog_codes = merged.permission_code_refs();

    let mut seen = BTreeSet::new();
    for code in merged.permissions.keys() {
        if !seen.insert(code.clone()) {
            return Err(format!("duplicate permission code {code}"));
        }
    }

    for (code, (_, module_id)) in &merged.permissions {
        let domain = permission_domain(code);
        let owner = modules
            .iter()
            .find(|m| m.module_id == *module_id)
            .map(|m| m.manifest.domain.as_str())
            .unwrap_or("");
        if domain != owner && !(*code == "*" && *module_id == "iam-kernel") {
            let allowed_cross_domain = (owner == "commerce" && domain == "finance")
                || (owner == "drive" && domain == "storage")
                // The commerce domain is federated across the order, payment,
                // promotion, and partner modules; each owns its slice under the
                // shared `commerce.` prefix (AUTHORIZATION_STATE_SPEC 3.8).
                || (owner == "promotion" && domain == "commerce")
                || (owner == "payment" && domain == "commerce")
                || (owner == "partner" && domain == "commerce");
            if !allowed_cross_domain {
                return Err(format!(
                    "permission {code} owned by {module_id} but domain prefix is {domain}"
                ));
            }
        }
    }

    validate_permission_groups(modules, &merged)?;

    for (role_code, patterns) in &merged.role_patterns {
        let pattern_refs: Vec<&str> = patterns.iter().map(String::as_str).collect();
        let expanded = expand_permission_patterns(&pattern_refs, &catalog_codes);
        if expanded.is_empty() && !patterns.contains("*") {
            return Err(format!(
                "role {role_code} grant patterns expand to empty catalog: {:?}",
                patterns
            ));
        }
        if IAM_STANDARD_ROLE_CODES.contains(&role_code.as_str())
            || merged
                .domain_roles
                .iter()
                .any(|(role, _)| role.code == *role_code)
        {
            continue;
        }
        return Err(format!(
            "role grant references unknown role code {role_code}"
        ));
    }

    for role in IAM_STANDARD_ROLE_DEFINITIONS {
        if !merged.role_patterns.contains_key(role.code) {
            return Err(format!(
                "merged catalog missing grant patterns for platform role {}",
                role.code
            ));
        }
    }

    for module in modules {
        for exclusion in &module.manifest.roles.role_exclusions {
            if !IAM_STANDARD_ROLE_CODES.contains(&exclusion.role_code.as_str())
                && !IAM_STANDARD_ROLE_CODES.contains(&exclusion.excludes_role_code.as_str())
                && !merged.domain_roles.iter().any(|(role, _)| {
                    role.code == exclusion.role_code || role.code == exclusion.excludes_role_code
                })
            {
                return Err(format!(
                    "role exclusion in module {} references unknown role codes {} / {}",
                    module.module_id, exclusion.role_code, exclusion.excludes_role_code
                ));
            }
        }
        for permission in &module.manifest.permissions.catalog {
            if permission.status == "deprecated" && permission.replacement_code.is_none() {
                return Err(format!(
                    "deprecated permission {} in module {} missing replacementCode",
                    permission.code, module.module_id
                ));
            }
        }
    }

    let all_dept_refs: BTreeSet<String> = modules
        .iter()
        .flat_map(|module| {
            module
                .manifest
                .directory
                .department_templates
                .iter()
                .map(|dept| dept.r#ref.clone())
        })
        .collect();
    for module in modules {
        for dept in &module.manifest.directory.department_templates {
            if let Some(parent_ref) = crate::materialize::department_parent_ref(&dept.parent_ref) {
                if !all_dept_refs.contains(&parent_ref) {
                    return Err(format!(
                        "department {} in module {} references unknown parentRef {parent_ref}",
                        dept.r#ref, module.module_id
                    ));
                }
            }
        }
    }

    Ok(())
}

fn permission_domain(code: &str) -> &str {
    if code == "*" {
        return "iam";
    }
    if let Some((prefix, _)) = code.split_once(':') {
        return prefix;
    }
    code.split('.').next().unwrap_or(code)
}

fn is_lower_kebab(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
        && value.starts_with(|ch: char| ch.is_ascii_lowercase())
}

fn is_lower_snake(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
        && value.starts_with(|ch: char| ch.is_ascii_lowercase())
}

fn valid_group_code(code: &str, domain: &str) -> bool {
    let Some((prefix, group)) = code.split_once('.') else {
        return false;
    };
    prefix == domain && is_lower_kebab(prefix) && is_lower_snake(group) && !group.contains('.')
}

/// Validate the permission-group model of `PERMISSION_GROUP_SPEC.md`.
///
/// Legacy manifests that omit `permissions.groups` stay valid. Once a manifest
/// declares groups, every active/deprecated permission must belong to exactly
/// one declared group of the same module, group metadata must follow the
/// lifecycle, and role group references must resolve to active groups (platform
/// groups only for platform-scope roles).
fn validate_permission_groups(
    modules: &[DiscoveredModule],
    merged: &crate::merge::MergedIamCatalog,
) -> Result<(), String> {
    let mut group_owner: BTreeMap<&str, &str> = BTreeMap::new();
    for module in modules {
        let domain = module.manifest.domain.as_str();
        let groups = &module.manifest.permissions.groups;
        if !groups.is_empty() {
            if domain.is_empty() || !is_lower_kebab(domain) {
                return Err(format!(
                    "module {} declares permission groups with invalid domain {}",
                    module.module_id, domain
                ));
            }
        }
        for group in groups {
            if !valid_group_code(&group.code, domain) {
                return Err(format!(
                    "module {} declares invalid permission group code {} (expected {{domain}}.{{group}} with domain {})",
                    module.module_id, group.code, domain
                ));
            }
            if group_owner
                .insert(group.code.as_str(), module.module_id.as_str())
                .is_some()
            {
                return Err(format!(
                    "duplicate permission group code {} in module {}",
                    group.code, module.module_id
                ));
            }
            if !matches!(group.kind.as_str(), "baseline" | "feature" | "platform") {
                return Err(format!(
                    "permission group {} in module {} has invalid kind {}",
                    group.code, module.module_id, group.kind
                ));
            }
            if !matches!(group.status.as_str(), "active" | "deprecated" | "retired") {
                return Err(format!(
                    "permission group {} in module {} has invalid status {}",
                    group.code, module.module_id, group.status
                ));
            }
            if group.name.trim().is_empty() {
                return Err(format!(
                    "permission group {} in module {} has an empty name",
                    group.code, module.module_id
                ));
            }
            if group.status == "active" && group.replacement_group.is_some() {
                return Err(format!(
                    "active permission group {} in module {} must not carry replacementGroup",
                    group.code, module.module_id
                ));
            }
            if group.status == "deprecated" {
                let Some(replacement) = group.replacement_group.as_deref() else {
                    return Err(format!(
                        "deprecated permission group {} in module {} is missing replacementGroup",
                        group.code, module.module_id
                    ));
                };
                if replacement == group.code || !merged.permission_groups.contains_key(replacement)
                {
                    return Err(format!(
                        "deprecated permission group {} in module {} references an unknown replacementGroup {}",
                        group.code, module.module_id, replacement
                    ));
                }
            }
        }
    }

    for module in modules {
        let groups = &module.manifest.permissions.groups;
        let declared: BTreeMap<&str, &crate::manifest::PermissionGroup> = groups
            .iter()
            .map(|group| (group.code.as_str(), group))
            .collect();
        let mut member_count: BTreeMap<&str, usize> = BTreeMap::new();
        for permission in &module.manifest.permissions.catalog {
            if permission.status == "retired" {
                continue;
            }
            let Some(group_code) = permission.group.as_deref() else {
                if !groups.is_empty() {
                    return Err(format!(
                        "permission {} in module {} must declare group when permissions.groups is declared",
                        permission.code, module.module_id
                    ));
                }
                continue;
            };
            if let Some(owner) = group_owner.get(group_code) {
                if *owner != module.module_id {
                    return Err(format!(
                        "permission {} in module {} references group {} owned by module {}",
                        permission.code, module.module_id, group_code, owner
                    ));
                }
            } else {
                return Err(format!(
                    "permission {} in module {} references unknown group {}",
                    permission.code, module.module_id, group_code
                ));
            }
            if !declared.contains_key(group_code) {
                return Err(format!(
                    "permission {} in module {} references group {} not declared by this manifest",
                    permission.code, module.module_id, group_code
                ));
            }
            if permission.status == "active" || permission.status == "deprecated" {
                *member_count.entry(group_code).or_default() += 1;
            }
        }
        for group in groups {
            if group.status == "active"
                && member_count.get(group.code.as_str()).copied().unwrap_or(0) == 0
            {
                return Err(format!(
                    "active permission group {} in module {} has no active or deprecated member permission",
                    group.code, module.module_id
                ));
            }
        }
    }

    for (role_code, group_codes) in &merged.role_group_refs {
        let role_scope = merged
            .domain_roles
            .iter()
            .find(|(role, _)| role.code == *role_code)
            .map(|(role, _)| role.scope.as_str())
            .unwrap_or(if role_code.starts_with("platform_") {
                "platform"
            } else if role_code.starts_with("org_") {
                "organization"
            } else if role_code == "app_user" {
                "tenant"
            } else {
                ""
            });
        for group_code in group_codes {
            let Some((group, _)) = merged.permission_groups.get(group_code) else {
                return Err(format!(
                    "role {role_code} references unknown permission group {group_code}"
                ));
            };
            if group.status != "active" {
                return Err(format!(
                    "role {role_code} references permission group {group_code} with status {}",
                    group.status
                ));
            }
            if group.kind == "platform" && role_scope != "platform" {
                return Err(format!(
                    "role {role_code} (scope {}) must not reference platform-only permission group {group_code}",
                    role_scope
                ));
            }
        }
    }

    for code in merged.permissions.keys() {
        if merged.permission_groups.contains_key(code) {
            return Err(format!(
                "permission code {code} collides with a permission group code; the two namespaces must stay distinct"
            ));
        }
    }
    Ok(())
}
