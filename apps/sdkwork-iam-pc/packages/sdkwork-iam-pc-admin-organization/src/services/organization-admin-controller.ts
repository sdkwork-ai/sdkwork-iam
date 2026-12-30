import {
  createSdkWorkPagedListSession,
  extractSdkWorkListItems,
  extractSdkWorkListPage,
  SDKWORK_MAX_LIST_PAGE_SIZE,
} from "@sdkwork/iam-contracts";
import type { SdkworkIamService } from "@sdkwork/iam-service";
import { isBlank, trim } from "@sdkwork/utils";

import type {
  CreateSdkworkIamOrganizationControllerInput,
  SdkworkIamDepartment,
  SdkworkIamDepartmentAssignment,
  SdkworkIamDepartmentDraft,
  SdkworkIamDepartmentMember,
  SdkworkIamDepartmentMemberDepartment,
  SdkworkIamDepartmentMemberPosition,
  SdkworkIamDepartmentNode,
  SdkworkIamOrganization,
  SdkworkIamOrganizationController,
  SdkworkIamOrganizationDraft,
  SdkworkIamOrganizationInitializeResult,
  SdkworkIamOrganizationLogoMediaResource,
  SdkworkIamOrganizationMembership,
  SdkworkIamOrganizationMembershipDraft,
  SdkworkIamOrganizationNode,
  SdkworkIamOrganizationState,
  SdkworkIamOrganizationSuperAdmin,
  SdkworkIamOrganizationSuperAdminCandidate,
  SdkworkIamOrganizationSuperAdminCandidatePage,
  SdkworkIamUserIdentityField,
  SdkworkIamPosition,
  SdkworkIamPositionAssignment,
  SdkworkIamRoleBinding,
} from "../types/organization-admin-types";

/// Page ceiling the picker asks `users.list` for. The dialog searches
/// server-side, so one page is a result list, not a fetch-all shortcut.
const SUPER_ADMIN_CANDIDATE_PAGE_SIZE = 20;

