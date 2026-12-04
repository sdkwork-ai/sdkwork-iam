import { useEffect, useMemo, useState, type FormEvent } from "react";
import { ArrowLeft, GitBranch, Pencil, Plus, RefreshCw, Search, Star, Trash2, UserPlus } from "lucide-react";
import {
  CatalogPagination,
  SdkworkIamUserPickerDialog,
  type SdkworkIamUserPickerCopy,
  type SdkworkIamUserPickerCreateDraft,
  type SdkworkIamUserPickerQuery,
  type SdkworkIamUserPickerUser,
} from "@sdkwork/iam-pc-admin-core";
import {
  Button,
  ConfirmDialog,
  DataTable,
  type DataTableColumn,
  Drawer,
  DrawerBody,
  DrawerContent,
  DrawerDescription,
  DrawerFooter,
  DrawerHeader,
  DrawerTitle,
  IconButton,
  Input,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  StatusBadge,
  StatusNotice,
  Tree,
  type TreeNodeData,
} from "@sdkwork/ui-pc-react";

import { useSdkworkIamOrganizationAdminMessages } from "../i18n";
import { SdkworkIamDepartmentForm } from "../department/DepartmentForm";
import type {
  SdkworkIamDepartment,
  SdkworkIamDepartmentDraft,
  SdkworkIamDepartmentMember,
  SdkworkIamDepartmentNode,
  SdkworkIamOrganization,
  SdkworkIamOrganizationMembership,
  SdkworkIamOrganizationStructureWorkspaceProps,
} from "../types/organization-admin-types";

type DepartmentDrawerMode = "create" | "edit";

/**
 * Settled outcome of one structure read.
 *
 * The page composes three independent reads (the organization header, the
 * department directory, and the organization roster used by the assignment
 * drawer). Each one is settled separately so a single rejected read degrades
 * its own region instead of replacing the whole workspace with an error.
 */
type StructureLoadResult<T> =
  | { readonly ok: true; readonly value: T }
  | { readonly ok: false; readonly error: unknown };

function settleStructureRead<T>(read: Promise<T>): Promise<StructureLoadResult<T>> {
  return read.then(
    (value): StructureLoadResult<T> => ({ ok: true, value }),
    (error: unknown): StructureLoadResult<T> => ({ ok: false, error }),
  );
}

