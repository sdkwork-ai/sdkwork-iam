import { useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import {
  Building2,
  ChevronRight,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
  ShieldQuestion,
} from 'lucide-react';

import {
  formatSdkworkEnterpriseCertificationMessage,
  sdkworkEnterpriseCertificationMessages,
} from '@sdkwork/iam-enterprise-certification-core';

import {
  formatCertificationDate,
  resolveCertificationStatusTone,
} from '../services/certification-view.js';
import type {
  PkgCertificationTranslate,
  SdkworkIamPcEnterpriseCertificationStatusCardProps,
} from '../types/enterprise-certification-view-types.js';

/** Notice classes per tone. */
const TONE_CLASS: Record<string, string> = {
  danger: 'border-red-200 bg-red-50 text-red-700 dark:border-red-500/30 dark:bg-red-500/10 dark:text-red-300',
  info: 'border-sky-200 bg-sky-50 text-sky-700 dark:border-sky-500/30 dark:bg-sky-500/10 dark:text-sky-300',
  neutral: 'border-slate-200 bg-slate-50 text-slate-700 dark:border-white/10 dark:bg-white/5 dark:text-slate-300',
  success:
    'border-emerald-200 bg-emerald-50 text-emerald-700 dark:border-emerald-500/30 dark:bg-emerald-500/10 dark:text-emerald-300',
  warning:
    'border-amber-200 bg-amber-50 text-amber-800 dark:border-amber-500/30 dark:bg-amber-500/10 dark:text-amber-300',
};

/** Title/subtitle copy key per verification status. */
const STATUS_COPY: Record<string, { titleKey: string; descriptionKey: string }> = {
  expired: {
    descriptionKey: 'enterprise_certification.status.expired_description',
    titleKey: 'enterprise_certification.status.expired_title',
  },
  pending: {
    descriptionKey: 'enterprise_certification.status.pending_description',
    titleKey: 'enterprise_certification.status.pending_title',
  },
  rejected: {
    descriptionKey: 'enterprise_certification.status.rejected_description',
    titleKey: 'enterprise_certification.status.rejected_title',
  },
  revoked: {
    descriptionKey: 'enterprise_certification.status.rejected_description',
    titleKey: 'enterprise_certification.status.rejected_title',
  },
  unverified: {
    descriptionKey: 'enterprise_certification.status.unverified_description',
    titleKey: 'enterprise_certification.status.unverified_title',
  },
  verified: {
    descriptionKey: 'enterprise_certification.status.verified_description',
    titleKey: 'enterprise_certification.status.verified_title',
  },
};

/**
 * The organization certification status, as a standalone card.
 *
 * Three hosts mount this: the user profile page below the identity block, the
 * checkout confirmation step, and any console page that needs to explain why an
 * organization-billed action is unavailable. One component, one wording, so the
 * answer to "is my company verified?" never differs by page.
 */
export function SdkworkIamPcEnterpriseCertificationStatusCard({
  controller,
  onStartCertification,
  organizationId,
  showDetail = true,
  translate,
}: SdkworkIamPcEnterpriseCertificationStatusCardProps) {
  const { i18n } = useTranslation();
  const locale = i18n?.language ?? 'zh-CN';
  const copy = useMemo<PkgCertificationTranslate>(
    () =>
      translate ??
      ((key, defaultValue) =>
        formatSdkworkEnterpriseCertificationMessage(
          locale,
          key,
          defaultValue ?? sdkworkEnterpriseCertificationMessages['en-US'][key],
        )),
    [locale, translate],
  );

  const [state, setState] = useState(controller.getState());

  useEffect(() => controller.subscribe(setState), [controller]);

  useEffect(() => {
    if (state.organizationId === '') {
      void controller.open(organizationId);
    }
  }, [controller, organizationId, state.organizationId]);

  const organizationState = state.organizationState;
  const status = organizationState?.verificationStatus ?? 'unverified';
  const tone = resolveCertificationStatusTone(status);
  const statusCopy = STATUS_COPY[status] ?? STATUS_COPY.unverified;
  const canAct =
    organizationState !== null
    && (organizationState.canSubmit || organizationState.canResubmit)
    && onStartCertification !== undefined;
  const actionKey =
    status === 'rejected' || status === 'expired'
      ? 'enterprise_certification.action.resubmit'
      : status === 'unverified'
        ? 'enterprise_certification.action.start'
        : 'enterprise_certification.action.view_status';
  const actionAllowed = status === 'unverified' || status === 'rejected' || status === 'expired';

  return (
    <section
      className="rounded-lg border border-slate-200 bg-white dark:border-white/10 dark:bg-[#252525]"
      data-enterprise-certification-status
      data-verification-status={status}
    >
      <div className="flex items-center justify-between gap-3 border-b border-slate-100 px-5 py-3 dark:border-white/5">
        <h3 className="flex items-center gap-2 text-sm font-semibold text-slate-800 dark:text-white">
          <Building2 aria-hidden="true" className="h-4 w-4 text-slate-400" />
          {copy('enterprise_certification.status.section_title')}
        </h3>
        <button
          aria-label={copy('enterprise_certification.action.refresh')}
          className="rounded p-1 text-slate-400 transition-colors hover:bg-slate-100 hover:text-slate-600 disabled:opacity-50 dark:hover:bg-white/10"
          disabled={state.busy}
          onClick={() => void controller.refresh()}
          type="button"
        >
          <RefreshCw aria-hidden="true" className="h-3.5 w-3.5" />
        </button>
      </div>

      <div className="px-5 py-4">
        {state.step === 'loading' ? (
          <p className="text-sm text-slate-500">{copy('enterprise_certification.loading')}</p>
        ) : (
          <div className={`rounded-lg border px-4 py-3 ${TONE_CLASS[tone] ?? TONE_CLASS.neutral}`}>
            <p className="flex items-center gap-1.5 text-sm font-semibold">
              {status === 'verified' ? (
                <ShieldCheck aria-hidden="true" className="h-4 w-4" />
              ) : status === 'unverified' ? (
                <ShieldQuestion aria-hidden="true" className="h-4 w-4" />
              ) : (
                <ShieldAlert aria-hidden="true" className="h-4 w-4" />
              )}
              {copy(statusCopy.titleKey)}
            </p>
            <p className="mt-1 text-xs leading-5 opacity-90">{copy(statusCopy.descriptionKey)}</p>
            {showDetail && organizationState?.certification?.validUntil && status === 'verified' ? (
              <p className="mt-1 text-xs opacity-80">
                {copy('enterprise_certification.status.valid_until')}
                {formatCertificationDate(organizationState.certification.validUntil, locale)}
              </p>
            ) : null}
            {showDetail && organizationState?.certification?.rejectionReason ? (
              <p className="mt-1 text-xs opacity-90">
                {organizationState.certification.rejectionReason}
              </p>
            ) : null}
          </div>
        )}

        {canAct && actionAllowed ? (
          <button
            className="mt-3 inline-flex w-full items-center justify-between gap-2 rounded-lg border border-slate-300 px-4 py-2.5 text-sm font-medium text-slate-800 transition-colors hover:bg-slate-50 dark:border-white/15 dark:text-slate-100 dark:hover:bg-white/5"
            onClick={() => {
              onStartCertification({
                resubmit: status === 'rejected' || status === 'expired',
              });
            }}
            type="button"
          >
            <span>{copy(actionKey)}</span>
            <ChevronRight aria-hidden="true" className="h-4 w-4 text-slate-400" />
          </button>
        ) : null}
      </div>
    </section>
  );
}
