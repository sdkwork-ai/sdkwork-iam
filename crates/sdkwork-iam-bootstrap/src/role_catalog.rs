//! Standard role catalog and permission matrix seeds for `iam_role` / `iam_role_permission`.
//! Canonical grant patterns live in `iam/modules/iam-kernel/iam.module.manifest.json`.
//! Runtime role expansion uses `sdkwork-iam-module-registry::upsert_tenant_roles_postgres`.

#[cfg(test)]
use sdkwork_iam_context_service::IAM_STANDARD_ROLE_CODES;
use sdkwork_iam_context_service::{
    expand_permission_patterns, APP_CREATOR_ROLE_CODE, APP_GUEST_ROLE_CODE, APP_USER_ROLE_CODE,
    IAM_STANDARD_ROLE_DEFINITIONS, OPEN_PLATFORM_DEVELOPER_ROLE_CODE, ORG_ADMIN_ROLE_CODE,
    ORG_AI_OPERATOR_ROLE_CODE, ORG_ASSISTANT_ROLE_CODE, ORG_AUDITOR_ROLE_CODE,
    ORG_COMMERCE_OPERATOR_ROLE_CODE, ORG_CONTENT_CREATOR_ROLE_CODE, ORG_CUSTOMER_SERVICE_ROLE_CODE,
    ORG_DATA_ANALYST_ROLE_CODE, ORG_FINANCE_ROLE_CODE, ORG_LIVE_HOST_ROLE_CODE,
    ORG_MARKETING_OPERATOR_ROLE_CODE, ORG_MERCHANT_ADMIN_ROLE_CODE, ORG_MODERATOR_ROLE_CODE,
    ORG_OPERATIONS_ROLE_CODE, ORG_SEAT_ADMIN_ROLE_CODE, ORG_TEAM_SEAT_ADMIN_ROLE_CODE,
    PLATFORM_AI_OPERATOR_ROLE_CODE, PLATFORM_AUDITOR_ROLE_CODE,
    PLATFORM_COMMERCE_OPERATOR_ROLE_CODE, PLATFORM_CONTENT_OPERATOR_ROLE_CODE,
    PLATFORM_DATA_ANALYST_ROLE_CODE, PLATFORM_DEVELOPER_ROLE_CODE, PLATFORM_FINANCE_ROLE_CODE,
    PLATFORM_MEDIA_OPERATOR_ROLE_CODE, PLATFORM_MODERATOR_ROLE_CODE, PLATFORM_OPS_ROLE_CODE,
    PLATFORM_SECURITY_ADMIN_ROLE_CODE, PLATFORM_SUPER_ADMIN_ROLE_CODE, PLATFORM_SUPPORT_ROLE_CODE,
    PLATFORM_SYSTEM_ADMIN_ROLE_CODE,
};

use crate::permission_catalog::IAM_STANDARD_PERMISSION_SEEDS;

#[derive(Debug, Clone, Copy)]
pub struct StandardRoleGrant {
    pub role_code: &'static str,
    pub patterns: &'static [&'static str],
}

