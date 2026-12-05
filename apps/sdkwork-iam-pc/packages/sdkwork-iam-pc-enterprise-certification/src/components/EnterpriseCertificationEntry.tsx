import { useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import { Building2, ChevronRight } from 'lucide-react';

import {
  formatSdkworkEnterpriseCertificationMessage,
  sdkworkEnterpriseCertificationMessages,
} from '@sdkwork/iam-enterprise-certification-core';

import { SdkworkIamPcEnterpriseCertificationStatusCard } from './EnterpriseCertificationStatusCard.js';
import type {
  PkgCertificationTranslate,
  SdkworkIamPcEnterpriseCertificationEntryProps,
} from '../types/enterprise-certification-view-types.js';

/**
 * The enterprise certification entry point rendered directly below the signed-in
 * person's identity block.
 *
 * Industry surfaces put company verification on the account page, next to the
 * person's name, because that is where a buyer looks for "why can't I check
 * out?". It renders one of three shapes:
 *
 * - with a controller: the live status card, which already carries its action;
 * - without one but with a target organization: a link row into the wizard;
 * - with neither: a row that explains company verification is required and hands
 *   back to the host, which knows how to create or pick an organization.
 */
export function SdkworkIamPcEnterpriseCertificationEntry({
  controller,
  loadingLabel,
  onStartCertification,
  organizationId,
  translate,
}: SdkworkIamPcEnterpriseCertificationEntryProps) {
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

  if (controller && organizationId) {
    return (
      <SdkworkIamPcEnterpriseCertificationStatusCard
        controller={controller}
        organizationId={organizationId}
        {...(onStartCertification ? { onStartCertification } : {})}
        translate={copy}
      />
    );
  }

  const hasTarget = organizationId !== undefined && organizationId !== '';
  return (
    <button
      className="flex w-full items-center gap-3 rounded-lg border border-slate-200 bg-white px-5 py-4 text-left transition-colors hover:bg-slate-50 dark:border-white/10 dark:bg-[#252525] dark:hover:bg-white/5"
      data-enterprise-certification-entry
      onClick={() => {
        onStartCertification?.({ resubmit: false });
      }}
      type="button"
    >
      <span className="inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-lg bg-slate-100 text-slate-500 dark:bg-white/10 dark:text-slate-300">
        <Building2 aria-hidden="true" className="h-5 w-5" />
      </span>
      <span className="min-w-0 flex-1">
        <span className="block text-sm font-semibold text-slate-900 dark:text-white">
          {copy('enterprise_certification.entry.title')}
        </span>
        <span className="mt-0.5 block text-xs leading-5 text-slate-500 dark:text-slate-400">
          {loadingLabel ?? copy(
            hasTarget
              ? 'enterprise_certification.entry.description'
              : 'enterprise_certification.entry.description_no_org',
          )}
        </span>
      </span>
      <ChevronRight aria-hidden="true" className="h-4 w-4 shrink-0 text-slate-400" />
    </button>
  );
}
