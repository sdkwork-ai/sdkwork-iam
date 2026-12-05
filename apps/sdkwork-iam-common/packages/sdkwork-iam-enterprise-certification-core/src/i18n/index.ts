import { sdkworkEnterpriseCertificationEnUsMessages } from './en-US.ts';
import { SDKWORK_ENTERPRISE_CERTIFICATION_MESSAGE_KEYS } from './message-keys.ts';
import { sdkworkEnterpriseCertificationZhCnMessages } from './zh-CN.ts';

/**
 * Locale bundles for the enterprise certification component.
 *
 * A host that already runs an i18n library mounts these into its own resource
 * tree; a host that does not (a WeChat mini program, a Flutter app with its own
 * ARB files) reads the same flat maps, so the two can never drift into different
 * wording for the same state.
 */
export const sdkworkEnterpriseCertificationMessages = {
  'en-US': sdkworkEnterpriseCertificationEnUsMessages,
  'zh-CN': sdkworkEnterpriseCertificationZhCnMessages,
} as const;

/** Resolves one message, falling back to the key so a missing string is visible. */
export function formatSdkworkEnterpriseCertificationMessage(
  locale: keyof typeof sdkworkEnterpriseCertificationMessages | string,
  key: string,
  fallback?: string,
): string {
  const bundle =
    sdkworkEnterpriseCertificationMessages[
      locale as keyof typeof sdkworkEnterpriseCertificationMessages
    ] ?? sdkworkEnterpriseCertificationMessages['en-US'];
  return bundle[key] ?? fallback ?? key;
}

/** Replaces `{{name}}` placeholders in one template. */
export function formatSdkworkEnterpriseCertificationTemplate(
  template: string,
  values: Readonly<Record<string, number | string>>,
): string {
  return template.replace(/\{\{(\w+)\}\}/gu, (match, name: string) => {
    const value = values[name];
    return value === undefined ? match : String(value);
  });
}

export { sdkworkEnterpriseCertificationEnUsMessages, sdkworkEnterpriseCertificationZhCnMessages };
export {
  SDKWORK_ENTERPRISE_CERTIFICATION_MESSAGE_KEYS,
  type SdkworkEnterpriseCertificationMessageKey,
} from './message-keys.ts';
