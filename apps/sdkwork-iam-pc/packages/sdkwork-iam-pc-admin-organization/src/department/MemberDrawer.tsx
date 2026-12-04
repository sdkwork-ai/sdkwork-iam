import { useCallback, useEffect, useMemo, useState } from "react";
import { Briefcase, FolderTree, ShieldCheck, UserMinus } from "lucide-react";

import {
  Button,
  Checkbox,
  Drawer,
  DrawerBody,
  DrawerContent,
  DrawerDescription,
  DrawerFooter,
  DrawerHeader,
  DrawerTitle,
  Input,
  StatusNotice,
} from "@sdkwork/ui-pc-react";

import type { SdkworkIamOrganizationAdminMessages } from "../types/organization-admin-messages";
import type {
  SdkworkIamDepartment,
  SdkworkIamDepartmentMember,
  SdkworkIamOrganizationController,
  SdkworkIamPosition,
  SdkworkIamRoleBinding,
} from "../types/organization-admin-types";

/**
 * Per-member administration drawer.
 *
 * One entry point carries every membership edit an operator performs on a
 * person — department membership (add / move / primary), positions, and roles —
 * so the row menu stays short and destructive actions are never adjacent to
 * simple field edits. Each section owns its own save, because the server
 * exposes them as three independent endpoints with different permission
 * grants; folding them into one "Save" would report success for a section the
 * caller is not allowed to write.
 */
export interface SdkworkIamMemberDrawerProps {
  controller: SdkworkIamOrganizationController;
  /** Every department of the organization, used by the add/move pickers. */
  departments: readonly SdkworkIamDepartment[];
  /** Role catalog resolved by the host; empty hides the roles section. */
  roleCatalog?: readonly { code: string; roleId: string }[];
  member: SdkworkIamDepartmentMember;
  messages: SdkworkIamOrganizationAdminMessages;
  onClose: () => void;
  /** Called after any successful write so the caller can refresh its roster. */
  onChanged: () => Promise<void> | void;
  open: boolean;
  organizationId: string;
  permissions: {
    /** `iam.memberships.update` — add/remove department membership. */
    membershipsUpdate: boolean;
    /** `iam.position_assignments.create` — grant a position. */
    positionsCreate: boolean;
    /** `iam.role_bindings.create` / `.delete` — grant/revoke a role. */
    rolesCreate: boolean;
    rolesDelete: boolean;
  };
}

type DrawerSection = "departments" | "positions" | "roles";

