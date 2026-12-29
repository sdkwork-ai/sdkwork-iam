<?php

declare(strict_types=1);

namespace SDKWork\\Iam\\AppSdk\Models;

/**
 * Session creation command for credential login and external user-center session exchange.
 */
final class AppbaseSessionCreateCommand
{
    /** Credential grant to run. Omitted `grantType` means the password grant, which is the body the platform hosted login posts. */
    public ?string $grantType = null;

    /** Shared account identifier understood by hosted-login clients; `email`/`username`/`phone` remain the authoritative identity fields. */
    public ?string $account = null;

    /** Email credential used by standard password login. */
    public ?string $email = null;

    /** Username credential used by standard password login. */
    public ?string $username = null;

    /** Phone credential used by standard password login. */
    public ?string $phone = null;

    /** Write-only password credential used by standard password login. */
    public ?string $password = null;

    /** One-time verification code of the `phone_code`/`email_code` grants requested for the same `phone`/`email` target. Ignored by the password grant. */
    public ?string $code = null;

    /** Opaque upstream credential used only by an external user-center session exchange. */
    public ?string $externalToken = null;

    /** External authority provider key used to select the configured bridge. */
    public ?string $providerKey = null;

    /** Verified tenant id supplied by an external user-center session exchange after upstream identity validation. */
    public ?string $tenantId = null;

    /** Verified organization id supplied by an external user-center session exchange when the upstream identity resolved an organization scope. */
    public ?string $organizationId = null;

    /** Account type requested for this login: TENANT for a personal session, ORGANIZATION for an enterprise session. Omit to let the deployment account-scope policy resolve the account type. */
    public ?string $loginScope = null;

    /** Opaque client device identity. Sessions are replaced per application per device; omitting it keeps the legacy single-slot behaviour where only sessions without a device are revoked. */
    public ?string $deviceId = null;

    public function __construct(array $data = [])
    {
        $this->grantType = array_key_exists('grantType', $data)
            ? $data['grantType']
            : null;
        $this->account = array_key_exists('account', $data)
            ? $data['account']
            : null;
        $this->email = array_key_exists('email', $data)
            ? $data['email']
            : null;
        $this->username = array_key_exists('username', $data)
            ? $data['username']
            : null;
        $this->phone = array_key_exists('phone', $data)
            ? $data['phone']
            : null;
        $this->password = array_key_exists('password', $data)
            ? $data['password']
            : null;
        $this->code = array_key_exists('code', $data)
            ? $data['code']
            : null;
        $this->externalToken = array_key_exists('externalToken', $data)
            ? $data['externalToken']
            : null;
        $this->providerKey = array_key_exists('providerKey', $data)
            ? $data['providerKey']
            : null;
        $this->tenantId = array_key_exists('tenantId', $data)
            ? $data['tenantId']
            : null;
        $this->organizationId = array_key_exists('organizationId', $data)
            ? $data['organizationId']
            : null;
        $this->loginScope = array_key_exists('loginScope', $data)
            ? $data['loginScope']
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
            'grantType' => $this->grantType,
            'account' => $this->account,
            'email' => $this->email,
            'username' => $this->username,
            'phone' => $this->phone,
            'password' => $this->password,
            'code' => $this->code,
            'externalToken' => $this->externalToken,
            'providerKey' => $this->providerKey,
            'tenantId' => $this->tenantId,
            'organizationId' => $this->organizationId,
            'loginScope' => $this->loginScope,
            'deviceId' => $this->deviceId,
        ];
    }
}
