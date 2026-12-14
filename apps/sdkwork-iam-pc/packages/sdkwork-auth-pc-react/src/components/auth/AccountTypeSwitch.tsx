import { Building2, Check, UserRound } from "lucide-react";
import { useSdkworkAuthIntl } from "../../auth-intl.tsx";
import type { SdkworkAuthAccountType } from "../../auth-config.ts";

export interface SdkworkAuthAccountTypeSwitchProps {
  /** Account types this deployment offers, in preference order. */
  accountTypes: SdkworkAuthAccountType[];
  onChange: (accountType: SdkworkAuthAccountType) => void;
  value: SdkworkAuthAccountType;
}

/**
 * Compact personal / enterprise selector rendered above the credential form.
 *
 * One horizontal card per account type: icon, label and selection mark share a
 * single line, so the control costs one row instead of a paragraph. The long
 * explanation of what the choice means belongs to the page heading and the form
 * sections that follow it, not to the selector itself.
 *
 * The deployment's saved authentication settings decide whether this control
 * appears at all: with one account type the form renders without a choice, and
 * with both the person picks which context they are signing in to. Registration
 * reuses the same control, so "sign in as an enterprise" and "create an
 * enterprise" always use the same vocabulary.
 *
 * Colors come from the `--sdkwork-auth-*` tokens rather than Tailwind's `dark:`
 * variants: embedding hosts (Cloud Router, the account center) skin this
 * surface with their own palette and some of them switch to a dark palette
 * without adding the global `.dark` class, so a `dark:`-only design would fall
 * back to light colors on a dark page.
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
          const isEnterprise = accountType === "enterprise";
          const label = isEnterprise
            ? copy.accountType.enterpriseLabel
            : copy.accountType.personalLabel;
          const Icon = isEnterprise ? Building2 : UserRound;
          return (
            <button
              key={accountType}
              aria-checked={selected}
              className={`group flex h-12 w-full items-center gap-2.5 rounded-lg border px-3 text-left transition-colors ${
                selected
                  ? "border-primary-500 bg-primary-500/[0.07] ring-1 ring-primary-500/30"
                  : "border-[var(--sdkwork-auth-divider-color,rgba(24,24,27,0.08))] bg-[var(--sdkwork-auth-field-background-color,#f4f4f5)] hover:border-primary-400/60"
              }`}
              onClick={() => onChange(accountType)}
              role="radio"
              type="button"
            >
              <span
                className={`flex h-8 w-8 shrink-0 items-center justify-center rounded-md transition-colors ${
                  selected
                    ? "bg-primary-600 text-white"
                    : "bg-[color-mix(in_srgb,currentColor_8%,transparent)] text-[var(--sdkwork-auth-muted-color)]"
                }`}
              >
                <Icon aria-hidden="true" className="h-4 w-4" />
              </span>
              <span
                className={`min-w-0 flex-1 truncate text-sm font-semibold ${
                  selected
                    ? "text-primary-600"
                    : "text-[var(--sdkwork-auth-content-text-color)]"
                }`}
              >
                {label}
              </span>
              <span
                aria-hidden="true"
                className={`flex h-4 w-4 shrink-0 items-center justify-center rounded-full border transition-colors ${
                  selected
                    ? "border-primary-600 bg-primary-600 text-white"
                    : "border-[var(--sdkwork-auth-divider-color,rgba(24,24,27,0.14))] text-transparent"
                }`}
              >
                <Check className="h-2.5 w-2.5" strokeWidth={4} />
              </span>
            </button>
          );
        })}
      </div>
    </fieldset>
  );
}