pub const IAM_STANDARD_ROLE_GRANTS: &[StandardRoleGrant] = &[
    StandardRoleGrant {
        role_code: APP_USER_ROLE_CODE,
        patterns: &[
            "iam:self",
            "iam.profile.read",
            "iam.profile.update",
            "iam.sessions.read",
            "iam.organizations.read",
            "iam.memberships.read",
            "iam.departments.read",
            "iam.assignments.read",
            // Self-service cloud accounts (§scope-visibility tier `user`): the
            // `app_user` role may manage *its own* provider accounts and
            // credentials only. Deliberately absent:
            // - `iam.provider_accounts.manage_shared` → no tenant/organization
            //   shared account is visible or writable;
            // - `iam.provider_accounts.resolve` → consumer/service-only right.
            "iam.provider_accounts.read",
            "iam.provider_accounts.create",
            "iam.provider_accounts.update",
            "iam.provider_accounts.delete",
            "iam.provider_credentials.read",
            "iam.provider_credentials.create",
            "iam.provider_credentials.revoke",
            "iam.provider_credentials.delete",
            // The edit form echoes the stored credential in plaintext, so a user
            // who may write their own credential may also read it back. The route
            // still applies the visibility walk, so this never reaches another
            // member's account.
            "iam.provider_credentials.reveal",
            "apps.app_center.read",
            "courses.catalog.read",
            "courses.content.read",
            "commerce.catalog.read",
            "commerce.orders.read",
            "commerce.memberships.read",
            "drive.spaces.read",
            "drive.nodes.read",
            "messaging.requests.read",
            "ai.agents.read",
            "ai.skills.read",
            "knowledge.spaces.read",
            "knowledge.spaces.write",
            "knowledge.documents.read",
            "knowledge.documents.write",
            "knowledge.ingests.read",
            "knowledge.ingests.write",
            "knowledge.imports.write",
            "knowledge.okf.read",
            "knowledge.okf.write",
            "mail.accounts.read",
            "mail.folders.read",
            "mail.threads.read",
            "mail.messages.read",
            "mail.messages.write",
            "mail.verification.write",
            "mail.transactional.write",
        ],
    },
    StandardRoleGrant {
        role_code: ORG_ADMIN_ROLE_CODE,
        patterns: &[
            "iam:self",
            "iam.*",
            "iam.oauth.*",
            "commerce.*",
            "courses.*",
            "ai.*",
            "messaging.*",
            "integrations.*",
            "drive.*",
            // Enterprise knowledge governance is read-only in the enterprise
            // console: the backend scopes `spaces.list`/`spaces.members.list`
            // to the caller's organization lane, while mutations stay behind
            // the platform permission (never granted to organization roles).
            "knowledge.spaces.read",
            "storage.*",
            "ops.monitor.read",
            "system.site.read",
            "system.settings.read",
            "system.announcements.read",
        ],
    },
    StandardRoleGrant {
        role_code: ORG_ASSISTANT_ROLE_CODE,
        patterns: &[
            "iam.users.read",
            "iam.memberships.read",
            "iam.departments.read",
            "commerce.catalog.read",
            "commerce.catalog.manage",
            "commerce.orders.read",
            "commerce.orders.manage",
            "courses.catalog.read",
            "courses.content.read",
            "courses.content.update",
            "messaging.templates.read",
            "messaging.requests.manage",
        ],
    },
    StandardRoleGrant {
        role_code: ORG_AUDITOR_ROLE_CODE,
        patterns: &[
            "*.read",
            "*.approve",
            "*.reject",
            "iam.audit_events.read",
            "iam.security_events.read",
            "system.audit.read",
        ],
    },
    StandardRoleGrant {
        role_code: ORG_FINANCE_ROLE_CODE,
        patterns: &[
            "finance.*",
            "commerce.orders.read",
            "commerce.payments.*",
            "commerce.revenue.read",
            "iam.users.read",
        ],
    },
    StandardRoleGrant {
        role_code: ORG_OPERATIONS_ROLE_CODE,
        patterns: &[
            "commerce.*",
            "courses.*",
            "apps.app_center.*",
            "messaging.*",
            "integrations.*",
            "ai.*",
            "ops.monitor.read",
        ],
    },
    StandardRoleGrant {
        role_code: ORG_SEAT_ADMIN_ROLE_CODE,
        // Seat administration only: read the enterprise orders that carry
        // seats, assign/release seats, manage department seat policies and
        // the seat blacklist (all behind `iam.enterprise_orders.manage` at
        // the route layer, still narrowed server-side by the member's
        // department management scope and the order scope checks), and
        // export the seat roster. The directory reads exist so the pickers
        // can resolve departments and members inside that scope.
        // Deliberately absent: every other `iam.*` administration right
        // (roles, users, department writes) and all commerce rights.
        patterns: &[
            "iam:self",
            "iam.enterprise_orders.read",
            "iam.enterprise_orders.manage",
            "iam.enterprise_seats.export",
            "iam.organizations.read",
            "iam.memberships.read",
            "iam.departments.read",
        ],
    },
    StandardRoleGrant {
        role_code: ORG_TEAM_SEAT_ADMIN_ROLE_CODE,
        // Commercial membership team-seat administration only. This role is
        // deliberately separate from the IAM application order-seat role.
        patterns: &[
            "iam:self",
            "commerce.memberships.seats.read",
            "commerce.memberships.seats.manage",
            "commerce.memberships.seats.export",
            "iam.organizations.read",
            "iam.memberships.read",
            "iam.departments.read",
        ],
    },
    StandardRoleGrant {
        role_code: PLATFORM_SYSTEM_ADMIN_ROLE_CODE,
        patterns: &[
            "iam.*",
            "ops.*",
            "system.*",
            "iam.installations.provision",
            "iam.installations.update",
            "iam.installations.enable",
            "iam.access_credentials.create",
        ],
    },
    StandardRoleGrant {
        role_code: PLATFORM_DEVELOPER_ROLE_CODE,
        patterns: &[
            "iam:self",
            "iam.app_tokens.create",
            "iam.app_tokens.admin",
            "iam.installations.provision",
            "iam.installations.update",
            "iam.installations.enable",
            "iam.installations.reconcile",
            "iam.access_credentials.create",
            "iam.users.read",
            "iam.organizations.read",
            "iam.roles.read",
            "iam.permissions.read",
            "apps.*",
            "deploy.*",
            "ops.*",
            "system.*",
            "commerce.*",
            "courses.*",
            "knowledge.*",
            "documents.*",
            "drive.*",
            "storage.*",
            "messaging.*",
            "integrations.*",
            "ai.*",
            "finance.*",
            "agent.*",
            "agents.*",
            "appstore.*",
            "birdcoder.*",
            "canvas.*",
            "cloudrouter.*",
            "comments.*",
            "community.*",
            "company.*",
            "compute.*",
            "course.*",
            "customerservice.*",
            "edu.*",
            "enterprise.*",
            "feeds.*",
            "github.*",
            "intelligence.*",
            "iot.*",
            "log.*",
            "mail.*",
            "manager.*",
            "mcp.*",
            "memory.*",
            "modelkit.*",
            "music.*",
            "notary.*",
            "notes.*",
            "plugins.*",
            "promotion.*",
            "rtc.*",
            "sandbox.*",
            "search.*",
            "skills.*",
            "stocks.*",
            "web.*",
        ],
    },
    StandardRoleGrant {
        role_code: OPEN_PLATFORM_DEVELOPER_ROLE_CODE,
        patterns: &[
            "iam:self",
            "iam.app_tokens.create",
            "iam.profile.read",
            "iam.sessions.read",
            "apps.app_center.read",
            "apps.app_center.manage",
            "deploy.apps.read",
            "deploy.apps.write",
            "deploy.releases.read",
        ],
    },
    StandardRoleGrant {
        role_code: PLATFORM_OPS_ROLE_CODE,
        patterns: &[
            "iam:self",
            "iam.audit_events.read",
            "iam.security_events.read",
            "iam.installations.provision",
            "iam.installations.update",
            "iam.installations.enable",
            "iam.installations.reconcile",
            "iam.users.read",
            "iam.organizations.read",
            "iam.roles.read",
            "iam.permissions.read",
            "ops.*",
            "system.*",
            "deploy.*",
            "log.*",
            "apps.app_center.read",
        ],
    },
    StandardRoleGrant {
        role_code: PLATFORM_FINANCE_ROLE_CODE,
        patterns: &[
            "iam:self",
            "finance.*",
            "commerce.orders.read",
            "commerce.orders.manage",
            "commerce.orders.approve",
            "commerce.orders.reject",
            "commerce.payments.*",
            "commerce.invoices.*",
            "commerce.revenue.read",
            "commerce.memberships.read",
            "iam.users.read",
            "iam.audit_events.read",
        ],
    },
    StandardRoleGrant {
        role_code: PLATFORM_CONTENT_OPERATOR_ROLE_CODE,
        patterns: &[
            "iam:self",
            "apps.app_center.read",
            "apps.app_center.manage",
            "appstore.listings.admin.read",
            "appstore.listings.write",
            "deploy.apps.read",
            "deploy.releases.read",
            "courses.catalog.read",
            "courses.catalog.manage",
            "courses.content.read",
            "courses.content.manage",
            "commerce.catalog.read",
            "commerce.catalog.manage",
            "documents.*",
            "knowledge.documents.read",
            "knowledge.documents.write",
            "ops.monitor.read",
        ],
    },
    StandardRoleGrant {
        role_code: APP_CREATOR_ROLE_CODE,
        patterns: &[
            "iam:self",
            "iam.profile.read",
            "iam.profile.update",
            "iam.sessions.read",
            "apps.app_center.read",
            "feeds.items.read",
            "feeds.items.write",
            "feeds.streams.read",
            "feeds.streams.write",
            "comments.comments.read",
            "comments.comments.write",
            "comments.threads.read",
            "comments.reactions.write",
            "community.entries.read",
            "community.entries.write",
            "community.comments.read",
            "community.comments.write",
            "community.reactions.write",
            "community.members.read",
            "music.library.read",
            "music.library.write",
            "music.generations",
            "music.generations.create",
            "music.generations.read",
            "music.generations.attempts",
            "music.generations.notifications.read",
            "music.generations.notifications.write",
            "music.playlists",
            "music.playlists.write",
            "music.playlists.follow",
            "music.comments.read",
            "music.comments.write",
            "music.playback.read",
            "music.playback.write",
            "music.home.read",
            "music.search.read",
            "music.history.read",
            "music.recommendationFeedback.create",
            "rtc.media_sessions.read",
            "rtc.media_sessions.write",
            "rtc.media_sessions.credentials.issue",
            "rtc.media_sessions.close",
            "rtc.rooms.read",
            "rtc.quality.read",
            "drive.spaces.read",
            "drive.nodes.read",
            "drive.nodes.manage",
            "knowledge.spaces.read",
            "knowledge.spaces.write",
            "knowledge.documents.read",
            "knowledge.documents.write",
            "knowledge.uploads.write",
            "documents.read",
            "documents.write",
            "courses.catalog.read",
            "courses.content.read",
        ],
    },
    StandardRoleGrant {
        role_code: APP_GUEST_ROLE_CODE,
        patterns: &[
            "apps.app_center.read",
            "courses.catalog.read",
            "courses.content.read",
            "commerce.catalog.read",
            "commerce.shops.read",
            "feeds.items.read",
            "feeds.streams.read",
            "community.entries.read",
            "community.groups.read",
            "community.categories.read",
            "community.comments.read",
            "comments.comments.read",
            "comments.threads.read",
            "music.home.read",
            "music.albums",
            "music.artists",
            "music.charts",
            "music.charts.entries",
            "music.playlists",
            "music.tracks",
            "music.search.read",
            "music.playback.read",
            "music.library.read",
            "music.downloads.read",
            "music.comments.read",
            "knowledge.market.read",
            "skills.marketplace.read",
            "plugins.marketplace.read",
            "mcp.marketplace.read",
        ],
    },
    StandardRoleGrant {
        role_code: ORG_MERCHANT_ADMIN_ROLE_CODE,
        patterns: &[
            "iam:self",
            "iam.organizations.read",
            "iam.memberships.read",
            "iam.departments.read",
            "iam.users.read",
            "commerce.catalog.read",
            "commerce.catalog.manage",
            "commerce.shops.read",
            "commerce.shops.manage",
            "commerce.orders.read",
            "commerce.orders.manage",
            "commerce.orders.fulfill",
            "commerce.inventory.read",
            "commerce.inventory.manage",
            "commerce.marketing.read",
            "commerce.marketing.manage",
            "commerce.afterSales.read",
            "commerce.memberships.read",
            "commerce.accountValue.read",
            "commerce.payments.read",
            "commerce.payments.attempts.read",
            "commerce.payments.refunds.read",
            "commerce.invoices.read",
            "commerce.dispatch.tasks.read",
            "commerce.dispatch.tasks.manage",
            "commerce.dispatch.tasks.assign",
            "commerce.dispatch.workers.read",
            "commerce.dispatch.policies.read",
            "commerce.dispatch.templates.read",
            "commerce.dispatch.earnings.read",
            "customerservice.tickets.admin.read",
            "customerservice.tickets.admin.write",
            "customerservice.tickets.read",
            "customerservice.tickets.write",
            "customerservice.channels.admin.read",
            "customerservice.channels.admin.write",
            "messaging.templates.read",
            "messaging.templates.manage",
            "promotion.app.read",
            "apps.app_center.read",
        ],
    },
    StandardRoleGrant {
        role_code: ORG_COMMERCE_OPERATOR_ROLE_CODE,
        patterns: &[
            "iam:self",
            "commerce.catalog.read",
            "commerce.catalog.manage",
            "commerce.shops.read",
            "commerce.orders.read",
            "commerce.orders.manage",
            "commerce.orders.fulfill",
            "commerce.inventory.read",
            "commerce.inventory.manage",
            "commerce.marketing.read",
            "commerce.marketing.manage",
            "commerce.afterSales.read",
            "commerce.memberships.read",
            "commerce.accountValue.read",
            "commerce.payments.read",
            "commerce.payments.attempts.read",
            "commerce.payments.refunds.read",
            "commerce.dispatch.tasks.read",
            "commerce.dispatch.tasks.manage",
            "commerce.dispatch.workers.read",
            "commerce.dispatch.policies.read",
            "commerce.dispatch.templates.read",
            "customerservice.tickets.read",
            "promotion.app.read",
            "apps.app_center.read",
        ],
    },
    StandardRoleGrant {
        role_code: ORG_MARKETING_OPERATOR_ROLE_CODE,
        patterns: &[
            "iam:self",
            "commerce.catalog.read",
            "commerce.marketing.read",
            "commerce.marketing.manage",
            "commerce.shops.read",
            "commerce.orders.read",
            "commerce.memberships.read",
            "promotion.app.read",
            "feeds.items.read",
            "feeds.streams.read",
            "community.entries.read",
            "community.groups.read",
            "community.categories.read",
            "community.recommendations.read",
            "community.recommendations.manage",
            "search.promotions.read",
            "search.promotions.write",
            "search.promotions.create",
            "search.ab_experiments.read",
            "search.ab_experiments.write",
            "search.analytics.read",
            "apps.app_center.read",
            "ai.analytics.read",
        ],
    },
    StandardRoleGrant {
        role_code: ORG_CUSTOMER_SERVICE_ROLE_CODE,
        patterns: &[
            "iam:self",
            "iam.users.read",
            "iam.memberships.read",
            "iam.organizations.read",
            "customerservice.tickets.read",
            "customerservice.tickets.write",
            "customerservice.tickets.admin.read",
            "customerservice.tickets.admin.write",
            "customerservice.channels.admin.read",
            "commerce.catalog.read",
            "commerce.shops.read",
            "commerce.orders.read",
            "commerce.afterSales.read",
            "commerce.memberships.read",
            "commerce.accountValue.read",
            "commerce.payments.read",
            "commerce.payments.attempts.read",
            "commerce.payments.refunds.read",
            "apps.app_center.read",
            "courses.catalog.read",
            "courses.content.read",
        ],
    },
    StandardRoleGrant {
        role_code: ORG_CONTENT_CREATOR_ROLE_CODE,
        patterns: &[
            "iam:self",
            "apps.app_center.read",
            "feeds.items.read",
            "feeds.items.write",
            "feeds.streams.read",
            "comments.comments.read",
            "comments.comments.write",
            "comments.threads.read",
            "comments.reactions.write",
            "community.entries.read",
            "community.entries.write",
            "community.comments.read",
            "community.comments.write",
            "community.reactions.write",
            "community.groups.read",
            "community.categories.read",
            "community.members.read",
            "music.library.read",
            "music.library.write",
            "music.generations",
            "music.generations.create",
            "music.generations.read",
            "music.generations.attempts",
            "music.generations.notifications.read",
            "music.generations.notifications.write",
            "music.playlists",
            "music.playlists.write",
            "music.playlists.follow",
            "music.comments.read",
            "music.comments.write",
            "music.playback.read",
            "music.playback.write",
            "music.home.read",
            "music.search.read",
            "music.history.read",
            "music.recommendationFeedback.create",
            "rtc.media_sessions.read",
            "rtc.media_sessions.write",
            "rtc.media_sessions.credentials.issue",
            "rtc.rooms.read",
            "rtc.quality.read",
            "drive.spaces.read",
            "drive.nodes.read",
            "drive.nodes.manage",
            "knowledge.spaces.read",
            "knowledge.documents.read",
            "knowledge.documents.write",
            "knowledge.uploads.write",
            "documents.read",
            "documents.write",
            "courses.catalog.read",
            "courses.content.read",
        ],
    },
    StandardRoleGrant {
        role_code: ORG_LIVE_HOST_ROLE_CODE,
        patterns: &[
            "iam:self",
            "rtc.media_sessions.read",
            "rtc.media_sessions.write",
            "rtc.media_sessions.credentials.issue",
            "rtc.media_sessions.close",
            "rtc.rooms.read",
            "rtc.quality.read",
            "rtc.media_artifacts.read",
            "feeds.streams.read",
            "feeds.streams.write",
            "feeds.items.read",
            "feeds.items.write",
            "music.playback.read",
            "music.library.read",
            "music.home.read",
            "music.search.read",
            "comments.comments.read",
            "comments.comments.write",
            "comments.threads.read",
            "comments.reactions.write",
            "community.entries.read",
            "community.entries.write",
            "community.comments.read",
            "community.comments.write",
            "community.reactions.write",
            "community.members.read",
            "drive.spaces.read",
            "drive.nodes.read",
        ],
    },
    StandardRoleGrant {
        role_code: ORG_MODERATOR_ROLE_CODE,
        patterns: &[
            "iam:self",
            "feeds.items.read",
            "feeds.streams.read",
            "comments.comments.read",
            "comments.comments.moderate",
            "comments.moderation.read",
            "comments.moderation.write",
            "comments.threads.read",
            "community.moderation.read",
            "community.moderation.manage",
            "community.entries.read",
            "community.comments.read",
            "community.members.read",
            "community.groups.read",
            "community.categories.read",
            "music.contentReports",
            "music.contentReports.management",
            "music.moderation.signals",
            "music.comments.read",
            "course.comments.read",
            "course.comments.moderate",
            "course.applications.read",
            "course.applications.review",
            "course.reports.read",
            "course.reviews.read",
            "course.reviews.review",
        ],
    },
    StandardRoleGrant {
        role_code: ORG_AI_OPERATOR_ROLE_CODE,
        patterns: &[
            "iam:self",
            "apps.app_center.read",
            "ai.*",
            "agent.*",
            "skills.*",
            "mcp.*",
            "knowledge.*",
            "documents.*",
            "modelkit.*",
            "intelligence.*",
            "memory.*",
            "plugins.marketplace.read",
            "plugins.marketplace.install",
        ],
    },
    StandardRoleGrant {
        role_code: ORG_DATA_ANALYST_ROLE_CODE,
        patterns: &[
            "iam:self",
            "iam.organizations.read",
            "iam.memberships.read",
            "iam.departments.read",
            "ai.analytics.read",
            "ai.agents.read",
            "ai.models.read",
            "ai.records.read",
            "agent.business.list",
            "agent.business.retrieve",
            "agent.business.audit.read",
            "agent.business.session.list",
            "agent.business.task.list",
            "commerce.orders.read",
            "commerce.memberships.read",
            "commerce.afterSales.read",
            "commerce.accountValue.read",
            "commerce.inventory.read",
            "commerce.catalog.read",
            "commerce.marketing.read",
            "commerce.payments.read",
            "commerce.payments.attempts.read",
            "commerce.payments.refunds.read",
            "commerce.dispatch.earnings.read",
            "finance.revenue.read",
            "courses.catalog.read",
            "courses.content.read",
            "feeds.items.read",
            "comments.comments.read",
            "community.entries.read",
            "music.history.read",
            "music.home.read",
            "music.downloads.read",
            "appstore.analytics.publisher",
            "ops.monitor.read",
        ],
    },
    StandardRoleGrant {
        role_code: PLATFORM_SECURITY_ADMIN_ROLE_CODE,
        patterns: &[
            "iam:self",
            "iam.profile.read",
            "iam.profile.update",
            "iam.sessions.read",
            "iam.sessions.revoke",
            "iam.users.read",
            "iam.organizations.read",
            "iam.memberships.read",
            "iam.departments.read",
            "iam.roles.read",
            "iam.permissions.read",
            "iam.policies.read",
            "iam.policies.create",
            "iam.policies.update",
            "iam.policies.delete",
            "iam.oauth.read",
            "iam.oauth.manage",
            "iam.account_binding_policy.read",
            "iam.account_binding_policy.update",
            "iam.api_keys.read",
            "iam.api_keys.rotate",
            "iam.api_keys.revoke",
            "iam.service_accounts.read",
            "iam.service_accounts.update",
            "iam.audit_events.read",
            "iam.security_events.read",
            "enterprise.settings.read",
            "system.audit.read",
            "system.settings.read",
            "ops.monitor.read",
            "deploy.auditLogs.read",
        ],
    },
    StandardRoleGrant {
        role_code: PLATFORM_AUDITOR_ROLE_CODE,
        patterns: &[
            "iam:self",
            "iam.profile.read",
            "iam.sessions.read",
            "iam.users.read",
            "iam.organizations.read",
            "iam.memberships.read",
            "iam.departments.read",
            "iam.roles.read",
            "iam.permissions.read",
            "iam.role_bindings.read",
            "iam.policies.read",
            "iam.api_keys.read",
            "iam.service_accounts.read",
            "iam.tenant_members.read",
            "iam.tenants.read",
            "iam.audit_events.read",
            "iam.security_events.read",
            "iam.enterprise_orders.read",
            "system.audit.read",
            "system.settings.read",
            "system.announcements.read",
            "system.site.read",
            "ops.monitor.read",
            "ops.cache.read",
            "ops.rate_limits.read",
            "ops.runtime_regions.read",
            "ops.service_nodes.read",
            "enterprise.settings.read",
            "finance.revenue.read",
            "commerce.orders.read",
            "commerce.payments.read",
            "commerce.payments.attempts.read",
            "commerce.payments.refunds.read",
            "commerce.accountValue.read",
            "commerce.afterSales.read",
            "commerce.memberships.read",
            "commerce.inventory.read",
            "commerce.catalog.read",
            "commerce.marketing.read",
            "ai.analytics.read",
            "ai.agents.read",
            "appstore.analytics.operator",
            "appstore.moderation.read",
            "deploy.auditLogs.read",
            "deploy.usageEvents.read",
            "courses.catalog.read",
            "feeds.items.read",
            "community.entries.read",
            "comments.comments.read",
            "documents.admin.read",
            "knowledge.spaces.read",
        ],
    },
    StandardRoleGrant {
        role_code: PLATFORM_SUPPORT_ROLE_CODE,
        patterns: &[
            "iam:self",
            "iam.profile.read",
            "iam.profile.update",
            "iam.sessions.read",
            "iam.users.read",
            "iam.organizations.read",
            "iam.memberships.read",
            "iam.departments.read",
            "iam.enterprise_orders.read",
            "customerservice.tickets.admin.read",
            "customerservice.tickets.admin.write",
            "customerservice.tickets.read",
            "customerservice.tickets.write",
            "customerservice.channels.admin.read",
            "commerce.orders.read",
            "commerce.afterSales.read",
            "commerce.catalog.read",
            "commerce.shops.read",
            "commerce.memberships.read",
            "commerce.accountValue.read",
            "commerce.payments.read",
            "commerce.payments.attempts.read",
            "commerce.payments.refunds.read",
            "courses.catalog.read",
            "courses.content.read",
            "ai.agents.read",
            "agent.business.list",
            "agent.business.retrieve",
            "agent.business.session.list",
            "agent.business.session.retrieve",
            "agent.business.interaction.list",
            "agent.business.interaction.retrieve",
            "apps.app_center.read",
            "system.announcements.read",
            "ops.monitor.read",
        ],
    },
    StandardRoleGrant {
        role_code: PLATFORM_COMMERCE_OPERATOR_ROLE_CODE,
        patterns: &[
            "iam:self",
            "apps.app_center.read",
            "commerce.catalog.read",
            "commerce.catalog.manage",
            "commerce.shops.read",
            "commerce.shops.manage",
            "commerce.orders.read",
            "commerce.orders.manage",
            "commerce.orders.fulfill",
            "commerce.inventory.read",
            "commerce.inventory.manage",
            "commerce.marketing.read",
            "commerce.marketing.manage",
            "commerce.afterSales.read",
            "commerce.memberships.read",
            "commerce.accountValue.read",
            "commerce.payments.read",
            "commerce.payments.attempts.read",
            "commerce.payments.refunds.read",
            "commerce.dispatch.tasks.read",
            "commerce.dispatch.tasks.manage",
            "commerce.dispatch.tasks.assign",
            "commerce.dispatch.workers.read",
            "commerce.dispatch.workers.manage",
            "commerce.dispatch.policies.read",
            "commerce.dispatch.policies.manage",
            "commerce.dispatch.templates.read",
            "commerce.dispatch.templates.manage",
            "commerce.dispatch.earnings.read",
            "customerservice.tickets.admin.read",
            "promotion.app.read",
            "courses.catalog.read",
        ],
    },
    StandardRoleGrant {
        role_code: PLATFORM_MEDIA_OPERATOR_ROLE_CODE,
        patterns: &[
            "iam:self",
            "apps.app_center.read",
            "ops.monitor.read",
            "feeds.items.read",
            "feeds.items.write",
            "feeds.streams.read",
            "feeds.streams.write",
            "feeds.sync.run",
            "music.albums",
            "music.albums.management",
            "music.artists",
            "music.artists.management",
            "music.tracks",
            "music.tracks.management",
            "music.releases",
            "music.releases.channels",
            "music.playlists",
            "music.playlists.management",
            "music.charts",
            "music.charts.entries",
            "music.charts.management",
            "music.recommendation.shelves",
            "music.recommendation.shelves.management",
            "music.recommendation.feedback.management",
            "music.library.read",
            "music.library.write",
            "music.playback.read",
            "music.audio.assets",
            "music.audio.assets.management",
            "music.rights.policies",
            "music.rights.policies.territories",
            "music.comments.read",
            "music.contentReports",
            "music.contentReports.management",
            "music.generations.read",
            "music.generations.management",
            "music.generations.promptTemplates",
            "music.generations.promptTemplates.management",
            "music.generations.stylePresets",
            "music.generations.stylePresets.management",
            "music.search.read",
            "music.home.read",
            "music.downloads.read",
            "rtc.media_sessions.read",
            "rtc.media_sessions.write",
            "rtc.media_sessions.close",
            "rtc.rooms.read",
            "rtc.quality.read",
            "rtc.media_artifacts.read",
            "rtc.provider_accounts.read",
            "rtc.provider_applications.read",
            "rtc.provider_profiles.read",
            "rtc.provider_routes.read",
            "rtc.provider_schemas.read",
            "rtc.provider_plugins.read",
            "rtc.provider_webhooks.read",
            "rtc.provider_query_jobs.read",
            "comments.comments.read",
            "comments.moderation.read",
            "comments.threads.read",
            "community.categories.read",
            "community.categories.write",
            "community.categories.manage",
            "community.entries.read",
            "community.entries.write",
            "community.groups.read",
            "community.groups.write",
            "community.recommendations.read",
            "community.recommendations.manage",
            "community.tiers.read",
            "community.moderation.read",
            "community.comments.read",
            "community.members.read",
            "search.analytics.read",
            "search.indexes.read",
            "search.indexes.write",
            "search.embedding_jobs.read",
            "search.embedding_jobs.write",
            "search.jobs.write",
            "search.promotions.read",
            "search.promotions.write",
            "search.promotions.create",
            "search.recommendations.create",
            "search.recommendation_strategies.read",
            "search.recommendation_strategies.write",
            "search.ranking_profiles.read",
            "search.ranking_profiles.write",
            "search.synonyms.read",
            "search.synonyms.write",
            "search.suggestions.read",
            "search.ab_experiments.read",
            "search.ab_experiments.write",
            "search.documents.write",
            "search.queries.create",
            "search.semantic_queries.create",
            "search.events.create",
            "search.providers.read",
            "appstore.analytics.operator",
            "appstore.listings.admin.read",
        ],
    },
    StandardRoleGrant {
        role_code: PLATFORM_MODERATOR_ROLE_CODE,
        patterns: &[
            "iam:self",
            "feeds.items.read",
            "feeds.streams.read",
            "comments.comments.read",
            "comments.comments.moderate",
            "comments.moderation.read",
            "comments.moderation.write",
            "comments.threads.read",
            "community.moderation.read",
            "community.moderation.manage",
            "community.entries.read",
            "community.comments.read",
            "community.members.read",
            "community.groups.read",
            "community.categories.read",
            "music.contentReports",
            "music.contentReports.management",
            "music.moderation.signals",
            "music.comments.read",
            "course.comments.read",
            "course.comments.moderate",
            "course.applications.read",
            "course.applications.review",
            "course.reports.read",
            "course.reviews.read",
            "course.reviews.review",
            "appstore.moderation.read",
            "appstore.moderation.assign",
            "appstore.moderation.decide",
            "appstore.moderation.appeal",
            "apps.app_center.read",
            "ops.monitor.read",
        ],
    },
    StandardRoleGrant {
        role_code: PLATFORM_AI_OPERATOR_ROLE_CODE,
        patterns: &[
            "iam:self",
            "apps.app_center.read",
            "ops.monitor.read",
            "ai.*",
            "agent.*",
            "skills.*",
            "plugins.*",
            "mcp.*",
            "knowledge.*",
            "documents.*",
            "modelkit.*",
            "intelligence.*",
            "memory.*",
        ],
    },
    StandardRoleGrant {
        role_code: PLATFORM_DATA_ANALYST_ROLE_CODE,
        patterns: &[
            "iam:self",
            "iam.profile.read",
            "iam.organizations.read",
            "iam.memberships.read",
            "iam.departments.read",
            "ops.monitor.read",
            "ops.cache.read",
            "ops.rate_limits.read",
            "ops.runtime_regions.read",
            "ops.service_nodes.read",
            "ai.analytics.read",
            "ai.agents.read",
            "ai.models.read",
            "ai.records.read",
            "agent.business.audit.read",
            "agent.business.list",
            "agent.business.retrieve",
            "agent.business.session.list",
            "agent.business.task.list",
            "agent.business.task_run.list",
            "commerce.orders.read",
            "commerce.memberships.read",
            "commerce.afterSales.read",
            "commerce.accountValue.read",
            "commerce.inventory.read",
            "commerce.catalog.read",
            "commerce.marketing.read",
            "commerce.payments.read",
            "commerce.payments.attempts.read",
            "commerce.payments.refunds.read",
            "commerce.dispatch.earnings.read",
            "finance.revenue.read",
            "courses.catalog.read",
            "courses.content.read",
            "feeds.items.read",
            "community.entries.read",
            "comments.comments.read",
            "music.history.read",
            "music.home.read",
            "music.downloads.read",
            "appstore.analytics.operator",
            "appstore.analytics.publisher",
            "deploy.usageEvents.read",
            "deploy.auditLogs.read",
            "enterprise.settings.read",
        ],
    },
    StandardRoleGrant {
        role_code: PLATFORM_SUPER_ADMIN_ROLE_CODE,
        patterns: &["*"],
    },
];

