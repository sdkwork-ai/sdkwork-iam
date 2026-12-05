/**
 * The H5 transport adapter for the shared certification port.
 *
 * This is the only file in the package that knows a transport exists. It adapts
 * the generated IAM app SDK surface onto
 * `SdkworkEnterpriseCertificationGateway`, and it maps every wire failure into
 * the closed `SdkworkEnterpriseCertificationError` vocabulary the core renders.
 *
 * Keeping this adapter here (rather than in the core) is what lets the same core
 * run on a mini program whose SDK client is a different shape: each surface
 * supplies its own adapter, and only the constructor differs.
 */

import {
  SdkworkEnterpriseCertificationError,
  type SdkworkEnterpriseCertificationErrorReason,
  type SdkworkEnterpriseCertificationGateway,
  type SdkworkEnterpriseCertificationJurisdiction,
  type SdkworkEnterpriseCertificationProfile,
  type SdkworkEnterpriseCertificationRecord,
  type SdkworkEnterpriseCertificationState,
  type SdkworkEnterpriseCertificationSubmission,
  type SdkworkEnterpriseEvidenceDraft,
  type SdkworkEnterpriseEvidenceFile,
  type SdkworkEnterpriseEvidenceUploadInput,
} from '@sdkwork/iam-enterprise-certification-core';

/**
 * The slice of the generated IAM app SDK this adapter needs.
 *
 * Declaring the port structurally instead of importing the generated client type
 * keeps the package's dependency surface one interface wide: an H5 build, a
 * Capacitor build, and a Tauri build hand in the same shape.
 */
export interface SdkworkIamH5CertificationApiPort {
  readonly iam: {
    readonly enterpriseCertificationProfiles: {
      list(signal?: AbortSignal): Promise<{
        readonly profiles: readonly SdkworkEnterpriseCertificationProfile[];
      }>;
    };
    readonly organizations: {
      readonly enterpriseCertification: {
        create(
          organizationId: string,
          body: unknown,
          signal?: AbortSignal,
        ): Promise<unknown>;
        resubmissions: {
          create(
            organizationId: string,
            body: unknown,
            signal?: AbortSignal,
          ): Promise<unknown>;
        };
        retrieve(
          organizationId: string,
          signal?: AbortSignal,
        ): Promise<SdkworkEnterpriseCertificationState>;
      };
    };
    readonly enterpriseCertifications: {
      readonly evidence: {
        create(
          query: { readonly organizationId: string },
          body: unknown,
          signal?: AbortSignal,
        ): Promise<unknown>;
      };
    };
  };
}

/** Reads a browser `File` into the core's evidence file contract. */
export async function readSdkworkIamH5EvidenceFile(file: File): Promise<SdkworkEnterpriseEvidenceFile> {
  const buffer = await file.arrayBuffer();
  const bytes = new Uint8Array(buffer);
  let binary = '';
  const chunkSize = 0x8000;
  for (let offset = 0; offset < bytes.length; offset += chunkSize) {
    binary += String.fromCharCode(...bytes.subarray(offset, offset + chunkSize));
  }
  return {
    byteSize: file.size,
    fileName: file.name,
    mimeType: file.type || 'application/octet-stream',
    readBase64: () => Promise.resolve(btoa(binary)),
  };
}

/** Wire reason vocabulary the backend sends in `ProblemDetail.detail`. */
function readRejectionReason(detail: string): { field?: string; reason?: string } {
  // Validation failures are `field|reason|explanation`; every other problem is
  // free prose, so only the three-segment shape is parsed.
  const parts = detail.split('|');
  if (parts.length >= 3) {
    return { field: parts[0], reason: parts[1] };
  }
  return {};
}

/** Translates a thrown wire failure into the core vocabulary. */
function toCertificationError(error: unknown): SdkworkEnterpriseCertificationError {
  if (error instanceof SdkworkEnterpriseCertificationError) {
    return error;
  }
  const candidate = error as {
    detail?: unknown;
    message?: unknown;
    problem?: { code?: unknown; detail?: unknown; status?: unknown };
    status?: unknown;
  };
  const status =
    typeof candidate.status === 'number'
      ? candidate.status
      : typeof candidate.problem?.status === 'number'
        ? candidate.problem.status
        : undefined;
  const detail =
    typeof candidate.problem?.detail === 'string'
      ? candidate.problem.detail
      : typeof candidate.detail === 'string'
        ? candidate.detail
        : typeof candidate.message === 'string'
          ? candidate.message
          : '';
  const parsed = readRejectionReason(detail);
  const reason: SdkworkEnterpriseCertificationErrorReason =
    status === 401
      ? 'unauthenticated'
      : status === 403
        ? 'forbidden'
        : status === 404
          ? 'not_found'
          : status === 409
            ? conflictReason(detail)
            : status === 422
              ? 'invalid'
              : status === 503
                ? 'unavailable'
                : (error instanceof Error && error.name === 'AbortError'
                    ? 'aborted'
                    : 'unknown');
  return new SdkworkEnterpriseCertificationError(reason, detail, {
    ...(parsed.field === undefined ? {} : { field: parsed.field }),
    ...(status === undefined ? {} : { httpStatus: status }),
  });
}

