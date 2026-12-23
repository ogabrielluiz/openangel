"""Exercise a company process killed after creation and before delivery of the reply."""

import argparse
import multiprocessing
import signal
import tempfile
import threading
import unittest
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from openangel._wire import send

from check import ANSWER, TERMS, decide, history, post, register, run
from peer import KEYED, PLAIN, authorize, basic, key, start
from transport import relay


def company(output, origin, credentials, action, resume):
    output.send(start(origin, credentials, TERMS, action=action, session="fixture-session", resume=resume))


def company_process(wire, credentials, action, *, resume=False, crash=False):
    spawn = multiprocessing.get_context("spawn")
    reader, writer = spawn.Pipe(duplex=False)
    process = spawn.Process(target=company, args=(writer, wire.origin, credentials, action, resume))
    started = threading.Event()
    with reader, writer:
        if crash:
            wire.drop = 1
            wire.on_drop = lambda: started.wait(5) and process.kill()
        try:
            process.start()
            started.set()
            writer.close()
            process.join(timeout=10)
            if process.is_alive():
                process.kill()
                process.join()
                raise AssertionError("Company did not finish")
            if crash:
                if process.exitcode != -signal.SIGKILL or wire.drop:
                    raise AssertionError("Company did not die at the lost reply")
                return
            if process.exitcode:
                raise AssertionError("Company failed to restart")
            return reader.recv()
        finally:
            wire.on_drop = None
            process.close()


