import {
  useEffect,
  useRef,
  useState,
  type FormEvent,
  type ReactNode,
} from "react";
import {
  ArrowRight,
  Building2,
  CheckCircle2,
  Mail,
  ShieldCheck,
  Smartphone,
  UserCircle2,
} from "lucide-react";
import {
  Button,
  Input,
  Label,
  sdkToast,
} from "@sdkwork/ui-pc-react";
import { isBlank } from "@sdkwork/utils";
import {
  looksLikeEmailAddress,
  looksLikePhoneNumber,
  readSdkworkIdentityErrorMessage,
  resolveSdkworkAuthRegisterMethods,
  type SdkworkAuthAccountType,
  type SdkworkAuthRegisterMethod,
  type SdkworkAuthResolvedVerificationPolicy,
} from "../../auth-config.ts";
import type { SdkworkAuthRegisterInput } from "../../auth-service.ts";
import {
  SdkworkAuthOrganizationSelectionRequiredError,
} from "../../auth-service.ts";
import { useSdkworkAuthIntl } from "../../auth-intl.tsx";
import { SdkworkAuthMethodTabs } from "./AuthMethodTabs.tsx";
import { SdkworkAuthAccountTypeSwitch } from "./AccountTypeSwitch.tsx";
import { SdkworkAuthFieldError } from "./FieldError.tsx";
import { SdkworkPasswordField } from "./PasswordField.tsx";
import {
  SDKWORK_AUTH_ICON_FIELD_FRAME_CLASS_NAME,
  SDKWORK_AUTH_ICON_FIELD_FRAME_STYLE,
  SDKWORK_AUTH_ICON_GLYPH_STYLE,
  SDKWORK_AUTH_ICON_INPUT_CLASS_NAME,
  SDKWORK_AUTH_ICON_INPUT_STYLE,
  SDKWORK_AUTH_ICON_SLOT_STYLE,
  SDKWORK_AUTH_PRIMARY_BUTTON_CLASS_NAME,
  SDKWORK_AUTH_PRIMARY_BUTTON_STYLE,
} from "./form-control-styles.ts";
import { SdkworkVerificationCodeField } from "./VerificationCodeField.tsx";
import { useSdkworkActionCooldown } from "./useActionCooldown.ts";

interface SdkworkRegisterFlowErrors {
  confirmPassword?: string;
  email?: string;
  organizationName?: string;
  password?: string;
  phone?: string;
  username?: string;
  verificationCode?: string;
}

export interface SdkworkRegisterFlowProps {
  /** Account types registration offers, driven by the deployment policy. */
  accountTypes?: SdkworkAuthAccountType[];
  /** The account type currently selected; defaults to `personal`. */
  accountType?: SdkworkAuthAccountType;
  developmentVerificationCode?: string;
  methods?: SdkworkAuthRegisterMethod[];
  onAccountTypeChange?(accountType: SdkworkAuthAccountType): void;
  onSendCode(payload: {
    method: SdkworkAuthRegisterMethod;
    target: string;
  }): Promise<void>;
  onSubmit(payload: SdkworkAuthRegisterInput): Promise<void | false>;
  verificationPolicy?: Pick<
    SdkworkAuthResolvedVerificationPolicy,
    "emailRegistrationVerificationRequired" | "phoneRegistrationVerificationRequired"
  >;
}

