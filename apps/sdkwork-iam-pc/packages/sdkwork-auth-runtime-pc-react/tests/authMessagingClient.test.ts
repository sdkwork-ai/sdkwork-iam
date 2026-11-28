import { describe, expect, it, vi } from 'vitest';
import { createSdkworkAuthMessagingClient } from '../src/authMessagingClient.ts';

const createBody = { scene: 'REGISTER', target: 'Ada@Example.com', verifyType: 'EMAIL' };

function createMessagingClient() {
  const create = vi.fn(async () => ({
    codeId: 'challenge-1',
    expiresAt: new Date(Date.parse('2026-11-29T12:10:00.000Z')).toISOString(),
    status: 'pending',
  }));
  const verify = vi.fn(async () => ({ verified: true, status: 'verified' }));
  return {
    client: {
      messaging: { verificationCodes: { create, verify } },
      setTokenManager: vi.fn(),
    },
    create,
    verify,
  };
}

describe('IAM auth messaging client', () => {
  it('maps IAM semantics to the generated messaging contract and consumes the challenge', async () => {
    const { client, create, verify } = createMessagingClient();
    const service = createSdkworkAuthMessagingClient(client, {
      createIdempotencyKey: (operation) => `${operation}-key`,
      now: () => Date.parse('2026-11-29T12:00:00.000Z'),
    });

    await service.verificationCodes.create(createBody);
    await service.verificationCodes.verify({ ...createBody, code: '123456' });

    expect(create).toHaveBeenCalledWith({
      channel: 'email',
      sceneCode: 'REGISTER',
      target: 'ada@example.com',
    }, { idempotencyKey: 'verification-code-create-key' });
    expect(verify).toHaveBeenCalledWith({
      code: '123456',
      codeId: 'challenge-1',
    }, { idempotencyKey: 'verification-code-verify-key' });
    await expect(service.verificationCodes.verify({ ...createBody, code: '123456' })).rejects.toThrow('No active');
  });

  it('does not verify a code without a challenge for the same scene and target', async () => {
    const { client, verify } = createMessagingClient();
    const service = createSdkworkAuthMessagingClient(client, {
      createIdempotencyKey: () => 'key',
      now: () => Date.parse('2026-11-29T12:00:00.000Z'),
    });

    await expect(service.verificationCodes.verify({ ...createBody, code: '123456' })).rejects.toThrow('No active');
    expect(verify).not.toHaveBeenCalled();
  });

  it('clears in-memory challenges when the IAM session is cleared', async () => {
    const { client } = createMessagingClient();
    const service = createSdkworkAuthMessagingClient(client, {
      createIdempotencyKey: () => 'key',
      now: () => Date.parse('2026-11-29T12:00:00.000Z'),
    });
    await service.verificationCodes.create(createBody);

    service.clear?.();

    await expect(service.verificationCodes.verify({ ...createBody, code: '123456' })).rejects.toThrow('No active');
  });

  it('rejects inconsistent verification results without accepting the code', async () => {
    const { client, verify } = createMessagingClient();
    verify.mockResolvedValue({ status: 'verified', verified: false });
    const service = createSdkworkAuthMessagingClient(client, {
      createIdempotencyKey: () => 'key',
      now: () => Date.parse('2026-11-29T12:00:00.000Z'),
    });
    await service.verificationCodes.create(createBody);

    await expect(service.verificationCodes.verify({ ...createBody, code: '123456' })).rejects.toThrow('inconsistent');
  });
});