pub use sdkwork_iam_module_registry::materialize::{standard_role_id, standard_role_permission_id};

pub fn catalog_permission_codes() -> Vec<&'static str> {
    IAM_STANDARD_PERMISSION_SEEDS
        .iter()
        .map(|seed| seed.code)
        .collect()
}

pub fn expanded_role_permission_codes(role_code: &str) -> Vec<String> {
    let catalog = catalog_permission_codes();
    let patterns = IAM_STANDARD_ROLE_GRANTS
        .iter()
        .find(|grant| grant.role_code == role_code)
        .map(|grant| grant.patterns)
        .unwrap_or(&[]);
    expand_permission_patterns(patterns, &catalog)
}

pub fn role_display_name(role_code: &str) -> &str {
    IAM_STANDARD_ROLE_DEFINITIONS
        .iter()
        .find(|definition| definition.code == role_code)
        .map(|definition| definition.name)
        .unwrap_or(role_code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn super_admin_expands_full_catalog() {
        let expanded = expanded_role_permission_codes(PLATFORM_SUPER_ADMIN_ROLE_CODE);
        assert!(expanded.contains(&"*".to_string()));
        assert!(expanded.len() >= IAM_STANDARD_PERMISSION_SEEDS.len());
    }

    #[test]
    fn every_standard_role_has_definition_and_non_empty_catalog_grants() {
        assert_eq!(
            IAM_STANDARD_ROLE_CODES.len(),
            34,
            "the commercial SaaS/media/commerce standard catalog publishes 34 roles"
        );
        assert_eq!(IAM_STANDARD_ROLE_DEFINITIONS.len(), 34);
        assert_eq!(IAM_STANDARD_ROLE_GRANTS.len(), 34);
        for role_code in IAM_STANDARD_ROLE_CODES {
            assert!(
                IAM_STANDARD_ROLE_DEFINITIONS
                    .iter()
                    .any(|definition| definition.code == *role_code),
                "{role_code} missing from IAM_STANDARD_ROLE_DEFINITIONS"
            );
            let grant = IAM_STANDARD_ROLE_GRANTS
                .iter()
                .find(|grant| grant.role_code == *role_code)
                .unwrap_or_else(|| panic!("{role_code} missing from IAM_STANDARD_ROLE_GRANTS"));
            assert!(!grant.patterns.is_empty(), "{role_code} has no patterns");
            let expanded = expanded_role_permission_codes(role_code);
            assert!(
                !expanded.is_empty(),
                "{role_code} patterns must expand to real catalog permissions"
            );
        }
        for grant in IAM_STANDARD_ROLE_GRANTS {
            assert!(
                IAM_STANDARD_ROLE_CODES.contains(&grant.role_code),
                "{} is not a declared standard role code",
                grant.role_code
            );
        }
    }

    #[test]
    fn commercial_operator_roles_keep_separation_of_duties() {
        let audit_roles = [PLATFORM_AUDITOR_ROLE_CODE, ORG_MODERATOR_ROLE_CODE];
        for role in audit_roles {
            let expanded = expanded_role_permission_codes(role);
            assert!(
                !expanded.iter().any(|code| code == "*"),
                "{role} must never hold the global wildcard"
            );
        }

        let platform_auditor = expanded_role_permission_codes(PLATFORM_AUDITOR_ROLE_CODE);
        assert!(
            platform_auditor.iter().all(|code| code.ends_with(".read")
                || code == "iam:self"
                || code.starts_with("appstore.analytics.")
                || code.starts_with("deploy.usageEvents.")),
            "platform_auditor must remain read-only, got write permissions: {platform_auditor:?}"
        );

        let security_admin = expanded_role_permission_codes(PLATFORM_SECURITY_ADMIN_ROLE_CODE);
        assert!(
            !security_admin
                .iter()
                .any(|code| code.starts_with("iam.app_tokens.")),
            "platform_security_admin must not mint application access tokens"
        );
        assert!(
            !security_admin
                .iter()
                .any(|code| code.starts_with("commerce.")),
            "platform_security_admin must not hold commerce write permissions"
        );

        let moderator = expanded_role_permission_codes(ORG_MODERATOR_ROLE_CODE);
        assert!(
            !moderator
                .iter()
                .any(|code| code == "feeds.items.write" || code == "community.entries.write"),
            "org_moderator must not produce community content"
        );
    }

    #[test]
    fn app_user_does_not_receive_iam_admin_permissions() {
        let expanded = expanded_role_permission_codes(APP_USER_ROLE_CODE);
        assert!(!expanded.iter().any(|code| code.starts_with("iam.users")));
        assert!(
            !expanded.iter().any(|code| code == "iam.app_tokens.create"),
            "a plain app_user must never mint application access tokens"
        );
    }

    #[test]
    fn developer_and_operational_roles_keep_distinct_capability_families() {
        let patterns_for = |role_code: &str| {
            IAM_STANDARD_ROLE_GRANTS
                .iter()
                .find(|grant| grant.role_code == role_code)
                .map(|grant| grant.patterns)
                .unwrap_or(&[])
        };
        let developer = expanded_role_permission_codes(PLATFORM_DEVELOPER_ROLE_CODE);
        assert!(developer.iter().any(|code| code == "iam.app_tokens.create"));
        assert!(developer.iter().any(|code| code == "iam.app_tokens.admin"));
        assert!(developer
            .iter()
            .any(|code| code == "iam.installations.provision"));
        let developer_patterns = patterns_for(PLATFORM_DEVELOPER_ROLE_CODE);
        for pattern in ["deploy.*", "cloudrouter.*", "log.*"] {
            assert!(
                developer_patterns.contains(&pattern),
                "developer missing {pattern}"
            );
        }

        let open_developer = expanded_role_permission_codes(OPEN_PLATFORM_DEVELOPER_ROLE_CODE);
        assert!(open_developer
            .iter()
            .any(|code| code == "iam.app_tokens.create"));
        assert!(!open_developer
            .iter()
            .any(|code| code == "iam.app_tokens.admin"));
        assert!(!open_developer
            .iter()
            .any(|code| code == "iam.installations.provision"));

        for role in [
            PLATFORM_OPS_ROLE_CODE,
            PLATFORM_FINANCE_ROLE_CODE,
            PLATFORM_CONTENT_OPERATOR_ROLE_CODE,
        ] {
            let expanded = expanded_role_permission_codes(role);
            assert!(
                !expanded
                    .iter()
                    .any(|code| code == "iam.app_tokens.create" || code == "iam.app_tokens.admin"),
                "{role} must not hold application access-token issuance"
            );
        }
        let ops = expanded_role_permission_codes(PLATFORM_OPS_ROLE_CODE);
        assert!(ops.iter().any(|code| code == "iam.installations.provision"));
        let ops_patterns = patterns_for(PLATFORM_OPS_ROLE_CODE);
        assert!(ops_patterns.contains(&"ops.*"));
        assert!(ops_patterns.contains(&"log.*"));
        let finance_patterns = patterns_for(PLATFORM_FINANCE_ROLE_CODE);
        assert!(finance_patterns.contains(&"commerce.memberships.read"));
        let content_patterns = patterns_for(PLATFORM_CONTENT_OPERATOR_ROLE_CODE);
        for pattern in [
            "deploy.apps.read",
            "deploy.releases.read",
            "appstore.listings.admin.read",
            "appstore.listings.write",
        ] {
            assert!(
                content_patterns.contains(&pattern),
                "content_operator missing {pattern}"
            );
        }
    }

    #[test]
    fn app_user_receives_directory_browse_permissions() {
        let expanded = expanded_role_permission_codes(APP_USER_ROLE_CODE);
        for permission in [
            "iam.organizations.read",
            "iam.memberships.read",
            "iam.departments.read",
            "iam.assignments.read",
        ] {
            assert!(
                expanded.iter().any(|code| code == permission),
                "app_user should include {permission}, got: {expanded:?}"
            );
        }
    }

    #[test]
    fn app_user_receives_embedded_member_capabilities() {
        let expanded = expanded_role_permission_codes(APP_USER_ROLE_CODE);
        for permission in [
            "knowledge.spaces.read",
            "knowledge.spaces.write",
            "mail.messages.read",
            "mail.messages.write",
        ] {
            assert!(
                expanded.iter().any(|code| code == permission),
                "app_user should include {permission}, got: {expanded:?}"
            );
        }
    }

    /// Requirement: an ordinary user owns and may fully manage *their own*
    /// cloud (provider) accounts — but must never see a tenant-global or
    /// organization-scoped shared account, and must never be able to resolve
    /// (i.e. "use") one on behalf of the platform.
    #[test]
    fn app_user_owns_its_provider_accounts_but_not_shared_ones() {
        let expanded = expanded_role_permission_codes(APP_USER_ROLE_CODE);

        for permission in [
            "iam.provider_accounts.read",
            "iam.provider_accounts.create",
            "iam.provider_accounts.update",
            "iam.provider_accounts.delete",
            "iam.provider_credentials.read",
            "iam.provider_credentials.create",
            "iam.provider_credentials.revoke",
            "iam.provider_credentials.delete",
            // The edit form echoes the stored credential, so reading back one's
            // own secret material is part of self-management.
            "iam.provider_credentials.reveal",
        ] {
            assert!(
                expanded.iter().any(|code| code == permission),
                "app_user should be able to self-manage via {permission}, got: {expanded:?}"
            );
        }

        for forbidden in [
            "iam.provider_accounts.manage_shared",
            "iam.provider_accounts.resolve",
        ] {
            assert!(
                !expanded.iter().any(|code| code == forbidden),
                "app_user must never hold {forbidden}, got: {expanded:?}"
            );
        }
    }

    /// The management right for *shared* accounts must stay out of every
    /// member-facing role and be reachable only through `iam.*` / `*` admins.
    #[test]
    fn shared_provider_account_management_is_admin_only() {
        for role in [
            APP_USER_ROLE_CODE,
            ORG_ASSISTANT_ROLE_CODE,
            ORG_AUDITOR_ROLE_CODE,
            ORG_FINANCE_ROLE_CODE,
            ORG_OPERATIONS_ROLE_CODE,
        ] {
            let expanded = expanded_role_permission_codes(role);
            assert!(
                !expanded
                    .iter()
                    .any(|code| code == "iam.provider_accounts.manage_shared"),
                "{role} must not hold iam.provider_accounts.manage_shared, got: {expanded:?}"
            );
        }

        for role in [
            ORG_ADMIN_ROLE_CODE,
            PLATFORM_SYSTEM_ADMIN_ROLE_CODE,
            PLATFORM_SUPER_ADMIN_ROLE_CODE,
        ] {
            let expanded = expanded_role_permission_codes(role);
            assert!(
                expanded
                    .iter()
                    .any(|code| code == "iam.provider_accounts.manage_shared"),
                "{role} is an admin role and should hold iam.provider_accounts.manage_shared, got: {expanded:?}"
            );
        }
    }

    /// Enterprise administrators govern their own enterprise's knowledge
    /// spaces read-only: the organization-scoped backend listing
    /// (`spaces.list` / `spaces.members.list`) runs on the fine-grained read
    /// permission, while every mutation stays behind the platform permission
    /// that organization roles must never hold.
    #[test]
    fn seat_administrator_manages_seats_without_directory_or_role_admin() {
        let expanded = expanded_role_permission_codes(ORG_SEAT_ADMIN_ROLE_CODE);
        for permission in [
            "iam.enterprise_orders.read",
            "iam.enterprise_orders.manage",
            "iam.enterprise_seats.export",
            "iam.departments.read",
            "iam.memberships.read",
            "iam.organizations.read",
        ] {
            assert!(
                expanded.iter().any(|code| code == permission),
                "org_seat_admin should include {permission}, got: {expanded:?}"
            );
        }
        for forbidden_prefix in [
            "iam.roles.",
            "iam.role_permissions.",
            "iam.role_bindings.",
            "iam.users.create",
            "iam.users.delete",
            "iam.departments.create",
            "iam.departments.delete",
            "commerce.",
        ] {
            assert!(
                !expanded
                    .iter()
                    .any(|code| code.starts_with(forbidden_prefix)),
                "org_seat_admin must not hold {forbidden_prefix}*, got: {expanded:?}"
            );
        }
        assert!(
            !expanded.iter().any(|code| code == "*"),
            "org_seat_admin must not hold the global wildcard, got: {expanded:?}"
        );
    }

    #[test]
    fn org_admin_reads_enterprise_knowledge_spaces_without_platform_manage() {
        let expanded = expanded_role_permission_codes(ORG_ADMIN_ROLE_CODE);
        assert!(
            expanded.iter().any(|code| code == "knowledge.spaces.read"),
            "org_admin should include knowledge.spaces.read, got: {expanded:?}"
        );
        for forbidden in ["knowledge.platform.manage", "knowledge.spaces.write"] {
            assert!(
                !expanded.iter().any(|code| code == forbidden),
                "org_admin must not hold {forbidden}, got: {expanded:?}"
            );
        }
    }

    /// Guards the `resolve` split: read-only wildcards must not imply the
    /// consumer right, otherwise a read-only role could name a shared account
    /// it cannot list.
    #[test]
    fn read_only_wildcards_do_not_imply_provider_account_resolution() {
        use sdkwork_iam_context_service::permission_matches;
        assert!(permission_matches("*.read", "iam.provider_accounts.read"));
        assert!(!permission_matches(
            "*.read",
            "iam.provider_accounts.resolve"
        ));
        assert!(!permission_matches(
            "*.read",
            "iam.provider_accounts.manage_shared"
        ));
        // Admins reach both through the `iam.*` / `*` prefixes.
        assert!(permission_matches("iam.*", "iam.provider_accounts.resolve"));
        assert!(permission_matches(
            "iam.*",
            "iam.provider_accounts.manage_shared"
        ));
    }
}
