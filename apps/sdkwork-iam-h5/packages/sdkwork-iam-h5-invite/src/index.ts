/**
 * `@sdkwork/iam-h5-invite`
 *
 * The phone rendering of the invite program: the signed-in invite centre with a
 * native share sheet, and the landing page a share link opens.
 *
 * The decisions — code syntax, what the share link looks like, which rejection
 * the visitor reads — belong to `@sdkwork/iam-invite-core` and are identical to
 * PC. This package supplies the narrow-screen layout and the H5 transport adapter.
 */

export {
  SdkworkIamH5InviteEntryScreen,
  SdkworkIamH5InviteScreen,
  type SdkworkIamH5InviteEntryScreenProps,
  type SdkworkIamH5InviteScreenProps,
} from './screens/H5InviteScreens.js';
export {
  createSdkworkIamH5InviteGateway,
  type SdkworkIamH5InviteApiPort,
} from './services/h5-invite-gateway.js';
export const IAM_H5_INVITE_ROUTES = {
  inviteCenter: '/invite',
  inviteLanding: '/invite/join',
} as const;
