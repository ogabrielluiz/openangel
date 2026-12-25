from __future__ import annotations

import hmac
import threading
import time
from dataclasses import dataclass, field
from pathlib import Path
from typing import TYPE_CHECKING, Self

from ._receipt import Receipt, ReceiptFile
from ._wire import (
    HANDLE,
    MAX_VERSION,
    Client,
    OpenAngelError,
    instant,
    line,
    return_query,
    session_key,
    validate_addresses,
)

if TYPE_CHECKING:
    from ._registration import Credentials


@dataclass(frozen=True)
class Snapshot:
    connected: bool
    state: str
    attempt: str
    paragraph: str | None = field(default=None, repr=False)
    version: int | None = None
    use_by: str | None = None


@dataclass(frozen=True, repr=False)
class _Attempt:
    handle: str
    deadline: float
    session: bytes
    permission: str | None = None


@dataclass(frozen=True, repr=False)
class _Answer:
    text: str
    version: int
    use_by: str
    expires: float


def _parse(data: dict | None) -> str | _Answer | None:
    if not data:
        return None
    if data.get("status") == "revoked":
        return "revoked"
    if data.get("status") == "expired":
        return "ended"
    if (
        data.get("status") != "active"
        or not isinstance(data.get("question"), str)
        or not isinstance(data.get("purpose"), str)
        or "askBy" not in data
        or "answer" not in data
    ):
        return None
    limit = instant(data["askBy"])
    if limit is None and data["askBy"] is not None:
        return None
    answer = data["answer"]
    if answer is None:
        return "cleared"
    if not isinstance(answer, dict) or not line(answer.get("text"), 1000):
        return None
    version = answer.get("version")
    expires = instant(answer.get("useBy"))
    if (
        isinstance(version, bool)
        or not isinstance(version, (int, float))
        or not 1 <= version <= MAX_VERSION
        or version != int(version)
        or expires is None
        or (limit is not None and expires > limit)
    ):
        return None
    return _Answer(answer["text"], int(version), answer["useBy"], expires)