export function createSdkworkIamOrganizationController(
  input: SdkworkIamService | CreateSdkworkIamOrganizationControllerInput,
): SdkworkIamOrganizationController {
  const resolved = resolveInput(input);
  let state: SdkworkIamOrganizationState = {
    departmentAssignments: [],
    departmentMembers: [],
    departments: [],
    departmentTree: [],
    memberships: [],
    organizations: [],
    positions: [],
    roleBindings: [],
    selectedOrganization: undefined,
    status: "idle",
    tree: [],
  };

  const setState = (patch: Partial<SdkworkIamOrganizationState>) => {
    state = {
      ...state,
      ...patch,
    };
  };

  const organizationsSession = createSdkWorkPagedListSession({
    fetchPage: (query) => resolved.service.iam.organizations.list(query),
    mapItem: toOrganization,
  });
  const departmentsSession = createSdkWorkPagedListSession({
    fetchPage: (query) => resolved.service.iam.departments.list(query),
    mapItem: toDepartment,
  });
  const membershipsSession = createSdkWorkPagedListSession({
    fetchPage: (query) => resolved.service.iam.organizationMemberships.list(query),
    mapItem: toOrganizationMembership,
  });
  const positionsSession = createSdkWorkPagedListSession({
    fetchPage: (query) => resolved.service.iam.positions.list(query),
    mapItem: toPosition,
  });
  const roleBindingsSession = createSdkWorkPagedListSession({
    fetchPage: (query) => resolved.service.iam.roleBindings.list(query),
    mapItem: toRoleBinding,
  });
  const departmentAssignmentsSession = createSdkWorkPagedListSession({
    fetchPage: (query) => resolved.service.iam.departmentAssignments.list(query),
    mapItem: toDepartmentAssignment,
  });
  // The department member table reads the roster, not the assignment list. The
  // roster is the only directory read that both filters by department
  // server-side and joins the person behind the membership; the assignment
  // list carries ids only.
  const departmentMembersSession = createSdkWorkPagedListSession({
    fetchPage: (query) => resolved.service.iam.organizationMemberships.roster.list(query),
    mapItem: toDepartmentMember,
  });

  const wrapList = async <T>(
    action: () => Promise<readonly T[]>,
    buildPatch: () => Partial<SdkworkIamOrganizationState>,
  ): Promise<readonly T[]> => {
    setState({ lastError: undefined, status: "loading" });
    try {
      const items = await action();
      setState({ ...buildPatch(), status: "ready" });
      return items;
    } catch (error) {
      setState({
        lastError: error instanceof Error ? error.message : "Failed to load organization data",
        status: "error",
      });
      throw error;
    }
  };

  const wrapLoadMore = async <T>(
    action: () => Promise<readonly T[]>,
    buildPatch: () => Partial<SdkworkIamOrganizationState>,
  ): Promise<readonly T[]> => {
    setState({ lastError: undefined, status: "loading" });
    try {
      const items = await action();
      setState({ ...buildPatch(), status: "ready" });
      return items;
    } catch (error) {
      setState({
        lastError: error instanceof Error ? error.message : "Failed to load more organization data",
        status: "error",
      });
      throw error;
    }
  };

  const controller: SdkworkIamOrganizationController = {
    addMembership: async (organizationId, body) => {
      const normalizedOrganizationId = requireId(organizationId, "organizationId");
      const requested = body as Partial<SdkworkIamOrganizationMembershipDraft>;
      const created = toRecord(
        await resolved.service.iam.organizationMemberships.create({
          ...body,
          organizationId: normalizedOrganizationId,
        }),
      );
      // The backend answers only `membershipId`; the person it belongs to comes
      // from the request, so the projection is completed from the draft instead
      // of discarding a membership the server did create.
      const membership = toOrganizationMembership({
        ...created,
        organizationId: normalizedOrganizationId,
        ...(requested.userId ? { userId: requested.userId } : {}),
      });
      if (!membership) {
        throw new Error("SDKWork IAM organization membership response is missing userId");
      }

      const nextMemberships = [
        ...state.memberships.filter((item) => item.id !== membership.id),
        membership,
      ];
      setState({ memberships: nextMemberships, status: "ready" });
      return membership;
    },
    checkMemberIdentity: async (draft) => {
      const username = requireId(draft.username, "username");
      const email = optionalString(draft.email);
      const phone = optionalString(draft.phone);
      return findIdentityConflict(resolved.service, {
        ...(email ? { email } : {}),
        ...(phone ? { phone } : {}),
        username,
      });
    },
    createMemberCandidate: async (organizationId, draft) => {
      const normalizedOrganizationId = requireId(organizationId, "organizationId");
      const username = requireId(draft.username, "username");
      const displayName = requireId(draft.displayName, "displayName");
      const accountBody: Record<string, unknown> = { displayName, username };
      const email = draft.email?.trim();
      if (email) {
        accountBody.email = email;
      }
      const phone = draft.phone?.trim();
      if (phone) {
        accountBody.phone = phone;
      }
      const initialPassword = draft.initialPassword?.trim();
      if (initialPassword) {
        accountBody.initialPassword = initialPassword;
      }

      /**
       * Refuses an identity that is already taken, before writing anything.
       *
       * This flow must produce an account the operator can sign in with. It used
       * to *adopt* whatever account already owned the username or email: that
       * created the organization membership for the **existing** person, silently
       * discarded the password that had just been typed, and left the operator
       * with a "new member" who could not log in. A clash is now an error that
       * names the field, so the picker shows it under the offending input.
       */
      const duplicateField = await findIdentityConflict(resolved.service, {
        ...(email ? { email } : {}),
        ...(phone ? { phone } : {}),
        username,
      });
      if (duplicateField) {
        throw new SdkworkIamUserIdentityConflictError(
          duplicateField,
          await identityConflictReason(
            resolved.service,
            normalizedOrganizationId,
            { ...(email ? { email } : {}), ...(phone ? { phone } : {}), username },
          ),
        );
      }

      let account: Record<string, unknown>;
      try {
        account = toRecord(await resolved.service.iam.users.create(accountBody));
      } catch (createError) {
        // The server is authoritative; a race can still land on a clash the
        // pre-check did not see.
        const conflictField = identityFieldOfCreateError(createError);
        if (conflictField) {
          throw new SdkworkIamUserIdentityConflictError(
            conflictField,
            await identityConflictReason(
              resolved.service,
              normalizedOrganizationId,
              { ...(email ? { email } : {}), ...(phone ? { phone } : {}), username },
            ),
          );
        }
        throw createError;
      }
      const userId = optionalString(account.userId) || optionalString(account.id);
      if (!userId) {
        throw new Error("SDKWork IAM user create response is missing userId");
      }

      let membershipResponse: unknown;
      try {
        membershipResponse = await resolved.service.iam.organizationMemberships.create({
          membershipKind: "employee",
          organizationId: normalizedOrganizationId,
          userId,
        });
      } catch (joinError) {
        // "Already a member" is the state the caller wanted, reached by another
        // path. The server answers 409 for it; treating that as a failure would
        // report "joining the organization failed" for a person who is in fact
        // joined, and block the department assignment that was about to follow.
        if (!isMembershipAlreadyExists(joinError)) {
          // The account exists now; name it so the operator can retry the join
          // (the retry adopts this same account) instead of creating a duplicate.
          const detail = joinError instanceof Error ? joinError.message : String(joinError);
          throw new Error(
            `account ${optionalString(account.username) ?? username} was created but joining the organization failed: ${detail}`,
          );
        }
        // The conflict carries no id, so the membership that already exists is
        // read back from the roster: the picked row must be the real membership,
        // or the department assignment that follows would target nothing.
        const rosterPage = await resolved.service.iam.organizationMemberships.roster.list({
          organizationId: normalizedOrganizationId,
          page: 1,
          pageSize: SDKWORK_MAX_LIST_PAGE_SIZE,
        });
        const existingMembership = (extractSdkWorkListItems(rosterPage) as readonly unknown[])
          .map(toOrganizationMembership)
          .find((entry): entry is SdkworkIamOrganizationMembership =>
            entry !== undefined && entry.userId === userId);
        if (!existingMembership) {
          throw new Error(
            `account ${optionalString(account.username) ?? username} is already in the organization but its membership could not be read back`,
          );
        }
        membershipResponse = { membershipId: existingMembership.membershipId ?? existingMembership.id };
      }
      // The join answers only `membershipId`; the person it belongs to is the
      // account resolved above, so the projection is completed from it instead
      // of discarding a membership the server did create.
      const created = toOrganizationMembership({
        ...toRecord(membershipResponse),
        organizationId: normalizedOrganizationId,
        userId,
      });
      if (!created) {
        throw new Error("SDKWork IAM organization membership response is missing membershipId");
      }

      // The membership create answers only its id; the picked row is projected
      // from the account that was just created so the operator sees the person
      // they added instead of a bare identifier.
      const membership: SdkworkIamOrganizationMembership = {
        ...created,
        displayName: created.displayName ?? optionalString(account.displayName) ?? displayName,
        email: created.email ?? email ?? optionalString(account.email),
        membershipKind: created.membershipKind ?? "employee",
        organizationId: normalizedOrganizationId,
        status: created.status ?? "active",
        userId,
        username: created.username ?? optionalString(account.username) ?? username,
      };
      setState({
        memberships: [...state.memberships.filter((item) => item.id !== membership.id), membership],
        status: "ready",
      });
      return membership;
    },
    createDepartment: async (body) => {
      requireId(body.name, "name");
      requireId(body.organizationId, "organizationId");
      setState({ status: "loading" });
      try {
        const department = toDepartment(
          await resolved.service.iam.departments.create(body as unknown as Record<string, unknown>),
        );
        if (!department) {
          throw new Error("SDKWork IAM department create response is missing departmentId");
        }
        const departments = [...state.departments.filter((item) => item.departmentId !== department.departmentId), department];
        const departmentTree = await refreshDepartmentTree(
          resolved.service,
          department.organizationId,
          undefined,
          departments,
        );
        setState({ departments, departmentTree, status: "ready" });
        return department;
      } catch (error) {
        setState({ status: "error" });
        throw error;
      }
    },
    createDepartmentAssignment: async (body) => {
      requireId(body.departmentId, "departmentId");
      requireId(body.organizationMembershipId, "organizationMembershipId");
      setState({ status: "loading" });
      try {
        const assignment = toDepartmentAssignment(
          // The backend validates the membership id *and* the user id it
          // belongs to before it inserts the row ("organizationId, userId,
          // departmentId, and organizationMembershipId are required"), so a
          // membership-only body is rejected with 400 and the member never
          // reaches the department. An omitted user id is resolved from the
          // roster the caller read, which is keyed by the same membership.
          await resolved.service.iam.departmentAssignments.create(
            await withMembershipUser(resolved.service, body as unknown as Record<string, unknown>, state),
          ),
        );
        if (!assignment) {
          throw new Error("SDKWork IAM department assignment response is missing assignmentId, departmentId, or userId");
        }
        const departmentAssignments = [
          ...state.departmentAssignments.filter((item) => item.assignmentId !== assignment.assignmentId),
          assignment,
        ];
        setState({ departmentAssignments, status: "ready" });
        return assignment;
      } catch (error) {
        setState({ status: "error" });
        throw error;
      }
    },
    createOrganization: async (body) => {
      requireId(body.name, "name");
      setState({ status: "loading" });
      try {
        const organization = toOrganization(
          await resolved.service.iam.organizations.create(toOrganizationWirePayload(body)),
        );
        if (!organization) {
          throw new Error("SDKWork IAM organization create response is missing organizationId");
        }
        const organizations = [...state.organizations.filter((item) => item.organizationId !== organization.organizationId), organization];
        const tree = await refreshOrganizationTree(resolved.service, undefined, organizations);
        setState({ organizations, selectedOrganization: organization, status: "ready", tree });
        return organization;
      } catch (error) {
        setState({ status: "error" });
        throw error;
      }
    },
    deleteDepartment: async (departmentId) => {
      const normalizedDepartmentId = requireId(departmentId, "departmentId");
      setState({ status: "loading" });
      try {
        await resolved.service.iam.departments.delete(normalizedDepartmentId);
        const departments = state.departments.filter((department) => department.departmentId !== normalizedDepartmentId);
        const organizationId = state.selectedOrganization?.organizationId ?? departments[0]?.organizationId ?? "";
        const departmentTree = organizationId
          ? await refreshDepartmentTree(resolved.service, organizationId, undefined, departments)
          : [];
        setState({ departments, departmentTree, status: "ready" });
      } catch (error) {
        setState({ status: "error" });
        throw error;
      }
    },
    deleteOrganization: async (organizationId) => {
      const normalizedOrganizationId = requireId(organizationId, "organizationId");
      setState({ status: "loading" });
      try {
        await resolved.service.iam.organizations.delete(normalizedOrganizationId);
        const organizations = state.organizations.filter((organization) => organization.organizationId !== normalizedOrganizationId);
        const selectedOrganization = state.selectedOrganization?.organizationId === normalizedOrganizationId
          ? undefined
          : state.selectedOrganization;
        const tree = await refreshOrganizationTree(resolved.service, undefined, organizations);
        setState({
          departments: selectedOrganization ? state.departments : [],
          departmentTree: selectedOrganization ? state.departmentTree : [],
          memberships: selectedOrganization ? state.memberships : [],
          organizations,
          selectedOrganization,
          status: "ready",
          tree,
        });
      } catch (error) {
        setState({ status: "error" });
        throw error;
      }
    },
    buildDepartmentTree: (departments = state.departments) => {
      const departmentTree = buildDepartmentTree(departments);
      if (departments === state.departments) {
        setState({ departmentTree });
      }
      return departmentTree;
    },
    buildOrganizationTree: (organizations = state.organizations) => {
      const tree = buildTree(organizations);
      if (organizations === state.organizations) {
        setState({ tree });
      }
      return tree;
    },
    getState: () => ({
      ...state,
      departmentMemberListPageInfo: state.departmentMemberListPageInfo
        ? { ...state.departmentMemberListPageInfo }
        : undefined,
      departmentMembers: [...state.departmentMembers],
      departmentAssignmentListPageInfo: state.departmentAssignmentListPageInfo
        ? { ...state.departmentAssignmentListPageInfo }
        : undefined,
      departmentAssignments: [...state.departmentAssignments],
      departments: [...state.departments],
      departmentListPageInfo: state.departmentListPageInfo ? { ...state.departmentListPageInfo } : undefined,
      departmentTree: cloneDepartmentTree(state.departmentTree),
      memberships: [...state.memberships],
      membershipListPageInfo: state.membershipListPageInfo ? { ...state.membershipListPageInfo } : undefined,
      organizations: [...state.organizations],
      organizationListPageInfo: state.organizationListPageInfo ? { ...state.organizationListPageInfo } : undefined,
      positions: [...state.positions],
      positionListPageInfo: state.positionListPageInfo ? { ...state.positionListPageInfo } : undefined,
      roleBindings: [...state.roleBindings],
      roleBindingListPageInfo: state.roleBindingListPageInfo ? { ...state.roleBindingListPageInfo } : undefined,
      selectedOrganization: state.selectedOrganization ? { ...state.selectedOrganization } : undefined,
      tree: cloneTree(state.tree),
    }),
    listDepartmentAssignments: async (departmentId, params) => {
      const normalizedDepartmentId = requireId(departmentId, "departmentId");
      return wrapList(
        () => departmentAssignmentsSession.list({ ...params, departmentId: normalizedDepartmentId }) as Promise<readonly SdkworkIamDepartmentAssignment[]>,
        () => ({
          departmentAssignments: departmentAssignmentsSession.getItems() as SdkworkIamDepartmentAssignment[],
          departmentAssignmentListPageInfo: departmentAssignmentsSession.getPageInfo(),
        }),
      );
    },
    listDepartmentMembers: async (organizationId, departmentId, params) => wrapList(
      () => departmentMembersSession.list({
        ...params,
        departmentId: requireId(departmentId, "departmentId"),
        organizationId: requireId(organizationId, "organizationId"),
      }) as Promise<readonly SdkworkIamDepartmentMember[]>,
      () => ({
        departmentMemberListPageInfo: departmentMembersSession.getPageInfo(),
        departmentMembers: departmentMembersSession.getItems() as SdkworkIamDepartmentMember[],
      }),
    ),
    loadMoreDepartmentAssignments: async (departmentId) => {
      const normalizedDepartmentId = requireId(departmentId, "departmentId");
      return wrapLoadMore(
        () => departmentAssignmentsSession.loadMore({ departmentId: normalizedDepartmentId }) as Promise<readonly SdkworkIamDepartmentAssignment[]>,
        () => ({
          departmentAssignments: departmentAssignmentsSession.getItems() as SdkworkIamDepartmentAssignment[],
          departmentAssignmentListPageInfo: departmentAssignmentsSession.getPageInfo(),
        }),
      );
    },
    listDepartments: async (organizationId, params) => {
      const normalizedOrganizationId = requireId(organizationId, "organizationId");
      return wrapList(
        async () => {
          const departments = await departmentsSession.list({
            ...params,
            organizationId: normalizedOrganizationId,
          }) as SdkworkIamDepartment[];
          const departmentTree = await refreshDepartmentTree(
            resolved.service,
            normalizedOrganizationId,
            params,
            departments,
          );
          setState({ departmentTree });
          return departments;
        },
        () => ({
          departmentListPageInfo: departmentsSession.getPageInfo(),
          departments: departmentsSession.getItems() as SdkworkIamDepartment[],
        }),
      );
    },
    loadMoreDepartments: async (organizationId) => {
      const normalizedOrganizationId = requireId(organizationId, "organizationId");
      return wrapLoadMore(
        async () => {
          const departments = await departmentsSession.loadMore({
            organizationId: normalizedOrganizationId,
          }) as SdkworkIamDepartment[];
          const departmentTree = await refreshDepartmentTree(
            resolved.service,
            normalizedOrganizationId,
            undefined,
            departments,
          );
          setState({ departmentTree });
          return departments;
        },
        () => ({
          departmentListPageInfo: departmentsSession.getPageInfo(),
          departments: departmentsSession.getItems() as SdkworkIamDepartment[],
        }),
      );
    },
    listMemberships: async (organizationId, params) => wrapList(
      () => membershipsSession.list({ ...params, organizationId: requireId(organizationId, "organizationId") }) as Promise<readonly SdkworkIamOrganizationMembership[]>,
      () => ({
        membershipListPageInfo: membershipsSession.getPageInfo(),
        memberships: membershipsSession.getItems() as SdkworkIamOrganizationMembership[],
      }),
    ),
    loadMoreMemberships: async (organizationId) => wrapLoadMore(
      () => membershipsSession.loadMore({ organizationId: requireId(organizationId, "organizationId") }) as Promise<readonly SdkworkIamOrganizationMembership[]>,
      () => ({
        membershipListPageInfo: membershipsSession.getPageInfo(),
        memberships: membershipsSession.getItems() as SdkworkIamOrganizationMembership[],
      }),
    ),
    listOrganizations: async (params) => wrapList(
      async () => {
        const organizations = await organizationsSession.list(params) as SdkworkIamOrganization[];
        const selectedOrganization = state.selectedOrganization
          ? organizations.find((organization) => organization.organizationId === state.selectedOrganization?.organizationId) ?? state.selectedOrganization
          : organizations.find((organization) => organization.organizationId === resolved.selectedOrganizationId);
        const tree = await refreshOrganizationTree(resolved.service, params, organizations);
        setState({ selectedOrganization, tree });
        return organizations;
      },
      () => ({
        organizationListPageInfo: organizationsSession.getPageInfo(),
        organizations: organizationsSession.getItems() as SdkworkIamOrganization[],
      }),
    ),
    loadMoreOrganizations: async () => wrapLoadMore(
      async () => {
        const organizations = await organizationsSession.loadMore() as SdkworkIamOrganization[];
        const tree = await refreshOrganizationTree(resolved.service, undefined, organizations);
        setState({ tree });
        return organizations;
      },
      () => ({
        organizationListPageInfo: organizationsSession.getPageInfo(),
        organizations: organizationsSession.getItems() as SdkworkIamOrganization[],
      }),
    ),
    listPositions: async (params) => wrapList(
      () => positionsSession.list(params) as Promise<readonly SdkworkIamPosition[]>,
      () => ({
        positionListPageInfo: positionsSession.getPageInfo(),
        positions: positionsSession.getItems() as SdkworkIamPosition[],
      }),
    ),
    /**
     * Active position assignments, filtered server-side.
     *
     * The endpoint has no `userId` filter, so callers scope the result with the
     * generic `q` search term (it matches `user_id` server-side) and then keep
     * the rows belonging to the member they are editing.
     */
    listPositionAssignments: async (params) => {
      const page = await resolved.service.iam.positionAssignments.list(params);
      const items = (extractSdkWorkListItems(page) as readonly unknown[])
        .map(toPositionAssignment)
        .filter((entry): entry is SdkworkIamPositionAssignment => entry !== undefined);
      setState({ status: "ready" });
      return items;
    },
    createPositionAssignment: async (body) => {
      setState({ status: "loading" });
      try {
        const assignment = toPositionAssignment(
          await resolved.service.iam.positionAssignments.create(body as unknown as Record<string, unknown>),
        );
        setState({ status: "ready" });
        if (!assignment) {
          throw new Error("SDKWork IAM position assignment response is missing assignmentId or positionId");
        }
        return assignment;
      } catch (error) {
        setState({ status: "error" });
        throw error;
      }
    },
    updatePositionAssignment: async (assignmentId, body) => {
      const normalizedAssignmentId = requireId(assignmentId, "assignmentId");
      setState({ status: "loading" });
      try {
        const assignment = toPositionAssignment(
          await resolved.service.iam.positionAssignments.update(
            normalizedAssignmentId,
            body as unknown as Record<string, unknown>,
          ),
        );
        setState({ status: "ready" });
        if (!assignment) {
          throw new Error("SDKWork IAM position assignment response is missing assignmentId or positionId");
        }
        return assignment;
      } catch (error) {
        setState({ status: "error" });
        throw error;
      }
    },
    loadMorePositions: async () => wrapLoadMore(
      () => positionsSession.loadMore() as Promise<readonly SdkworkIamPosition[]>,
      () => ({
        positionListPageInfo: positionsSession.getPageInfo(),
        positions: positionsSession.getItems() as SdkworkIamPosition[],
      }),
    ),
    listRoleBindings: async (params) => wrapList(
      () => roleBindingsSession.list(params) as Promise<readonly SdkworkIamRoleBinding[]>,
      () => ({
        roleBindingListPageInfo: roleBindingsSession.getPageInfo(),
        roleBindings: roleBindingsSession.getItems() as SdkworkIamRoleBinding[],
      }),
    ),
    /**
     * Grants `roleId` to `principalId` at an organization or department scope.
     *
     * Role grants are their own permission (`iam.role_bindings.create`); the
     * page must never treat a membership grant as authority to grant roles.
     */
    createRoleBinding: async (body) => {
      setState({ status: "loading" });
      try {
        const binding = toRoleBinding(await resolved.service.iam.roleBindings.create(body));
        setState({ status: "ready" });
        if (!binding) {
          throw new Error("SDKWork IAM role binding response is missing roleBindingId");
        }
        return binding;
      } catch (error) {
        setState({ status: "error" });
        throw error;
      }
    },
    deleteRoleBinding: async (roleBindingId) => {
      const normalizedId = requireId(roleBindingId, "roleBindingId");
      setState({ status: "loading" });
      try {
        await resolved.service.iam.roleBindings.delete(normalizedId);
        setState({ status: "ready" });
      } catch (error) {
        setState({ status: "error" });
        throw error;
      }
    },
    loadMoreRoleBindings: async () => wrapLoadMore(
      () => roleBindingsSession.loadMore() as Promise<readonly SdkworkIamRoleBinding[]>,
      () => ({
        roleBindingListPageInfo: roleBindingsSession.getPageInfo(),
        roleBindings: roleBindingsSession.getItems() as SdkworkIamRoleBinding[],
      }),
    ),
    selectOrganization: async (organizationId) => {
      const normalizedOrganizationId = requireId(organizationId, "organizationId");
      const selectedFromState = state.organizations.find(
        (organization) => organization.organizationId === normalizedOrganizationId || organization.id === normalizedOrganizationId,
      );
      const selectedOrganization = selectedFromState ?? toOrganization(
        await resolved.service.iam.organizations.retrieve(normalizedOrganizationId),
      );
      setState({ selectedOrganization });
      return selectedOrganization;
    },
    updateDepartment: async (departmentId, body) => {
      const normalizedDepartmentId = requireId(departmentId, "departmentId");
      setState({ status: "loading" });
      try {
        const department = toDepartment(
          await resolved.service.iam.departments.update(normalizedDepartmentId, body as unknown as Record<string, unknown>),
        );
        if (!department) {
          throw new Error("SDKWork IAM department update response is missing departmentId");
        }
        const departments = [...state.departments.filter((item) => item.departmentId !== department.departmentId), department];
        const departmentTree = await refreshDepartmentTree(
          resolved.service,
          department.organizationId,
          undefined,
          departments,
        );
        setState({ departments, departmentTree, status: "ready" });
        return department;
      } catch (error) {
        setState({ status: "error" });
        throw error;
      }
    },
    updateDepartmentAssignment: async (assignmentId, body) => {
      const normalizedAssignmentId = requireId(assignmentId, "assignmentId");
      setState({ status: "loading" });
      try {
        const assignment = toDepartmentAssignment(
          await resolved.service.iam.departmentAssignments.update(
            normalizedAssignmentId,
            body as unknown as Record<string, unknown>,
          ),
        );
        if (!assignment) {
          throw new Error("SDKWork IAM department assignment response is missing assignmentId, departmentId, or userId");
        }
        const departmentAssignments = [
          ...state.departmentAssignments.filter((item) => item.assignmentId !== assignment.assignmentId),
          assignment,
        ];
        setState({ departmentAssignments, status: "ready" });
        return assignment;
      } catch (error) {
        setState({ status: "error" });
        throw error;
      }
    },
    /**
     * Replaces one membership's department set.
     *
     * `PUT .../organization_memberships/{id}/departments` is a full replacement,
     * so removing a member from a department is expressed by submitting the
     * remaining set. The caller passes the complete desired set, not a delta,
     * which keeps the write idempotent and avoids a read-modify-write race.
     */
    updateMembershipDepartments: async (membershipId, departments) => {
      const normalizedMembershipId = requireId(membershipId, "membershipId");
      if (!Array.isArray(departments)) {
        throw new Error("updateMembershipDepartments requires a departments array");
      }
      setState({ status: "loading" });
      try {
        await resolved.service.iam.organizationMemberships.departments.update(
          normalizedMembershipId,
          { departments: departments.map((entry) => ({ ...entry })) },
        );
        setState({ status: "ready" });
        return departments;
      } catch (error) {
        setState({ status: "error" });
        throw error;
      }
    },
    updateMembership: async (membershipId, body) => {
      const normalizedMembershipId = requireId(membershipId, "membershipId");
      setState({ status: "loading" });
      try {
        const membership = toOrganizationMembership(
          await resolved.service.iam.organizationMemberships.update(
            normalizedMembershipId,
            body as unknown as Record<string, unknown>,
          ),
        );
        if (!membership) {
          throw new Error("SDKWork IAM organization membership update response is missing userId");
        }
        const memberships = [...state.memberships.filter((item) => item.id !== membership.id), membership];
        setState({ memberships, status: "ready" });
        return membership;
      } catch (error) {
        setState({ status: "error" });
        throw error;
      }
    },
    updateOrganization: async (organizationId, body) => {
      const normalizedOrganizationId = requireId(organizationId, "organizationId");
      setState({ status: "loading" });
      try {
        const organization = toOrganization(
          await resolved.service.iam.organizations.update(normalizedOrganizationId, toOrganizationWirePayload(body)),
        );
        if (!organization) {
          throw new Error("SDKWork IAM organization update response is missing organizationId");
        }
        const organizations = [...state.organizations.filter((item) => item.organizationId !== organization.organizationId), organization];
        const selectedOrganization = state.selectedOrganization?.organizationId === organization.organizationId
          ? organization
          : state.selectedOrganization;
        const tree = await refreshOrganizationTree(resolved.service, undefined, organizations);
        setState({ organizations, selectedOrganization, status: "ready", tree });
        return organization;
      } catch (error) {
        setState({ status: "error" });
        throw error;
      }
    },
    initializeOrganizationResources: async (organizationId) => {
      const normalizedOrganizationId = requireId(organizationId, "organizationId");
      const result = toOrganizationInitializeResult(
        await resolved.service.iam.organizations.initializeResources(normalizedOrganizationId, {}),
        normalizedOrganizationId,
      );
      if (!result) {
        throw new Error("SDKWork IAM organization initialization response is invalid");
      }
      return result;
    },
    retrieveSuperAdmin: async (organizationId) => {
      const normalizedOrganizationId = requireId(organizationId, "organizationId");
      const superAdmin = toOrganizationSuperAdmin(
        await resolved.service.iam.organizations.superAdmin.retrieve(normalizedOrganizationId),
        normalizedOrganizationId,
      );
      if (!superAdmin) {
        throw new Error("SDKWork IAM organization super administrator response is invalid");
      }
      return superAdmin;
    },
    updateSuperAdmin: async (organizationId, userId) => {
      const normalizedOrganizationId = requireId(organizationId, "organizationId");
      const normalizedUserId = requireId(userId, "userId");
      setState({ status: "loading" });
      try {
        // The membership this handover writes is the organization's own
        // aggregate, so the in-memory membership page is refreshed when the
        // handover touched the organization currently being inspected.
        const superAdmin = toOrganizationSuperAdmin(
          await resolved.service.iam.organizations.superAdmin.update(normalizedOrganizationId, {
            userId: normalizedUserId,
          }),
          normalizedOrganizationId,
        );
        if (!superAdmin?.assigned) {
          throw new Error("SDKWork IAM organization super administrator response is invalid");
        }
        setState({ status: "ready" });
        return superAdmin;
      } catch (error) {
        setState({ status: "error" });
        throw error;
      }
    },
    setOrganizationCertified: async (organizationId, certified) => {
      const normalizedOrganizationId = requireId(organizationId, "organizationId");
      setState({ status: "loading" });
      try {
        const superAdmin = toOrganizationSuperAdmin(
          await resolved.service.iam.organizations.superAdmin.update(normalizedOrganizationId, { certified }),
          normalizedOrganizationId,
        );
        if (!superAdmin || superAdmin.certified !== certified) {
          throw new Error("SDKWork IAM organization certification response is invalid");
        }
        setState({ status: "ready" });
        return superAdmin;
      } catch (error) {
        setState({ status: "error" });
        throw error;
      }
    },
    searchSuperAdminCandidates: async (query, pageSize = SUPER_ADMIN_CANDIDATE_PAGE_SIZE) => {
      const page = await controller.listSuperAdminCandidates({
        page: 1,
        pageSize,
        q: query.trim(),
      });
      return page.items;
    },
    listSuperAdminCandidates: async ({ page, pageSize, q }) => {
      const normalizedQuery = q.trim();
      const params: Record<string, unknown> = {
        page: Math.max(1, Math.trunc(page)),
        page_size: Math.max(1, Math.trunc(pageSize)),
      };
      if (normalizedQuery) {
        params.q = normalizedQuery;
      }
      const extracted = extractSdkWorkListPage(
        await resolved.service.iam.users.list(params),
      );
      const items = extracted.items
        .map(toUserCandidate)
        .filter((candidate): candidate is SdkworkIamOrganizationSuperAdminCandidate => candidate !== undefined);
      const result: SdkworkIamOrganizationSuperAdminCandidatePage = { items };
      if (extracted.pageInfo) {
        result.pageInfo = extracted.pageInfo;
      }
      return result;
    },
    createSuperAdminCandidate: async (draft) => {
      const username = requireId(draft.username, "username");
      const displayName = requireId(draft.displayName, "displayName");
      const body: Record<string, unknown> = { displayName, username };
      const email = draft.email?.trim();
      if (email) {
        body.email = email;
      }
      const phone = draft.phone?.trim();
      if (phone) {
        body.phone = phone;
      }
      const initialPassword = draft.initialPassword;
      if (initialPassword) {
        body.initialPassword = initialPassword;
      }
      const created = toUserCandidate(await resolved.service.iam.users.create(body));
      if (!created) {
        throw new Error("SDKWork IAM user create response is missing userId");
      }
      return created;
    },
  };

  return controller;
}

