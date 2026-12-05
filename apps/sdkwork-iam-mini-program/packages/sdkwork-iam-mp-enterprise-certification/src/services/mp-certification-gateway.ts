/**
 * Mini-program adapter for the shared enterprise certification flow.
 *
 * A mini program cannot use the web stack the PC and H5 surfaces use: there is no
 * `FileReader`, no `AbortSignal` on `wx.request`, and the platform rejects a
 * request that exceeds its own timeout. This package supplies the three things
 * that differ, and nothing else — the steps, the validation, and the payload are
 * the shared core's, unchanged.
 *
 * 1. {@link readSdkworkMpEvidenceFile} reads a chosen image through the platform
 *    file system and base64-encodes it.
 * 2. {@link createSdkworkMpEnterpriseCertificationGateway} maps the generated
 *    SDK port onto the core gateway.
 * 3. {@link createSdkworkMpEnterpriseCertificationController} builds the
 *    controller with a request ceiling below the platform's, so the platform
 *    never kills a request the surface still believes in.
 */

import {
  createSdkworkEnterpriseCertificationController,
  SdkworkEnterpriseCertificationError,
  type SdkworkEnterpriseCertificationController,
  type SdkworkEnterpriseCertificationErrorReason,
  type SdkworkEnterpriseCertificationGateway,
  type SdkworkEnterpriseCertificationState,
  type SdkworkEnterpriseCertificationSubmission,
  type SdkworkEnterpriseEvidenceDraft,
  type SdkworkEnterpriseEvidenceFile,
} from '@sdkwork/iam-enterprise-certification-core';

/**
 * The slice of a mini-program SDK client this adapter needs.
 *
 * Declared structurally so the same code serves `wx`, `my`, and a uni-app build:
 * each of them hands in an object with these methods.
 */
export interface SdkworkIamMpCertificationApiPort {
  readonly iam: {
    readonly enterpriseCertificationProfiles: {
      list(): Promise<{ readonly profiles: readonly import('@sdkwork/iam-enterprise-certification-core').SdkworkEnterpriseCertificationProfile[] }>;
    };
    readonly organizations: {
      readonly enterpriseCertification: {
        create(organizationId: string, body: unknown): Promise<unknown>;
        resubmissions: { create(organizationId: string, body: unknown): Promise<unknown> };
        retrieve(organizationId: string): Promise<SdkworkEnterpriseCertificationState>;
      };
    };
    readonly enterpriseCertifications: {
      readonly evidence: {
        create(query: { readonly organizationId: string }, body: unknown): Promise<unknown>;
      };
    };
  };
}

/**
 * The mini-program file-system surface this adapter needs.
 *
 * A host passes `wx.getFileSystemManager()` (or the `my`/uni-app equivalent)
 * directly; the adapter never touches a platform global itself.
 */
export interface SdkworkIamMpFileSystemPort {
  readFile(options: {
    readonly encoding: 'base64';
    readonly filePath: string;
    readonly success: (result: { readonly data: string }) => void;
    readonly fail: (error: { readonly errMsg?: string }) => void;
  }): void;
}

/**
 * Mini-program platform ceiling for one request.
 *
 * The platform default is 20 s; staying below it keeps the failure ours (a
 * concrete "request timed out" the surface renders) instead of an opaque
 * platform abort.
 */
const MP_REQUEST_TIMEOUT_MS = 12_000;

/** Evidence uploads need a longer ceiling than a metadata read. */
const MP_UPLOAD_TIMEOUT_MS = 30_000;

/**
 * Reads a chosen file into the core's evidence file contract.
 *
 * @param fileSystem - the host's file-system manager.
 * @param filePath - the temporary path the platform returned from
 *   `chooseMedia` / `chooseImage`.
 * @param meta - file name, MIME type, and size the platform reported.
 * @returns the evidence file the controller uploads.
 */
export function readSdkworkMpEvidenceFile(
  fileSystem: SdkworkIamMpFileSystemPort,
  filePath: string,
  meta: { fileName: string; mimeType: string; byteSize: number },
): Promise<SdkworkEnterpriseEvidenceFile> {
  return new Promise((resolve, reject) => {
    fileSystem.readFile({
      encoding: 'base64',
      fail: (error) => {
        reject(
          new SdkworkEnterpriseCertificationError(
            'evidence_upload_failed',
            error.errMsg ?? 'The selected file could not be read.',
          ),
        );
      },
      filePath,
      success: (result) => {
        resolve({
          byteSize: meta.byteSize,
          fileName: meta.fileName,
          mimeType: meta.mimeType,
          readBase64: () => Promise.resolve(result.data),
        });
      },
    });
  });
}

