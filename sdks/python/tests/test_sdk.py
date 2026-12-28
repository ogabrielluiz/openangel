import base64
import json
import threading
import time
import unittest
from concurrent.futures import ThreadPoolExecutor
from datetime import UTC, datetime
from hashlib import sha256
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from tempfile import TemporaryDirectory
from urllib.parse import urlencode

from openangel import OpenAngel, OpenAngelError
from openangel._wire import instant

SESSION = "one-signed-in-browser"
CALLBACK = "https://reports.example/agent/return"
QUESTION = "What do you like for lunch?"
PURPOSE = "Suggest meals"
TOKEN = (200, {"access_token": "example-token", "token_type": "Bearer", "expires_in": 60})


def when(seconds):
    t = datetime.fromtimestamp(time.time() + seconds, UTC)
    return t.isoformat(timespec="milliseconds").replace("+00:00", "Z")


def active(version, text, seconds=60):
    answer = None if text is None else {"text": text, "version": version, "useBy": when(seconds)}
    return 200, {"status": "active", "question": QUESTION, "purpose": PURPOSE, "askBy": None, "answer": answer}


class Peer(BaseHTTPRequestHandler):
    def do_GET(self):
        payload = self.rfile.read(int(self.headers.get("content-length", 0)))
        self.server.calls.append((self.path, self.headers.get("Authorization"), payload))
        item = self.server.replies.pop(0) if self.server.replies else (500, {})
        status, data = item() if callable(item) else item
        self.send_response(status)
        self.send_header("Location", "/secret-trap")
        self.send_header("Content-Type", "text/plain")
        self.end_headers()
        self.wfile.write(json.dumps(data).encode())

    do_POST = do_GET

    def log_message(self, *args):
        pass


class Times(unittest.TestCase):
    def test_year_zero(self):
        self.assertEqual(instant("0000-01-01T00:00:00Z"), -62167219200)
        self.assertEqual(instant("0000-02-29T00:00:00.5Z"), -62162121599.5)
        self.assertEqual(instant("0000-12-31T23:59:59Z"), -62135596801)
        self.assertIsNone(instant("0000-02-30T00:00:00Z"))

    def test_hour_24(self):
        for time in ["2026-12-02T24:00:00Z", "2026-12-02T24:00:00.0Z", "0000-12-02T24:00:00Z"]:
            self.assertIsNone(instant(time))
        self.assertEqual(instant("2026-12-03T00:00:00Z"), 1796256000)