class CompanyRestart(unittest.TestCase):
    def test_company_restart_cannot_replay_a_plain_request(self):
        with run(self.legacy) as agent, relay(agent) as wire, tempfile.TemporaryDirectory() as folder:
            credentials = basic("guide", register(agent))
            action = Path(folder) / "action"
            company_process(wire, credentials, action, crash=True)
            self.assertTrue(company_process(wire, credentials, action, resume=True) == ("stopped", None))
            self.assertEqual([(r[0], r[2]) for r in wire.requests], [(PLAIN, 201)])
            self.assertEqual(wire.tokens, 1)
            self.assertEqual(history(agent), ["requested"])

    def test_company_restart_after_a_lost_reply(self):
        with run(self.program) as agent, relay(agent) as wire, tempfile.TemporaryDirectory() as folder:
            credentials = basic("guide", register(agent))
            action = Path(folder) / "action"
            company_process(wire, credentials, action, crash=True)
            self.assertEqual(history(agent), ["requested"])
            outcome, reply = company_process(wire, credentials, action, resume=True)
            self.assertEqual(outcome, "open")
            self.assertEqual([r[2] for r in wire.requests], [201, 201])
            self.assertEqual(history(agent), ["requested"])
            first, second = wire.requests
            self.assertTrue(first == second and reply == first[3], "Request or original deadline changed")
            self.assertFalse(agent.call("/owner/permissions", owner=True)[2]["permissions"])
            callback = decide(agent, reply["request"], True)
            query = parse_qs(urlsplit(callback).query)
            self.assertTrue(query["request"] == [reply["request"]])
            url = PLAIN + "/" + query["permission"][0] + "?request=" + reply["request"]
            token = authorize(agent.origin, credentials).token
            status, response = send(agent.origin, url, authorization=token)
            self.assertEqual(status, 200)
            self.assertEqual(response["answer"]["text"], ANSWER)
            self.assertEqual(len(agent.call("/owner/permissions", owner=True)[2]["permissions"]), 1)

    def test_both_agents_restart_before_the_retry(self):
        with ExitStack() as stack:
            personal = stack.enter_context(tempfile.TemporaryDirectory())
            company = stack.enter_context(tempfile.TemporaryDirectory())
            action = Path(company) / "action"
            with run(self.program, personal) as agent:
                wire = stack.enter_context(relay(agent))
                credentials = basic("guide", register(agent))
                company_process(wire, credentials, action, crash=True)
            with run(self.program, personal) as restarted:
                wire.agent = restarted
                outcome, reply = company_process(wire, credentials, action, resume=True)
                self.assertEqual(outcome, "open")
                self.assertTrue(reply == wire.requests[0][3])
                self.assertEqual(history(restarted), ["requested"])

    def test_one_recovery_at_a_full_limit(self):
        with run(self.program) as agent, relay(agent) as wire, tempfile.TemporaryDirectory() as folder:
            credentials = basic("guide", register(agent))
            token = authorize(agent.origin, credentials).token
            for _ in range(4):
                self.assertEqual(post(agent, token)[0], 201)
            action = Path(folder) / "action"
            company_process(wire, credentials, action, crash=True)
            self.assertEqual(post(agent, token)[0], 429)
            gate = threading.Barrier(4, timeout=5)

            def recover():
                gate.wait()
                return start(wire.origin, credentials, TERMS, action=action, session="fixture-session", resume=True)

            with ThreadPoolExecutor(max_workers=4) as pool:
                jobs = [pool.submit(recover) for _ in range(4)]
                results = [job.result() for job in jobs]
            self.assertCountEqual([r[0] for r in results], ["open", "stopped", "stopped", "stopped"])
            self.assertEqual(wire.tokens, 2)
            self.assertEqual([row[2] for row in wire.requests], [201, 201])
            self.assertTrue(wire.requests[0] == wire.requests[1])
            self.assertEqual(history(agent), ["requested"] * 5)

    def test_a_second_crash_cannot_reset_the_retry_budget(self):
        with run(self.program) as agent, relay(agent) as wire, tempfile.TemporaryDirectory() as folder:
            credentials = basic("guide", register(agent))
            action = Path(folder) / "action"
            company_process(wire, credentials, action, crash=True)
            company_process(wire, credentials, action, resume=True, crash=True)
            self.assertTrue(company_process(wire, credentials, action, resume=True) == ("stopped", None))
            self.assertEqual([r[2] for r in wire.requests], [201, 201])
            self.assertTrue(wire.requests[0] == wire.requests[1])
            self.assertEqual(history(agent), ["requested"])

    def test_a_restart_can_renew_once_and_keeps_the_key(self):
        with run(self.program) as agent, relay(agent) as wire, tempfile.TemporaryDirectory() as folder:
            credentials = basic("guide", register(agent))
            action = Path(folder) / "action"
            company_process(wire, credentials, action, crash=True)
            wire.reject = True
            outcome, reply = company_process(wire, credentials, action, resume=True)
            self.assertEqual(outcome, "open")
            self.assertEqual([r[2] for r in wire.requests], [201, 401, 201])
            self.assertTrue(reply == wire.requests[0][3])
            self.assertTrue(all(r[1] == wire.requests[0][1] for r in wire.requests))
            self.assertTrue(company_process(wire, credentials, action, resume=True) == ("stopped", None))
            self.assertEqual(wire.tokens, 3)
            self.assertEqual(history(agent), ["requested"])

    def test_a_restart_cannot_renew_twice_or_change_profiles(self):
        for downgrade in (False, True):
            with (self.subTest(downgrade=downgrade), run(self.program) as agent,
                  relay(agent) as wire, tempfile.TemporaryDirectory() as folder):
                credentials = basic("guide", register(agent))
                action = Path(folder) / "action"
                wire.reject = True
                company_process(wire, credentials, action, crash=True)
                wire.reject = True
                if downgrade:
                    wire.offers = [["plain-0.2"]]
                outcome, _ = company_process(wire, credentials, action, resume=True)
                self.assertEqual(outcome, "incompatible" if downgrade else "stopped")
                self.assertEqual([r[2] for r in wire.requests], [401, 201] if downgrade else [401, 201, 401])
                self.assertEqual({r[0] for r in wire.requests}, {KEYED})
                self.assertEqual(len({r[1]["key"] for r in wire.requests}), 1)
                self.assertEqual(history(agent), ["requested"])

    def test_expired_key_on_restart_and_unused_prefix_on_a_cached_token(self):
        with run(self.program) as agent, relay(agent) as wire, tempfile.TemporaryDirectory() as folder:
            credentials = basic("guide", register(agent))
            cached = authorize(agent.origin, credentials)
            action = Path(folder) / "action"
            company_process(wire, credentials, action, crash=True)
            agent.move(65)
            self.assertTrue(company_process(wire, credentials, action, resume=True) == ("stopped", None))
            self.assertEqual([r[2] for r in wire.requests], [201, 409])
            self.assertTrue(wire.requests[0][1] == wire.requests[1][1])
            unused = {"key": key(cached.prefix), "request": TERMS}
            self.assertEqual(post(agent, cached.token, KEYED, unused)[0], 409)
            self.assertEqual(history(agent), ["requested"])
            self.assertEqual(post(agent, cached.token)[0], 201)
            other = Path(folder) / "another-click"
            self.assertEqual(company_process(wire, credentials, other)[0], "open")
            self.assertTrue(wire.requests[-1][1]["key"] != wire.requests[0][1]["key"])
            self.assertEqual(history(agent), ["requested"] * 3)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("legacy", type=Path)
    parser.add_argument("trial", type=Path)
    options = parser.parse_args()
    CompanyRestart.legacy = options.legacy.resolve()
    CompanyRestart.program = options.trial.resolve()
    unittest.main(argv=[__file__], verbosity=2)
