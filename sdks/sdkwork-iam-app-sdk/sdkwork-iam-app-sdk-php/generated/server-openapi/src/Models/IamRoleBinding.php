<?php

declare(strict_types=1);

namespace SDKWork\\Iam\\AppSdk\Models;

/**
 * One role binding. Tenant and organization identity come from the authenticated context; roleId is immutable after creation and delete revokes rather than removes the row.
 */
final class IamRoleBinding
{
    public ?string $id = null;

    public ?string $tenantId = null;

    public ?string $organizationId = null;

    public ?string $roleId = null;

    public ?string $roleCode = null;

    public ?string $principalKind = null;

    public ?string $principalId = null;

    /** Resolved user display name for this binding page, or null when unavailable. */
    public ?string $principalDisplayName = null;

    /** Resolved user login name for this binding page, or null when unavailable. */
    public ?string $principalUsername = null;

    public ?string $scopeKind = null;

    public ?string $scopeId = null;

    public ?string $effect = null;

    public ?string $status = null;

    public ?string $dataScopeKind = null;

    /** Inclusive RFC3339 start instant, or null for no lower bound. */
    public ?string $effectiveFrom = null;

    /** Exclusive RFC3339 end instant, or null for no upper bound. */
    public ?string $effectiveTo = null;

    public function __construct(array $data = [])
    {
        $this->id = array_key_exists('id', $data)
            ? $data['id']
            : null;
        $this->tenantId = array_key_exists('tenantId', $data)
            ? $data['tenantId']
            : null;
        $this->organizationId = array_key_exists('organizationId', $data)
            ? $data['organizationId']
            : null;
        $this->roleId = array_key_exists('roleId', $data)
            ? $data['roleId']
            : null;
        $this->roleCode = array_key_exists('roleCode', $data)
            ? $data['roleCode']
            : null;
        $this->principalKind = array_key_exists('principalKind', $data)
            ? $data['principalKind']
            : null;
        $this->principalId = array_key_exists('principalId', $data)
            ? $data['principalId']
            : null;
        $this->principalDisplayName = array_key_exists('principalDisplayName', $data)
            ? $data['principalDisplayName']
            : null;
        $this->principalUsername = array_key_exists('principalUsername', $data)
            ? $data['principalUsername']
            : null;
        $this->scopeKind = array_key_exists('scopeKind', $data)
            ? $data['scopeKind']
            : null;
        $this->scopeId = array_key_exists('scopeId', $data)
            ? $data['scopeId']
            : null;
        $this->effect = array_key_exists('effect', $data)
            ? $data['effect']
            : null;
        $this->status = array_key_exists('status', $data)
            ? $data['status']
            : null;
        $this->dataScopeKind = array_key_exists('dataScopeKind', $data)
            ? $data['dataScopeKind']
            : null;
        $this->effectiveFrom = array_key_exists('effectiveFrom', $data)
            ? $data['effectiveFrom']
            : null;
        $this->effectiveTo = array_key_exists('effectiveTo', $data)
            ? $data['effectiveTo']
            : null;
    }

    public static function fromArray(?array $data): ?self
    {
        return $data === null ? null : new self($data);
    }

    public function toArray(): array
    {
        return [
            'id' => $this->id,
            'tenantId' => $this->tenantId,
            'organizationId' => $this->organizationId,
            'roleId' => $this->roleId,
            'roleCode' => $this->roleCode,
            'principalKind' => $this->principalKind,
            'principalId' => $this->principalId,
            'principalDisplayName' => $this->principalDisplayName,
            'principalUsername' => $this->principalUsername,
            'scopeKind' => $this->scopeKind,
            'scopeId' => $this->scopeId,
            'effect' => $this->effect,
            'status' => $this->status,
            'dataScopeKind' => $this->dataScopeKind,
            'effectiveFrom' => $this->effectiveFrom,
            'effectiveTo' => $this->effectiveTo,
        ];
    }
}
