/**
 * The invite program port every surface implements.
 *
 * This interface is the whole coupling between the shared invite core and a
 * renderer. PC, H5, and the mini program each adapt their own SDK client onto it,
 * so the controller, the view model, and the copy stay identical everywhere while
 * transport differences stay in one adapter file per surface.
 */

import type {
  SdkworkIamInviteClaimResult,
  SdkworkIamInvitePolicy,
  SdkworkIamInviteRecord,
  SdkworkIamInviteReward,
  SdkworkIamInviteValidation,
  SdkworkIamInviterStatistics,
  SdkworkIamMyInviteCode,
} from '../types/contracts.ts';

/** One page of a list endpoint. */
export interface SdkworkIamInvitePage<T> {
  readonly items: readonly T[];
  readonly total: number;
}

/** The invite operations a renderer must be able to reach. */
export interface SdkworkIamInviteGateway {
  /** Resolved program policy for the caller tenant. */
  fetchPolicy(signal?: AbortSignal): Promise<SdkworkIamInvitePolicy>;
  /** Validates a code without binding the caller. */
  validateCode(inviteCode: string, signal?: AbortSignal): Promise<SdkworkIamInviteValidation>;
  /** The caller's own code, minted on demand. */
  fetchMyInviteCode(signal?: AbortSignal): Promise<SdkworkIamMyInviteCode>;
  /** Binds the caller to the inviter who owns the code. */
  claimInvite(inviteCode: string, signal?: AbortSignal): Promise<SdkworkIamInviteClaimResult>;
  /** Inviter aggregation counters. */
  fetchStatistics(signal?: AbortSignal): Promise<SdkworkIamInviterStatistics>;
  /** Users the caller invited. */
  listInviteRecords(
    page: number,
    pageSize: number,
    signal?: AbortSignal,
  ): Promise<SdkworkIamInvitePage<SdkworkIamInviteRecord>>;
  /** Rewards credited to the caller. */
  listRewards(
    page: number,
    pageSize: number,
    signal?: AbortSignal,
  ): Promise<SdkworkIamInvitePage<SdkworkIamInviteReward>>;
}
