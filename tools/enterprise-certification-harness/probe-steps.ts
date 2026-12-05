/**
 * Reproduces the harness step-advance path outside the browser.
 *
 * The harness fills a draft and calls `next()` repeatedly to land on a later
 * screen. When it stayed on the first screen, the question was whether the
 * controller or the harness was wrong; this script answers it against the real
 * controller with no React in the way.
 *
 * Run: `pnpm exec tsx tools/enterprise-certification-harness/probe-steps.ts`
 */

import {
  createSdkworkEnterpriseCertificationController,
  type SdkworkEnterpriseCertificationGateway,
  type SdkworkEnterpriseCertificationProfile,
  type SdkworkEnterpriseCertificationState,
} from '../../apps/sdkwork-iam-common/packages/sdkwork-iam-enterprise-certification-core/src/index.ts';

const CN: SdkworkEnterpriseCertificationProfile = {
  acceptedEvidenceMimeTypes: ['image/png'],
  entityTypes: ['enterprise_legal_person', 'individual_business', 'branch'],
  evidenceKinds: ['business_license', 'other'],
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
  maxEvidenceBytes: 5_000_000,
  maxSupportingEvidence: 8,
  primaryEvidenceKind: 'business_license',
  requiredRepresentativeRoles: ['legal_representative', 'business_administrator'],
  subjectIdTypes: ['unified_social_credit_code'],
  verificationMethod: 'manual',
};

const STATE: SdkworkEnterpriseCertificationState = {
  canResubmit: false,
  canSubmit: true,
  certification: null,
  organizationId: 'iamorg-demo',
  requiredActions: ['submit_certification'],
  verificationStatus: 'unverified',
};

const gateway: SdkworkEnterpriseCertificationGateway = {
  listProfiles: () => Promise.resolve([CN]),
  resubmit: () => Promise.resolve(),
  retrieveState: () => Promise.resolve(STATE),
  submit: () => Promise.resolve(),
  uploadEvidence: () =>
    Promise.resolve({
      byteSize: 10,
      evidenceId: 'iamev-1',
      evidenceKind: 'business_license',
      fileName: 'x.png',
      mimeType: 'image/png',
    }),
};

const controller = createSdkworkEnterpriseCertificationController({
  gateway,
  initialJurisdiction: 'CN',
});

await controller.open('iamorg-demo');
console.log('after open:', controller.getState().step, 'profile:', controller.getState().profile?.jurisdiction);

controller.updateDraft({
  entityType: 'enterprise_legal_person',
  legalName: '深圳市示例科技有限公司',
  licenseEvidence: {
    byteSize: 10,
    evidenceId: 'iamev-1',
    evidenceKind: 'business_license',
    fileName: 'x.png',
    mimeType: 'image/png',
  },
  subjectId: '91440300708461136T',
  subjectIdType: 'unified_social_credit_code',
  tradingName: '示例科技',
});
controller.updateRepresentative('legal_representative', {
  attestationAccepted: true,
  fullName: '张三',
  idDocumentNumber: '11010519491231002X',
  phone: '13800138000',
});
controller.updateRepresentative('business_administrator', {
  attestationAccepted: true,
  fullName: '李四',
  phone: '13900139000',
});

for (let step = 0; step < 5; step += 1) {
  const moved = controller.next();
  const state = controller.getState();
  console.log(
    `next()#${step + 1} moved=${moved} step=${state.step} errors=${state.fieldErrors.map((e) => e.field).join(',') || 'none'}`,
  );
}
