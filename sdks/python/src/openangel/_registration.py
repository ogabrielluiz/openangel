from __future__ import annotations

import base64
import hmac
import re
import secrets
import threading
import time
from dataclasses import dataclass, field
from hashlib import sha256
from pathlib import Path

from ._recipient import Recipient
from ._wire import (
    HANDLE,
    OpenAngelError,
    instant,
    return_query,
    send,
    session_key,
    validate_addresses,
)

_PROOF = re.compile(r"[A-Za-z0-9_-]{43}")
_START = "/openangel/registrations"
_APPROVAL = "/openangel/register/"


@dataclass(frozen=True)
class Credentials:
    issuer: str
    return_address: str
    client_id: str
    client_secret: str = field(repr=False)

    def __post_init__(self):
        if (
            not isinstance(self.client_id, str)
            or not HANDLE.fullmatch(self.client_id)
            or not isinstance(self.client_secret, str)
            or not self.client_secret
            or re.search(r"[\ud800-\udfff]", self.client_secret)
        ):
            raise OpenAngelError("Invalid company credentials.")


@dataclass(frozen=True)
class Discovery:
    issuer: str
    version: str
    can_register: bool


@dataclass(frozen=True, repr=False)
class _Registration:
    handle: str
    session: bytes
    verifier: str
    expires: float


class OpenAngel:
    """One trusted personal agent and one app callback for a signed-in browser."""

    def __init__(self, issuer: str, return_address: str):
        validate_addresses(issuer, return_address)
        self._issuer = issuer
        self._address = return_address
        self._lock = threading.Lock()
        self._pending: _Registration | None = None
        self._timer: threading.Timer | None = None

    @property
    def issuer(self) -> str:
        return self._issuer

    @property
    def return_address(self) -> str:
        return self._address

    def credentials(self, client_id: str, client_secret: str) -> Credentials:
        return Credentials(self.issuer, self.return_address, client_id, client_secret)

    def discover(self) -> Discovery:
        base = self.issuer
        _, data = send(base, "/openangel/discovery")
        if (
            not data
            or data.get("issuer") != base
            or data.get("version") != "0.2"
            or data.get("tokenEndpoint") != base + "/openangel/token"
            or data.get("permissionsEndpoint") != base + "/openangel/permissions"
            or data.get("connectEndpoint") != base + "/openangel/connect/"
            or "registration" not in data
        ):
            raise OpenAngelError("Unexpected issuer or discovery endpoints.")
        info = data["registration"]
        if info is not None and (
            not isinstance(info, dict)
            or info.get("profile") != "owner-approval-v1"
            or info.get("endpoint") != base + _START
            or info.get("approvalEndpoint") != base + _APPROVAL
            or info.get("challengeMethod") != "S256"
        ):
            raise OpenAngelError("Unexpected registration profile.")
        return Discovery(base, "0.2", info is not None)

    def _discard(self) -> None:
        if self._timer:
            self._timer.cancel()
            self._timer = None
        self._pending = None

    def _expire(self) -> None:
        with self._lock:
            if threading.current_thread() is self._timer:
                self._discard()

    def start_registration(self, session: str) -> str:
        key = session_key(session)
        with self._lock:
            self._discard()
            if not self.discover().can_register:
                raise OpenAngelError("Owner registration is disabled.")
            verifier = secrets.token_urlsafe(32)
            digest = sha256(verifier.encode()).digest()
            challenge = base64.urlsafe_b64encode(digest).decode().rstrip("=")
            _, details = send(
                self.issuer,
                _START,
                success=201,
                body={
                    "returnAddress": self.return_address,
                    "codeChallenge": challenge,
                },
            )
            handle = details and details.get("registration")
            deadline = instant(details and details.get("decideBy"))
            now = time.time()
            if (
                not isinstance(handle, str)
                or not _PROOF.fullmatch(handle)
                or deadline is None
                or deadline <= now
            ):
                raise OpenAngelError("Invalid or expired registration.")
            expires = min(now + 600, deadline)
            self._pending = _Registration(handle, key, verifier, expires)
            self._timer = threading.Timer(expires - now, self._expire)
            self._timer.daemon = True
            self._timer.start()
            return self.issuer + _APPROVAL + handle

    def finish_registration(self, session: str, callback: str) -> Credentials | None:
        params = return_query(self.return_address, callback, {"registration", "iss", "code"})
        with self._lock:
            attempt = self._pending
            if (
                not params
                or not attempt
                or time.time() >= attempt.expires
                or not hmac.compare_digest(attempt.session, session_key(session))
                or params.get("iss") != self.issuer
                or params.get("registration") != attempt.handle
                or ("code" in params and not _PROOF.fullmatch(params["code"]))
            ):
                raise OpenAngelError("Unrecognized registration return.")
            self._discard()
        if "code" not in params:
            return None
        _, data = send(
            self.issuer,
            _START + "/" + attempt.handle + "/exchange",
            success=201,
            body={
                "code": params["code"],
                "codeVerifier": attempt.verifier,
                "returnAddress": self.return_address,
            },
        )
        if not data or "clientId" not in data or "clientSecret" not in data:
            raise OpenAngelError("Registration failed.")
        return self.credentials(data["clientId"], data["clientSecret"])

    def recipient(
        self,
        credentials: Credentials,
        *,
        account: str,
        question: str,
        purpose: str,
        facts_path: str | Path,
        lasts_seconds: int = 2592000,
        stop_within_seconds: int = 86400,
        auto_refresh: bool = True,
    ) -> Recipient:
        if (
            not isinstance(credentials, Credentials)
            or credentials.issuer != self.issuer
            or credentials.return_address != self.return_address
        ):
            raise OpenAngelError("Credentials belong to another app or issuer.")
        return Recipient(
            credentials,
            account,
            question,
            purpose,
            facts_path,
            lasts_seconds,
            stop_within_seconds,
            auto_refresh,
        )
