/**
 * The certification flow controller: one state machine for every surface.
 *
 * The controller owns what the flow means — which step comes next, what may
 * advance, what a submission sends, and what an outcome looks like. It owns no
 * rendering, no routing, and no transport: a surface subscribes, renders
 * `getState()`, and calls the actions.
 *
 * Two rules make this safe to share across seven very different clients:
 *
 * 1. Every external await is bounded by `requestTimeoutMs` and honours the
 *    caller's `AbortSignal`, so a mini-program's 10 s request ceiling and a
 *    desktop's longer one are configuration, not a fork of the code.
 * 2. The step order is a function of the draft, not of a hard-coded array of
 *    screens. Changing the jurisdiction changes the questions that follow, and
 *    the controller recomputes them.
 */

import type {
  SdkworkEnterpriseCertificationDraft,
  SdkworkEnterpriseCertificationFieldError,
  SdkworkEnterpriseCertificationGateway,
  SdkworkEnterpriseCertificationJurisdiction,
  SdkworkEnterpriseCertificationProfile,
  SdkworkEnterpriseCertificationState,
  SdkworkEnterpriseCertificationStep,
  SdkworkEnterpriseCertificationSubmission,
  SdkworkEnterpriseEvidenceFile,
  SdkworkEnterpriseEvidenceKind,
  SdkworkEnterpriseEvidenceMimeType,
  SdkworkEnterpriseRepresentativeRole,
} from '../types/contracts.ts';
import {
  SdkworkEnterpriseCertificationError,
  type SdkworkEnterpriseCertificationErrorReason,
} from '../types/contracts.ts';
import {
  createSdkworkEnterpriseCertificationDraft,
  createRepresentativeDraft,
  normalizeE164Phone,
  validateSdkworkEnterpriseCertificationDraft,
  validateSdkworkEnterpriseEvidenceStep,
  validateSdkworkEnterpriseIdentityStep,
  validateSdkworkEnterpriseRepresentativesStep,
} from '../validation/certification-validation.ts';

/** Default ceiling for one gateway call. */
const DEFAULT_REQUEST_TIMEOUT_MS = 15_000;

/** Ordered data-entry steps; the outcome steps are not part of this list. */
const DATA_STEPS: readonly SdkworkEnterpriseCertificationStep[] = [
  'jurisdiction',
  'entity',
  'subject',
  'evidence',
  'representatives',
  'review',
];

/** The complete view state one surface renders. */
export interface SdkworkEnterpriseCertificationViewState {
  /** Current step; the surface switches on it. */
  readonly step: SdkworkEnterpriseCertificationStep;
  /** Every profile the installation serves, in server order. */
  readonly profiles: readonly SdkworkEnterpriseCertificationProfile[];
  /** The profile selected by `draft.jurisdiction`, when chosen. */
  readonly profile: SdkworkEnterpriseCertificationProfile | null;
  /** Everything the applicant entered. */
  readonly draft: SdkworkEnterpriseCertificationDraft;
  /** Field errors for the step currently shown, cleared on any edit. */
  readonly fieldErrors: readonly SdkworkEnterpriseCertificationFieldError[];
  /** Normalized failure of the last action, rendered as a banner. */
  readonly error: SdkworkEnterpriseCertificationError | null;
  /** The organization the flow certifies. */
  readonly organizationId: string;
  /** Read-back state of the organization, once loaded. */
  readonly organizationState: SdkworkEnterpriseCertificationState | null;
  /** `true` while any gateway call is in flight. */
  readonly busy: boolean;
  /** Evidence kinds still uploadable (the primary slot is single-use). */
  readonly uploadingEvidenceKind: SdkworkEnterpriseEvidenceKind | null;
}

