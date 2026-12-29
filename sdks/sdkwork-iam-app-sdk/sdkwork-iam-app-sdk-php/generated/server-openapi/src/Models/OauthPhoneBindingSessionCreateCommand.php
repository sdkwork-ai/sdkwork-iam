<?php

declare(strict_types=1);

namespace SDKWork\\Iam\\AppSdk\Models;

/**
 * Completes a pending OAuth account association after the person proved ownership of the contact the application's policy configured (phone or email). Answered with the standard session payload, or with the `LOGIN_CONTEXT_SELECTION` challenge for an account that belongs to several organizations. The endpoint name retains `phone_binding_sessions` for wire compatibility; `channel` selects the configured contact channel.
 */
final class OauthPhoneBindingSessionCreateCommand
{
    /** One-time `continuationToken` returned by the `OAUTH_PHONE_BINDING_REQUIRED` or `OAUTH_EMAIL_BINDING_REQUIRED` challenge of an OAuth, mini-program, or official-account session exchange. */
    public ?string $continuationToken = null;

    /** Contact channel whose ownership was proven. Must match the channel configured on the application binding; omitted means `phone` for compatibility. */
    public ?string $channel = null;

    /** Phone number that owns the target IAM account. Required when `channel` is `phone`. When no account owns it yet, a new account is registered for the OAuth identity if the application allows OAuth auto-registration. */
    public ?string $phone = null;

    /** Email address that owns the target IAM account. Required when `channel` is `email`. */
    public ?string $email = null;

    /** One-time verification code requested for this phone or email. */
    public ?string $verificationCode = null;

    /** Originating client surface, recorded with the association. */
    public ?string $surfaceCode = null;

    /** Opaque client device identity kept from the challenge. Omit it only when the original request did not send one; the session then binds no device slot. */
    public ?string $deviceId = null;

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
        $this->verificationCode = array_key_exists('verificationCode', $data)
            ? $data['verificationCode']
            : null;
        $this->surfaceCode = array_key_exists('surfaceCode', $data)
            ? $data['surfaceCode']
            : null;
        $this->deviceId = array_key_exists('deviceId', $data)
            ? $data['deviceId']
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
            'verificationCode' => $this->verificationCode,
            'surfaceCode' => $this->surfaceCode,
            'deviceId' => $this->deviceId,
        ];
    }
}
