import {
  useCallback,
  createContext,
  useEffect,
  useContext,
  useMemo,
  useRef,
  useState,
  type ChangeEvent,
  type ReactNode,
} from 'react';
import { useTranslation } from 'react-i18next';
import {
  ArrowLeft,
  ArrowRight,
  Building2,
  CheckCircle2,
  FileText,
  Loader2,
  LogIn,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
  Upload,
  UserRound,
  X,
} from 'lucide-react';

import {
  SDKWORK_ENTERPRISE_REPRESENTATIVE_ROLE_ORDER,
  formatSdkworkEnterpriseCertificationMessage,
  sdkworkEnterpriseCertificationMessages,
  type SdkworkEnterpriseCertificationDraft,
  type SdkworkEnterpriseCertificationJurisdiction,
  type SdkworkEnterpriseEvidenceFile,
  type SdkworkEnterpriseRepresentativeRole,
} from '@sdkwork/iam-enterprise-certification-core';

import {
  ENTERPRISE_CERTIFICATION_STEP_ORDER,
  formatCertificationDate,
  hasFieldErrors,
  readCertificationStepCopy,
  readFieldErrorKeys,
  resolveCertificationProgress,
  resolveEntityTypeLabelKey,
  resolveEvidenceKindLabelKey,
  resolveRepresentativeRoleLabelKey,
  toCertificationErrorView,
  toCertificationStepView,
} from '../services/certification-view.js';
import type {
  PkgCertificationTranslate,
  SdkworkIamPcEnterpriseCertificationProps,
} from '../types/enterprise-certification-view-types.js';