/** Actions a surface calls; all are safe to call while `busy`. */
export interface SdkworkEnterpriseCertificationController {
  /** Reads the profiles and the organization state, then selects a step. */
  open(organizationId: string, options?: { resubmit?: boolean }): Promise<void>;
  /** Re-reads the organization state and recomputes the step. */
  refresh(): Promise<void>;
  /** Chooses the jurisdiction profile and resets jurisdiction-specific answers. */
  selectJurisdiction(jurisdiction: SdkworkEnterpriseCertificationJurisdiction): void;
  /** Patches the draft; clears the field errors for the current step. */
  updateDraft(patch: Partial<SdkworkEnterpriseCertificationDraft>): void;
  /** Patches one representative slot. */
  updateRepresentative(
    role: SdkworkEnterpriseRepresentativeRole,
    patch: Partial<SdkworkEnterpriseCertificationDraft['representatives'][typeof role]>,
  ): void;
  /** Uploads and attaches the certificate of record. */
  attachLicenseEvidence(file: SdkworkEnterpriseEvidenceFile): Promise<void>;
  /** Uploads and attaches one supporting evidence file. */
  attachSupportingEvidence(file: SdkworkEnterpriseEvidenceFile): Promise<void>;
  /** Detaches one supporting evidence file by id. */
  detachSupportingEvidence(evidenceId: string): void;
  /** Advances one step after validating; resolves `true` when it moved. */
  next(): boolean;
  /** Returns to the previous data step. */
  back(): void;
  /** Validates the whole draft and submits (or resubmits). */
  submit(): Promise<void>;
  /** Clears the banner error. */
  dismissError(): void;
  /** Subscribes to state changes; returns the unsubscriber. */
  subscribe(listener: (state: SdkworkEnterpriseCertificationViewState) => void): () => void;
  /** Reads the current state snapshot. */
  getState(): SdkworkEnterpriseCertificationViewState;
}

/** Construction input. */
export interface CreateSdkworkEnterpriseCertificationControllerInput {
  /** Host transport; the core never builds its own client. */
  readonly gateway: SdkworkEnterpriseCertificationGateway;
  /** Per-call ceiling; external awaits must be bounded. Default 15 s. */
  readonly requestTimeoutMs?: number;
  /**
   * Pre-selected jurisdiction.
   *
   * A host that already knows the applicant's region skips the first question;
   * the step then opens on `entity`.
   */
  readonly initialJurisdiction?: SdkworkEnterpriseCertificationJurisdiction;
}

/**
 * Maps one thrown gateway value onto the typed failure the surface renders.
 *
 * @param error - whatever the gateway rejected with.
 * @returns the normalized failure.
 */
export function normalizeSdkworkEnterpriseCertificationError(
  error: unknown,
): SdkworkEnterpriseCertificationError {
  if (error instanceof SdkworkEnterpriseCertificationError) {
    return error;
  }
  if (error instanceof Error && error.name === 'AbortError') {
    return new SdkworkEnterpriseCertificationError('aborted', error.message);
  }
  if (error instanceof Error && error.message.trim().length > 0) {
    return new SdkworkEnterpriseCertificationError('unknown', error.message);
  }
  return new SdkworkEnterpriseCertificationError('unknown', 'Enterprise certification failed.');
}

/** Reasons that leave the flow on the outcome step rather than moving back. */
function outcomeStepFor(status: SdkworkEnterpriseCertificationState['verificationStatus']): SdkworkEnterpriseCertificationStep {
  switch (status) {
    case 'verified':
      return 'verified';
    case 'pending':
      return 'submitted';
    case 'rejected':
      return 'rejected';
    case 'expired':
      return 'expired';
    default:
      return 'jurisdiction';
  }
}

/**
 * Builds the submission payload from a validated draft.
 *
 * Empty optional strings are omitted rather than sent as `""`, so a profile that
 * does not collect a field never teaches the server that the applicant cleared
 * it.
 */