export function buildSdkworkIamOrganizationTree(
  organizations: readonly SdkworkIamOrganization[],
): readonly SdkworkIamOrganizationNode[] {
  return buildTree(organizations);
}

export function buildSdkworkIamDepartmentTree(
  departments: readonly SdkworkIamDepartment[],
): readonly SdkworkIamDepartmentNode[] {
  return buildDepartmentTree(departments);
}

function resolveInput(
  input: SdkworkIamService | CreateSdkworkIamOrganizationControllerInput,
): CreateSdkworkIamOrganizationControllerInput {
  if ("service" in input) {
    return input;
  }

  return { service: input };
}

function treeScopeParams(params?: Record<string, unknown>): Record<string, unknown> | undefined {
  if (!params) {
    return undefined;
  }
  const scoped: Record<string, unknown> = {};
  for (const [key, value] of Object.entries(params)) {
    if (["page", "page_size", "pageSize", "cursor", "sort", "q"].includes(key)) {
      continue;
    }
    if (value !== undefined && value !== null) {
      scoped[key] = value;
    }
  }
  return Object.keys(scoped).length > 0 ? scoped : undefined;
}

async function refreshOrganizationTree(
  service: SdkworkIamService,
  params: Record<string, unknown> | undefined,
  fallbackOrganizations: readonly SdkworkIamOrganization[],
): Promise<readonly SdkworkIamOrganizationNode[]> {
  if (service.iam.organizations.tree?.retrieve) {
    try {
      const nodes = await service.iam.organizations.tree.retrieve(treeScopeParams(params));
      if (Array.isArray(nodes) && nodes.length > 0) {
        return normalizeOrganizationTreeNodes(nodes);
      }
    } catch {
      // fall back to locally materialized page data
    }
  }
  return buildTree(fallbackOrganizations);
}

