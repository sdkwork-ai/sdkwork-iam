import { describe, expect, it } from 'vitest';

import {
  createSdkworkEnterpriseCertificationController,
  createSdkworkEnterpriseCertificationDraft,
  isValidCnIdDocument,
  isValidUnifiedSocialCreditCode,
  normalizeE164Phone,
  SdkworkEnterpriseCertificationError,
  validateSdkworkEnterpriseCertificationDraft,
  validateSdkworkEnterpriseEvidenceStep,
  validateSdkworkEnterpriseIdentityStep,
  validateSdkworkEnterpriseRepresentativesStep,
  type SdkworkEnterpriseCertificationGateway,
  type SdkworkEnterpriseCertificationProfile,
  type SdkworkEnterpriseCertificationState,
  type SdkworkEnterpriseEvidenceDraft,
} from '../src/index.ts';

const CN_PROFILE: SdkworkEnterpriseCertificationProfile = {
  acceptedEvidenceMimeTypes: ['image/jpeg', 'image/png', 'image/webp', 'application/pdf'],
  entityTypes: ['enterprise_legal_person', 'individual_business', 'branch'],
  evidenceKinds: [
    'business_license',
    'certificate_of_incorporation',
    'authorization_letter',
    'legal_representative_id',
    'other',
  ],
  fields: {
    email: true,
    legalRepresentativeIdNumber: true,
    legalRepresentativeIdType: true,
    phone: true,
    registeredAddress: false,
    registrationCountry: false,
    taxId: false,
    tradingName: true,
  },
  jurisdiction: 'CN',
  maxEvidenceBytes: 5 * 1024 * 1024,
  maxSupportingEvidence: 8,
  primaryEvidenceKind: 'business_license',
  requiredRepresentativeRoles: ['legal_representative', 'business_administrator'],
  subjectIdTypes: ['unified_social_credit_code'],
  verificationMethod: 'manual',
};

const OVERSEAS_PROFILE: SdkworkEnterpriseCertificationProfile = {
  ...CN_PROFILE,
  entityTypes: ['company', 'llp', 'partnership', 'sole_trader', 'non_profit'],
  fields: {
    ...CN_PROFILE.fields,
    legalRepresentativeIdNumber: false,
    legalRepresentativeIdType: false,
    registeredAddress: true,
    registrationCountry: true,
    taxId: true,
  },
  jurisdiction: 'OVERSEAS',
  primaryEvidenceKind: 'certificate_of_incorporation',
  subjectIdTypes: ['registration_number'],
};

const UNVERIFIED_STATE: SdkworkEnterpriseCertificationState = {
  canResubmit: false,
  canSubmit: true,
  certification: null,
  organizationId: 'iamorg-1',
  requiredActions: ['submit_certification'],
  verificationStatus: 'unverified',
};

function evidenceDraft(): SdkworkEnterpriseEvidenceDraft {
  return {
    byteSize: 1024,
    evidenceId: 'iamev-1',
    evidenceKind: 'business_license',
    fileName: 'license.png',
    mimeType: 'image/png',
  };
}

/** A draft that passes every rule for the CN profile. */
function validCnDraft() {
  return {
    ...createSdkworkEnterpriseCertificationDraft('CN'),
    entityType: 'enterprise_legal_person' as const,
    legalName: '深圳市示例科技有限公司',
    licenseEvidence: evidenceDraft(),
    representatives: {
      business_administrator: {
        ...createSdkworkEnterpriseCertificationDraft('CN').representatives.business_administrator,
        attestationAccepted: true,
        email: 'ops@example.com',
        fullName: '李四',
        phone: '13900139000',
      },
      legal_representative: {
        ...createSdkworkEnterpriseCertificationDraft('CN').representatives.legal_representative,
        attestationAccepted: true,
        fullName: '张三',
        idDocumentNumber: '11010519491231002X',
        phone: '13800138000',
      },
    },
    subjectId: '91440300708461136T',
    subjectIdType: 'unified_social_credit_code' as const,
  };
}