export function SdkworkIamOrganizationStructureWorkspace({
  controller,
  onBack,
  organizationId,
  permissions = {
    assignments: { create: true, read: true, update: true },
    departments: { create: true, delete: true, update: true },
    memberships: { create: true, read: true },
    users: { create: true },
  },
}: SdkworkIamOrganizationStructureWorkspaceProps) {
  const messages = useSdkworkIamOrganizationAdminMessages();
  const [organization, setOrganization] = useState<SdkworkIamOrganization>();
  const [departments, setDepartments] = useState<readonly SdkworkIamDepartment[]>([]);
  const [departmentTree, setDepartmentTree] = useState<readonly SdkworkIamDepartmentNode[]>([]);
  const [selectedDepartmentId, setSelectedDepartmentId] = useState<string>();
  const [departmentMembers, setDepartmentMembers] = useState<readonly SdkworkIamDepartmentMember[]>([]);
  const [organizationMembers, setOrganizationMembers] = useState<readonly SdkworkIamOrganizationMembership[]>([]);
  const [departmentDraft, setDepartmentDraft] = useState<SdkworkIamDepartmentDraft>(() => emptyDepartmentDraft(organizationId));
  const [departmentDrawerMode, setDepartmentDrawerMode] = useState<DepartmentDrawerMode>();
  const [editingDepartment, setEditingDepartment] = useState<SdkworkIamDepartment>();
  const [deleteDepartmentTarget, setDeleteDepartmentTarget] = useState<SdkworkIamDepartment>();
  const [memberPickerOpen, setMemberPickerOpen] = useState(false);
  const [memberSearchQuery, setMemberSearchQuery] = useState("");
  const [assignmentPage, setAssignmentPage] = useState(1);
  const [assignmentPageSize, setAssignmentPageSize] = useState(20);
  const [assignmentPageInfo, setAssignmentPageInfo] = useState(controller.getState().departmentMemberListPageInfo);
  const [loading, setLoading] = useState(true);
  const [memberLoading, setMemberLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const [notice, setNotice] = useState<string>();
  // Bumped by the header reload action; the load effect owns the actual reads.
  const [reloadToken, setReloadToken] = useState(0);

  const selectedDepartment = useMemo(
    () => departments.find((department) => department.departmentId === selectedDepartmentId),
    [departments, selectedDepartmentId],
  );
  const departmentById = useMemo(
    () => new Map(departments.map((department) => [department.departmentId, department])),
    [departments],
  );
  const treeData = useMemo(() => toTreeData(departmentTree), [departmentTree]);
  const assignedMembershipIds = useMemo(
    () => new Set(
      departmentMembers
        .map((member) => member.membershipId)
        .filter((membershipId): membershipId is string => Boolean(membershipId)),
    ),
    [departmentMembers],
  );

  const syncTree = (items: readonly SdkworkIamDepartment[]) => {
    // A rejected organization read must not take the department tree with it, so
    // the controller's projection is only consulted when it is actually a tree.
    const stateTree = controller.getState().departmentTree;
    setDepartmentTree(stateTree && stateTree.length > 0 ? stateTree : controller.buildDepartmentTree(items));
  };

  const refreshDepartments = async () => {
    const items = await controller.listDepartments(organizationId);
    setDepartments(items);
    syncTree(items);
    setSelectedDepartmentId((current) => current && items.some((item) => item.departmentId === current)
      ? current
      : controller.getState().departmentTree[0]?.departmentId ?? items[0]?.departmentId);
    return items;
  };

  /**
   * One server page of the selected department's members.
   *
   * `departmentId` reaches the server as the roster's `department_id` filter, so
   * the table is the department's member list instead of a page of the whole
   * tenant's department assignments. `includeDescendants` mirrors the contract
   * default: a parent department includes the members of its descendants.
   */
  const refreshAssignments = async (departmentId: string, query = memberSearchQuery.trim(), nextPage = assignmentPage, nextPageSize = assignmentPageSize) => {
    const params: Record<string, unknown> = { page: nextPage, page_size: nextPageSize };
    if (query) params.q = query;
    const items = await controller.listDepartmentMembers(organizationId, departmentId, params);
    setDepartmentMembers(items);
    setAssignmentPageInfo(controller.getState().departmentMemberListPageInfo);
    return items;
  };

  /**
   * One server page of organization members for the member picker.
   *
   * A department assignment persists `organizationMembershipId`, so the picker
   * selects membership identities (not bare user ids) and stays paged: a large
   * tenant is browsed and searched server-side instead of being truncated to
   * the first page the page happens to have loaded.
   */
  const loadMemberPickerUsers = async ({ page, pageSize, q }: SdkworkIamUserPickerQuery) => {
    const items = await controller.listMemberships(organizationId, {
      page,
      page_size: pageSize,
      ...(q ? { q } : {}),
    });
    setOrganizationMembers(items);
    return {
      items: items.map(toUserPickerUser),
      pageInfo: controller.getState().membershipListPageInfo,
    };
  };

  /**
   * Adds every picked member to the selected department.
   *
   * Each member is one `department_assignments.create` call (the API persists a
   * single assignment), so a partial failure reports the server error and
   * re-reads the list instead of hiding the members that did land.
   */
  const addPickedDepartmentMembers = async (users: readonly SdkworkIamUserPickerUser[]) => {
    if (!selectedDepartment || users.length === 0) {
      return;
    }
    const departmentId = selectedDepartment.departmentId;
    setBusy(true);
    setError(undefined);
    setNotice(undefined);
    try {
      for (const user of users) {
        await controller.createDepartmentAssignment({
          departmentId,
          organizationMembershipId: user.id,
          // The backend binds the assignment to the membership *and* the person
          // it belongs to; the picker row already carries both identities.
          userId: user.userId,
        });
      }
      await refreshAssignments(departmentId, "", 1, assignmentPageSize);
      setNotice(template(messages.structure.notices.membersAddedTemplate, { count: String(users.length) }));
    } catch (actionError) {
      await refreshAssignments(departmentId, "", 1, assignmentPageSize).catch(() => undefined);
      setError(toErrorMessage(actionError, messages.structure.notices.operationError));
    } finally {
      setBusy(false);
    }
  };

  /**
   * "Add a person" inside the member picker: the account and its organization
   * membership are created by the controller, and the resolved membership is
   * handed back as the picked row so the operator can assign it right away.
   */
  const createMemberCandidate = async (draft: SdkworkIamUserPickerCreateDraft) => {
    const membership = await controller.createMemberCandidate(organizationId, draft);
    setOrganizationMembers((current) => [
      ...current.filter((item) => item.id !== membership.id),
      membership,
    ]);
    return toUserPickerUser(membership);
  };

  useEffect(() => {
    let active = true;
    setLoading(true);
    setError(undefined);
    // A reload re-reads the department directory; the previous department's
    // members must not survive it under a possibly different selection.
    setDepartmentMembers([]);
    void (async () => {
      const [organizationRead, departmentsRead, membersRead] = await Promise.all([
        settleStructureRead(controller.selectOrganization(organizationId)),
        settleStructureRead(controller.listDepartments(organizationId)),
        settleStructureRead(
          permissions.memberships.read
            ? controller.listMemberships(organizationId)
            : Promise.resolve<readonly SdkworkIamOrganizationMembership[]>([]),
        ),
      ]);
      if (!active) return;

      const resolvedDepartments: readonly SdkworkIamDepartment[] = departmentsRead.ok ? departmentsRead.value : [];
      setOrganization(organizationRead.ok ? organizationRead.value : undefined);
      setDepartments(resolvedDepartments);
      setOrganizationMembers(membersRead.ok ? membersRead.value : []);
      syncTree(resolvedDepartments);

      const firstDepartmentId = controller.getState().departmentTree[0]?.departmentId ?? resolvedDepartments[0]?.departmentId;
      setSelectedDepartmentId(firstDepartmentId);

      // The department directory is the page's primary data, so its failure is
      // reported first; the organization header and the roster only degrade
      // their own region.
      const failedRead = [departmentsRead, organizationRead, membersRead].find((read) => !read.ok);
      if (failedRead && !failedRead.ok) {
        setError(toErrorMessage(failedRead.error, messages.structure.notices.loadError));
      }

      if (firstDepartmentId && permissions.assignments.read) {
        setMemberLoading(true);
        await refreshAssignments(firstDepartmentId, "", 1, assignmentPageSize)
          .catch((loadError) => {
            if (active) setError(toErrorMessage(loadError, messages.structure.notices.loadError));
          })
          .finally(() => {
            if (active) setMemberLoading(false);
          });
      }
    })().finally(() => {
      if (active) setLoading(false);
    });
    return () => {
      active = false;
    };
  }, [controller, organizationId, reloadToken]);

  const runAction = async (action: () => Promise<void>, successMessage: string) => {
    setBusy(true);
    setError(undefined);
    setNotice(undefined);
    try {
      await action();
      setNotice(successMessage);
    } catch (actionError) {
      setError(toErrorMessage(actionError, messages.structure.notices.operationError));
    } finally {
      setBusy(false);
    }
  };

  const selectDepartment = (departmentId: string) => {
    setSelectedDepartmentId(departmentId);
    setMemberSearchQuery("");
    setAssignmentPage(1);
    // Clear the previous department's rows immediately so a slow read can never
    // leave another department's members on screen under the new title.
    setDepartmentMembers([]);
    if (!permissions.assignments.read) return;
    setMemberLoading(true);
    setError(undefined);
    void refreshAssignments(departmentId, "", 1, assignmentPageSize)
      .catch((loadError) => setError(toErrorMessage(loadError, messages.structure.notices.loadError)))
      .finally(() => setMemberLoading(false));
  };

  const openCreateDepartment = (parentDepartmentId = "") => {
    setEditingDepartment(undefined);
    setDepartmentDraft({ name: "", organizationId, parentDepartmentId });
    setDepartmentDrawerMode("create");
  };

  const openEditDepartment = (department: SdkworkIamDepartment) => {
    setEditingDepartment(department);
    setDepartmentDraft({
      code: department.code ?? "",
      name: department.name,
      organizationId,
      parentDepartmentId: department.parentDepartmentId ?? "",
      status: department.status ?? "",
    });
    setDepartmentDrawerMode("edit");
  };

  const submitMemberSearch = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!selectedDepartmentId) return;
    setAssignmentPage(1);
    setMemberLoading(true);
    setError(undefined);
    void refreshAssignments(selectedDepartmentId, undefined, 1, assignmentPageSize)
      .catch((loadError) => setError(toErrorMessage(loadError, messages.structure.notices.loadError)))
      .finally(() => setMemberLoading(false));
  };

  const changeAssignmentPage = (nextPage: number) => {
    if (!selectedDepartmentId) return;
    setAssignmentPage(nextPage);
    setMemberLoading(true);
    setError(undefined);
    void refreshAssignments(selectedDepartmentId, undefined, nextPage)
      .catch((loadError) => setError(toErrorMessage(loadError, messages.structure.notices.loadError)))
      .finally(() => setMemberLoading(false));
  };

  const changeAssignmentPageSize = (nextPageSize: number) => {
    if (!selectedDepartmentId) return;
    setAssignmentPageSize(nextPageSize);
    setAssignmentPage(1);
    setMemberLoading(true);
    setError(undefined);
    void refreshAssignments(selectedDepartmentId, undefined, 1, nextPageSize)
      .catch((loadError) => setError(toErrorMessage(loadError, messages.structure.notices.loadError)))
      .finally(() => setMemberLoading(false));
  };

  const memberColumns = useMemo<DataTableColumn<SdkworkIamDepartmentMember>[]>(() => [
    {
      id: "member",
      header: messages.structure.members.member,
      cell: (member) => (
        <span className="block min-w-[7rem]">
          <span className="block whitespace-nowrap">{member.displayName || member.username || member.userId}</span>
          <code className="mt-1 block whitespace-nowrap text-xs text-[var(--sdk-color-text-muted)] sm:hidden">{member.userId}</code>
        </span>
      ),
      cellProps: { className: "whitespace-nowrap" },
    },
    { id: "userId", header: messages.structure.members.userId, headerProps: { className: "hidden sm:table-cell" }, cell: (member) => <code className="whitespace-nowrap text-xs">{member.userId}</code>, cellProps: { className: "hidden whitespace-nowrap sm:table-cell" } },
    { id: "position", header: messages.structure.members.position, headerProps: { className: "hidden md:table-cell" }, cell: (member) => member.positionName || "-", cellProps: { className: "hidden whitespace-nowrap md:table-cell" } },
    { id: "primary", header: messages.structure.members.primary, cell: (member) => member.isPrimary ? <Star className="h-4 w-4 fill-current text-[var(--sdk-color-state-warning)]" /> : "-", cellProps: { className: "whitespace-nowrap" } },
    { id: "status", header: messages.structure.members.status, headerProps: { className: "hidden sm:table-cell" }, cell: (member) => member.status ? <StatusBadge label={statusLabel(messages.structure.members.statuses, member.status)} status={member.status} /> : "-", cellProps: { className: "hidden whitespace-nowrap sm:table-cell" } },
  ], [messages]);

  // The picker renders in-dialog create only when the operator may both create
  // the account and join it to the organization; without either grant the
  // action would fail after the dialog collected the data.
  const canCreateMember = permissions.memberships.create === true && permissions.users?.create === true;

  const memberPickerCopy: SdkworkIamUserPickerCopy = useMemo(() => {
    const picker = messages.structure.members.picker;
    return {
      alreadySelected: picker.alreadySelected,
      cancel: messages.common.cancel,
      clear: picker.clear,
      confirm: picker.confirm,
      confirmCount: picker.confirmCount,
      create: picker.create,
      createCancel: messages.common.cancel,
      createDescription: picker.createDescription,
      createEmail: picker.createEmail,
      createFailed: picker.createFailed,
      createName: picker.createName,
      createNameRequired: picker.createNameRequired,
      createPassword: picker.createPassword,
      createPasswordConfirm: picker.createPasswordConfirm,
      createPasswordHint: picker.createPasswordHint,
      createPhone: picker.createPhone,
      createSubmit: messages.common.create,
      createTitle: picker.createTitle,
      createUsername: picker.createUsername,
      createUsernameRequired: picker.createUsernameRequired,
      description: template(picker.descriptionTemplate, {
        name: selectedDepartment?.name ?? organization?.name ?? organizationId,
      }),
      emptyDescription: picker.emptyDescription,
      emptyTitle: picker.emptyTitle,
      errorTitle: picker.errorTitle,
      loadingLabel: picker.loadingLabel,
      loginCapabilityRequired: picker.loginCapabilityRequired,
      noSearchResultsDescription: picker.noSearchResultsDescription,
      noSearchResultsTitle: picker.noSearchResultsTitle,
      noneSelected: picker.noneSelected,
      passwordMismatch: picker.passwordMismatch,
      passwordOutOfRange: picker.passwordOutOfRange,
      pagination: {
        next: messages.pagination.next,
        pageSize: messages.pagination.pageSize,
        previous: messages.pagination.previous,
        total: messages.pagination.total,
      },
      requiredHint: picker.requiredHint,
      resultsSummary: picker.resultsSummary,
      searchAction: picker.searchAction,
      searchLabel: picker.searchLabel,
      searchPlaceholder: picker.searchPlaceholder,
      searchReset: picker.searchReset,
      selectedSummary: picker.selectedSummary,
      title: picker.title,
    };
  }, [messages, organization, organizationId, selectedDepartment]);

  return (
    <div className="flex h-full min-h-0 flex-col gap-3">
      {/*
       * Page header. The back action is a flex item of a row, so it keeps its
       * intrinsic width and sits at the top-left corner of the content area
       * instead of stretching across the column and centring its label.
       */}
      <header className="flex flex-wrap items-start justify-between gap-2">
        <div className="flex min-w-0 items-start gap-1">
          {onBack ? (
            <Button
              className="shrink-0 self-start"
              onClick={onBack}
              size="sm"
              type="button"
              variant="ghost"
            >
              <ArrowLeft className="h-4 w-4" />
              {messages.structure.back}
            </Button>
          ) : null}
          <div className="min-w-0 pt-1.5">
            <h1 className="truncate text-base font-semibold text-[var(--sdk-color-text-primary)]">
              {organization?.name ?? messages.structure.pageTitleFallback}
            </h1>
            <p className="flex min-w-0 items-baseline gap-1.5 text-xs text-[var(--sdk-color-text-muted)]">
              <span className="shrink-0">{messages.structure.organizationIdLabel}</span>
              <code className="truncate font-mono text-[var(--sdk-color-text-secondary)]">{organizationId}</code>
            </p>
          </div>
        </div>
        <IconButton
          aria-label={messages.structure.refresh}
          disabled={loading}
          onClick={() => setReloadToken((token) => token + 1)}
          title={messages.structure.refresh}
          variant="ghost"
        >
          <RefreshCw className={loading ? "h-4 w-4 animate-spin" : "h-4 w-4"} />
        </IconButton>
      </header>

      <div className="flex min-h-0 flex-1 flex-col gap-3">
        {error ? <StatusNotice tone="danger">{error}</StatusNotice> : null}
        {notice ? <StatusNotice tone="success">{notice}</StatusNotice> : null}

        <div className="grid min-h-0 flex-1 overflow-hidden border-y border-[var(--sdk-color-border-subtle)] lg:grid-cols-[20rem_minmax(0,1fr)]">
          {/*
           * The department tree is a full-height column, not a block that grows
           * with its node count: the panel is a flex column whose header keeps
           * its intrinsic height and whose tree body absorbs the remaining
           * space, so a shallow tree leaves no dead area below it and a deep one
           * scrolls inside the panel instead of pushing the page taller.
           */}
          <aside className="flex min-h-0 flex-col border-b border-[var(--sdk-color-border-subtle)] py-4 lg:border-b-0 lg:border-r lg:pr-4">
            <div className="mb-3 flex shrink-0 items-center justify-between gap-3">
              <div className="flex min-w-0 items-center gap-2">
                <GitBranch className="h-4 w-4 shrink-0 text-[var(--sdk-color-text-secondary)]" />
                <h2 className="truncate text-sm font-semibold text-[var(--sdk-color-text-primary)]">{messages.structure.tree.title}</h2>
              </div>
              {permissions.departments.create ? (
                <IconButton aria-label={messages.structure.tree.createRoot} onClick={() => openCreateDepartment()} title={messages.structure.tree.createRoot} variant="ghost">
                  <Plus className="h-4 w-4" />
                </IconButton>
              ) : null}
            </div>
            <Tree
              className="min-h-0 flex-1 overflow-y-auto"
              key={departments.map((department) => department.departmentId).join(":")}
              data={treeData}
              defaultExpandedIds={departments.map((department) => department.departmentId)}
              emptyDescription={messages.structure.tree.emptyDescription}
              emptyTitle={messages.structure.tree.emptyTitle}
              onSelectedIdChange={selectDepartment}
              renderActions={(item) => {
                const department = departmentById.get(item.id);
                if (!department) return null;
                return (
                  /*
                   * Row actions are revealed on hover or keyboard focus rather
                   * than always painted. A tree of dozens of departments with
                   * three icon buttons per row reads as a wall of controls and
                   * buries the department names.
                   *
                   * `focus-within` is not optional: hiding the buttons with
                   * `opacity-0` leaves them focusable, so tabbing to one would
                   * otherwise move focus to an invisible control. Making the
                   * group visible on focus-within keeps keyboard navigation
                   * honest, and `pointer-events-none` while hidden stops an
                   * invisible target from swallowing a click meant for the row.
                   */
                  <span
                    className="pointer-events-none flex items-center gap-1 opacity-0 transition-opacity duration-150 group-hover:pointer-events-auto group-hover:opacity-100 focus-within:pointer-events-auto focus-within:opacity-100 motion-reduce:transition-none"
                    data-sdkwork-department-actions=""
                    onClick={(event) => event.stopPropagation()}
                  >
                    {permissions.departments.create ? <IconButton aria-label={messages.structure.tree.addChild} onClick={() => openCreateDepartment(department.departmentId)} title={messages.structure.tree.addChild} variant="ghost"><Plus className="h-3.5 w-3.5" /></IconButton> : null}
                    {permissions.departments.update ? <IconButton aria-label={messages.structure.tree.edit} onClick={() => openEditDepartment(department)} title={messages.structure.tree.edit} variant="ghost"><Pencil className="h-3.5 w-3.5" /></IconButton> : null}
                    {permissions.departments.delete ? <IconButton aria-label={messages.structure.tree.delete} onClick={() => setDeleteDepartmentTarget(department)} title={messages.structure.tree.delete} variant="ghost"><Trash2 className="h-3.5 w-3.5 text-[var(--sdk-color-state-danger)]" /></IconButton> : null}
                  </span>
                );
              }}
              selectedId={selectedDepartmentId ?? null}
            />
          </aside>

          <main className="flex min-h-0 min-w-0 flex-1 flex-col py-4 lg:pl-5">
            {selectedDepartment ? (
              <>
                <div className="flex min-w-0 flex-wrap items-center justify-between gap-2">
                  <form className="flex min-w-0 items-center gap-2" onSubmit={submitMemberSearch} role="search">
                    <Input
                      aria-label={messages.structure.members.searchLabel}
                      className="w-64 shrink-0"
                      onChange={(event) => setMemberSearchQuery(event.target.value)}
                      placeholder={messages.structure.members.searchPlaceholder}
                      value={memberSearchQuery}
                    />
                    <Button disabled={memberLoading} type="submit" variant="outline">
                      <Search className="h-4 w-4" />
                      {messages.structure.members.searchAction}
                    </Button>
                  </form>
                  {permissions.assignments.create && permissions.memberships.read ? (
                    <Button onClick={() => setMemberPickerOpen(true)} type="button">
                      <UserPlus className="h-4 w-4" />
                      {messages.structure.members.add}
                    </Button>
                  ) : null}
                </div>
                <DataTable
                  className="min-h-0 flex-1"
                  columns={memberColumns}
                  emptyDescription={messages.structure.members.emptyDescription}
                  emptyTitle={messages.structure.members.emptyTitle}
                  footer={<CatalogPagination busy={busy} copy={{ next: messages.pagination.next, pageSize: messages.pagination.pageSize, previous: messages.pagination.previous, total: messages.pagination.total }} onPageChange={changeAssignmentPage} onPageSizeChange={changeAssignmentPageSize} pageInfo={assignmentPageInfo} />}
                  getRowId={(member) => member.membershipId}
                  loading={loading || memberLoading}
                  rowActionsLabel={messages.structure.members.actions}
                  rowActions={permissions.assignments.update ? (member) => {
                    // The row is a membership with several department
                    // assignments; "set as primary" targets the assignment in
                    // *this* department, never the member's first department.
                    const assignmentId = selectedDepartmentAssignmentId(member, selectedDepartment.departmentId);
                    return assignmentId ? (
                    <Button disabled={member.isPrimary} onClick={() => void runAction(async () => {
                      await controller.updateDepartmentAssignment(assignmentId, { isPrimary: true });
                      await refreshAssignments(selectedDepartment.departmentId);
                    }, messages.structure.notices.assignmentUpdated)} size="sm" type="button" variant="outline">
                      <Star className="h-3.5 w-3.5" />
                      {messages.structure.members.setPrimary}
                    </Button>
                    ) : null;
                  } : undefined}
                  rows={[...departmentMembers]}
                  slotProps={{
                    surface: { className: "flex min-h-0 flex-1 flex-col" },
                    viewport: { className: "min-h-0 flex-1" },
                    footer: { className: "shrink-0" },
                  }}
                  stickyHeader
                  title={selectedDepartment.name}
                />
              </>
            ) : (
              <div className="flex min-h-64 flex-1 flex-col items-center justify-center gap-2 px-6 text-center">
                <p className="max-w-sm text-sm text-[var(--sdk-color-text-muted)]">
                  {messages.structure.selectDepartmentHint}
                </p>
                {departments.length === 0 && permissions.departments.create ? (
                  <Button onClick={() => openCreateDepartment()} size="sm" type="button">
                    <Plus className="h-4 w-4" />
                    {messages.structure.tree.createRoot}
                  </Button>
                ) : null}
              </div>
            )}
          </main>
        </div>
      </div>

      <DepartmentDrawer
        busy={busy}
        departments={departments}
        draft={departmentDraft}
        mode={departmentDrawerMode}
        editingDepartment={editingDepartment}
        onDraftChange={setDepartmentDraft}
        onOpenChange={(open) => { if (!open) setDepartmentDrawerMode(undefined); }}
        onSubmit={() => void runAction(async () => {
          if (departmentDrawerMode === "edit" && editingDepartment) {
            await controller.updateDepartment(editingDepartment.departmentId, departmentDraft);
          } else {
            const created = await controller.createDepartment(departmentDraft);
            setSelectedDepartmentId(created.departmentId);
          }
          await refreshDepartments();
          setDepartmentDrawerMode(undefined);
        }, departmentDrawerMode === "edit" ? messages.structure.notices.departmentUpdated : messages.structure.notices.departmentCreated)}
      />

      <SdkworkIamUserPickerDialog
        confirmLoading={busy}
        copy={memberPickerCopy}
        createUser={canCreateMember ? createMemberCandidate : undefined}
        defaultSelectedUsers={[]}
        disabledUserIds={[...assignedMembershipIds]}
        loadUsers={loadMemberPickerUsers}
        onConfirm={(users) => void addPickedDepartmentMembers(users)}
        onOpenChange={setMemberPickerOpen}
        open={memberPickerOpen}
        pageSize={20}
        selectionMode="multiple"
      />

      <ConfirmDialog closeOnConfirm={false} confirmLabel={messages.structure.tree.delete} confirmLoading={busy} description={deleteDepartmentTarget ? template(messages.structure.tree.deleteDescriptionTemplate, { name: deleteDepartmentTarget.name }) : undefined} onConfirm={() => {
        if (!deleteDepartmentTarget) return;
        void runAction(async () => {
          await controller.deleteDepartment(deleteDepartmentTarget.departmentId);
          const remainingDepartments = await refreshDepartments();
          const nextDepartmentId = controller.getState().departmentTree[0]?.departmentId ?? remainingDepartments[0]?.departmentId;
          setDepartmentMembers([]);
          if (nextDepartmentId && permissions.assignments.read) {
            setSelectedDepartmentId(nextDepartmentId);
            await refreshAssignments(nextDepartmentId, "");
          }
          setDeleteDepartmentTarget(undefined);
        }, messages.structure.notices.departmentDeleted);
      }} onOpenChange={(open) => { if (!open && !busy) setDeleteDepartmentTarget(undefined); }} open={Boolean(deleteDepartmentTarget)} title={messages.structure.tree.deleteTitle} tone="danger" />
    </div>
  );
}

