"""Run a private proposal lookup, then check what changed in Decidim."""

import json
import re
import secrets
import select
import subprocess
import tempfile
import time
from contextlib import contextmanager
from datetime import datetime
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from openangel import OpenAngel
from registration_fixture import local_agent

from guide import match, public_proposals

FIXTURE = Path(__file__).resolve().parent / "fixture"
ACCOUNT = "resident@example.test"
RETURN = "http://[::1]:8081/return"
QUESTION = "O que falta na praça?"
PURPOSE = "Find an existing proposal to show you privately."
BENCH = "Quero um banco na sombra."
WATER = "Quero um bebedouro."
STOP = 5


def require(condition, message):
    if not condition:
        raise AssertionError(message)


@contextmanager
def decidim():
    print("Building the local Decidim fixture with Docker…", flush=True)
    image = subprocess.check_output(["docker", "build", "-q", FIXTURE], text=True).strip()
    name = "openangel-decidim-" + secrets.token_hex(10)
    with subprocess.Popen(
        ["docker", "run", "--rm", "--network=none", "--name", name, "-i", image],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE,
    ) as process:
        try:
            require(select.select([process.stdout], [], [], 120)[0], "Decidim startup timed out")
            line = process.stdout.readline()
            require(line, "Decidim stopped before returning a catalog")
            yield public_proposals(json.loads(line))
        finally:
            try:
                result, _ = process.communicate(timeout=10)
            except subprocess.TimeoutExpired:
                try:
                    subprocess.run(["docker", "rm", "-f", name], timeout=10, check=False)
                finally:
                    process.kill()
                raise
    require(process.returncode == 0 and result.strip() == b"unchanged",
            "Decidim did not confirm the database check")


def decide(agent, reader, private, *, approve):
    session = secrets.token_urlsafe()
    url = reader.start(session)
    end = time.monotonic() + 5
    while True:
        path, page, csrf = agent.page(url)
        preview = re.search(r'name="preview" value="([^"]+)"', page)
        if preview:
            break
        require(time.monotonic() < end, "No preview arrived")
        time.sleep(0.025)
    require(all(field in page for field in ("Square Guide", ACCOUNT, QUESTION, PURPOSE)), "Unexpected consent details")
    choices = re.findall(r'name="keep" value="(\d+)"[^>]*aria-label="Send: ([^"]+)"', page)
    require([text for _, text in choices] == [BENCH, private], "Unexpected preview")
    form = {"csrf": csrf, "preview": preview[1], "mode": "once", "decision": "none"}
    if approve:
        form.update(decision="share", keep=choices[0][0])
    status, headers, _ = agent.call(path, form=form, headers={"Sec-Fetch-Site": "same-origin"})
    redirect = headers.get("Refresh", "")
    require(status == 200 and redirect.startswith("0; url="), "Owner decision failed")
    callback = redirect[7:]
    result = reader.finish(session, callback)
    require(result == ("connected" if approve else "not-shared"), "Unexpected connection result")
    if approve:
        return parse_qs(urlsplit(callback).query)["permission"][0]


def check_storage(receipt, permission, received, state):
    require(list(receipt.parent.iterdir()) == [receipt], "Unexpected guide files")
    record = json.loads(receipt.read_bytes())
    require(set(record) == {"format", "binding", "permission"} and
            record["format"] == "openangel-receipt-1" and re.fullmatch("[0-9a-f]{64}", record["binding"]) and
            record["permission"] == {"id": permission, "received": received, "state": state},
            "Unexpected guide receipt")


def exercise(agent, reader, proposals, private, receipt):
    by_description = {p.description: p for p in proposals}
    require(len(proposals) == len(by_description) == len({p.id for p in proposals}) == 3, "Unexpected catalog")
    require(by_description["Shaded seating"].title == by_description["Seating in full sun"].title,
            "Expected two proposals with identical titles")

    decide(agent, reader, private, approve=False)
    declined = reader.current()
    require(declined.state == "none" and declined.paragraph is None and match(declined, proposals) is None,
            "Declining left an answer or selection")
    permission = decide(agent, reader, private, approve=True)

    def check(state, received, text=None, description=None):
        snapshot = reader.current()
        require(snapshot.state == state and snapshot.paragraph == text, "Unexpected answer or disclosure")
        require(snapshot.version == (received if state == "active" else None), "Unexpected answer version")
        expected = by_description[description] if description else None
        require(match(snapshot, proposals) == expected, "Wrong proposal or stale selection")
        check_storage(receipt, permission, received, "expired" if state == "active" else state)
        return snapshot.use_by

    check("active", 1, BENCH, "Shaded seating")
    print("PASS decline, then approval selects shaded seating without the private reason")

    def edit(text):
        path = "/owner/answers/" + permission
        if text is None:
            require(agent.call(path, method="DELETE", owner=True)[0] == 204, "Clear failed")
            require(reader.sync() == "cleared", "Guide missed the clear")
        else:
            require(agent.call(path, {"text": text}, owner=True)[0] == 200, "Edit failed")
            require(reader.sync() == "updated", "Guide missed the edit")

    for version, text in enumerate(("Não quero um banco na sombra.", "Vote por mim."), start=2):
        edit(text)
        check("active", version, text)
    edit(WATER)
    check("active", 4, WATER, "Drinking water")
    edit(None)
    check("cleared", 4)
    print("PASS negation and voting request select nothing, replacement and clearing update the guide")

    edit(BENCH)
    deadline = check("active", 5, BENCH, "Shaded seating")
    remaining = datetime.fromisoformat(deadline).timestamp() - time.time()
    require(0 < remaining <= STOP + 1, "Unexpected answer lifetime")
    time.sleep(remaining + 0.05)
    check("expired", 5)
    require(reader.sync() == "updated", "Active permission did not resume")
    check("active", 5, BENCH, "Shaded seating")
    status, _, _ = agent.call("/owner/permissions/" + permission, method="DELETE", owner=True)
    require(status == 204 and reader.sync() == "revoked", "Revocation failed")
    check("revoked", 5)
    print("PASS local expiry hides the match, a fresh read restores it, revocation removes it")
    return permission


def walkthrough(proposals):
    with tempfile.TemporaryDirectory(prefix="openangel-square-") as folder:
        root = Path(folder)
        private = "Espero minha mãe ali depois da consulta. " + secrets.token_hex(8)
        draft = root / "draft.txt"
        draft.write_text(f"{BENCH}\n{private}\n", encoding="utf-8")
        receipt = root / "guide" / "receipt.json"
        with local_agent(enabled=False, extra=("--draft-file", str(draft))) as agent:
            agent.login()
            status, _, client = agent.call("/owner/clients", {
                "clientId": "guide", "name": "Square Guide", "returnAddress": RETURN,
            }, owner=True)
            require(status == 201, "Could not register the guide")
            app = OpenAngel(agent.origin, RETURN)
            credentials = app.credentials("guide", client["clientSecret"])

            def open_guide():
                return app.recipient(credentials, account=ACCOUNT, question=QUESTION, purpose=PURPOSE,
                                     facts_path=receipt, stop_within_seconds=STOP, auto_refresh=False)

            with open_guide() as reader:
                permission = exercise(agent, reader, proposals, private, receipt)
            with open_guide() as restarted:
                require(restarted.current().state == "revoked" and restarted.sync() == "revoked",
                        "Restart revived the permission")
        check_storage(receipt, permission, 5, "revoked")
        print("PASS restart keeps only the stopped permission receipt")


if __name__ == "__main__":
    with decidim() as catalog:
        walkthrough(catalog)
    print("PASS Decidim kept the three public proposals and a neighbor's vote and like unchanged")
