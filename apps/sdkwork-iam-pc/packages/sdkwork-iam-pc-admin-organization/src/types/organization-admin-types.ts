import type { DriveUploadImageService } from "@sdkwork/drive-upload-image-core";
import type { ReactNode } from "react";

import type { SdkWorkPageInfo } from "@sdkwork/iam-contracts";
import type { SdkworkIamService } from "@sdkwork/iam-service";

/**
 * The organization logo media-resource snapshot (`iam_organization.logo_resource_snapshot`).
 *
 * Mirrors the user avatar resource contract: a Drive-backed resource carries
 * `source: "drive"`, the `drive://` uri, and the `metadata.drive` identity
 * block, while a plain external delivery URL is wrapped by the backend into
 * the same object shape.
 */
export interface SdkworkIamOrganizationLogoMediaResource {
  access?: { expiresAt?: string; visibility?: string };
  fileName?: string;
  id?: string;
  kind?: string;
  metadata?: { drive?: { nodeId?: string; spaceId?: string; spaceType?: string } };
  mimeType?: string;
  publicUrl?: string;
  sizeBytes?: string;
  source?: string;
  uri?: string;
  url?: string;
}

export interface SdkworkIamOrganizationDraft {
  address?: string;
  code?: string;
  contactEmail?: string;
  contactPhone?: string;
  description?: string;
  industryCategory?: string;
  /** Drive-backed logo media resource uploaded through the shared component. */
  logo?: SdkworkIamOrganizationLogoMediaResource;
  /**
   * Legacy external delivery URL. Read-only: legacy records keep their value,
   * but the drawer only mutates the logo through the shared upload component.
   */
  logoUrl?: string;
  name: string;
  organizationCategory?: string;
  organizationKind?: string;
  parentId?: string;
  status?: string;
  tenantId?: string;
}

export interface SdkworkIamDepartmentDraft {
  code?: string;
  name: string;
  organizationId: string;
  parentDepartmentId?: string;
  status?: string;
}

export interface SdkworkIamOrganizationMembershipDraft {
  membershipKind?: string;
  roleCode?: string;
  status?: string;
  userId: string;
}

/**
 * A person the operator adds to the organization from the member picker.
 *
 * The backend has no single "new member" operation: it creates the account
 * (`users.create`, at least one identity field) and then the organization
 * membership (`organizationMemberships.create`, which answers only
 * `membershipId`). The controller performs both and answers the resulting
 * membership so the picker can select it immediately.
 */
export interface SdkworkIamOrganizationMemberCandidateDraft {
  displayName: string;
  username: string;
  email?: string;
  /**
   * Operator-issued login password (8-64 characters).
   *
   * `users.create` only writes the `password` credential when this is present;
   * without it the account exists but cannot use the password grant until an
   * operator sets one or the person completes a verified reset. The member
   * picker therefore requires a password or a code-login contact.
   */
  initialPassword?: string;
  phone?: string;
}

/** Which identity field a create conflict is about. */
export type SdkworkIamUserIdentityField = "username" | "email" | "phone";
export interface SdkworkIamDepartmentAssignmentDraft {
  departmentId: string;
  isPrimary?: boolean;
  /**
   * Organization that owns the membership being assigned.
   *
   * The server rejects the write with `iam_assignment_organization_mismatch`
   * whenever this value disagrees with the membership row, so a host that knows
   * the organization (the structure workspace always does) must pass it instead
   * of leaving the controller to infer it.
   */
  organizationId?: string;
  organizationMembershipId: string;
  /**
   * Person behind the membership.
   *
   * `POST /backend/v3/api/iam/department_assignments` validates that the
   * membership id and the user id name the same active membership
   * ("organizationId, userId, departmentId, and organizationMembershipId are
   * required"), so the membership id alone is not a complete create payload.
   */
  userId?: string;
}

export interface SdkworkIamDepartmentAssignmentUpdateDraft {
  isPrimary: boolean;
}

