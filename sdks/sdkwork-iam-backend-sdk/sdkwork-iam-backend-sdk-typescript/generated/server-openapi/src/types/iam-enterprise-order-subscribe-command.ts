export interface IamEnterpriseOrderSubscribeCommand {
  publisherTenantId: string;
  applicationId: string;
  enterpriseOrganizationId?: string;
  seatName?: string | null;
  seatCount: number;
  durationMonths: 3 | 6 | 12;
}