function toSubmission(
  organizationId: string,
  draft: SdkworkEnterpriseCertificationDraft,
): SdkworkEnterpriseCertificationSubmission {
  const jurisdiction = draft.jurisdiction;
  if (jurisdiction === null || draft.licenseEvidence === null) {
    throw new SdkworkEnterpriseCertificationError(
      'invalid',
      'The draft is incomplete and cannot be submitted.',
    );
  }
  const optional = (value: string): string | undefined => {
    const trimmed = value.trim();
    return trimmed.length > 0 ? trimmed : undefined;
  };
  return {
    entityType: draft.entityType as SdkworkEnterpriseCertificationSubmission['entityType'],
    jurisdiction,
    legalName: draft.legalName.trim(),
    licenseEvidenceId: draft.licenseEvidence.evidenceId,
    organizationId,
    representatives: (['legal_representative', 'business_administrator'] as const).map((role) => {
      const representative = draft.representatives[role];
      const phone = normalizeE164Phone(representative.phoneCountryCode, representative.phone) ?? '';
      return {
        attestationAccepted: representative.attestationAccepted,
        ...(optional(representative.email) === undefined
          ? {}
          : { email: optional(representative.email) }),
        fullName: representative.fullName.trim(),
        ...(optional(representative.idDocumentNumber) === undefined
          ? {}
          : { idDocumentNumber: optional(representative.idDocumentNumber) }),
        ...(optional(representative.idDocumentCountry) === undefined
          ? {}
          : { idDocumentCountry: optional(representative.idDocumentCountry) }),
        ...(optional(representative.idDocumentType) === undefined
          ? {}
          : { idDocumentType: optional(representative.idDocumentType) }),
        phone,
        ...(optional(representative.phoneCountryCode) === undefined
          ? {}
          : { phoneCountryCode: optional(representative.phoneCountryCode) }),
        role,
      };
    }),
    ...(optional(draft.registeredAddress) === undefined
      ? {}
      : { registeredAddress: optional(draft.registeredAddress) }),
    ...(jurisdiction === 'OVERSEAS' && optional(draft.registrationCountry) !== undefined
      ? { registrationCountry: optional(draft.registrationCountry)?.toUpperCase() }
      : {}),
    subjectId: draft.subjectId.trim().toUpperCase(),
    subjectIdType: draft.subjectIdType as SdkworkEnterpriseCertificationSubmission['subjectIdType'],
    supportingEvidenceIds: draft.supportingEvidence.map((entry) => entry.evidenceId),
    ...(optional(draft.taxId) === undefined ? {} : { taxId: optional(draft.taxId) }),
    ...(optional(draft.tradingName) === undefined ? {} : { tradingName: optional(draft.tradingName) }),
    verificationMethod: 'manual',
  };
}

/**
 * Bounds one gateway call by the controller's timeout and the caller's signal.
 *
 * The deadline rejects the returned promise itself. Waiting for the gateway to
 * observe `signal` would make the ceiling advisory: a client that ignores the
 * signal (or a platform whose fetch cannot be cancelled) would leave the
 * surface stuck in a spinner forever, which is exactly the failure a mini
 * program's 10 s request limit produces.
 *
 * The timer is cleared on settle so a completed call never keeps a mini-program
 * page alive.
 */
async function withTimeout<T>(
  run: (signal: AbortSignal) => Promise<T>,
  timeoutMs: number,
  outerSignal?: AbortSignal,
): Promise<T> {
  const controller = new AbortController();
  const onOuterAbort = (): void => controller.abort();
  outerSignal?.addEventListener('abort', onOuterAbort, { once: true });
  let timer: ReturnType<typeof setTimeout> | undefined;
  const deadline = new Promise<never>((_resolve, reject) => {
    timer = setTimeout(() => {
      controller.abort();
      const error = new Error(`Request timed out after ${timeoutMs} ms.`);
      error.name = 'AbortError';
      reject(error);
    }, timeoutMs);
  });
  try {
    return await Promise.race([run(controller.signal), deadline]);
  } finally {
    if (timer !== undefined) {
      clearTimeout(timer);
    }
    outerSignal?.removeEventListener('abort', onOuterAbort);
  }
}

/**
 * Creates the certification controller.
 *
 * @param input - the host gateway and its request budget.
 * @returns the controller the surface binds to.
 */
