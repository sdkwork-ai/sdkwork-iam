import { Building2, UserRound } from "lucide-react";
import { useSdkworkAuthIntl } from "../../auth-intl.tsx";
import type { SdkworkAuthAccountType } from "../../auth-config.ts";

export interface SdkworkAuthAccountTypeSwitchProps {
  /** Account types this deployment offers, in preference order. */
  accountTypes: SdkworkAuthAccountType[];
  onChange: (accountType: SdkworkAuthAccountType) => void;
  value: SdkworkAuthAccountType;
}

/**
 * Personal / enterprise selector rendered above the credential form.
 *
 * The deployment's saved authentication settings decide whether this control
 * appears at all: with one account type the form renders without a choice, and
 * with both the person picks which context they are signing in to. Registration
 * reuses the same control, so "sign in as an enterprise" and "create an
 * enterprise" always use the same vocabulary.
 */
export function SdkworkAuthAccountTypeSwitch({
  accountTypes,
  onChange,
  value,
}: SdkworkAuthAccountTypeSwitchProps) {
  const { copy } = useSdkworkAuthIntl();

  if (accountTypes.length < 2) {
    return null;
  }

  return (
    <fieldset>
      <legend className="mb-2 text-sm font-medium text-[var(--sdkwork-auth-label-color)]">
        {copy.accountType.label}
      </legend>
      <div
        aria-label={copy.accountType.label}
        className="grid grid-cols-1 gap-2 sm:grid-cols-2"
        role="radiogroup"
      >
        {accountTypes.map((accountType) => {
          const selected = value === accountType;
          const label = accountType === "enterprise"
            ? copy.accountType.enterpriseLabel
            : copy.accountType.personalLabel;
          const description = accountType === "enterprise"
            ? copy.accountType.enterpriseDescription
            : copy.accountType.personalDescription;
          return (
            <button
              key={accountType}
              type="button"
              role="radio"
              aria-checked={selected}
              onClick={() => onChange(accountType)}
              className={`flex h-full flex-col items-start gap-2 rounded-lg border px-3 py-3 text-left transition-colors ${selected
                ? "border-lobster-500 bg-lobster-50 dark:border-lobster-400/70 dark:bg-lobster-500/10"
                : "border-slate-200 bg-white hover:bg-slate-50 dark:border-white/10 dark:bg-white/5 dark:hover:bg-white/10"
              }`}
            >
              <span className={`flex h-8 w-8 items-center justify-center rounded-full ${selected
                ? "bg-lobster-500 text-white"
                : "bg-slate-100 text-slate-500 dark:bg-white/10 dark:text-slate-300"
              }`}>
                {accountType === "enterprise"
                  ? <Building2 className="h-4 w-4" />
                  : <UserRound className="h-4 w-4" />}
              </span>
              <span className={`text-sm font-medium ${selected
                ? "text-lobster-700 dark:text-lobster-300"
                : "text-slate-700 dark:text-slate-200"
              }`}>
                {label}
              </span>
              <span className="text-xs leading-5 text-slate-500 dark:text-slate-400">
                {description}
              </span>
            </button>
          );
        })}
      </div>
    </fieldset>
  );
}
