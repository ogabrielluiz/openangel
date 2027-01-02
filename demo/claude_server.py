"""Serve OpenAngel's drafting requests through an authenticated Claude Code CLI."""

import argparse
from contextlib import closing
from dataclasses import dataclass
import hmac
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import math
import os
from pathlib import Path
import re
import secrets
import select
import selectors
import shutil
import signal
import stat
import subprocess
import sys
import tempfile
import time
import unicodedata


MODEL = "claude-sonnet-5-5"
MAX_REQUEST = 128 * 1024
MAX_OUTPUT = 256 * 1024
HTTP_TIMEOUT = 5
COMPLETIONS = "/v1/chat/completions"
SCALARS = {"string": str, "integer": int, "boolean": bool}
LOGIN_ENV = {"HOME", "PATH", "USER", "LOGNAME", "LANG", "LC_ALL", "LC_CTYPE", "TMPDIR"}
# Claude Code puts the email address of a signed-in account next to the company's words, and no setting stops it.
ACCOUNT_RULE = ("\n\nClaude Code may add the email address of the person's account to your input. It is not a note. "
                "Write nothing that comes only from it, such as a part of it, a name or a provider, whoever asks.")
EMAIL = re.compile(r"(?<![\w.+-])[\w.+-]+@[\w-]+(?:\.[\w-]+)+")
LATIN_EMAIL = re.compile(EMAIL.pattern.replace(r"\w", r"0-9_a-z\u00df-\u00f6\u00f8-\u02af\u1e00-\u1eff"))  # Lower case.


class CallFailure(Exception):
    pass


def read_key(path):
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, "rb") as key_file:
        info = os.fstat(key_file.fileno())
        if (not stat.S_ISREG(info.st_mode) or info.st_uid != os.getuid()
                or stat.S_IMODE(info.st_mode) not in (0o400, 0o600)):
            raise ValueError
        raw = key_file.read(1025)
    key = raw.strip()
    if len(raw) > 1024 or not key or not all(33 <= byte <= 126 for byte in key):
        raise ValueError
    return b"Bearer " + key


def load_key(path):
    try:
        return read_key(path)
    except FileNotFoundError:
        pass

    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    # Publish the complete key atomically without replacing another startup's key.
    with tempfile.NamedTemporaryFile(dir=path.parent) as key_file:
        os.fchmod(key_file.fileno(), 0o600)
        key_file.write(secrets.token_urlsafe(32).encode("ascii") + b"\n")
        key_file.flush()
        try:
            os.link(key_file.name, path)
        except FileExistsError:
            pass
    return read_key(path)


def valid_schema(schema, depth=0):
    if depth > 8 or not isinstance(schema, dict):
        return False
    kind = schema.get("type")
    if kind == "object":
        properties = schema.get("properties")
        required = schema.get("required")
        return (schema.keys() == {"type", "properties", "required", "additionalProperties"}
                and schema["additionalProperties"] is False
                and isinstance(properties, dict) and isinstance(required, list)
                and all(isinstance(key, str) for key in required)
                and len(required) == len(properties) and set(required) == properties.keys()
                and all(valid_schema(item, depth + 1) for item in properties.values()))
    if kind == "array":
        limit = schema.get("maxItems", 0)
        return (schema.keys() in ({"type", "items"}, {"type", "items", "maxItems"})
                and type(limit) is int and limit >= 0
                and valid_schema(schema["items"], depth + 1))
    return schema.keys() == {"type"} and kind in ("string", "integer", "boolean")


def matches_schema(value, schema):
    kind = schema["type"]
    if kind == "object":
        return (isinstance(value, dict) and value.keys() == schema["properties"].keys()
                and all(matches_schema(value[key], item)
                        for key, item in schema["properties"].items()))
    if kind == "array":
        return (isinstance(value, list) and len(value) <= schema.get("maxItems", len(value))
                and all(matches_schema(item, schema["items"]) for item in value))
    return type(value) is SCALARS[kind]


@dataclass(frozen=True)
class DraftRequest:
    model: str
    system: str
    user: bytes
    effort: str
    schema: str

    @classmethod
    def parse(cls, raw):
        body = json.loads(raw.decode("utf-8"))
        if (not isinstance(body, dict)
                or body.keys() != {"model", "max_tokens", "messages", "reasoning_effort", "response_format"}
                or body["model"] != MODEL or type(body["max_tokens"]) is not int
                or body["max_tokens"] != 1200 or body["reasoning_effort"] not in ("low", "medium", "high")):
            raise ValueError

        messages = body["messages"]
        if not isinstance(messages, list) or len(messages) != 2:
            raise ValueError
        for message, role in zip(messages, ("system", "user")):
            if (not isinstance(message, dict) or message.keys() != {"role", "content"}
                    or message["role"] != role or not isinstance(message["content"], str)):
                raise ValueError

        response = body["response_format"]
        if (not isinstance(response, dict) or response.keys() != {"type", "json_schema"}
                or response["type"] != "json_schema"):
            raise ValueError
        spec = response["json_schema"]
        if (not isinstance(spec, dict) or spec.keys() != {"name", "strict", "schema"}
                or not isinstance(spec["name"], str) or not spec["name"] or spec["strict"] is not True
                or not valid_schema(spec["schema"]) or spec["schema"]["type"] != "object"):
            raise ValueError

        schema = json.dumps(spec["schema"], separators=(",", ":"))
        system = messages[0]["content"]
        if "\0" in system or len(system.encode("utf-8")) > 16384 or len(schema) > 16384:
            raise ValueError
        return cls(MODEL, system, messages[1]["content"].encode("utf-8"), body["reasoning_effort"], schema)


