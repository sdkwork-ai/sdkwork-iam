/**
 * `@sdkwork/iam-pc-invite`
 *
 * The desktop invite center: the signed-in user's own invite code, the copyable
 * share link, the invitee roster, and the reward history.
 *
 * All invite rules live in `@sdkwork/iam-invite-core`; this package supplies the
 * PC layout and the SDK transport adapter, so the H5 and mini-program surfaces
 * render the same decisions on their own screens instead of re-deriving them.
 */

export {
  createSdkworkIamPcInviteGateway,
  type SdkworkIamPcInviteApiPort,
} from './services/pc-invite-gateway.js';
export {
  SdkworkIamPcInviteCenter,
  type SdkworkIamPcInviteCenterProps,
} from './pages/PcInviteCenter.js';
export const IAM_PC_INVITE_ROUTES = {
  inviteCenter: '/console/iam/invite',
} as const;