/** Reads a browser `File` into the core's evidence file contract. */
async function readBrowserFile(file: File): Promise<SdkworkEnterpriseEvidenceFile> {
  const buffer = await file.arrayBuffer();
  let binary = '';
  const bytes = new Uint8Array(buffer);
  // Chunked so a 5 MiB scan does not blow the argument limit of
  // `String.fromCharCode`.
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

/**
 * Copy lookup for the field chrome.
 *
 * `Field` and `RepresentativeFields` resolve their error messages through this
 * context rather than through a prop chain: every call site would otherwise
 * repeat `translate={copy}`, and one forgotten call site would render a raw
 * message key to the applicant.
 */
const CertificationCopyContext = createContext<PkgCertificationTranslate | null>(null);

/** Resolves the copy lookup published by the wizard. */
function useCertificationCopy(): PkgCertificationTranslate {
  const copy = useContext(CertificationCopyContext);
  if (copy === null) {
    throw new Error(
      'Enterprise certification field rendered outside its copy provider.',
    );
  }
  return copy;
}

/** A labelled form field with its error messages. */
function Field({
  children,
  errorKeys,
  hint,
  htmlFor,
  label,
  required,
}: {
  children: ReactNode;
  errorKeys: readonly string[];
  hint?: string;
  htmlFor: string;
  label: string;
  required?: boolean;
}) {
  const translate = useCertificationCopy();
  return (
    <div className="space-y-1.5">
      <label
        className="block text-sm font-medium text-slate-800 dark:text-slate-200"
        htmlFor={htmlFor}
      >
        {label}
        {required ? <span aria-hidden="true" className="ml-0.5 text-red-500">*</span> : null}
      </label>
      {children}
      {hint ? (
        <p className="text-xs leading-5 text-slate-500 dark:text-slate-400">{hint}</p>
      ) : null}
      {errorKeys.map((key) => (
        <p
          className="text-xs leading-5 text-red-600 dark:text-red-400"
          key={key}
          role="alert"
        >
          {translate(key)}
        </p>
      ))}
    </div>
  );
}

const INPUT_CLASS =
  'w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900 outline-none transition-colors placeholder:text-slate-400 focus:border-sky-500 focus:ring-2 focus:ring-sky-500/20 disabled:cursor-not-allowed disabled:opacity-60 dark:border-white/15 dark:bg-zinc-900 dark:text-white';

/** The applicant-facing certification wizard. */
export function SdkworkIamPcEnterpriseCertification({
  organizationId,
  controller,
  onClose,
  onLoginRequired,
  onNotify,
  readEvidenceFile,
  translate,
  resubmit,
}: SdkworkIamPcEnterpriseCertificationProps) {
  const { t, i18n } = useTranslation();
  const locale = i18n?.language ?? 'zh-CN';
  const copy = useMemo<PkgCertificationTranslate>(
    () =>
      translate ??
      ((key, defaultValue) =>
        formatSdkworkEnterpriseCertificationMessage(
          locale,
          key,
          defaultValue ??
            sdkworkEnterpriseCertificationMessages['en-US'][key],
        )),
    [locale, translate],
  );

  const [state, setState] = useState(controller.getState());
  const licenseInputRef = useRef<HTMLInputElement | null>(null);
  const supportingInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => controller.subscribe(setState), [controller]);

  useEffect(() => {
    void controller.open(organizationId, resubmit ? { resubmit: true } : undefined);
  }, [controller, organizationId, resubmit]);

  // A session that expired mid-flow sends the applicant to sign-in rather than
  // leaving them on a form whose submit will keep failing.
  useEffect(() => {
    if (state.error?.reason === 'unauthenticated' && onLoginRequired) {
      onLoginRequired();
    }
  }, [onLoginRequired, state.error?.reason]);

  const notifyError = useCallback(
    (keys: readonly string[]) => {
      const first = keys[0];
      if (first && onNotify) {
        onNotify(copy(first), 'error');
      }
    },
    [copy, onNotify],
  );

  const draft = state.draft;
  const profile = state.profile;
  const stepView = toCertificationStepView(state.step);
  const errorView = toCertificationErrorView(state.error);

  function patchDraft(patch: Partial<SdkworkEnterpriseCertificationDraft>): void {
    controller.updateDraft(patch);
  }

  async function handleLicensePicked(event: ChangeEvent<HTMLInputElement>): Promise<void> {
    const file = event.target.files?.[0];
    event.target.value = '';
    if (!file) {
      return;
    }
    if (profile && file.size > profile.maxEvidenceBytes) {
      onNotify?.(copy('enterprise_certification.error.license_too_large'), 'error');
      return;
    }
    const evidenceFile = await (readEvidenceFile ?? readBrowserFile)(file);
    await controller.attachLicenseEvidence(evidenceFile);
  }

  async function handleSupportingPicked(event: ChangeEvent<HTMLInputElement>): Promise<void> {
    const file = event.target.files?.[0];
    event.target.value = '';
    if (!file) {
      return;
    }
    const evidenceFile = await (readEvidenceFile ?? readBrowserFile)(file);
    await controller.attachSupportingEvidence(evidenceFile);
  }

  function handleNext(): void {
    if (!controller.next()) {
      notifyError(state.fieldErrors.map((error) => error.messageKey));
    }
  }

  async function handleSubmit(): Promise<void> {
    await controller.submit();
    const next = controller.getState();
    if (next.step === 'submitted') {
      onNotify?.(copy('enterprise_certification.status.pending_title'), 'success');
      onClose?.();
    } else if (next.error) {
      onNotify?.(copy(toCertificationErrorView(next.error)?.messageKey ?? ''), 'error');
    }
  }

  const progress = stepView ? resolveCertificationProgress(stepView) : 0;

  return (
    <CertificationCopyContext.Provider value={copy}>
      <section
      aria-busy={state.busy}
      className="mx-auto w-full max-w-3xl rounded-2xl border border-slate-200 bg-white shadow-sm dark:border-white/10 dark:bg-zinc-950"
      data-enterprise-certification
    >
      <header className="flex items-start justify-between gap-4 border-b border-slate-100 px-6 py-5 dark:border-white/5">
        <div className="min-w-0">
          <h2 className="flex items-center gap-2 text-lg font-semibold text-slate-950 dark:text-white">
            <Building2 aria-hidden="true" className="h-5 w-5 text-slate-400" />
            {copy('enterprise_certification.title')}
          </h2>
          <p className="mt-1 text-sm leading-6 text-slate-500 dark:text-slate-400">
            {copy('enterprise_certification.subtitle')}
          </p>
        </div>
        {onClose ? (
          <button
            aria-label={copy('enterprise_certification.action.dismiss')}
            className="rounded-md p-1.5 text-slate-400 transition-colors hover:bg-slate-100 hover:text-slate-600 dark:hover:bg-white/10"
            onClick={onClose}
            type="button"
          >
            <X aria-hidden="true" className="h-4 w-4" />
          </button>
        ) : null}
      </header>

      {stepView ? (
        <div className="border-b border-slate-100 px-6 py-4 dark:border-white/5">
          <ol className="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs">
            {ENTERPRISE_CERTIFICATION_STEP_ORDER.map((step) => {
              const copyForStep = readCertificationStepCopy(step);
              const index = copyForStep.index;
              const currentIndex = readCertificationStepCopy(stepView).index;
              const isDone = index < currentIndex;
              const isCurrent = step === stepView;
              return (
                <li
                  aria-current={isCurrent ? 'step' : undefined}
                  className={`inline-flex items-center gap-1.5 ${
                    isCurrent
                      ? 'font-semibold text-sky-600 dark:text-sky-400'
                      : isDone
                        ? 'text-slate-700 dark:text-slate-300'
                        : 'text-slate-400 dark:text-slate-500'
                  }`}
                  key={step}
                >
                  <span
                    className={`inline-flex h-5 w-5 items-center justify-center rounded-full border text-[0.65rem] ${
                      isDone
                        ? 'border-emerald-500 bg-emerald-500 text-white'
                        : isCurrent
                          ? 'border-sky-500 text-sky-600 dark:text-sky-400'
                          : 'border-slate-300 dark:border-white/20'
                    }`}
                  >
                    {isDone ? <CheckCircle2 aria-hidden="true" className="h-3 w-3" /> : index + 1}
                  </span>
                  {copy(copyForStep.titleKey)}
                </li>
              );
            })}
          </ol>
          <div
            aria-hidden="true"
            className="mt-3 h-1 overflow-hidden rounded-full bg-slate-100 dark:bg-white/10"
          >
            <div
              className="h-full rounded-full bg-sky-500 transition-[width] duration-300"
              style={{ width: `${progress}%` }}
            />
          </div>
        </div>
      ) : null}

      <div className="px-6 py-5">
        {errorView ? (
          <div
            className="mb-4 flex flex-wrap items-center justify-between gap-3 rounded-lg border border-red-200 bg-red-50 px-4 py-3 text-sm text-red-700 dark:border-red-500/30 dark:bg-red-500/10 dark:text-red-300"
            role="alert"
          >
            <span>{copy(errorView.messageKey)}</span>
            <span className="flex items-center gap-2">
              {errorView.requiresLogin && onLoginRequired ? (
                <button
                  className="inline-flex items-center gap-1.5 rounded-md bg-red-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-red-700"
                  onClick={onLoginRequired}
                  type="button"
                >
                  <LogIn aria-hidden="true" className="h-3.5 w-3.5" />
                  {copy('enterprise_certification.action.login')}
                </button>
              ) : null}
              {errorView.canRetry ? (
                <button
                  className="inline-flex items-center gap-1.5 rounded-md border border-red-300 px-3 py-1.5 text-xs font-medium hover:bg-red-100 dark:border-red-500/40 dark:hover:bg-red-500/20"
                  onClick={() => void controller.refresh()}
                  type="button"
                >
                  <RefreshCw aria-hidden="true" className="h-3.5 w-3.5" />
                  {copy('enterprise_certification.action.retry')}
                </button>
              ) : null}
              <button
                aria-label={copy('enterprise_certification.action.dismiss')}
                className="rounded p-1 hover:bg-red-100 dark:hover:bg-red-500/20"
                onClick={() => { controller.dismissError(); }}
                type="button"
              >
                <X aria-hidden="true" className="h-3.5 w-3.5" />
              </button>
            </span>
          </div>
        ) : null}

        {state.step === 'loading' ? (
          <div className="flex min-h-[220px] items-center justify-center gap-2 text-sm text-slate-500">
            <Loader2 aria-hidden="true" className="h-4 w-4 animate-spin" />
            {copy('enterprise_certification.loading')}
          </div>
        ) : null}

        {state.step === 'loadFailed' ? (
          <div className="flex min-h-[220px] flex-col items-center justify-center gap-3 text-center">
            <ShieldAlert aria-hidden="true" className="h-8 w-8 text-amber-500" />
            <p className="text-sm text-slate-600 dark:text-slate-300">
              {copy('enterprise_certification.error.load_failed')}
            </p>
            <button
              className="inline-flex items-center gap-1.5 rounded-lg bg-slate-900 px-4 py-2 text-sm font-medium text-white hover:bg-slate-800 dark:bg-white dark:text-slate-900"
              onClick={() => void controller.refresh()}
              type="button"
            >
              <RefreshCw aria-hidden="true" className="h-4 w-4" />
              {copy('enterprise_certification.action.retry')}
            </button>
          </div>
        ) : null}

        {state.step === 'forbidden' ? (
          <div className="flex min-h-[220px] flex-col items-center justify-center gap-2 text-center">
            <ShieldAlert aria-hidden="true" className="h-8 w-8 text-amber-500" />
            <h3 className="text-base font-semibold text-slate-900 dark:text-white">
              {copy('enterprise_certification.status.forbidden_title')}
            </h3>
            <p className="max-w-md text-sm leading-6 text-slate-500 dark:text-slate-400">
              {copy('enterprise_certification.status.forbidden_description')}
            </p>
          </div>
        ) : null}

        {stepView === 'jurisdiction' && profile === null ? (
          <div className="space-y-4" data-enterprise-certification-jurisdiction>
            <div>
              <h3 className="text-base font-semibold text-slate-900 dark:text-white">
                {copy('enterprise_certification.step.jurisdiction_title')}
              </h3>
              <p className="mt-1 text-sm leading-6 text-slate-500 dark:text-slate-400">
                {copy('enterprise_certification.step.jurisdiction_hint')}
              </p>
            </div>
            <div className="grid gap-3 sm:grid-cols-2">
              {state.profiles.map((entry) => {
                const selected = draft.jurisdiction === entry.jurisdiction;
                return (
                  <button
                    aria-pressed={selected}
                    className={`rounded-xl border px-4 py-4 text-left transition-colors ${
                      selected
                        ? 'border-sky-500 bg-sky-50 dark:bg-sky-500/10'
                        : 'border-slate-200 hover:border-slate-300 dark:border-white/10 dark:hover:border-white/20'
                    }`}
                    key={entry.jurisdiction}
                    onClick={() => {
                      controller.selectJurisdiction(entry.jurisdiction);
                    }}
                    type="button"
                  >
                    <span className="block text-sm font-semibold text-slate-900 dark:text-white">
                      {copy(
                        entry.jurisdiction === 'CN'
                          ? 'enterprise_certification.jurisdiction.cn'
                          : 'enterprise_certification.jurisdiction.overseas',
                      )}
                    </span>
                    <span className="mt-1 block text-xs leading-5 text-slate-500 dark:text-slate-400">
                      {copy(
                        entry.jurisdiction === 'CN'
                          ? 'enterprise_certification.jurisdiction.cn_hint'
                          : 'enterprise_certification.jurisdiction.overseas_hint',
                      )}
                    </span>
                  </button>
                );
              })}
            </div>
          </div>
        ) : null}

        {profile && draft.jurisdiction ? (
          <>
            {stepView === 'entity' ? (
              <div className="space-y-4" data-enterprise-certification-entity>
                <h3 className="text-base font-semibold text-slate-900 dark:text-white">
                  {copy('enterprise_certification.step.entity_title')}
                </h3>
                <p className="text-sm leading-6 text-slate-500 dark:text-slate-400">
                  {copy('enterprise_certification.step.entity_hint')}
                </p>
                <Field
                  errorKeys={readFieldErrorKeys(state.fieldErrors, 'entityType')}
                  htmlFor="certification-entity-type"
                  label={copy('enterprise_certification.field.entity_type')}
                  required
                >
                  <select
                    className={INPUT_CLASS}
                    disabled={state.busy}
                    id="certification-entity-type"
                    onChange={(event) => {
                      patchDraft({
                        entityType: event.target.value as SdkworkEnterpriseCertificationDraft['entityType'],
                      });
                    }}
                    value={draft.entityType}
                  >
                    <option value="">{copy('enterprise_certification.field.entity_type_placeholder')}</option>
                    {profile.entityTypes.map((entityType) => (
                      <option key={entityType} value={entityType}>
                        {copy(resolveEntityTypeLabelKey(entityType))}
                      </option>
                    ))}
                  </select>
                </Field>
                <Field
                  errorKeys={readFieldErrorKeys(state.fieldErrors, 'legalName')}
                  htmlFor="certification-legal-name"
                  label={copy('enterprise_certification.field.legal_name')}
                  required
                >
                  <input
                    autoComplete="organization"
                    className={INPUT_CLASS}
                    disabled={state.busy}
                    id="certification-legal-name"
                    onChange={(event) => { patchDraft({ legalName: event.target.value }); }}
                    placeholder={copy('enterprise_certification.field.legal_name_placeholder')}
                    value={draft.legalName}
                  />
                </Field>
                {profile.fields.tradingName ? (
                  <Field
                    errorKeys={readFieldErrorKeys(state.fieldErrors, 'tradingName')}
                    htmlFor="certification-trading-name"
                    label={copy('enterprise_certification.field.trading_name')}
                  >
                    <input
                      className={INPUT_CLASS}
                      disabled={state.busy}
                      id="certification-trading-name"
                      onChange={(event) => { patchDraft({ tradingName: event.target.value }); }}
                      value={draft.tradingName}
                    />
                  </Field>
                ) : null}
                {profile.fields.registrationCountry ? (
                  <>
                    <Field
                      errorKeys={readFieldErrorKeys(state.fieldErrors, 'registrationCountry')}
                      htmlFor="certification-registration-country"
                      label={copy('enterprise_certification.field.registration_country')}
                      required
                    >
                      <input
                        autoComplete="country"
                        className={INPUT_CLASS}
                        disabled={state.busy}
                        id="certification-registration-country"
                        maxLength={2}
                        onChange={(event) => {
                          patchDraft({ registrationCountry: event.target.value.toUpperCase() });
                        }}
                        placeholder="US"
                        value={draft.registrationCountry}
                      />
                    </Field>
                    <Field
                      errorKeys={readFieldErrorKeys(state.fieldErrors, 'registeredAddress')}
                      htmlFor="certification-registered-address"
                      label={copy('enterprise_certification.field.registered_address')}
                      required
                    >
                      <textarea
                        className={`${INPUT_CLASS} min-h-20`}
                        disabled={state.busy}
                        id="certification-registered-address"
                        onChange={(event) => { patchDraft({ registeredAddress: event.target.value }); }}
                        value={draft.registeredAddress}
                      />
                    </Field>
                    <Field
                      errorKeys={readFieldErrorKeys(state.fieldErrors, 'taxId')}
                      htmlFor="certification-tax-id"
                      label={copy('enterprise_certification.field.tax_id')}
                    >
                      <input
                        className={INPUT_CLASS}
                        disabled={state.busy}
                        id="certification-tax-id"
                        onChange={(event) => { patchDraft({ taxId: event.target.value }); }}
                        value={draft.taxId}
                      />
                    </Field>
                  </>
                ) : null}
              </div>
            ) : null}

            {stepView === 'subject' ? (
              <div className="space-y-4" data-enterprise-certification-subject>
                <h3 className="text-base font-semibold text-slate-900 dark:text-white">
                  {copy('enterprise_certification.step.subject_title')}
                </h3>
                <p className="text-sm leading-6 text-slate-500 dark:text-slate-400">
                  {copy('enterprise_certification.step.subject_hint')}
                </p>
                <Field
                  errorKeys={readFieldErrorKeys(state.fieldErrors, 'subjectIdType')}
                  htmlFor="certification-subject-id-type"
                  label={copy('enterprise_certification.field.subject_id_type')}
                  required
                >
                  <select
                    className={INPUT_CLASS}
                    disabled={state.busy}
                    id="certification-subject-id-type"
                    onChange={(event) => {
                      patchDraft({
                        subjectIdType: event.target.value as SdkworkEnterpriseCertificationDraft['subjectIdType'],
                      });
                    }}
                    value={draft.subjectIdType}
                  >
                    <option value="">{copy('enterprise_certification.field.subject_id_type_placeholder')}</option>
                    {profile.subjectIdTypes.map((subjectIdType) => (
                      <option key={subjectIdType} value={subjectIdType}>
                        {copy(
                          draft.jurisdiction === 'CN'
                            ? 'enterprise_certification.subject_id_type.uscc'
                            : 'enterprise_certification.subject_id_type.registration_number',
                        )}
                      </option>
                    ))}
                  </select>
                </Field>
                <Field
                  errorKeys={readFieldErrorKeys(state.fieldErrors, 'subjectId')}
                  hint={
                    draft.jurisdiction === 'CN'
                      ? copy('enterprise_certification.field.subject_id_hint_cn')
                      : copy('enterprise_certification.field.subject_id_hint_overseas')
                  }
                  htmlFor="certification-subject-id"
                  label={copy('enterprise_certification.field.subject_id')}
                  required
                >
                  <input
                    autoCapitalize="characters"
                    className={`${INPUT_CLASS} font-mono tracking-wide`}
                    disabled={state.busy}
                    id="certification-subject-id"
                    maxLength={64}
                    onChange={(event) => {
                      patchDraft({ subjectId: event.target.value.toUpperCase() });
                    }}
                    value={draft.subjectId}
                  />
                </Field>
              </div>
            ) : null}

            {stepView === 'evidence' ? (
              <div className="space-y-4" data-enterprise-certification-evidence>
                <h3 className="text-base font-semibold text-slate-900 dark:text-white">
                  {copy(readCertificationStepCopy('evidence').titleKey)}
                </h3>
                <p className="text-sm leading-6 text-slate-500 dark:text-slate-400">
                  {copy(readCertificationStepCopy('evidence').hintKey)}
                </p>
                <Field
                  errorKeys={readFieldErrorKeys(state.fieldErrors, 'licenseEvidence')}
                  htmlFor="certification-license"
                  label={copy(resolveEvidenceKindLabelKey(profile.primaryEvidenceKind))}
                  required
                >
                  <div className="flex flex-wrap items-center gap-3">
                    <input
                      accept={profile.acceptedEvidenceMimeTypes.join(',')}
                      className="sr-only"
                      id="certification-license"
                      onChange={handleLicensePicked}
                      ref={licenseInputRef}
                      type="file"
                    />
                    <button
                      className="inline-flex items-center gap-1.5 rounded-lg border border-slate-300 px-3 py-2 text-sm font-medium text-slate-700 hover:bg-slate-50 disabled:opacity-60 dark:border-white/15 dark:text-slate-200 dark:hover:bg-white/5"
                      disabled={state.busy}
                      onClick={() => { licenseInputRef.current?.click(); }}
                      type="button"
                    >
                      {state.uploadingEvidenceKind === profile.primaryEvidenceKind ? (
                        <Loader2 aria-hidden="true" className="h-4 w-4 animate-spin" />
                      ) : (
                        <Upload aria-hidden="true" className="h-4 w-4" />
                      )}
                      {draft.licenseEvidence
                        ? copy('enterprise_certification.action.replace_file')
                        : copy('enterprise_certification.action.upload')}
                    </button>
                    {draft.licenseEvidence ? (
                      <span className="inline-flex items-center gap-1.5 text-xs text-emerald-600 dark:text-emerald-400">
                        <FileText aria-hidden="true" className="h-3.5 w-3.5" />
                        {draft.licenseEvidence.fileName}
                      </span>
                    ) : null}
                  </div>
                </Field>
                <Field
                  errorKeys={readFieldErrorKeys(state.fieldErrors, 'supportingEvidence')}
                  htmlFor="certification-supporting"
                  label={copy('enterprise_certification.field.supporting_evidence')}
                >
                  <div className="space-y-2">
                    <input
                      accept={profile.acceptedEvidenceMimeTypes.join(',')}
                      className="sr-only"
                      id="certification-supporting"
                      onChange={handleSupportingPicked}
                      ref={supportingInputRef}
                      type="file"
                    />
                    <button
                      className="inline-flex items-center gap-1.5 rounded-lg border border-slate-300 px-3 py-2 text-sm font-medium text-slate-700 hover:bg-slate-50 disabled:opacity-60 dark:border-white/15 dark:text-slate-200 dark:hover:bg-white/5"
                      disabled={
                        state.busy
                        || draft.supportingEvidence.length >= profile.maxSupportingEvidence
                      }
                      onClick={() => { supportingInputRef.current?.click(); }}
                      type="button"
                    >
                      <Upload aria-hidden="true" className="h-4 w-4" />
                      {copy('enterprise_certification.action.add_supporting')}
                    </button>
                    {draft.supportingEvidence.length > 0 ? (
                      <ul className="space-y-1.5">
                        {draft.supportingEvidence.map((evidence) => (
                          <li
                            className="flex items-center justify-between gap-3 rounded-md border border-slate-200 px-3 py-2 text-xs dark:border-white/10"
                            key={evidence.evidenceId}
                          >
                            <span className="inline-flex min-w-0 items-center gap-1.5 text-slate-700 dark:text-slate-200">
                              <FileText aria-hidden="true" className="h-3.5 w-3.5 shrink-0" />
                              <span className="truncate">{evidence.fileName}</span>
                            </span>
                            <button
                              aria-label={copy('enterprise_certification.action.remove_file')}
                              className="rounded p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-600 dark:hover:bg-white/10"
                              onClick={() => {
                                controller.detachSupportingEvidence(evidence.evidenceId);
                              }}
                              type="button"
                            >
                              <X aria-hidden="true" className="h-3.5 w-3.5" />
                            </button>
                          </li>
                        ))}
                      </ul>
                    ) : null}
                  </div>
                </Field>
              </div>
            ) : null}

            {stepView === 'representatives' ? (
              <div className="space-y-5" data-enterprise-certification-representatives>
                <div>
                  <h3 className="text-base font-semibold text-slate-900 dark:text-white">
                    {copy('enterprise_certification.step.representatives_title')}
                  </h3>
                  <p className="mt-1 text-sm leading-6 text-slate-500 dark:text-slate-400">
                    {copy('enterprise_certification.step.representatives_hint')}
                  </p>
                </div>
                {SDKWORK_ENTERPRISE_REPRESENTATIVE_ROLE_ORDER.map((role) => (
                  <RepresentativeFields
                    draftJurisdiction={profile.jurisdiction}
                    key={role}
                    profileFields={profile.fields}
                    representative={draft.representatives[role]}
                    role={role}
                    update={(patch) => { controller.updateRepresentative(role, patch); }}
                    validation={
                      state.fieldErrors.filter((error) =>
                        error.field.startsWith(`representatives.${role}`),
                      )
                    }
                  />
                ))}
              </div>
            ) : null}

            {stepView === 'review' ? (
              <div className="space-y-4" data-enterprise-certification-review>
                <h3 className="text-base font-semibold text-slate-900 dark:text-white">
                  {copy(readCertificationStepCopy('review').titleKey)}
                </h3>
                <p className="text-sm leading-6 text-slate-500 dark:text-slate-400">
                  {copy(readCertificationStepCopy('review').hintKey)}
                </p>
                <dl className="divide-y divide-slate-100 rounded-lg border border-slate-200 text-sm dark:divide-white/5 dark:border-white/10">
                  <ReviewRow
                    label={copy('enterprise_certification.field.jurisdiction')}
                    value={copy(
                      draft.jurisdiction === 'CN'
                        ? 'enterprise_certification.jurisdiction.cn'
                        : 'enterprise_certification.jurisdiction.overseas',
                    )}
                  />
                  <ReviewRow
                    label={copy('enterprise_certification.field.entity_type')}
                    value={copy(resolveEntityTypeLabelKey(draft.entityType))}
                  />
                  <ReviewRow
                    label={copy('enterprise_certification.field.legal_name')}
                    value={draft.legalName}
                  />
                  <ReviewRow
                    label={copy('enterprise_certification.field.subject_id')}
                    value={draft.subjectId}
                  />
                  <ReviewRow
                    label={copy(resolveEvidenceKindLabelKey(profile.primaryEvidenceKind))}
                    value={draft.licenseEvidence?.fileName ?? '—'}
                  />
                  {SDKWORK_ENTERPRISE_REPRESENTATIVE_ROLE_ORDER.map((role) => (
                    <ReviewRow
                      key={role}
                      label={copy(resolveRepresentativeRoleLabelKey(role))}
                      value={draft.representatives[role].fullName}
                    />
                  ))}
                </dl>
              </div>
            ) : null}
          </>
        ) : null}

        {state.step === 'submitted' ? (
          <OutcomePanel
            description={copy('enterprise_certification.status.pending_description')}
            icon={<Loader2 aria-hidden="true" className="h-8 w-8 text-sky-500" />}
            title={copy('enterprise_certification.status.pending_title')}
          >
            <button
              className="inline-flex items-center gap-1.5 rounded-lg border border-slate-300 px-4 py-2 text-sm font-medium hover:bg-slate-50 dark:border-white/15 dark:hover:bg-white/5"
              onClick={() => void controller.refresh()}
              type="button"
            >
              <RefreshCw aria-hidden="true" className="h-4 w-4" />
              {copy('enterprise_certification.action.refresh')}
            </button>
          </OutcomePanel>
        ) : null}

        {state.step === 'verified' ? (
          <OutcomePanel
            description={copy('enterprise_certification.status.verified_description')}
            icon={<ShieldCheck aria-hidden="true" className="h-8 w-8 text-emerald-500" />}
            title={copy('enterprise_certification.status.verified_title')}
          >
            {state.organizationState?.certification?.validUntil ? (
              <p className="text-xs text-slate-500 dark:text-slate-400">
                {copy('enterprise_certification.status.valid_until')}
                {formatCertificationDate(state.organizationState.certification.validUntil, locale)}
              </p>
            ) : null}
            {onClose ? (
              <button
                className="inline-flex items-center gap-1.5 rounded-lg bg-slate-900 px-4 py-2 text-sm font-medium text-white hover:bg-slate-800 dark:bg-white dark:text-slate-900"
                onClick={onClose}
                type="button"
              >
                {copy('enterprise_certification.action.done')}
              </button>
            ) : null}
          </OutcomePanel>
        ) : null}

        {state.step === 'rejected' ? (
          <OutcomePanel
            description={copy('enterprise_certification.status.rejected_description')}
            icon={<ShieldAlert aria-hidden="true" className="h-8 w-8 text-red-500" />}
            title={copy('enterprise_certification.status.rejected_title')}
          >
            {state.organizationState?.certification?.rejectionReason ? (
              <p className="rounded-lg bg-red-50 px-3 py-2 text-sm text-red-700 dark:bg-red-500/10 dark:text-red-300">
                {state.organizationState.certification.rejectionReason}
              </p>
            ) : null}
            <button
              className="inline-flex items-center gap-1.5 rounded-lg bg-slate-900 px-4 py-2 text-sm font-medium text-white hover:bg-slate-800 dark:bg-white dark:text-slate-900"
              onClick={() => { void controller.open(organizationId, { resubmit: true }); }}
              type="button"
            >
              {copy('enterprise_certification.action.resubmit')}
            </button>
          </OutcomePanel>
        ) : null}

        {state.step === 'expired' ? (
          <OutcomePanel
            description={copy('enterprise_certification.status.expired_description')}
            icon={<ShieldAlert aria-hidden="true" className="h-8 w-8 text-amber-500" />}
            title={copy('enterprise_certification.status.expired_title')}
          >
            <button
              className="inline-flex items-center gap-1.5 rounded-lg bg-slate-900 px-4 py-2 text-sm font-medium text-white hover:bg-slate-800 dark:bg-white dark:text-slate-900"
              onClick={() => { void controller.open(organizationId, { resubmit: true }); }}
              type="button"
            >
              {copy('enterprise_certification.action.resubmit')}
            </button>
          </OutcomePanel>
        ) : null}
      </div>

      {stepView ? (
        <footer className="flex items-center justify-between gap-3 border-t border-slate-100 px-6 py-4 dark:border-white/5">
          <button
            className="inline-flex items-center gap-1.5 rounded-lg border border-slate-300 px-4 py-2 text-sm font-medium text-slate-700 hover:bg-slate-50 disabled:opacity-40 dark:border-white/15 dark:text-slate-200 dark:hover:bg-white/5"
            disabled={state.busy || stepView === 'jurisdiction' || stepView === 'entity'}
            onClick={() => { controller.back(); }}
            type="button"
          >
            <ArrowLeft aria-hidden="true" className="h-4 w-4" />
            {copy('enterprise_certification.action.back')}
          </button>
          <span className="flex items-center gap-2">
            {hasFieldErrors(state.fieldErrors) ? (
              <span className="text-xs text-red-600 dark:text-red-400">
                {copy('enterprise_certification.error.fix_fields')}
              </span>
            ) : null}
            {stepView === 'review' ? (
              <button
                className="inline-flex items-center gap-1.5 rounded-lg bg-sky-600 px-4 py-2 text-sm font-medium text-white hover:bg-sky-700 disabled:opacity-60"
                disabled={state.busy}
                onClick={() => { void handleSubmit(); }}
                type="button"
              >
                {state.busy ? (
                  <Loader2 aria-hidden="true" className="h-4 w-4 animate-spin" />
                ) : (
                  <ShieldCheck aria-hidden="true" className="h-4 w-4" />
                )}
                {copy('enterprise_certification.action.submit')}
              </button>
            ) : (
              <button
                className="inline-flex items-center gap-1.5 rounded-lg bg-sky-600 px-4 py-2 text-sm font-medium text-white hover:bg-sky-700 disabled:opacity-60"
                disabled={state.busy}
                onClick={handleNext}
                type="button"
              >
                {copy('enterprise_certification.action.continue')}
                <ArrowRight aria-hidden="true" className="h-4 w-4" />
              </button>
            )}
          </span>
        </footer>
      ) : null}
      </section>
    </CertificationCopyContext.Provider>
  );
}

