import type { ReactNode } from "react";
import { Boxes, GitBranch, MoreHorizontal, Pencil, Settings2, ShieldCheck, Trash2 } from "lucide-react";
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
  IconButton,
  SegmentedControl,
} from "@sdkwork/ui-pc-react";
import { useSdkworkModuleMessages } from "@sdkwork/i18n-pc-react";

import { SDKWORK_IAM_ORGANIZATION_ADMIN_I18N_CATALOG } from "../i18n/manifest";
import type { SdkworkIamOrganization, SdkworkIamOrganizationAdminWorkspaceProps } from "../types/organization-admin-types";

type OrganizationRowActionsProps = Pick<
  SdkworkIamOrganizationAdminWorkspaceProps,
  "onOpenApplications" | "onOpenDetail" | "onOpenStructure" | "permissions" | "renderOrganizationRowActions"
> & {
  organization: SdkworkIamOrganization;
  busy: boolean;
  toggling: boolean;
  onEdit: () => void;
  onManage: () => void;
  onDelete: () => void;
  onSuperAdmin: () => void;
  onToggleStatus: (status: "active" | "disabled") => void;
};

/**
 * Keeps the lifecycle and edit affordances visible; navigation, appointment
 * and explicit deletion share one keyboard-accessible overflow menu.
 */
export function OrganizationRowActions({
  organization,
  permissions,
  busy,
  toggling,
  onEdit,
  onManage,
  onDelete,
  onOpenApplications,
  onOpenDetail,
  onOpenStructure,
  onSuperAdmin,
  onToggleStatus,
  renderOrganizationRowActions,
}: OrganizationRowActionsProps) {
  const messages = useSdkworkModuleMessages(SDKWORK_IAM_ORGANIZATION_ADMIN_I18N_CATALOG);
  const status = organization.status?.trim().toLowerCase();
  const permissionFlags = permissions ?? {
    departments: { create: false, delete: false, read: false, update: false },
    memberships: { create: false, read: false, update: false },
    organizations: { create: false, delete: false, update: false },
    positions: { read: false },
    roleBindings: { read: false },
    superAdmin: { createUser: false, read: false, update: false },
  };
  const canToggle = permissionFlags.organizations.update || permissionFlags.organizations.delete;
  const superAdmin = permissionFlags.superAdmin;
  const labels = messages.organizations;
  const statusLabel = (value: "active" | "disabled" | "unknown") => (
    <span className="inline-flex items-center gap-1.5 whitespace-nowrap">
      <span aria-hidden="true" className={value === "active" ? "h-1.5 w-1.5 rounded-full bg-[var(--sdk-color-state-success)]" : "h-1.5 w-1.5 rounded-full bg-[var(--sdk-color-text-muted)]"} />
      {status === value ? labels.statuses[value] : labels.table.status}
    </span>
  );
  const overflowItems: ReactNode[] = [];
  const openItem = (
    key: string,
    label: string,
    icon: ReactNode,
    action: (() => void) | undefined,
    disabled?: boolean,
  ) => {
    if (!action) return;
    overflowItems.push(
      <DropdownMenuItem
        disabled={disabled}
        key={key}
        onSelect={action}
      >
        {icon}
        {label}
      </DropdownMenuItem>,
    );
  };
  openItem("detail", labels.detail, <Settings2 aria-hidden="true" className="h-3.5 w-3.5" />,
    onOpenDetail ? () => onOpenDetail(organization) : undefined);
  openItem("applications", labels.applications, <Boxes aria-hidden="true" className="h-3.5 w-3.5" />,
    onOpenApplications ? () => onOpenApplications(organization) : undefined);
  openItem("structure", labels.structure, <GitBranch aria-hidden="true" className="h-3.5 w-3.5" />,
    onOpenStructure ? () => onOpenStructure(organization) : onManage);
  const hostActions = renderOrganizationRowActions?.(organization);
  const hasHostActions = hostActions !== undefined && hostActions !== null && hostActions !== false;
  const hasSeparatedActions = overflowItems.length > 0 || hasHostActions || Boolean(superAdmin.read);
  if (superAdmin.read) {
    openItem("superAdmin", labels.superAdmin, <ShieldCheck aria-hidden="true" className="h-3.5 w-3.5" />,
      onSuperAdmin, !superAdmin.update);
  }
  if (!canToggle && !permissionFlags.organizations.update && !hasSeparatedActions) return null;
  return (
    <div
      aria-label={labels.rowActionsFor.replace("{name}", organization.name)}
      className="flex items-center justify-end gap-1 whitespace-nowrap"
      onClick={(event) => event.stopPropagation()}
      role="group"
    >
      {canToggle ? (
        <SegmentedControl
          aria-label={`${labels.table.status} · ${organization.name}`}
          className="shrink-0"
          fullWidth={false}
          onValueChange={(next) => onToggleStatus(next === "active" ? "active" : "disabled")}
          options={[
            { disabled: busy || toggling || status === "active" || !permissionFlags.organizations.update, label: statusLabel("active"), value: "active" },
            { disabled: busy || toggling || status === "disabled" || !permissionFlags.organizations.delete, label: statusLabel("disabled"), value: "disabled" },
            ...(status && status !== "active" && status !== "disabled"
              ? [{ disabled: true, label: statusLabel("unknown"), value: "unknown" }]
              : []),
          ]}
          size="sm"
          value={status === "active" || status === "disabled" ? status : status ? "unknown" : ""}
        />
      ) : null}
      {permissionFlags.organizations.update ? (
        <Button
          aria-label={`${labels.edit} · ${organization.name}`}
          className="shrink-0"
          disabled={busy}
          onClick={onEdit}
          size="sm"
          title={labels.edit}
          type="button"
          variant="outline"
        >
          <Pencil aria-hidden="true" className="h-3.5 w-3.5" />
          {labels.edit}
        </Button>
      ) : null}
      {hasSeparatedActions ? (
        <DropdownMenu modal={false}>
          <DropdownMenuTrigger asChild>
            <IconButton
              aria-label={`${labels.moreActions} · ${organization.name}`}
              className="shrink-0"
              disabled={busy}
              title={labels.moreActions}
              variant="ghost"
            >
              <MoreHorizontal aria-hidden="true" className="h-4 w-4" />
            </IconButton>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" aria-label={`${labels.moreActions} · ${organization.name}`} className="w-52">
            {overflowItems}
            {hasHostActions ? (
              <DropdownMenu modal={false}>{hostActions}</DropdownMenu>
            ) : null}
            {(permissionFlags.organizations.delete || hasHostActions) ? (
              <>
                <DropdownMenuSeparator />
                {permissionFlags.organizations.delete ? (
                  <DropdownMenuItem
                    className="text-[var(--sdk-color-state-danger)]"
                    onSelect={onDelete}
                  >
                    <Trash2 aria-hidden="true" className="h-3.5 w-3.5" />
                    {labels.delete}
                  </DropdownMenuItem>
                ) : hasHostActions ? hostActions : null}
              </>
            ) : null}
          </DropdownMenuContent>
        </DropdownMenu>
      ) : null}
    </div>
  );
}
