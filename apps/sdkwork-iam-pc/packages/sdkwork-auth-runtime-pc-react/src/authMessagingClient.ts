import type { IamMessagingClient } from '@sdkwork/iam-sdk-ports';
import type { IamRuntimeTokenManagerAwareClient } from '@sdkwork/iam-runtime';

const SCENES = ['BIND_EMAIL', 'BIND_PHONE', 'LOGIN', 'REGISTER', 'RESET_PASSWORD'] as const;
const VERIFICATION_TYPES = ['EMAIL', 'PHONE'] as const;
const STATUSES = ['pending', 'verified', 'failed', 'locked', 'expired'] as const;
const MAX_CHALLENGES = 256;
const PENDING_CHALLENGE_TTL_MS = 2 * 60 * 1_000;
const MAX_CHALLENGE_TTL_MS = 30 * 60 * 1_000;

type Scene = (typeof SCENES)[number];
type VerificationType = (typeof VERIFICATION_TYPES)[number];
type VerificationStatus = (typeof STATUSES)[number];

interface VerificationTarget {
  channel: 'email' | 'sms';
  sceneCode: Scene;
  target: string;
  verificationType: VerificationType;
}

interface PendingChallenge {
  expiresAt: number;
  kind: 'pending';
  token: symbol;
}

interface ActiveChallenge {
  codeId: string;
  expiresAt: number;
  kind: 'active';
}

type Challenge = ActiveChallenge | PendingChallenge;

export interface SdkworkAppbasePcAuthRuntimeMessagingClient extends Partial<IamRuntimeTokenManagerAwareClient> {
  messaging?: {
    verificationCodes?: {
      create?(
        body: { channel: 'email' | 'sms'; sceneCode: string; target: string },
        params: { idempotencyKey: string },
      ): Promise<unknown>;
      verify?(
        body: { code: string; codeId: string },
        params: { idempotencyKey: string },
      ): Promise<unknown>;
    };
  };
}

export interface CreateSdkworkAuthMessagingClientOptions {
  createIdempotencyKey?: (operation: string) => string;
  now?: () => number;
}

export function createSdkworkAuthMessagingClient(
  client: SdkworkAppbasePcAuthRuntimeMessagingClient,
  options: CreateSdkworkAuthMessagingClientOptions = {},
): IamMessagingClient {
  const verificationCodes = client.messaging?.verificationCodes;
  const createVerificationCode = verificationCodes?.create;
  const verifyVerificationCode = verificationCodes?.verify;
  if (!verificationCodes || !createVerificationCode || !verifyVerificationCode) {
    throw new Error('The messaging SDK must expose verificationCodes.create and verificationCodes.verify.');
  }
  const now = options.now ?? Date.now;
  const createIdempotencyKey = options.createIdempotencyKey ?? createDefaultIdempotencyKey;
  const challenges = new Map<string, Challenge>();

  const prune = (): void => {
    const currentTime = now();
    for (const [key, challenge] of challenges) {
      if (challenge.expiresAt <= currentTime) challenges.delete(key);
    }
  };

  return {
    clear: () => { challenges.clear(); },
    verificationCodes: {
      create: async (body) => {
        const target = normalizeTarget(body);
        const key = createChallengeKey(target);
        prune();
        const token = Symbol('messaging-verification-challenge');
        challenges.delete(key);
        challenges.set(key, { expiresAt: now() + PENDING_CHALLENGE_TTL_MS, kind: 'pending', token });
        trimChallenges(challenges);

        try {
          const result = await createVerificationCode.call(verificationCodes, {
            channel: target.channel,
            sceneCode: target.sceneCode,
            target: target.target,
          }, { idempotencyKey: createIdempotencyKey('verification-code-create') });
          const item = readRecord(result, 'The messaging verification response is invalid.');
          const codeId = readBoundedString(item.codeId, 256, 'The messaging verification codeId is invalid.');
          const expiresAt = readChallengeExpiry(item.expiresAt, now());
          const status = item.status === undefined ? 'pending' : readStatus(item.status);
          if (status !== 'pending') throw new Error('The messaging verification challenge is not pending.');

          const current = challenges.get(key);
          if (current?.kind !== 'pending' || current.token !== token) {
            throw new Error('The messaging verification challenge was superseded.');
          }
          challenges.set(key, {
            codeId,
            expiresAt: Math.min(expiresAt, now() + MAX_CHALLENGE_TTL_MS),
            kind: 'active',
          });
          return item;
        } catch (error) {
          const current = challenges.get(key);
          if (current?.kind === 'pending' && current.token === token) challenges.delete(key);
          throw error;
        }
      },
      verify: async (body) => {
        const target = normalizeTarget(body);
        const code = readBoundedString(body.code, 12, 'The messaging verification code is invalid.');
        if (code.length < 4) throw new Error('The messaging verification code is invalid.');
        const key = createChallengeKey(target);
        prune();
        const challenge = challenges.get(key);
        if (challenge?.kind !== 'active') {
          throw new Error('No active messaging verification challenge exists for this request.');
        }

        const result = await verifyVerificationCode.call(verificationCodes,
          { code, codeId: challenge.codeId },
          { idempotencyKey: createIdempotencyKey('verification-code-verify') },
        );
        const item = readRecord(result, 'The messaging verification result is invalid.');
        const verified = readBoolean(item.verified, 'The messaging verification result is invalid.');
        const status = readStatus(item.status);
        if (verified !== (status === 'verified')) {
          throw new Error('The messaging verification result is inconsistent.');
        }
        if (verified || status === 'locked' || status === 'expired') challenges.delete(key);
        return item;
      },
    },
  };
}

