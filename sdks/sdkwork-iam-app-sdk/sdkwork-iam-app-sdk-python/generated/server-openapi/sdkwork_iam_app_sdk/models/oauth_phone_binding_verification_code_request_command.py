from __future__ import annotations
from dataclasses import dataclass
from typing import TYPE_CHECKING, Optional, List, Dict, Any


@dataclass
class OauthPhoneBindingVerificationCodeRequestCommand:
    """Requests the ownership-proof verification code for a pending OAuth account association. Unlike `auth/verification_code_requests` the caller is not yet authenticated; the pending-binding ticket is the authorization. `channel` selects the configured contact channel; the endpoint name retains `phone_binding_sessions` for wire compatibility."""
    continuation_token: str
    channel: Optional[str] = None
    phone: Optional[str] = None
    email: Optional[str] = None
