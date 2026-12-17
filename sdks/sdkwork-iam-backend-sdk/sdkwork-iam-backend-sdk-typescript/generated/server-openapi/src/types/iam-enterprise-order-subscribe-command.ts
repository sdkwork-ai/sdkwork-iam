export interface IamEnterpriseOrderSubscribeCommand {
  /** Operator tenant that owns the application; must equal the path tenant. */
  publisherTenantId: string;
  applicationId: string;
  enterpriseOrganizationId?: string;
  seatName?: string | null;
  seatCount: number;
  durationMonths: 3 | 6 | 12;
}