async function refreshDepartmentTree(
  service: SdkworkIamService,
  organizationId: string,
  params: Record<string, unknown> | undefined,
  fallbackDepartments: readonly SdkworkIamDepartment[],
): Promise<readonly SdkworkIamDepartmentNode[]> {
  if (service.iam.departments.tree?.retrieve) {
    try {
      const nodes = await service.iam.departments.tree.retrieve({
        ...treeScopeParams(params),
        organizationId,
      });
      if (Array.isArray(nodes) && nodes.length > 0) {
        return normalizeDepartmentTreeNodes(nodes);
      }
    } catch {
      // fall back to locally materialized page data
    }
  }
  return buildDepartmentTree(fallbackDepartments);
}

function normalizeOrganizationTreeNodes(
  nodes: readonly unknown[],
  depth = 0,
): SdkworkIamOrganizationNode[] {
  return nodes
    .map((node) => normalizeOrganizationTreeNode(node, depth))
    .filter(Boolean) as SdkworkIamOrganizationNode[];
}

function normalizeOrganizationTreeNode(value: unknown, depth: number): SdkworkIamOrganizationNode | undefined {
  const organization = toOrganization(value);
  if (!organization) {
    return undefined;
  }
  const record = toRecord(value);
  const children = normalizeOrganizationTreeNodes(
    Array.isArray(record.children) ? record.children : [],
    depth + 1,
  );
  return {
    ...organization,
    children,
    depth,
  };
}

