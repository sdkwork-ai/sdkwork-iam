from __future__ import annotations
from dataclasses import dataclass
from typing import TYPE_CHECKING, Optional, List, Dict, Any


@dataclass
class IamOrganizationMembership:
    user_id: str
    membership_id: str
    organization_id: str
    membership_kind: str
    status: str
    id: Optional[str] = None
    tenant_id: Optional[str] = None
    username: Optional[str] = None
    display_name: Optional[str] = None
    email: Optional[str] = None
    phone: Optional[str] = None
