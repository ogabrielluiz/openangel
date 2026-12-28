from __future__ import annotations

import base64
import http.client
import json
import re
import socket
import threading
import time
from datetime import datetime
from hashlib import sha256
from ipaddress import ip_address
from urllib.parse import parse_qsl, quote_plus, urlsplit


class OpenAngelError(Exception):
    """An invalid configuration, unusable exchange or unsafe local record."""


HANDLE = re.compile(r"[A-Za-z0-9_-]{1,128}")
TIME = re.compile(r"[0-9]{4}-[0-9]{2}-[0-9]{2}T(?:[01][0-9]|2[0-3]):[0-9]{2}:[0-9]{2}(?:\.[0-9]{1,3})?Z")
FORBIDDEN = re.compile(
    r"[\x00-\x1f\x7f-\x9f\u2028\u2029\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069\ud800-\udfff]"
)
IGNORABLE = re.compile(
    r"[\xad\u034f\u061c\u115f\u1160\u17b4\u17b5\u180b-\u180f\u200b-\u200f\u202a-\u202e"
    r"\u2060-\u206f\u3164\ufe00-\ufe0f\ufeff\uffa0\ufff0-\ufff8\U0001bca0-\U0001bca3"
    r"\U0001d173-\U0001d17a\U000e0000-\U000e0fff]"
)
MAX_BODY = 262144
MAX_VERSION = 2**53 - 1


def line(text: object, limit: int, *, request: bool = False) -> bool:
    return (
        isinstance(text, str)
        and len(text) <= limit
        and bool(text.strip())
        and not FORBIDDEN.search(text)
        and (not request or not IGNORABLE.search(text))
    )


def instant(value: object) -> float | None:
    if isinstance(value, str) and TIME.fullmatch(value):
        try:
            if value.startswith("0000"):
                # datetime begins with the year 1. The calendar repeats after 400 years, which have 146,097 days.
                return datetime.fromisoformat("0400" + value[4:]).timestamp() - 146097 * 86400
            return datetime.fromisoformat(value).timestamp()
        except (ValueError, OverflowError, OSError):
            pass
    return None


def _origin(value: str) -> str:
    if not isinstance(value, str) or not value.isascii() or re.search(r"[^\x21-\x7e]|[?#@%\\]", value):
        raise ValueError
    url = urlsplit(value)
    if url.scheme not in ("http", "https") or not url.hostname or url.port == 0:
        raise ValueError
    host = url.hostname
    try:
        ip = ip_address(host)
    except ValueError:
        if url.scheme != "https" or not re.fullmatch(r"[a-z0-9.-]+", host) or host.rsplit(".", 1)[-1].isdigit():
            raise ValueError from None
    else:
        if url.scheme == "http" and not ip.is_loopback:
            raise ValueError
        host = "[" + ip.compressed + "]" if ip.version == 6 else ip.compressed
    port = "" if url.port in (None, 443 if url.scheme == "https" else 80) else ":" + str(url.port)
    return f"{url.scheme}://{host}{port}"


def validate_addresses(issuer: str, address: str) -> None:
    try:
        origin = _origin(address)
        path = urlsplit(address).path
        if (
            _origin(issuer) != issuer
            or origin == issuer
            or address != origin + path
            or len(address) > 1024
            or (issuer.startswith("https:") and not origin.startswith("https:"))
            or not re.fullmatch(r"/[a-zA-Z0-9._~/-]+", path)
            or "//" in path
            or any(segment in (".", "..") for segment in path.split("/"))
        ):
            raise ValueError
    except ValueError:
        raise OpenAngelError("Invalid agent origin or return address.") from None


def return_query(address: str, callback: str, names: set[str]) -> dict[str, str] | None:
    if (
        not isinstance(callback, str)
        or len(callback) > 4096
        or not callback.startswith(address + "?")
        or "#" in callback
    ):
        return None
    result = {}
    try:
        for key, value in parse_qsl(callback[len(address) + 1 :], keep_blank_values=True, errors="strict"):
            if key in result or key not in names:
                return None
            result[key] = value
    except ValueError:
        return None
    return result