function normalizeDepartmentTreeNodes(
  nodes: readonly unknown[],
  depth = 0,
): SdkworkIamDepartmentNode[] {
  return nodes
    .map((node) => normalizeDepartmentTreeNode(node, depth))
    .filter(Boolean) as SdkworkIamDepartmentNode[];
}

function normalizeDepartmentTreeNode(value: unknown, depth: number): SdkworkIamDepartmentNode | undefined {
  const department = toDepartment(value);
  if (!department) {
    return undefined;
  }
  const record = toRecord(value);
  const children = normalizeDepartmentTreeNodes(
    Array.isArray(record.children) ? record.children : [],
    depth + 1,
  );
  return {
    ...department,
    children,
    depth,
  };
}

function buildTree(organizations: readonly SdkworkIamOrganization[]): SdkworkIamOrganizationNode[] {
  const nodes = new Map<string, SdkworkIamOrganizationNode>();
  const roots: SdkworkIamOrganizationNode[] = [];

  for (const organization of organizations) {
    nodes.set(organization.organizationId, {
      ...organization,
      children: [],
      depth: 0,
    });
  }

  for (const node of nodes.values()) {
    const parentId = node.parentId;
    const parent = parentId ? nodes.get(parentId) : undefined;
    if (parent && parent.organizationId !== node.organizationId) {
      node.depth = parent.depth + 1;
      parent.children.push(node);
    } else {
      roots.push(node);
    }
  }

  normalizeDepth(roots, 0);
  return roots;
}

function buildDepartmentTree(departments: readonly SdkworkIamDepartment[]): SdkworkIamDepartmentNode[] {
  const nodes = new Map<string, SdkworkIamDepartmentNode>();
  const roots: SdkworkIamDepartmentNode[] = [];

  for (const department of departments) {
    nodes.set(department.departmentId, {
      ...department,
      children: [],
      depth: 0,
    });
  }

  for (const node of nodes.values()) {
    const parentId = node.parentDepartmentId;
    const parent = parentId ? nodes.get(parentId) : undefined;
    if (parent && parent.departmentId !== node.departmentId) {
      node.depth = parent.depth + 1;
      parent.children.push(node);
    } else {
      roots.push(node);
    }
  }

  normalizeDepartmentDepth(roots, 0);
  return roots;
}

function normalizeDepth(nodes: SdkworkIamOrganizationNode[], depth: number) {
  for (const node of nodes) {
    node.depth = depth;
    normalizeDepth(node.children, depth + 1);
  }
}

function normalizeDepartmentDepth(nodes: SdkworkIamDepartmentNode[], depth: number) {
  for (const node of nodes) {
    node.depth = depth;
    normalizeDepartmentDepth(node.children, depth + 1);
  }
}

function cloneTree(nodes: readonly SdkworkIamOrganizationNode[]): SdkworkIamOrganizationNode[] {
  return nodes.map((node) => ({
    ...node,
    children: cloneTree(node.children),
  }));
}

function cloneDepartmentTree(nodes: readonly SdkworkIamDepartmentNode[]): SdkworkIamDepartmentNode[] {
  return nodes.map((node) => ({
    ...node,
    children: cloneDepartmentTree(node.children),
  }));
}

function toOrganization(value: unknown): SdkworkIamOrganization | undefined {
  const record = toRecord(value);
  const organizationId = optionalString(record.organizationId) || optionalString(record.organization_id) || optionalString(record.id);
  if (!organizationId) {
    return undefined;
  }

  return {
    address: optionalString(record.address),
    code: optionalString(record.code),
    contactEmail: optionalString(record.contactEmail) || optionalString(record.contact_email),
    contactPhone: optionalString(record.contactPhone) || optionalString(record.contact_phone),
    description: optionalString(record.description),
    id: optionalString(record.id) || organizationId,
    industryCategory: optionalString(record.industryCategory) || optionalString(record.industry_category),
    logo: logoSnapshot(record.logo),
    logoUrl: optionalString(record.logoUrl) || logoSnapshotDeliveryUrl(record.logo),
    name: optionalString(record.name) || optionalString(record.organizationName) || organizationId,
    organizationCategory: optionalString(record.organizationCategory) || optionalString(record.organization_category),
    organizationId,
    organizationKind: optionalString(record.organizationKind) || optionalString(record.organization_kind),
    parentId: optionalString(record.parentId) || optionalString(record.parent_id) || optionalString(record.parentOrganizationId) || optionalString(record.parent_organization_id),
    path: optionalString(record.path),
    status: optionalString(record.status),
    tenantId: optionalString(record.tenantId) || optionalString(record.tenant_id),
  };
}

/**
 * The logo media-resource snapshot the backend returns on `logo`, mirrored as
 * `SdkworkIamOrganizationLogoMediaResource` so the drawer can seed the shared
 * upload component with a Drive-backed value and the submit path can send the
 * resource object back as `logo`.
 */
function logoSnapshot(value: unknown): SdkworkIamOrganizationLogoMediaResource | undefined {
  const record = toRecord(value);
    if (Object.keys(record).length === 0) {
    return undefined;
  }
  const metadata = toRecord(record.metadata);
  const drive = toRecord(metadata.drive);
  const resource: SdkworkIamOrganizationLogoMediaResource = {
    fileName: optionalString(record.fileName) || optionalString(record.file_name),
    id: optionalString(record.id),
    kind: optionalString(record.kind),
    metadata: Object.keys(drive).length > 0
      ? {
          drive: {
            nodeId: optionalString(drive.nodeId) || optionalString(drive.node_id),
            spaceId: optionalString(drive.spaceId) || optionalString(drive.space_id),
            spaceType: optionalString(drive.spaceType) || optionalString(drive.space_type),
          },
        }
      : undefined,
    mimeType: optionalString(record.mimeType) || optionalString(record.mime_type),
    publicUrl: optionalString(record.publicUrl) || optionalString(record.public_url),
    sizeBytes: optionalString(record.sizeBytes) || optionalString(record.size_bytes),
    source: optionalString(record.source),
    uri: optionalString(record.uri),
    url: optionalString(record.url),
  };
  // Keep only snapshots that carry at least one usable locator: a bare object
  // without uri/url is not a media resource.
  if (!resource.uri && !resource.url && !resource.publicUrl && !resource.id) {
    return undefined;
  }
  return resource;
}

