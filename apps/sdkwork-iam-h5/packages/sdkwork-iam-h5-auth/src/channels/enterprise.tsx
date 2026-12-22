import {
  SdkworkIamH5AuthLoginScreen,
  type SdkworkIamH5AuthLoginScreenProps,
} from "../pages/AuthLoginScreen";

export type SdkworkIamH5AuthEnterpriseLoginScreenProps =
  Omit<SdkworkIamH5AuthLoginScreenProps, "fixedAccountType">;
export type SdkworkIamH5AuthEnterpriseRegisterScreenProps =
  Omit<SdkworkIamH5AuthLoginScreenProps, "fixedAccountType" | "initialMode">;

export function SdkworkIamH5AuthEnterpriseLoginScreen(
  props: SdkworkIamH5AuthEnterpriseLoginScreenProps,
) {
  return <SdkworkIamH5AuthLoginScreen {...props} fixedAccountType="enterprise" initialMode="login-pwd" />;
}

export function SdkworkIamH5AuthEnterpriseRegisterScreen(
  props: SdkworkIamH5AuthEnterpriseRegisterScreenProps,
) {
  return <SdkworkIamH5AuthLoginScreen {...props} fixedAccountType="enterprise" initialMode="register" />;
}
