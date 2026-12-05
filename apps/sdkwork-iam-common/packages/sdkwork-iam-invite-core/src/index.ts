/**
 * `@sdkwork/iam-invite-core`
 *
 * Headless invite program core: code syntax with the checksum, share-link
 * composition, the invite-center controller, and the rejection vocabulary.
 * Framework-free by construction — no React, no DOM, no platform global, no SDK
 * client — so the PC app, the H5 app, the WeChat mini program, and the embedded
 * desktop shell share one set of rules instead of four.
 *
 * A host implements {@link SdkworkIamInviteGateway} with its own generated IAM
 * App SDK client, builds the controller with
 * {@link createSdkworkIamInviteController}, and renders
 * {@link SdkworkIamInviteViewState}.
 */

export {
  SDKWORK_IAM_INVITE_CODE_ALPHABET,
  normalizeSdkworkIamInviteCode,
  parseSdkworkIamInviteCode,
  presentSdkworkIamInviteCode,
  type SdkworkIamInviteCodeFormat,
  type SdkworkIamInviteCodeParseResult,
} from './validation/invite-code.ts';

export {
  SDKWORK_IAM_INVITE_CAMPAIGN_PARAM,
  SDKWORK_IAM_INVITE_CHANNEL_PARAM,
  SDKWORK_IAM_INVITE_CODE_PARAM,
  buildSdkworkIamInviteShareLink,
  readSdkworkIamInviteChannelFromUrl,
  readSdkworkIamInviteCodeFromUrl,
  type SdkworkIamInviteShareLinkInput,
} from './share/share-link.ts';

export {
  type SdkworkIamInviteGateway,
  type SdkworkIamInvitePage,
} from './port/invite-gateway.ts';

export {
  createSdkworkIamInviteController,
  normalizeSdkworkIamInviteError,
  type CreateSdkworkIamInviteControllerInput,
  type SdkworkIamInviteController,
  type SdkworkIamInviteStage,
  type SdkworkIamInviteViewState,
} from './controller/invite-controller.ts';

export {
  SDKWORK_IAM_INVITE_MESSAGE_KEYS,
  formatSdkworkIamInviteMessage,
  inviteRejectMessageKey,
  sdkworkIamInviteEnUsMessages,
  sdkworkIamInviteZhCnMessages,
  type SdkworkIamInviteMessageKey,
} from './i18n/index.ts';

export {
  SdkworkIamInviteError,
  isTerminalInviteReason,
  type SdkworkIamInviteChannel,
  type SdkworkIamInviteClaimResult,
  type SdkworkIamInviteCodeStatus,
  type SdkworkIamInviteControllerOptions,
  type SdkworkIamInviteGrantStatus,
  type SdkworkIamInvitePolicy,
  type SdkworkIamInviteRecord,
  type SdkworkIamInviteRejectReason,
  type SdkworkIamInviteReward,
  type SdkworkIamInviteRewardSummary,
  type SdkworkIamInviteRewardTarget,
  type SdkworkIamInviteShareLink,
  type SdkworkIamInviteValidation,
  type SdkworkIamInviterStatistics,
  type SdkworkIamMyInviteCode,
} from './types/contracts.ts';