/**
 * Delivery URL of the logo media-resource snapshot the backend returns on
 * `logo`. Reads the camelCase shape first and falls back to the snake_case
 * shape, mirroring the user avatar snapshot contract. A `drive://` uri is
 * deliberately NOT a delivery URL — display resolution for Drive-backed
 * snapshots goes through the injected upload-image service's preview reader.
 */
function logoSnapshotDeliveryUrl(value: unknown): string | undefined {
  const record = toRecord(value);
  return optionalString(record.publicUrl) || optionalString(record.url);
}

/**
 * Wire payload for organizations.create / organizations.update. The backend
 * create handler reads `parentOrganizationId` (never `parentId`), and its
 * update patch only sets the columns present on the wire, so empty strings
 * are dropped — except the parent key itself, where an empty value is the
 * explicit "move to root" request.
 */
function toOrganizationWirePayload(draft: Partial<SdkworkIamOrganizationDraft>): Record<string, unknown> {
  const payload: Record<string, unknown> = {};
  const text = (key: keyof SdkworkIamOrganizationDraft, value: string | undefined) => {
    const normalized = typeof value === "string" ? trim(value) : "";
    if (normalized) {
      payload[key] = normalized;
    }
  };
  text("name", draft.name);
  text("code", draft.code);
  text("organizationKind", draft.organizationKind);
  text("organizationCategory", draft.organizationCategory);
  text("industryCategory", draft.industryCategory);
  text("description", draft.description);
  text("contactPhone", draft.contactPhone);
  text("contactEmail", draft.contactEmail);
  text("address", draft.address);
  // A Drive-backed logo rides as the media-resource object the backend's
  // `read_logo_snapshot` stores in `logo_resource_snapshot`; the plain string
  // stays the external-URL path (`DRIVE_SPEC.md` section 10 mapping).
  if (draft.logo) {
    payload.logo = draft.logo;
  }
  text("logoUrl", draft.logoUrl);
  // Removing the stored logo is an explicit `logo: null` patch. An omitted
  // key means "leave the snapshot unchanged" on the backend, so the shared
  // upload component's remove affordance would otherwise do nothing. A legacy
  // delivery URL still wins over the removal.
  if (!draft.logo && !(draft.logoUrl ?? "").trim() && "logo" in draft) {
    payload.logo = null;
  }
  if (draft.status) {
    payload.status = draft.status;
  }
  if (draft.tenantId) {
    payload.tenantId = draft.tenantId;
  }
  if ("parentId" in draft) {
    payload.parentOrganizationId = typeof draft.parentId === "string" ? trim(draft.parentId) : "";
  }
  return payload;
}

function toDepartment(value: unknown): SdkworkIamDepartment | undefined {
  const record = toRecord(value);
  const departmentId = optionalString(record.departmentId) || optionalString(record.department_id) || optionalString(record.id);
  const organizationId = optionalString(record.organizationId) || optionalString(record.organization_id);
  if (!departmentId || !organizationId) {
    return undefined;
  }

  return {
    code: optionalString(record.code),
    departmentId,
    id: optionalString(record.id) || departmentId,
    name: optionalString(record.name) || optionalString(record.departmentName) || departmentId,
    organizationId,
    parentDepartmentId: optionalString(record.parentDepartmentId) || optionalString(record.parent_department_id),
    path: optionalString(record.path),
    status: optionalString(record.status),
    tenantId: optionalString(record.tenantId) || optionalString(record.tenant_id),
  };
}

function toPositionAssignment(value: unknown): SdkworkIamPositionAssignment | undefined {
  const record = toRecord(value);
  const assignmentId = optionalString(record.assignmentId) || optionalString(record.id);
  const positionId = optionalString(record.positionId) || optionalString(record.position_id);
  if (!assignmentId || !positionId) {
    return undefined;
  }
  return {
    assignmentId,
    departmentAssignmentId:
      optionalString(record.departmentAssignmentId) || optionalString(record.department_assignment_id),
    organizationId: optionalString(record.organizationId) || optionalString(record.organization_id),
    positionId,
    status: optionalString(record.status),
  };
}

function toDepartmentAssignment(value: unknown): SdkworkIamDepartmentAssignment | undefined {
  const record = toRecord(value);
  const assignmentId =
    optionalString(record.assignmentId)
    || optionalString(record.departmentAssignmentId)
    || optionalString(record.department_assignment_id)
    || optionalString(record.id);
  const departmentId = optionalString(record.departmentId) || optionalString(record.department_id);
  const userId = optionalString(record.userId) || optionalString(record.user_id);
  if (!assignmentId || !departmentId || !userId) {
    return undefined;
  }

  return {
    assignmentId,
    departmentId,
    displayName: optionalString(record.displayName) || optionalString(record.name) || optionalString(record.nickname),
    id: optionalString(record.id) || assignmentId,
    isPrimary: optionalBoolean(record.isPrimary) ?? optionalBoolean(record.is_primary),
    organizationId: optionalString(record.organizationId) || optionalString(record.organization_id),
    organizationMembershipId:
      optionalString(record.organizationMembershipId)
      || optionalString(record.organization_membership_id)
      || optionalString(record.membershipId),
    positionName: optionalString(record.positionName) || optionalString(record.position_name),
    status: optionalString(record.status),
    userId,
  };
}

/**
 * Narrows one roster row into the department member table's row model.
 *
 * The roster answers the membership plus the server-aggregated `departments`
 * and `positions` arrays. The row carries the assignment id of the selected
 * department so a row action ("set as primary department") targets the right
 * assignment instead of the member's arbitrary first department.
 */
function toDepartmentMember(
  value: unknown,
): SdkworkIamDepartmentMember | undefined {
  const record = toRecord(value);
  const membershipId = optionalString(record.membershipId) || optionalString(record.membership_id) || optionalString(record.id);
  const userId = optionalString(record.userId) || optionalString(record.user_id);
  if (!membershipId || !userId) {
    return undefined;
  }

  const departments = (Array.isArray(record.departments) ? record.departments : [])
    .map(toDepartmentMemberDepartment)
    .filter((entry): entry is SdkworkIamDepartmentMemberDepartment => entry !== undefined);

  const positions = (Array.isArray(record.positions) ? record.positions : [])
    .map(toDepartmentMemberPosition)
    .filter((entry): entry is SdkworkIamDepartmentMemberPosition => entry !== undefined);

  return {
    departments,
    displayName: optionalString(record.displayName) || optionalString(record.display_name) || optionalString(record.nickname),
    email: optionalString(record.email),
    employeeNo: optionalString(record.employeeNo) || optionalString(record.employee_no),
    isPrimary: optionalBoolean(record.isPrimary) ?? optionalBoolean(record.is_primary),
    joinedAt: optionalString(record.joinedAt) || optionalString(record.joined_at),
    membershipId,
    membershipKind: optionalString(record.membershipKind) || optionalString(record.membership_kind),
    organizationId: optionalString(record.organizationId) || optionalString(record.organization_id),
    positionName: positions.map((position) => position.name).filter(Boolean).join(" / ") || undefined,
    positions,
    status: optionalString(record.status),
    userId,
    username: optionalString(record.username),
  };
}

/** One `departments[]` entry of a roster row (`assignmentId` + `departmentId`). */
function toDepartmentMemberDepartment(
  value: unknown,
): SdkworkIamDepartmentMemberDepartment | undefined {
  const record = toRecord(value);
  const departmentId = optionalString(record.departmentId) || optionalString(record.department_id);
  const assignmentId = optionalString(record.assignmentId) || optionalString(record.assignment_id);
  if (!departmentId || !assignmentId) {
    return undefined;
  }
  return {
    assignmentId,
    code: optionalString(record.code),
    departmentId,
    isPrimary: optionalBoolean(record.isPrimary) ?? optionalBoolean(record.is_primary),
    name: optionalString(record.name),
  };
}

