/** One enterprise authorization order. tenantId is the publisher (the operator tenant); enterpriseTenantId is the same operator tenant and enterpriseOrganizationId names the grantee enterprise organization. */
export interface IamEnterpriseOrder {
  id: string;
  orderNo: string;
  tenantId: string;
  organizationId?: string;
  applicationId: string;
  enterpriseTenantId: string;
  enterpriseOrganizationId?: string;
  enterpriseName?: string;
  authorizationMode: 'all_members' | 'seat';
  seatCount?: number | null;
  activeSeatCount?: number;
  /** Active seats inside the caller management scope; present only on the enterprise grants list for non-tenant scopes. */
  scopedActiveSeatCount?: number;
  seatName?: string | null;
  managementScope?: 'tenant' | 'organization' | 'department' | 'department_and_children' | 'self';
  durationMonths: 3 | 6 | 12;
  orderStatus: 'pending_authorization' | 'active' | 'pending_termination' | 'terminated' | 'cancelled';
  contactName?: string;
  contactPhone?: string;
  authorizedAt?: string | null;
  expiresAt?: string | null;
  terminatedAt?: string | null;
  terminationReason?: string | null;
  terminationNote?: string | null;
  /** Reason recorded when the publisher cancelled a pending_authorization order. Null when the order was cancelled without one or is not cancelled. */
  cancellationReason?: string | null;
  createdAt?: string;
  updatedAt?: string;
  version?: string;
}
