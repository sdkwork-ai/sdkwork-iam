import { useEffect, useState } from "react";

import { useSdkworkAuthIntl } from "../auth-intl.tsx";
import type { SdkworkAuthController } from "../auth-controller.ts";
import {
  type SdkworkAuthAccountType,
  type SdkworkAuthLoginMethod,
  type SdkworkAuthRecoveryMethod,
  type SdkworkAuthRegisterMethod,
  type SdkworkAuthResolvedVerificationPolicy,
} from "../auth-runtime-config.ts";
import type { SdkworkAuthSession } from "../auth-service.ts";
import { SdkworkAccountPasswordLoginForm } from "../components/auth/AccountPasswordLoginForm.tsx";
import { SdkworkAuthMethodTabs } from "../components/auth/AuthMethodTabs.tsx";
import { SdkworkEmailCodeLoginForm } from "../components/auth/EmailCodeLoginForm.tsx";
import { SdkworkForgotPasswordFlow } from "../components/auth/ForgotPasswordFlow.tsx";
import { SdkworkPhoneCodeLoginForm } from "../components/auth/PhoneCodeLoginForm.tsx";
import { SdkworkRegisterFlow } from "../components/auth/RegisterFlow.tsx";
import { SdkworkSessionBridgeLoginForm } from "../components/auth/SessionBridgeLoginForm.tsx";

export interface SdkworkAuthChannelLoginPanelProps {
  readonly accountType: SdkworkAuthAccountType;
  readonly bridgeToken?: string;
  readonly controller: SdkworkAuthController;
  readonly developmentVerificationCode?: string;
  readonly initialEmail?: string;
  readonly initialPhone?: string;
  readonly initialUsername?: string;
  readonly loginMethods: readonly SdkworkAuthLoginMethod[];
  readonly onSignedIn?: (session: SdkworkAuthSession) => void | Promise<void>;
}

/**
 * Login panel for one explicitly selected account channel.
 *
 * The panel owns only its channel's grants and forwards `accountType` on every
 * request. It never chooses or switches channels; a host composer mounts the
 * personal or enterprise wrapper only when the resolved policy allows it.
 */
export function SdkworkAuthChannelLoginPanel({
  accountType,
  bridgeToken,
  controller,
  developmentVerificationCode,
  initialEmail,
  initialPhone,
  initialUsername,
  loginMethods,
  onSignedIn,
}: SdkworkAuthChannelLoginPanelProps) {
  const { formatLoginMethodLabel } = useSdkworkAuthIntl();
  const [loginMethod, setLoginMethod] = useState<SdkworkAuthLoginMethod>(
    loginMethods[0] ?? "password",
  );

  useEffect(() => {
    if (loginMethods.length > 0 && !loginMethods.includes(loginMethod)) {
      setLoginMethod(loginMethods[0] ?? "password");
    }
  }, [loginMethod, loginMethods]);

  if (loginMethods.length === 0) {
    return null;
  }

  const notify = async (session: SdkworkAuthSession) => {
    await onSignedIn?.(session);
  };

  return (
    <div className="space-y-5" data-sdkwork-auth-channel={accountType}>
      {loginMethods.length > 1 ? (
        <SdkworkAuthMethodTabs
          items={loginMethods.map((method) => ({
            label: formatLoginMethodLabel(method),
            value: method,
          }))}
          onChange={(value) => setLoginMethod(value as SdkworkAuthLoginMethod)}
          value={loginMethods.includes(loginMethod) ? loginMethod : ""}
        />
      ) : null}

      {loginMethods.includes("password") && loginMethod === "password" ? (
        <SdkworkAccountPasswordLoginForm
          initialAccount={initialUsername}
          onSubmit={async (payload) => {
            const session = await controller.signIn({
              accountType,
              password: payload.password,
              username: payload.account,
            });
            await notify(session);
          }}
        />
      ) : null}

      {loginMethods.includes("emailCode") && loginMethod === "emailCode" ? (
        <SdkworkEmailCodeLoginForm
          developmentVerificationCode={developmentVerificationCode}
          initialEmail={initialEmail}
          onSendCode={(email) => controller.sendVerifyCode({
            scene: "LOGIN",
            target: email,
            verifyType: "EMAIL",
          })}
          onSubmit={async (payload) => {
            const session = await controller.signInWithEmailCode({
              accountType,
              code: payload.code,
              email: payload.email,
            });
            await notify(session);
          }}
        />
      ) : null}

      {loginMethods.includes("phoneCode") && loginMethod === "phoneCode" ? (
        <SdkworkPhoneCodeLoginForm
          developmentVerificationCode={developmentVerificationCode}
          initialPhone={initialPhone}
          onSendCode={(phone) => controller.sendVerifyCode({
            scene: "LOGIN",
            target: phone,
            verifyType: "PHONE",
          })}
          onSubmit={async (payload) => {
            const session = await controller.signInWithPhoneCode({
              accountType,
              code: payload.code,
              phone: payload.phone,
            });
            await notify(session);
          }}
        />
      ) : null}

      {loginMethods.includes("sessionBridge") && loginMethod === "sessionBridge" ? (
        <SdkworkSessionBridgeLoginForm
          bridgeToken={bridgeToken}
          initialEmail={initialEmail}
          onSubmit={async (payload) => {
            const session = await controller.signInWithSessionBridge({
              accountType,
              ...(payload.bridgeToken ? { bridgeToken: payload.bridgeToken } : {}),
              email: payload.email,
              ...(payload.name ? { name: payload.name } : {}),
            });
            await notify(session);
          }}
        />
      ) : null}
    </div>
  );
}

