import type { IamLocaleText } from './iam-locale-text';

/** One permission resource group. `name` is the canonical English label; `labels` and `descriptions` carry the persisted translations keyed by locale. */
export interface IamPermissionResource {
  /** Stable resource code, the permission grouping key. */
  resource: string;
  /** The same stable resource code, explicit field name. */
  resourceCode: string;
  /** Canonical English label used when a locale has no translation. */
  name: string;
  labels: IamLocaleText;
  descriptions: IamLocaleText;
  permissionCount: string;
}
