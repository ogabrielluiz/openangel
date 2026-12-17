"""An experimental company agent for the request step only."""

import base64
import re
import secrets
import time
from urllib.parse import quote_plus

from openangel._wire import HANDLE, instant, send

PLAIN = "/openangel/permissions"
KEYED = "/openangel/experiments/retry-1/permissions"
PROFILES = "openangel_request_profiles"
FORM = b"grant_type=client_credentials&openangel_request_profiles=1"


def basic(client, secret):
    pair = f"{quote_plus(client)}:{quote_plus(secret)}"
    return "Basic " + base64.b64encode(pair.encode()).decode()


def profile(token):
    offered = token.get(PROFILES, ["plain-0.2"])
    if isinstance(offered, list) and all(isinstance(item, str) for item in offered):
        if "retry-1" in offered:
            return KEYED
        if "plain-0.2" in offered:
            return PLAIN
    return None


def key():
    return f"{int(time.time()) + 30}.{secrets.token_hex(16)}"


def authorize(origin, credentials):
    _, token = send(origin, "/openangel/token", authorization=credentials, body=FORM)
    if not token or not isinstance(token.get("token_type"), str) or token["token_type"].lower() != "bearer":
        return None, None
    access = token.get("access_token")
    seconds = token.get("expires_in")
    if not (isinstance(access, str) and re.fullmatch(r"[!-~]+", access) and type(seconds) is int and seconds > 0):
        return None, None
    return profile(token), "Bearer " + access


def start(origin, credentials, terms):
    path, token = authorize(origin, credentials)
    if not path:
        return "incompatible", None
    body = {"key": key(), "request": terms} if path == KEYED else terms
    renewed = retried = False
    while True:
        status, reply = send(origin, path, body=body, authorization=token, success=201)
        if status == 401 and not renewed:
            renewed = True
            fresh_path, token = authorize(origin, credentials)
            if fresh_path != path:
                return "incompatible", None
            continue
        if status == 0 and path == KEYED and not retried:
            retried = True
            continue
        if status == 201 and reply:
            handle = reply.get("request")
            until = instant(reply.get("decideBy"))
            if isinstance(handle, str) and HANDLE.fullmatch(handle) and until and until > time.time():
                return "open", reply
        return "stopped", None
