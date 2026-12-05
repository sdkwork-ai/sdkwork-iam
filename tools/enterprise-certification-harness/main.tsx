import { useEffect, useMemo, useState } from 'react';
import { createRoot } from 'react-dom/client';

import {
  createSdkworkEnterpriseCertificationController,
  type SdkworkEnterpriseCertificationGateway,
  type SdkworkEnterpriseCertificationProfile,
  type SdkworkEnterpriseCertificationState,
  type SdkworkEnterpriseEvidenceDraft,
} from '@sdkwork/iam-enterprise-certification-core';
import {
  SdkworkIamPcEnterpriseCertification,
  SdkworkIamPcEnterpriseCertificationStatusCard,
} from '@sdkwork/iam-pc-enterprise-certification';
import { sdkworkEnterpriseCertificationZhCnMessages as sdkworkEnterpriseCertificationPcZhCnMessages } from '@sdkwork/iam-enterprise-certification-core/i18n';

/**
 * Visual review harness for the enterprise certification component.
 *
 * It renders the shipped components over a scripted gateway, one scenario per
 * URL (`?scenario=<id>`), so a screenshot of each state can be captured without a
 * database, a session, or an operator. The gateway answers exactly what the
 * IAM app-api answers for that state — the shapes come from
 * `enterprise_certification.rs` — so the rendered screens are the real ones.
 */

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

const RECORDED_EVIDENCE: SdkworkEnterpriseEvidenceDraft = {
  byteSize: 248_113,
  evidenceId: 'iamev-demo',
  evidenceKind: 'business_license',
  fileName: '营业执照.png',
  mimeType: 'image/png',
};

function stateFor(status: SdkworkEnterpriseCertificationState['verificationStatus']): SdkworkEnterpriseCertificationState {
  const base: SdkworkEnterpriseCertificationState = {
    canResubmit: false,
    canSubmit: true,
    certification: null,
    organizationId: 'iamorg-demo',
    requiredActions: ['submit_certification'],
    verificationStatus: status,
  };
  switch (status) {
    case 'pending':
      return {
        ...base,
        canResubmit: false,
        certification: {
          certificationId: 'iamcert-1',
          canResubmit: false,
          entityType: 'enterprise_legal_person',
          jurisdiction: 'CN',
          legalName: '深圳市示例科技有限公司',
          licenseEvidenceId: RECORDED_EVIDENCE.evidenceId,
          representatives: [],
          status: 'pending',
          subjectId: '91440300708461136T',
          subjectIdType: 'unified_social_credit_code',
          submittedAt: '2026-12-05T08:20:00Z',
          supportingEvidenceIds: [],
          verificationMethod: 'manual',
        },
        requiredActions: ['await_review'],
      };
    case 'verified':
      return {
        ...base,
        canSubmit: false,
        certification: {
          certificationId: 'iamcert-1',
          canResubmit: false,
          entityType: 'enterprise_legal_person',
          jurisdiction: 'CN',
          legalName: '深圳市示例科技有限公司',
          licenseEvidenceId: RECORDED_EVIDENCE.evidenceId,
          representatives: [],
          status: 'verified',
          subjectId: '91440300708461136T',
          subjectIdType: 'unified_social_credit_code',
          submittedAt: '2026-12-05T08:20:00Z',
          supportingEvidenceIds: [],
          validUntil: '2027-12-05T08:20:00Z',
          verificationMethod: 'manual',
        },
        requiredActions: [],
        verificationStatus: 'verified',
      };
    case 'rejected':
      return {
        ...base,
        canResubmit: true,
        certification: {
          certificationId: 'iamcert-1',
          canResubmit: true,
          entityType: 'enterprise_legal_person',
          jurisdiction: 'CN',
          legalName: '深圳市示例科技有限公司',
          licenseEvidenceId: RECORDED_EVIDENCE.evidenceId,
          rejectionReason: '营业执照照片模糊，公司名称无法辨认，请重新上传清晰的原件照片。',
          representatives: [],
          status: 'rejected',
          subjectId: '91440300708461136T',
          subjectIdType: 'unified_social_credit_code',
          submittedAt: '2026-12-05T08:20:00Z',
          supportingEvidenceIds: [],
          verificationMethod: 'manual',
        },
        requiredActions: ['resubmit_certification'],
        verificationStatus: 'rejected',
      };
    case 'expired':
      return {
        ...base,
        canResubmit: true,
        certification: {
          certificationId: 'iamcert-1',
          canResubmit: true,
          entityType: 'enterprise_legal_person',
          jurisdiction: 'CN',
          legalName: '深圳市示例科技有限公司',
          licenseEvidenceId: RECORDED_EVIDENCE.evidenceId,
          representatives: [],
          status: 'expired',
          subjectId: '91440300708461136T',
          subjectIdType: 'unified_social_credit_code',
          submittedAt: '2025-12-05T08:20:00Z',
          supportingEvidenceIds: [],
          validUntil: '2026-12-05T08:20:00Z',
          verificationMethod: 'manual',
        },
        requiredActions: ['resubmit_certification'],
        verificationStatus: 'expired',
      };
    case 'revoked':
      return { ...base, canSubmit: false, requiredActions: ['request_administrator'], verificationStatus: 'revoked' };
    default:
      return base;
  }
}

