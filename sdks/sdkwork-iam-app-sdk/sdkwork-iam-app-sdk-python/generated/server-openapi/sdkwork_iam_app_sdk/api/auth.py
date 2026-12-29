from typing import Any, Dict, List, Optional
from ..http_client import HttpClient
from ..models import AppbaseSessionCreateCommand, SdkWorkCommandResponse, SdkWorkResourceResponse, SessionsCurrentLogoutRequest

def _append_query_string(path: str, raw_query_string: str) -> str:
    query = raw_query_string.lstrip('?')
    if not query:
        return path
    separator = '&' if '?' in path else '?'
    return f"{path}{separator}{query}"





class AuthApi:
    """auth auth API client."""

    def __init__(self, client: HttpClient):
        self._client = client
        self.binding_sessions = AuthBindingSessionsApi(client)
        self.password_reset_requests = AuthPasswordResetRequestsApi(client)
        self.password_resets = AuthPasswordResetsApi(client)
        self.registrations = AuthRegistrationsApi(client)
        self.sessions = AuthSessionsApi(client)
        self.verification_code_requests = AuthVerificationCodeRequestsApi(client)


class AuthBindingSessionsApi:
    """auth auth.binding_sessions API client."""

    def __init__(self, client: HttpClient):
        self._client = client
        self.verification_code_requests = AuthBindingSessionsVerificationCodeRequestsApi(client)


    def create(self, body: Dict[str, Any]) -> SdkWorkResourceResponse:
        """Binding Sessions create."""
        return self._client.post(f"/app/v3/api/auth/binding_sessions", json=body, access_token_only=True)

class AuthBindingSessionsVerificationCodeRequestsApi:
    """auth auth.binding_sessions.verification_code_requests API client."""

    def __init__(self, client: HttpClient):
        self._client = client


    def create(self, body: Dict[str, Any]) -> SdkWorkResourceResponse:
        """Binding Sessions verification Code Requests create."""
        return self._client.post(f"/app/v3/api/auth/binding_sessions/verification_code_requests", json=body, access_token_only=True)

class AuthPasswordResetRequestsApi:
    """auth auth.password_reset_requests API client."""

    def __init__(self, client: HttpClient):
        self._client = client


    def create(self, body: Dict[str, Any]) -> SdkWorkResourceResponse:
        """Password Reset Requests create."""
        return self._client.post(f"/app/v3/api/auth/password_reset_requests", json=body, access_token_only=True)

class AuthPasswordResetsApi:
    """auth auth.password_resets API client."""

    def __init__(self, client: HttpClient):
        self._client = client


    def create(self, body: Dict[str, Any]) -> SdkWorkResourceResponse:
        """Password Resets create."""
        return self._client.post(f"/app/v3/api/auth/password_resets", json=body, access_token_only=True)

class AuthRegistrationsApi:
    """auth auth.registrations API client."""

    def __init__(self, client: HttpClient):
        self._client = client


    def create(self, body: Dict[str, Any]) -> SdkWorkResourceResponse:
        """Registrations create."""
        return self._client.post(f"/app/v3/api/auth/registrations", json=body, access_token_only=True)

class AuthSessionsApi:
    """auth auth.sessions API client."""

    def __init__(self, client: HttpClient):
        self._client = client
        self.current = AuthSessionsCurrentApi(client)
        self.login_context_selection = AuthSessionsLoginContextSelectionApi(client)
        self.organization_selection = AuthSessionsOrganizationSelectionApi(client)


    def create(self, body: AppbaseSessionCreateCommand) -> SdkWorkResourceResponse:
        """Sessions create."""
        return self._client.post(f"/app/v3/api/auth/sessions", json=body, access_token_only=True)

    def refresh(self, body: Dict[str, Any]) -> SdkWorkCommandResponse:
        """Sessions refresh."""
        return self._client.post(f"/app/v3/api/auth/sessions/refresh", json=body, skip_auth=True)

class AuthSessionsCurrentApi:
    """auth auth.sessions.current API client."""

    def __init__(self, client: HttpClient):
        self._client = client


    def delete(self) -> None:
        """Sessions current delete."""
        return self._client.delete(f"/app/v3/api/auth/sessions/current")

    def retrieve(self) -> SdkWorkResourceResponse:
        """Sessions current retrieve."""
        return self._client.get(f"/app/v3/api/auth/sessions/current")

    def update(self, body: Optional[Dict[str, Any]] = None) -> SdkWorkResourceResponse:
        """Sessions current update."""
        return self._client.patch(f"/app/v3/api/auth/sessions/current", json=body)

    def logout(self, body: SessionsCurrentLogoutRequest) -> SdkWorkCommandResponse:
        """Sessions current logout."""
        return self._client.post(f"/app/v3/api/auth/sessions/current/logout", json=body, skip_auth=True)

class AuthSessionsLoginContextSelectionApi:
    """auth auth.sessions.login_context_selection API client."""

    def __init__(self, client: HttpClient):
        self._client = client


    def create(self, body: Dict[str, Any]) -> SdkWorkResourceResponse:
        """Sessions login Context Selection create."""
        return self._client.post(f"/app/v3/api/auth/sessions/login_context_selection", json=body, access_token_only=True)

class AuthSessionsOrganizationSelectionApi:
    """auth auth.sessions.organization_selection API client."""

    def __init__(self, client: HttpClient):
        self._client = client


    def create(self, body: Dict[str, Any]) -> SdkWorkResourceResponse:
        """Sessions organization Selection create."""
        return self._client.post(f"/app/v3/api/auth/sessions/organization_selection", json=body, access_token_only=True)

class AuthVerificationCodeRequestsApi:
    """auth auth.verification_code_requests API client."""

    def __init__(self, client: HttpClient):
        self._client = client


    def create(self, body: Dict[str, Any]) -> SdkWorkResourceResponse:
        """Verification Code Requests create."""
        return self._client.post(f"/app/v3/api/auth/verification_code_requests", json=body, access_token_only=True)
