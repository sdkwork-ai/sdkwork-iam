from __future__ import annotations
from dataclasses import dataclass
from typing import TYPE_CHECKING, Optional, List, Dict, Any


@dataclass
class IamRoleBinding:
    """One role binding. Tenant and organization identity come from the authenticated context; roleId is immutable after creation and delete revokes rather than removes the row."""
    id: str
    tenant_id: str
    organization_id: str
    role_id: str
    role_code: str
    principal_kind: str
    principal_id: str
    scope_kind: str
    scope_id: str
    effect: str
    status: str
    data_scope_kind: str
    effective_from: Optional[str]
    effective_to: Optional[str]
    principal_display_name: Optional[str] = None
    principal_username: Optional[str] = None