describe('unified social credit code', () => {
  it('accepts a valid 18-character code', () => {
    expect(isValidUnifiedSocialCreditCode('91440300708461136T')).toBe(true);
    expect(isValidUnifiedSocialCreditCode('91440300708461136t')).toBe(true);
  });

  it('rejects a wrong check digit', () => {
    expect(isValidUnifiedSocialCreditCode('91440300708461136A')).toBe(false);
  });

  it('rejects characters outside the issued alphabet', () => {
    expect(isValidUnifiedSocialCreditCode('9144O300708461136T')).toBe(false);
    expect(isValidUnifiedSocialCreditCode('9144I300708461136T')).toBe(false);
  });

  it('rejects a wrong length', () => {
    expect(isValidUnifiedSocialCreditCode('91440300708461136')).toBe(false);
  });
});

describe('resident identity card', () => {
  it('accepts a valid number', () => {
    expect(isValidCnIdDocument('11010519491231002X')).toBe(true);
  });

  it('rejects a wrong check character and an implausible birth date', () => {
    expect(isValidCnIdDocument('110105194912310021')).toBe(false);
    expect(isValidCnIdDocument('11010519401231002X')).toBe(false);
  });
});

describe('phone normalization', () => {
  it('prefixes the dial code for a national number', () => {
    expect(normalizeE164Phone('86', '138 0013 8000')).toBe('+8613800138000');
  });

  it('keeps an already international number', () => {
    expect(normalizeE164Phone('', '+44 7911 123456')).toBe('+447911123456');
  });

  it('rejects a national number without a dial code', () => {
    expect(normalizeE164Phone('', '13800138000')).toBeNull();
  });

  it('rejects an implausibly short number', () => {
    // Four national digits plus the dial code is below the E.164 floor.
    expect(normalizeE164Phone('86', '1234')).toBeNull();
  });
});

describe('identity step validation', () => {
  it('requires a jurisdiction before anything else', () => {
    const errors = validateSdkworkEnterpriseIdentityStep(
      createSdkworkEnterpriseCertificationDraft(null),
      null,
    );
    expect(errors.map((error) => error.field)).toEqual(['jurisdiction']);
  });

  it('accepts a complete CN identity', () => {
    expect(validateSdkworkEnterpriseIdentityStep(validCnDraft(), CN_PROFILE)).toEqual([]);
  });

  it('rejects a credit code whose checksum fails', () => {
    const errors = validateSdkworkEnterpriseIdentityStep(
      { ...validCnDraft(), subjectId: '91440300708461136A' },
      CN_PROFILE,
    );
    expect(errors).toHaveLength(1);
    expect(errors[0]?.reason).toBe('checksum_failed');
  });

  it('requires the registered address overseas but not in China', () => {
    const overseas = {
      ...createSdkworkEnterpriseCertificationDraft('OVERSEAS'),
      entityType: 'company' as const,
      legalName: 'Example Holdings Ltd',
      subjectId: '12345678',
      subjectIdType: 'registration_number' as const,
    };
    const errors = validateSdkworkEnterpriseIdentityStep(overseas, OVERSEAS_PROFILE);
    expect(errors.map((error) => error.field)).toEqual([
      'registrationCountry',
      'registeredAddress',
    ]);
    expect(
      validateSdkworkEnterpriseIdentityStep(validCnDraft(), CN_PROFILE).some(
        (error) => error.field === 'registeredAddress',
      ),
    ).toBe(false);
  });
});

describe('evidence step validation', () => {
  it('requires the certificate of record', () => {
    const errors = validateSdkworkEnterpriseEvidenceStep(
      createSdkworkEnterpriseCertificationDraft('CN'),
      CN_PROFILE,
    );
    expect(errors.map((error) => error.field)).toEqual(['licenseEvidence']);
  });
});

describe('representatives step validation', () => {
  it('requires an attestation from every representative', () => {
    const draft = validCnDraft();
    const errors = validateSdkworkEnterpriseRepresentativesStep({
      ...draft,
      representatives: {
        ...draft.representatives,
        business_administrator: {
          ...draft.representatives.business_administrator,
          attestationAccepted: false,
        },
      },
    });
    expect(errors.map((error) => error.field)).toEqual([
      'representatives.business_administrator.attestationAccepted',
    ]);
  });

  it('requires the legal representative identity number only for a CN submission', () => {
    const draft = validCnDraft();
    const cleared = {
      ...draft,
      representatives: {
        ...draft.representatives,
        legal_representative: {
          ...draft.representatives.legal_representative,
          idDocumentNumber: '',
        },
      },
    };
    expect(
      validateSdkworkEnterpriseRepresentativesStep(cleared).map((error) => error.field),
    ).toContain('representatives.legal_representative.idDocumentNumber');
    expect(
      validateSdkworkEnterpriseRepresentativesStep({
        ...cleared,
        jurisdiction: 'OVERSEAS',
      }).map((error) => error.field),
    ).not.toContain('representatives.legal_representative.idDocumentNumber');
  });
});

