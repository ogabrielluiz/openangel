"""Check permission replies from a local OpenAngel personal agent."""

import argparse
import base64
from contextlib import closing, contextmanager
from datetime import datetime, timezone
import http.client
import json
import math
import os
from pathlib import Path
import re
import socket
import subprocess
import sys
import tempfile
import time
from urllib.parse import parse_qs, quote_plus, urlencode, urlsplit


PERMISSIONS = "/openangel/permissions"
CLIENT_ID = "personal-check"
TERMS = {
    "question": "Which activities do you enjoy on weekends?",
    "purpose": "Suggest weekend activities",
    "account": "test@example.invalid",
    "lastsSeconds": 6,
    "stopWithinSeconds": 2,
}
APPROVED = "I enjoy walking in the park."
REVISED = "I enjoy visiting museums."
UTC_TIME = re.compile(r"[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}(\.[0-9]{1,3})?Z")


class InvalidReply(Exception):
    pass


class FixtureError(Exception):
    pass


def require(condition, message):
    if not condition:
        raise InvalidReply(message)


def wire_time(value, field):
    require(isinstance(value, str) and UTC_TIME.fullmatch(value), f"expected a UTC time in {field}")
    stamp_format = "%Y-%m-%dT%H:%M:%S.%fZ" if "." in value else "%Y-%m-%dT%H:%M:%SZ"
    try:
        return datetime.strptime(value, stamp_format).replace(tzinfo=timezone.utc).timestamp()
    except ValueError:
        raise InvalidReply(f"invalid date or time in {field}") from None


def check_limit(value, field, interval, seconds, ceiling=float("inf")):
    actual = wire_time(value, field)
    fractional_digits = value.partition(".")[2].rstrip("Z")
    ticks = 10 ** len(fractional_digits)
    start, end = interval
    earliest = min(start + seconds, ceiling)
    latest = min(end + seconds, ceiling)
    require(
        math.floor(earliest * ticks) <= round(actual * ticks) <= math.floor(latest * ticks),
        f"{field} does not match the requested limit",
    )
    return actual


def check_permission(reply, status, ask_by, expected_answer=None):
    require(reply.get("status") == status, f"expected {status} permission")
    for field in ("question", "purpose"):
        require(reply.get(field) == TERMS[field], f"{status} reply changed the approved {field}")
    require("askBy" in reply, f"{status} reply omitted askBy")
    deadline = reply["askBy"]
    if deadline is not None:
        deadline = wire_time(deadline, "askBy")
    require(deadline == ask_by, f"{status} reply has the wrong askBy")
    require("answer" in reply, f"{status} reply omitted answer")
    answer = reply["answer"]
    if expected_answer is None:
        require(answer is None, f"{status} reply must have answer set to null")
        return None
    text, version = expected_answer
    require(isinstance(answer, dict), "active reply lacks the approved answer")
    require(answer.get("text") == text, "active reply lacks the approved text")
    actual_version = answer.get("version")
    require(
        type(actual_version) in (int, float) and actual_version == version,
        f"expected answer version {version}",
    )
    return answer.get("useBy")


@contextmanager
def before(deadline, step):
    message = f"missed the timing window for {step}"
    if time.time() >= deadline:
        raise FixtureError(message)
    try:
        yield
    finally:
        if time.time() >= deadline:
            raise FixtureError(message) from None


def identifier(value, field):
    require(
        isinstance(value, str) and re.fullmatch(r"[a-zA-Z0-9_-]{1,128}", value),
        f"invalid {field} identifier",
    )
    return value