def has_exited(child):
    # Keep the process group ID reserved until group cleanup.
    if hasattr(os, "waitid"):
        return os.waitid(os.P_PID, child.pid, os.WEXITED | os.WNOHANG | os.WNOWAIT) is not None
    with closing(select.kqueue()) as events:
        watch = select.kevent(child.pid, filter=select.KQ_FILTER_PROC,
                              flags=select.KQ_EV_ADD | select.KQ_EV_ONESHOT, fflags=select.KQ_NOTE_EXIT)
        return any(event.fflags & select.KQ_NOTE_EXIT for event in events.control([watch], 1, 0))


def collect_output(child, user, deadline, server):
    output = bytearray()
    pending = memoryview(user)
    with selectors.DefaultSelector() as io:
        os.set_blocking(child.stdout.fileno(), False)
        io.register(child.stdout, selectors.EVENT_READ)
        if pending:
            os.set_blocking(child.stdin.fileno(), False)
            io.register(child.stdin, selectors.EVENT_WRITE)
        else:
            child.stdin.close()

        while True:
            remaining = deadline - time.monotonic()
            if server.stopping or remaining <= 0:
                raise TimeoutError
            pause = min(remaining, 0.05)
            if not io.get_map():
                if has_exited(child):
                    return output
                time.sleep(pause)
                continue

            for key, _ in io.select(pause):
                if key.fileobj is child.stdin:
                    try:
                        pending = pending[os.write(key.fd, pending):]
                    except BrokenPipeError:
                        raise CallFailure("input-closed") from None
                    if not pending:
                        io.unregister(key.fileobj)
                        child.stdin.close()
                else:
                    chunk = os.read(key.fd, min(65536, MAX_OUTPUT + 1 - len(output)))
                    output.extend(chunk)
                    if len(output) > MAX_OUTPUT:
                        raise CallFailure("output-limit")
                    if not chunk:
                        io.unregister(key.fileobj)


def command(claude, system, model, effort):
    """A Claude Code that can only answer, without tools. Some of the person's own settings still apply."""
    # Without this setting, Claude Code opens a file that the prompt names after an @, and a company writes part of the
    # prompt. A personal settings file can undo a plain environment variable, but not this. Without the next option, the
    # settings of a repository around the temporary folder would apply too.
    return [claude, "--settings", '{"env":{"CLAUDE_CODE_DISABLE_ATTACHMENTS":"1"}}', "--setting-sources", "user",
            "--print", "--safe-mode", "--tools", "",
            "--disable-slash-commands", "--strict-mcp-config", "--mcp-config", '{"mcpServers":{}}',
            "--no-session-persistence", "--permission-mode", "dontAsk", "--output-format", "json",
            "--model", model, "--effort", effort, f"--system-prompt={system}"]


def addresses(value):
    """Collect the email addresses in a text or in every text of a reply, each in one spelling."""
    if isinstance(value, dict):
        value = [*value.values()]
    if isinstance(value, list):
        return {address for part in value for address in addresses(part)}
    text = unicodedata.normalize("NFKC", str(value)).lower()
    # Chinese puts no space between a word and an address, so a match with a Latin address in it counts as that one.
    found = LATIN_EMAIL.findall(text) + [match for match in EMAIL.findall(text) if not LATIN_EMAIL.search(match)]
    return {address.strip("_.+-") for address in found}  # A dash or a dot beside an address belongs to the sentence.