export function createSdkworkEnterpriseCertificationController(
  input: CreateSdkworkEnterpriseCertificationControllerInput,
): SdkworkEnterpriseCertificationController {
  const { gateway } = input;
  const timeoutMs = input.requestTimeoutMs ?? DEFAULT_REQUEST_TIMEOUT_MS;

  // `resubmitPending` is captured at open time: the same controller serves the
  // first submission and a re-submission, and only the action differs.
  let resubmitPending = false;
  let state: SdkworkEnterpriseCertificationViewState = {
    busy: false,
    draft: createSdkworkEnterpriseCertificationDraft(input.initialJurisdiction ?? null),
    error: null,
    fieldErrors: [],
    organizationId: '',
    organizationState: null,
    profile: null,
    profiles: [],
    step: 'loading',
    uploadingEvidenceKind: null,
  };
  const listeners = new Set<(state: SdkworkEnterpriseCertificationViewState) => void>();

  function emit(): void {
    for (const listener of listeners) {
      listener(state);
    }
  }

  function patch(next: Partial<SdkworkEnterpriseCertificationViewState>): void {
    state = { ...state, ...next };
    emit();
  }

  function resolveProfile(
    profiles: readonly SdkworkEnterpriseCertificationProfile[],
    jurisdiction: SdkworkEnterpriseCertificationJurisdiction | null,
  ): SdkworkEnterpriseCertificationProfile | null {
    if (jurisdiction === null) {
      return null;
    }
    return profiles.find((entry) => entry.jurisdiction === jurisdiction) ?? null;
  }

  /**
   * Selects the landing step after a read-back.
   *
   * A decided state (verified, pending) wins over the draft: the applicant must
   * see the outcome before any input.
   *
   * A rejected or expired organization lands on its outcome step, unless the
   * host opened the flow for a re-submission — then the form starts over, and the
   * outcome screen stays reachable through `back()`.
   *
   * An organization the caller cannot submit for lands on `forbidden` so the
   * component explains the role requirement instead of rendering an unusable
   * form.
   */
  function resolveLandingStep(): SdkworkEnterpriseCertificationStep {
    const organization = state.organizationState;
    if (organization === null) {
      return 'loadFailed';
    }
    const outcome = outcomeStepFor(organization.verificationStatus);
    if (outcome === 'verified' || outcome === 'submitted') {
      return outcome;
    }
    if (outcome === 'rejected' || outcome === 'expired') {
      if (!organization.canSubmit && !organization.canResubmit) {
        return 'forbidden';
      }
      return resubmitPending ? 'jurisdiction' : outcome;
    }
    if (!organization.canSubmit) {
      return 'forbidden';
    }
    if (state.draft.jurisdiction === null) {
      return 'jurisdiction';
    }
    // The host preselected the jurisdiction (or a re-submission kept it), so
    // the applicant starts on the company identity instead of re-answering a
    // question the page already answered.
    return 'entity';
  }

  function applyStep(step: SdkworkEnterpriseCertificationStep): void {
    patch({ step });
  }

  async function load(organizationId: string): Promise<void> {
    patch({ busy: true, error: null, organizationId, step: 'loading' });
    try {
      const [profiles, organizationState] = await withTimeout(
        (signal) =>
          Promise.all([
            gateway.listProfiles(signal),
            gateway.retrieveState(organizationId, signal),
          ]),
        timeoutMs,
      );
      const jurisdiction =
        state.draft.jurisdiction ?? input.initialJurisdiction ?? null;
      patch({
        busy: false,
        draft: state.draft.jurisdiction === jurisdiction
          ? state.draft
          : { ...state.draft, jurisdiction },
        organizationState,
        profile: resolveProfile(profiles, jurisdiction),
        profiles,
        step: 'loading',
      });
      applyStep(resolveLandingStep());
    } catch (error) {
      const normalized = normalizeSdkworkEnterpriseCertificationError(error);
      patch({
        busy: false,
        error: normalized,
        step:
          normalized.reason === 'forbidden'
            ? 'forbidden'
            : 'loadFailed',
      });
    }
  }

  return {
    attachLicenseEvidence(file) {
      const organizationId = state.organizationId;
      const profile = state.profile;
      if (organizationId.length === 0 || profile === null) {
        return Promise.resolve();
      }
      patch({ busy: true, uploadingEvidenceKind: profile.primaryEvidenceKind });
      return withTimeout(async (signal) => {
        const contentBase64 = await file.readBase64();
        return gateway.uploadEvidence(
          {
            contentBase64,
            contentType: assertEvidenceMime(file.mimeType),
            evidenceKind: profile.primaryEvidenceKind,
            fileName: file.fileName,
            organizationId,
          },
          signal,
        );
      }, Math.max(timeoutMs, 60_000))
        .then((evidence) => {
          patch({
            busy: false,
            draft: { ...state.draft, licenseEvidence: evidence },
            uploadingEvidenceKind: null,
          });
        })
        .catch((error: unknown) => {
          const normalized = normalizeSdkworkEnterpriseCertificationError(error);
          patch({
            busy: false,
            error:
              normalized.reason === 'unknown'
                ? new SdkworkEnterpriseCertificationError(
                    'evidence_upload_failed',
                    normalized.message,
                  )
                : normalized,
            uploadingEvidenceKind: null,
          });
        });
    },

    attachSupportingEvidence(file) {
      const organizationId = state.organizationId;
      if (organizationId.length === 0) {
        return Promise.resolve();
      }
      patch({ busy: true, uploadingEvidenceKind: 'other' });
      return withTimeout(async (signal) => {
        const contentBase64 = await file.readBase64();
        return gateway.uploadEvidence(
          {
            contentBase64,
            contentType: assertEvidenceMime(file.mimeType),
            evidenceKind: 'other',
            fileName: file.fileName,
            organizationId,
          },
          signal,
        );
      }, Math.max(timeoutMs, 60_000))
        .then((evidence) => {
          patch({
            busy: false,
            draft: {
              ...state.draft,
              supportingEvidence: [...state.draft.supportingEvidence, evidence],
            },
            uploadingEvidenceKind: null,
          });
        })
        .catch((error: unknown) => {
          const normalized = normalizeSdkworkEnterpriseCertificationError(error);
          patch({
            busy: false,
            error:
              normalized.reason === 'unknown'
                ? new SdkworkEnterpriseCertificationError(
                    'evidence_upload_failed',
                    normalized.message,
                  )
                : normalized,
            uploadingEvidenceKind: null,
          });
        });
    },

    back() {
      const index = DATA_STEPS.indexOf(state.step);
      if (index <= 0) {
        return;
      }
      applyStep(DATA_STEPS[index - 1] ?? 'jurisdiction');
      patch({ fieldErrors: [] });
    },

    detachSupportingEvidence(evidenceId) {
      patch({
        draft: {
          ...state.draft,
          supportingEvidence: state.draft.supportingEvidence.filter(
            (entry) => entry.evidenceId !== evidenceId,
          ),
        },
      });
    },

    dismissError() {
      patch({ error: null });
    },

    getState() {
      return state;
    },

    next() {
      const step = state.step;
      let errors: readonly SdkworkEnterpriseCertificationFieldError[] = [];
      if (step === 'entity' || step === 'subject') {
        errors = validateSdkworkEnterpriseIdentityStep(state.draft, state.profile);
      } else if (step === 'jurisdiction') {
        if (state.draft.jurisdiction === null) {
          errors = validateSdkworkEnterpriseIdentityStep(state.draft, null);
        } else {
          applyStep('entity');
          patch({ fieldErrors: [] });
          return true;
        }
      } else if (step === 'evidence') {
        errors = validateSdkworkEnterpriseEvidenceStep(state.draft, state.profile);
      } else if (step === 'representatives') {
        errors = validateSdkworkEnterpriseRepresentativesStep(state.draft);
      }
      if (errors.length > 0) {
        patch({ fieldErrors: errors });
        return false;
      }
      const index = DATA_STEPS.indexOf(step);
      const next = DATA_STEPS[index + 1];
      if (next === undefined) {
        return false;
      }
      applyStep(next);
      patch({ fieldErrors: [] });
      return true;
    },

    open(organizationId, options) {
      resubmitPending = options?.resubmit === true;
      const jurisdiction = state.draft.jurisdiction ?? input.initialJurisdiction ?? null;
      state = {
        ...state,
        draft: { ...state.draft, jurisdiction },
      };
      return load(organizationId);
    },

    refresh() {
      if (state.organizationId.length === 0) {
        return Promise.resolve();
      }
      return load(state.organizationId);
    },

    selectJurisdiction(jurisdiction) {
      // A jurisdiction change invalidates jurisdiction-specific answers: a CN
      // credit code is not an overseas registration number and vice versa.
      patch({
        draft: {
          ...state.draft,
          entityType: '',
          jurisdiction,
          registeredAddress: jurisdiction === 'OVERSEAS' ? state.draft.registeredAddress : '',
          registrationCountry: jurisdiction === 'OVERSEAS' ? '' : 'CN',
          representatives: {
            business_administrator: {
              ...state.draft.representatives.business_administrator,
              phoneCountryCode: jurisdiction === 'OVERSEAS' ? '' : '86',
            },
            legal_representative: {
              ...state.draft.representatives.legal_representative,
              idDocumentNumber: '',
              idDocumentType:
                jurisdiction === 'OVERSEAS'
                  ? ''
                  : state.draft.representatives.legal_representative.idDocumentType,
              phoneCountryCode: jurisdiction === 'OVERSEAS' ? '' : '86',
            },
          },
          subjectId: '',
          subjectIdType: '',
          taxId: '',
        },
        fieldErrors: [],
        profile: resolveProfile(state.profiles, jurisdiction),
        step: 'entity',
      });
    },

    submit() {
      const errors = validateSdkworkEnterpriseCertificationDraft(state.draft, state.profile);
      if (errors.length > 0) {
        const firstField = errors[0]?.field ?? '';
        // Land on the step that owns the first failing field so the applicant
        // sees the message instead of a banner about a screen they cannot see.
        const target: SdkworkEnterpriseCertificationStep = firstField.startsWith('representatives')
          ? 'representatives'
          : firstField === 'licenseEvidence' || firstField === 'supportingEvidence'
            ? 'evidence'
            : 'subject';
        patch({ fieldErrors: errors, step: target });
        return Promise.resolve();
      }
      let submission: SdkworkEnterpriseCertificationSubmission;
      try {
        submission = toSubmission(state.organizationId, state.draft);
      } catch (error) {
        patch({ error: normalizeSdkworkEnterpriseCertificationError(error) });
        return Promise.resolve();
      }
      patch({ busy: true, error: null, step: 'submitting' });
      const call = resubmitPending
        ? gateway.resubmit(submission)
        : gateway.submit(submission);
      return withTimeout(() => call, timeoutMs)
        .then(() => load(state.organizationId))
        .catch((error: unknown) => {
          const normalized = normalizeSdkworkEnterpriseCertificationError(error);
          patch({ busy: false, error: normalized, step: 'review' });
        });
    },

    subscribe(listener) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },

    updateDraft(patchInput) {
      // Editing any field clears the step's errors: a stale "required" beside a
      // filled input is worse than no message at all.
      patch({ draft: { ...state.draft, ...patchInput }, fieldErrors: [] });
    },

    updateRepresentative(role, patchInput) {
      patch({
        draft: {
          ...state.draft,
          representatives: {
            ...state.draft.representatives,
            [role]: { ...state.draft.representatives[role], ...patchInput },
          },
        },
        fieldErrors: [],
      });
    },
  };
}

/** Asserts a file MIME type the evidence endpoint accepts. */
function assertEvidenceMime(mimeType: string): SdkworkEnterpriseEvidenceMimeType {
  if (
    mimeType === 'image/jpeg'
    || mimeType === 'image/png'
    || mimeType === 'image/webp'
    || mimeType === 'application/pdf'
  ) {
    return mimeType;
  }
  throw new SdkworkEnterpriseCertificationError(
    'invalid',
    `Unsupported evidence type: ${mimeType}`,
  );
}

/** Exported for tests and surfaces that need the ordered data steps. */
export const SDKWORK_ENTERPRISE_CERTIFICATION_DATA_STEPS = DATA_STEPS;

/** Exported so a surface can map a status onto its landing step. */
export { outcomeStepFor };

/** Exported so a surface can build an empty draft after a jurisdiction change. */
export { createRepresentativeDraft };
