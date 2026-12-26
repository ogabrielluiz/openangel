"""Exercise public metadata, agent sign-in, approval and one-use registration over HTTP."""

import base64
import secrets
import subprocess
import sys
import tempfile
import unittest
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from registration_fixture import local_agent, wait_for_port

START = "/openangel/registrations"
PAGE = "/openangel/register/"
RETURN = "https://reports.example/agent/return"
VERIFIER = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"
CHALLENGE = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
START_BODY = {"returnAddress": RETURN, "codeChallenge": CHALLENGE}


def exchange_path(handle):
    return START + "/" + handle + "/exchange"


class Startup(unittest.TestCase):
    def test_exit_reports_the_cause_without_repeating_stderr(self):
        for detail, category in (
            ("data directory SECRET is in use", "directory in use"),
            ("database is locked SECRET", "database locked"),
            ("AddrInUse SECRET", "address in use"),
        ):
            with self.subTest(category=category):
                code = f"import sys; print({detail!r}, file=sys.stderr); sys.exit(17)"
                with subprocess.Popen([sys.executable, "-c", code], stderr=subprocess.PIPE) as proc:
                    with self.assertRaisesRegex(AssertionError, f"exit 17.*{category}") as error:
                        wait_for_port(proc)
                    self.assertNotIn("SECRET", str(error.exception))

    def test_no_readiness_before_the_deadline(self):
        with subprocess.Popen([sys.executable, "-c", "import time; time.sleep(5)"],
                              stderr=subprocess.PIPE) as proc:
            try:
                with self.assertRaisesRegex(AssertionError, "timed out"):
                    wait_for_port(proc, timeout=0.05)
            finally:
                proc.terminate()


