/**
 * The compact certification status for a mobile account screen.
 *
 * Mirrors the PC status card: same statuses, same copy keys, same action
 * vocabulary, laid out as one tappable row group so it sits under the signed-in
 * person's avatar without pushing the rest of the menu off screen.
 */

import { useEffect, useMemo, useState, type ReactElement } from 'react';

import {
  formatSdkworkEnterpriseCertificationMessage,
  sdkworkEnterpriseCertificationMessages,
  type SdkworkEnterpriseCertificationController,
  type SdkworkEnterpriseCertificationViewState,
} from '@sdkwork/iam-enterprise-certification-core';

/** Props of {@link SdkworkIamH5EnterpriseCertificationStatusCard}. */
export interface SdkworkIamH5EnterpriseCertificationStatusCardProps {
  readonly organizationId: string;
  readonly controller: SdkworkEnterpriseCertificationController;
  readonly onStartCertification?: (options: { resubmit: boolean }) => void;
  readonly translate?: (key: string, fallback?: string) => string;
}

/** Renders the mobile certification status. */
export function SdkworkIamH5EnterpriseCertificationStatusCard({
  controller,
  onStartCertification,
  organizationId,
  translate,
}: SdkworkIamH5EnterpriseCertificationStatusCardProps): ReactElement {
  const copy = useMemo(
    () =>
      translate ??
      ((key: string, fallback?: string) =>
        formatSdkworkEnterpriseCertificationMessage(
          'zh-CN',
          key,
          fallback ?? sdkworkEnterpriseCertificationMessages['en-US'][key],
        )),
    [translate],
  );
  const [state, setState] = useState<SdkworkEnterpriseCertificationViewState>(controller.getState());

  useEffect(() => controller.subscribe(setState), [controller]);
  useEffect(() => {
    if (state.organizationId === '') {
      void controller.open(organizationId);
    }
  }, [controller, organizationId, state.organizationId]);

  const status = state.organizationState?.verificationStatus ?? 'unverified';
  const statusKey = status === 'revoked' ? 'rejected' : status;
  const canResubmit = state.organizationState?.canResubmit === true;
  const canStart = state.organizationState?.canSubmit === true;

  return (
    <button
      className="flex w-full items-center justify-between gap-3 px-4 py-4 text-left active:bg-slate-50 dark:active:bg-white/5"
      data-iam-h5-enterprise-certification-status={status}
      onClick={() => {
        if (!onStartCertification) {
          return;
        }
        onStartCertification({ resubmit: status === 'rejected' || status === 'expired' });
      }}
      type="button"
    >
      <span className="min-w-0">
        <span className="block text-sm font-medium text-slate-900 dark:text-white">
          {copy('enterprise_certification.entry.title')}
        </span>
        <span className="mt-0.5 block text-xs text-slate-500 dark:text-slate-400">
          {copy(`enterprise_certification.status.${statusKey}_title`)}
        </span>
      </span>
      {canStart || canResubmit ? (
        <span aria-hidden="true" className="shrink-0 text-slate-400">
          ›
        </span>
      ) : null}
    </button>
  );
}