export interface SdkworkIamOrganization {
  address?: string;
  code?: string;
  contactEmail?: string;
  contactPhone?: string;
  description?: string;
  id: string;
  industryCategory?: string;
  /** Raw logo media-resource snapshot the backend returns on `logo`. */
  logo?: SdkworkIamOrganizationLogoMediaResource;
  /** Delivery/display URL resolved from the snapshot (or the plain `logoUrl`). */
  logoUrl?: string;
  name: string;
  organizationCategory?: string;
  organizationId: string;
  organizationKind?: string;
  parentId?: string;
  path?: string;
  status?: string;
  tenantId?: string;
}

export interface SdkworkIamOrganizationMembership {
  /**
   * Departments this member is currently assigned to.
   *
   * The roster projection answers it, and the member picker needs it to refuse
   * rows that already belong to the department being edited instead of letting
   * the insert collide with the assignment unique key.
   */
  departments?: readonly SdkworkIamDepartmentMemberDepartment[];
  displayName?: string;
  email?: string;
  id: string;
  membershipId?: string;
  membershipKind?: string;
  organizationId?: string;
  roleCode?: string;
  status?: string;
  userId: string;
  username?: string;
}

export interface SdkworkIamDepartment {
  code?: string;
  departmentId: string;
  id: string;
  name: string;
  organizationId: string;
  parentDepartmentId?: string;
  path?: string;
  status?: string;
  tenantId?: string;
}

export interface SdkworkIamDepartmentNode extends SdkworkIamDepartment {
  children: SdkworkIamDepartmentNode[];
  depth: number;
}

export interface SdkworkIamDepartmentAssignment {
  assignmentId: string;
  departmentId: string;
  displayName?: string;
  id: string;
  isPrimary?: boolean;
  organizationId?: string;
  organizationMembershipId?: string;
  positionName?: string;
  status?: string;
  userId: string;
}

/**
 * One organization member as the personnel roster projects them.
 *
 * This is the department member table's row model. The roster is the only
 * backend read that is scoped *by department* and carries the person behind the
 * membership: `GET /backend/v3/api/iam/organization_memberships/roster` joins
 * the membership to `iam_user` and aggregates the member's active departments,
 * positions, and role bindings server-side. Reading
 * `GET /backend/v3/api/iam/department_assignments` instead returns bare
 * assignment rows for the whole tenant, which is why a department selection
 * could never narrow the table.
 */
export interface SdkworkIamDepartmentMember {
  /** Every active department assignment of the member, primary first. */
  departments: readonly SdkworkIamDepartmentMemberDepartment[];
  displayName?: string;
  email?: string;
  employeeNo?: string;
  /** Assignment id inside the selected department; the row identity for actions. */
  departmentAssignmentId?: string;
  isPrimary?: boolean;
  joinedAt?: string;
  membershipId: string;
  membershipKind?: string;
  organizationId?: string;
  /** Display-joined position names of the member inside the selected department. */
  positionName?: string;
  positions: readonly SdkworkIamDepartmentMemberPosition[];
  status?: string;
  userId: string;
  username?: string;
}

export interface SdkworkIamDepartmentMemberDepartment {
  assignmentId: string;
  code?: string;
  departmentId: string;
  isPrimary?: boolean;
  name?: string;
}

export interface SdkworkIamDepartmentMemberPosition {
  code?: string;
  departmentId?: string;
  isPrimary?: boolean;
  name?: string;
  positionId?: string;
}

/**
 * One position held by a member inside a specific department assignment.
 *
 * `departmentAssignmentId` is the join key the server requires: a position is
 * granted per department, not globally, so the same person can hold different
 * positions in different departments.
 */
export interface SdkworkIamPositionAssignment {
  assignmentId: string;
  departmentAssignmentId?: string;
  organizationId?: string;
  positionId: string;
  status?: string;
}

export interface SdkworkIamPosition {  departmentId?: string;
  id: string;
  name: string;
  organizationId?: string;
  positionId: string;
  status?: string;
}

export interface SdkworkIamRoleBinding {
  id: string;
  principalId?: string;
  principalKind?: string;
  roleBindingId?: string;
  roleId?: string;
  scopeId?: string;
  scopeKind?: string;
  status?: string;
}

export interface SdkworkIamOrganizationNode extends SdkworkIamOrganization {
  children: SdkworkIamOrganizationNode[];
  depth: number;
}

