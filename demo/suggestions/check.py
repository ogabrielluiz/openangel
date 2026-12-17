"""Check what two apps do with separately approved answers about a public square."""

import json
import os
import re
import secrets
import select
import subprocess
import sys
import tempfile
import time
from contextlib import contextmanager
from datetime import datetime
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from registration_fixture import ROOT, local_agent

HERE = Path(__file__).resolve().parent
CASE = json.loads((HERE / "case.json").read_text(encoding="utf-8"))
ACCOUNT = "resident@example.test"
PROGRAMS = {"parks": [sys.executable, "-B", HERE / "parks.py"], "council": ["node", HERE / "council.mjs"]}
STOP = 6


def require(ok, message):
    if not ok:
        raise AssertionError(message)


class App:
    def __init__(self, name, proc, directory):
        self.name = name
        self.proc = proc
        self.directory = directory
        self.permission = None
        self.received = 0

    def call(self, op, **fields):
        self.proc.stdin.write(json.dumps({"op": op, **fields}) + "\n")
        self.proc.stdin.flush()
        require(select.select([self.proc.stdout], [], [], 10)[0], f"{self.name} timed out on {op}")
        line = self.proc.stdout.readline()
        require(line, f"{self.name} stopped during {op}")
        return json.loads(line)

    def check(self, state, item=None, version=None):
        view = self.call("view")
        expected = CASE[item] if item else None
        require(view["state"] == state, f"{self.name} expected state {state}")
        require(view["version"] == version, f"{self.name} received the wrong version")
        require(view["paragraph"] == (expected["text"] if expected else None),
                f"{self.name} did not receive exactly the approved answer")
        require(view["catalog"] == CASE["catalog"][self.name], f"{self.name} changed its public catalog")
        require(not any(result.startswith("vote:") for result in view["results"]),
                f"{self.name} classified a suggestion as a vote")
        require(view["results"] == (expected[self.name] if expected else []),
                f"{self.name} changed the meaning of {item or state} or kept an old result")
        if version is not None:
            self.received = version
        if state != "none":
            self.check_storage("expired" if state == "active" else state)
        return view["useBy"]

    def check_storage(self, recovery_state):
        path = self.directory / "receipt.json"
        require(list(self.directory.iterdir()) == [path], f"{self.name} left unexpected files")
        record = json.loads(path.read_bytes())
        require(set(record) == {"format", "binding", "permission"} and
                record["format"] == "openangel-receipt-1" and
                re.fullmatch("[0-9a-f]{64}", record["binding"]), f"{self.name} saved unexpected data")
        expected = {"id": self.permission, "received": self.received, "state": recovery_state}
        require(record["permission"] == expected, f"{self.name} saved unexpected permission data")


@contextmanager
def client(agent, name, port, folder):
    directory = folder / name
    directory.mkdir(mode=0o700)
    callback = f"http://[::1]:{port}/return"
    status, _, credentials = agent.call("/owner/clients", {
        "clientId": name, "name": name.title(), "returnAddress": callback,
    }, owner=True)
    require(status == 201, "Could not provision " + name)
    env = {"PATH": os.environ["PATH"], "PYTHONPATH": str(ROOT / "sdks/python/src"), "PYTHONUTF8": "1"}
    with subprocess.Popen(PROGRAMS[name], cwd=directory, env=env, stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True, encoding="utf-8") as proc:
        try:
            app = App(name, proc, directory)
            ready = app.call("init", issuer=agent.origin, address=callback, client=name,
                             secret=credentials["clientSecret"], account=ACCOUNT,
                             question=CASE["question"], purpose=CASE["purpose"], stop=STOP)
            require(ready == "ready", name + " failed to start")
            yield app
        finally:
            proc.stdin.close()
            try:
                proc.wait(timeout=4)
            except subprocess.TimeoutExpired:
                proc.kill()
    require(proc.returncode == 0, name + " failed to close")
    app.check_storage("revoked")