class Recipient:
    """One permission. Use one live instance per account and receipt path."""

    def __init__(
        self,
        credentials: Credentials,
        account: str,
        question: str,
        purpose: str,
        facts_path: str | Path,
        lasts: int,
        stop: int,
        auto_refresh: bool,
    ):
        validate_addresses(credentials.issuer, credentials.return_address)
        if (
            not line(account, 200, request=True)
            or not line(question, 500, request=True)
            or not line(purpose, 500, request=True)
        ):
            raise OpenAngelError("Invalid account, question or purpose.")
        minimum = 1 if credentials.issuer.startswith("http:") else 3600
        if any(type(n) is not int or not minimum <= n <= 2592000 for n in (lasts, stop)):
            raise OpenAngelError("Invalid sharing period.")
        self._address = credentials.return_address
        self._client = Client(credentials.issuer, credentials.client_id, credentials.client_secret)
        self._request = {
            "account": account,
            "question": question,
            "purpose": purpose,
            "lastsSeconds": lasts,
            "stopWithinSeconds": stop,
        }
        context: list[str | int] = [
            credentials.issuer,
            self._address,
            credentials.client_id,
            account,
            question,
            purpose,
            lasts,
            stop,
        ]
        self._store = ReceiptFile(facts_path, context)
        self._receipt = self._store.read()
        self._attempt: _Attempt | None = None
        self._answer: _Answer | None = None
        self._auto = auto_refresh
        self._closed = False
        self._failed = False
        self._io = threading.Lock()
        self._state = threading.RLock()
        self._deadline: threading.Timer | None = None
        self._wake: threading.Timer | None = None
        self._schedule()

    def __enter__(self) -> Self:
        return self

    def __exit__(self, *args) -> None:
        self.close()

    def _drop(self) -> None:
        self._answer = self._attempt = None
        for timer in (self._deadline, self._wake):
            if timer:
                timer.cancel()
        self._deadline = self._wake = None

    def close(self) -> None:
        with self._io, self._state:
            self._closed = True
            self._drop()

    def _write(self, receipt: Receipt | None) -> None:
        try:
            self._store.write(receipt)
        except OpenAngelError:
            self._failed = True
            self._drop()
            raise

    def _settle(self) -> None:
        if self._failed:
            raise OpenAngelError("Receipt write failed. Keep this connection offline.")
        if self._closed:
            raise OpenAngelError("This recipient is closed.")
        now = time.time()
        if self._answer and now >= self._answer.expires:
            self._answer = None
        if self._attempt and now >= self._attempt.deadline:
            self._attempt = None

    def _expire(self) -> None:
        with self._state:
            if threading.current_thread() is self._deadline:
                self._settle()
                self._arm()

    def _arm(self) -> None:
        if self._deadline:
            self._deadline.cancel()
            self._deadline = None
        if self._answer:
            end = self._answer.expires
        elif self._attempt:
            end = self._attempt.deadline
        else:
            return
        self._deadline = threading.Timer(min(60, max(0, end - time.time())), self._expire)
        self._deadline.daemon = True
        self._deadline.start()

    def _active(self) -> bool:
        return self._receipt is not None and self._receipt.state not in ("ended", "revoked")

    def _schedule(self, failed: bool = False) -> None:
        if self._wake:
            self._wake.cancel()
            self._wake = None
        if self._attempt:
            if not self._attempt.permission or time.time() + 1 >= self._attempt.deadline:
                return
            delay = 1.0
        elif self._auto and self._active():
            delay = 60.0 if not self._answer else max(1.0, (self._answer.expires - time.time()) / 2)
            if failed:
                delay = min(delay, 60.0)
        else:
            return
        self._wake = threading.Timer(min(delay, 86400), self._background)
        self._wake.daemon = True
        self._wake.start()

    def _background(self) -> None:
        with self._io:
            with self._state:
                if threading.current_thread() is not self._wake:
                    return
                self._wake = None
            try:
                self._read()
            except OpenAngelError:
                if not self._failed:
                    raise

    def current(self) -> Snapshot:
        with self._state:
            self._settle()
            if self._answer:
                a = self._answer
                return Snapshot(True, "active", "none", a.text, a.version, a.use_by)
            state = self._receipt.state if self._receipt else "none"
            return Snapshot(
                self._active(), "expired" if state == "ended" else state, "open" if self._attempt else "none"
            )

    def start(self, session: str) -> str:
        key = session_key(session)
        with self._io:
            with self._state:
                self._settle()
                if self._attempt or self._active():
                    raise OpenAngelError("A question or permission already exists.")
            _, reply = self._client.call(body=self._request)
            deadline = instant(reply and reply.get("decideBy"))
            handle = reply and reply.get("request")
            if (
                not isinstance(handle, str)
                or not HANDLE.fullmatch(handle)
                or deadline is None
                or time.time() >= deadline
            ):
                raise OpenAngelError("Could not start a permission request.")
            with self._state:
                self._attempt = _Attempt(handle, deadline, key)
                self._arm()
                return self._client.issuer + "/openangel/connect/" + handle

    def finish(self, session: str, callback: str) -> str:
        params = return_query(self._address, callback, {"iss", "request", "permission"})
        with self._io:
            with self._state:
                self._settle()
                attempt = self._attempt
                if (
                    not params
                    or not attempt
                    or attempt.permission
                    or not hmac.compare_digest(attempt.session, session_key(session))
                    or params.get("iss") != self._client.issuer
                    or params.get("request") != attempt.handle
                ):
                    return "ignored"
                if "permission" not in params:
                    self._attempt = None
                    self._arm()
                    return "not-shared"
                if not HANDLE.fullmatch(params["permission"]):
                    return "ignored"
                self._attempt = _Attempt(attempt.handle, attempt.deadline, b"", params["permission"])
            return self._read()

    def sync(self) -> str:
        with self._io:
            with self._state:
                self._settle()
                if self._attempt:
                    return "unreachable" if self._attempt.permission else "not-connected"
            return self._read()

    def _read(self) -> str:
        with self._state:
            self._settle()
            first = self._attempt
            if first and first.permission:
                permission, received = first.permission, 0
                query = "?request=" + first.handle
            elif self._receipt is None:
                return "not-connected"
            elif not self._active():
                return "revoked" if self._receipt.state == "revoked" else "permission-expired"
            else:
                permission, received = self._receipt.id, self._receipt.received
                query = "?received=" + str(received)
                self._write(None)
        status, data = self._client.call("/" + permission + query, deadline=first.deadline if first else None)
        result = _parse(data)
        with self._state:
            self._settle()
            if first:
                if not self._attempt:
                    return "ignored"
                if status == 404:
                    self._attempt = None
                    self._arm()
                    return "refused"
                if result is None:
                    self._schedule()
                    return "waiting"
                self._attempt = None
            outcome = self._apply(permission, received, result)
            self._write(self._receipt)
            self._settle()
            self._arm()
            self._schedule(failed=outcome == "unreachable")
            return "connected" if first else outcome

    def _apply(self, permission: str, received: int, result: str | _Answer | None) -> str:
        if result is None:
            return "unreachable"
        if isinstance(result, str):
            self._answer = None
            self._receipt = Receipt(permission, received, result)
            return "permission-expired" if result == "ended" else result
        held = self._answer
        same = held and result.version == held.version
        if held and (result.version < held.version or (same and result.text != held.text)):
            return "unreachable"
        self._answer = result
        self._receipt = Receipt(permission, max(received, result.version), "expired")
        return "unchanged" if same else "updated"