class Agent:
    def __init__(self, port):
        self.port = port
        self.origin = f"http://127.0.0.1:{port}"
        self.return_address = self.origin + "/return"

    def request(self, method, path, operation, *, auth=None, data=None, status=200):
        headers = {"Authorization": auth} if auth else {}
        if isinstance(data, dict):
            headers["Content-Type"] = "application/json"
            data = json.dumps(data).encode()
        elif data is not None:
            headers["Content-Type"] = "application/x-www-form-urlencoded"
        with closing(http.client.HTTPConnection("127.0.0.1", self.port, timeout=2)) as connection:
            connection.request(method, path, body=data, headers=headers)
            response = connection.getresponse()
            require(response.status == status, f"{operation} expected HTTP {status}, got {response.status}")
            if path.startswith("/openangel/"):
                cache = response.getheader("Cache-Control", "")
                require("no-store" in {part.strip().lower() for part in cache.split(",")},
                        f"{operation} omitted Cache-Control: no-store")
                if status in (200, 201):
                    media_type = response.getheader("Content-Type", "").partition(";")[0]
                    require(media_type.strip().lower() == "application/json",
                            f"{operation} expected application/json")
            if status in (204, 401):
                return None
            body = response.read(65537)
            require(len(body) <= 65536, f"{operation} returned an oversized body")
            try:
                reply = json.loads(body)
            except (ValueError, RecursionError):
                raise InvalidReply(f"{operation} returned invalid JSON") from None
            require(isinstance(reply, dict), f"{operation} did not return a JSON object")
            return reply

    def control(self, method, path, operation, **options):
        try:
            return self.request(method, "/owner/" + path, operation, auth=self.owner, **options)
        except InvalidReply as error:
            raise FixtureError(str(error)) from None

    def register(self, client_id=CLIENT_ID, name="Personal check"):
        result = self.control(
            "POST", "clients", "register client", status=201,
            data={"clientId": client_id, "name": name, "returnAddress": self.return_address},
        )
        secret = result.get("clientSecret")
        if not isinstance(secret, str) or not secret:
            raise FixtureError("registration omitted clientSecret")
        credentials = f"{quote_plus(client_id)}:{quote_plus(secret)}".encode()
        self.basic = "Basic " + base64.b64encode(credentials).decode()
        self.get_token()

    def get_token(self):
        start = time.monotonic()
        token = self.request(
            "POST", "/openangel/token", "get token", auth=self.basic,
            data=b"grant_type=client_credentials",
        )
        access = token.get("access_token")
        require(isinstance(access, str) and access, "token response omitted access_token")
        kind = token.get("token_type")
        require(isinstance(kind, str) and kind.lower() == "bearer", "expected Bearer token_type")
        lifetime = token.get("expires_in")
        whole_seconds = type(lifetime) is int or (isinstance(lifetime, float) and lifetime.is_integer())
        require(whole_seconds and lifetime >= 0, "expected a nonnegative integer in expires_in")
        if lifetime == 0:
            raise FixtureError("zero-lifetime token cannot be used for the test")
        self.token = "Bearer " + access
        self.token_start = start
        self.token_lifetime = lifetime

    def bearer(self):
        if time.monotonic() - self.token_start >= self.token_lifetime:
            self.get_token()
        return self.token

    def ask(self, lifetime=TERMS["lastsSeconds"], *, operation="ask permission"):
        created = self.request(
            "POST", PERMISSIONS, operation, auth=self.bearer(),
            data={**TERMS, "lastsSeconds": lifetime}, status=201,
        )
        handle = identifier(created.get("request"), "request")
        decide_by = wire_time(created.get("decideBy"), "decideBy")
        return handle, decide_by

    def decide(self, pending, choice):
        handle, decide_by = pending
        data = {"decision": "doNotShare"}
        if choice != "doNotShare":
            data = {"decision": "share", "mode": choice, "text": APPROVED}
        with before(decide_by, "owner decision"):
            started = time.time()
            decision = self.control("POST", "requests/" + handle, "decide request", data=data)
            interval = started, time.time()
        target = decision.get("returnTo")
        if not isinstance(target, str):
            raise FixtureError("decision omitted returnTo")
        try:
            url = urlsplit(target)
        except ValueError:
            raise InvalidReply("invalid decision return URL") from None
        require(
            url._replace(query="").geturl() == self.return_address, "wrong decision return address",
        )
        params = parse_qs(url.query, keep_blank_values=True)
        require(params.get("iss") == [self.origin], "decision return does not have the agent's origin in iss")
        require(params.get("request") == [handle], "decision returned the wrong request")
        if choice == "doNotShare":
            require("permission" not in params, "refusal returned a permission")
            return None, interval
        ids = params.get("permission", [])
        require(len(ids) == 1, "approval did not return one permission")
        return identifier(ids[0], "permission"), interval

    def approve(self, mode, lifetime=TERMS["lastsSeconds"]):
        pending = self.ask(lifetime)
        permission, approved = self.decide(pending, mode)
        return permission, *pending, approved

    def read(self, permission, **query):
        bearer = self.bearer()
        started = time.time()
        reply = self.request(
            "GET", f"{PERMISSIONS}/{permission}?{urlencode(query)}", "read permission", auth=bearer,
        )
        return reply, (started, time.time())