def _shutdown(sock: socket.socket) -> None:
    try:
        sock.shutdown(socket.SHUT_RDWR)
    except OSError:
        pass


def _invalid_constant(value: str) -> None:
    raise ValueError


def send(
    issuer: str,
    path: str,
    *,
    body: dict | bytes | None = None,
    authorization: str | None = None,
    success: int = 200,
) -> tuple[int, dict | None]:
    url = urlsplit(issuer)
    tls = url.scheme == "https"
    connection = http.client.HTTPSConnection if tls else http.client.HTTPConnection
    if not url.hostname:
        raise OpenAngelError("Invalid agent origin.")
    conn = connection(url.hostname, url.port or (443 if tls else 80), timeout=3)
    headers = {"Accept": "application/json"}
    if authorization:
        headers["Authorization"] = authorization
    data = body
    if isinstance(body, dict):
        data = json.dumps(body, ensure_ascii=False).encode()
        headers["Content-Type"] = "application/json"
    elif body is not None:
        headers["Content-Type"] = "application/x-www-form-urlencoded"
    timer = None
    try:
        conn.connect()
        timer = threading.Timer(3, _shutdown, args=(conn.sock,))
        timer.daemon = True
        timer.start()
        conn.request("GET" if data is None else "POST", path, data, headers)
        with conn.getresponse() as response:
            if response.status != success:
                return response.status, None
            payload = response.read(MAX_BODY + 1)
            if len(payload) > MAX_BODY or response.length not in (None, 0):
                return 0, None
            reply = json.loads(payload.decode("utf-8"), parse_constant=_invalid_constant)
            return response.status, reply if isinstance(reply, dict) else None
    except (OSError, http.client.HTTPException, ValueError, RecursionError, OverflowError):
        return 0, None
    finally:
        if timer:
            timer.cancel()
        conn.close()


def _form(value: str) -> str:
    return quote_plus(value, safe="*").replace("~", "%7E")


class Client:
    def __init__(self, issuer: str, client_id: str, client_secret: str):
        self.issuer = issuer
        pair = _form(client_id) + ":" + _form(client_secret)
        self._basic = "Basic " + base64.b64encode(pair.encode()).decode()
        self._token: str | None = None
        self._expires = 0.0

    def _authorize(self) -> bool:
        now = time.time()
        if self._token and now < self._expires:
            return True
        _, reply = send(
            self.issuer, "/openangel/token", body=b"grant_type=client_credentials", authorization=self._basic
        )
        if not reply:
            return False
        token, seconds, kind = reply.get("access_token"), reply.get("expires_in"), reply.get("token_type")
        if (
            not isinstance(token, str)
            or not re.fullmatch(r"[!-~]+", token)
            or not isinstance(kind, str)
            or kind.lower() != "bearer"
            or isinstance(seconds, bool)
            or not isinstance(seconds, (int, float))
            or not 0 < seconds <= MAX_VERSION
        ):
            return False
        self._token = "Bearer " + token
        self._expires = now + seconds
        return True

    def call(
        self, suffix: str = "", *, body: dict | None = None, deadline: float | None = None
    ) -> tuple[int, dict | None]:
        for _ in range(2):
            if (deadline is not None and time.time() >= deadline) or not self._authorize():
                break
            if deadline is not None and time.time() >= deadline:
                break
            result = send(
                self.issuer,
                "/openangel/permissions" + suffix,
                body=body,
                authorization=self._token,
                success=201 if body is not None else 200,
            )
            if result[0] != 401:
                return result
            self._token = None
        return 0, None


def session_key(session: str) -> bytes:
    if not isinstance(session, str) or not session.strip() or re.search(r"[\ud800-\udfff]", session):
        raise OpenAngelError("A signed-in session is required.")
    return sha256(session.encode()).digest()