function createScriptedGateway(organizationState: SdkworkEnterpriseCertificationState): SdkworkEnterpriseCertificationGateway {
  return {
    listProfiles: () => Promise.resolve([CN_PROFILE, OVERSEAS_PROFILE]),
    resubmit: () => Promise.resolve(),
    retrieveState: () => Promise.resolve(organizationState),
    submit: () => Promise.resolve(),
    uploadEvidence: (input) => Promise.resolve({
      ...RECORDED_EVIDENCE,
      byteSize: input.contentBase64.length * 3,
      evidenceKind: input.evidenceKind,
      fileName: input.fileName,
      mimeType: input.contentType,
    }),
  };
}

const copy = (key: string, fallback?: string): string =>
  sdkworkEnterpriseCertificationPcZhCnMessages[key] ?? fallback ?? key;

/** Fills a complete CN draft so the review screen has real content. */
function fillCnDraft(controller: ReturnType<typeof createSdkworkEnterpriseCertificationController>): void {
  controller.updateDraft({
    entityType: 'enterprise_legal_person',
    legalName: '深圳市示例科技有限公司',
    licenseEvidence: RECORDED_EVIDENCE,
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
    email: 'finance@example.com',
    fullName: '李四',
    phone: '13900139000',
  });
}

const SCENARIOS = {
  card_unverified: { kind: 'card', status: 'unverified' },
  card_pending: { kind: 'card', status: 'pending' },
  card_verified: { kind: 'card', status: 'verified' },
  card_rejected: { kind: 'card', status: 'rejected' },
  wizard_jurisdiction: { kind: 'wizard', status: 'unverified', prepare: 'jurisdiction' },
  wizard_entity: { kind: 'wizard', status: 'unverified', prepare: 'entity' },
  wizard_subject: { kind: 'wizard', status: 'unverified', prepare: 'subject' },
  wizard_evidence: { kind: 'wizard', status: 'unverified', prepare: 'evidence' },
  wizard_representatives: { kind: 'wizard', status: 'unverified', prepare: 'representatives' },
  wizard_review: { kind: 'wizard', status: 'unverified', prepare: 'review' },
  wizard_pending: { kind: 'wizard', status: 'pending' },
  wizard_verified: { kind: 'wizard', status: 'verified' },
  wizard_rejected: { kind: 'wizard', status: 'rejected' },
  wizard_expired: { kind: 'wizard', status: 'expired' },
  wizard_forbidden: { kind: 'wizard', status: 'unverified', forbidden: true },
} as const;

type ScenarioId = keyof typeof SCENARIOS;

/**
 * Advances the controller to `target` from a child effect.
 *
 * React runs child effects before parent effects, and the harness's `open()`
 * lives in the parent. Ordering the advance here — inside the same tree that
 * renders the shipped component — means the component has already subscribed by
 * the time each `next()` fires, so every intermediate step is rendered instead of
 * collapsing into the final one.
 */
function AdvanceTo({
  controller,
  target,
}: {
  controller: ReturnType<typeof createSdkworkEnterpriseCertificationController>;
  target: 'entity' | 'subject' | 'evidence' | 'representatives' | 'review';
}) {
  useEffect(() => {
    // `open()` already lands on `entity`, so landing on `entity` needs zero
    // advances and `review` needs four.
    const order = ['entity', 'subject', 'evidence', 'representatives', 'review'] as const;
    const advances = Math.max(0, order.indexOf(target));
    // The advance waits for the profile, not for a guessed delay: `next()`
    // validates against the selected profile, and against an unresolved profile
    // every field is rejected, so the first `next()` would be spent on a failed
    // check and every later screen would land one step early.
    let cancelled = false;
    const poll = setInterval(() => {
      if (cancelled) {
        return;
      }
      if (controller.getState().profile === null) {
        return;
      }
      clearInterval(poll);
      for (let step = 0; step < advances; step += 1) {
        controller.next();
      }
    }, 10);
    return () => {
      cancelled = true;
      clearInterval(poll);
    };
  }, [controller, target]);
  return null;
}

