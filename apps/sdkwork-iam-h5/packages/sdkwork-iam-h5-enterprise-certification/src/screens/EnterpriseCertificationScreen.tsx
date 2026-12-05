/**
 * The mobile certification screen.
 *
 * One step per screen with a sticky action bar, which is how a 375 pt viewport
 * is actually used: the applicant scrolls a single question group and taps one
 * primary button, instead of panning a six-column desktop form.
 *
 * Everything except layout comes from the shared core. In particular the
 * validation, the payload shape, and the outcome copy are the PC's, so a
 * support conversation never depends on which app the customer used.
 */

import { useEffect, useMemo, useRef, useState, type ChangeEvent, type ReactElement, type ReactNode } from 'react';

import {
  SDKWORK_ENTERPRISE_REPRESENTATIVE_ROLE_ORDER,
  createSdkworkEnterpriseCertificationController,
  formatSdkworkEnterpriseCertificationMessage,
  sdkworkEnterpriseCertificationMessages,
  type SdkworkEnterpriseCertificationController,
  type SdkworkEnterpriseCertificationDraft,
  type SdkworkEnterpriseCertificationViewState,
  type SdkworkEnterpriseEvidenceFile,
} from '@sdkwork/iam-enterprise-certification-core';

/** Copy lookup; the screen falls back to the canonical bundle. */
export type SdkworkIamH5CertificationTranslate = (key: string, fallback?: string) => string;

/** Props of {@link SdkworkIamH5EnterpriseCertificationScreen}. */
export interface SdkworkIamH5EnterpriseCertificationScreenProps {
  readonly organizationId: string;
  /** Host-built controller; the screen never constructs an SDK client. */
  readonly controller?: SdkworkEnterpriseCertificationController;
  readonly onBack?: () => void;
  readonly onClose?: () => void;
  readonly onLoginRequired?: () => void;
  readonly onNotify?: (message: string, tone: 'error' | 'info' | 'success') => void;
  /** Reads a captured file; omitted uses the browser `FileReader` path. */
  readonly readEvidenceFile?: (file: File) => Promise<SdkworkEnterpriseEvidenceFile>;
  /** Copies prepared per screen; omitted uses the canonical bundle. */
  readonly translate?: SdkworkIamH5CertificationTranslate;
  readonly resubmit?: boolean;
}

const FIELD_CLASS =
  'w-full rounded-xl border border-slate-300 bg-white px-3 py-3 text-base text-slate-900 outline-none focus:border-sky-500 dark:border-white/15 dark:bg-zinc-900 dark:text-white';

/** Reads a browser `File` into the evidence contract. */
async function defaultReadFile(file: File): Promise<SdkworkEnterpriseEvidenceFile> {
  const buffer = await file.arrayBuffer();
  const bytes = new Uint8Array(buffer);
  let binary = '';
  for (let offset = 0; offset < bytes.length; offset += 0x8000) {
    binary += String.fromCharCode(...bytes.subarray(offset, offset + 0x8000));
  }
  return {
    byteSize: file.size,
    fileName: file.name,
    mimeType: file.type || 'application/octet-stream',
    readBase64: () => Promise.resolve(btoa(binary)),
  };
}

/** One labelled mobile field. */
function Field({
  children,
  errorKeys,
  htmlFor,
  label,
  required,
  translate,
}: {
  children: ReactNode;
  errorKeys: readonly string[];
  htmlFor: string;
  label: string;
  required?: boolean;
  translate: SdkworkIamH5CertificationTranslate;
}): ReactElement {
  return (
    <div className="space-y-1.5">
      <label className="block text-sm font-medium text-slate-700 dark:text-slate-200" htmlFor={htmlFor}>
        {label}
        {required ? <span className="ml-0.5 text-red-500">*</span> : null}
      </label>
      {children}
      {errorKeys.map((key) => (
        <p className="text-xs text-red-600 dark:text-red-400" key={key} role="alert">
          {translate(key)}
        </p>
      ))}
    </div>
  );
}

