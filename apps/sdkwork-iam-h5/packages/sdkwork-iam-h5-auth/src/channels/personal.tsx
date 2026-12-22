import {
  SdkworkIamH5AuthLoginScreen,
  type SdkworkIamH5AuthLoginScreenProps,
} from "../pages/AuthLoginScreen";

export type SdkworkIamH5AuthPersonalLoginScreenProps =
  Omit<SdkworkIamH5AuthLoginScreenProps, "fixedAccountType">;
export type SdkworkIamH5AuthPersonalRegisterScreenProps =
  Omit<SdkworkIamH5AuthLoginScreenProps, "fixedAccountType" | "initialMode">;
export type SdkworkIamH5AuthRecoveryScreenProps =
  Omit<SdkworkIamH5AuthLoginScreenProps, "fixedAccountType" | "initialMode">;

export function SdkworkIamH5AuthPersonalLoginScreen(
  props: SdkworkIamH5AuthPersonalLoginScreenProps,
) {
  return <SdkworkIamH5AuthLoginScreen {...props} fixedAccountType="personal" initialMode="login-pwd" />;
}

export function SdkworkIamH5AuthPersonalRegisterScreen(
  props: SdkworkIamH5AuthPersonalRegisterScreenProps,
) {
  return <SdkworkIamH5AuthLoginScreen {...props} fixedAccountType="personal" initialMode="register" />;
}

export function SdkworkIamH5AuthRecoveryScreen(props: SdkworkIamH5AuthRecoveryScreenProps) {
  return <SdkworkIamH5AuthLoginScreen {...props} initialMode="forgot" />;
}
