<?php

declare(strict_types=1);

namespace SDKWork\\Iam\\AppSdk\Api;

use SDKWork\\Iam\\AppSdk\Models\AppbaseSessionCreateCommand;
use SDKWork\\Iam\\AppSdk\Models\SdkWorkCommandResponse;
use SDKWork\\Iam\\AppSdk\Models\SdkWorkResourceResponse;
use SDKWork\\Iam\\AppSdk\Models\SessionsCurrentLogoutRequest;

final class AuthApi extends BaseApi
{
    /** Binding Sessions create. */
    public function bindingSessionsCreate(array $body): ?SdkWorkResourceResponse
    {
        $path = '/app/v3/api/auth/binding_sessions';
        $payload = $body;
        $result = $this->client->request('POST', $path, [
            'accessTokenOnly' => true,
            'json' => $payload,
        ]);
        return is_array($result) ? SdkWorkResourceResponse::fromArray($result) : null;
    }

    /** Binding Sessions verification Code Requests create. */
    public function bindingSessionsVerificationCodeRequestsCreate(array $body): ?SdkWorkResourceResponse
    {
        $path = '/app/v3/api/auth/binding_sessions/verification_code_requests';
        $payload = $body;
        $result = $this->client->request('POST', $path, [
            'accessTokenOnly' => true,
            'json' => $payload,
        ]);
        return is_array($result) ? SdkWorkResourceResponse::fromArray($result) : null;
    }

    /** Password Reset Requests create. */
    public function passwordResetRequestsCreate(array $body): ?SdkWorkResourceResponse
    {
        $path = '/app/v3/api/auth/password_reset_requests';
        $payload = $body;
        $result = $this->client->request('POST', $path, [
            'accessTokenOnly' => true,
            'json' => $payload,
        ]);
        return is_array($result) ? SdkWorkResourceResponse::fromArray($result) : null;
    }

    /** Password Resets create. */
    public function passwordResetsCreate(array $body): ?SdkWorkResourceResponse
    {
        $path = '/app/v3/api/auth/password_resets';
        $payload = $body;
        $result = $this->client->request('POST', $path, [
            'accessTokenOnly' => true,
            'json' => $payload,
        ]);
        return is_array($result) ? SdkWorkResourceResponse::fromArray($result) : null;
    }

    /** Registrations create. */
    public function registrationsCreate(array $body): ?SdkWorkResourceResponse
    {
        $path = '/app/v3/api/auth/registrations';
        $payload = $body;
        $result = $this->client->request('POST', $path, [
            'accessTokenOnly' => true,
            'json' => $payload,
        ]);
        return is_array($result) ? SdkWorkResourceResponse::fromArray($result) : null;
    }

    /** Sessions create. */
    public function sessionsCreate(array|AppbaseSessionCreateCommand $body): ?SdkWorkResourceResponse
    {
        $path = '/app/v3/api/auth/sessions';
        $payload = $body instanceof AppbaseSessionCreateCommand ? $body->toArray() : $body;
        $result = $this->client->request('POST', $path, [
            'accessTokenOnly' => true,
            'json' => $payload,
        ]);
        return is_array($result) ? SdkWorkResourceResponse::fromArray($result) : null;
    }

    /** Sessions current delete. */
    public function sessionsCurrentDelete(): mixed
    {
        $path = '/app/v3/api/auth/sessions/current';
        $result = $this->client->request('DELETE', $path, []);
        return $result;
    }

    /** Sessions current retrieve. */
    public function sessionsCurrentRetrieve(): ?SdkWorkResourceResponse
    {
        $path = '/app/v3/api/auth/sessions/current';
        $result = $this->client->request('GET', $path, []);
        return is_array($result) ? SdkWorkResourceResponse::fromArray($result) : null;
    }

    /** Sessions current update. */
    public function sessionsCurrentUpdate(?array $body = null): ?SdkWorkResourceResponse
    {
        $path = '/app/v3/api/auth/sessions/current';
        $payload = $body;
        $result = $this->client->request('PATCH', $path, [
            'json' => $payload,
        ]);
        return is_array($result) ? SdkWorkResourceResponse::fromArray($result) : null;
    }

    /** Sessions current logout. */
    public function sessionsCurrentLogout(array|SessionsCurrentLogoutRequest $body): ?SdkWorkCommandResponse
    {
        $path = '/app/v3/api/auth/sessions/current/logout';
        $payload = $body instanceof SessionsCurrentLogoutRequest ? $body->toArray() : $body;
        $result = $this->client->request('POST', $path, [
            'skipAuth' => true,
            'json' => $payload,
        ]);
        return is_array($result) ? SdkWorkCommandResponse::fromArray($result) : null;
    }

    /** Sessions login Context Selection create. */
    public function sessionsLoginContextSelectionCreate(array $body): ?SdkWorkResourceResponse
    {
        $path = '/app/v3/api/auth/sessions/login_context_selection';
        $payload = $body;
        $result = $this->client->request('POST', $path, [
            'accessTokenOnly' => true,
            'json' => $payload,
        ]);
        return is_array($result) ? SdkWorkResourceResponse::fromArray($result) : null;
    }

    /** Sessions organization Selection create. */
    public function sessionsOrganizationSelectionCreate(array $body): ?SdkWorkResourceResponse
    {
        $path = '/app/v3/api/auth/sessions/organization_selection';
        $payload = $body;
        $result = $this->client->request('POST', $path, [
            'accessTokenOnly' => true,
            'json' => $payload,
        ]);
        return is_array($result) ? SdkWorkResourceResponse::fromArray($result) : null;
    }

    /** Sessions refresh. */
    public function sessionsRefresh(array $body): ?SdkWorkCommandResponse
    {
        $path = '/app/v3/api/auth/sessions/refresh';
        $payload = $body;
        $result = $this->client->request('POST', $path, [
            'skipAuth' => true,
            'json' => $payload,
        ]);
        return is_array($result) ? SdkWorkCommandResponse::fromArray($result) : null;
    }

    /** Verification Code Requests create. */
    public function verificationCodeRequestsCreate(array $body): ?SdkWorkResourceResponse
    {
        $path = '/app/v3/api/auth/verification_code_requests';
        $payload = $body;
        $result = $this->client->request('POST', $path, [
            'accessTokenOnly' => true,
            'json' => $payload,
        ]);
        return is_array($result) ? SdkWorkResourceResponse::fromArray($result) : null;
    }

}
