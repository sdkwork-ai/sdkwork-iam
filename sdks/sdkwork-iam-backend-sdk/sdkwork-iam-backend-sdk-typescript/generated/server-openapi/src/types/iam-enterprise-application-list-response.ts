import type { IamEnterpriseApplicationOption } from './iam-enterprise-application-option';
import type { PageInfo } from './page-info';

export interface IamEnterpriseApplicationListResponse {
  code: 0;
  data: unknown & { items: IamEnterpriseApplicationOption[]; pageInfo: PageInfo; };
  /** Server-owned request correlation id. */
  traceId: string;
}
