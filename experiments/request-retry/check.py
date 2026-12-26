"""Exercise a published or experimental personal agent with a real lost reply."""

import argparse
import json
import sqlite3
import subprocess
import tempfile
import threading
import time
import unittest
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing, contextmanager
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from openangel import OpenAngel, OpenAngelError
from openangel._wire import send
from registration_fixture import local_agent

from peer import KEYED, PLAIN, PREFIX, PROFILES, authorize, basic, key, start
from transport import relay

RETURN = "http://[::1]:8081/return"
TERMS = {"question": "Where would you sit?", "purpose": "Show a bench privately.",
         "account": "resident@example.test", "lastsSeconds": 120, "stopWithinSeconds": 15}
ANSWER = "Under a tree."


def fixture_key():
    return key(str(int(time.time()) + 30))


def register(agent, name="guide", return_address=RETURN):
    status, _, data = agent.call("/owner/clients", {
        "clientId": name, "name": name.title(), "returnAddress": return_address,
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
    path, page, csrf, preview = agent.preview(url)
    if ANSWER not in page or not all(TERMS[k] in page for k in ("question", "purpose", "account")):
        raise AssertionError("Wrong preview")
    form = {"csrf": csrf, "preview": preview, "mode": "once", "decision": "none"}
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
            token = authorize(agent.origin, basic("guide", secret)).token
            for _ in range(4):
                self.assertEqual(post(agent, token)[0], 201)
            agent.move(120)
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
                for _ in range(4):
                    self.assertEqual(post(agent, token)[0], 201)
                self.assertEqual(post(agent, token)[0], 429)
                self.assertEqual(history(agent).count("requestExpired"), 4)
                agent.move(1021)
                self.assertTrue(reader.start("fixture-session").startswith(wire.origin + "/openangel/connect/"))
                self.assertEqual(post(agent, token)[0], 429)
                self.assertEqual(history(agent).count("requestExpired"), 5)
                self.assertEqual(history(agent).count("requested"), 10)
                self.assertFalse(agent.call("/owner/permissions", owner=True)[2]["permissions"])

    def test_unkeyed_repeats_are_new_requests(self):
        with run(self.program) as agent:
            token = authorize(agent.origin, basic("guide", register(agent))).token
            first, second = (post(agent, token)[1] for _ in range(2))
            self.assertTrue(first["request"] != second["request"])
            self.assertEqual(history(agent), ["requested", "requested"])


class OlderPeer(unittest.TestCase):
    def test_candidate_company_falls_back_once_on_missing_offer(self):
        with run(self.program) as agent, relay(agent) as wire:
            credentials = basic("guide", register(agent))
            wire.drop = 1
            self.assertTrue(start(wire.origin, credentials, TERMS) == ("stopped", None))
            self.assertEqual([(r[0], r[1], r[2]) for r in wire.requests], [(PLAIN, TERMS, 201)])
            self.assertEqual(history(agent), ["requested"])
            self.assertEqual(start(wire.origin, credentials, TERMS)[0], "open")
            self.assertEqual(history(agent), ["requested", "requested"])

    def test_old_server_with_a_false_offer_does_not_get_a_plain_fallback(self):
        with run(self.program) as agent, relay(agent) as wire:
            wire.offers = [["retry-2"]]
            wire.prefixes = [str(int(time.time()) + 30)]
            self.assertEqual(start(wire.origin, basic("guide", register(agent)), TERMS), ("stopped", None))
            self.assertEqual([(r[0], r[2]) for r in wire.requests], [(KEYED, 404)])
            self.assertFalse(history(agent))


class SeparateDatabases(unittest.TestCase):
    def test_each_build_rejects_the_other_store_without_changing_it(self):
        for source, other in ((self.plain, self.program), (self.program, self.plain)):
            with tempfile.TemporaryDirectory() as folder:
                with run(source, folder) as agent:
                    register(agent)
                database = Path(folder) / "openangel.sqlite"
                before = database.read_bytes()
                result = subprocess.run(
                    [other, "serve", "--listen", "127.0.0.1:0", "--data-dir", folder],
                    capture_output=True, timeout=5,
                )
                self.assertNotEqual(result.returncode, 0)
                self.assertIn(b"database format", result.stderr)
                self.assertTrue(before == database.read_bytes())


class Trial(unittest.TestCase):
    def test_both_routes_require_a_request_object(self):
        with run(self.program) as agent:
            token = authorize(agent.origin, basic("guide", register(agent))).token
            values = list(TERMS.values())
            self.assertEqual(agent.call(PLAIN, values, headers={"Authorization": token})[0], 400)
            body = {"key": fixture_key(), "request": values}
            self.assertEqual(post(agent, token, KEYED, body)[0], 400)
            self.assertEqual(history(agent), [])
            self.assertEqual(post(agent, token, KEYED, dict(body, request=TERMS))[0], 201)

    def test_idle_retirement_survives_a_reader_blocking_deletion(self):
        with run(self.program) as agent:
            token = authorize(agent.origin, basic("guide", register(agent))).token
            body = {"key": fixture_key(), "request": TERMS}
            self.assertEqual(post(agent, token, KEYED, body)[0], 201)
            with closing(sqlite3.connect(agent.root / "openangel.sqlite")) as reader:
                reader.execute("BEGIN")
                deadline, = reader.execute("SELECT expires_at FROM trial_replies").fetchone()
                agent.move(65)
                time.sleep(5.5)
                self.assertEqual(history(agent), ["requested"])
                agent.move(0)
                self.assertEqual(post(agent, token, KEYED, body)[0], 409)
                self.assertEqual(reader.execute("SELECT expires_at FROM trial_replies").fetchone(),
                                 (deadline,))
                reader.rollback()
                until = time.monotonic() + 3
                while reader.execute("SELECT count(*) FROM trial_replies").fetchone()[0]:
                    self.assertLess(time.monotonic(), until, "Idle cleanup did not resume")
                    time.sleep(0.05)
                self.assertEqual(reader.execute("SELECT retired_through FROM trial_clock").fetchone(),
                                 (deadline,))
            self.assertEqual(post(agent, token, KEYED, body)[0], 409)
            self.assertEqual(history(agent), ["requested"])

    def test_failed_deletion_does_not_end_ordinary_service(self):
        with run(self.program) as agent:
            token = authorize(agent.origin, basic("guide", register(agent))).token
            body = {"key": fixture_key(), "request": TERMS}
            self.assertEqual(post(agent, token, KEYED, body)[0], 201)
            with closing(sqlite3.connect(agent.root / "openangel.sqlite")) as db:
                db.execute("CREATE TRIGGER refuse_retirement BEFORE DELETE ON trial_replies "
                           "BEGIN SELECT RAISE(ABORT, 'test'); END")
                agent.move(65)
                self.assertEqual(post(agent, token, KEYED, body)[0], 409)
                self.assertEqual(history(agent), ["requested"])
                self.assertEqual(post(agent, token)[0], 201)
                self.assertEqual(db.execute("SELECT count(*) FROM trial_replies").fetchone(), (1,))
                db.execute("DROP TRIGGER refuse_retirement")
                until = time.monotonic() + 3
                while db.execute("SELECT count(*) FROM trial_replies").fetchone()[0]:
                    self.assertLess(time.monotonic(), until, "Idle cleanup did not recover")
                    time.sleep(0.05)
            self.assertEqual(history(agent), ["requested", "requested"])

    def test_issuer_clock_sets_the_retry_window(self):
        for skew in (-90, -35, -15, 0, 15, 35, 90):
            with self.subTest(issuer_offset=skew), run(self.program) as agent, relay(agent) as wire:
                agent.move(skew)
                wire.drop = 1
                outcome, _ = start(wire.origin, basic("guide", register(agent)), TERMS)
                self.assertEqual(outcome, "open")
                self.assertEqual([row[2] for row in wire.requests], [201, 201])
                self.assertTrue(wire.requests[0] == wire.requests[1])
                self.assertEqual(history(agent), ["requested"])

    def test_capability_is_opt_in_and_unknown_alternatives_are_skipped(self):
        with run(self.program) as agent, relay(agent) as wire:
            credentials = basic("guide", register(agent))
            status, token = send(agent.origin, "/openangel/token", authorization=credentials,
                                 body=b"grant_type=client_credentials")
            self.assertEqual(status, 200)
            self.assertTrue(PROFILES not in token and PREFIX not in token)
            options = [
                (["future", "plain-0.2"], PLAIN),
                (["retry-1", "plain-0.2"], PLAIN),
                (["future", "retry-2"], KEYED),
                (["plain-0.2", "retry-2"], KEYED),
            ]
            for offered, path in options:
                wire.offers = [offered]
                self.assertEqual(start(wire.origin, credentials, TERMS)[0], "open")
                self.assertEqual(wire.requests[-1][0], path)
            self.assertEqual(history(agent), ["requested"] * len(options))

    def test_limit_refusal_does_not_reserve_a_key(self):
        with run(self.program) as agent, relay(agent) as wire:
            credentials = basic("guide", register(agent))
            token = authorize(agent.origin, credentials).token
            requests = [post(agent, token)[1] for _ in range(5)]
            self.assertTrue(start(wire.origin, credentials, TERMS) == ("stopped", None))
            self.assertEqual([r[2] for r in wire.requests], [429])
            decide(agent, requests[0]["request"], False)
            self.assertEqual(post(agent, token, KEYED, wire.requests[0][1])[0], 201)
            self.assertEqual(history(agent).count("requested"), 6)

    def test_fast_decisions_cannot_fill_retry_storage_for_another_company(self):
        with run(self.program) as agent, relay(agent) as wire:
            credentials = basic("guide", register(agent))
            grant = authorize(agent.origin, credentials)
            other = authorize(agent.origin, basic("forum", register(agent, "forum")))
            retained = []
            for _ in range(10):
                body = {"key": key(grant.prefix), "request": TERMS}
                result = post(agent, grant.token, KEYED, body)
                self.assertEqual(result[0], 201)
                decide(agent, result[1]["request"], False)
                retained.append((body, result))
            before = history(agent)
            outcome, reply = start(wire.origin, credentials, TERMS)
            self.assertEqual([r[2] for r in wire.requests], [503])
            self.assertTrue((outcome, reply) == ("stopped", None))
            for original, reply in retained:
                self.assertTrue(post(agent, grant.token, KEYED, original) == reply)
            body, _ = retained[0]
            changed = dict(body, request=dict(TERMS, question="What changed?"))
            self.assertEqual(post(agent, grant.token, KEYED, changed)[0], 409)
            self.assertEqual(history(agent), before)
            self.assertEqual(post(agent, grant.token)[0], 201)
            self.assertEqual(post(agent, other.token, KEYED, body)[0], 201)
            agent.move(65)
            self.assertEqual(post(agent, grant.token, KEYED, body)[0], 409)
            self.assertEqual(start(wire.origin, credentials, TERMS)[0], "open")
            self.assertEqual(history(agent).count("requested"), 13)

    def test_a_failed_save_returns_no_handle(self):
        with run(self.program) as agent, closing(sqlite3.connect(agent.root / "openangel.sqlite")) as db:
            token = authorize(agent.origin, basic("guide", register(agent))).token
            body = {"key": fixture_key(), "request": TERMS}
            db.execute("""CREATE TRIGGER fail_save BEFORE INSERT ON trial_replies
                          BEGIN SELECT RAISE(ABORT, 'forced failure'); END""")
            status, _, reply = agent.call(KEYED, body, headers={"Authorization": token})
            self.assertEqual(status, 500)
            self.assertEqual(set(json.loads(reply)), {"type", "title", "status", "detail"})
            self.assertFalse(history(agent))

    def test_lost_reply_at_the_limit(self):
        with run(self.program) as agent, relay(agent) as wire:
            credentials = basic("guide", register(agent))
            token = authorize(agent.origin, credentials).token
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

    def test_replay_cannot_change_the_terms_or_cross_companies(self):
        with run(self.program) as agent:
            a = authorize(agent.origin, basic("guide", register(agent))).token
            b = authorize(agent.origin, basic("forum", register(agent, "forum"))).token
            body = {"key": fixture_key(), "request": TERMS}
            first = post(agent, a, KEYED, body)
            self.assertEqual(first[0], 201)
            for name, value in TERMS.items():
                changed = value + 1 if type(value) is int else value + " extra"
                revised = {"key": body["key"], "request": {**TERMS, name: changed}}
                self.assertEqual(post(agent, a, KEYED, revised)[0], 409)
            reordered = {"request": {**dict(reversed(TERMS.items())), "unknown": "ignored"},
                         "key": body["key"]}
            self.assertTrue(post(agent, a, KEYED, reordered) == first)
            second = post(agent, b, KEYED, body)
            self.assertEqual(second[0], 201)
            self.assertTrue(first[1]["request"] != second[1]["request"])
            self.assertEqual(history(agent), ["requested"] * 2)

    def test_overlapping_retries_and_restart(self):
        with tempfile.TemporaryDirectory() as folder:
            with run(self.program, folder) as agent:
                secret = register(agent)
                token = authorize(agent.origin, basic("guide", secret)).token
                body = {"key": fixture_key(), "request": TERMS}
                gate = threading.Barrier(8, timeout=5)

                def repeat():
                    gate.wait()
                    return post(agent, token, KEYED, body)

                with ThreadPoolExecutor(max_workers=8) as pool:
                    results = [pool.submit(repeat) for _ in range(8)]
                    replies = [future.result() for future in results]
                self.assertEqual(replies[0][0], 201)
                self.assertTrue(all(reply == replies[0] for reply in replies))
                self.assertEqual(history(agent), ["requested"])
            with run(self.program, folder) as restarted:
                token = authorize(restarted.origin, basic("guide", secret)).token
                self.assertTrue(post(restarted, token, KEYED, body) == replies[0])
                self.assertEqual(history(restarted), ["requested"])

    def test_replay_after_a_decision_neither_reopens_nor_discloses_it(self):
        with run(self.program) as agent:
            token = authorize(agent.origin, basic("guide", register(agent))).token
            for share in (False, True):
                body = {"key": fixture_key(), "request": TERMS}
                first = post(agent, token, KEYED, body)
                self.assertEqual(first[0], 201)
                self.assertEqual(set(first[1]), {"request", "decideBy"})
                handle = first[1]["request"]
                decide(agent, handle, share)
                before = history(agent)
                self.assertTrue(post(agent, token, KEYED, body) == first)
                # After a yes, this browser can go back to the company. It cannot decide again.
                status, _, page = agent.call("/openangel/connect/" + handle)
                self.assertEqual(status, 200 if share else 404)
                self.assertNotIn('name="decision"', page)
                self.assertEqual(history(agent), before)
                self.assertEqual(len(agent.call("/owner/permissions", owner=True)[2]["permissions"]), int(share))

    def test_expired_and_malformed_keys_leave_no_new_request(self):
        with tempfile.TemporaryDirectory() as folder:
            with run(self.program, folder) as agent:
                token = authorize(agent.origin, basic("guide", register(agent))).token
                nonce = fixture_key().split(".")[1]
                now = int(time.time())
                for invalid in ("", nonce, f"{now - 1}.{nonce}", f"{now + 120}.{nonce}",
                                f"{now + 20}.ABC", f"{now + 20}.{nonce}0"):
                    self.assertEqual(post(agent, token, KEYED, {"key": invalid, "request": TERMS})[0], 409)
                self.assertEqual(post(agent, token, KEYED, TERMS)[0], 400)
                self.assertEqual(post(agent, token, KEYED, {"key": fixture_key(), "request": {}})[0], 400)
                body = {"key": fixture_key(), "request": TERMS}
                self.assertEqual(post(agent, token, KEYED, body)[0], 201)
                agent.move(65)
                self.assertEqual(post(agent, token, KEYED, body)[0], 409)
                self.assertEqual(history(agent), ["requested"])
            with closing(sqlite3.connect(Path(folder) / "openangel.sqlite")) as db:
                self.assertEqual(db.execute("SELECT count(*) FROM trial_replies").fetchone(), (0,))
                self.assertEqual(db.execute("SELECT count(*) FROM open_requests").fetchone(), (1,))

    def test_clock_setback_after_cleanup_cannot_reuse_a_retired_key(self):
        with tempfile.TemporaryDirectory() as folder:
            with run(self.program, folder) as agent:
                credentials = basic("guide", register(agent))
                token = authorize(agent.origin, credentials).token
                body = {"key": fixture_key(), "request": TERMS}
                self.assertEqual(post(agent, token, KEYED, body)[0], 201)
                agent.move(65)
                self.assertEqual(post(agent, token, KEYED, body)[0], 409)
                agent.move(0)
            with run(self.program, folder) as restarted:
                token = authorize(restarted.origin, credentials).token
                self.assertEqual(post(restarted, token, KEYED, body)[0], 409)
                self.assertEqual(history(restarted), ["requested"])
                restarted.move(65)
                later = f"{int(time.time()) + 95}." + fixture_key().split(".")[1]
                self.assertEqual(post(restarted, token, KEYED, {"key": later, "request": TERMS})[0], 201)

    def test_unauthorized_then_lost_reuses_the_key_once(self):
        with run(self.program) as agent, relay(agent) as wire:
            wire.reject = True
            original = str(int(time.time()) + 20)
            wire.prefixes = [original, str(int(time.time()) + 50)]
            wire.drop = 1
            outcome, _ = start(wire.origin, basic("guide", register(agent)), TERMS)
            self.assertEqual(outcome, "open")
            self.assertEqual(wire.tokens, 2)
            self.assertEqual([r[2] for r in wire.requests], [401, 201, 201])
            self.assertEqual(len({r[1]["key"] for r in wire.requests}), 1)
            self.assertTrue(wire.requests[0][1]["key"].startswith(original + "."))
            self.assertEqual(history(agent), ["requested"])

    def test_unknown_profile_or_downgrade_stops_before_sending_terms_again(self):
        with run(self.program) as agent, relay(agent) as wire:
            credentials = basic("guide", register(agent))
            for invalid in ([], ["future"], ["retry-1"], None, "retry-2", ["retry-2", 2]):
                wire.offers = [invalid]
                self.assertTrue(start(wire.origin, credentials, TERMS) == ("incompatible", None))
                self.assertFalse(wire.requests)
            for invalid in (None, True, 1234567890, "123", "000000000x"):
                wire.prefixes = [invalid]
                self.assertTrue(start(wire.origin, credentials, TERMS) == ("incompatible", None))
                self.assertFalse(wire.requests)
            wire.offers = [["retry-2"], ["plain-0.2"]]
            wire.reject = True
            self.assertTrue(start(wire.origin, credentials, TERMS) == ("incompatible", None))
            self.assertEqual([(r[0], r[2]) for r in wire.requests], [(KEYED, 401)])
            self.assertFalse(history(agent))

    def test_two_lost_replies_stop_after_one_retry(self):
        with run(self.program) as agent, relay(agent) as wire:
            wire.drop = 2
            self.assertEqual(start(wire.origin, basic("guide", register(agent)), TERMS), ("stopped", None))
            self.assertEqual([r[2] for r in wire.requests], [201, 201])
            self.assertEqual(history(agent), ["requested"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("program", type=Path)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--legacy", action="store_true")
    mode.add_argument("--plain", type=Path)
    options = parser.parse_args()
    suite = unittest.TestSuite()
    cases = [Baseline, OlderPeer if options.legacy else Trial]
    if options.plain:
        SeparateDatabases.plain = options.plain.resolve()
        cases.append(SeparateDatabases)
    for case in cases:
        case.program = options.program.resolve()
        suite.addTests(unittest.defaultTestLoader.loadTestsFromTestCase(case))
    raise SystemExit(not unittest.TextTestRunner(verbosity=2).run(suite).wasSuccessful())
