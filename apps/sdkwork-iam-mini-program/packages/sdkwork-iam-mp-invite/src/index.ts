/**
 * `@sdkwork/iam-mp-invite`
 *
 * The mini-program rendering of the invite program: the invite centre as
 * `setData`-ready page data, the `onShareAppMessage` payload builder, and the
 * launch-code reader for a share card that opened the app.
 *
 * The invite decisions live in `@sdkwork/iam-invite-core`, shared with the PC and
 * H5 packages; this package supplies only what a mini-program runtime needs.
 */

export {
  createSdkworkIamMpInvitePage,
  type SdkworkIamMpInvitePage,
  type SdkworkIamMpInvitePageData,
} from './services/mp-invite-page.js';
export {
  buildSdkworkIamMpShareMessage,
  createSdkworkIamMpInviteGateway,
  readSdkworkIamMpLaunchInviteCode,
  type SdkworkIamMpInviteApiPort,
  type SdkworkIamMpShareMessage,
} from './services/mp-invite-gateway.js';
export const IAM_MP_INVITE_ROUTES = {
  inviteCenter: '/pages/invite/index',
  inviteJoin: '/pages/invite/join',
} as const;