def wait_past(deadline):
    time.sleep(max(0, deadline - time.time() + 0.05))
    if time.time() < deadline:
        raise FixtureError("clock moved backwards while waiting for a deadline")


def check_share_once(agent):
    lifetime = TERMS["lastsSeconds"]
    stop_period = TERMS["stopWithinSeconds"]
    permission, handle, decide_by, approved = agent.approve("shareOnce")
    with before(min(decide_by, approved[0] + lifetime - stop_period - 1), "first share-once read"):
        first, interval = agent.read(permission, request=handle)
    ask_by = check_limit(first.get("askBy"), "askBy", approved, lifetime)
    first_use = check_permission(first, "active", ask_by, (APPROVED, 1))
    first_use_by = check_limit(first_use, "useBy", interval, stop_period, ask_by)
    require(first_use_by < ask_by, "first useBy must precede askBy")

    wait_past(max(first_use_by, ask_by - stop_period))
    with before(ask_by, "read after useBy and before askBy"):
        current, _ = agent.read(permission, received=1)
    use_by = check_permission(current, "active", ask_by, (APPROVED, 1))
    require(wire_time(use_by, "useBy") == ask_by, "renewed useBy must be capped at askBy")
    print("PASS share once stays active after useBy and renews up to askBy")

    wait_past(ask_by)
    expired, _ = agent.read(permission, received=1)
    check_permission(expired, "expired", ask_by)
    print("PASS share once expires with explicit null answer and the original askBy")


def check_expired_first_read(agent):
    lifetime = 1
    permission, handle, decide_by, approved = agent.approve("shareOnce", lifetime)
    wait_past(approved[1] + lifetime)
    with before(decide_by, "first read after askBy"):
        expired, _ = agent.read(permission, request=handle)
    ask_by = check_limit(expired.get("askBy"), "askBy", approved, lifetime)
    check_permission(expired, "expired", ask_by)
    print("PASS first read after askBy and before decideBy returns expired with a null answer")


def check_keep_current(agent):
    permission, handle, decide_by, _ = agent.approve("keepCurrent")
    stop_period = TERMS["stopWithinSeconds"]
    with before(decide_by, "first keep-current read"):
        first, interval = agent.read(permission, request=handle)
    use_by = check_permission(first, "active", None, (APPROVED, 1))
    check_limit(use_by, "useBy", interval, stop_period)

    answer_path = "answers/" + permission
    agent.control("DELETE", answer_path, "set answer aside", status=204)
    cleared, _ = agent.read(permission, received=1)
    check_permission(cleared, "active", None)

    agent.control("POST", answer_path, "approve replacement", data={"text": REVISED})
    resumed, interval = agent.read(permission, received=1)
    use_by = check_permission(resumed, "active", None, (REVISED, 2))
    check_limit(use_by, "useBy", interval, stop_period)
    print("PASS keep current stays active without an answer and resumes at version 2")

    agent.control("DELETE", "permissions/" + permission, "revoke permission", status=204)
    revoked, _ = agent.read(permission, received=2)
    check_permission(revoked, "revoked", None)
    print("PASS revoked permission has explicit null answer")