function normalizeTarget(body: Record<string, unknown>): VerificationTarget {
  const sceneCode = readEnum(body.scene, SCENES, 'The messaging verification scene is invalid.');
  const verificationType = readEnum(body.verifyType, VERIFICATION_TYPES, 'The messaging verification type is invalid.');
  const channel = verificationType === 'EMAIL' ? 'email' : 'sms';
  const maxLength = channel === 'email' ? 320 : 64;
  const target = readBoundedString(body.target, maxLength, 'The messaging verification target is invalid.');
  return {
    channel,
    sceneCode,
    target: channel === 'email' ? target.toLowerCase() : target,
    verificationType,
  };
}

function createChallengeKey(target: VerificationTarget): string {
  return JSON.stringify([target.sceneCode, target.verificationType, target.target]);
}

function readChallengeExpiry(value: unknown, currentTime: number): number {
  const raw = readBoundedString(value, 64, 'The messaging verification expiry is invalid.');
  const expiresAt = Date.parse(raw);
  if (!Number.isFinite(expiresAt) || expiresAt <= currentTime) {
    throw new Error('The messaging verification expiry is invalid.');
  }
  return expiresAt;
}

function readRecord(value: unknown, message: string): Record<string, unknown> {
  if (!value || typeof value !== 'object' || Array.isArray(value)) throw new Error(message);
  return value as Record<string, unknown>;
}

function readBoundedString(value: unknown, maxLength: number, message: string): string {
  if (typeof value !== 'string') throw new Error(message);
  const normalized = value.trim();
  if (!normalized || normalized.length > maxLength || /[\u0000-\u001F\u007F]/u.test(normalized)) {
    throw new Error(message);
  }
  return normalized;
}

function readBoolean(value: unknown, message: string): boolean {
  if (typeof value !== 'boolean') throw new Error(message);
  return value;
}

function readStatus(value: unknown): VerificationStatus {
  return readEnum(value, STATUSES, 'The messaging verification status is invalid.');
}

function readEnum<TValue extends string>(value: unknown, allowed: readonly TValue[], message: string): TValue {
  if (typeof value === 'string' && (allowed as readonly string[]).includes(value)) return value as TValue;
  throw new Error(message);
}

function trimChallenges(challenges: Map<string, Challenge>): void {
  while (challenges.size > MAX_CHALLENGES) {
    const oldestKey = challenges.keys().next().value;
    if (oldestKey === undefined) return;
    challenges.delete(oldestKey);
  }
}

function createDefaultIdempotencyKey(operation: string): string {
  return `${operation}-${globalThis.crypto.randomUUID()}`;
}