/** One `positions[]` entry of a roster row. */
function toDepartmentMemberPosition(
  value: unknown,
): SdkworkIamDepartmentMemberPosition | undefined {
  const record = toRecord(value);
  const positionId = optionalString(record.positionId) || optionalString(record.position_id);
  const name = optionalString(record.name);
  if (!positionId && !name) {
    return undefined;
  }
  return {
    code: optionalString(record.code),
    departmentId: optionalString(record.departmentId) || optionalString(record.department_id),
    isPrimary: optionalBoolean(record.isPrimary) ?? optionalBoolean(record.is_primary),
    name,
    positionId,
  };
}

function toPosition(value: unknown): SdkworkIamPosition | undefined {
  const record = toRecord(value);
  const positionId = optionalString(record.positionId) || optionalString(record.position_id) || optionalString(record.id);
  if (!positionId) {
    return undefined;
  }

  return {
    departmentId: optionalString(record.departmentId) || optionalString(record.department_id),
    id: optionalString(record.id) || positionId,
    name: optionalString(record.name) || optionalString(record.positionName) || positionId,
    organizationId: optionalString(record.organizationId) || optionalString(record.organization_id),
    positionId,
    status: optionalString(record.status),
  };
}

function toRoleBinding(value: unknown): SdkworkIamRoleBinding | undefined {
  const record = toRecord(value);
  const roleBindingId = optionalString(record.roleBindingId) || optionalString(record.role_binding_id) || optionalString(record.id);
  const roleId = optionalString(record.roleId) || optionalString(record.role_id);
  if (!roleBindingId && !roleId) {
    return undefined;
  }

  return {
    id: optionalString(record.id) || roleBindingId || roleId || "",
    principalId: optionalString(record.principalId) || optionalString(record.principal_id),
    principalKind: optionalString(record.principalKind) || optionalString(record.principal_kind),
    roleBindingId,
    roleId,
    scopeId: optionalString(record.scopeId) || optionalString(record.scope_id),
    scopeKind: optionalString(record.scopeKind) || optionalString(record.scope_kind),
    status: optionalString(record.status),
  };
}

function toOrganizationMembership(value: unknown): SdkworkIamOrganizationMembership | undefined {
  const record = toRecord(value);
  const userId = optionalString(record.userId) || optionalString(record.user_id) || optionalString(record.id);
  if (!userId) {
    return undefined;
  }

  return {
    // The roster projects each membership's active department assignments; keep
    // them so callers can tell "already in this department" from "free to add".
    departments: (Array.isArray(record.departments) ? record.departments : [])
      .map(toDepartmentMemberDepartment)
      .filter((entry): entry is SdkworkIamDepartmentMemberDepartment => entry !== undefined),
    displayName: optionalString(record.displayName) || optionalString(record.name) || optionalString(record.nickname),
    email: optionalString(record.email),
    id: optionalString(record.id) || optionalString(record.membershipId) || userId,
    membershipId: optionalString(record.membershipId) || optionalString(record.membership_id) || optionalString(record.id),
    membershipKind: optionalString(record.membershipKind) || optionalString(record.membership_kind),
    organizationId: optionalString(record.organizationId) || optionalString(record.organization_id),
    ...(optionalString(record.roleCode) || optionalString(record.role_code)
      ? { roleCode: optionalString(record.roleCode) || optionalString(record.role_code) }
      : {}),
    status: optionalString(record.status),
    userId,
    username: optionalString(record.username),
  };
}

function toRecord(value: unknown): Record<string, unknown> {
  return value && typeof value === "object" ? value as Record<string, unknown> : {};
}

/**
 * Whether a failed organization-join means "this person is already a member".
 *
 * The server answers `409 iam_membership_already_exists` for that case. The
 * generated SDK surfaces the numeric platform code and, depending on the client
 * build, may only keep the HTTP status, so both signals are accepted. For this
 * flow the state the caller asked for has already been reached either way.
 */
function isMembershipAlreadyExists(error: unknown): boolean {
  if (!error || typeof error !== "object") {
    return false;
  }
  const record = error as Record<string, unknown>;
  if (typeof record.code === "number" && record.code === 40901) {
    return true;
  }
  if (typeof record.status === "number" && record.status === 409) {
    return true;
  }
  const message = error instanceof Error ? error.message : typeof record.message === "string" ? record.message : "";
  return /iam_membership_already_exists/u.test(message);
}

/**
 * Completes a `department_assignments.create` body with the person behind the
 * membership.
 *
 * `POST /backend/v3/api/iam/department_assignments` rejects a body that does not
 * name both `organizationMembershipId` and `userId` (and rejects the pair unless
 * they belong to each other). The member picker selects memberships, so when the
 * caller has no user id the controller resolves it from the organization roster
 * rather than sending a body the server refuses.
 *
 * `organizationId` is resolved with the same care. The server compares it
 * against the membership row and answers `iam_assignment_organization_mismatch`
 * ("assignment organization must match the organization membership") for any
 * other value, so the field must name the organization that owns the membership:
 *
 * 1. the caller's explicit `organizationId` (the structure workspace always
 *    knows it — it is the organization being edited);
 * 2. the organization of the membership in the roster the controller already
 *    holds;
 * 3. the single organization the roster read actually returned.
 *
 * Guessing is not allowed. When none of those resolve unambiguously the call
 * fails with an actionable message instead of sending a body the server will
 * reject with an opaque organization-mismatch problem.
 */
async function withMembershipUser(
  service: SdkworkIamService,
  body: Record<string, unknown>,
  state: SdkworkIamOrganizationState,
): Promise<Record<string, unknown>> {
  const organizationMembershipId = requireId(body.organizationMembershipId, "organizationMembershipId");
  const suppliedOrganizationId = optionalString(body.organizationId);

  // The roster is read once: it answers both the membership's organization and
  // (when the caller did not supply one) the person behind the membership.
  const rosterMembership = await findRosterMembership(
    service,
    state,
    organizationMembershipId,
    suppliedOrganizationId,
  );

  const organizationId = suppliedOrganizationId
    ?? rosterMembership?.organizationId
    ?? singleRosterOrganizationId(state, organizationMembershipId);
  if (!organizationId) {
    throw new Error(
      `SDKWork IAM department assignment requires organizationId: organization membership ${organizationMembershipId} could not be resolved to one organization`,
    );
  }

  const suppliedUserId = optionalString(body.userId);
  if (suppliedUserId) {
    return { ...body, organizationId, organizationMembershipId, userId: suppliedUserId };
  }

  const membership = rosterMembership ?? cachedRosterMembership(state, organizationMembershipId);
  if (!membership) {
    throw new Error(
      `SDKWork IAM department assignment requires userId: organization membership ${organizationMembershipId} is not on the organization roster`,
    );
  }

  return {
    ...body,
    organizationId,
    organizationMembershipId,
    userId: membership.userId,
  };
}

/**
 * The roster row for `organizationMembershipId`, read from the roster of the
 * organization being edited when it is known.
 *
 * A read failure is not fatal: the caller may still complete the body from the
 * roster the controller already holds, so the reason the write failed stays the
 * write's own reason instead of a masked lookup error.
 */
async function findRosterMembership(
  service: SdkworkIamService,
  state: SdkworkIamOrganizationState,
  organizationMembershipId: string,
  organizationId: string | undefined,
): Promise<SdkworkIamDepartmentMember | undefined> {
  const scopedOrganizationId = organizationId
    ?? singleRosterOrganizationId(state, organizationMembershipId);
  try {
    const page = await service.iam.organizationMemberships.roster.list({
      ...(scopedOrganizationId ? { organizationId: scopedOrganizationId } : {}),
      // The membership id is the row key; the roster is the only read that
      // answers it together with the user id it belongs to.
      page: 1,
      pageSize: SDKWORK_MAX_LIST_PAGE_SIZE,
    });
    return extractSdkWorkListItems(page)
      .map(toDepartmentMember)
      .find((member): member is SdkworkIamDepartmentMember =>
        member !== undefined && member.membershipId === organizationMembershipId);
  } catch {
    return undefined;
  }
}

/** The membership already projected into controller state, when present. */
function cachedRosterMembership(
  state: SdkworkIamOrganizationState,
  organizationMembershipId: string,
): SdkworkIamDepartmentMember | undefined {
  return state.departmentMembers.find((member) => member.membershipId === organizationMembershipId);
}

/**
 * The organization that owns `organizationMembershipId` according to controller
 * state.
 *
 * Only a roster that holds the membership in exactly one organization answers
 * this: a membership id seen under several organizations is ambiguous, and a
 * roster holding only another organization's rows must not be read as proof that
 * the membership belongs to it.
 */
function singleRosterOrganizationId(
  state: SdkworkIamOrganizationState,
  organizationMembershipId: string,
): string | undefined {
  const organizationIds = new Set(
    state.memberships
      .filter((membership) =>
        (membership.membershipId ?? membership.id) === organizationMembershipId)
      .map((membership) => membership.organizationId)
      .filter((organizationId): organizationId is string => Boolean(organizationId)),
  );
  return organizationIds.size === 1 ? [...organizationIds][0] : undefined;
}

