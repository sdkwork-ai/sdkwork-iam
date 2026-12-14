import {
  LoaderCircle,
  Lock,
  QrCode,
  RefreshCw,
  ScanLine,
  Smartphone,
} from "lucide-react";
import { Button } from "@sdkwork/ui-pc-react";
import {
  createSdkworkAuthDarkPanelStyle,
  createSdkworkAuthQrFrameStyle,
  mergeSdkworkAuthClassNames,
  mergeSdkworkAuthStyles,
  resolveSdkworkAuthAppearance,
  type SdkworkAuthAppearanceConfig,
} from "../auth-appearance.ts";
import { useSdkworkAuthIntl } from "../auth-intl.tsx";
import type { SdkworkAuthQrPanelState } from "../auth-config.ts";
import type { SdkworkAuthLoginQrCode } from "../auth-service.ts";

function shouldUseBackendQrText(value: string | undefined): value is string {
  const normalized = (value || "").trim().toLowerCase();
  if (!normalized) {
    return false;
  }

  return normalized !== "desktop qr login"
    && normalized !== "scan to login"
    && normalized !== "scan to sign in"
    && normalized !== "\u626b\u7801\u767b\u5f55"
    && normalized !== "scan the qr code to continue"
    && normalized !== "scan with another signed-in sdkwork user center session to confirm login quickly"
    && normalized !== "scan with another signed-in sdkwork session to confirm login quickly"
    && normalized !== "scan with sdkwork mobile app to continue"
    && normalized !== "sdkwork local sign in"
    && normalized !== "use sdkwork local iam to complete this qr authentication session."
    && normalized !== "use your mobile app to continue";
}

export interface SdkworkQrLoginPanelProps {
  appearance?: SdkworkAuthAppearanceConfig;
  onRefresh(): void;
  panelDescription?: string;
  panelTitle?: string;
  qrCode: SdkworkAuthLoginQrCode | null;
  qrErrorMessage?: string;
  qrImageSrc: string;
  qrState: SdkworkAuthQrPanelState;
}