/** Renders the mobile certification flow. */
export function SdkworkIamH5EnterpriseCertificationScreen({
  controller: hostController,
  onBack,
  onClose,
  onLoginRequired,
  onNotify,
  organizationId,
  readEvidenceFile,
  resubmit,
  translate,
}: SdkworkIamH5EnterpriseCertificationScreenProps): ReactElement {
  const controller = useMemo(
    () =>
      hostController ??
      // A host that does not supply a controller cannot submit; the screen still
      // renders the status so the entry point is never a blank page. The
      // gateway-less controller answers from the profiles it cannot load, which
      // surfaces as the honest "load failed" state.
      createSdkworkEnterpriseCertificationController({
        gateway: {
          listProfiles: () =>
            Promise.reject(new Error('Enterprise certification gateway is not configured.')),
          resubmit: () =>
            Promise.reject(new Error('Enterprise certification gateway is not configured.')),
          retrieveState: () =>
            Promise.reject(new Error('Enterprise certification gateway is not configured.')),
          submit: () =>
            Promise.reject(new Error('Enterprise certification gateway is not configured.')),
          uploadEvidence: () =>
            Promise.reject(new Error('Enterprise certification gateway is not configured.')),
        },
      }),
    [hostController],
  );
  const [state, setState] = useState<SdkworkEnterpriseCertificationViewState>(controller.getState());
  const licenseRef = useRef<HTMLInputElement | null>(null);

  const copy = useMemo<SdkworkIamH5CertificationTranslate>(
    () =>
      translate ??
      ((key, fallback) =>
        formatSdkworkEnterpriseCertificationMessage(
          'zh-CN',
          key,
          fallback ?? sdkworkEnterpriseCertificationMessages['en-US'][key],
        )),
    [translate],
  );

  useEffect(() => controller.subscribe(setState), [controller]);
  useEffect(() => {
    void controller.open(organizationId, resubmit ? { resubmit: true } : undefined);
  }, [controller, organizationId, resubmit]);
  useEffect(() => {
    if (state.error?.reason === 'unauthenticated' && onLoginRequired) {
      onLoginRequired();
    }
  }, [onLoginRequired, state.error?.reason]);

  const draft = state.draft;
  const profile = state.profile;

  async function pickLicense(event: ChangeEvent<HTMLInputElement>): Promise<void> {
    const file = event.target.files?.[0];
    event.target.value = '';
    if (!file) {
      return;
    }
    await controller.attachLicenseEvidence(await readSdkworkEvidence(file));
  }

  function readSdkworkEvidence(file: File): Promise<SdkworkEnterpriseEvidenceFile> {
    return (readEvidenceFile ?? defaultReadFile)(file);
  }

  function patchDraft(patch: Partial<SdkworkEnterpriseCertificationDraft>): void {
    controller.updateDraft(patch);
  }

  // Outcome steps are titled by their status copy; every data-entry step has a
  // dedicated title, so the header never falls back to a generic page name.
  const stepTitle =
    STEP_TITLE_KEYS[state.step] ??
    (['submitted', 'verified', 'rejected', 'expired'].includes(state.step)
      ? `enterprise_certification.status.${statusKey(state.step)}_title`
      : 'enterprise_certification.title');

  return (
    <div className="flex min-h-dvh flex-col bg-slate-50 dark:bg-black" data-iam-h5-enterprise-certification>
      <header className="sticky top-0 z-10 flex items-center gap-2 border-b border-slate-200 bg-white/95 px-4 py-3 backdrop-blur dark:border-white/10 dark:bg-zinc-950/95">
        <button
          aria-label={copy('enterprise_certification.action.back')}
          className="rounded-lg p-2 text-slate-500 active:bg-slate-100 dark:hover:bg-white/10"
          onClick={onBack ?? onClose}
          type="button"
        >
          ←
        </button>
        <h1 className="min-w-0 flex-1 truncate text-base font-semibold text-slate-900 dark:text-white">
          {copy(stepTitle)}
        </h1>
      </header>

      <main className="flex-1 space-y-4 px-4 py-4">
        {state.error ? (
          <div
            className="rounded-xl border border-red-200 bg-red-50 px-4 py-3 text-sm text-red-700 dark:border-red-500/30 dark:bg-red-500/10 dark:text-red-300"
            role="alert"
          >
            {copy(messageKeyForError(state.error.reason))}
          </div>
        ) : null}

        {state.step === 'loading' ? (
          <p className="py-16 text-center text-sm text-slate-500">{copy('enterprise_certification.loading')}</p>
        ) : null}

        {state.step === 'loadFailed' ? (
          <div className="space-y-3 py-16 text-center">
            <p className="text-sm text-slate-600 dark:text-slate-300">
              {copy('enterprise_certification.error.load_failed')}
            </p>
            <button
              className="rounded-xl bg-slate-900 px-5 py-2.5 text-sm font-medium text-white dark:bg-white dark:text-slate-900"
              onClick={() => void controller.refresh()}
              type="button"
            >
              {copy('enterprise_certification.action.retry')}
            </button>
          </div>
        ) : null}

        {state.step === 'forbidden' ? (
          <div className="space-y-2 py-16 text-center">
            <h2 className="text-base font-semibold text-slate-900 dark:text-white">
              {copy('enterprise_certification.status.forbidden_title')}
            </h2>
            <p className="text-sm leading-6 text-slate-500">
              {copy('enterprise_certification.status.forbidden_description')}
            </p>
          </div>
        ) : null}

        {state.step === 'jurisdiction' && profile === null ? (
          <section className="space-y-3">
            <p className="text-sm leading-6 text-slate-500">
              {copy('enterprise_certification.step.jurisdiction_hint')}
            </p>
            {state.profiles.map((entry) => (
              <button
                className="w-full rounded-xl border border-slate-200 bg-white px-4 py-4 text-left active:bg-slate-50 dark:border-white/10 dark:bg-zinc-950"
                key={entry.jurisdiction}
                onClick={() => { controller.selectJurisdiction(entry.jurisdiction); }}
                type="button"
              >
                <span className="block text-sm font-semibold text-slate-900 dark:text-white">
                  {copy(
                    entry.jurisdiction === 'CN'
                      ? 'enterprise_certification.jurisdiction.cn'
                      : 'enterprise_certification.jurisdiction.overseas',
                  )}
                </span>
                <span className="mt-1 block text-xs leading-5 text-slate-500">
                  {copy(
                    entry.jurisdiction === 'CN'
                      ? 'enterprise_certification.jurisdiction.cn_hint'
                      : 'enterprise_certification.jurisdiction.overseas_hint',
                  )}
                </span>
              </button>
            ))}
          </section>
        ) : null}

        {profile && draft.jurisdiction ? (
          <section className="space-y-4">
            {state.step === 'entity' ? (
              <>
                <Field
                  errorKeys={fieldErrors(state, 'entityType')}
                  htmlFor="h5-cert-entity"
                  label={copy('enterprise_certification.field.entity_type')}
                  required
                  translate={copy}
                >
                  <select
                    className={FIELD_CLASS}
                    id="h5-cert-entity"
                    onChange={(event) => {
                      patchDraft({ entityType: event.target.value as SdkworkEnterpriseCertificationDraft['entityType'] });
                    }}
                    value={draft.entityType}
                  >
                    <option value="">{copy('enterprise_certification.field.entity_type_placeholder')}</option>
                    {profile.entityTypes.map((entityType) => (
                      <option key={entityType} value={entityType}>
                        {copy(`enterprise_certification.entity_type.${entityType}`)}
                      </option>
                    ))}
                  </select>
                </Field>
                <Field
                  errorKeys={fieldErrors(state, 'legalName')}
                  htmlFor="h5-cert-legal-name"
                  label={copy('enterprise_certification.field.legal_name')}
                  required
                  translate={copy}
                >
                  <input
                    className={FIELD_CLASS}
                    id="h5-cert-legal-name"
                    onChange={(event) => { patchDraft({ legalName: event.target.value }); }}
                    value={draft.legalName}
                  />
                </Field>
                {profile.fields.registrationCountry ? (
                  <>
                    <Field
                      errorKeys={fieldErrors(state, 'registrationCountry')}
                      htmlFor="h5-cert-country"
                      label={copy('enterprise_certification.field.registration_country')}
                      required
                      translate={copy}
                    >
                      <input
                        className={FIELD_CLASS}
                        id="h5-cert-country"
                        maxLength={2}
                        onChange={(event) => {
                          patchDraft({ registrationCountry: event.target.value.toUpperCase() });
                        }}
                        value={draft.registrationCountry}
                      />
                    </Field>
                    <Field
                      errorKeys={fieldErrors(state, 'registeredAddress')}
                      htmlFor="h5-cert-address"
                      label={copy('enterprise_certification.field.registered_address')}
                      required
                      translate={copy}
                    >
                      <textarea
                        className={`${FIELD_CLASS} min-h-24`}
                        id="h5-cert-address"
                        onChange={(event) => { patchDraft({ registeredAddress: event.target.value }); }}
                        value={draft.registeredAddress}
                      />
                    </Field>
                  </>
                ) : null}
              </>
            ) : null}

            {state.step === 'subject' ? (
              <Field
                errorKeys={fieldErrors(state, 'subjectId')}
                htmlFor="h5-cert-subject"
                label={copy('enterprise_certification.field.subject_id')}
                required
                translate={copy}
              >
                <input
                  autoCapitalize="characters"
                  className={`${FIELD_CLASS} font-mono tracking-wide`}
                  id="h5-cert-subject"
                  inputMode="text"
                  maxLength={64}
                  onChange={(event) => {
                    patchDraft({
                      subjectId: event.target.value.toUpperCase(),
                      ...(draft.subjectIdType === '' && profile.subjectIdTypes[0]
                        ? { subjectIdType: profile.subjectIdTypes[0] }
                        : {}),
                    });
                  }}
                  value={draft.subjectId}
                />
              </Field>
            ) : null}

            {state.step === 'evidence' ? (
              <div className="space-y-3">
                <p className="text-sm leading-6 text-slate-500">
                  {copy('enterprise_certification.step.evidence_hint')}
                </p>
                <input
                  accept={profile.acceptedEvidenceMimeTypes.join(',')}
                  capture="environment"
                  className="sr-only"
                  id="h5-cert-license"
                  onChange={(event) => { void pickLicense(event); }}
                  ref={licenseRef}
                  type="file"
                />
                <button
                  className="w-full rounded-xl border-2 border-dashed border-slate-300 py-8 text-sm font-medium text-slate-600 active:bg-slate-50 dark:border-white/15 dark:text-slate-300"
                  disabled={state.busy}
                  onClick={() => { licenseRef.current?.click(); }}
                  type="button"
                >
                  {draft.licenseEvidence
                    ? draft.licenseEvidence.fileName
                    : copy('enterprise_certification.action.upload')}
                </button>
                {fieldErrors(state, 'licenseEvidence').map((key) => (
                  <p className="text-xs text-red-600 dark:text-red-400" key={key} role="alert">
                    {copy(key)}
                  </p>
                ))}
              </div>
            ) : null}

            {state.step === 'representatives' ? (
              <div className="space-y-4">
                {SDKWORK_ENTERPRISE_REPRESENTATIVE_ROLE_ORDER.map((role) => (
                  <fieldset
                    className="space-y-3 rounded-xl border border-slate-200 bg-white p-4 dark:border-white/10 dark:bg-zinc-950"
                    key={role}
                  >
                    <legend className="px-1 text-sm font-semibold text-slate-900 dark:text-white">
                      {copy(`enterprise_certification.representative_role.${role}`)}
                    </legend>
                    <Field
                      errorKeys={fieldErrors(state, `representatives.${role}.fullName`)}
                      htmlFor={`h5-cert-${role}-name`}
                      label={copy('enterprise_certification.field.representative_name')}
                      required
                      translate={copy}
                    >
                      <input
                        className={FIELD_CLASS}
                        id={`h5-cert-${role}-name`}
                        onChange={(event) => {
                          controller.updateRepresentative(role, { fullName: event.target.value });
                        }}
                        value={draft.representatives[role].fullName}
                      />
                    </Field>
                    <Field
                      errorKeys={fieldErrors(state, `representatives.${role}.phone`)}
                      htmlFor={`h5-cert-${role}-phone`}
                      label={copy('enterprise_certification.field.phone')}
                      required
                      translate={copy}
                    >
                      <input
                        className={FIELD_CLASS}
                        id={`h5-cert-${role}-phone`}
                        inputMode="tel"
                        onChange={(event) => {
                          controller.updateRepresentative(role, { phone: event.target.value });
                        }}
                        value={draft.representatives[role].phone}
                      />
                    </Field>
                    <label className="flex items-start gap-2 text-xs leading-5 text-slate-600 dark:text-slate-300">
                      <input
                        checked={draft.representatives[role].attestationAccepted}
                        className="mt-0.5 h-4 w-4"
                        onChange={(event) => {
                          controller.updateRepresentative(role, {
                            attestationAccepted: event.target.checked,
                          });
                        }}
                        type="checkbox"
                      />
                      <span>{copy('enterprise_certification.field.attestation')}</span>
                    </label>
                  </fieldset>
                ))}
              </div>
            ) : null}

            {state.step === 'review' ? (
              <div className="space-y-2 rounded-xl border border-slate-200 bg-white p-4 text-sm dark:border-white/10 dark:bg-zinc-950">
                <p className="text-slate-500">{copy('enterprise_certification.step.review_hint')}</p>
                <p className="font-medium text-slate-900 dark:text-white">{draft.legalName}</p>
                <p className="font-mono text-xs text-slate-500">{draft.subjectId}</p>
              </div>
            ) : null}
          </section>
        ) : null}

        {['submitted', 'verified', 'rejected', 'expired'].includes(state.step) ? (
          <section className="space-y-3 py-12 text-center" data-h5-cert-outcome={state.step}>
            <h2 className="text-base font-semibold text-slate-900 dark:text-white">
              {copy(`enterprise_certification.status.${statusKey(state.step)}_title`)}
            </h2>
            <p className="text-sm leading-6 text-slate-500">
              {copy(`enterprise_certification.status.${statusKey(state.step)}_description`)}
            </p>
            {state.step === 'rejected' ? (
              <button
                className="w-full rounded-xl bg-slate-900 py-3 text-sm font-medium text-white dark:bg-white dark:text-slate-900"
                onClick={() => { void controller.open(organizationId, { resubmit: true }); }}
                type="button"
              >
                {copy('enterprise_certification.action.resubmit')}
              </button>
            ) : null}
            {state.step === 'submitted' ? (
              <button
                className="w-full rounded-xl border border-slate-300 py-3 text-sm font-medium dark:border-white/15"
                onClick={() => void controller.refresh()}
                type="button"
              >
                {copy('enterprise_certification.action.refresh')}
              </button>
            ) : null}
          </section>
        ) : null}
      </main>

      {STEP_ORDER.includes(state.step) ? (
        <footer className="sticky bottom-0 flex gap-2 border-t border-slate-200 bg-white px-4 py-3 dark:border-white/10 dark:bg-zinc-950">
          <button
            className="flex-1 rounded-xl border border-slate-300 py-3 text-sm font-medium disabled:opacity-40 dark:border-white/15"
            disabled={state.busy || state.step === 'jurisdiction' || state.step === 'entity'}
            onClick={() => { controller.back(); }}
            type="button"
          >
            {copy('enterprise_certification.action.back')}
          </button>
          <button
            className="flex-[2] rounded-xl bg-sky-600 py-3 text-sm font-semibold text-white disabled:opacity-60"
            disabled={state.busy}
            onClick={() => {
              if (state.step === 'review') {
                void controller.submit().then(() => {
                  if (controller.getState().step === 'submitted') {
                    onNotify?.(copy('enterprise_certification.status.pending_title'), 'success');
                  }
                });
                return;
              }
              if (!controller.next()) {
                const first = controller.getState().fieldErrors[0];
                if (first && onNotify) {
                  onNotify(copy(first.messageKey), 'error');
                }
              }
            }}
            type="button"
          >
            {copy(
              state.step === 'review'
                ? 'enterprise_certification.action.submit'
                : 'enterprise_certification.action.continue',
            )}
          </button>
        </footer>
      ) : null}
    </div>
  );
}

