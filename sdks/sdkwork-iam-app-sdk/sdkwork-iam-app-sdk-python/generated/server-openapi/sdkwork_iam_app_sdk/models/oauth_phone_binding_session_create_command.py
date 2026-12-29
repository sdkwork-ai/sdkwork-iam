from __future__ import annotations
from dataclasses import dataclass
from typing import TYPE_CHECKING, Optional, List, Dict, Any


@dataclass
class OauthPhoneBindingSessionCreateCommand:
    """Completes a pending OAuth account association after the person proved ownership of the contact the application's policy configured (phone or email). Answered with the standard session payload, or with the `LOGIN_CONTEXT_SELECTION` challenge for an account that belongs to several organizations. The endpoint name retains `phone_binding_sessions` for wire compatibility; `channel` selects the configured contact channel."""
    continuation_token: str
    verification_code: str
    channel: Optional[str] = None
    phone: Optional[str] = None
    email: Optional[str] = None
    surface_code: Optional[str] = None
    device_id: Optional[str] = None