export function SdkworkQrLoginPanel({
  appearance,
  onRefresh,
  panelDescription,
  panelTitle,
  qrCode,
  qrErrorMessage,
  qrImageSrc,
  qrState,
}: SdkworkQrLoginPanelProps) {
  const resolvedAppearance = resolveSdkworkAuthAppearance(appearance);
  const isBroken = qrState === "error" || qrState === "expired" || qrState === "failed";
  const {
    copy,
    formatQrStatusLabel,
  } = useSdkworkAuthIntl();
  const qrTitle = panelTitle
    || (shouldUseBackendQrText(qrCode?.title) ? qrCode.title : copy.qr.defaultTitle);
  const qrDescription = panelDescription
    || (shouldUseBackendQrText(qrCode?.description) ? qrCode.description : copy.qr.defaultDescription);
  const shouldShowStatus = qrState !== "idle" && qrState !== "pending";
  const statusHint = qrState === "error"
    ? qrErrorMessage || copy.qr.unavailable
    : qrState === "scanned"
      ? copy.qr.statusHint.scanned || copy.qr.scannedHint
      : qrState === "passwordRequired"
        ? copy.qr.statusHint.passwordRequired
        : qrState === "bindRequired"
          ? copy.qr.statusHint.bindRequired
          : qrState === "organizationSelectionRequired"
            ? copy.qr.statusHint.organizationSelectionRequired
            : qrState === "confirmed"
              ? copy.qr.statusHint.confirmed
              : qrState === "expired"
                ? copy.qr.statusHint.expired
                : qrState === "failed"
                  ? copy.qr.statusHint.failed
                  : "";

  return (
    <div
      className={mergeSdkworkAuthClassNames(
        "relative flex h-full flex-col justify-center overflow-hidden rounded-lg bg-zinc-950 p-8",
        resolvedAppearance?.asidePanelClassName,
      )}
      style={mergeSdkworkAuthStyles(
        createSdkworkAuthDarkPanelStyle(),
        resolvedAppearance?.asidePanelStyle,
      )}
    >
      <div
        aria-hidden="true"
        className="pointer-events-none absolute inset-0 bg-[radial-gradient(120%_80%_at_50%_0%,_color-mix(in_srgb,currentColor_9%,transparent),_transparent_55%)]"
      />
      <div
        aria-hidden="true"
        className="pointer-events-none absolute -right-16 -top-16 h-56 w-56 rounded-full bg-primary-500/20 blur-3xl"
      />
      <div className="relative z-10 mx-auto flex w-full max-w-[320px] flex-col justify-center gap-6">
        <div>
          <div className="mb-5 flex h-14 w-14 items-center justify-center rounded-2xl bg-[color-mix(in_srgb,currentColor_8%,transparent)] ring-1 ring-[color-mix(in_srgb,currentColor_12%,transparent)]">
            <QrCode className="h-7 w-7" />
          </div>
          <h2 className="text-2xl font-semibold tracking-tight">
            {qrTitle}
          </h2>
          {qrDescription ? (
            <p className="mt-2.5 max-w-[280px] text-sm leading-6 opacity-70">
              {qrDescription}
            </p>
          ) : null}
        </div>

        <div>
          <div
            className={mergeSdkworkAuthClassNames(
              "rounded-2xl bg-[color-mix(in_srgb,currentColor_6%,transparent)] p-3 ring-1 ring-[color-mix(in_srgb,currentColor_10%,transparent)]",
              resolvedAppearance?.qrFrameClassName,
            )}
            style={mergeSdkworkAuthStyles(
              createSdkworkAuthQrFrameStyle(),
              resolvedAppearance?.qrFrameStyle,
            )}
          >
            <div
              className="mx-auto flex aspect-square min-h-[220px] w-full max-w-[228px] items-center justify-center"
              data-testid="sdkwork-auth-qr-frame"
            >
              <div className="relative h-full w-full overflow-hidden rounded-xl bg-white shadow-[0_8px_28px_rgba(0,0,0,0.35)] ring-1 ring-black/5">
                {qrImageSrc ? (
                  <img
                    alt={copy.qr.alt}
                    className={`h-full w-full object-contain p-3 transition-opacity ${
                      isBroken ? "opacity-40" : "opacity-100"
                    }`}
                    src={qrImageSrc}
                  />
                ) : isBroken ? (
                  <div className="flex h-full items-center justify-center bg-zinc-100">
                    <QrCode className="h-10 w-10 text-zinc-300" aria-hidden="true" />
                  </div>
                ) : (
                  <div className="flex h-full flex-col items-center justify-center gap-2 bg-white">
                    <LoaderCircle className="h-7 w-7 animate-spin text-zinc-400" />
                    <span className="text-xs font-medium text-zinc-500">
                      {formatQrStatusLabel(qrState)}
                    </span>
                  </div>
                )}

                {isBroken ? (
                  <div className="absolute inset-0 flex items-center justify-center bg-zinc-950/10">
                    <Button
                      className="h-auto rounded-xl px-4 py-2.5 text-sm font-bold"
                      onClick={onRefresh}
                      type="button"
                    >
                      <RefreshCw className="h-4 w-4" />
                      {copy.qr.refresh}
                    </Button>
                  </div>
                ) : null}
              </div>
            </div>
          </div>

          <div
            aria-atomic="true"
            aria-live={isBroken ? "assertive" : "polite"}
            role={isBroken ? "alert" : "status"}
          >
            {shouldShowStatus ? (
              <div className={`mt-5 text-sm font-medium ${
                qrState === "scanned"
                || qrState === "passwordRequired"
                || qrState === "bindRequired"
                || qrState === "organizationSelectionRequired"
                  ? "text-amber-500"
                  : qrState === "confirmed"
                    ? "text-emerald-500"
                    : qrState === "expired" || qrState === "error" || qrState === "failed"
                      ? "text-rose-500"
                      : ""
              }`}
              >
                {formatQrStatusLabel(qrState)}
              </div>
            ) : null}
            {statusHint ? (
              <p className="mt-2 text-sm leading-6 opacity-70">
                {statusHint}
              </p>
            ) : null}
          </div>
        </div>

        <ol className="space-y-2.5 text-sm opacity-75">
          {copy.qr.steps.slice(0, 3).map((step, index) => (
            <li key={step} className="flex items-center gap-3">
              <span
                aria-hidden="true"
                className="flex h-6 w-6 shrink-0 items-center justify-center rounded-full bg-[color-mix(in_srgb,currentColor_8%,transparent)] text-[11px] font-semibold ring-1 ring-[color-mix(in_srgb,currentColor_12%,transparent)]"
              >
                {index + 1}
              </span>
              <span className="flex items-center gap-2">
                {index === 0 ? <Smartphone aria-hidden="true" className="h-4 w-4 opacity-60" /> : null}
                {index === 1 ? <ScanLine aria-hidden="true" className="h-4 w-4 opacity-60" /> : null}
                {index === 2 ? <Lock aria-hidden="true" className="h-4 w-4 opacity-60" /> : null}
                {step}
              </span>
            </li>
          ))}
        </ol>

        <p className="flex items-start gap-2 border-t border-[color-mix(in_srgb,currentColor_15%,transparent)] pt-4 text-xs leading-5 opacity-60">
          <Lock aria-hidden="true" className="mt-0.5 h-3.5 w-3.5 shrink-0" />
          <span>{copy.qr.securityHint}</span>
        </p>
      </div>
    </div>
  );
}
