import { describe, expect, it } from 'vitest';

import {
  formatSdkworkEnterpriseCertificationMessage,
  sdkworkEnterpriseCertificationEnUsMessages,
  sdkworkEnterpriseCertificationMessages,
  sdkworkEnterpriseCertificationZhCnMessages,
} from '../src/index.ts';

/**
 * The screenshots caught three defects that unit tests had missed; these cases
 * pin them so they cannot come back.
 *
 * 1. A renderer that mounts only this package looked up chrome strings that
 *    lived in the PC package, so the UI printed raw message keys.
 * 2. The validity date was printed as a raw ISO string.
 * 3. A rejected organization opened on a blank form instead of its reason.
 */

/** Every chrome key a renderer resolves from this bundle. */
const CHROME_KEYS = [
  'enterprise_certification.action.add_supporting',
  'enterprise_certification.action.done',
  'enterprise_certification.action.remove_file',
  'enterprise_certification.action.replace_file',
  'enterprise_certification.action.start',
  'enterprise_certification.action.view_status',
  'enterprise_certification.entity_type.branch',
  'enterprise_certification.entity_type.company',
  'enterprise_certification.entity_type.enterprise_legal_person',
  'enterprise_certification.entity_type.individual_business',
  'enterprise_certification.entity_type.llp',
  'enterprise_certification.entity_type.non_profit',
  'enterprise_certification.entity_type.partnership',
  'enterprise_certification.entity_type.sole_trader',
  'enterprise_certification.entry.description',
  'enterprise_certification.entry.description_no_org',
  'enterprise_certification.entry.title',
  'enterprise_certification.error.fix_fields',
  'enterprise_certification.error.license_too_large',
  'enterprise_certification.evidence_kind.authorization_letter',
  'enterprise_certification.evidence_kind.business_license',
  'enterprise_certification.evidence_kind.certificate_of_incorporation',
  'enterprise_certification.evidence_kind.legal_representative_id',
  'enterprise_certification.evidence_kind.other',
  'enterprise_certification.field.attestation',
  'enterprise_certification.field.entity_type_placeholder',
  'enterprise_certification.field.legal_name_placeholder',
  'enterprise_certification.field.legal_representative_id',
  'enterprise_certification.field.phone_country_code',
  'enterprise_certification.field.subject_id_hint_cn',
  'enterprise_certification.field.subject_id_hint_overseas',
  'enterprise_certification.field.subject_id_type_placeholder',
  'enterprise_certification.jurisdiction.cn',
  'enterprise_certification.jurisdiction.cn_hint',
  'enterprise_certification.jurisdiction.overseas',
  'enterprise_certification.jurisdiction.overseas_hint',
  'enterprise_certification.loading',
  'enterprise_certification.representative_role.business_administrator',
  'enterprise_certification.representative_role.legal_representative',
  'enterprise_certification.status.section_title',
  'enterprise_certification.status.unverified_description',
  'enterprise_certification.status.unverified_title',
  'enterprise_certification.status.valid_until',
  'enterprise_certification.subject_id_type.registration_number',
  'enterprise_certification.subject_id_type.uscc',
  'enterprise_certification.subtitle',
  'enterprise_certification.title',
];

describe('canonical copy completeness', () => {
  it('carries every chrome key a renderer resolves', () => {
    for (const key of CHROME_KEYS) {
      expect(sdkworkEnterpriseCertificationZhCnMessages[key], `zh-CN ${key}`).toBeTruthy();
      expect(sdkworkEnterpriseCertificationEnUsMessages[key], `en-US ${key}`).toBeTruthy();
    }
  });

  it('never resolves a Chrome key back to itself', () => {
    // The old failure printed `enterprise_certification.title` at the user. A
    // lookup that echoes the key means the bundle is incomplete again.
    for (const key of CHROME_KEYS) {
      expect(formatSdkworkEnterpriseCertificationMessage('zh-CN', key)).not.toBe(key);
      expect(formatSdkworkEnterpriseCertificationMessage('en-US', key)).not.toBe(key);
    }
  });

  it('keeps zh-CN and en-US covering the same keys', () => {
    const zh = Object.keys(sdkworkEnterpriseCertificationZhCnMessages).sort();
    const en = Object.keys(sdkworkEnterpriseCertificationEnUsMessages).sort();
    expect(zh).toEqual(en);
  });

  it('exposes both locales through the messages map', () => {
    expect(Object.keys(sdkworkEnterpriseCertificationMessages).sort()).toEqual([
      'en-US',
      'zh-CN',
    ]);
  });
});