/**
 * One organization's super administrator.
 *
 * The backend projects the organization's single active `owner` membership: that
 * membership is what makes the person login-eligible for
 * `login_scope = "ORGANIZATION"` (`IAM_SPEC.md` section 5.1), and the
 * organization-scoped `org_admin` role that ships with it is what makes the
 * resulting enterprise session able to manage the organization.
 */
export interface SdkworkIamOrganizationSuperAdmin {
  /** Server snapshot of the organization's enterprise console certification. */
  certified?: boolean;
  /** False when the organization has no active `owner` membership yet. */
  assigned: boolean;
  displayName?: string | null;
  email?: string | null;
  membershipId?: string | null;
  membershipKind?: string | null;
  organizationId: string;
  phone?: string | null;
  userId?: string | null;
  username?: string | null;
}

/** One selectable user in the super-administrator picker. */
export interface SdkworkIamOrganizationSuperAdminCandidate {
  displayName: string;
  email?: string | null;
  id: string;
  phone?: string | null;
  status?: string | null;
  username: string;
}

export interface SdkworkIamOrganizationSuperAdminCandidatePage {
  items: readonly SdkworkIamOrganizationSuperAdminCandidate[];
  pageInfo?: SdkWorkPageInfo;
}

/**
 * Minimal user record the picker creates for a person who is not registered yet.
 *
 * Only the backend-required identity fields plus the two optional contact
 * channels are collected; the initial password is optional because an operator
 * without a password channel can still create the account and let the person set
 * one through the standard reset flow.
 */
export interface SdkworkIamOrganizationSuperAdminUserDraft {
  displayName: string;
  email?: string;
  initialPassword?: string;
  phone?: string;
  username: string;
}

export interface SdkworkIamOrganizationState {
  departmentMemberListPageInfo?: SdkWorkPageInfo;
  departmentMembers: readonly SdkworkIamDepartmentMember[];
  departmentAssignmentListPageInfo?: SdkWorkPageInfo;
  departmentAssignments: readonly SdkworkIamDepartmentAssignment[];
  departments: readonly SdkworkIamDepartment[];
  departmentListPageInfo?: SdkWorkPageInfo;
  departmentTree: readonly SdkworkIamDepartmentNode[];
  lastError?: string;
  memberships: readonly SdkworkIamOrganizationMembership[];
  membershipListPageInfo?: SdkWorkPageInfo;
  organizations: readonly SdkworkIamOrganization[];
  organizationListPageInfo?: SdkWorkPageInfo;
  positions: readonly SdkworkIamPosition[];
  positionListPageInfo?: SdkWorkPageInfo;
  roleBindings: readonly SdkworkIamRoleBinding[];
  roleBindingListPageInfo?: SdkWorkPageInfo;
  selectedOrganization?: SdkworkIamOrganization;
  status: "idle" | "loading" | "ready" | "error";
  tree: readonly SdkworkIamOrganizationNode[];
}

export interface CreateSdkworkIamOrganizationControllerInput {
  selectedOrganizationId?: string;
  service: SdkworkIamService;
}

export interface SdkworkIamOrganizationInitializeResult {
  organizationId: string;
  createdRoleCodes: readonly string[];
  existingRoleCodes: readonly string[];
}