export interface SdkworkAuthChannelRegisterPanelProps {
  readonly accountType: SdkworkAuthAccountType;
  readonly controller: SdkworkAuthController;
  readonly developmentVerificationCode?: string;
  readonly methods?: readonly SdkworkAuthRegisterMethod[];
  readonly onRegistered?: (session: SdkworkAuthSession) => void | Promise<void>;
  readonly verificationPolicy?: Pick<
    SdkworkAuthResolvedVerificationPolicy,
    "emailRegistrationVerificationRequired" | "phoneRegistrationVerificationRequired"
  >;
}

/** Registration panel for one explicitly selected account channel. */
export function SdkworkAuthChannelRegisterPanel({
  accountType,
  controller,
  developmentVerificationCode,
  methods,
  onRegistered,
  verificationPolicy,
}: SdkworkAuthChannelRegisterPanelProps) {
  return (
    <div data-sdkwork-auth-channel-register={accountType}>
      <SdkworkRegisterFlow
        accountType={accountType}
        accountTypes={[accountType]}
        developmentVerificationCode={developmentVerificationCode}
        methods={methods ? [...methods] : undefined}
        onSendCode={(payload) => controller.sendVerifyCode({
          scene: "REGISTER",
          target: payload.target,
          verifyType: payload.method === "email" ? "EMAIL" : "PHONE",
        })}
        onSubmit={async (payload) => {
          const session = await controller.register({
            ...payload,
            accountType,
          });
          await onRegistered?.(session);
        }}
        verificationPolicy={verificationPolicy}
      />
    </div>
  );
}

export interface SdkworkAuthRecoveryPanelProps {
  readonly controller: SdkworkAuthController;
  readonly developmentVerificationCode?: string;
  readonly initialAccount?: string;
  readonly methods?: readonly SdkworkAuthRecoveryMethod[];
}

/** Shared password-recovery panel; recovery is identity-level, not a channel. */
export function SdkworkAuthRecoveryPanel({
  controller,
  developmentVerificationCode,
  initialAccount,
  methods,
}: SdkworkAuthRecoveryPanelProps) {
  return (
    <SdkworkForgotPasswordFlow
      developmentVerificationCode={developmentVerificationCode}
      initialAccount={initialAccount}
      methods={methods ? [...methods] : undefined}
      onRequestReset={(payload) => controller.requestPasswordReset(payload)}
      onSubmit={(payload) => controller.resetPassword(payload)}
    />
  );
}

export type SdkworkAuthPersonalLoginPanelProps = Omit<SdkworkAuthChannelLoginPanelProps, "accountType">;
export type SdkworkAuthEnterpriseLoginPanelProps = Omit<SdkworkAuthChannelLoginPanelProps, "accountType">;
export type SdkworkAuthPersonalRegisterPanelProps = Omit<SdkworkAuthChannelRegisterPanelProps, "accountType">;
export type SdkworkAuthEnterpriseRegisterPanelProps = Omit<SdkworkAuthChannelRegisterPanelProps, "accountType">;

export function SdkworkAuthPersonalLoginPanel(props: SdkworkAuthPersonalLoginPanelProps) {
  return <SdkworkAuthChannelLoginPanel {...props} accountType="personal" />;
}

export function SdkworkAuthEnterpriseLoginPanel(props: SdkworkAuthEnterpriseLoginPanelProps) {
  return <SdkworkAuthChannelLoginPanel {...props} accountType="enterprise" />;
}

export function SdkworkAuthPersonalRegisterPanel(props: SdkworkAuthPersonalRegisterPanelProps) {
  return <SdkworkAuthChannelRegisterPanel {...props} accountType="personal" />;
}

export function SdkworkAuthEnterpriseRegisterPanel(props: SdkworkAuthEnterpriseRegisterPanelProps) {
  return <SdkworkAuthChannelRegisterPanel {...props} accountType="enterprise" />;
}