class Registration(unittest.TestCase):
    def setUp(self):
        self.agent = self.enterContext(local_agent())

    def start(self):
        status, headers, data = self.agent.call(START, START_BODY)
        self.assertEqual(status, 201)
        self.assertEqual(headers["Cache-Control"], "no-store")
        self.assertEqual(set(data), {"registration", "decideBy"})
        self.assertRegex(data["registration"], r"^[A-Za-z0-9_-]{43}$")
        return data["registration"]

    def decide(self, handle, choice="register"):
        path, page, csrf = self.agent.page(self.agent.origin + PAGE + handle)
        self.assertIn("https://reports.example", page)
        self.assertIn(RETURN, page)
        self.assertNotIn(CHALLENGE, page)
        # Both buttons wait for the second click of a double click.
        self.assertEqual(page.count('btn--late" name="decision"'), 2)
        status, headers, _ = self.agent.call(
            path, form={"csrf": csrf, "registration": handle, "decision": choice}
        )
        self.assertEqual(status, 200)
        self.assertEqual(headers["Referrer-Policy"], "no-referrer")
        target = headers["Refresh"].split("url=")[1]
        self.assertEqual(target.split("?")[0], RETURN)
        params = parse_qs(urlsplit(target).query, strict_parsing=True)
        self.assertEqual(params.pop("iss"), [self.agent.origin])
        self.assertEqual(params.pop("registration"), [handle])
        if choice == "decline":
            self.assertEqual(params, {})
            return
        self.assertEqual(set(params), {"code"})
        return {"code": params["code"][0], "codeVerifier": VERIFIER, "returnAddress": RETURN}

    def test_metadata_advertises_only_enabled_registration(self):
        for enabled in [False, True]:
            with local_agent(enabled) as agent:
                status, headers, data = agent.call("/openangel/discovery")
                self.assertEqual(status, 200)
                self.assertEqual(headers["Cache-Control"], "no-store")
                self.assertEqual(data["issuer"], agent.origin)
                self.assertEqual(data["version"], "0.2")
                self.assertEqual(data["tokenEndpoint"], agent.origin + "/openangel/token")
                self.assertEqual(data["permissionsEndpoint"], agent.origin + "/openangel/permissions")
                self.assertEqual(data["connectEndpoint"], agent.origin + "/openangel/connect/")
                if enabled:
                    self.assertEqual(
                        data["registration"],
                        {
                            "profile": "owner-approval-v1",
                            "endpoint": agent.origin + START,
                            "approvalEndpoint": agent.origin + PAGE,
                            "challengeMethod": "S256",
                        },
                    )
                else:
                    self.assertIsNone(data["registration"])
                    self.assertEqual(agent.call(START, START_BODY)[0], 404)
                    self.assertEqual(agent.call(PAGE + "abc")[0], 404)

    def test_browser_proof_issues_only_credentials(self):
        handle = self.start()
        status, headers, _ = self.agent.call(PAGE + handle)
        self.assertEqual(status, 303)
        self.assertEqual(headers["Referrer-Policy"], "no-referrer")
        self.assertEqual(parse_qs(urlsplit(headers["Location"]).query)["next"], [PAGE + handle])
        self.agent.login(PAGE + handle)
        proof = self.decide(handle)
        status, headers, credentials = self.agent.call(exchange_path(handle), proof)
        self.assertEqual(status, 201)
        self.assertEqual(headers["Cache-Control"], "no-store")
        self.assertEqual(set(credentials), {"clientSecret", "clientId"})
        self.assertEqual(self.agent.call(exchange_path(handle), proof)[0], 404)
        self.assertEqual(self.agent.call(PAGE + handle)[0], 404)
        self.assertEqual(self.agent.call("/owner/permissions", owner=True)[2]["permissions"], [])
        secret = credentials["clientSecret"]
        auth = base64.b64encode((credentials["clientId"] + ":" + secret).encode()).decode()
        response = self.agent.call(
            "/openangel/token",
            form={"grant_type": "client_credentials"},
            headers={"Authorization": "Basic " + auth},
        )
        self.assertEqual(response[0], 200)
        self.assertTrue(response[2]["access_token"])
        for path in self.agent.root.iterdir():
            if path.is_file():
                self.assertFalse(secret.encode() in path.read_bytes(), "client secret found on disk")

    def test_refusals_and_exact_binding(self):
        h1, h2 = self.start(), self.start()
        self.agent.login()
        path, _, csrf = self.agent.page(self.agent.origin + PAGE + h1)
        _, headers, _ = self.agent.call(path)
        self.assertIn("frame-ancestors 'none'", headers["Content-Security-Policy"])
        valid = {"csrf": csrf, "registration": h1, "decision": "register"}
        for fields in [valid | {"csrf": "bad"}, valid | {"registration": h2}, valid | {"decision": "share"}]:
            self.assertEqual(self.agent.call(path, form=fields)[0], 403)
        self.assertEqual(self.agent.call(path, form=valid, headers={"Sec-Fetch-Site": "cross-site"})[0], 403)
        proof = self.decide(h1)
        self.assertEqual(self.agent.call(path, form=valid)[0], 404)
        self.assertEqual(self.agent.call(exchange_path(h2), proof)[0], 404)
        for mutation in [
            {"code": secrets.token_urlsafe(32)},
            {"codeVerifier": secrets.token_urlsafe(32)},
            {"returnAddress": RETURN + "/elsewhere"},
        ]:
            self.assertEqual(self.agent.call(exchange_path(h1), proof | mutation)[0], 404)
        self.decide(h2, "decline")
        self.assertEqual(self.agent.call(PAGE + h2)[0], 404)
        self.assertEqual(self.agent.call(exchange_path(h2), proof)[0], 404)
        with ThreadPoolExecutor(max_workers=4) as pool:
            results = list(pool.map(lambda _: self.agent.call(exchange_path(h1), proof)[0], range(4)))
        self.assertEqual(sorted(results), [201, 404, 404, 404])

    def test_expired_prompts_and_codes(self):
        first, second = self.start(), self.start()
        self.agent.login()
        proof = self.decide(first)
        self.agent.move(61)
        self.assertEqual(self.agent.call(exchange_path(first), proof)[0], 404)
        self.agent.move(601)
        self.assertEqual(self.agent.call(PAGE + second)[0], 404)

    def test_invalid_initiations(self):
        self.assertEqual(
            base64.urlsafe_b64encode(sha256(VERIFIER.encode()).digest()).decode().rstrip("="), CHALLENGE
        )
        for address in [
            "http://localhost:80/x",
            "http://example.com/return",
            "https://a:b@reports.example/x",
            "https://@reports.example/x",
            RETURN + "?",
            RETURN + "#",
            RETURN + "\n",
            RETURN + "/../bad",
            "https://reports.example//evil",
            RETURN + "%0d",
            RETURN + "\\back",
            self.agent.origin + "/same",
        ]:
            self.assertIn(
                self.agent.call(START, START_BODY | {"returnAddress": address})[0], (400, 422), address
            )
        for extra in [
            {"codeChallenge": "short"},
            {"codeChallenge": "=" * 43},
            {"name": "Other App"},
            {"clientId": "existing"},
            {"codeChallengeMethod": "plain"},
        ]:
            self.assertIn(self.agent.call(START, START_BODY | extra)[0], (400, 422))
        self.assertEqual(self.agent.call(START, START_BODY, headers={"Origin": "https://example.com"})[0], 403)
        self.assertEqual(self.agent.call(START, START_BODY, headers={"Host": "wrong.example"})[0], 403)
        self.assertEqual(self.agent.call(START, {"x": "a" * 20000})[0], 413)

    def test_only_fresh_handles_count_toward_the_limit(self):
        for _ in range(128):
            self.start()
        self.assertEqual(self.agent.call(START, START_BODY)[0], 429)
        self.agent.move(601)
        self.start()

    def test_https_origin_rejects_loopback_return_and_preserves_issuer(self):
        with local_agent(extra=("--origin", "https://me.example")) as a:
            headers = {"Host": "me.example"}
            status, _, data = a.call("/openangel/discovery", headers=headers)
            self.assertEqual(status, 200)
            self.assertEqual(data["issuer"], "https://me.example")
            response = a.call(
                START, START_BODY | {"returnAddress": "http://127.0.0.1:3000/back"}, headers=headers
            )
            self.assertEqual(response[0], 422)
            self.assertEqual(a.call(START, START_BODY, headers=headers)[0], 201)

    def test_exchange_needs_a_backend_and_the_approved_code(self):
        handle = self.start()
        self.agent.login()
        proof = self.decide(handle)
        url = exchange_path(handle)
        for header in [{"Origin": "null"}, {"Sec-Fetch-Site": "same-origin"}]:
            self.assertEqual(self.agent.call(url, proof, headers=header)[0], 403)
        self.assertEqual(self.agent.call(url + "?code=wrong", proof)[0], 400)
        self.assertEqual(self.agent.call(url, proof | {"extra": True})[0], 422)
        self.assertEqual(self.agent.call(url, proof)[0], 201)

    def test_pending_state_does_not_survive_restart(self):
        with tempfile.TemporaryDirectory() as directory:
            with local_agent(directory=Path(directory)) as a:
                handle = a.call(START, START_BODY)[2]["registration"]
            with local_agent(directory=Path(directory)) as a:
                a.login()
                self.assertEqual(a.call(PAGE + handle)[0], 404)


if __name__ == "__main__":
    unittest.main()