def consent(agent, app, private, approve=True):
    url = app.call("start")
    end = time.monotonic() + 5
    while True:
        path, page, csrf = agent.page(url)
        match = re.search(r'name="preview" value="([^"]+)"', page)
        if match:
            break
        require(time.monotonic() < end, "No preview arrived")
        time.sleep(0.025)
    for term in (app.name.title(), ACCOUNT, CASE["question"], CASE["purpose"]):
        require(term in page, "The person saw a different request")
    choices = re.findall(r'name="keep" value="(\d+)"[^>]*aria-label="Send: ([^"]+)"', page)
    require([text for _, text in choices] == [CASE["bench"]["text"], private], "Wrong draft")
    form = {"csrf": csrf, "preview": match[1], "mode": "once", "decision": "none"}
    if approve:
        form.update(decision="share", keep=choices[0][0])
    status, headers, _ = agent.call(path, form=form, headers={"Sec-Fetch-Site": "same-origin"})
    redirect = headers.get("Refresh", "")
    require(status == 200 and redirect.startswith("0; url="), "Owner decision failed")
    callback = redirect[7:]
    result = app.call("finish", callback=callback)
    require(result == ("connected" if approve else "not-shared"), "Unexpected permission result")
    if approve:
        app.permission = parse_qs(urlsplit(callback).query)["permission"][0]


def change(agent, app, item):
    if item == "revoke":
        path, expected = "/owner/permissions/", "revoked"
    else:
        path, expected = "/owner/answers/", "updated" if item else "cleared"
    body = {"text": CASE[item]["text"]} if expected == "updated" else None
    status, _, _ = agent.call(path + app.permission, body, owner=True, method="POST" if body else "DELETE")
    require(status == (200 if body else 204), "Owner change failed")
    require(app.call("sync") == expected, app.name + " did not receive the change")


def exercise(agent, parks, council, private):
    consent(agent, parks, private, approve=False)
    parks.check("none")
    print("PASS declining leaves no answer or suggestion")
    consent(agent, parks, private)
    consent(agent, council, private)
    require(parks.permission != council.permission, "The two approvals produced one permission")
    parks.check("active", "bench", 1)
    council.check("active", "bench", 1)
    print("PASS separate approvals, same sentence, shaded bench and council idea, no vote")

    for version, item in enumerate(("cycle", "negative", "water"), start=2):
        change(agent, parks, item)
        parks.check("active", item, version)
        council.check("active", "bench", 1)
    change(agent, parks, "revoke")
    parks.check("revoked")
    council.check("active", "bench", 1)
    print("PASS replacement and revocation in Parks leave the Council suggestion intact")

    for version, item in enumerate(("cycle", "negative", "water"), start=2):
        change(agent, council, item)
        council.check("active", item, version)
    print("PASS a ballot-only match and a negation yield no suggestion or vote")

    change(agent, council, None)
    council.check("cleared")
    change(agent, council, "bench")
    deadline = council.check("active", "bench", 5)
    print("PASS clearing removes the fountain idea and an edit restores the bench idea")

    remaining = datetime.fromisoformat(deadline).timestamp() - time.time()
    require(0 < remaining <= STOP + 1, "Unexpected useBy")
    time.sleep(remaining + 0.05)
    council.check("expired")
    require(council.call("sync") == "updated", "A still-valid permission did not resume")
    council.check("active", "bench", 5)
    change(agent, council, "revoke")
    council.check("revoked")
    parks.check("revoked")
    print("PASS local useBy drops the idea before a fresh read, revocation drops it again")


def main():
    with tempfile.TemporaryDirectory(prefix="openangel-square-") as work:
        root = Path(work)
        private = "Espero minha mãe ali depois da consulta. " + secrets.token_hex(8)
        draft = root / "draft.txt"
        draft.write_text(CASE["bench"]["text"] + "\n" + private + "\n", encoding="utf-8")
        with local_agent(enabled=False, extra=("--draft-file", str(draft))) as agent:
            agent.login()
            with client(agent, "parks", 8081, root) as parks, client(agent, "council", 8082, root) as council:
                exercise(agent, parks, council, private)
        print("PASS both apps closed with only their revoked receipts")


if __name__ == "__main__":
    main()