export interface SdkworkIamOrganizationController {
  addMembership(organizationId: string, body: SdkworkIamOrganizationMembershipDraft | Record<string, unknown>): Promise<SdkworkIamOrganizationMembership>;
  /**
   * Creates a not-yet-registered person and joins them to the organization.
   *
   * Used by the department member picker's "add person" action: the account
   * create and the membership create stay separately visible in the resolved
   * membership, so a partially-created person is retryable instead of hidden.
   */
  createMemberCandidate(
    organizationId: string,
    draft: SdkworkIamOrganizationMemberCandidateDraft,
  ): Promise<SdkworkIamOrganizationMembership>;
  /**
   * Reports which identity value in `draft` is already taken, if any.
   *
   * The member picker calls this while the operator types so a clash is shown on
   * the field itself instead of surfacing after submit.
   */
  checkMemberIdentity(
    draft: SdkworkIamOrganizationMemberCandidateDraft,
  ): Promise<SdkworkIamUserIdentityField | undefined>;
  buildDepartmentTree(departments?: readonly SdkworkIamDepartment[]): readonly SdkworkIamDepartmentNode[];
  buildOrganizationTree(organizations?: readonly SdkworkIamOrganization[]): readonly SdkworkIamOrganizationNode[];
  createDepartment(body: SdkworkIamDepartmentDraft): Promise<SdkworkIamDepartment>;
  createDepartmentAssignment(body: SdkworkIamDepartmentAssignmentDraft): Promise<SdkworkIamDepartmentAssignment>;
  createOrganization(body: SdkworkIamOrganizationDraft): Promise<SdkworkIamOrganization>;
  deleteDepartment(departmentId: string): Promise<void>;
  deleteOrganization(organizationId: string): Promise<void>;
  getState(): SdkworkIamOrganizationState;
  /**
   * One server page of the selected department's member roster.
   *
   * `departmentId` is a real server-side filter (`department_id` on the roster
   * contract), so switching departments reads a different page instead of
   * slicing an already-fetched organization-wide list. `includeDescendants`
   * mirrors the contract default (`true`): a parent department shows the
   * members assigned to it and to every descendant department.
   */
  listDepartmentMembers(
    organizationId: string,
    departmentId: string,
    params?: Record<string, unknown>,
  ): Promise<readonly SdkworkIamDepartmentMember[]>;
  listDepartmentAssignments(departmentId: string, params?: Record<string, unknown>): Promise<readonly SdkworkIamDepartmentAssignment[]>;
  loadMoreDepartmentAssignments(departmentId: string): Promise<readonly SdkworkIamDepartmentAssignment[]>;
  listOrganizations(params?: Record<string, unknown>): Promise<readonly SdkworkIamOrganization[]>;
  loadMoreOrganizations(): Promise<readonly SdkworkIamOrganization[]>;
  listPositions(params?: Record<string, unknown>): Promise<readonly SdkworkIamPosition[]>;
  /** Active position assignments; scope with `q` (matches `user_id` server-side). */
  listPositionAssignments(params?: Record<string, unknown>): Promise<readonly SdkworkIamPositionAssignment[]>;
  /** Grants a position inside one department assignment. */
  createPositionAssignment(body: Record<string, unknown>): Promise<SdkworkIamPositionAssignment>;
  updatePositionAssignment(assignmentId: string, body: Record<string, unknown>): Promise<SdkworkIamPositionAssignment>;
  /** Grants a role binding (`iam.role_bindings.create`). */
  createRoleBinding(body: Record<string, unknown>): Promise<SdkworkIamRoleBinding>;
  /** Revokes a role binding (`iam.role_bindings.delete`). */
  deleteRoleBinding(roleBindingId: string): Promise<void>;
  loadMorePositions(): Promise<readonly SdkworkIamPosition[]>;
  listRoleBindings(params?: Record<string, unknown>): Promise<readonly SdkworkIamRoleBinding[]>;
  loadMoreRoleBindings(): Promise<readonly SdkworkIamRoleBinding[]>;
  listDepartments(organizationId: string, params?: Record<string, unknown>): Promise<readonly SdkworkIamDepartment[]>;
  loadMoreDepartments(organizationId: string): Promise<readonly SdkworkIamDepartment[]>;
  listMemberships(organizationId: string, params?: Record<string, unknown>): Promise<readonly SdkworkIamOrganizationMembership[]>;
  loadMoreMemberships(organizationId: string): Promise<readonly SdkworkIamOrganizationMembership[]>;
  /**
   * Reads the organization's current super administrator.
   *
   * Always resolves, including the "not assigned yet" case, so the console can
   * render the picker without treating a missing owner as an error.
   */
  retrieveSuperAdmin(organizationId: string): Promise<SdkworkIamOrganizationSuperAdmin>;
  /**
   * Sets the organization's super administrator to `userId`.
   *
   * The backend performs the whole handover atomically: an existing owner that
   * is not `userId` is demoted to `admin`, `userId` becomes the single active
   * `owner`, and the organization-scoped `org_admin` role is bound to them.
   */
  updateSuperAdmin(organizationId: string, userId: string): Promise<SdkworkIamOrganizationSuperAdmin>;
  /** Atomically changes certification and scoped console access for the current super administrator. */
  setOrganizationCertified(organizationId: string, certified: boolean): Promise<SdkworkIamOrganizationSuperAdmin>;
  /** Server-side user search for the super-administrator picker. */
  searchSuperAdminCandidates(query: string, pageSize?: number): Promise<readonly SdkworkIamOrganizationSuperAdminCandidate[]>;
  /** One server page of selectable super-administrator users, with paging metadata. */
  listSuperAdminCandidates(query: {
    page: number;
    pageSize: number;
    q: string;
  }): Promise<SdkworkIamOrganizationSuperAdminCandidatePage>;
  /**
   * Creates the not-yet-registered user the operator wants to appoint.
   *
   * Resolves the created account so the picker can select it; the caller then
   * appoints it through `updateSuperAdmin`, keeping the two mutations separately
   * retryable instead of hiding a half-finished handover.
   */
  createSuperAdminCandidate(draft: SdkworkIamOrganizationSuperAdminUserDraft): Promise<SdkworkIamOrganizationSuperAdminCandidate>;
  selectOrganization(organizationId: string, params?: Record<string, unknown>): Promise<SdkworkIamOrganization | undefined>;
  updateDepartment(departmentId: string, body: Partial<SdkworkIamDepartmentDraft>): Promise<SdkworkIamDepartment>;
  updateDepartmentAssignment(
    assignmentId: string,
    body: SdkworkIamDepartmentAssignmentUpdateDraft,
  ): Promise<SdkworkIamDepartmentAssignment>;
  updateMembership(membershipId: string, body: Partial<SdkworkIamOrganizationMembershipDraft>): Promise<SdkworkIamOrganizationMembership>;
  /**
   * Replaces a membership's whole department set (`PUT .../departments`).
   *
   * Full replacement, not a delta: callers pass every department the member
   * should end up in, which is also how a member is removed from one department.
   */
  updateMembershipDepartments(
    membershipId: string,
    departments: readonly { departmentId: string; isPrimary?: boolean }[],
  ): Promise<readonly { departmentId: string; isPrimary?: boolean }[]>;
  updateOrganization(organizationId: string, body: Partial<SdkworkIamOrganizationDraft>): Promise<SdkworkIamOrganization>;
  /**
   * Idempotently initializes the organization's own role resources from the
   * tenant standard templates (also runs automatically at creation).
   */
  initializeOrganizationResources(organizationId: string): Promise<SdkworkIamOrganizationInitializeResult>;
}