/** Classifies a 409 by the message the backend sent. */
function conflictReason(detail: string): SdkworkEnterpriseCertificationErrorReason {
  if (detail.includes('registration identifier')) {
    return 'duplicate_subject';
  }
  if (detail.includes('already certified')) {
    return 'already_verified';
  }
  if (detail.includes('after a rejection or an expiry')) {
    return 'not_resubmittable';
  }
  return 'already_pending';
}

/** Builds the wire body from the core submission. */
function toSubmissionBody(
  submission: SdkworkEnterpriseCertificationSubmission,
): Record<string, unknown> {
  return {
    ...(submission.registrationCountry ? { registrationCountry: submission.registrationCountry } : {}),
    entityType: submission.entityType,
    jurisdiction: submission.jurisdiction,
    legalName: submission.legalName,
    licenseEvidenceId: submission.licenseEvidenceId,
    representatives: submission.representatives.map((representative) => ({ ...representative })),
    subjectId: submission.subjectId,
    subjectIdType: submission.subjectIdType,
    ...(submission.taxId ? { taxId: submission.taxId } : {}),
    supportingEvidenceIds: [...submission.supportingEvidenceIds],
    ...(submission.tradingName ? { tradingName: submission.tradingName } : {}),
    ...(submission.registeredAddress ? { registeredAddress: submission.registeredAddress } : {}),
    verificationMethod: submission.verificationMethod,
  };
}

/**
 * Builds the certification gateway over the generated SDK port.
 *
 * @param api - the generated IAM app SDK client, or a structural equivalent.
 * @returns the gateway the core controller consumes.
 */
export function createSdkworkIamH5EnterpriseCertificationGateway(
  api: SdkworkIamH5CertificationApiPort,
): SdkworkEnterpriseCertificationGateway {
  return {
    async listProfiles(signal) {
      try {
        const result = await api.iam.enterpriseCertificationProfiles.list(signal);
        return result.profiles;
      } catch (error) {
        throw toCertificationError(error);
      }
    },

    async resubmit(submission, signal) {
      try {
        await api.iam.organizations.enterpriseCertification.resubmissions.create(
          submission.organizationId,
          toSubmissionBody(submission),
          signal,
        );
      } catch (error) {
        throw toCertificationError(error);
      }
    },

    async retrieveState(organizationId, signal) {
      try {
        const state = await api.iam.organizations.enterpriseCertification.retrieve(
          organizationId,
          signal,
        );
        return normalizeState(organizationId, state);
      } catch (error) {
        throw toCertificationError(error);
      }
    },

    async submit(submission, signal) {
      try {
        await api.iam.organizations.enterpriseCertification.create(
          submission.organizationId,
          toSubmissionBody(submission),
          signal,
        );
      } catch (error) {
        throw toCertificationError(error);
      }
    },

    async uploadEvidence(input, signal) {
      try {
        const result = await api.iam.enterpriseCertifications.evidence.create(
          { organizationId: input.organizationId },
          {
            contentBase64: input.contentBase64,
            contentType: input.contentType,
            evidenceKind: input.evidenceKind,
            fileName: input.fileName,
          },
          signal,
        );
        return normalizeEvidence(result);
      } catch (error) {
        throw toCertificationError(error);
      }
    },
  };
}

/** Normalizes the read-back state, defaulting a missing record to `null`. */
function normalizeState(
  organizationId: string,
  state: SdkworkEnterpriseCertificationState,
): SdkworkEnterpriseCertificationState {
  const record: SdkworkEnterpriseCertificationRecord | null = state.certification ?? null;
  return {
    ...state,
    canResubmit: state.canResubmit === true,
    canSubmit: state.canSubmit === true,
    certification: record,
    organizationId: state.organizationId || organizationId,
    requiredActions: state.requiredActions ?? [],
  };
}

/** Reads the created evidence id from the create response envelope. */
function normalizeEvidence(result: unknown): SdkworkEnterpriseEvidenceDraft {
  const envelope = result as { item?: Partial<SdkworkEnterpriseEvidenceDraft> } | undefined;
  const item = envelope?.item;
  if (!item?.evidenceId) {
    throw new SdkworkEnterpriseCertificationError(
      'evidence_upload_failed',
      'The evidence upload did not return an id.',
    );
  }
  return {
    byteSize: Number(item.byteSize ?? 0),
    evidenceId: item.evidenceId,
    evidenceKind: item.evidenceKind ?? 'other',
    fileName: item.fileName ?? '',
    mimeType: item.mimeType ?? 'application/pdf',
  };
}

export type { SdkworkEnterpriseCertificationJurisdiction };
