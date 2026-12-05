/**
 * Invitation share-link composition.
 *
 * A share link is the whole product surface for an inviter: if it carries the
 * wrong code, the wrong shape, or a value the landing page cannot read, the
 * invitation silently becomes a plain signup. The rules are therefore explicit
 * and testable rather than spread through three renderers:
 *
 * * the code travels as `?invite=` in its **canonical** form (no grouping), so it
 *   round-trips through any chat client and URL decoder;
 * * the channel travels as `?channel=`, so attribution is recorded from the
 *   link rather than guessed from a user agent;
 * * an optional `?campaign=` carries operator attribution;
 * * an existing query on the landing URL is preserved, and the invite parameters
 *   replace any the host configured with the same name instead of duplicating
 *   them (a duplicated `invite` parameter is ambiguous for the reader).
 */

import type { SdkworkIamInviteChannel } from '../types/contracts.ts';

/** Query parameter that carries the invite code. */
export const SDKWORK_IAM_INVITE_CODE_PARAM = 'invite';
/** Query parameter that carries the entry channel. */
export const SDKWORK_IAM_INVITE_CHANNEL_PARAM = 'channel';
/** Query parameter that carries operator campaign attribution. */
export const SDKWORK_IAM_INVITE_CAMPAIGN_PARAM = 'campaign';

/** Inputs for {@link buildSdkworkIamInviteShareLink}. */
export interface SdkworkIamInviteShareLinkInput {
  /** Absolute landing-page URL, possibly already carrying a query. */
  readonly inviteLandingUrl: string;
  /** Canonical invite code to carry. */
  readonly canonicalCode: string;
  /** Entry channel recorded with the acceptance. */
  readonly channel?: SdkworkIamInviteChannel;
  /** Operator campaign attribution. */
  readonly campaign?: string;
}

/**
 * Builds the absolute share link for one canonical code.
 *
 * # Errors
 *
 * Throws when `inviteLandingUrl` is not an absolute http(s) URL. Relative links
 * are rejected rather than resolved against an implicit origin, because a share
 * link printed into a chat client is useless without one.
 */
export function buildSdkworkIamInviteShareLink(input: SdkworkIamInviteShareLinkInput): string {
  // Validate the shape before constructing: `new URL` rejects a relative value
  // with a generic "Invalid URL", which tells an integrator nothing about what
  // an invite link needs.
  let base: URL;
  try {
    base = new URL(input.inviteLandingUrl);
  } catch {
    throw new Error('invite landing URL must be an absolute http(s) URL');
  }
  if (base.protocol !== 'http:' && base.protocol !== 'https:') {
    throw new Error('invite landing URL must be an absolute http(s) URL');
  }
  // Delete first so a host-configured `invite`/`channel` cannot produce a
  // duplicated parameter that the landing page would read ambiguously.
  for (const name of [
    SDKWORK_IAM_INVITE_CODE_PARAM,
    SDKWORK_IAM_INVITE_CHANNEL_PARAM,
    SDKWORK_IAM_INVITE_CAMPAIGN_PARAM,
  ]) {
    base.searchParams.delete(name);
  }
  base.searchParams.set(SDKWORK_IAM_INVITE_CODE_PARAM, input.canonicalCode);
  if (input.channel !== undefined && input.channel !== 'unknown') {
    base.searchParams.set(SDKWORK_IAM_INVITE_CHANNEL_PARAM, input.channel);
  }
  if (input.campaign !== undefined && input.campaign.trim().length > 0) {
    base.searchParams.set(SDKWORK_IAM_INVITE_CAMPAIGN_PARAM, input.campaign.trim());
  }
  return base.toString();
}

/**
 * Reads the raw invite code a landing page was opened with.
 *
 * Accepts `invite` and the older `inviteCode` spelling. The value is returned
 * **un-normalized** so the caller can decide how to report a malformed value;
 * pass it through `parseSdkworkIamInviteCode` before prefilling a form.
 */
export function readSdkworkIamInviteCodeFromUrl(url: string): string | null {
  let parsed: URL;
  try {
    parsed = new URL(url);
  } catch {
    return null;
  }
  const raw =
    parsed.searchParams.get(SDKWORK_IAM_INVITE_CODE_PARAM) ??
    parsed.searchParams.get('inviteCode');
  if (raw === null) {
    return null;
  }
  return raw;
}

/**
 * Reads the channel a landing page was opened with, mapping unknown tokens onto
 * `unknown` rather than failing.
 */
export function readSdkworkIamInviteChannelFromUrl(url: string): SdkworkIamInviteChannel {
  let parsed: URL;
  try {
    parsed = new URL(url);
  } catch {
    return 'unknown';
  }
  switch (parsed.searchParams.get(SDKWORK_IAM_INVITE_CHANNEL_PARAM)) {
    case 'pc':
      return 'pc';
    case 'h5':
      return 'h5';
    case 'mini_program':
      return 'mini_program';
    case 'manual':
      return 'manual';
    case 'oauth':
      return 'oauth';
    default:
      return 'unknown';
  }
}
