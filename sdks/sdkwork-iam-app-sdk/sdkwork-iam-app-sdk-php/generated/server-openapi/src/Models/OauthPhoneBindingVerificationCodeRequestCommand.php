<?php

declare(strict_types=1);

namespace SDKWork\\Iam\\AppSdk\Models;

/**
 * Requests the ownership-proof verification code for a pending OAuth account association. Unlike `auth/verification_code_requests` the caller is not yet authenticated; the pending-binding ticket is the authorization. `channel` selects the configured contact channel; the endpoint name retains `phone_binding_sessions` for wire compatibility.
 */
final class OauthPhoneBindingVerificationCodeRequestCommand
{
    /** One-time `continuationToken` returned by the `OAUTH_PHONE_BINDING_REQUIRED` or `OAUTH_EMAIL_BINDING_REQUIRED` challenge. */
    public ?string $continuationToken = null;

    /** Contact channel to prove ownership of. Omitted means `phone` for compatibility. */
    public ?string $channel = null;

    /** Phone number to prove ownership of. Required when `channel` is `phone`. */
    public ?string $phone = null;

    /** Email address to prove ownership of. Required when `channel` is `email`. */
    public ?string $email = null;

    public function __construct(array $data = [])
    {
        $this->continuationToken = array_key_exists('continuationToken', $data)
            ? $data['continuationToken']
            : null;
        $this->channel = array_key_exists('channel', $data)
            ? $data['channel']
            : null;
        $this->phone = array_key_exists('phone', $data)
            ? $data['phone']
            : null;
        $this->email = array_key_exists('email', $data)
            ? $data['email']
            : null;
    }

    public static function fromArray(?array $data): ?self
    {
        return $data === null ? null : new self($data);
    }

    public function toArray(): array
    {
        return [
            'continuationToken' => $this->continuationToken,
            'channel' => $this->channel,
            'phone' => $this->phone,
            'email' => $this->email,
        ];
    }
}