/** One representative slot's fields. */
function RepresentativeFields({
  draftJurisdiction,
  profileFields,
  representative,
  role,
  update,
  validation,
}: {
  draftJurisdiction: SdkworkEnterpriseCertificationJurisdiction;
  profileFields: { legalRepresentativeIdNumber: boolean };
  representative: SdkworkEnterpriseCertificationDraft['representatives'][SdkworkEnterpriseRepresentativeRole];
  role: SdkworkEnterpriseRepresentativeRole;
  update: (
    patch: Partial<
      SdkworkEnterpriseCertificationDraft['representatives'][SdkworkEnterpriseRepresentativeRole]
    >,
  ) => void;
  validation: readonly { field: string; messageKey: string }[];
}) {
  const translate = useCertificationCopy();
  const prefix = `representatives.${role}`;
  const errorsFor = (suffix: string): string[] =>
    validation.filter((entry) => entry.field === `${prefix}.${suffix}`).map((entry) => entry.messageKey);

  return (
    <fieldset className="space-y-3 rounded-xl border border-slate-200 px-4 py-4 dark:border-white/10">
      <legend className="flex items-center gap-1.5 px-1 text-sm font-semibold text-slate-900 dark:text-white">
        {role === 'legal_representative' ? (
          <ShieldCheck aria-hidden="true" className="h-4 w-4 text-slate-400" />
        ) : (
          <UserRound aria-hidden="true" className="h-4 w-4 text-slate-400" />
        )}
        {translate(resolveRepresentativeRoleLabelKey(role))}
      </legend>
      <div className="grid gap-3 sm:grid-cols-2">
        <Field
          errorKeys={errorsFor('fullName')}
          htmlFor={`${prefix}-full-name`}
          label={translate('enterprise_certification.field.representative_name')}
          required
        >
          <input
            autoComplete="name"
            className={INPUT_CLASS}
            id={`${prefix}-full-name`}
            onChange={(event) => { update({ fullName: event.target.value }); }}
            value={representative.fullName}
          />
        </Field>
        <Field
          errorKeys={errorsFor('phone')}
          htmlFor={`${prefix}-phone`}
          label={translate('enterprise_certification.field.phone')}
          required
        >
          <div className="flex gap-2">
            <input
              aria-label={translate('enterprise_certification.field.phone_country_code')}
              className={`${INPUT_CLASS} w-20 shrink-0`}
              inputMode="numeric"
              maxLength={4}
              onChange={(event) => { update({ phoneCountryCode: event.target.value }); }}
              value={representative.phoneCountryCode}
            />
            <input
              autoComplete="tel"
              className={INPUT_CLASS}
              id={`${prefix}-phone`}
              inputMode="tel"
              onChange={(event) => { update({ phone: event.target.value }); }}
              value={representative.phone}
            />
          </div>
        </Field>
        <Field
          errorKeys={errorsFor('email')}
          htmlFor={`${prefix}-email`}
          label={translate('enterprise_certification.field.email')}
        >
          <input
            autoComplete="email"
            className={INPUT_CLASS}
            id={`${prefix}-email`}
            inputMode="email"
            onChange={(event) => { update({ email: event.target.value }); }}
            value={representative.email}
          />
        </Field>
        {draftJurisdiction === 'CN' && role === 'legal_representative' && profileFields.legalRepresentativeIdNumber ? (
          <Field
            errorKeys={errorsFor('idDocumentNumber')}
            htmlFor={`${prefix}-id-number`}
            label={translate('enterprise_certification.field.legal_representative_id')}
            required
          >
            <input
              autoCapitalize="characters"
              className={`${INPUT_CLASS} font-mono`}
              id={`${prefix}-id-number`}
              maxLength={18}
              onChange={(event) => { update({ idDocumentNumber: event.target.value.toUpperCase() }); }}
              value={representative.idDocumentNumber}
            />
          </Field>
        ) : null}
      </div>
      <label className="flex items-start gap-2 text-xs leading-5 text-slate-600 dark:text-slate-300">
        <input
          checked={representative.attestationAccepted}
          className="mt-0.5 h-4 w-4 rounded border-slate-300 text-sky-600 focus:ring-sky-500"
          id={`${prefix}-attestation`}
          onChange={(event) => { update({ attestationAccepted: event.target.checked }); }}
          type="checkbox"
        />
        <span>
          {translate('enterprise_certification.field.attestation')}
          {errorsFor('attestationAccepted').map((key) => (
            <span className="mt-1 block text-red-600 dark:text-red-400" key={key} role="alert">
              {translate(key)}
            </span>
          ))}
        </span>
      </label>
    </fieldset>
  );
}

/** One label/value row of the review summary. */
function ReviewRow({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-start justify-between gap-4 px-4 py-2.5">
      <dt className="text-slate-500 dark:text-slate-400">{label}</dt>
      <dd className="min-w-0 break-words text-right font-medium text-slate-900 dark:text-white">
        {value}
      </dd>
    </div>
  );
}

/** The shared outcome panel for a decided state. */
function OutcomePanel({
  children,
  description,
  icon,
  title,
}: {
  children?: ReactNode;
  description: string;
  icon: ReactNode;
  title: string;
}) {
  return (
    <div
      className="flex min-h-[220px] flex-col items-center justify-center gap-3 text-center"
      data-enterprise-certification-outcome
    >
      {icon}
      <h3 className="text-base font-semibold text-slate-900 dark:text-white">{title}</h3>
      <p className="max-w-md text-sm leading-6 text-slate-500 dark:text-slate-400">{description}</p>
      <div className="flex flex-wrap items-center justify-center gap-2">
        {children}
      </div>
    </div>
  );
}