function DepartmentDrawer({ busy, departments, draft, editingDepartment, mode, onDraftChange, onOpenChange, onSubmit }: {
  busy: boolean;
  departments: readonly SdkworkIamDepartment[];
  draft: SdkworkIamDepartmentDraft;
  editingDepartment?: SdkworkIamDepartment;
  mode?: DepartmentDrawerMode;
  onDraftChange: (draft: SdkworkIamDepartmentDraft) => void;
  onOpenChange: (open: boolean) => void;
  onSubmit: () => void;
}) {
  const messages = useSdkworkIamOrganizationAdminMessages();
  const editing = mode === "edit";
  const createMode = mode === "create";
  // A field only reports its required violation once the operator has left it
  // or pressed the submit button, so a pristine drawer never opens in red.
  const [submitAttempted, setSubmitAttempted] = useState(false);
  const [formInvalid, setFormInvalid] = useState(false);

  useEffect(() => {
    if (!mode) {
      return;
    }
    setSubmitAttempted(false);
    setFormInvalid(false);
  }, [mode]);

  /*
   * The shared form owns field validation (it mirrors what
   * `POST /backend/v3/api/iam/departments` requires) and the ancestor
   * breadcrumb. The drawer contributes only what is genuinely its own: the
   * parent selector, the edit-only status field, and the drawer chrome.
   */
  const submit = () => {
    setSubmitAttempted(true);
    if (formInvalid) {
      return;
    }
    onSubmit();
  };

  return (
    <Drawer onOpenChange={onOpenChange} open={Boolean(mode)}>
      <DrawerContent size="md">
        <DrawerHeader><DrawerTitle>{editing ? messages.structure.departmentDrawer.editTitle : messages.structure.departmentDrawer.createTitle}</DrawerTitle><DrawerDescription>{editing ? messages.structure.departmentDrawer.editDescription : messages.structure.departmentDrawer.createDescription}</DrawerDescription></DrawerHeader>
        <DrawerBody className="space-y-4">
          <SdkworkIamDepartmentForm
            copy={{
              codeHint: editing ? messages.structure.departmentDrawer.codeHint : undefined,
              codeInvalid: messages.structure.departmentDrawer.codeInvalid,
              codeLabel: messages.structure.departmentDrawer.code,
              codeRequired: messages.structure.departmentDrawer.codeRequired,
              nameLabel: messages.structure.departmentDrawer.name,
              nameRequired: messages.structure.departmentDrawer.nameRequired,
              pathAriaLabel: messages.structure.departmentDrawer.pathLabel,
              pathRootLabel: messages.structure.departmentDrawer.pathRoot,
            }}
            departments={departments}
            draft={draft}
            editingDepartment={editingDepartment}
            mode={editing ? "edit" : "create"}
            onDraftChange={onDraftChange}
            onValidationChange={(error) => setFormInvalid(Boolean(error))}
            submitAttempted={submitAttempted}
          >
            <Field
              hint={createMode ? messages.structure.departmentDrawer.parentHint : undefined}
              label={messages.structure.departmentDrawer.parent}
              onChange={(parentDepartmentId) => onDraftChange({ ...draft, parentDepartmentId })}
              value={draft.parentDepartmentId ?? ""}
            />
          </SdkworkIamDepartmentForm>
          {editing ? <StatusSelectField label={messages.structure.departmentDrawer.status} onChange={(status) => onDraftChange({ ...draft, status })} statuses={messages.departments.statuses} value={draft.status ?? ""} /> : null}
        </DrawerBody>
        <DrawerFooter>
          <Button disabled={busy} onClick={() => onOpenChange(false)} type="button" variant="secondary">{messages.common.cancel}</Button>
          {/*
           * The submit button stays enabled while required fields are empty:
           * a disabled button is not focusable and cannot explain why the form
           * will not go through, so the click runs the validation and each
           * missing field reports itself.
           */}
          <Button disabled={busy} loading={busy} onClick={submit} type="button">{editing ? messages.common.save : messages.common.create}</Button>
        </DrawerFooter>
      </DrawerContent>
    </Drawer>
  );
}

