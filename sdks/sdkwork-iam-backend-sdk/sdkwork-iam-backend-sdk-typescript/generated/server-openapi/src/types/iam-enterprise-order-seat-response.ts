import type { IamEnterpriseOrderSeat } from './iam-enterprise-order-seat';

export interface IamEnterpriseOrderSeatResponse {
  code: 0;
  data: unknown & { item: IamEnterpriseOrderSeat; };
  /** Server-owned request correlation id. */
  traceId: string;
}