export interface SdkworkIamOrganizationAdminWorkspaceProps {
  controller: SdkworkIamOrganizationController;
  /**
   * Host-injected Drive image-upload capability (`createDriveUploadImageService`).
   *
   * The organization drawer and the selected-organization header both render
   * the shared `DriveUploadImage` component/reader: picking uploads against the
   * organization id through the host's declared upload intent, and stored
   * Drive snapshots resolve through the same bounded preview reader. There is
   * no external-URL field and no local data-URL fallback — persisting a base64
   * payload or asking an operator to paste a link would be a fake upload
   * (`DRIVE_SPEC.md` section 18).
   *
   * Absent: the drawer renders a disabled upload placeholder with an
   * explanatory hint instead of an unusable picker.
   */
  driveUploadImageService?: DriveUploadImageService;
  /**
   * Opens the organization's unified application management page (IAM,
   * Deploy, and App Store). Present: the organization table exposes an
   * "应用管理" row action.
   */
  onOpenApplications?: (organization: SdkworkIamOrganization) => void;
  permissions?: {
    departments: {
      create: boolean;
      delete: boolean;
      read: boolean;
      update: boolean;
    };
    memberships: {
      create: boolean;
      read: boolean;
      update: boolean;
    };
    organizations: {
      create: boolean;
      delete: boolean;
      update: boolean;
    };
    positions: {
      read: boolean;
    };
    roleBindings: {
      read: boolean;
    };
    /**
     * Organization super-administrator management.
     *
     * Required rather than defaulted: appointing an organization super
     * administrator grants organization management rights, so the host must
     * state whether the signed-in operator may read the current one, hand the
     * role over, and create the account of a person who is not registered yet.
     */
    superAdmin: {
      /** Read the current super administrator (`iam.organizations.read`). */
      read: boolean;
      /** Appoint a super administrator (`iam.organizations.update`). */
      update: boolean;
      /** Create a not-yet-registered user inline (`iam.users.create`). */
      createUser: boolean;
    };
  };
  onOpenStructure?: (organization: SdkworkIamOrganization) => void;
  /**
   * Opens the organization's unified management page (definition, super
   * administrator, resource initialization, and capability entries).
   * Present: the organization table exposes a "details" row action.
   */
  onOpenDetail?: (organization: SdkworkIamOrganization) => void;
  /**
   * Host-injected row actions appended after the built-in organization
   * actions.
   *
   * The organization workspace owns IAM organization CRUD, but a host may own
   * a capability that is keyed by organization (for example a commercial seat
   * subscription). This render prop keeps that capability in its owning module
   * instead of teaching IAM about commerce, and it stays absent for hosts that
   * do not inject anything. The host is responsible for permission gating.
   */
  renderOrganizationRowActions?: (organization: SdkworkIamOrganization) => ReactNode;
}