/** Bordered section wrapper that groups the enterprise-only fields. */
function SdkworkRegisterSection({
  children,
  description,
  icon,
  id,
  title,
}: {
  children: ReactNode;
  description?: string;
  icon: ReactNode;
  id: string;
  title: string;
}) {
  return (
    <section
      aria-labelledby={id}
      className="space-y-4 rounded-xl border border-[var(--sdkwork-auth-divider-color,rgba(24,24,27,0.08))] bg-[var(--sdkwork-auth-field-background-color,#f4f4f5)] p-4 sm:p-5"
    >
      <div className="flex items-start gap-3">
        <span
          aria-hidden="true"
          className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-[color-mix(in_srgb,var(--sdkwork-auth-content-text-color,#09090b)_10%,transparent)] text-primary-600"
        >
          {icon}
        </span>
        <div className="min-w-0">
          <h2
            className="text-sm font-semibold text-[var(--sdkwork-auth-content-text-color)]"
            id={id}
          >
            {title}
          </h2>
          {description ? (
            <p className="mt-1 text-xs leading-5 text-[var(--sdkwork-auth-muted-color)]">
              {description}
            </p>
          ) : null}
        </div>
      </div>
      {children}
    </section>
  );
}

export function SdkworkRegisterFlow({
  accountTypes,
  accountType,
  developmentVerificationCode,
  methods,
  onAccountTypeChange,
  onSendCode,
  onSubmit,
  verificationPolicy,
}: SdkworkRegisterFlowProps) {
  const { copy } = useSdkworkAuthIntl();
  const enabledMethods = resolveSdkworkAuthRegisterMethods(methods);
  const [method, setMethod] = useState<SdkworkAuthRegisterMethod>(
    enabledMethods[0] ?? "username",
  );
  const [username, setUsername] = useState("");
  const [email, setEmail] = useState("");
  const [phone, setPhone] = useState("");
  const [organizationName, setOrganizationName] = useState("");
  const [password, setPassword] = useState("");
  const [confirmPassword, setConfirmPassword] = useState("");
  const [verificationCode, setVerificationCode] = useState("");
  const [errors, setErrors] = useState<SdkworkRegisterFlowErrors>({});
  const [isSubmitting, setIsSubmitting] = useState(false);
  const isSubmittingRef = useRef(false);
  const [isSendingCode, setIsSendingCode] = useState(false);
  const { isCoolingDown, remainingSeconds, resetCooldown, startCooldown } = useSdkworkActionCooldown();
  const isRegisterVerificationRequired = (candidate: SdkworkAuthRegisterMethod) =>
    candidate === "username"
      ? false
      : candidate === "email"
        ? Boolean(verificationPolicy?.emailRegistrationVerificationRequired)
        : Boolean(verificationPolicy?.phoneRegistrationVerificationRequired);

  const handleMethodChange = (nextMethod: SdkworkAuthRegisterMethod) => {
    if (nextMethod === method) {
      return;
    }

    setMethod(nextMethod);
    setVerificationCode(
      isRegisterVerificationRequired(nextMethod) ? developmentVerificationCode || "" : "",
    );
    setErrors({});
    setIsSendingCode(false);
    resetCooldown();
  };

  const isVerificationRequired = isRegisterVerificationRequired(method);

  useEffect(() => {
    if (!isVerificationRequired) {
      setVerificationCode("");
      return;
    }

    if (!developmentVerificationCode) {
      return;
    }

    setVerificationCode((current) => current || developmentVerificationCode);
  }, [developmentVerificationCode, isVerificationRequired]);

  useEffect(() => {
    if (enabledMethods.includes(method)) {
      return;
    }

    handleMethodChange(enabledMethods[0] ?? "username");
  }, [enabledMethods, method]);

  const isUsernameMethod = method === "username";
  // No configured policy means "not configured", not "personal": the request
  // must keep its historical shape and let the server apply its default.
  const selectedAccountType = accountType ?? "personal";
  const isEnterpriseAccount = selectedAccountType === "enterprise";
  const target = method === "email" ? email.trim() : phone.trim();
  const isTargetValid = method === "email"
    ? looksLikeEmailAddress(email)
    : looksLikePhoneNumber(phone);

  const handleSendCode = async () => {
    if (!isVerificationRequired || !isTargetValid || isSendingCode) {
      return;
    }

    setIsSendingCode(true);

    try {
      await onSendCode({
        method,
        target,
      });
      startCooldown();
      sdkToast.success(copy.toasts.codeSent);
    } catch (error) {
      sdkToast.error(
        readSdkworkIdentityErrorMessage(error, copy.service.sendCodeFailed),
      );
    } finally {
      setIsSendingCode(false);
    }
  };

  const handleSubmit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();

    if (isSubmittingRef.current || isSubmitting) {
      return;
    }

    const trimmedUsername = username.trim();
    const trimmedVerificationCode = verificationCode.trim();
    const nextErrors: SdkworkRegisterFlowErrors = {};
    if (!trimmedUsername) {
      nextErrors.username = copy.validation.usernameRequired;
    }
    if (isEnterpriseAccount && !organizationName.trim()) {
      nextErrors.organizationName = copy.accountType.organizationNameLabel;
    }
    if (method === "email") {
      if (isBlank(email)) {
        nextErrors.email = copy.validation.emailRequired;
      } else if (!isTargetValid) {
        nextErrors.email = copy.validation.invalidEmail;
      }
    } else if (method === "phone") {
      if (isBlank(phone)) {
        nextErrors.phone = copy.validation.phoneRequired;
      } else if (!isTargetValid) {
        nextErrors.phone = copy.validation.invalidPhone;
      }
    }
    if (isVerificationRequired && !trimmedVerificationCode) {
      nextErrors.verificationCode = copy.validation.verificationCodeRequired;
    }
    if (!password) {
      nextErrors.password = copy.validation.passwordRequired;
    }
    if (!confirmPassword) {
      nextErrors.confirmPassword = copy.validation.confirmPasswordRequired;
    } else if (password !== confirmPassword) {
      nextErrors.confirmPassword = copy.validation.passwordsDoNotMatch;
    }
    setErrors(nextErrors);

    if (Object.keys(nextErrors).length > 0) {
      return;
    }

    isSubmittingRef.current = true;
    setIsSubmitting(true);

    try {
      const completed = await onSubmit({
        ...(accountType ? { accountType } : {}),
        ...(isUsernameMethod ? {} : { channel: method === "email" ? "EMAIL" as const : "PHONE" as const }),
        confirmPassword,
        ...(method === "email" ? { email: email.trim() } : {}),
        ...(isEnterpriseAccount && organizationName.trim()
          ? { organizationName: organizationName.trim() }
          : {}),
        password,
        ...(method === "phone" ? { phone: phone.trim() } : {}),
        username: trimmedUsername,
        ...(trimmedVerificationCode ? { verificationCode: trimmedVerificationCode } : {}),
      });
      if (completed === false) {
        return;
      }
      sdkToast.success(copy.toasts.registerSuccess);
    } catch (error) {
      if (error instanceof SdkworkAuthOrganizationSelectionRequiredError) {
        throw error;
      }
      sdkToast.error(
        readSdkworkIdentityErrorMessage(error, copy.service.registerFailed, {
          accountAlreadyExists: copy.service.accountAlreadyExists,
        }),
      );
    } finally {
      isSubmittingRef.current = false;
      setIsSubmitting(false);
    }
  };

  const methodTabs = enabledMethods.length > 1 ? (
    <SdkworkAuthMethodTabs
      items={enabledMethods.map((item) => ({
        icon: item === "username"
          ? <UserCircle2 className="h-4 w-4" />
          : item === "email"
            ? <Mail className="h-4 w-4" />
            : <Smartphone className="h-4 w-4" />,
        label: item === "username"
          ? copy.register.usernameMethod
          : item === "email"
            ? copy.register.emailMethod
            : copy.register.phoneMethod,
        value: item,
      }))}
      onChange={(value) => handleMethodChange(value as SdkworkAuthRegisterMethod)}
      value={method}
    />
  ) : null;

  const accountFields = (
    <>
      <div className="space-y-2">
        <Label
          className="text-[var(--sdkwork-auth-label-color)]"
          htmlFor="sdkwork-auth-register-username"
        >
          {copy.common.usernameLabel}
        </Label>
        <div className={SDKWORK_AUTH_ICON_FIELD_FRAME_CLASS_NAME} style={SDKWORK_AUTH_ICON_FIELD_FRAME_STYLE}>
          <span aria-hidden="true" data-slot="sdkwork-auth-leading-icon-slot" style={SDKWORK_AUTH_ICON_SLOT_STYLE}>
            <UserCircle2
              aria-hidden="true"
              className="pointer-events-none h-5 w-5 text-[var(--sdkwork-auth-icon-muted-color)]"
              style={SDKWORK_AUTH_ICON_GLYPH_STYLE}
            />
          </span>
          <Input
            aria-describedby={errors.username ? "sdkwork-auth-register-username-error" : undefined}
            aria-invalid={errors.username ? true : undefined}
            autoComplete="username"
            className={SDKWORK_AUTH_ICON_INPUT_CLASS_NAME}
            id="sdkwork-auth-register-username"
            style={SDKWORK_AUTH_ICON_INPUT_STYLE}
            onChange={(event) => {
              setUsername(event.target.value);
              setErrors((current) => ({
                ...current,
                username: undefined,
              }));
            }}
            placeholder={copy.common.usernamePlaceholder}
            type="text"
            value={username}
          />
        </div>
        <SdkworkAuthFieldError
          id="sdkwork-auth-register-username-error"
          message={errors.username}
        />
      </div>

      {method === "username" ? null : method === "email" ? (
        <div className="space-y-2">
          <Label className="text-[var(--sdkwork-auth-label-color)]" htmlFor="sdkwork-auth-register-email">
            {copy.common.emailLabel}
          </Label>
          <div className={SDKWORK_AUTH_ICON_FIELD_FRAME_CLASS_NAME} style={SDKWORK_AUTH_ICON_FIELD_FRAME_STYLE}>
            <span aria-hidden="true" data-slot="sdkwork-auth-leading-icon-slot" style={SDKWORK_AUTH_ICON_SLOT_STYLE}>
              <Mail
                aria-hidden="true"
                className="pointer-events-none h-5 w-5 text-[var(--sdkwork-auth-icon-muted-color)]"
                style={SDKWORK_AUTH_ICON_GLYPH_STYLE}
              />
            </span>
            <Input
              aria-describedby={errors.email ? "sdkwork-auth-register-email-error" : undefined}
              aria-invalid={errors.email ? true : undefined}
              autoComplete="email"
              className={SDKWORK_AUTH_ICON_INPUT_CLASS_NAME}
              id="sdkwork-auth-register-email"
              style={SDKWORK_AUTH_ICON_INPUT_STYLE}
              onChange={(event) => {
                setEmail(event.target.value);
                setErrors((current) => ({
                  ...current,
                  email: undefined,
                }));
              }}
              placeholder={copy.common.emailPlaceholder}
              type="email"
              value={email}
            />
          </div>
          <SdkworkAuthFieldError
            id="sdkwork-auth-register-email-error"
            message={errors.email}
          />
        </div>
      ) : (
        <div className="space-y-2">
          <Label className="text-[var(--sdkwork-auth-label-color)]" htmlFor="sdkwork-auth-register-phone">
            {copy.common.phoneLabel}
          </Label>
          <div className={SDKWORK_AUTH_ICON_FIELD_FRAME_CLASS_NAME} style={SDKWORK_AUTH_ICON_FIELD_FRAME_STYLE}>
            <span aria-hidden="true" data-slot="sdkwork-auth-leading-icon-slot" style={SDKWORK_AUTH_ICON_SLOT_STYLE}>
              <Smartphone
                aria-hidden="true"
                className="pointer-events-none h-5 w-5 text-[var(--sdkwork-auth-icon-muted-color)]"
                style={SDKWORK_AUTH_ICON_GLYPH_STYLE}
              />
            </span>
            <Input
              aria-describedby={errors.phone ? "sdkwork-auth-register-phone-error" : undefined}
              aria-invalid={errors.phone ? true : undefined}
              autoComplete="tel"
              className={SDKWORK_AUTH_ICON_INPUT_CLASS_NAME}
              id="sdkwork-auth-register-phone"
              style={SDKWORK_AUTH_ICON_INPUT_STYLE}
              onChange={(event) => {
                setPhone(event.target.value);
                setErrors((current) => ({
                  ...current,
                  phone: undefined,
                }));
              }}
              placeholder={copy.common.phonePlaceholder}
              type="tel"
              value={phone}
            />
          </div>
          <SdkworkAuthFieldError
            id="sdkwork-auth-register-phone-error"
            message={errors.phone}
          />
        </div>
      )}

      {isVerificationRequired ? (
        <SdkworkVerificationCodeField
          actionLabel={copy.common.sendCode}
          disabled={!isTargetValid}
          isCoolingDown={isCoolingDown}
          isSending={isSendingCode}
          label={copy.common.verificationCodeLabel}
          error={errors.verificationCode}
          errorId="sdkwork-auth-register-verification-code-error"
          onAction={() => {
            void handleSendCode();
          }}
          onChange={(value) => {
            setVerificationCode(value);
            setErrors((current) => ({
              ...current,
              verificationCode: undefined,
            }));
          }}
          placeholder={copy.common.verificationCodePlaceholder}
          remainingSeconds={remainingSeconds}
          resendLabel={copy.common.resendCode}
          value={verificationCode}
        />
      ) : null}

      <SdkworkPasswordField
        autoComplete="new-password"
        error={errors.password}
        errorId="sdkwork-auth-register-password-error"
        id="sdkwork-auth-register-password"
        label={copy.common.passwordLabel}
        onChange={(value) => {
          setPassword(value);
          setErrors((current) => ({
            ...current,
            password: undefined,
            confirmPassword: current.confirmPassword === copy.validation.passwordsDoNotMatch
              ? undefined
              : current.confirmPassword,
          }));
        }}
        placeholder={copy.common.passwordPlaceholder}
        value={password}
      />

      <SdkworkPasswordField
        autoComplete="new-password"
        error={errors.confirmPassword}
        errorId="sdkwork-auth-register-confirm-password-error"
        id="sdkwork-auth-register-confirm-password"
        label={copy.common.confirmPasswordLabel}
        onChange={(value) => {
          setConfirmPassword(value);
          setErrors((current) => ({
            ...current,
            confirmPassword: undefined,
          }));
        }}
        placeholder={copy.common.confirmPasswordPlaceholder}
        value={confirmPassword}
      />
    </>
  );

  return (
    <div className="space-y-6">
      {accountTypes && accountTypes.length > 1 && onAccountTypeChange ? (
        <SdkworkAuthAccountTypeSwitch
          accountTypes={accountTypes}
          mode="register"
          onChange={onAccountTypeChange}
          value={selectedAccountType}
        />
      ) : null}

      <form className="space-y-5" noValidate onSubmit={handleSubmit}>
        {isEnterpriseAccount ? (
          <>
            <SdkworkRegisterSection
              description={copy.register.enterpriseSectionHint}
              icon={<Building2 aria-hidden="true" className="h-5 w-5" />}
              id="sdkwork-auth-register-enterprise-heading"
              title={copy.register.enterpriseSectionTitle}
            >
              <div className="space-y-2">
                <Label
                  className="text-[var(--sdkwork-auth-label-color)]"
                  htmlFor="sdkwork-auth-register-organization-name"
                >
                  {copy.accountType.organizationNameLabel}
                </Label>
                <div className={SDKWORK_AUTH_ICON_FIELD_FRAME_CLASS_NAME} style={SDKWORK_AUTH_ICON_FIELD_FRAME_STYLE}>
                  <span aria-hidden="true" data-slot="sdkwork-auth-leading-icon-slot" style={SDKWORK_AUTH_ICON_SLOT_STYLE}>
                    <Building2
                      aria-hidden="true"
                      className="pointer-events-none h-5 w-5 text-[var(--sdkwork-auth-icon-muted-color)]"
                      style={SDKWORK_AUTH_ICON_GLYPH_STYLE}
                    />
                  </span>
                  <Input
                    aria-describedby={errors.organizationName
                      ? "sdkwork-auth-register-organization-name-error"
                      : "sdkwork-auth-register-organization-name-hint"}
                    aria-invalid={errors.organizationName ? true : undefined}
                    autoComplete="organization"
                    className={SDKWORK_AUTH_ICON_INPUT_CLASS_NAME}
                    id="sdkwork-auth-register-organization-name"
                    style={SDKWORK_AUTH_ICON_INPUT_STYLE}
                    onChange={(event) => {
                      setOrganizationName(event.target.value);
                      setErrors((current) => ({
                        ...current,
                        organizationName: undefined,
                      }));
                    }}
                    placeholder={copy.accountType.organizationNamePlaceholder}
                    type="text"
                    value={organizationName}
                  />
                </div>
                <SdkworkAuthFieldError
                  id="sdkwork-auth-register-organization-name-error"
                  message={errors.organizationName}
                />
                <p
                  className="text-xs leading-5 text-[var(--sdkwork-auth-muted-color)]"
                  id="sdkwork-auth-register-organization-name-hint"
                >
                  {copy.register.organizationNameHint}
                </p>
              </div>
              <div className="flex items-start gap-2 rounded-lg bg-primary-500/[0.08] px-3 py-2.5 text-xs leading-5 text-[var(--sdkwork-auth-muted-color)]">
                <CheckCircle2
                  aria-hidden="true"
                  className="mt-0.5 h-4 w-4 shrink-0 text-primary-600"
                />
                <span>{copy.register.certificationHint}</span>
              </div>
            </SdkworkRegisterSection>

            <SdkworkRegisterSection
              icon={<ShieldCheck aria-hidden="true" className="h-5 w-5" />}
              id="sdkwork-auth-register-admin-heading"
              title={copy.register.administratorSectionTitle}
            >
              {methodTabs}
              {accountFields}
            </SdkworkRegisterSection>
          </>
        ) : (
          <>
            {methodTabs}
            {accountFields}
          </>
        )}

        <Button
          className={SDKWORK_AUTH_PRIMARY_BUTTON_CLASS_NAME}
          loading={isSubmitting}
          style={SDKWORK_AUTH_PRIMARY_BUTTON_STYLE}
          type="submit"
        >
          {copy.register.submit}
          <ArrowRight className="h-4 w-4" />
        </Button>

        <p className="text-center text-xs leading-5 text-[var(--sdkwork-auth-muted-color)]">
          {copy.register.legalNotice}
        </p>
      </form>
    </div>
  );
}
