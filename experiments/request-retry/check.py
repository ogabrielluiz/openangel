"""Exercise a published or experimental personal agent with a real lost reply."""

import argparse
import re
import tempfile
import time
import unittest
from contextlib import contextmanager
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from openangel import OpenAngel, OpenAngelError
from openangel._wire import send
from registration_fixture import local_agent

from peer import KEYED, PLAIN, authorize, basic, key, start
from transport import relay

RETURN = "http://[::1]:8081/return"
TERMS = {"question": "Where would you sit?", "purpose": "Show a bench privately.",
         "account": "resident@example.test", "lastsSeconds": 120, "stopWithinSeconds": 15}
ANSWER = "Under a tree."


def register(agent, name="guide"):
    status, _, data = agent.call("/owner/clients", {
        "clientId": name, "name": name.title(), "returnAddress": RETURN,
    }, owner=True)
    if status != 201:
        raise AssertionError("Could not provision the test company")
    return data["clientSecret"]


def history(agent):
    return [item["kind"] for item in agent.call("/owner/history", owner=True)[2]["entries"]]


def post(agent, token, path=PLAIN, body=TERMS):
    return send(agent.origin, path, body=body, authorization=token, success=201)


@contextmanager
def run(program, directory=None):
    with tempfile.TemporaryDirectory() as work:
        draft = Path(work) / "draft"
        draft.write_text(ANSWER + "\n")
        with local_agent(enabled=False, directory=directory, extra=("--draft-file", draft), program=program) as agent:
            agent.login()
            yield agent


def decide(agent, handle, share):
    url = agent.origin + "/openangel/connect/" + handle
    until = time.monotonic() + 4
    while True:
        path, page, csrf = agent.page(url)
        preview = re.search(r'name="preview" value="([^"]+)"', page)
        if preview:
            break
        if time.monotonic() >= until:
            raise AssertionError("No preview")
        time.sleep(0.02)
    if ANSWER not in page or not all(TERMS[k] in page for k in ("question", "purpose", "account")):
        raise AssertionError("Wrong preview")
    form = {"csrf": csrf, "preview": preview[1], "mode": "once", "decision": "none"}
    if share:
        form.update(decision="share", keep="0")
    status, headers, _ = agent.call(path, form=form, headers={"Sec-Fetch-Site": "same-origin"})
    if status != 200 or not headers.get("Refresh", "").startswith("0; url="):
        raise AssertionError("Owner decision failed")
    return headers["Refresh"][7:]


class Baseline(unittest.TestCase):
    def test_legacy_sdk_lost_reply_and_manual_retry(self):
        with run(self.program) as agent, relay(agent) as wire:
            secret = register(agent)
            _, token = authorize(agent.origin, basic("guide", secret))
            for _ in range(4):
                self.assertEqual(post(agent, token)[0], 201)
            app = OpenAngel(wire.origin, RETURN)
            credentials = app.credentials("guide", secret)
            with app.recipient(credentials, account=TERMS["account"], question=TERMS["question"],
                               purpose=TERMS["purpose"], lasts_seconds=120, stop_within_seconds=15,
                               facts_path=agent.root / "receipt", auto_refresh=False) as reader:
                wire.drop = 1
                for expected in ([201], [201, 429]):
                    with self.assertRaises(OpenAngelError):
                        reader.start("fixture-session")
                    self.assertEqual([row[2] for row in wire.requests], expected)
                    self.assertEqual(reader.current().attempt, "none")
                    self.assertEqual(history(agent), ["requested"] * 5)
                    self.assertFalse(agent.call("/owner/permissions", owner=True)[2]["permissions"])
                agent.move(901)
                self.assertTrue(reader.start("fixture-session").startswith(wire.origin + "/openangel/connect/"))
                self.assertEqual(history(agent).count("requestExpired"), 5)
                self.assertEqual(history(agent).count("requested"), 6)

    def test_unkeyed_repeats_are_new_requests(self):
        with run(self.program) as agent:
            _, token = authorize(agent.origin, basic("guide", register(agent)))
            first, second = (post(agent, token)[1] for _ in range(2))
            self.assertNotEqual(first["request"], second["request"])
            self.assertEqual(history(agent), ["requested", "requested"])


class OlderPeer(unittest.TestCase):
    def test_candidate_company_falls_back_once_on_missing_offer(self):
        with run(self.program) as agent, relay(agent) as wire:
            credentials = basic("guide", register(agent))
            wire.drop = 1
            self.assertEqual(start(wire.origin, credentials, TERMS), ("stopped", None))
            self.assertEqual([(r[0], r[1], r[2]) for r in wire.requests], [(PLAIN, TERMS, 201)])
            self.assertEqual(history(agent), ["requested"])
            self.assertEqual(start(wire.origin, credentials, TERMS)[0], "open")
            self.assertEqual(history(agent), ["requested", "requested"])


class Trial(unittest.TestCase):
    def test_lost_reply_at_the_limit(self):
        with run(self.program) as agent, relay(agent) as wire:
            credentials = basic("guide", register(agent))
            _, token = authorize(agent.origin, credentials)
            for _ in range(4):
                self.assertEqual(post(agent, token)[0], 201)
            wire.drop = 1
            outcome, reply = start(wire.origin, credentials, TERMS)
            self.assertEqual(outcome, "open")
            self.assertEqual([r[2] for r in wire.requests], [201, 201])
            first, replay = wire.requests
            self.assertEqual(first[0], KEYED)
            self.assertTrue(first == replay and reply == first[3], "Retry changed the request or reply")
            self.assertEqual(post(agent, token)[0], 429)
            self.assertEqual(history(agent), ["requested"] * 5)
            self.assertFalse(agent.call("/owner/permissions", owner=True)[2]["permissions"])
            callback = decide(agent, reply["request"], True)
            query = parse_qs(urlsplit(callback).query)
            self.assertTrue(query["request"] == [reply["request"]])
            self.assertEqual(post(agent, token)[0], 201)
            url = PLAIN + "/" + query["permission"][0] + "?request=" + reply["request"]
            status, response = send(agent.origin, url, authorization=token)
            self.assertEqual(status, 200)
            self.assertEqual(response["answer"]["text"], ANSWER)
            self.assertEqual(len(agent.call("/owner/permissions", owner=True)[2]["permissions"]), 1)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("program", type=Path)
    parser.add_argument("--legacy", action="store_true")
    options = parser.parse_args()
    suite = unittest.TestSuite()
    for case in (Baseline, OlderPeer if options.legacy else Trial):
        case.program = options.program.resolve()
        suite.addTests(unittest.defaultTestLoader.loadTestsFromTestCase(case))
    raise SystemExit(not unittest.TextTestRunner(verbosity=2).run(suite).wasSuccessful())
