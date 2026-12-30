import { useCallback, useEffect, useState } from "react";
import { ArrowLeft, Boxes, GitBranch, KeyRound, RefreshCw, ShieldCheck } from "lucide-react";
import { Button } from "@sdkwork/ui-pc-react";

import { resolveSdkworkIamCascadeLabel } from "../components/SdkworkIamCascadeSelect";
import { useSdkworkIamOrganizationAdminMessages } from "../i18n";
import type {
  SdkworkIamOrganization,
  SdkworkIamOrganizationDetailWorkspaceProps,
  SdkworkIamOrganizationInitializeResult,
  SdkworkIamOrganizationSuperAdmin,
} from "../types/organization-admin-types";

/**
 * Unified per-organization management page for the platform (super-admin)
 * console: the organization's complete definition, its super administrator,
 * resource initialization, and entries into the deeper capability surfaces
 * (structure, applications, roles). Fail-closed like the sibling
 * workspaces: omitted permission grants render read-only.
 */
export function SdkworkIamOrganizationDetailWorkspace({
  controller,
  organizationId,
  onBack,
  onOpenApplications,
  onOpenRoles,
  onOpenStructure,
  permissions,
}: SdkworkIamOrganizationDetailWorkspaceProps) {
  const messages = useSdkworkIamOrganizationAdminMessages();
  const detail = messages.organizationDetail;
  const [organization, setOrganization] = useState<SdkworkIamOrganization>();
  const [superAdmin, setSuperAdmin] = useState<SdkworkIamOrganizationSuperAdmin>();
  const [loading, setLoading] = useState(true);
  const [loadFailed, setLoadFailed] = useState(false);
  const [initializing, setInitializing] = useState(false);
  const [initializeError, setInitializeError] = useState(false);
  const [initializeResult, setInitializeResult] = useState<SdkworkIamOrganizationInitializeResult>();

  const load = useCallback(async () => {
    setLoading(true);
    setLoadFailed(false);
    try {
      const loaded = await controller.selectOrganization(organizationId);
      if (!loaded) {
        setLoadFailed(true);
        return;
      }
      setOrganization(loaded);
      if (permissions.superAdmin.read) {
        try {
          setSuperAdmin(await controller.retrieveSuperAdmin(organizationId));
        } catch {
          setSuperAdmin(undefined);
        }
      }
    } catch {
      setLoadFailed(true);
    } finally {
      setLoading(false);
    }
  }, [controller, organizationId, permissions.superAdmin.read]);

  useEffect(() => {
    void load();
  }, [load]);

  const initializeResources = async () => {
    if (initializing || !permissions.initializeResources) return;
    setInitializing(true);
    setInitializeError(false);
    try {
      setInitializeResult(await controller.initializeOrganizationResources(organizationId));
    } catch {
      setInitializeError(true);
    } finally {
      setInitializing(false);
    }
  };

  if (loading) {
    return (
      <div className="flex min-h-full flex-col items-center justify-center gap-3 px-6 py-24 text-center" role="status">
        <p className="text-sm text-slate-600 dark:text-slate-300">{messages.organizations.emptyTitle}</p>
      </div>
    );
  }

  if (loadFailed || !organization) {
    return (
      <div className="flex min-h-full flex-col items-center justify-center gap-3 px-6 py-24 text-center" role="alert">
        <p className="text-sm text-slate-600 dark:text-slate-300">{detail.loadError}</p>
        {onBack ? (
          <Button onClick={onBack} size="sm" type="button" variant="outline">
            <ArrowLeft className="h-3.5 w-3.5" />
            {detail.back}
          </Button>
        ) : null}
      </div>
    );
  }

  const kindLabel =
    messages.organizations.organizationKinds[
      (organization.organizationKind as keyof typeof messages.organizations.organizationKinds) ?? "unknown"
    ] ?? messages.organizations.organizationKinds.unknown;
  const statusLabel =
    messages.organizations.statuses[
      (organization.status as keyof typeof messages.organizations.statuses) ?? "unknown"
    ] ?? messages.organizations.statuses.unknown;
  const definitionRows: readonly (readonly [string, string | undefined])[] = [
    [messages.organizations.table.code, organization.code],
    [messages.organizations.table.kind, kindLabel],
    [messages.organizations.table.status, statusLabel],
    [messages.organizations.table.parent, organization.parentId],
    [
      detail.organizationCategory,
      resolveSdkworkIamCascadeLabel(
        messages.drawers.organization.organizationCategories,
        organization.organizationCategory,
      ),
    ],
    [
      detail.industryCategory,
      resolveSdkworkIamCascadeLabel(
        messages.drawers.organization.industryCategories,
        organization.industryCategory,
      ),
    ],
    [detail.path, organization.path],
    [detail.tenantId, organization.tenantId],
    [detail.contactEmail, organization.contactEmail],
    [detail.contactPhone, organization.contactPhone],
    [detail.address, organization.address],
    [detail.description, organization.description],
  ];

  return (
    <div className="flex min-h-full flex-col gap-6 px-6 py-6">
      <header className="flex flex-wrap items-center gap-3">
        {onBack ? (
          <Button onClick={onBack} size="sm" type="button" variant="outline">
            <ArrowLeft className="h-3.5 w-3.5" />
            {detail.back}
          </Button>
        ) : null}
        <div>
          <h2 className="text-lg font-semibold">
            {messages.organizations.selectedTitleTemplate.replace("{name}", organization.name)}
          </h2>
          <p className="text-xs text-slate-500 dark:text-slate-400">
            {messages.organizations.selectedDescriptionTemplate.replace("{id}", organization.organizationId)}
          </p>
        </div>
      </header>

      <section aria-label={detail.definitionTitle} className="rounded-xl border border-slate-200 p-4 dark:border-slate-800">
        <h3 className="mb-3 text-sm font-semibold">{detail.definitionTitle}</h3>
        <dl className="grid grid-cols-1 gap-x-6 gap-y-2 text-sm sm:grid-cols-2 lg:grid-cols-3">
          {definitionRows.map(([label, value]) => (
            <div key={label} className="flex flex-col">
              <dt className="text-xs text-slate-500 dark:text-slate-400">{label}</dt>
              <dd className="break-all">{value?.trim() ? value : "—"}</dd>
            </div>
          ))}
        </dl>
      </section>

      <section aria-label={detail.resourcesTitle} className="rounded-xl border border-slate-200 p-4 dark:border-slate-800">
        <h3 className="mb-2 flex items-center gap-2 text-sm font-semibold">
          <ShieldCheck className="h-4 w-4" />
          {detail.resourcesTitle}
        </h3>
        <p className="mb-3 text-sm text-slate-600 dark:text-slate-300">{detail.resourcesHint}</p>
        <Button
          disabled={!permissions.initializeResources || initializing}
          onClick={() => void initializeResources()}
          size="sm"
          type="button"
          variant="outline"
        >
          <RefreshCw className="h-3.5 w-3.5" />
          {initializing ? detail.initializing : detail.initializeAction}
        </Button>
        {initializeError ? (
          <p className="mt-3 text-sm text-red-600 dark:text-red-400" role="alert">
            {detail.loadError}
          </p>
        ) : null}
        {initializeResult ? (
          <p className="mt-3 text-sm" role="status">
            {detail.initializedTemplate
              .replace("{created}", initializeResult.createdRoleCodes.join(", ") || "—")
              .replace("{existing}", initializeResult.existingRoleCodes.join(", ") || "—")}
          </p>
        ) : null}
      </section>

      {permissions.superAdmin.read ? (
        <section aria-label={detail.superAdminTitle} className="rounded-xl border border-slate-200 p-4 dark:border-slate-800">
          <h3 className="mb-2 flex items-center gap-2 text-sm font-semibold">
            <ShieldCheck className="h-4 w-4" />
            {detail.superAdminTitle}
          </h3>
          {superAdmin?.assigned && superAdmin.userId ? (
            <p className="text-sm">
              <span className="font-medium">{superAdmin.displayName || superAdmin.username || superAdmin.userId}</span>
              {superAdmin.email ? <span className="text-slate-500 dark:text-slate-400"> · {superAdmin.email}</span> : null}
            </p>
          ) : (
            <p className="text-sm text-slate-600 dark:text-slate-300">{detail.notAssigned}</p>
          )}
        </section>
      ) : null}

      <section aria-label={messages.organizationDetail.resourcesTitle} className="flex flex-wrap gap-2">
        {onOpenStructure ? (
          <Button onClick={() => onOpenStructure(organization)} size="sm" type="button" variant="outline">
            <GitBranch className="h-3.5 w-3.5" />
            {messages.organizations.structure}
          </Button>
        ) : null}
        {onOpenApplications ? (
          <Button onClick={() => onOpenApplications(organization)} size="sm" type="button" variant="outline">
            <Boxes className="h-3.5 w-3.5" />
            {messages.organizations.applications}
          </Button>
        ) : null}
        {onOpenRoles ? (
          <Button onClick={() => onOpenRoles(organization)} size="sm" type="button" variant="outline">
            <KeyRound className="h-3.5 w-3.5" />
            {detail.openRoles}
          </Button>
        ) : null}
      </section>
    </div>
  );
}
