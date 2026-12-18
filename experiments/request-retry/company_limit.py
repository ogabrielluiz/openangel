"""Lose a real 201, then exercise a full personal agent with a company executable."""

import argparse
from contextlib import contextmanager
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import time
import unittest

from check import TERMS, authorize, basic, decide, history, post, register, relay, run
from registration_fixture import LocalAgent


@contextmanager
def company(command, app, origin, secret):
    env = {
        "PATH": os.environ["PATH"], "OA_PERSONAL_AGENT_URL": origin,
        "OA_CLIENT_ID": "guide", "OA_CLIENT_SECRET": secret, "OA_ACCOUNT": TERMS["account"],
        "OA_LASTS_SECONDS": str(TERMS["lastsSeconds"]),
        "OA_STOP_WITHIN_SECONDS": str(TERMS["stopWithinSeconds"]),
        "OA_LISTEN_ADDR": f"127.0.0.1:{app.port}", "OA_STATE_PATH": str(app.root / "state"),
        "OA_FACTS_PATH": str(app.root / "facts"),
    }
    process = subprocess.Popen(command, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        wait_ready(app, process)
        yield
    finally:
        process.terminate()
        try:
            process.wait(timeout=2)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
            raise


def wait_ready(app, process):
    until = time.monotonic() + 2
    while process.poll() is None and time.monotonic() < until:
        try:
            if app.call("/personalization")[0] == 200:
                return
        except OSError:
            pass
        time.sleep(0.025)
    raise AssertionError("Company agent did not become ready")


class CompanyLimit(unittest.TestCase):
    def test_lost_reply_then_full_then_one_refusal(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        agent = self.enterContext(run(self.personal))
        wire = self.enterContext(relay(agent))
        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            port = listener.getsockname()[1]
        app = LocalAgent(root, port)
        secret = register(agent, return_address=app.origin + "/return")
        token = authorize(agent.origin, basic("guide", secret)).token
        earlier = [post(agent, token) for _ in range(4)]
        self.assertEqual([status for status, _ in earlier], [201] * 4)
        self.enterContext(company(self.command, app, wire.origin, secret))
        wire.drop = 1
        for expected in ([201], [201, 429]):
            status, _, reply = app.call("/connect", method="POST")
            self.assertEqual([row[2] for row in wire.requests], expected)
            self.assertEqual(status, 200)
            self.assertEqual(reply.get("outcome"), "unreachable")
            self.assertNotIn("goTo", reply)
            self.assertEqual(app.call("/personalization")[2]["attempt"], "none")
            self.assertEqual(history(agent), ["requested"] * 5)

        decide(agent, earlier[0][1]["request"], False)
        status, _, reply = app.call("/connect", method="POST")
        self.assertEqual([row[2] for row in wire.requests], [201, 429, 201])
        self.assertEqual(status, 200)
        self.assertEqual(reply.get("outcome"), "started")
        new_handle = wire.requests[-1][3]["request"]
        self.assertTrue(reply.get("goTo") == wire.origin + "/openangel/connect/" + new_handle)
        self.assertEqual(app.call("/personalization")[2]["attempt"], "open")
        self.assertEqual(post(agent, token)[0], 429)
        self.assertEqual(history(agent).count("requested"), 6)
        self.assertFalse(agent.call("/owner/permissions", owner=True)[2]["permissions"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("personal", type=Path)
    parser.add_argument("company", nargs="+")
    options = parser.parse_args()
    CompanyLimit.personal = options.personal.resolve()
    CompanyLimit.command = options.company
    unittest.main(argv=[__file__], verbosity=2)
