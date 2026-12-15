"""Offline checks for the lab fixture, transport boundaries and recorded runs."""

from hashlib import sha256
import json
from pathlib import Path
import tempfile
import unittest

from gateway import AGENT, BROWSER, observation
from probe import address
from scenario import CHANGE, EXTRA, FIRST, NEVER, QUESTIONS, SECOND, TIME, check, compose, permitted
from stage import NODE, PYTHON, copy_packages
from verify import EvidenceError, at, load, one, select, verify

RESULTS = Path(__file__).with_name("results")


def traces(label):
    return [load(RESULTS / f"{label}-{side}.jsonl") for side in ("apps", "issuer")]


class Inputs(unittest.TestCase):
    def test_only_private_ipv4_and_explicit_https_port(self):
        self.assertEqual(address("https://192.168.1.5:8443"), ("192.168.1.5", 8443))
        for origin in ("http://10.0.0.1:80", "https://8.8.8.8:443", "https://127.0.0.1:443",
                       "https://169.254.1.2:123", "https://10.0.0.1", "https://other@10.0.0.1:443",
                       "https://10.0.0.1:443/", "https://10.0.0.1:443?extra"):
            with self.subTest(origin=origin), self.assertRaises(ValueError):
                address(origin)

    def test_only_owner_pages_and_public_agent_routes(self):
        for path in ("/owner/notes", "/owner/clients", "/owner/", "/owner/history",
                     "/openangel/../owner/notes", "/notes/../owner/notes", "/%6fwner/notes"):
            self.assertFalse(AGENT.fullmatch(path) or BROWSER.fullmatch(path))
        self.assertTrue(BROWSER.fullmatch("/permissions/p_demo/stop"))
        self.assertTrue(AGENT.fullmatch("/openangel/permissions/p_demo"))

    def test_packages_must_match_the_manifest_before_installation(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            manifest = root / "SHA256SUMS"
            for package in NODE, PYTHON:
                (root / package).write_bytes(b"test")
            lines = [f"{sha256(b'test').hexdigest()}  {n}\n" for n in (NODE, PYTHON)]
            manifest.write_text("".join(lines))
            copy_packages(root, root / "ok")
            (root / PYTHON).write_bytes(b"changed")
            with self.assertRaisesRegex(ValueError, "mismatch"):
                copy_packages(root, root / "changed")
            for text in (lines[0], lines[0] * 2, "".join(lines).replace(NODE, "../" + NODE)):
                manifest.write_text(text)
                with self.assertRaises(ValueError):
                    copy_packages(root, root / "bad")

    def test_known_facts_are_separate_sources(self):
        for app, allowed, removed in (("meal", TIME, EXTRA), ("cart", EXTRA, TIME)):
            question = "The company's question: " + QUESTIONS[app]
            draft, fields = compose(f"{question}\n1. {FIRST}\n4. {NEVER}\n6. {allowed}\n7. {CHANGE}")
            self.assertEqual(fields, {"app": app, "excluded_input": False, "changed": True})
            self.assertEqual(draft["sentences"], [{"text": SECOND, "notes": [1, 7]},
                                                  {"text": allowed, "notes": [6]}])
            prompt = f"Removed:\n- {removed}\nNew sentences:\n1. {SECOND}\n2. {allowed}\n3. {removed}\n4. {NEVER}"
            self.assertEqual([v["tells"] for v in check(prompt)["verdicts"]], [False, False, True, True])

    def test_check_exact_answers_without_logging_them(self):
        for app in QUESTIONS:
            for version in (1, 2):
                answer = {"version": version, "text": permitted(app, version), "useBy": "2026-12-14T01:00:00Z"}
                data = {"question": QUESTIONS[app], "answer": answer, "status": "active"}
                for suffix in ("", " " + NEVER, " " + EXTRA, " " + TIME):
                    answer["text"] = permitted(app, version) + suffix
                    result = observation("received=1", json.dumps(data))
                    self.assertEqual(result["matches"], not suffix)
                    self.assertNotIn(answer["text"], json.dumps(result))
                data["answer"] = None
                data["status"] = "revoked"
                self.assertTrue(observation("", json.dumps(data))["matches"])
                data["answer"] = {}
                self.assertFalse(observation("", json.dumps(data))["matches"])


class Proof(unittest.TestCase):
    def test_registration_and_permission_can_be_declined_separately(self):
        apps, issuer = traces("declined")
        for app in ("meal", "cart"):
            self.assertIs(one(apps, "declined", app=app)["registered"], app == "cart")
            views = select(apps, "view", app=app)
            self.assertEqual(len(views), 2)
            for view in views:
                self.assertEqual(view["state"], "none")
                self.assertIsNone(view["version"])
                self.assertIsNone(view["use_by"])
                self.assertIs(view["matched"], True)
        self.assertEqual([r["event"] for r in issuer if r["event"] != "discovery"],
                         ["started", "registered", "token_issued", "draft"])
        self.assertEqual(one(issuer, "draft")["app"], "cart")

    def test_two_separate_connections_and_recovery(self):
        result = verify("smoke", *traces("smoke"))
        self.assertEqual(result["meal"]["successful_reads"], 4)
        self.assertEqual(result["cart"]["successful_reads"], 5)

    def assert_rejected(self, scenario, changes):
        for message, mutate in changes:
            with self.subTest(scenario=scenario, message=message):
                apps, issuer = traces(scenario)
                mutate(apps, issuer)
                with self.assertRaisesRegex(EvidenceError, message):
                    verify(scenario, apps, issuer)

    def test_reject_corrupt_or_missing_observations(self):
        self.assert_rejected("smoke", (
            ("TLS", lambda c, s: select(s, "discovery")[-1].update(tls="TLSv1")),
            ("token", lambda c, s: s.remove(select(s, "token_issued")[0])),
            ("initial", lambda c, s: c.remove(select(c, "view", app="meal", state="active")[0])),
            ("initial", lambda c, s: c.remove(select(c, "view", app="cart", state="active")[1])),
            ("approved text", lambda c, s: select(s, "read", app="cart")[0].update(matches=False)),
            ("Wrong receipt", lambda c, s: select(s, "read", app="meal")[1].update(received=2)),
            ("Wrong receipt", lambda c, s: select(s, "read", app="meal")[1].update(received=True)),
            ("Unexpected read", lambda c, s: select(s, "read", app="meal")[0].update(version=True)),
            ("useBy", lambda c, s: select(s, "read")[0].update(use_by="2099-01-01T00:00:00Z")),
            ("consent|preview", lambda c, s: one(c, "preview", app="meal").update(exact=False)),
            ("view", lambda c, s: select(c, "view", app="meal")[-1].update(state="cleared")),
            ("restore", lambda c, s: c.remove(one(c, "restore", terminal=True))),
            ("signed_out", lambda c, s: c.remove(one(c, "signed_out"))),
            ("signed_in_again", lambda c, s: c.remove(one(c, "signed_in_again"))),
            ("permission", lambda c, s: one(c, "signed_in_again").update(app="cart")),
            ("sign-in", lambda c, s: one(c, "signed_in_again").update(at=one(c, "stop")["at"])),
            ("sign-out", lambda c, s: one(c, "signed_out").update(at=one(c, "restore", app="cart")["at"])),
            ("after revocation", lambda c, s: s.remove(select(s, "read", app="meal")[-1])),
            ("after revocation", lambda c, s: s.insert(s.index(one(s, "read", state="revoked")), one(s, "read", state="revoked"))),
            ("after revocation", lambda c, s: select(s, "read", app="meal")[-1].update(state="active")),
            ("passed", lambda c, s: c.pop()),
        ))

    def test_offline_deadlines_and_recovery(self):
        result = verify("outage", *traces("outage"))
        for app in QUESTIONS:
            self.assertLessEqual(result[app]["expiry_observed_after_s"], 2)
            self.assertGreaterEqual(result[app]["first_to_second_s"], 3600)

    def test_reject_unproven_recovery(self):
        self.assert_rejected("outage", (
            ("initial", lambda c, s: c.remove(select(c, "view", app="meal", version=1)[1])),
            ("acknowledgement", lambda c, s: s.remove(select(s, "read", app="cart", received=2)[0])),
            ("edit count", lambda c, s: s.insert(s.index(one(s, "new_note")), one(s, "new_note"))),
            ("input", lambda c, s: one(s, "draft", app="cart", changed=True).update(excluded_input=True)),
            ("verdicts", lambda c, s: select(s, "check")[0].update(clear=False)),
            ("disconnected", lambda c, s: s.remove(one(s, "disconnected"))),
            ("before_expiry", lambda c, s: c.remove(one(c, "before_expiry", app="cart"))),
            ("expiry", lambda c, s: one(c, "before_expiry", app="meal").update(remaining_s=100)),
            ("expiry", lambda c, s: one(c, "expired", app="cart").update(delta_s=3)),
            ("automatic_update", lambda c, s: c.remove(one(c, "automatic_update", app="meal"))),
        ))

    def test_renewals_with_both_tabs_closed(self):
        apps, issuer = traces("overnight")
        result = verify("steady", apps, issuer, hours=15)
        for app in QUESTIONS:
            self.assertGreaterEqual(result["idle_renewals"][app], 15)
        with self.assertRaisesRegex(EvidenceError, "idle test"):
            verify("steady", apps, issuer)
        closed = one(apps, "tabs_closed")
        reopening = one(apps, "reopening")
        unattended = [r for r in select(issuer, "read", app="meal")
                      if at(closed) < at(r) < at(reopening)]
        missing = [r for r in issuer if r not in unattended[1:3]]
        with self.assertRaisesRegex(EvidenceError, "Gap in automatic renewal"):
            verify("steady", apps, missing, hours=15)
        with self.assertRaisesRegex(EvidenceError, "signed_in_again"):
            verify("steady", [v for v in apps if v["event"] != "signed_in_again"], issuer, hours=15)
        viewed = next(v for v in select(apps, "view", app="meal") if at(v) > at(reopening))
        with self.assertRaisesRegex(EvidenceError, "on reopening"):
            verify("steady", [v for v in apps if v is not viewed], issuer, hours=15)
        stale = [dict(v, use_by=unattended[-2]["use_by"]) if v is viewed else v for v in apps]
        with self.assertRaisesRegex(EvidenceError, "on reopening"):
            verify("steady", stale, issuer, hours=15)
        apps.insert(apps.index(reopening), {"event": "view", "at": unattended[0]["at"], "app": "meal"})
        with self.assertRaisesRegex(EvidenceError, "App interaction"):
            verify("steady", apps, issuer, hours=15)

    def test_scheduled_renewal_replacement_and_revocation(self):
        result = verify("steady", *traces("steady"))
        self.assertLess(result["stop_to_revoked_read_s"], 3660)
        for app in QUESTIONS:
            self.assertGreaterEqual(result[app]["first_to_second_s"], 3600)
        self.assert_rejected("steady", (
            ("sign-out", lambda c, s: c.insert(-1, dict(event="signed_out", at=c[-1]["at"]))),
            ("renewed", lambda c, s: c.remove(one(c, "renewed", app="cart"))),
            ("renewal", lambda c, s: one(c, "renewed", app="meal").update(use_by=None)),
            ("Automatic delivery", lambda c, s: one(c, "automatic_update", app="cart").update(use_by=None)),
            ("automatic_stop", lambda c, s: c.remove(one(c, "automatic_stop"))),
            ("revocation", lambda c, s: one(c, "stop").update(automatic=False)),
        ))


if __name__ == "__main__":
    unittest.main()