function Field({ disabled, error, hint, label, onBlur, onChange, required, value }: {
  disabled?: boolean;
  error?: string;
  hint?: string;
  label: string;
  onBlur?: () => void;
  onChange: (value: string) => void;
  required?: boolean;
  value: string;
}) {
  return (
    <label className="block space-y-1.5 text-sm">
      <span className="flex items-center gap-1 font-medium text-[var(--sdk-color-text-primary)]">
        {label}
        {required ? <span aria-hidden="true" className="text-[var(--sdk-color-state-danger)]">*</span> : null}
      </span>
      <Input
        aria-invalid={error ? true : undefined}
        aria-required={required ? true : undefined}
        disabled={disabled}
        onBlur={onBlur}
        onChange={(event) => onChange(event.target.value)}
        value={value}
      />
      {error
        ? <span className="block text-xs text-[var(--sdk-color-state-danger)]" role="alert">{error}</span>
        : hint ? <span className="block text-xs text-[var(--sdk-color-text-muted)]">{hint}</span> : null}
    </label>
  );
}

function StatusSelectField({ label, onChange, statuses, value }: { label: string; onChange: (value: string) => void; statuses: { active: string; disabled: string; unknown: string }; value: string }) {
  const normalized = value.trim().toLowerCase();
  const options = [
    ["active", statuses.active],
    ["disabled", statuses.disabled],
  ] as const;
  const currentUnknown = options.some(([optionValue]) => optionValue === normalized) ? undefined : value;
  return (
    <label className="block space-y-1.5 text-sm">
      <span className="font-medium text-[var(--sdk-color-text-primary)]">{label}</span>
      <Select onValueChange={onChange} value={value}>
        <SelectTrigger><SelectValue /></SelectTrigger>
        <SelectContent>
          {options.map(([optionValue, optionLabel]) => <SelectItem key={optionValue} value={optionValue}>{optionLabel}</SelectItem>)}
          {currentUnknown ? <SelectItem key={currentUnknown} value={currentUnknown}>{statusLabel(statuses, currentUnknown)}</SelectItem> : null}
        </SelectContent>
      </Select>
    </label>
  );
}