export interface SdkworkIamOrganizationDetailWorkspaceProps {
  controller: SdkworkIamOrganizationController;
  organizationId: string;
  onBack?: () => void;
  onOpenApplications?: (organization: SdkworkIamOrganization) => void;
  onOpenRoles?: (organization: SdkworkIamOrganization) => void;
  onOpenStructure?: (organization: SdkworkIamOrganization) => void;
  permissions: {
    organizations: {
      read: boolean;
      update: boolean;
    };
    /** Whether the operator may run resource initialization (`iam.organizations.update`). */
    initializeResources: boolean;
    superAdmin: {
      read: boolean;
      update: boolean;
      createUser: boolean;
    };
  };
}

export interface SdkworkIamOrganizationStructureWorkspaceProps {
  controller: SdkworkIamOrganizationController;
  onBack?: () => void;
  organizationId: string;
  /**
   * Replaces the default header identity block (organization name + id).
   *
   * The personnel surface hosts this workspace as its department directory but
   * lets the operator switch organization, so it renders its own switcher
   * where the fixed organization name would otherwise sit. Omitting it keeps
   * the organization-structure page unchanged.
   */
  renderHeaderIdentity?: () => ReactNode;
  /**
   * Roles offered by the member drawer's roles tab.
   *
   * The workspace does not own the role catalog (the host reads it from its own
   * permission surface), so it stays a host-provided prop; omitting it hides the
   * roles tab content instead of inventing a catalog.
   */
  roleCatalog?: readonly { code: string; roleId: string }[];
  /**
   * Extra items for a member row's action menu.
   *
   * Return `DropdownMenuItem` elements (not a plain button): they are placed
   * directly inside the row's menu, so they must participate in menu keyboard
   * navigation and announce themselves as menu items. Return `null` to add
   * nothing for that member.
   */
  renderMemberRowActions?: (member: SdkworkIamDepartmentMember) => ReactNode;
  /** Extra controls placed beside the member search box (for example CSV export). */
  renderMemberToolbar?: () => ReactNode;
  permissions?: {
    assignments: {
      create: boolean;
      /**
       * Removing a member from a department is a membership change: it replaces
       * the member's department set, so it rides on the assignment grant.
       */
      delete?: boolean;
      read: boolean;
      update: boolean;
    };
    departments: {
      create: boolean;
      delete: boolean;
      update: boolean;
    };
    memberships: {
      /** Join a newly created person to the organization (`iam.memberships.create`). */
      create?: boolean;
      read: boolean;
      /**
       * Rewrites a member's department set (`PUT .../departments`), which is how
       * the detail drawer adds, moves, and removes a membership.
       */
      update?: boolean;
    };
    /** Grant a position inside a department (`iam.position_assignments.create`). */
    positionsCreate?: boolean;
    /** Grant a role binding (`iam.role_bindings.create`). */
    rolesCreate?: boolean;
    /** Revoke a role binding (`iam.role_bindings.delete`). */
    rolesDelete?: boolean;
    /** Create the person behind "add a new member" (`iam.users.create`). */
    users?: {
      create: boolean;
    };
  };
}