class SDK(unittest.TestCase):
    def setUp(self):
        self.facts = Path(self.enterContext(TemporaryDirectory())) / "facts"
        http = ThreadingHTTPServer(("127.0.0.1", 0), Peer)
        self.calls = http.calls = []
        self.replies = http.replies = []
        threading.Thread(target=http.serve_forever, args=(0.02,), daemon=True).start()
        self.addCleanup(http.server_close)
        self.addCleanup(http.shutdown)
        self.issuer = "http://127.0.0.1:" + str(http.server_port)
        self.app = OpenAngel(self.issuer, CALLBACK)
        members = {"iss": self.issuer, "request": "request1", "permission": "p1"}
        self.approval = CALLBACK + "?" + urlencode(members)
        self.metadata = {
            "issuer": self.issuer,
            "version": "0.2",
            "tokenEndpoint": self.issuer + "/openangel/token",
            "permissionsEndpoint": self.issuer + "/openangel/permissions",
            "connectEndpoint": self.issuer + "/openangel/connect/",
            "registration": {
                "profile": "owner-approval-v1",
                "endpoint": self.issuer + "/openangel/registrations",
                "approvalEndpoint": self.issuer + "/openangel/register/",
                "challengeMethod": "S256",
            },
        }

    def open(self, **extra):
        opts = {
            "account": "signed-in",
            "facts_path": self.facts,
            "purpose": PURPOSE,
            "question": QUESTION,
            "auto_refresh": False,
        }
        recipient = self.app.recipient(self.app.credentials("reports", "a b:c+%"), **(opts | extra))
        self.addCleanup(recipient.close)
        return recipient

    def begin(self, first, **options):
        self.replies.extend(
            [TOKEN, (401, {}), TOKEN, (201, {"request": "request1", "decideBy": when(30)}), first]
        )
        app = self.open(**options)
        self.assertEqual(app.start(SESSION), self.issuer + "/openangel/connect/request1")
        self.assertEqual(self.calls[0][1], "Basic " + base64.b64encode(b"reports:a+b%3Ac%2B%25").decode())
        self.assertEqual(app.finish("other", self.approval), "ignored")
        self.assertEqual(app.finish(SESSION, self.approval + "&permission=x"), "ignored")
        return app

    def test_addresses(self):
        for bad in [
            "http://localhost",
            "https://me.example/",
            "https://me.example?",
            "https://u@me.example",
            "http://127.1",
            "http://untrusted.example",
            "file:///tmp",
            "https://me.example#",
        ]:
            with self.assertRaises(OpenAngelError):
                OpenAngel(bad, CALLBACK)
        for bad in [
            "https://me.example/back",
            "https://user@reports.example/a",
            "http://127.0.0.1/back",
            CALLBACK + "#",
            CALLBACK + "?",
            CALLBACK + "/..",
            CALLBACK + "//x",
            CALLBACK + "%23",
        ]:
            with self.assertRaises(OpenAngelError):
                OpenAngel("https://me.example", bad)

    def test_discovery(self):
        self.replies.append((302, {}))
        with self.assertRaises(OpenAngelError):
            self.app.start_registration(SESSION)
        for key in ["issuer", "tokenEndpoint", "registration"]:
            self.replies.append((200, self.metadata | {key: "https://other.example"}))
            with self.assertRaises(OpenAngelError):
                self.app.start_registration(SESSION)
        self.replies.append((200, self.metadata | {"registration": None}))
        self.assertFalse(self.app.discover().can_register)
        self.assertEqual([path for path, _, _ in self.calls], ["/openangel/discovery"] * 5)
        self.assertTrue(all(not auth for _, auth, _ in self.calls))

    def test_registration(self):
        handle = "A" * 43
        self.replies.extend(
            [
                (200, self.metadata),
                (201, {"registration": handle, "decideBy": when(60)}),
                (201, {"clientId": "cid", "clientSecret": "secret-for-tests"}),
            ]
        )
        self.assertEqual(self.app.start_registration(SESSION), self.issuer + "/openangel/register/" + handle)
        target = CALLBACK + "?" + urlencode({"registration": handle, "code": "B" * 43, "iss": self.issuer})
        for bad in [
            target + "&iss=x",
            target + "#",
            target.replace("reports.", "alien."),
            target.replace("127.0.0.1", "127.0.0.2"),
            target + "&permission=p1",
            target + "&code=x",
        ]:
            with self.assertRaises(OpenAngelError):
                self.app.finish_registration(SESSION, bad)
        with self.assertRaises(OpenAngelError):
            self.app.finish_registration("other", target)
        self.assertEqual(len(self.calls), 2)
        credentials = self.app.finish_registration(SESSION, target)
        self.assertEqual(credentials.client_id, "cid")
        self.assertEqual(credentials.client_secret, "secret-for-tests")
        self.assertNotIn("secret-for-tests", repr(credentials))
        proof = json.loads(self.calls[-1][2])
        self.assertEqual(proof["returnAddress"], CALLBACK)
        digest = sha256(proof["codeVerifier"].encode()).digest()
        self.assertEqual(
            base64.urlsafe_b64encode(digest).decode().rstrip("="), json.loads(self.calls[1][2])["codeChallenge"]
        )
        with self.assertRaises(OpenAngelError):
            self.app.finish_registration(SESSION, target)
        self.assertEqual(len(self.calls), 3)

    def test_a_return_names_the_agent_that_was_asked(self):
        app = self.begin(active(1, "first answer"))
        named = urlencode({"iss": self.issuer})
        others = ["", "iss=&", "iss=https%3A%2F%2Fanother-agent.example&", f"{named}%2F&", f"{named}&{named}&"]
        for other in others:
            with self.subTest(other):
                self.assertEqual(app.finish(SESSION, self.approval.replace(f"{named}&", other)), "ignored")
        self.assertEqual(len(self.calls), 4)
        self.assertEqual(app.finish(SESSION, self.approval), "connected")

    def test_receipt_and_restart(self):
        app = self.begin(active(3, "first answer"))
        self.assertEqual(app.finish(SESSION, self.approval), "connected")
        self.assertEqual(app.finish(SESSION, self.approval), "ignored")
        self.assertNotIn("first answer", self.facts.read_text())
        self.replies.extend(
            [active(3, "changed"), active(2, "old"), (302, {}), (503, {}), active(3, None), active(1, "again")]
        )
        for _ in range(4):
            self.assertEqual(app.sync(), "unreachable")
            self.assertEqual(app.current().paragraph, "first answer")
        self.assertEqual(app.sync(), "cleared")
        self.assertIsNone(app.current().paragraph)
        self.assertEqual(app.sync(), "updated")
        app.close()
        with self.assertRaises(OpenAngelError):
            self.open(account="another")
        restored = self.open()
        self.assertEqual(restored.current().state, "expired")
        self.replies.extend([TOKEN, (200, {"status": "revoked", "answer": {"text": "discard"}})])
        self.assertEqual(restored.sync(), "revoked")
        self.assertEqual(self.calls[-1][0], "/openangel/permissions/p1?received=3")
        self.assertFalse(any(call[0] == "/secret-trap" for call in self.calls))
        restored.close()
        count = len(self.calls)
        self.assertEqual(self.open().sync(), "revoked")
        self.assertEqual(len(self.calls), count)

    def test_retry_and_expiry(self):
        app = self.begin((503, {}))
        self.replies.append(lambda: active(1, "temporary", 0.5))
        before = time.monotonic()
        self.assertEqual(app.finish(SESSION, self.approval), "waiting")
        while app.current().state != "active" and time.monotonic() - before < 4:
            time.sleep(0.025)
        self.assertGreaterEqual(time.monotonic() - before, 1)
        self.assertEqual(app.current().paragraph, "temporary")
        self.assertEqual(
            [call[0] for call in self.calls[4:]], ["/openangel/permissions/p1?request=request1"] * 2
        )
        time.sleep(0.55)
        self.assertEqual(app.current().state, "expired")
        self.assertIsNone(app.current().paragraph)
        self.assertEqual(len(self.calls), 6)

    def test_first_terminal_and_refusal(self):
        app = self.begin((200, {"status": "expired", "answer": {"text": "invalid"}}))
        self.assertEqual(app.finish(SESSION, self.approval), "connected")
        self.assertEqual(app.current().state, "expired")
        self.assertFalse(app.current().connected)
        self.assertIsNone(app.current().paragraph)
        self.assertEqual(app.sync(), "permission-expired")
        self.assertEqual(len(self.calls), 5)
        self.replies.extend([(201, {"request": "request1", "decideBy": when(30)}), (404, {})])
        app.start(SESSION)
        self.assertEqual(app.finish(SESSION, self.approval), "refused")
        self.assertEqual(app.current().attempt, "none")

    def test_stale_request(self):
        app = self.open()
        self.replies.extend([TOKEN, (201, {"request": "stale", "decideBy": when(-0.1)})])
        with self.assertRaises(OpenAngelError):
            app.start(SESSION)
        self.assertEqual(app.current().attempt, "none")

    def test_interrupted_read_does_not_revive(self):
        entered = threading.Event()
        leave = threading.Event()

        def delayed():
            entered.set()
            leave.wait(timeout=2)
            return 200, {"status": "revoked"}

        app = self.begin(lambda: active(1, "brief", 0.5))
        self.replies.append(delayed)
        self.assertEqual(app.finish(SESSION, self.approval), "connected")
        with ThreadPoolExecutor() as pool:
            pending = pool.submit(app.sync)
            try:
                self.assertTrue(entered.wait(timeout=1))
                self.assertIsNone(json.loads(self.facts.read_bytes())["permission"])
                time.sleep(0.6)
                self.assertIsNone(app.current().paragraph)
                self.assertIsNone(json.loads(self.facts.read_bytes())["permission"])
                snapshot = self.facts.with_suffix(".snapshot")
                snapshot.write_bytes(self.facts.read_bytes())
                recovered = self.open(facts_path=snapshot)
                self.assertEqual(recovered.current().state, "none")
                self.assertEqual(recovered.sync(), "not-connected")
                self.assertEqual(len(self.calls), 6)
            finally:
                leave.set()
            self.assertEqual(pending.result(), "revoked")

    def test_scheduled_update_and_revocation(self):
        app = self.begin(lambda: active(1, "original", 1.8), stop_within_seconds=2, auto_refresh=True)
        self.replies.extend([lambda: active(2, "newer", 1.8), (200, {"status": "revoked"})])
        self.assertEqual(app.finish(SESSION, self.approval), "connected")
        start = time.monotonic()
        while app.current().state != "revoked" and time.monotonic() - start < 4:
            time.sleep(0.08)
        self.assertEqual(app.current().state, "revoked")
        self.assertEqual(
            [call[0] for call in self.calls[5:]],
            ["/openangel/permissions/p1?received=1", "/openangel/permissions/p1?received=2"],
        )

    def test_bad_request_or_receipt_stops_locally(self):
        for opts in [
            {"question": "a\u200bb"},
            {"purpose": "x\ny"},
            {"account": " "},
            {"lasts_seconds": 0},
            {"stop_within_seconds": 2592001},
        ]:
            with self.assertRaises(OpenAngelError):
                self.open(**opts)
        other = OpenAngel(self.issuer, CALLBACK + "/other")
        with self.assertRaises(OpenAngelError):
            self.app.recipient(
                other.credentials("cid", "key"),
                account="a",
                question=QUESTION,
                purpose=PURPOSE,
                facts_path=self.facts,
            )
        self.facts.write_text('{"format":')
        with self.assertRaises(OpenAngelError):
            self.open()
        self.assertFalse(self.calls)


if __name__ == "__main__":
    unittest.main()
