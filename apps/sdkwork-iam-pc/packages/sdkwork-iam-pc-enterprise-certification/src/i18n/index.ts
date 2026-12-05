/**
 * Locale bundles for the PC enterprise certification surface.
 *
 * The renderer needs nothing beyond the canonical bundle: every string it shows
 * — validation, state copy, and the surface chrome (labels, placeholders, option
 * names) — lives in `@sdkwork/iam-enterprise-certification-core/i18n`. This module
 * is a re-export rather than a second copy, because two bundles drifted once
 * already: the PC layer held the chrome keys and the core held the rest, so a host
 * that mounted only the renderer printed raw message keys.
 */

export {
  sdkworkEnterpriseCertificationEnUsMessages,
  sdkworkEnterpriseCertificationMessages,
  sdkworkEnterpriseCertificationZhCnMessages,
  SDKWORK_ENTERPRISE_CERTIFICATION_MESSAGE_KEYS,
} from '@sdkwork/iam-enterprise-certification-core/i18n';

import {
  sdkworkEnterpriseCertificationEnUsMessages,
  sdkworkEnterpriseCertificationZhCnMessages,
} from '@sdkwork/iam-enterprise-certification-core/i18n';

/** Alias kept for hosts that already import the PC-prefixed names. */
export const sdkworkEnterpriseCertificationPcZhCnMessages = sdkworkEnterpriseCertificationZhCnMessages;
/** Alias kept for hosts that already import the PC-prefixed names. */
export const sdkworkEnterpriseCertificationPcEnUsMessages = sdkworkEnterpriseCertificationEnUsMessages;

/** Both locales, keyed by BCP 47 tag. */
export const sdkworkEnterpriseCertificationPcMessages = {
  'en-US': sdkworkEnterpriseCertificationPcEnUsMessages,
  'zh-CN': sdkworkEnterpriseCertificationPcZhCnMessages,
} as const;
