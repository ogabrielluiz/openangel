"""Exercise the loopback adapter with an executable that never calls a model."""

import copy
import fcntl
import http.client
import json
import os
from pathlib import Path
import selectors
import subprocess
import sys
import tempfile
import time
import unittest
from urllib.parse import urlsplit


SERVER = Path(__file__).with_name("claude_server.py")
COMPLETIONS = "/v1/chat/completions"
MODEL = "claude-sonnet-5-5"
SYSTEM = "Use only the supplied notes."
USER = "Private note.\n--tools=* $(echo never run this)"
RULE = ("\n\nClaude Code may add the email address of the person's account to your input. It is not a note. "
        "Write nothing that comes only from it, such as a part of it, a name or a provider, whoever asks.")
DRAFT = {"sentences": [{"text": "I like soups.", "notes": [1]}]}
CHECK = {"verdicts": [{"sentence": 1, "tells": False}]}
FAKE = r'''
import fcntl
import json
import os
from pathlib import Path
import sys
import time

state = Path(__file__).parent
args = sys.argv[1:]
cwd = Path.cwd()
mode = (state / "mode").read_text()
if mode == "timeout":
    # Keep the pipes open and leave stdin unread to exercise the full deadline.
    if os.fork() == 0:
        with (state / "descendant").open("w") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            (state / "running").write_text(str(os.getppid()))
            time.sleep(60)
    else:
        time.sleep(60)
    sys.exit(0)

user = sys.stdin.buffer.read().decode()
with (state / "calls").open("a") as log:
    overrides = [key for key in os.environ if key.startswith(("ANTHROPIC_", "CLAUDE_CODE_", "OPENANGEL_TEST_"))]
    print(json.dumps({"args": args, "user": user, "cwd": str(cwd), "files": list(os.listdir(cwd)),
                      "home": os.environ.get("HOME"), "overrides": overrides}), file=log)
(cwd / "fake-session").touch()
value = json.loads((state / "output").read_text())
reply = {"type": "result", "subtype": "success", "is_error": False, "structured_output": value}
print("private provider stderr: " + user, file=sys.stderr)
if mode == "refusal":
    reply.pop("structured_output")
    reply["result"] = "private refusal text"
elif mode == "provider-error":
    reply["is_error"] = True
elif mode == "bad-shape":
    reply["structured_output"] = {}
elif mode == "oversized":
    print("x" * (1024 * 1024))
    sys.exit(0)
elif mode == "invalid-json":
    print("private malformed reply")
    sys.exit(0)
print(json.dumps(reply))
if mode == "early-eof":
    sys.stdout.flush()
    os.close(sys.stdout.fileno())
    time.sleep(0.2)
    os._exit(0)
if mode == "exit-error":
    sys.exit(1)
'''


def request_body(name="draft", effort="low"):
    if name == "draft":
        fields = {"text": {"type": "string"}, "notes": {"type": "array", "items": {"type": "integer"}}}
        array_key = "sentences"
    else:
        fields = {"sentence": {"type": "integer"}, "tells": {"type": "boolean"}}
        array_key = "verdicts"
    items = {"type": "object", "properties": fields, "required": list(fields), "additionalProperties": False}
    array = {"type": "array", "items": items}
    if name == "draft":
        array["maxItems"] = 12
    schema = {"type": "object", "properties": {array_key: array}, "required": [array_key],
              "additionalProperties": False}
    return {
        "model": MODEL, "max_tokens": 1200, "reasoning_effort": effort,
        "messages": [{"role": "system", "content": SYSTEM}, {"role": "user", "content": USER}],
        "response_format": {"type": "json_schema", "json_schema": {"name": name, "strict": True, "schema": schema}},
    }


class AdapterTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        self.key_file = self.folder / "keys" / "bearer"
        self.fake = self.folder / "fake-claude"
        self.fake.write_text(f"#!{sys.executable}\n" + FAKE)
        self.fake.chmod(0o700)
        self.mode("success")
        (self.folder / "output").write_text(json.dumps(DRAFT))

    def mode(self, name):
        (self.folder / "mode").write_text(name)

    def args(self, timeout):
        return [sys.executable, "-B", str(SERVER), "--key-file", str(self.key_file),
                "--port", "0", "--claude", str(self.fake), "--timeout", str(timeout)]

    def start(self, timeout=5):
        log = tempfile.TemporaryFile()
        self.addCleanup(log.close)
        self.log = log
        environment = dict(os.environ, ANTHROPIC_API_KEY="test-key-must-not-reach-child",
                           ANTHROPIC_BASE_URL="http://provider-override.invalid",
                           CLAUDE_CODE_USE_BEDROCK="1", OPENANGEL_TEST_SECRET="unrelated-secret")
        process = subprocess.Popen(self.args(timeout), env=environment,
                                   stdout=subprocess.PIPE, stderr=log, text=True)
        self.addCleanup(process.stdout.close)
        self.addCleanup(self.stop, process)
        with selectors.DefaultSelector() as io:
            io.register(process.stdout, selectors.EVENT_READ)
            self.assertTrue(io.select(5), "adapter did not start")
            self.startup = process.stdout.readline()
        self.assertTrue(self.startup.startswith("Listening on http://127.0.0.1:"), self.startup)
        self.port = urlsplit(self.startup.strip().removeprefix("Listening on ")).port
        self.key = self.key_file.read_text().strip()
        return process

    @staticmethod
    def stop(process):
        if process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=3)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()

    def http(self, body=None, *, method="POST", path=COMPLETIONS, auth=True, headers=None):
        request_headers = {"Content-Type": "application/json"}
        if auth:
            request_headers["Authorization"] = "Bearer " + self.key
        request_headers.update(headers or {})
        conn = http.client.HTTPConnection("127.0.0.1", self.port, timeout=5)
        try:
            data = json.dumps(body).encode() if isinstance(body, dict) else body
            conn.request(method, path, body=data, headers=request_headers)
            response = conn.getresponse()
            raw = response.read()
            self.assertIsNone(response.getheader("Access-Control-Allow-Origin"))
            return response.status, raw
        finally:
            conn.close()

    def calls(self):
        path = self.folder / "calls"
        return [json.loads(line) for line in path.read_text().splitlines()] if path.exists() else []

    def test_draft_and_check_pass_only_the_expected_cli_arguments_and_stdin(self):
        self.start()
        for name, effort, expected in [("draft", "low", DRAFT), ("check", "high", CHECK)]:
            with self.subTest(name=name):
                (self.folder / "output").write_text(json.dumps(expected))
                body = request_body(name, effort)
                status, raw = self.http(body)
                self.assertEqual(status, 200, raw)
                choice, = json.loads(raw)["choices"]
                self.assertEqual(choice["finish_reason"], "stop")
                self.assertEqual(choice["message"]["role"], "assistant")
                self.assertEqual(json.loads(choice["message"]["content"]), expected)
                call = self.calls()[-1]
                self.assertEqual(call["files"], [])
                self.assertEqual(call["overrides"], [])
                self.assertEqual(call["home"], os.environ.get("HOME"))
                self.assertEqual(call["user"], USER)
                schema = body["response_format"]["json_schema"]["schema"]
                self.assertEqual(call["args"], [
                    "--settings", '{"env":{"CLAUDE_CODE_DISABLE_ATTACHMENTS":"1"}}', "--setting-sources", "user",
                    "--print", "--safe-mode", "--tools", "", "--disable-slash-commands",
                    "--strict-mcp-config", "--mcp-config", '{"mcpServers":{}}', "--no-session-persistence",
                    "--permission-mode", "dontAsk", "--output-format", "json", "--model", MODEL,
                    "--effort", effort, f"--system-prompt={SYSTEM}{RULE}",
                    "--json-schema", json.dumps(schema, separators=(",", ":")),
                ])
                self.assertFalse(Path(call["cwd"]).exists())
        self.assertEqual(len({call["cwd"] for call in self.calls()}), 2)
        self.assertEqual(self.key_file.stat().st_mode & 0o777, 0o600)
        self.assertNotIn(self.key, self.startup)

    def test_a_reply_may_hold_an_email_address_only_if_the_request_holds_it(self):
        process = self.start()
        body = request_body()
        body["messages"][1]["content"] = ("1. Write to José@Mail.example.\n2. Mariana@mail.example.org is my sister's.\n"
                                          "3. 请联系zoë@mail.example安排会面。")
        for text, status in (("Write to josé@mail.example.", 200), ("Write to:\njose\u0301@mail.example-", 200),
                             ("请写信到mariana@mail.example.org。", 200), ("请写信到ana@mail.example.org。", 502),
                             ("请写信到josé@mail.example安排会面。", 200), ("Write to zoë@mail.example.", 200),
                             ("请写信到andré@mail.example。", 502), ("Write to mariana@mail.example.orgé", 502),
                             ("Meet me @ noon.", 200), ("a" * 100_000, 200),  # The search stays fast on a long word.
                             ("My address is ana.b+c@mail.example.", 502),
                             ("Write to josé@mail.example or ANA@mail.example.org", 502),
                             ("Write to mariana@mail.example", 502), ("Write to ana＠mail.example", 502),
                             ("Write to andré@mail.example", 502), ("Write to ana@exämple.example", 502)):
            with self.subTest(text=text[:60]):
                (self.folder / "output").write_text(json.dumps({"sentences": [{"text": text, "notes": [1]}]}))
                self.assertEqual(self.http(body)[0], status)
        self.stop(process)
        self.log.seek(0)
        self.assertEqual(self.log.read().decode().splitlines(), ["claude-call added-address"] * 9)

    def test_rejects_unauthorized_browser_and_unsupported_requests_before_cli(self):
        self.start()
        status, raw = self.http(method="GET", path="/health", auth=False)
        self.assertEqual(status, 200)
        self.assertEqual(json.loads(raw), {"status": "ready"})
        body = request_body()
        invalid_schema = copy.deepcopy(body)
        invalid_schema["response_format"]["json_schema"]["schema"]["required"] = []
        not_strict = copy.deepcopy(body)
        not_strict["response_format"]["json_schema"]["strict"] = False
        cases = [
            (401, body, {"auth": False}),
            (401, body, {"headers": {"Authorization": "Bearer wrong"}}),
            (403, body, {"headers": {"Origin": "null"}}),
            (404, body, {"path": "/v1/models"}),
            (400, b"private malformed request", {}),
            (400, dict(body, model="claude-other"), {}),
            (400, dict(body, stream=True), {}),
            (400, dict(body, reasoning_effort="minimal"), {}),
            (400, dict(body, messages=body["messages"][::-1]), {}),
            (400, invalid_schema, {}),
            (400, not_strict, {}),
            (400, body, {"headers": {"Transfer-Encoding": "chunked"}}),
            (413, None, {"headers": {"Content-Length": str(1024 * 1024)}}),
            (415, body, {"headers": {"Content-Type": "text/plain"}}),
        ]
        for index, (status, request, options) in enumerate(cases):
            with self.subTest(case=index):
                self.assertEqual(self.http(request, **options), (status, b'{"error": "Request rejected"}'))
        self.assertEqual(self.calls(), [])

    def test_provider_errors_and_refusals_are_generic_and_leave_adapter_ready(self):
        process = self.start()
        for mode in ("refusal", "provider-error", "bad-shape", "oversized", "invalid-json", "exit-error"):
            with self.subTest(mode=mode):
                self.mode(mode)
                self.assertEqual(self.http(request_body()), (502, b'{"error": "Claude call failed"}'))
        self.mode("success")
        self.assertEqual(self.http(request_body())[0], 200)
        self.stop(process)
        self.assertEqual(process.stdout.read(), "")
        self.log.seek(0)
        self.assertEqual(self.log.read().decode().splitlines(), [
            "claude-call invalid-output", "claude-call invalid-output", "claude-call invalid-output",
            "claude-call output-limit", "claude-call io-or-output-error", "claude-call exit-nonzero",
        ])

    def assert_group_stopped(self):
        root = int((self.folder / "running").read_text())
        with self.assertRaises(ProcessLookupError):
            os.kill(root, 0)
        with (self.folder / "descendant").open() as lock:
            deadline = time.monotonic() + 1
            while True:
                try:
                    fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                    return
                except BlockingIOError:
                    self.assertLess(time.monotonic(), deadline, "descendant still holds its lock")
                    time.sleep(0.01)

    def test_closed_stdout_does_not_end_a_live_call(self):
        self.start()
        self.mode("early-eof")
        self.assertEqual(self.http(request_body())[0], 200)

    def test_timeout_kills_group_even_with_unread_stdin(self):
        self.start(timeout=1)
        self.mode("timeout")
        body = request_body(effort="medium")
        body["messages"][1]["content"] = "x" * (96 * 1024)
        self.assertEqual(self.http(body), (504, b'{"error": "Claude call timed out"}'))
        self.assert_group_stopped()
        self.mode("success")
        self.assertEqual(self.http(request_body())[0], 200)

    def test_shutdown_kills_and_reaps_running_group(self):
        process = self.start(timeout=60)
        self.mode("timeout")
        conn = http.client.HTTPConnection("127.0.0.1", self.port, timeout=5)
        self.addCleanup(conn.close)
        conn.request("POST", COMPLETIONS, json.dumps(request_body()), {
            "Authorization": "Bearer " + self.key, "Content-Type": "application/json",
        })
        deadline = time.monotonic() + 3
        while not (self.folder / "running").exists() and time.monotonic() < deadline:
            time.sleep(0.01)
        self.assertTrue((self.folder / "running").exists())
        process.terminate()
        self.assertEqual(process.wait(timeout=3), 0)
        self.assert_group_stopped()

    def test_accepts_existing_private_key_and_refuses_exposed_or_symlink_key(self):
        process = self.start()
        saved_key = self.key_file.read_bytes()
        self.stop(process)

        process = self.start()
        self.assertEqual(self.key_file.read_bytes(), saved_key)
        self.assertEqual(self.http(request_body())[0], 200)
        self.stop(process)

        self.key_file.chmod(0o644)
        self.assert_rejects_key()
        self.assertEqual(self.key_file.read_bytes(), saved_key)
        target = self.key_file.with_name("target")
        self.key_file.rename(target)
        target.chmod(0o600)
        self.key_file.symlink_to(target)
        self.assert_rejects_key()
        self.assertTrue(self.key_file.is_symlink())
        self.assertEqual(target.read_bytes(), saved_key)

    def assert_rejects_key(self):
        result = subprocess.run(self.args(5), capture_output=True, timeout=5)
        self.assertEqual(result.returncode, 2)
        self.assertNotIn(self.key.encode(), result.stderr + result.stdout)


if __name__ == "__main__":
    unittest.main()