export function SdkworkIamMemberDrawer({
  controller,
  departments,
  member,
  messages,
  onChanged,
  onClose,
  open,
  organizationId,
  permissions,
  roleCatalog,
}: SdkworkIamMemberDrawerProps) {
  const copy = messages.structure.memberDrawer;
  const [section, setSection] = useState<DrawerSection>("departments");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const [notice, setNotice] = useState<string>();

  const memberDepartments = useMemo(
    () => new Set(member.departments.map((entry) => entry.departmentId)),
    [member.departments],
  );
  const currentDepartment = member.departments.find((entry) => entry.departmentId === drawerDepartmentId(member));
  const addable = useMemo(
    () => departments.filter((department) => !memberDepartments.has(department.departmentId)),
    [departments, memberDepartments],
  );

  const [pendingDepartmentId, setPendingDepartmentId] = useState("");
  const [positions, setPositions] = useState<readonly SdkworkIamPosition[]>([]);
  const [positionAssignments, setPositionAssignments] = useState<readonly { assignmentId: string; positionId: string; departmentAssignmentId?: string }[]>([]);
  const [pendingPositionId, setPendingPositionId] = useState("");
  const [roleBindings, setRoleBindings] = useState<readonly SdkworkIamRoleBinding[]>([]);

  const reloadSections = useCallback(async () => {
    try {
      const [positionList, assignmentList] = await Promise.all([
        controller.listPositions({ page: 1, page_size: 200 }),
        // The endpoint has no `userId` parameter; `q` matches `user_id`
        // server-side, so the member id is the narrowest available filter.
        controller.listPositionAssignments({ q: member.userId, page: 1, page_size: 200 }),
      ]);
      setPositions(positionList);
      setPositionAssignments(
        assignmentList
          .filter((entry) => entry.departmentAssignmentId)
          .map((entry) => ({
            assignmentId: entry.assignmentId,
            departmentAssignmentId: entry.departmentAssignmentId,
            positionId: entry.positionId,
          })),
      );
    } catch {
      // Positions are an optional section: failing to read them must not block
      // the department edits the operator already has open.
    }
    try {
      const bindings = await controller.listRoleBindings({
        page: 1,
        page_size: 200,
        principalId: member.membershipId,
      });
      setRoleBindings(bindings);
    } catch {
      // Same for roles.
    }
  }, [controller, member.membershipId, member.userId]);

  useEffect(() => {
    if (!open) return;
    setSection("departments");
    setError(undefined);
    setNotice(undefined);
    setPendingDepartmentId("");
    setPendingPositionId("");
    void reloadSections();
  }, [open, reloadSections]);

  const runSection = async (action: () => Promise<void>, success: string) => {
    setBusy(true);
    setError(undefined);
    setNotice(undefined);
    try {
      await action();
      setNotice(success);
      await onChanged();
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : copy.operationFailed);
    } finally {
      setBusy(false);
    }
  };

  /** Adds a second department (or the first, for a member with none). */
  const addDepartment = () => {
    if (!pendingDepartmentId) return;
    void runSection(async () => {
      await controller.updateMembershipDepartments(member.membershipId, [
        ...member.departments.map((entry) => ({ departmentId: entry.departmentId, isPrimary: entry.isPrimary === true })),
        { departmentId: pendingDepartmentId, isPrimary: member.departments.length === 0 },
      ]);
      setPendingDepartmentId("");
    }, copy.departmentAdded);
  };

  /**
   * Moves the member out of the department it is being viewed in and into the
   * picked one, preserving every other membership.
   */
  const moveDepartment = () => {
    if (!pendingDepartmentId || !currentDepartment) return;
    void runSection(async () => {
      const remaining = member.departments
        .filter((entry) => entry.departmentId !== currentDepartment.departmentId)
        .map((entry) => ({ departmentId: entry.departmentId, isPrimary: entry.isPrimary === true }));
      remaining.push({ departmentId: pendingDepartmentId, isPrimary: currentDepartment.isPrimary === true });
      await controller.updateMembershipDepartments(member.membershipId, remaining);
      setPendingDepartmentId("");
    }, copy.departmentMoved);
  };

  const removeDepartment = (departmentId: string) => {
    void runSection(async () => {
      const remaining = member.departments
        .filter((entry) => entry.departmentId !== departmentId)
        .map((entry) => ({ departmentId: entry.departmentId, isPrimary: entry.isPrimary === true }));
      if (!remaining.some((entry) => entry.isPrimary) && remaining.length > 0) {
        remaining[0] = { ...remaining[0], isPrimary: true };
      }
      await controller.updateMembershipDepartments(member.membershipId, remaining);
    }, copy.departmentRemoved);
  };

  const grantPosition = () => {
    if (!pendingPositionId || !currentDepartment) return;
    const departmentAssignmentId = member.departmentAssignmentId
      ?? member.departments.find((entry) => entry.departmentId === currentDepartment.departmentId)?.assignmentId;
    if (!departmentAssignmentId) {
      setError(copy.positionNeedsDepartment);
      return;
    }
    void runSection(async () => {
      await controller.createPositionAssignment({
        departmentAssignmentId,
        organizationId,
        positionId: pendingPositionId,
        userId: member.userId,
      });
      setPendingPositionId("");
      await reloadSections();
    }, copy.positionAdded);
  };

  const revokeRole = (roleBindingId: string) => {
    void runSection(async () => {
      await controller.deleteRoleBinding(roleBindingId);
      await reloadSections();
    }, copy.roleUpdated);
  };

  const grantRole = (roleId: string) => {
    void runSection(async () => {
      await controller.createRoleBinding({
        effect: "allow",
        principalId: member.membershipId,
        principalKind: "organization_membership",
        roleId,
        scopeId: organizationId,
        scopeKind: "organization",
      });
      await reloadSections();
    }, copy.roleUpdated);
  };

  const tabs: { id: DrawerSection; label: string; icon: typeof FolderTree }[] = [
    { icon: FolderTree, id: "departments", label: copy.tabDepartments },
    { icon: Briefcase, id: "positions", label: copy.tabPositions },
    { icon: ShieldCheck, id: "roles", label: copy.tabRoles },
  ];
  const grantedRoleIds = new Set(roleBindings.map((binding) => binding.roleId ?? "").filter(Boolean));

  return (
    <Drawer onOpenChange={(next) => { if (!next && !busy) onClose(); }} open={open}>
      <DrawerContent size="md">
        <DrawerHeader>
          <DrawerTitle>{member.displayName || member.username || member.userId}</DrawerTitle>
          <DrawerDescription>{copy.description}</DrawerDescription>
        </DrawerHeader>
        <DrawerBody className="space-y-4">
          <div aria-label={copy.sectionsLabel} className="flex gap-1 border-b border-[var(--sdk-color-border-default)]" role="tablist">
            {tabs.map((tab) => (
              <button
                aria-selected={section === tab.id}
                className={
                  section === tab.id
                    ? "flex items-center gap-1.5 border-b-2 border-[var(--sdk-color-brand-primary)] px-3 py-2 text-sm font-medium text-[var(--sdk-color-brand-primary)]"
                    : "flex items-center gap-1.5 border-b-2 border-transparent px-3 py-2 text-sm text-[var(--sdk-color-text-secondary)]"
                }
                key={tab.id}
                onClick={() => setSection(tab.id)}
                role="tab"
                type="button"
              >
                <tab.icon aria-hidden="true" className="h-3.5 w-3.5" />
                {tab.label}
              </button>
            ))}
          </div>

          {error ? <StatusNotice role="alert" tone="danger">{error}</StatusNotice> : null}
          {notice ? <StatusNotice role="status" tone="success">{notice}</StatusNotice> : null}

          {section === "departments" ? (
            <section aria-label={copy.tabDepartments} className="space-y-3">
              <ul className="space-y-1">
                {member.departments.length === 0 ? (
                  <li className="text-sm text-[var(--sdk-color-text-muted)]">{copy.noDepartments}</li>
                ) : member.departments.map((entry) => (
                  <li
                    className="flex items-center justify-between gap-2 rounded border border-[var(--sdk-color-border-default)] px-3 py-2 text-sm"
                    key={entry.assignmentId || entry.departmentId}
                  >
                    <span className="truncate">{entry.name || entry.departmentId}</span>
                    <span className="flex shrink-0 items-center gap-2">
                      {entry.isPrimary ? (
                        <span className="text-xs font-medium text-[var(--sdk-color-state-warning)]">{copy.primaryBadge}</span>
                      ) : null}
                      {permissions.membershipsUpdate ? (
                        <Button
                          aria-label={`${copy.removeDepartment} ${entry.name ?? ""}`}
                          disabled={busy}
                          onClick={() => removeDepartment(entry.departmentId)}
                          size="sm"
                          type="button"
                          variant="ghost"
                        >
                          <UserMinus className="h-3.5 w-3.5" />
                        </Button>
                      ) : null}
                    </span>
                  </li>
                ))}
              </ul>
              {permissions.membershipsUpdate ? (
                <div className="space-y-2 rounded border border-[var(--sdk-color-border-default)] p-3">
                  <label className="block space-y-1.5 text-sm" htmlFor="member-drawer-department">
                    <span className="font-medium">{copy.addOrMoveLabel}</span>
                    <select
                      className="h-9 w-full rounded-[0.75rem] border border-[var(--sdk-color-border-default)] bg-transparent px-2 text-sm"
                      id="member-drawer-department"
                      onChange={(event) => setPendingDepartmentId(event.target.value)}
                      value={pendingDepartmentId}
                    >
                      <option value="">{copy.pickDepartment}</option>
                      {addable.map((department) => (
                        <option key={department.departmentId} value={department.departmentId}>
                          {department.name}
                        </option>
                      ))}
                    </select>
                  </label>
                  <div className="flex gap-2">
                    <Button disabled={busy || !pendingDepartmentId} onClick={addDepartment} size="sm" type="button" variant="outline">
                      {copy.addDepartment}
                    </Button>
                    <Button
                      disabled={busy || !pendingDepartmentId || !currentDepartment}
                      onClick={moveDepartment}
                      size="sm"
                      type="button"
                      variant="outline"
                    >
                      {copy.moveDepartment}
                    </Button>
                  </div>
                </div>
              ) : null}
            </section>
          ) : null}

          {section === "positions" ? (
            <section aria-label={copy.tabPositions} className="space-y-3">
              {positions.length === 0 ? (
                <p className="text-sm text-[var(--sdk-color-text-muted)]">{copy.noPositions}</p>
              ) : (
                <ul className="space-y-1">
                  {positionAssignments
                    .filter((entry) => member.departments.some((department) => department.assignmentId === entry.departmentAssignmentId))
                    .map((entry) => {
                      const position = positions.find((item) => item.positionId === entry.positionId);
                      return (
                        <li
                          className="flex items-center justify-between rounded border border-[var(--sdk-color-border-default)] px-3 py-2 text-sm"
                          key={entry.assignmentId}
                        >
                          <span className="truncate">{position?.name ?? entry.positionId}</span>
                        </li>
                      );
                    })}
                </ul>
              )}
              {permissions.positionsCreate && currentDepartment ? (
                <div className="space-y-2 rounded border border-[var(--sdk-color-border-default)] p-3">
                  <label className="block space-y-1.5 text-sm" htmlFor="member-drawer-position">
                    <span className="font-medium">{copy.addPositionLabel}</span>
                    <select
                      className="h-9 w-full rounded-[0.75rem] border border-[var(--sdk-color-border-default)] bg-transparent px-2 text-sm"
                      id="member-drawer-position"
                      onChange={(event) => setPendingPositionId(event.target.value)}
                      value={pendingPositionId}
                    >
                      <option value="">{copy.pickPosition}</option>
                      {positions.map((position) => (
                        <option key={position.positionId} value={position.positionId}>
                          {position.name}
                        </option>
                      ))}
                    </select>
                  </label>
                  <Button disabled={busy || !pendingPositionId} onClick={grantPosition} size="sm" type="button" variant="outline">
                    {copy.addPosition}
                  </Button>
                </div>
              ) : null}
            </section>
          ) : null}

          {section === "roles" ? (
            <section aria-label={copy.tabRoles} className="space-y-2">
              {!roleCatalog || roleCatalog.length === 0 ? (
                <p className="text-sm text-[var(--sdk-color-text-muted)]">{copy.noRoles}</p>
              ) : roleCatalog.map((role) => {
                const granted = grantedRoleIds.has(role.roleId);
                const disabled = busy || (granted ? !permissions.rolesDelete : !permissions.rolesCreate);
                const binding = roleBindings.find((entry) => entry.roleId === role.roleId);
                return (
                  <label className="flex items-center gap-2 text-sm" key={role.roleId}>
                    <Checkbox
                      checked={granted}
                      disabled={disabled}
                      onCheckedChange={() => {
                        if (granted && binding) revokeRole(binding.id);
                        else if (!granted) grantRole(role.roleId);
                      }}
                    />
                    <span className="truncate">{role.code}</span>
                  </label>
                );
              })}
            </section>
          ) : null}
        </DrawerBody>
        <DrawerFooter>
          <Button disabled={busy} onClick={onClose} type="button" variant="secondary">
            {messages.common.close}
          </Button>
        </DrawerFooter>
      </DrawerContent>
    </Drawer>
  );
}

/** The department the drawer was opened from, used as the "move out of" source. */
function drawerDepartmentId(member: SdkworkIamDepartmentMember): string {
  return member.departments.find((entry) => entry.isPrimary)?.departmentId
    ?? member.departments[0]?.departmentId
    ?? "";
}