def check_open_limit(agent, other, limit):
    def expect_full(operation, account=TERMS["account"]):
        agent.request("POST", PERMISSIONS, operation, auth=agent.bearer(),
                      data={**TERMS, "account": account}, status=429)

    pending = [agent.ask(operation="fill the open request limit") for _ in range(limit)]
    with before(min(end for _, end in pending), "open request limit"):
        expect_full("request at the limit")
        other.ask(operation="request from a different company")
        agent.get_token()
        expect_full("same company with another account", "another@example.invalid")
        permission, _ = agent.decide(pending[0], "keepCurrent")
        replacement = agent.ask(operation="request after approval before first read")
        with before(replacement[1], "replacement request"):
            expect_full("second request after approval")
            first, _ = agent.read(permission, request=pending[0][0])
            check_permission(first, "active", None, (APPROVED, 1))
            expect_full("request after first read")
            agent.decide(replacement, "doNotShare")
            _, end = agent.ask(operation="request after refusal")
            with before(end, "request after refusal"):
                expect_full("second request after refusal")
    print(f"PASS limit of {limit} per company, capacity restored on approval before first read and on refusal")


def wait_ready(agent, process):
    until = time.monotonic() + 5
    while time.monotonic() < until and process.poll() is None:
        try:
            agent.request("GET", PERMISSIONS + "/probe", "readiness", status=401)
            return
        except InvalidReply as error:
            raise FixtureError(str(error)) from None
        except (OSError, http.client.HTTPException):
            time.sleep(0.05)
    raise FixtureError("personal agent did not become ready")


def run(binary, directory, open_limit=None):
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        port = listener.getsockname()[1]
    data_dir = Path(directory) / "state"
    try:
        process = subprocess.Popen(
            [binary, "serve", "--listen", f"127.0.0.1:{port}", "--data-dir", data_dir],
            env={"PATH": os.environ.get("PATH", os.defpath), "OPENANGEL_TEST_ACTIONS": "1"},
            stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
    except OSError as error:
        raise FixtureError(f"could not start the personal agent ({type(error).__name__})") from None
    try:
        agent = Agent(port)
        wait_ready(agent, process)
        owner_token = (data_dir / "owner-token").read_text(encoding="utf-8").strip()
        if not owner_token:
            raise FixtureError("owner-token file is empty")
        agent.owner = "Bearer " + owner_token
        agent.register()
        check_share_once(agent)
        check_expired_first_read(agent)
        check_keep_current(agent)
        if open_limit is not None:
            other = Agent(port)
            other.owner = agent.owner
            other.return_address += "/other"
            other.register("other-company", "Other company")
            check_open_limit(agent, other, open_limit)
    finally:
        process.terminate()
        try:
            process.wait(timeout=2)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait(timeout=2)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--agent", type=Path, help="personal-agent executable (default: target/debug/openangel-agent)",
        default=Path(__file__).resolve().parents[1] / "target/debug/openangel-agent",
    )
    parser.add_argument("--open-limit", type=int, metavar="N",
                        help="also test a known limit of N open requests per company")
    args = parser.parse_args()
    if args.open_limit is not None and args.open_limit < 1:
        parser.error("--open-limit must be positive")
    try:
        with tempfile.TemporaryDirectory(prefix="openangel-personal-") as directory:
            run(args.agent.absolute(), directory, args.open_limit)
    except InvalidReply as error:
        print(f"FAIL {error}", file=sys.stderr)
        return 1
    except FixtureError as error:
        print(f"ERROR {error}", file=sys.stderr)
        return 2
    except (OSError, http.client.HTTPException, ValueError, subprocess.TimeoutExpired) as error:
        print(f"ERROR local agent fixture failed ({type(error).__name__})", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
