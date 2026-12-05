/** View types for the PC enterprise certification surface. */

import type {
  SdkworkEnterpriseCertificationController,
  SdkworkEnterpriseCertificationErrorReason,
  SdkworkEnterpriseCertificationViewState,
  SdkworkEnterpriseEvidenceFile,
} from '@sdkwork/iam-enterprise-certification-core';

/** One ordered data-entry step the surface renders. */
export type PkgCertificationStepView =
  | 'jurisdiction'
  | 'entity'
  | 'subject'
  | 'evidence'
  | 'representatives'
  | 'review';

/** Notice tone a status or banner paints with. */
export type PkgCertificationStatusTone = 'danger' | 'info' | 'neutral' | 'success' | 'warning';

/** Banner model for a normalized failure. */
export interface PkgCertificationErrorView {
  readonly messageKey: string;
  readonly reason: SdkworkEnterpriseCertificationErrorReason;
  readonly requiresLogin: boolean;
  readonly canRetry: boolean;
}

/** Copy lookup the host supplies. */
export type PkgCertificationTranslate = (key: string, defaultValue?: string) => string;

/** Props of the certification wizard. */
export interface SdkworkIamPcEnterpriseCertificationProps {
  /** The organization being certified; an administration target id. */
  readonly organizationId: string;
  /** Host controller over its own gateway. */
  readonly controller: SdkworkEnterpriseCertificationController;
  /** Route path the surface navigates back to on completion or cancel. */
  readonly onClose?: () => void;
  /** Opens the host sign-in surface for an expired session. */
  readonly onLoginRequired?: () => void;
  /** Toast sink; the surface renders its own banners when omitted. */
  readonly onNotify?: (message: string, tone: 'error' | 'info' | 'success') => void;
  /**
   * Reads a picked file into an {@link SdkworkEnterpriseEvidenceFile}.
   *
   * The surface has an `<input type="file">` but the base64 read is a platform
   * concern (FileReader in a browser, `readFile` in a Tauri host), so the host
   * supplies it. Omitted means the default `FileReader` implementation.
   */
  readonly readEvidenceFile?: (file: File) => Promise<SdkworkEnterpriseEvidenceFile>;
  /** Copy lookup; omitted resolves the canonical bundle. */
  readonly translate?: PkgCertificationTranslate;
  /** Whether the flow opens for a re-submission after a rejection. */
  readonly resubmit?: boolean;
}

/** Props of the compact status card shown wherever a status is needed. */
export interface SdkworkIamPcEnterpriseCertificationStatusCardProps {
  readonly organizationId: string;
  readonly controller: SdkworkEnterpriseCertificationController;
  /** Opens the full wizard on the outcome step's action. */
  readonly onStartCertification?: (options: { resubmit: boolean }) => void;
  readonly translate?: PkgCertificationTranslate;
  /** Whether to render the detailed record when certified or under review. */
  readonly showDetail?: boolean;
}

/** Props of the user-profile entry point. */
export interface SdkworkIamPcEnterpriseCertificationEntryProps {
  /** The organization the signed-in person administers, when any. */
  readonly organizationId?: string;
  readonly controller?: SdkworkEnterpriseCertificationController;
  readonly onStartCertification?: (options: { resubmit: boolean }) => void;
  readonly translate?: PkgCertificationTranslate;
  /** Rendered while the status is still loading. */
  readonly loadingLabel?: string;
}

export type { SdkworkEnterpriseCertificationViewState };
