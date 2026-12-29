<?php

declare(strict_types=1);

namespace SDKWork\\Iam\\AppSdk\Models;

/**
 * Unified browser/native exchange of an OAuth authorization code for a dual-token IAM session.
 */
final class SessionExchangesCreateRequest
{
    public ?string $clientId = null;

    public ?string $authorizationCode = null;

    public ?string $codeVerifier = null;

    /** Registered redirect URI for the client surface; the authorization code must have been issued for this exact redirect URI. */
    public ?string $redirectUri = null;

    /** Client application surface. The server validates it against the redirect URI; browser surfaces require HTTP(S) redirects and native surfaces accept custom-scheme, loopback, or HTTPS universal/app-link redirects. */
    public ?string $surface = null;

    public ?string $clientSecret = null;

    /** Stable opaque per-install device identity. A new login replaces only this device's previous session for the same application. */
    public ?string $deviceId = null;

    public function __construct(array $data = [])
    {
        $this->clientId = array_key_exists('clientId', $data)
            ? $data['clientId']
            : null;
        $this->authorizationCode = array_key_exists('authorizationCode', $data)
            ? $data['authorizationCode']
            : null;
        $this->codeVerifier = array_key_exists('codeVerifier', $data)
            ? $data['codeVerifier']
            : null;
        $this->redirectUri = array_key_exists('redirectUri', $data)
            ? $data['redirectUri']
            : null;
        $this->surface = array_key_exists('surface', $data)
            ? $data['surface']
            : null;
        $this->clientSecret = array_key_exists('clientSecret', $data)
            ? $data['clientSecret']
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
            'clientId' => $this->clientId,
            'authorizationCode' => $this->authorizationCode,
            'codeVerifier' => $this->codeVerifier,
            'redirectUri' => $this->redirectUri,
            'surface' => $this->surface,
            'clientSecret' => $this->clientSecret,
            'deviceId' => $this->deviceId,
        ];
    }
}