/** Data-entry steps that show the sticky action bar. */
const STEP_ORDER: readonly string[] = [
  'jurisdiction',
  'entity',
  'subject',
  'evidence',
  'representatives',
  'review',
];

/** Screen title key per step. */
const STEP_TITLE_KEYS: Record<string, string> = {
  entity: 'enterprise_certification.step.entity_title',
  evidence: 'enterprise_certification.step.evidence_title',
  jurisdiction: 'enterprise_certification.step.jurisdiction_title',
  representatives: 'enterprise_certification.step.representatives_title',
  review: 'enterprise_certification.step.review_title',
  subject: 'enterprise_certification.step.subject_title',
};

/** Maps the controller's outcome step onto the status copy segment. */
function statusKey(step: string): string {
  return step === 'submitted' ? 'pending' : step;
}

/** Collects the message keys for one field path. */
function fieldErrors(state: SdkworkEnterpriseCertificationViewState, field: string): string[] {
  return state.fieldErrors.filter((error) => error.field === field).map((error) => error.messageKey);
}

/** Maps a normalized failure onto its message key. */
function messageKeyForError(reason: string): string {
  switch (reason) {
    case 'unauthenticated':
      return 'enterprise_certification.error.unauthenticated';
    case 'forbidden':
      return 'enterprise_certification.error.forbidden';
    case 'already_pending':
      return 'enterprise_certification.error.already_pending';
    case 'already_verified':
      return 'enterprise_certification.error.already_verified';
    case 'duplicate_subject':
      return 'enterprise_certification.error.duplicate_subject';
    case 'evidence_upload_failed':
      return 'enterprise_certification.error.evidence_upload_failed';
    case 'not_resubmittable':
      return 'enterprise_certification.error.not_resubmittable';
    case 'unavailable':
    case 'aborted':
      return 'enterprise_certification.error.unavailable';
    default:
      return 'enterprise_certification.error.unknown';
  }
}