function statusLabel(statuses: { active: string; disabled: string; unknown: string }, value: string) {
  const normalized = value.trim().toLowerCase();
  return statuses[normalized as keyof typeof statuses] ?? statuses.unknown;
}

function emptyDepartmentDraft(organizationId: string): SdkworkIamDepartmentDraft {
  return { name: "", organizationId, parentDepartmentId: "" };
}

/**
 * Projects an organization member onto a picker row.
 *
 * The row identity is the membership id because that is what
 * `department_assignments.create` persists; the person identity stays visible
 * in the row's secondary line.
 */
function toUserPickerUser(membership: SdkworkIamOrganizationMembership): SdkworkIamUserPickerUser {
  const id = membership.membershipId ?? membership.id;
  return {
    id,
    displayName: membership.displayName || membership.username || membership.email || membership.userId,
    ...(membership.email ? { email: membership.email } : {}),
    ...(membership.status ? { status: membership.status } : {}),
    userId: membership.userId,
    ...(membership.username ? { username: membership.username } : {}),
  };
}

function toTreeData(nodes: readonly SdkworkIamDepartmentNode[]): TreeNodeData[] {
  return nodes.map((node) => ({ id: node.departmentId, label: node.name, description: node.code, children: toTreeData(node.children) }));
}

/**
 * The member's assignment id inside one department.
 *
 * A roster request that includes descendants also returns members of child
 * departments. The row action must edit the assignment of the department the
 * operator is looking at; when the member is only present through a descendant,
 * their own row belongs to that descendant and the action stays unavailable
 * rather than silently re-primarying an unseen department.
 */
function selectedDepartmentAssignmentId(
  member: SdkworkIamDepartmentMember,
  departmentId: string,
): string | undefined {
  return member.departments.find((department) => department.departmentId === departmentId)?.assignmentId;
}

function template(value: string, replacements: Record<string, string>) {
  return Object.entries(replacements).reduce((result, [key, replacement]) => result.replace(`{${key}}`, replacement), value);
}

function toErrorMessage(error: unknown, fallback: string) {
  return error instanceof Error ? error.message : fallback;
}
