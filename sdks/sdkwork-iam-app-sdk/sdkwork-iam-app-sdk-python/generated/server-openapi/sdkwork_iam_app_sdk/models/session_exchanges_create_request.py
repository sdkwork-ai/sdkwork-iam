from __future__ import annotations
from dataclasses import dataclass
from typing import TYPE_CHECKING, Optional, List, Dict, Any


@dataclass
class SessionExchangesCreateRequest:
    """Unified browser/native exchange of an OAuth authorization code for a dual-token IAM session."""
    client_id: str
    authorization_code: str
    redirect_uri: str
    code_verifier: Optional[str] = None
    surface: Optional[str] = None
    client_secret: Optional[str] = None
    device_id: Optional[str] = None