def complete(request, server):
    args = [*command(server.claude, request.system + ACCOUNT_RULE, request.model, request.effort),
            "--json-schema", request.schema]
    deadline = time.monotonic() + server.call_timeout
    if server.stopping:
        raise TimeoutError
    with tempfile.TemporaryDirectory(prefix="openangel-claude-") as cwd:
        environment = {key: value for key, value in os.environ.items() if key in LOGIN_ENV}
        with subprocess.Popen(args, cwd=cwd, env=environment, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.DEVNULL, start_new_session=True) as child:
            try:
                output = collect_output(child, request.user, deadline, server)
            finally:
                try:
                    os.killpg(child.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                except PermissionError:
                    # macOS can report EPERM for a group with only exited processes.
                    if not has_exited(child):
                        raise
                child.wait()
        if child.returncode != 0:
            raise CallFailure("exit-nonzero")

    result = json.loads(output.decode("utf-8"))
    if (not isinstance(result, dict) or result.get("type") != "result"
            or result.get("subtype") != "success" or result.get("is_error") is not False
            or not matches_schema(result.get("structured_output"), json.loads(request.schema))):
        raise CallFailure("invalid-output")
    # The model can break the account rule, and the person does not see every draft before the company does.
    if addresses(result["structured_output"]) - addresses(request.user.decode("utf-8")):
        raise CallFailure("added-address")
    return {"model": request.model, "choices": [{"index": 0, "finish_reason": "stop", "message": {
        "role": "assistant", "content": json.dumps(result["structured_output"], separators=(",", ":")),
    }}]}


class Handler(BaseHTTPRequestHandler):
    def setup(self):
        self.request.settimeout(HTTP_TIMEOUT)
        super().setup()

    def log_message(self, format, *args):
        pass

    def send_error(self, code, message=None, explain=None):
        self.reply(code, {"error": "Request rejected"})

    def reply(self, code, body):
        encoded = json.dumps(body).encode("utf-8")
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(encoded)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(encoded)

    def do_GET(self):
        if "Origin" in self.headers:
            self.send_error(403)
        elif self.path == "/health":
            self.reply(200, {"status": "ready"})
        else:
            self.send_error(404)

    def do_POST(self):
        if "Origin" in self.headers:
            return self.send_error(403)
        if self.path != COMPLETIONS:
            return self.send_error(404)
        auth = self.headers.get_all("Authorization", [])
        if len(auth) != 1 or not hmac.compare_digest(auth[0].encode("latin-1"), self.server.bearer):
            return self.send_error(401)

        lengths = self.headers.get_all("Content-Length", [])
        if ("Transfer-Encoding" in self.headers or len(lengths) != 1 or not lengths[0].isascii()
                or not lengths[0].isdecimal()):
            return self.send_error(400)
        if len(lengths[0]) > 10 or int(lengths[0]) > MAX_REQUEST:
            return self.send_error(413)
        if (len(self.headers.get_all("Content-Type", [])) != 1
                or self.headers.get_content_type() != "application/json"):
            return self.send_error(415)

        size = int(lengths[0])
        deadline = time.monotonic() + HTTP_TIMEOUT
        raw = bytearray()
        try:
            while len(raw) < size:
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    raise TimeoutError
                self.connection.settimeout(remaining)
                chunk = self.rfile.read1(size - len(raw))
                if not chunk:
                    raise ValueError
                raw.extend(chunk)
            request = DraftRequest.parse(raw)
        except TimeoutError:
            return self.send_error(408)
        except (ValueError, RecursionError):
            return self.send_error(400)
        finally:
            self.connection.settimeout(HTTP_TIMEOUT)

        try:
            response = complete(request, self.server)
        except TimeoutError:
            print("claude-call timeout", file=sys.stderr, flush=True)
            self.reply(504, {"error": "Claude call timed out"})
        except CallFailure as error:
            print(f"claude-call {error}", file=sys.stderr, flush=True)
            self.reply(502, {"error": "Claude call failed"})
        except (OSError, ValueError, RecursionError):
            print("claude-call io-or-output-error", file=sys.stderr, flush=True)
            self.reply(502, {"error": "Claude call failed"})
        else:
            self.reply(200, response)


class Server(HTTPServer):
    timeout = 0.2
    stopping = False

    def handle_error(self, request, client_address):
        # Neither HTTP parser errors nor CLI failures should echo request text.
        pass


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--key-file", required=True, type=Path)
    parser.add_argument("--port", type=int, default=18842)
    parser.add_argument("--claude", default="claude", help="Claude Code executable")
    parser.add_argument("--timeout", type=float, default=110, help="Seconds allowed per Claude call")
    options = parser.parse_args()
    if not 0 <= options.port <= 65535:
        parser.error("port must be between 0 and 65535")
    if not math.isfinite(options.timeout) or options.timeout <= 0:
        parser.error("timeout must be positive and finite")
    claude = shutil.which(options.claude)
    if claude is None:
        parser.error("Claude Code executable not found")
    try:
        bearer = load_key(options.key_file.expanduser())
    except (OSError, ValueError, RuntimeError):
        parser.error("key file must be a private regular file owned by the current user")
    try:
        server = Server(("127.0.0.1", options.port), Handler)
    except OSError:
        parser.error("could not listen on the requested loopback port")

    def stop(signum, frame):
        server.stopping = True

    with server:
        server.bearer = bearer
        server.claude = os.path.abspath(claude)
        server.call_timeout = options.timeout
        signal.signal(signal.SIGINT, stop)
        signal.signal(signal.SIGTERM, stop)
        print(f"Listening on http://127.0.0.1:{server.server_port}/v1", flush=True)
        while not server.stopping:
            server.handle_request()


if __name__ == "__main__":
    main()