describe('whole draft validation', () => {
  it('accepts a complete CN draft', () => {
    expect(validateSdkworkEnterpriseCertificationDraft(validCnDraft(), CN_PROFILE)).toEqual([]);
  });
});

/** In-memory gateway that records what the controller sent. */
function createFakeGateway(overrides: Partial<SdkworkEnterpriseCertificationGateway> = {}) {
  const submitted: unknown[] = [];
  const uploaded: unknown[] = [];
  const gateway: SdkworkEnterpriseCertificationGateway = {
    listProfiles: () => Promise.resolve([CN_PROFILE, OVERSEAS_PROFILE]),
    resubmit: (input) => {
      submitted.push({ kind: 'resubmit', input });
      return Promise.resolve();
    },
    retrieveState: () => Promise.resolve(UNVERIFIED_STATE),
    submit: (input) => {
      submitted.push({ kind: 'submit', input });
      return Promise.resolve();
    },
    uploadEvidence: (input) => {
      uploaded.push(input);
      return Promise.resolve(evidenceDraft());
    },
    ...overrides,
  };
  return { gateway, submitted, uploaded };
}

describe('controller', () => {
  it('opens on the jurisdiction question when the host did not preselect one', async () => {
    const { gateway } = createFakeGateway();
    const controller = createSdkworkEnterpriseCertificationController({ gateway });
    await controller.open('iamorg-1');
    expect(controller.getState().step).toBe('jurisdiction');
    expect(controller.getState().profiles).toHaveLength(2);
  });

  it('opens on the entity step when the host preselected a jurisdiction', async () => {
    const { gateway } = createFakeGateway();
    const controller = createSdkworkEnterpriseCertificationController({
      gateway,
      initialJurisdiction: 'CN',
    });
    await controller.open('iamorg-1');
    expect(controller.getState().step).toBe('entity');
    expect(controller.getState().profile?.jurisdiction).toBe('CN');
  });

  it('lands on verified for an already-certified organization', async () => {
    const { gateway } = createFakeGateway({
      retrieveState: () =>
        Promise.resolve({ ...UNVERIFIED_STATE, canSubmit: true, verificationStatus: 'verified' }),
    });
    const controller = createSdkworkEnterpriseCertificationController({
      gateway,
      initialJurisdiction: 'CN',
    });
    await controller.open('iamorg-1');
    expect(controller.getState().step).toBe('verified');
  });

  it('lands on forbidden when the caller may not submit', async () => {
    const { gateway } = createFakeGateway({
      retrieveState: () =>
        Promise.resolve({
          ...UNVERIFIED_STATE,
          canSubmit: false,
          requiredActions: ['request_administrator'],
        }),
    });
    const controller = createSdkworkEnterpriseCertificationController({
      gateway,
      initialJurisdiction: 'CN',
    });
    await controller.open('iamorg-1');
    expect(controller.getState().step).toBe('forbidden');
  });

  it('lands on the rejection outcome unless the host asked to resubmit', async () => {
    const rejected = {
      ...UNVERIFIED_STATE,
      canResubmit: true,
      canSubmit: true,
      verificationStatus: 'rejected' as const,
    };
    const { gateway } = createFakeGateway({ retrieveState: () => Promise.resolve(rejected) });
    const readOnly = createSdkworkEnterpriseCertificationController({
      gateway,
      initialJurisdiction: 'CN',
    });
    await readOnly.open('iamorg-1');
    expect(readOnly.getState().step).toBe('rejected');

    const resubmitting = createSdkworkEnterpriseCertificationController({
      gateway,
      initialJurisdiction: 'CN',
    });
    await resubmitting.open('iamorg-1', { resubmit: true });
    expect(resubmitting.getState().step).toBe('jurisdiction');
  });

  it('resets jurisdiction-specific answers when the jurisdiction changes', () => {
    const { gateway } = createFakeGateway();
    const controller = createSdkworkEnterpriseCertificationController({ gateway });
    controller.updateDraft({
      entityType: 'enterprise_legal_person',
      subjectId: '91440300708461136T',
      subjectIdType: 'unified_social_credit_code',
    });
    controller.selectJurisdiction('OVERSEAS');
    expect(controller.getState().draft.subjectId).toBe('');
    expect(controller.getState().draft.entityType).toBe('');
    expect(controller.getState().draft.registrationCountry).toBe('');
    expect(controller.getState().step).toBe('entity');
  });

  it('blocks the next step and reports the owning field', () => {
    const { gateway } = createFakeGateway();
    const controller = createSdkworkEnterpriseCertificationController({ gateway });
    controller.selectJurisdiction('CN');
    controller.updateDraft({
      entityType: 'enterprise_legal_person',
      jurisdiction: 'CN',
      legalName: '示例科技',
    });
    // `next()` from `entity` validates the whole identity step, so the subject
    // half fails and the surface keeps the applicant on the identity steps.
    expect(controller.next()).toBe(false);
    expect(controller.getState().fieldErrors.map((error) => error.field)).toEqual(['subjectId']);

    controller.updateDraft({
      subjectId: '91440300708461136A',
      subjectIdType: 'unified_social_credit_code',
    });
    expect(controller.next()).toBe(false);
    expect(controller.getState().fieldErrors[0]?.field).toBe('subjectId');
    expect(controller.getState().fieldErrors[0]?.reason).toBe('checksum_failed');

    controller.updateDraft({ subjectId: '91440300708461136T' });
    expect(controller.next()).toBe(true);
    expect(controller.getState().step).toBe('subject');
  });

  it('submits a normalized payload once the draft is complete', async () => {
    const { gateway, submitted } = createFakeGateway({
      retrieveState: () =>
        Promise.resolve({ ...UNVERIFIED_STATE, verificationStatus: 'pending' as const }),
    });
    const controller = createSdkworkEnterpriseCertificationController({
      gateway,
      initialJurisdiction: 'CN',
    });
    controller.updateDraft({
      entityType: 'enterprise_legal_person',
      jurisdiction: 'CN',
      legalName: '  深圳市示例科技有限公司  ',
      licenseEvidence: evidenceDraft(),
      representatives: validCnDraft().representatives,
      subjectId: '91440300708461136t',
      subjectIdType: 'unified_social_credit_code',
    });
    await controller.submit();
    expect(submitted).toHaveLength(1);
    const entry = submitted[0] as { kind: string; input: Record<string, unknown> };
    expect(entry.kind).toBe('submit');
    expect(entry.input.legalName).toBe('深圳市示例科技有限公司');
    expect(entry.input.subjectId).toBe('91440300708461136T');
    // The overseas-only fields are omitted rather than sent empty.
    expect(entry.input).not.toHaveProperty('registrationCountry');
    expect(entry.input).not.toHaveProperty('taxId');
    expect(controller.getState().step).toBe('submitted');
  });

  it('does not call the gateway when the draft is invalid', async () => {
    const { gateway, submitted } = createFakeGateway();
    const controller = createSdkworkEnterpriseCertificationController({
      gateway,
      initialJurisdiction: 'CN',
    });
    await controller.submit();
    expect(submitted).toHaveLength(0);
    expect(controller.getState().fieldErrors.length).toBeGreaterThan(0);
  });

  it('normalizes a gateway failure into the typed error', async () => {
    const { gateway } = createFakeGateway({
      listProfiles: () =>
        Promise.reject(
          new SdkworkEnterpriseCertificationError('forbidden', 'denied', { httpStatus: 403 }),
        ),
    });
    const controller = createSdkworkEnterpriseCertificationController({ gateway });
    await controller.open('iamorg-1');
    expect(controller.getState().step).toBe('forbidden');
    expect(controller.getState().error?.reason).toBe('forbidden');
  });

  it('turns a transport timeout into an aborted failure', async () => {
    const { gateway } = createFakeGateway({
      listProfiles: () =>
        new Promise((_resolve, reject) => {
          const timer = setTimeout(() => {
            const error = new Error('aborted');
            error.name = 'AbortError';
            reject(error);
          }, 5_000);
          // The controller aborts at 20 ms in this test; keep the timer
          // referenced so the rejection is observed, not garbage collected.
          void timer;
        }),
    });
    const controller = createSdkworkEnterpriseCertificationController({
      gateway,
      requestTimeoutMs: 20,
    });
    await controller.open('iamorg-1');
    expect(controller.getState().step).toBe('loadFailed');
    expect(controller.getState().error?.reason).toBe('aborted');
  });
});