/** Maps a thrown wire failure onto the core vocabulary. */
function toMpCertificationError(error: unknown): SdkworkEnterpriseCertificationError {
  if (error instanceof SdkworkEnterpriseCertificationError) {
    return error;
  }
  const candidate = error as {
    detail?: unknown;
    message?: unknown;
    problem?: { detail?: unknown; status?: unknown };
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
  const segments = detail.split('|');
  const reason: SdkworkEnterpriseCertificationErrorReason =
    status === 401
      ? 'unauthenticated'
      : status === 403
        ? 'forbidden'
        : status === 404
          ? 'not_found'
          : status === 409
            ? detail.includes('registration identifier')
              ? 'duplicate_subject'
              : detail.includes('already certified')
                ? 'already_verified'
                : detail.includes('after a rejection or an expiry')
                  ? 'not_resubmittable'
                  : 'already_pending'
            : status === 422
              ? 'invalid'
              : status === 503
                ? 'unavailable'
                : 'unknown';
  return new SdkworkEnterpriseCertificationError(reason, detail, {
    ...(segments.length >= 3 ? { field: segments[0] } : {}),
    ...(status === undefined ? {} : { httpStatus: status }),
  });
}

/** Builds the wire body from the core submission. */
function toSubmissionBody(submission: SdkworkEnterpriseCertificationSubmission): Record<string, unknown> {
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
 * Builds the certification gateway over a mini-program SDK port.
 *
 * @param api - the generated IAM app SDK client for the mini-program runtime.
 * @returns the gateway the shared controller consumes.
 */
export function createSdkworkMpEnterpriseCertificationGateway(
  api: SdkworkIamMpCertificationApiPort,
): SdkworkEnterpriseCertificationGateway {
  return {
    async listProfiles() {
      try {
        return (await api.iam.enterpriseCertificationProfiles.list()).profiles;
      } catch (error) {
        throw toMpCertificationError(error);
      }
    },

    async resubmit(submission) {
      try {
        await api.iam.organizations.enterpriseCertification.resubmissions.create(
          submission.organizationId,
          toSubmissionBody(submission),
        );
      } catch (error) {
        throw toMpCertificationError(error);
      }
    },

    async retrieveState(organizationId) {
      try {
        const state = await api.iam.organizations.enterpriseCertification.retrieve(organizationId);
        return {
          ...state,
          canResubmit: state.canResubmit === true,
          canSubmit: state.canSubmit === true,
          certification: state.certification ?? null,
          organizationId: state.organizationId || organizationId,
          requiredActions: state.requiredActions ?? [],
        };
      } catch (error) {
        throw toMpCertificationError(error);
      }
    },

    async submit(submission) {
      try {
        await api.iam.organizations.enterpriseCertification.create(
          submission.organizationId,
          toSubmissionBody(submission),
        );
      } catch (error) {
        throw toMpCertificationError(error);
      }
    },

    async uploadEvidence(input) {
      try {
        const result = await api.iam.enterpriseCertifications.evidence.create(
          { organizationId: input.organizationId },
          {
            contentBase64: input.contentBase64,
            contentType: input.contentType,
            evidenceKind: input.evidenceKind,
            fileName: input.fileName,
          },
        );
        const item = (result as { item?: Partial<SdkworkEnterpriseEvidenceDraft> } | undefined)?.item;
        if (!item?.evidenceId) {
          throw new SdkworkEnterpriseCertificationError(
            'evidence_upload_failed',
            'The evidence upload did not return an id.',
          );
        }
        return {
          byteSize: Number(item.byteSize ?? input.contentBase64.length),
          evidenceId: item.evidenceId,
          evidenceKind: item.evidenceKind ?? input.evidenceKind,
          fileName: item.fileName ?? input.fileName,
          mimeType: item.mimeType ?? input.contentType,
        };
      } catch (error) {
        throw toMpCertificationError(error);
      }
    },
  };
}

/**
 * Builds the controller with a mini-program-appropriate request budget.
 *
 * @param api - the mini-program SDK port.
 * @param options - optional jurisdiction preselection.
 * @returns the controller the mini-program page binds to.
 */
export function createSdkworkMpEnterpriseCertificationController(
  api: SdkworkIamMpCertificationApiPort,
  options: { initialJurisdiction?: 'CN' | 'OVERSEAS' } = {},
): SdkworkEnterpriseCertificationController {
  return createSdkworkEnterpriseCertificationController({
    gateway: createSdkworkMpEnterpriseCertificationGateway(api),
    requestTimeoutMs: MP_REQUEST_TIMEOUT_MS,
    ...(options.initialJurisdiction ? { initialJurisdiction: options.initialJurisdiction } : {}),
  });
}

export { MP_REQUEST_TIMEOUT_MS, MP_UPLOAD_TIMEOUT_MS };