function readScenario(): ScenarioId {
  const requested = new URLSearchParams(window.location.search).get('scenario');
  return requested && requested in SCENARIOS ? (requested as ScenarioId) : 'wizard_jurisdiction';
}

function Harness() {
  const scenarioId = readScenario();
  // `SCENARIOS` entries are module-level constants, so this reference is stable
  // across renders. A freshly-built object here would re-run the mount effect on
  // every render and reset the step machine.
  const scenario = SCENARIOS[scenarioId] as {
    kind: 'card' | 'wizard';
    status: SdkworkEnterpriseCertificationState['verificationStatus'];
    prepare?: 'jurisdiction' | 'entity' | 'subject' | 'evidence' | 'representatives' | 'review';
    forbidden?: boolean;
  };
  const [ready, setReady] = useState(false);
  // Mirrors the controller into React so the tree re-renders after the scripted
  // step advance. The component subscribes on its own, but that subscription is
  // installed in an effect that React runs *after* the mount effect below, so the
  // steps taken here would otherwise never reach a render.
  const [, forceRender] = useState(0);

  const controller = useMemo(() => {
    const organizationState = scenario.forbidden
      ? { ...stateFor('unverified'), canSubmit: false, requiredActions: ['request_administrator'] as const }
      : stateFor(scenario.status);
    const created = createSdkworkEnterpriseCertificationController({
      gateway: createScriptedGateway(organizationState as SdkworkEnterpriseCertificationState),
      initialJurisdiction: scenario.kind === 'card' ? undefined : scenario.prepare === 'jurisdiction' ? undefined : 'CN',
    });
    // Fill the draft up front so the very first render of the shipped component
    // already has the applicant's answers; only the step cursor is advanced
    // afterwards, from a child effect.
    if (scenario.kind === 'wizard' && scenario.prepare && scenario.prepare !== 'jurisdiction') {
      fillCnDraft(created);
    }
    return created;
  }, [scenarioId]);

  // `open` is async; flip the flag once the landing step is resolved so the
  // screenshot never catches the loading panel. `useEffect` (not `useMemo`):
  // opening the flow dispatches gateway calls, which is a side effect.
  useEffect(() => {
    let active = true;
    void controller.open('iamorg-demo').then(() => {
      if (!active) {
        return;
      }
      // The draft is filled before the component mounts, so the first render
      // already carries it. Step advancement is left to the child component
      // (`<AdvanceTo>`), which runs it from its own effect — after the shipped
      // component has subscribed, so every intermediate step is rendered.
      setReady(true);
      forceRender((tick) => tick + 1);
    });
    return () => {
      active = false;
    };
  }, [controller, scenarioId]);

  if (!ready) {
    return <div className="p-10 text-sm text-slate-500">加载中…</div>;
  }

  if (scenario.kind === 'card') {
    return (
      <div className="mx-auto w-full max-w-2xl p-8">
        <SdkworkIamPcEnterpriseCertificationStatusCard
          controller={controller}
          onStartCertification={() => undefined}
          organizationId="iamorg-demo"
          translate={copy}
        />
      </div>
    );
  }

  return (
    <div className="mx-auto w-full max-w-3xl p-8">
      {scenario.kind === 'wizard' && scenario.prepare && scenario.prepare !== 'jurisdiction' ? (
        <AdvanceTo controller={controller} target={scenario.prepare} />
      ) : null}
      <SdkworkIamPcEnterpriseCertification
        controller={controller}
        onClose={() => undefined}
        onNotify={() => undefined}
        organizationId="iamorg-demo"
        // Rejected and expired organizations open on the *outcome* screen so the
        // applicant sees why, then resubmit from there. Opening straight into a
        // blank resubmission form would hide the rejection reason the reviewer
        // wrote, which is the one thing this screen exists to communicate.
        resubmit={false}
        translate={copy}
      />
    </div>
  );
}

createRoot(document.getElementById('root')!).render(
  // Deliberately not wrapped in `<StrictMode>`: its double-invoked effects run
  // `open()` twice, and the second read-back resets the step machine after the
  // harness has already advanced it. The harness is a screenshot tool, not a
  // React correctness surface.
  <Harness />,
);
