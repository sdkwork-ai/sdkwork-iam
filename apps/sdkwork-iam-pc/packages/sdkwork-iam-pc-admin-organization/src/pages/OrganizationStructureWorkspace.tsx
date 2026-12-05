import { useCallback, useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { ArrowLeft, GitBranch, MoreHorizontal, Pencil, Plus, RefreshCw, Search, Settings2, Star, Trash2, UserMinus, UserPlus } from "lucide-react";
import {
  CatalogPagination,
  SdkworkIamUserPickerDialog,
  type SdkworkIamUserPickerCopy,
  type SdkworkIamUserPickerCreateDraft,
  type SdkworkIamUserPickerOutcome,
  type SdkworkIamUserPickerQuery,
  type SdkworkIamUserPickerUser,
} from "@sdkwork/iam-pc-admin-core";
import {
  Button,
  ConfirmDialog,
  DataTable,
  type DataTableColumn,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
  IconButton,
  Input,
  Modal,
  ModalBody,
  ModalContent,
  ModalDescription,
  ModalFooter,
  ModalHeader,
  ModalTitle,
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
import { SdkworkIamMemberDrawer } from "../department/MemberDrawer";
import { SdkworkIamDepartmentPathBreadcrumb } from "../department/DepartmentPathBreadcrumb";
import { resolveSdkworkIamDepartmentPath } from "../department/department-path";
import { SdkworkIamUserIdentityConflictError } from "../services/organization-admin-controller";
import type {
  SdkworkIamDepartment,
  SdkworkIamDepartmentDraft,
  SdkworkIamDepartmentMember,
  SdkworkIamDepartmentNode,
  SdkworkIamOrganization,
  SdkworkIamOrganizationMembership,
  SdkworkIamOrganizationStructureWorkspaceProps,
} from "../types/organization-admin-types";

type DepartmentDialogMode = "create" | "edit";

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
  renderHeaderIdentity,
  renderMemberRowActions,
  renderMemberToolbar,
  roleCatalog,
  // Fail closed: an omitted grant is a missing grant. Defaulting these to
  // `true` turned a forgetful host into one that renders the whole directory
  // and offers writes the server will reject.
  permissions = {
    assignments: { create: false, delete: false, read: false, update: false },
    departments: { create: false, delete: false, update: false },
    memberships: { create: false, read: false, update: false },
    positionsCreate: false,
    rolesCreate: false,
    rolesDelete: false,
    users: { create: false },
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
  const [DepartmentDialogMode, setDepartmentDialogMode] = useState<DepartmentDialogMode>();
  const [editingDepartment, setEditingDepartment] = useState<SdkworkIamDepartment>();
  const [deleteDepartmentTarget, setDeleteDepartmentTarget] = useState<SdkworkIamDepartment>();
  /**
   * Pending "remove from department" confirmation.
   *
   * The target department is snapshotted, not read from `selectedDepartmentId`
   * at confirm time: the tree stays interactive behind the dialog, so a
   * selection change would silently retarget a destructive write at a
   * department the operator never chose.
   */
  const [removeMemberTarget, setRemoveMemberTarget] = useState<{
    departmentId: string;
    departmentName: string;
    member: SdkworkIamDepartmentMember;
  }>();
  /** Member whose detail drawer is open (departments, positions, roles). */
  const [memberDrawerTarget, setMemberDrawerTarget] = useState<SdkworkIamDepartmentMember>();
  const [memberPickerOpen, setMemberPickerOpen] = useState(false);
  /**
   * Rows the picker must refuse, with the reason shown on the row.
   *
   * Recomputed from each roster page as it loads, so a member who is already in
   * the department is marked unavailable on every page instead of only on the
   * one the member table happens to be showing.
   */
  const [pickerUnavailableReasons, setPickerUnavailableReasons] = useState<
    Readonly<Record<string, string>>
  >({});
  /** Rows the last confirm could not persist, re-selected for a retry. */
  const [pickerOutcome, setPickerOutcome] = useState<SdkworkIamUserPickerOutcome>();
  const [memberSearchQuery, setMemberSearchQuery] = useState("");
  // The term the server has actually filtered by. It is separate from the input
  // draft so paging does not re-query with half-typed text, and so submitting
  // the same term again still forces a fresh read.
  const [appliedMemberQuery, setAppliedMemberQuery] = useState("");
  const [assignmentPage, setAssignmentPage] = useState(1);
  const [assignmentPageSize, setAssignmentPageSize] = useState(20);
  const [assignmentPageInfo, setAssignmentPageInfo] = useState(controller.getState().departmentMemberListPageInfo);
  const [loading, setLoading] = useState(true);
  const [memberLoading, setMemberLoading] = useState(false);
  /** Monotonic ticket making the newest member-page read the only one that commits. */
  const memberReadTicketRef = useRef(0);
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
   *
   * The applied query is read from `appliedMemberQuery` rather than taken as a
   * parameter: paging and page-size changes must keep filtering by the term the
   * operator submitted, and a caller that passed `undefined` would silently
   * drop it back to "no filter".
   */
  const refreshAssignments = async (departmentId: string, query = appliedMemberQuery, nextPage = assignmentPage, nextPageSize = assignmentPageSize) => {
    // Page reads are fire-and-forget from several controls, and the underlying
    // list session is a single shared projection: a slower earlier request
    // would otherwise overwrite a newer response's rows while the pager already
    // shows the newer page. Every read takes a ticket and only the newest one
    // is allowed to commit.
    const ticket = ++memberReadTicketRef.current;
    const params: Record<string, unknown> = { page: nextPage, page_size: nextPageSize };
    if (query) params.q = query;
    const items = await controller.listDepartmentMembers(organizationId, departmentId, params);
    if (ticket !== memberReadTicketRef.current) {
      return items;
    }
    setDepartmentMembers(items);
    const pageInfo = controller.getState().departmentMemberListPageInfo;
    setAssignmentPageInfo(pageInfo);
    // An out-of-range page (another operator deleted rows, or the search narrows
    // the result set) must not leave an empty table when the server still has
    // data: snap back to the last page that actually exists.
    const totalPages = pageInfo?.totalItems !== undefined
      ? Math.max(1, Math.ceil(Number(pageInfo.totalItems) / Math.max(1, nextPageSize)))
      : undefined;
    if (totalPages !== undefined && nextPage > totalPages) {
      setAssignmentPage(totalPages);
      return refreshAssignments(departmentId, query, totalPages, nextPageSize);
    }
    setAssignmentPage(nextPage);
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
    // Every roster row carries its own `departments`, so the picker can disable
    // exactly the rows already in this department — on this page and on any
    // other. Deriving the set from the member table instead only covered the
    // table's current page, leaving other pages selectable until the insert
    // collided with the assignment unique key and surfaced as a bare 50001.
    setPickerUnavailableReasons(
      buildPickerUnavailableReasons(items, selectedDepartmentId, memberPickerCopy),
    );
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
    const added: SdkworkIamUserPickerUser[] = [];
    const failed: { user: SdkworkIamUserPickerUser; reason: string }[] = [];
    try {
      // Each row is one create call, so one rejected row must not discard the
      // rows that did land. Failures are collected per member and handed back to
      // the picker, which re-selects exactly them with the reason attached.
      for (const user of users) {
        try {
          await controller.createDepartmentAssignment({
            departmentId,
            // The workspace is scoped to one organization, and the server rejects
            // an assignment whose organization disagrees with the membership. Send
            // the organization explicitly so the write never depends on inferring
            // it from a roster read.
            organizationId,
            organizationMembershipId: user.id,
            // The backend binds the assignment to the membership *and* the person
            // it belongs to; the picker row already carries both identities.
            userId: user.userId,
          });
          added.push(user);
        } catch (actionError) {
          failed.push({
            user,
            reason: toErrorMessage(actionError, messages.structure.notices.operationError),
          });
        }
      }
      // Settle the dialog before touching the list.
      //
      // The refresh used to be awaited ahead of this block, inside the same `try`.
      // A rejected refresh therefore threw past the close and landed in the
      // `catch`, which reported an *error* for a batch that had fully succeeded
      // and re-issued the same read. The outcome is known here; refreshing the
      // list is a consequence of the write, never a precondition for closing.
      if (failed.length > 0) {
        // Re-open with the failed rows still selected so the retry is one click.
        // The picker closed itself on confirm, so this is what brings it back.
        setPickerOutcome({ added, failed });
        setMemberPickerOpen(true);
      } else {
        setPickerOutcome(undefined);
        setMemberPickerOpen(false);
      }
      if (added.length > 0) {
        setNotice(template(messages.structure.notices.membersAddedTemplate, { count: String(added.length) }));
      }
      // Newly added members appear on the first page of the current filter, so
      // land there instead of leaving the operator on a page they cannot see them on.
      await refreshAssignments(departmentId, appliedMemberQuery, 1, assignmentPageSize).catch(() => undefined);
    } catch (actionError) {
      await refreshAssignments(departmentId, appliedMemberQuery, assignmentPage, assignmentPageSize).catch(() => undefined);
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
    let membership;
    try {
      membership = await controller.createMemberCandidate(organizationId, draft);
    } catch (error) {
      // Re-throw a clash with the operator's own copy. The picker reads `field`
      // and renders the message under the offending input, which is the only way
      // the advice ("choose another username") lands next to the value to change.
      if (error instanceof SdkworkIamUserIdentityConflictError) {
        // The reason decides the advice: "already a member" and "account never
        // joined" both block the same identity but need different next steps, and
        // neither should tell the operator to invent a second username.
        const picker = messages.structure.members.picker;
        const message = error.reason === "member"
          ? picker.usernameMemberExists
          : error.reason === "orphan"
            ? picker.usernameAccountNotJoined
            : identityIssueMessage(error.field);
        const localized = new Error(message);
        throw Object.assign(localized, { field: error.field });
      }
      throw error;
    }
    setOrganizationMembers((current) => [
      ...current.filter((item) => item.id !== membership.id),
      membership,
    ]);
    return toUserPickerUser(membership);
  };

  /**
   * Turns an identity clash into the operator's language, on the right field.
   *
   * The picker performs this check while the operator types and again blocks the
   * submit, so a duplicate username, email, or phone never reaches the server as
   * a surprise conflict — and never gets "resolved" by silently reusing the
   * existing account, which is what used to produce a member who could not sign
   * in with the password that had just been typed.
   */
  const identityIssueMessage = useCallback(
    (field: "username" | "email" | "phone") => {
      const picker = messages.structure.members.picker;
      return field === "email"
        ? picker.emailTaken
        : field === "phone"
          ? picker.phoneTaken
          : picker.usernameTaken;
    },
    [messages],
  );

  // Memoized: the picker re-arms its debounced identity check whenever this
  // callback's identity changes, so an inline arrow would fire one extra
  // `/users?q=` lookup on every re-render of this page while the create form is
  // open.
  const checkMemberIdentityAvailability = useCallback(
    async (draft: SdkworkIamUserPickerCreateDraft) => {
      const field = await controller.checkMemberIdentity(draft).catch(() => undefined);
      return field ? { field, message: identityIssueMessage(field) } : undefined;
    },
    [controller, identityIssueMessage],
  );

  /**
   * Localizes a create failure the picker cannot classify.
   *
   * Without this the operator is shown the server's English `detail` — a
   * permission denial or a password-policy rejection arrives as English text in a
   * zh-CN console. Returning `undefined` deliberately keeps the raw message so an
   * unclassified failure is still reportable instead of being flattened to
   * "creation failed".
   */
  const describeCreateError = useCallback(
    (error: unknown) => describeMemberCreateError(error, messages.structure.members.picker),
    [messages],
  );

  useEffect(() => {
    let active = true;
    setLoading(true);
    setError(undefined);
    // A reload re-reads the department directory; the previous department's
    // members must not survive it under a possibly different selection, and the
    // pager must not keep a page number or total from the previous read.
    setDepartmentMembers([]);
    setAssignmentPage(1);
    setAssignmentPageInfo(undefined);
    setAppliedMemberQuery("");
    setMemberSearchQuery("");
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
    // Switching department starts a new listing: the previous search term and
    // page must not carry over, or the operator would land on a filtered, deep
    // page of a department they never searched in.
    setMemberSearchQuery("");
    setAppliedMemberQuery("");
    setAssignmentPage(1);
    setAssignmentPageInfo(undefined);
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
    setDepartmentDialogMode("create");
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
    setDepartmentDialogMode("edit");
  };

  const submitMemberSearch = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!selectedDepartmentId || !permissions.assignments.read) return;
    const query = memberSearchQuery.trim();
    setAppliedMemberQuery(query);
    setAssignmentPage(1);
    setDepartmentMembers([]);
    setMemberLoading(true);
    setError(undefined);
    void refreshAssignments(selectedDepartmentId, query, 1, assignmentPageSize)
      .catch((loadError) => setError(toErrorMessage(loadError, messages.structure.notices.loadError)))
      .finally(() => setMemberLoading(false));
  };

  const clearMemberSearch = () => {
    if (!selectedDepartmentId || !permissions.assignments.read) return;
    setMemberSearchQuery("");
    setAppliedMemberQuery("");
    setAssignmentPage(1);
    setDepartmentMembers([]);
    setMemberLoading(true);
    setError(undefined);
    void refreshAssignments(selectedDepartmentId, "", 1, assignmentPageSize)
      .catch((loadError) => setError(toErrorMessage(loadError, messages.structure.notices.loadError)))
      .finally(() => setMemberLoading(false));
  };

  const changeAssignmentPage = (nextPage: number) => {
    if (!selectedDepartmentId) return;
    // The server reports total pages; never request a page past the end just
    // because a control stayed reachable while a read was in flight.
    const totalPages = assignmentPageInfo?.totalItems !== undefined
      ? Math.max(1, Math.ceil(Number(assignmentPageInfo.totalItems) / Math.max(1, assignmentPageSize)))
      : undefined;
    const page = totalPages === undefined ? nextPage : Math.min(Math.max(1, nextPage), totalPages);
    if (page === assignmentPage) return;
    setMemberLoading(true);
    setError(undefined);
    void refreshAssignments(selectedDepartmentId, appliedMemberQuery, page, assignmentPageSize)
      .catch((loadError) => setError(toErrorMessage(loadError, messages.structure.notices.loadError)))
      .finally(() => setMemberLoading(false));
  };

  const changeAssignmentPageSize = (nextPageSize: number) => {
    if (!selectedDepartmentId) return;
    if (nextPageSize === assignmentPageSize) return;
    setAssignmentPageSize(nextPageSize);
    setAssignmentPage(1);
    setDepartmentMembers([]);
    setMemberLoading(true);
    setError(undefined);
    void refreshAssignments(selectedDepartmentId, appliedMemberQuery, 1, nextPageSize)
      .catch((loadError) => setError(toErrorMessage(loadError, messages.structure.notices.loadError)))
      .finally(() => setMemberLoading(false));
  };

  const memberColumns = useMemo<DataTableColumn<SdkworkIamDepartmentMember>[]>(() => [
    {
      id: "member",
      header: messages.structure.members.member,
      cell: (member) => (
        <span className="block min-w-[9rem]">
          {/* Name is the row identity; the login account sits beneath it the
              way the roster does everywhere else, so the table stays readable
              without a separate wide "user id" column. */}
          <span className="block truncate font-medium" title={member.displayName || member.username || member.userId}>
            {member.displayName || member.username || member.userId}
          </span>
          <span className="mt-0.5 block truncate text-xs text-[var(--sdk-color-text-muted)]" title={member.username || member.userId}>
            {member.username || member.userId}
          </span>
        </span>
      ),
      cellProps: { className: "max-w-[14rem]" },
    },
    {
      id: "email",
      header: messages.structure.members.email,
      headerProps: { className: "hidden lg:table-cell" },
      cell: (member) => (
        <span className="block truncate text-sm" title={member.email || undefined}>
          {member.email || "-"}
        </span>
      ),
      cellProps: { className: "hidden max-w-[14rem] lg:table-cell" },
    },
    {
      id: "departments",
      header: messages.structure.members.departments,
      headerProps: { className: "hidden xl:table-cell" },
      cell: (member) => {
        if (member.departments.length === 0) return "-";
        return (
          <span className="flex flex-wrap gap-1">
            {member.departments.map((entry) => {
              // `member.isPrimary` describes the *selected* department, so the
              // badge is only attached to that row entry; marking every entry
              // would contradict the dedicated "primary" column.
              const isPrimaryHere = entry.isPrimary === true
                && entry.departmentId === selectedDepartmentId;
              return (
                <span
                  className={
                    isPrimaryHere
                      ? "inline-flex max-w-full items-center rounded-full border border-[var(--sdk-color-brand-primary)] bg-[var(--sdk-color-brand-primary-soft)] px-2 py-0.5 text-xs font-medium text-[var(--sdk-color-brand-primary)]"
                      : "inline-flex max-w-full items-center rounded-full border border-[var(--sdk-color-border-default)] bg-[var(--sdk-color-surface-panel-muted)] px-2 py-0.5 text-xs text-[var(--sdk-color-text-secondary)]"
                  }
                  data-sdkwork-member-department={entry.departmentId}
                  key={entry.assignmentId || entry.departmentId}
                  title={isPrimaryHere ? messages.structure.members.primary : undefined}
                >
                  <span className="truncate">{entry.name || entry.code || entry.departmentId}</span>
                  {isPrimaryHere ? (
                    <span className="ml-1 shrink-0 opacity-80">· {messages.structure.members.primary}</span>
                  ) : null}
                </span>
              );
            })}
          </span>
        );
      },
      cellProps: { className: "hidden max-w-[16rem] xl:table-cell" },
    },
    {
      id: "position",
      header: messages.structure.members.position,
      headerProps: { className: "hidden md:table-cell" },
      cell: (member) => (
        <span className="block truncate" title={member.positionName || undefined}>
          {member.positions.length > 0
            ? member.positions.map((position) => position.name).filter(Boolean).join(messages.structure.members.listSeparator) || "-"
            : member.positionName || "-"}
        </span>
      ),
      cellProps: { className: "hidden max-w-[10rem] md:table-cell" },
    },
    {
      id: "primary",
      header: messages.structure.members.primary,
      // A bare star communicates "primary" by shape *and* colour, but the value
      // is also spelled out for screen readers and for operators who do not
      // parse the icon; a plain dash means "this is not the primary one".
      cell: (member) => member.isPrimary ? (
        <span className="inline-flex items-center gap-1 whitespace-nowrap text-xs font-medium text-[var(--sdk-color-state-warning)]">
          <Star aria-hidden="true" className="h-3.5 w-3.5 fill-current" />
          {messages.structure.members.primary}
        </span>
      ) : (
        <span className="text-xs text-[var(--sdk-color-text-muted)]">-</span>
      ),
      cellProps: { className: "whitespace-nowrap" },
    },
    { id: "status", header: messages.structure.members.status, headerProps: { className: "hidden sm:table-cell" }, cell: (member) => member.status ? <StatusBadge label={statusLabel(messages.structure.members.statuses, member.status)} status={member.status} /> : "-", cellProps: { className: "hidden whitespace-nowrap sm:table-cell" } },
  ], [messages, selectedDepartmentId]);

  // The picker renders in-dialog create only when the operator may both create
  // the account and join it to the organization; without either grant the
  // action would fail after the dialog collected the data.
  const canCreateMember = permissions.memberships.create === true && permissions.users?.create === true;

  const memberPickerCopy: SdkworkIamUserPickerCopy = useMemo(() => {
    const picker = messages.structure.members.picker;
    return {
      alreadySelected: picker.alreadySelected,
      partialFailureTitle: picker.partialFailureTitle,
      removeSelection: picker.removeSelection,
      selectedListTitle: picker.selectedListTitle,
      unavailableDisabledUser: picker.unavailableDisabledUser,
      hideUnavailable: picker.hideUnavailable,
      usernameInvalid: picker.usernameInvalid,
      emailInvalid: picker.emailInvalid,
      phoneInvalid: picker.phoneInvalid,
      usernameTaken: picker.usernameTaken,
      emailTaken: picker.emailTaken,
      phoneTaken: picker.phoneTaken,
      identityChecking: picker.identityChecking,
      // The department name is known here, so the empty state can name it.
      allUnavailableTitle: picker.allUnavailableTitle,
      allUnavailableDescription: template(picker.allUnavailableDescription, {
        name: selectedDepartment?.name ?? organization?.name ?? organizationId,
      }),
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
          {renderHeaderIdentity ? (
            renderHeaderIdentity()
          ) : (
            <div className="min-w-0 pt-1.5">
              <h1 className="truncate text-base font-semibold text-[var(--sdk-color-text-primary)]">
                {organization?.name ?? messages.structure.pageTitleFallback}
              </h1>
              <p className="flex min-w-0 items-baseline gap-1.5 text-xs text-[var(--sdk-color-text-muted)]">
                <span className="shrink-0">{messages.structure.organizationIdLabel}</span>
                <code className="truncate font-mono text-[var(--sdk-color-text-secondary)]">{organizationId}</code>
              </p>
            </div>
          )}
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
            {selectedDepartment && !permissions.assignments.read ? (
              /*
               * Without the roster grant the table must not render at all: a
               * visible search box would let the operator submit a read the
               * server answers with 403, which reads as a broken page instead
               * of an honest permission boundary.
               */
              <div className="flex min-h-64 flex-1 flex-col items-center justify-center gap-2 px-6 text-center">
                <p className="max-w-sm text-sm text-[var(--sdk-color-text-muted)]">
                  {messages.structure.members.readForbidden}
                </p>
              </div>
            ) : selectedDepartment ? (
              <>
                <DataTable
                  className="min-h-0 flex-1"
                  columns={memberColumns}
                  // Three distinct empty states: an empty result under a filter
                  // must never claim the department has no members, because the
                  // operator would conclude the data is gone instead of the
                  // filter being too narrow.
                  emptyDescription={appliedMemberQuery
                    ? messages.structure.members.filteredEmptyDescription.replace("{query}", appliedMemberQuery)
                    : messages.structure.members.emptyDescription}
                  emptyTitle={appliedMemberQuery
                    ? messages.structure.members.filteredEmptyTitle
                    : messages.structure.members.emptyTitle}
                  // A page read in flight must lock the pager too, so a second
                  // click cannot enqueue a third read behind the shell's `busy`.
                  footer={<CatalogPagination busy={busy || memberLoading} copy={{ next: messages.pagination.next, pageSize: messages.pagination.pageSize, previous: messages.pagination.previous, total: messages.pagination.total }} onPageChange={changeAssignmentPage} onPageSizeChange={changeAssignmentPageSize} pageInfo={assignmentPageInfo} />}
                  getRowId={(member) => member.membershipId}
                  loading={loading || memberLoading}
                  loadingLabel={messages.structure.members.loadingLabel}
                  rowActionsLabel={messages.structure.members.actions}
                  rowActions={permissions.assignments.update || renderMemberRowActions ? (member) => {
                    // The row is a membership with several department
                    // assignments; every action targets the assignment in
                    // *this* department, never the member's first department.
                    const assignmentId = selectedDepartmentAssignmentId(member, selectedDepartment.departmentId);
                    const primaryItem = permissions.assignments.update && assignmentId ? (
                      <DropdownMenuItem
                        disabled={member.isPrimary === true}
                        onSelect={() => void runAction(async () => {
                          await controller.updateDepartmentAssignment(assignmentId, { isPrimary: true });
                          // Refresh the page the operator is looking at, under
                          // the active filter, instead of jumping back to page 1.
                          await refreshAssignments(selectedDepartment.departmentId, appliedMemberQuery, assignmentPage, assignmentPageSize);
                        }, messages.structure.notices.assignmentUpdated)}
                      >
                        <Star className="h-3.5 w-3.5" />
                        {messages.structure.members.setPrimary}
                      </DropdownMenuItem>
                    ) : null;
                    const extra = renderMemberRowActions?.(member);
                    const manageItem = permissions.assignments.read ? (
                      <DropdownMenuItem onSelect={() => setMemberDrawerTarget(member)}>
                        <Settings2 className="h-3.5 w-3.5" />
                        {messages.structure.members.manageMember}
                      </DropdownMenuItem>
                    ) : null;
                    const removeItem = permissions.assignments.delete && assignmentId ? (
                      <DropdownMenuItem
                        className="text-[var(--sdk-color-state-danger)]"
                        onSelect={() => setRemoveMemberTarget({
                          departmentId: selectedDepartment.departmentId,
                          departmentName: selectedDepartment.name,
                          member,
                        })}
                      >
                        <UserMinus className="h-3.5 w-3.5" />
                        {messages.structure.members.removeFromDepartment}
                      </DropdownMenuItem>
                    ) : null;
                    if (!primaryItem && extra == null && !removeItem && !manageItem) return null;
                    return (
                      <DropdownMenu>
                        <DropdownMenuTrigger asChild>
                          <IconButton
                            aria-label={messages.structure.members.rowActionsFor.replace("{name}", member.displayName || member.username || member.userId)}
                            title={messages.structure.members.actions}
                            variant="ghost"
                          >
                            <MoreHorizontal className="h-4 w-4" />
                          </IconButton>
                        </DropdownMenuTrigger>
                        <DropdownMenuContent align="end">
                          <DropdownMenuLabel className="text-xs font-normal text-[var(--sdk-color-text-muted)]">
                            {member.displayName || member.username || member.userId}
                          </DropdownMenuLabel>
                          <DropdownMenuSeparator />
                          {primaryItem}
                          {manageItem}
                          {/*
                           * The host supplies its own menu items, not arbitrary
                           * controls: a plain `<div>` wrapper would not be
                           * selectable, keyboard-navigable, or announced as a
                           * menu item, and Radix would close on an `onSelect`
                           * it never receives.
                           */}
                          {extra}
                          {removeItem ? <DropdownMenuSeparator /> : null}
                          {removeItem}
                        </DropdownMenuContent>
                      </DropdownMenu>
                    );
                  } : undefined}
                  rows={[...departmentMembers]}
                  slotProps={{
                    surface: { className: "flex min-h-0 flex-1 flex-col" },
                    viewport: { className: "min-h-0 flex-1" },
                    footer: { className: "shrink-0" },
                  }}
                  stickyHeader
                  title={(
                    <SdkworkIamDepartmentPathBreadcrumb
                      ariaLabel={messages.structure.departmentDrawer.pathLabel}
                      /* The DataTable title slot is bold; a path is navigation context,
                         not a heading, so it keeps the breadcrumb's own weight. */
                      className="font-normal"
                      maxVisible={4}
                      nodes={resolveSdkworkIamDepartmentPath(departments, selectedDepartment.departmentId)?.nodes
                        ?? [{ id: selectedDepartment.departmentId, isRoot: false, name: selectedDepartment.name }]}
                    />
                  )}
                  toolbar={(
                    <div className="flex min-w-0 flex-wrap items-center justify-end gap-2">
                      <form className="flex min-w-0 items-center gap-2" onSubmit={submitMemberSearch} role="search">
                        <Input
                          aria-label={messages.structure.members.searchLabel}
                          className="w-52 shrink-0"
                          onChange={(event) => setMemberSearchQuery(event.target.value)}
                          placeholder={messages.structure.members.searchPlaceholder}
                          value={memberSearchQuery}
                        />
                        <Button disabled={memberLoading} type="submit" variant="outline">
                          <Search className="h-4 w-4" />
                          {messages.structure.members.searchAction}
                        </Button>
                        {appliedMemberQuery || memberSearchQuery ? (
                          <Button disabled={memberLoading} onClick={clearMemberSearch} type="button" variant="ghost">
                            {messages.structure.members.clearFilter}
                          </Button>
                        ) : null}
                      </form>
                      {renderMemberToolbar ? renderMemberToolbar() : null}
                      {permissions.assignments.create && permissions.memberships.read ? (
                        // Without a selected department there is nothing to add
                        // anyone to: the confirm would silently do nothing and
                        // leave the dialog open. Disable the entry instead.
                        <Button
                          disabled={!selectedDepartmentId}
                          onClick={() => setMemberPickerOpen(true)}
                          type="button"
                        >
                          <UserPlus className="h-4 w-4" />
                          {messages.structure.members.add}
                        </Button>
                      ) : null}
                    </div>
                  )}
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

      <DepartmentDialog
        busy={busy}
        departments={departments}
        draft={departmentDraft}
        mode={DepartmentDialogMode}
        editingDepartment={editingDepartment}
        onDraftChange={setDepartmentDraft}
        onOpenChange={(open) => { if (!open) setDepartmentDialogMode(undefined); }}
        onSubmit={() => void runAction(async () => {
          if (DepartmentDialogMode === "edit" && editingDepartment) {
            await controller.updateDepartment(editingDepartment.departmentId, departmentDraft);
          } else {
            const created = await controller.createDepartment(departmentDraft);
            setSelectedDepartmentId(created.departmentId);
          }
          await refreshDepartments();
          setDepartmentDialogMode(undefined);
        }, DepartmentDialogMode === "edit" ? messages.structure.notices.departmentUpdated : messages.structure.notices.departmentCreated)}
      />

      {memberDrawerTarget ? (
        <SdkworkIamMemberDrawer
          controller={controller}
          departments={departments}
          key={memberDrawerTarget.membershipId}
          member={memberDrawerTarget}
          messages={messages}
          onChanged={async () => {
            await refreshAssignments(selectedDepartmentId ?? "", appliedMemberQuery, assignmentPage, assignmentPageSize);
          }}
          onClose={() => setMemberDrawerTarget(undefined)}
          open
          organizationId={organizationId}
          permissions={{            membershipsUpdate: permissions.memberships.update === true,
            positionsCreate: permissions.positionsCreate === true,
            rolesCreate: permissions.rolesCreate === true,
            rolesDelete: permissions.rolesDelete === true,
          }}
          roleCatalog={roleCatalog}
        />
      ) : null}

      <SdkworkIamUserPickerDialog
        confirmLoading={busy}
        copy={memberPickerCopy}
        createUser={canCreateMember ? createMemberCandidate : undefined}
        checkIdentity={canCreateMember ? checkMemberIdentityAvailability : undefined}
        describeCreateError={describeCreateError}
        defaultSelectedUsers={[]}
        // The roster-derived reasons are authoritative on every page; the member
        // table's current page is folded in so a row the table already shows as
        // assigned can never be picked even before the roster reload lands.
        unavailableReasons={pickerUnavailableReasons}
        loadUsers={loadMemberPickerUsers}
        onConfirm={(users) => void addPickedDepartmentMembers(users)}
        onOpenChange={(next) => {
          setMemberPickerOpen(next);
          // A closed picker forgets the last partial failure: the retry set only
          // means something while the operator is still looking at it.
          if (!next) setPickerOutcome(undefined);
        }}
        open={memberPickerOpen}
        outcome={pickerOutcome}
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
            await refreshAssignments(nextDepartmentId, appliedMemberQuery, 1, assignmentPageSize);
          }
          setDeleteDepartmentTarget(undefined);
        }, messages.structure.notices.departmentDeleted);
      }} onOpenChange={(open) => { if (!open && !busy) setDeleteDepartmentTarget(undefined); }} open={Boolean(deleteDepartmentTarget)} title={messages.structure.tree.deleteTitle} tone="danger" />

      {/*
       * Removing a member is a destructive membership change, so it asks for
       * confirmation and names both the person and the department being left.
       * The write itself is a full replacement of the member's department set,
       * which is why the dialog must describe losing "this department" rather
       * than the account.
       */}
      <ConfirmDialog
        closeOnConfirm={false}
        confirmLabel={messages.structure.members.removeFromDepartment}
        confirmLoading={busy}
        description={removeMemberTarget
          ? template(messages.structure.members.removeDescriptionTemplate, {
            department: removeMemberTarget.departmentName,
            name: removeMemberTarget.member.displayName || removeMemberTarget.member.username || removeMemberTarget.member.userId,
          })
          : undefined}
        onConfirm={() => {
          if (!removeMemberTarget) return;
          const target = removeMemberTarget;
          void runAction(async () => {
            const remaining = target.member.departments
              .filter((entry) => entry.departmentId !== target.departmentId)
              .map((entry) => ({ departmentId: entry.departmentId, isPrimary: entry.isPrimary === true }));
            // A no-op replacement would report success while nothing changed,
            // so refuse rather than claim the member left a department they
            // were not in.
            if (remaining.length === target.member.departments.length) {
              throw new Error(messages.structure.members.removeNotAssigned);
            }
            // Moving the primary flag to a surviving department keeps the
            // member from being left with no primary at all.
            if (!remaining.some((entry) => entry.isPrimary) && remaining.length > 0) {
              remaining[0] = { ...remaining[0], isPrimary: true };
            }
            await controller.updateMembershipDepartments(target.member.membershipId, remaining);
            setRemoveMemberTarget(undefined);
            await refreshAssignments(target.departmentId, appliedMemberQuery, assignmentPage, assignmentPageSize);
          }, messages.structure.notices.memberRemoved);
        }}
        onOpenChange={(open) => { if (!open && !busy) setRemoveMemberTarget(undefined); }}
        open={Boolean(removeMemberTarget)}
        title={messages.structure.members.removeTitle}
        tone="danger"
      />
    </div>
  );
}

function DepartmentDialog({ busy, departments, draft, editingDepartment, mode, onDraftChange, onOpenChange, onSubmit }: {
  busy: boolean;
  departments: readonly SdkworkIamDepartment[];
  draft: SdkworkIamDepartmentDraft;
  editingDepartment?: SdkworkIamDepartment;
  mode?: DepartmentDialogMode;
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
   * breadcrumb. The dialog contributes only what is genuinely its own: the
   * parent selector, the edit-only status field, and the dialog chrome.
   */
  const submit = () => {
    setSubmitAttempted(true);
    if (formInvalid) {
      return;
    }
    onSubmit();
  };

  return (
    <Modal onOpenChange={onOpenChange} open={Boolean(mode)}>
      <ModalContent data-sdk-ui="iam-department-dialog" size="md">
        <ModalHeader>
          <ModalTitle>{editing ? messages.structure.departmentDrawer.editTitle : messages.structure.departmentDrawer.createTitle}</ModalTitle>
          <ModalDescription>{editing ? messages.structure.departmentDrawer.editDescription : messages.structure.departmentDrawer.createDescription}</ModalDescription>
        </ModalHeader>
        <ModalBody className="space-y-4">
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
            {createMode ? (
              <DepartmentParentSelect
                departments={departments}
                excludedDepartmentId={editingDepartment?.departmentId}
                hint={messages.structure.departmentDrawer.parentHint}
                label={messages.structure.departmentDrawer.parent}
                onChange={(parentDepartmentId) => onDraftChange({ ...draft, parentDepartmentId })}
                rootLabel={messages.structure.departmentDrawer.pathRoot}
                value={draft.parentDepartmentId ?? ""}
              />
            ) : null}
          </SdkworkIamDepartmentForm>
          {editing ? <StatusSelectField label={messages.structure.departmentDrawer.status} onChange={(status) => onDraftChange({ ...draft, status })} statuses={messages.departments.statuses} value={draft.status ?? ""} /> : null}
        </ModalBody>
        <ModalFooter>
          <Button disabled={busy} onClick={() => onOpenChange(false)} type="button" variant="secondary">{messages.common.cancel}</Button>
          {/*
           * The submit button stays enabled while required fields are empty:
           * a disabled button is not focusable and cannot explain why the form
           * will not go through, so the click runs the validation and each
           * missing field reports itself.
           */}
          <Button disabled={busy} loading={busy} onClick={submit} type="button">{editing ? messages.common.save : messages.common.create}</Button>
        </ModalFooter>
      </ModalContent>
    </Modal>
  );
}

/**
 * Parent picker for department creation.
 *
 * The parent is chosen by name, never by typing a raw id: operators know the
 * hierarchy they are looking at, not its snowflake ids. The chosen position is
 * also echoed in the breadcrumb above the fields, so this list only has to be
 * scannable — hence the indented, depth-ordered option labels.
 *
 * `excludedDepartmentId` keeps a department from being offered as its own
 * parent; the server rejects that too, but the list should not propose it.
 */
function DepartmentParentSelect({ departments, excludedDepartmentId, hint, label, onChange, rootLabel, value }: {
  departments: readonly SdkworkIamDepartment[];
  excludedDepartmentId?: string;
  hint?: string;
  label: string;
  onChange: (value: string) => void;
  rootLabel: string;
  value: string;
}) {
  const options = useMemo(
    () => buildDepartmentParentOptions(departments, excludedDepartmentId),
    [departments, excludedDepartmentId],
  );
  // Radix Select cannot hold an empty string value, so the root choice uses a
  // sentinel that is mapped back to "" (the wire value for "no parent").
  const rootValue = "__department_root__";
  return (
    <div className="block space-y-1.5 text-sm" data-sdkwork-department-parent-select>
      <span className="flex items-center gap-1 font-medium text-[var(--sdk-color-text-primary)]">{label}</span>
      <Select onValueChange={(next) => onChange(next === rootValue ? "" : next)} value={value || rootValue}>
        <SelectTrigger><SelectValue /></SelectTrigger>
        <SelectContent>
          <SelectItem value={rootValue}>{rootLabel}</SelectItem>
          {options.map((option) => (
            <SelectItem key={option.departmentId} value={option.departmentId}>
              <span style={{ paddingLeft: `${option.depth * 14}px` }}>{option.label}</span>
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
      {hint ? <span className="block text-xs text-[var(--sdk-color-text-muted)]">{hint}</span> : null}
    </div>
  );
}

/**
 * Flattens the department forest into indented options for the parent picker.
 *
 * Ordering is depth-first with siblings sorted by name, so the list reads like
 * the tree beside it. The department record carries no `sortOrder` on this
 * surface, so name order is the stable tiebreak available here.
 * `excludedDepartmentId` removes a node together with its subtree: a
 * department is never a valid parent of itself or of its descendants.
 */
function buildDepartmentParentOptions(departments: readonly SdkworkIamDepartment[], excludedDepartmentId?: string) {
  const byParent = new Map<string, SdkworkIamDepartment[]>();
  for (const department of departments) {
    const key = department.parentDepartmentId ?? "";
    const siblings = byParent.get(key) ?? [];
    siblings.push(department);
    byParent.set(key, siblings);
  }
  for (const siblings of byParent.values()) {
    siblings.sort((left, right) => left.name.localeCompare(right.name));
  }
  const options: { departmentId: string; depth: number; label: string }[] = [];
  const visited = new Set<string>();
  const visit = (parent: string, depth: number) => {
    for (const department of byParent.get(parent) ?? []) {
      if (visited.has(department.departmentId) || department.departmentId === excludedDepartmentId) continue;
      visited.add(department.departmentId);
      options.push({ departmentId: department.departmentId, depth, label: department.name || department.code || department.departmentId });
      visit(department.departmentId, depth + 1);
    }
  };
  visit("", 0);
  // Departments whose parent is outside this page still stay reachable.
  for (const department of departments) {
    if (visited.has(department.departmentId) || department.departmentId === excludedDepartmentId) continue;
    visited.add(department.departmentId);
    options.push({ departmentId: department.departmentId, depth: 0, label: department.name || department.code || department.departmentId });
    visit(department.departmentId, 1);
  }
  return options;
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
    // The picker row keeps the organization that owns the membership: the same
    // person can be a member of several organizations and only this one's
    // assignment is legal for the department being edited.
    ...(membership.organizationId ? { organizationId: membership.organizationId } : {}),
    userId: membership.userId,
    ...(membership.username ? { username: membership.username } : {}),
  };
}

function toTreeData(nodes: readonly SdkworkIamDepartmentNode[]): TreeNodeData[] {
  return nodes.map((node) => ({ id: node.departmentId, label: node.name, description: node.code, children: toTreeData(node.children) }));
}

/**
 * Marks roster rows that cannot be added to `departmentId`, with the reason.
 *
 * A membership already carrying an assignment for this department would violate
 * the assignment unique key, so the picker disables it up front rather than
 * letting the operator pick a row and then fail on the server.
 */
/**
 * Localizes a member-create failure the picker cannot classify itself.
 *
 * Separate from the component so the classification can be tested directly:
 * a mislabelled failure shows the operator the wrong instruction ("no
 * permission" for a password problem), which is worse than showing the raw
 * message. Returns `undefined` for anything it cannot place, so the caller keeps
 * the original detail instead of flattening it.
 */
export function describeMemberCreateError(
  error: unknown,
  copy: {
    createPasswordRejected: string;
    createPermissionDenied: string;
    createServiceUnavailable: string;
  },
): string | undefined {
  const record = error !== null && typeof error === "object" ? error as Record<string, unknown> : {};
  const code = typeof record.code === "number" ? record.code : undefined;
  const text = error instanceof Error
    ? error.message
    : typeof record.message === "string"
      ? record.message
      : "";

  // Platform codes: 40101 is "authentication required", 40301/40303 are
  // permission denials, 50301 is a temporarily unavailable dependency.
  if (code === 40101 || code === 40301 || code === 40303) {
    return copy.createPermissionDenied;
  }
  if (code === 50301) {
    return copy.createServiceUnavailable;
  }
  // Codes are frequently lost by the transport, so the wording is checked too.
  if (/forbidden|permission|authentication required|unauthorized/iu.test(text)) {
    return copy.createPermissionDenied;
  }
  if (/service unavailable|temporarily unavailable/iu.test(text)) {
    return copy.createServiceUnavailable;
  }
  if (/password/iu.test(text)) {
    return copy.createPasswordRejected;
  }
  return undefined;
}

function buildPickerUnavailableReasons(
  memberships: readonly SdkworkIamOrganizationMembership[],
  departmentId: string | undefined,
  copy: SdkworkIamUserPickerCopy,
): Readonly<Record<string, string>> {
  if (!departmentId) {
    return {};
  }
  const reasons: Record<string, string> = {};
  for (const membership of memberships) {
    const membershipId = membership.membershipId ?? membership.id;
    if (!membershipId) {
      continue;
    }
    const departments = membership.departments ?? [];
    if (departments.some((entry) => entry.departmentId === departmentId)) {
      reasons[membershipId] = copy.alreadySelected;
    } else if (membership.status && membership.status !== "active") {
      reasons[membershipId] = copy.unavailableDisabledUser;
    }
  }
  return reasons;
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
  // `replace` with a string pattern only rewrites the first occurrence, which
  // leaves a literal `{name}` in the copy when a term uses the placeholder
  // twice — the same trap `CatalogPagination` already avoids with `replaceAll`.
  return Object.entries(replacements).reduce(
    (result, [key, replacement]) => result.replaceAll(`{${key}}`, replacement),
    value,
  );
}

function toErrorMessage(error: unknown, fallback: string) {
  return error instanceof Error ? error.message : fallback;
}
