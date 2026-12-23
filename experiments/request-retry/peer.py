"""An experimental company agent for the request step only."""

import base64
import re
import secrets
import time
from contextlib import suppress
from dataclasses import dataclass, field

from openangel._wire import HANDLE, _form, instant, send
from pending import claim

PLAIN = "/openangel/permissions"
KEYED = "/openangel/experiments/retry-2/permissions"
PROFILES = "openangel_request_profiles"
PREFIX = "openangel_retry_prefix"
FORM = b"grant_type=client_credentials&openangel_request_profiles=1"


@dataclass(frozen=True)
class Grant:
    path: str
    token: str = field(repr=False)
    prefix: str | None = None


def basic(client, secret):
    pair = f"{_form(client)}:{_form(secret)}"
    return "Basic " + base64.b64encode(pair.encode()).decode()


def profile(token):
    offered = token.get(PROFILES, ["plain-0.2"])
    if isinstance(offered, list) and all(isinstance(item, str) for item in offered):
        if "retry-2" in offered:
            return KEYED
        if "plain-0.2" in offered:
            return PLAIN
    return None


def key(prefix):
    return f"{prefix}.{secrets.token_hex(16)}"


def authorize(origin, credentials):
    _, token = send(origin, "/openangel/token", authorization=credentials, body=FORM)
    if not token or not isinstance(token.get("token_type"), str) or token["token_type"].lower() != "bearer":
        return None
    access = token.get("access_token")
    seconds = token.get("expires_in")
    whole = type(seconds) is int or (isinstance(seconds, float) and seconds.is_integer())
    if not whole or seconds <= 0 or not isinstance(access, str) or not re.fullmatch(r"[!-~]+", access):
        return None
    path = profile(token)
    if path == KEYED:
        prefix = token.get(PREFIX)
        if isinstance(prefix, str) and re.fullmatch("[0-9]{10}", prefix):
            return Grant(KEYED, "Bearer " + access, prefix)
    if path == PLAIN:
        return Grant(PLAIN, "Bearer " + access)
    return None


def start(origin, credentials, terms, *, action=None, session=None, resume=False):
    terms = terms.copy()
    if action is None and session is None and not resume:
        return _submit(origin, credentials, terms)
    if action is None or not isinstance(session, str) or not session.strip():
        return "stopped", None
    try:
        with claim(action, session, origin, credentials, terms, resume) as pending:
            if resume:
                saved = pending.recover()
                if not saved:
                    return "stopped", None
                return _submit(origin, credentials, terms, saved=saved)
            try:
                return _submit(origin, credentials, terms, pending=pending)
            finally:
                # A record left behind can only send this request again, so a failed cleanup keeps the result.
                with suppress(OSError):
                    pending.spend()
    except OSError:
        return "stopped", None


def _submit(origin, credentials, terms, *, pending=None, saved=None):
    grant = authorize(origin, credentials)
    if not grant or (saved and grant.path != KEYED):
        return "incompatible", None
    retried = saved is not None
    renewed = False
    body = terms
    if grant.path == KEYED:
        retry_key, renewed = saved or (key(grant.prefix), False)
        body = {"key": retry_key, "request": terms}
        if pending:
            pending.remember(retry_key, renewed)
    while True:
        status, reply = send(origin, grant.path, body=body, authorization=grant.token, success=201)
        if status == 401 and not renewed:
            renewed = True
            if pending and grant.path == KEYED and not retried:
                pending.remember(retry_key, renewed)
            fresh = authorize(origin, credentials)
            if not fresh or fresh.path != grant.path:
                return "incompatible", None
            grant = fresh
            continue
        if status == 0 and grant.path == KEYED and not retried:
            if pending:
                pending.spend()
            retried = True
            continue
        if status == 201 and reply:
            handle = reply.get("request")
            until = instant(reply.get("decideBy"))
            if isinstance(handle, str) and HANDLE.fullmatch(handle) and until and until > time.time():
                return "open", reply
        return "stopped", None