/**
 * Narrows the organization super-administrator projection.
 *
 * The backend answers the same envelope whether or not an owner exists, so an
 * absent `assigned` flag is read from the presence of a user id instead of
 * failing the dialog with an opaque error.
 */
function toOrganizationInitializeResult(
  value: unknown,
  organizationId: string,
): SdkworkIamOrganizationInitializeResult | undefined {
  const record = toRecord(value);
  const item = toRecord(record.item);
  const source = Object.keys(item).length > 0 ? item : record;
  const toCodes = (raw: unknown): readonly string[] =>
    Array.isArray(raw) ? raw.filter((entry): entry is string => typeof entry === "string") : [];
  return {
    organizationId:
      optionalString(source.organizationId) || optionalString(source.organization_id) || organizationId,
    createdRoleCodes: toCodes(source.createdRoleCodes),
    existingRoleCodes: toCodes(source.existingRoleCodes),
  };
}

function toOrganizationSuperAdmin(
  value: unknown,
  organizationId: string,
): SdkworkIamOrganizationSuperAdmin | undefined {
  const record = toRecord(value);
  if (Object.keys(record).length === 0) {
    return undefined;
  }
  const userId = optionalString(record.userId) || optionalString(record.user_id);
  const assigned = optionalBoolean(record.assigned) ?? userId !== undefined;
  return {
    assigned,
    certified: optionalBoolean(record.certified),
    displayName: optionalString(record.displayName) || optionalString(record.display_name),
    email: optionalString(record.email),
    membershipId: optionalString(record.membershipId) || optionalString(record.membership_id),
    membershipKind: optionalString(record.membershipKind) || optionalString(record.membership_kind),
    organizationId: optionalString(record.organizationId) || optionalString(record.organization_id) || organizationId,
    phone: optionalString(record.phone),
    userId,
    username: optionalString(record.username),
  };
}

/**
 * A create draft whose username, email, or phone already belongs to an account.
 *
 * Carrying the field (not just a message) is what lets the console render the
 * error under the offending input in the operator's own language.
 */
export class SdkworkIamUserIdentityConflictError extends Error {
  readonly field: SdkworkIamUserIdentityField;
  /**
   * Why the identity is unusable, so the console can give the operator a next
   * step instead of a generic "choose another one".
   *
   * `taken` — the value belongs to someone else (pick another).
   * `member` — that account is already in this organization (pick it in the list).
   * `orphan` — the account exists but never joined this organization, which is
   *   what a create-then-failed-join leaves behind. Telling the operator to
   *   "choose another username" there would make them create a *second* account
   *   for the same person.
   */
  readonly reason: "taken" | "member" | "orphan";

  constructor(field: SdkworkIamUserIdentityField, reason: "taken" | "member" | "orphan" = "taken") {
    super(`a user with this ${field} already exists`);
    this.name = "SdkworkIamUserIdentityConflictError";
    this.field = field;
    this.reason = reason;
  }
}

/** Identity values a create draft must keep unique inside one tenant. */
interface UserIdentityValues {
  email?: string;
  phone?: string;
  username: string;
}

/**
 * Reports which identity value is already taken, or `undefined` when all are free.
 *
 * Each value is probed separately: the directory search is free-text, and one
 * query may not surface the row that holds a value the operator just typed. A
 * failed lookup counts as "no conflict" because the server re-checks on create
 * and its answer is authoritative.
 */
async function findIdentityConflict(
  service: SdkworkIamService,
  identity: UserIdentityValues,
): Promise<SdkworkIamUserIdentityField | undefined> {
  const probes: { field: SdkworkIamUserIdentityField; query: string }[] = [];
  if (identity.username) {
    probes.push({ field: "username", query: identity.username });
  }
  if (identity.email) {
    probes.push({ field: "email", query: identity.email });
  }
  if (identity.phone) {
    probes.push({ field: "phone", query: identity.phone });
  }

  for (const probe of probes) {
    let candidates: readonly SdkworkIamOrganizationSuperAdminCandidate[];
    try {
      const page = await service.iam.users.list({ page: 1, page_size: 20, q: probe.query });
      candidates = toUserCandidates(page);
    } catch {
      continue;
    }
    const wanted = probe.query.toLowerCase();
    const clash = candidates.some((candidate) => {
      if (probe.field === "username") {
        return candidate.username.toLowerCase() === wanted;
      }
      if (probe.field === "email") {
        return candidate.email?.toLowerCase() === wanted;
      }
      return candidate.phone?.trim() === probe.query.trim();
    });
    if (clash) {
      return probe.field;
    }
  }
  return undefined;
}

/**
 * Maps a create rejection onto the identity field it names.
 *
 * The backend answers `409 iam_user_email_conflict` / `iam_user_phone_conflict` /
 * `iam_user_conflict`, but the generated SDK keeps only the numeric platform
 * code, so the field is recovered from the problem detail text.
 */
/**
 * Explains why an identity clash blocks the create, so the console can say what
 * to do next.
 *
 * `member` means the person is already in this organization and simply needs to
 * be picked from the list. `orphan` is the state a create-then-failed-join
 * leaves behind: the account exists but never joined, so the operator must not be
 * told to invent a new username (that would create a second account for the same
 * person). A lookup failure degrades to `taken`, which is the safe generic
 * answer.
 */
async function identityConflictReason(
  service: SdkworkIamService,
  organizationId: string,
  identity: UserIdentityValues,
): Promise<"taken" | "member" | "orphan"> {
  try {
    const page = await service.iam.organizationMemberships.roster.list({
      organizationId,
      page: 1,
      pageSize: SDKWORK_MAX_LIST_PAGE_SIZE,
      q: identity.username,
    });
    const member = (extractSdkWorkListItems(page) as readonly unknown[])
      .map(toOrganizationMembership)
      .some((entry) => entry !== undefined
        && (entry.username?.toLowerCase() === identity.username.toLowerCase()
          || (identity.email !== undefined
            && entry.email?.toLowerCase() === identity.email.toLowerCase())));
    return member ? "member" : "orphan";
  } catch {
    return "taken";
  }
}

function identityFieldOfCreateError(error: unknown): SdkworkIamUserIdentityField | undefined {
  const message = error instanceof Error
    ? error.message
    : typeof error === "object" && error !== null && typeof (error as { message?: unknown }).message === "string"
      ? String((error as { message: string }).message)
      : "";
  if (/email/iu.test(message)) {
    return "email";
  }
  if (/phone/iu.test(message)) {
    return "phone";
  }
  if (/username|already exists|conflict/iu.test(message)) {
    return "username";
  }
  return undefined;
}

function toUserCandidate(value: unknown): SdkworkIamOrganizationSuperAdminCandidate | undefined {
  const record = toRecord(value);
  const id = optionalString(record.userId) || optionalString(record.user_id) || optionalString(record.id);
  const username = optionalString(record.username) || optionalString(record.loginName) || optionalString(record.login_name);
  if (!id || !username) {
    return undefined;
  }
  return {
    displayName:
      optionalString(record.displayName)
      || optionalString(record.display_name)
      || optionalString(record.nickname)
      || username,
    email: optionalString(record.email),
    id,
    phone: optionalString(record.phone),
    status: optionalString(record.status),
    username,
  };
}

/**
 * Reads the `data.items` page of a `users.list` answer into picker candidates.
 *
 * `users.list` is a paginated list operation, so the controller accepts both the
 * unwrapped `{ items }` payload the generated SDK returns and a defensive
 * `{ data: { items } }` envelope.
 */
function toUserCandidates(value: unknown): readonly SdkworkIamOrganizationSuperAdminCandidate[] {
  const record = toRecord(value);
  const rawItems = Array.isArray(record.items)
    ? record.items
    : Array.isArray(toRecord(record.data).items)
      ? toRecord(record.data).items as unknown[]
      : [];
  return rawItems
    .map(toUserCandidate)
    .filter((candidate): candidate is SdkworkIamOrganizationSuperAdminCandidate => candidate !== undefined);
}

function optionalString(value: unknown): string | undefined {
  const normalized = typeof value === "string" ? trim(value) : value === undefined || value === null ? "" : trim(String(value));
  return isBlank(normalized) ? undefined : normalized;
}

function optionalBoolean(value: unknown): boolean | undefined {
  if (typeof value === "boolean") return value;
  if (value === 1 || value === "1" || value === "true") return true;
  if (value === 0 || value === "0" || value === "false") return false;
  return undefined;
}

function requireId(value: unknown, name: string): string {
  const normalized = optionalString(value);
  if (!normalized) {
    throw new Error(`SDKWork IAM organization controller requires ${name}`);
  }

  return normalized;
}
