<?php

declare(strict_types=1);

namespace SDKWork\\Iam\\AppSdk\Models;

final class IamOrganizationMembership
{
    public ?string $id = null;

    public ?string $userId = null;

    public ?string $membershipId = null;

    public ?string $organizationId = null;

    public ?string $tenantId = null;

    public ?string $membershipKind = null;

    public ?string $status = null;

    public ?string $username = null;

    public ?string $displayName = null;

    public ?string $email = null;

    public ?string $phone = null;

    public function __construct(array $data = [])
    {
        $this->id = array_key_exists('id', $data)
            ? $data['id']
            : null;
        $this->userId = array_key_exists('userId', $data)
            ? $data['userId']
            : null;
        $this->membershipId = array_key_exists('membershipId', $data)
            ? $data['membershipId']
            : null;
        $this->organizationId = array_key_exists('organizationId', $data)
            ? $data['organizationId']
            : null;
        $this->tenantId = array_key_exists('tenantId', $data)
            ? $data['tenantId']
            : null;
        $this->membershipKind = array_key_exists('membershipKind', $data)
            ? $data['membershipKind']
            : null;
        $this->status = array_key_exists('status', $data)
            ? $data['status']
            : null;
        $this->username = array_key_exists('username', $data)
            ? $data['username']
            : null;
        $this->displayName = array_key_exists('displayName', $data)
            ? $data['displayName']
            : null;
        $this->email = array_key_exists('email', $data)
            ? $data['email']
            : null;
        $this->phone = array_key_exists('phone', $data)
            ? $data['phone']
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
            'userId' => $this->userId,
            'membershipId' => $this->membershipId,
            'organizationId' => $this->organizationId,
            'tenantId' => $this->tenantId,
            'membershipKind' => $this->membershipKind,
            'status' => $this->status,
            'username' => $this->username,
            'displayName' => $this->displayName,
            'email' => $this->email,
            'phone' => $this->phone,
        ];
    }
}
