"""Replay the frozen comparison and a separate expiry control with scripted approvals."""

import json
import re
import secrets
import tempfile
import time
from collections import Counter
from contextlib import ExitStack
from dataclasses import dataclass
from datetime import datetime, timedelta
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from registration_fixture import local_agent

from study import CASES, ROUTES, SUGGESTIONS, recorded
from readers import ACCOUNT, assembly, studio

BENCH = "Quero um banco na sombra."
EXPIRY_TERMS = ("O que falta na praça?", SUGGESTIONS)


def require(ok, message):
    if not ok:
        raise AssertionError(message)


def register(agent, name, port):
    address = f"http://[::1]:{port}/return"
    status, _, result = agent.call("/owner/clients", {
        "clientId": name, "name": name.title(), "returnAddress": address,
    }, owner=True)
    require(status == 201, "Failed to register " + name)
    return dict(address=address, issuer=agent.origin, secret=result["clientSecret"], account=ACCOUNT)


def consent(agent, name, call, terms, first, private):
    url = call("start")
    until = time.monotonic() + 5
    while True:
        path, page, csrf = agent.page(url)
        preview = re.search(r'name="preview" value="([^"]+)"', page)
        if preview:
            break
        require(time.monotonic() < until, "No preview arrived")
        time.sleep(0.025)
    require(all(item in page for item in (name.title(), ACCOUNT, *terms)), "Original terms changed")
    choices = re.findall(r'name="keep" value="(\d+)"[^>]*aria-label="Send: ([^"]+)"', page)
    require([text for _, text in choices] == [first, private], "Unexpected preview")
    form = {"csrf": csrf, "preview": preview[1], "mode": "once", "decision": "share",
            "keep": choices[0][0]}
    status, headers, _ = agent.call(path, form=form, headers={"Sec-Fetch-Site": "same-origin"})
    redirect = headers.get("Refresh", "")
    require(status == 200 and redirect.startswith("0; url="), "Owner approval failed")
    callback = redirect[7:]
    require(call("finish", callback=callback) == "connected", "First read failed")
    return parse_qs(urlsplit(callback).query)["permission"][0]


def change(agent, call, permission, expected, paragraph=None):
    path = "/owner/permissions/" if expected == "revoked" else "/owner/answers/"
    body = {"text": paragraph} if paragraph else None
    status, _, _ = agent.call(path + permission, body, owner=True, method="POST" if body else "DELETE")
    require(status == (200 if body else 204), "Owner change failed")
    require(call("sync") == expected, "SDK missed " + expected)


def active(call, name, answer, version):
    actual = call("view")
    require(actual["state"] == "active" and actual["version"] == version, name + " has stale state")
    require(actual["paragraph"] == answer.text, name + " changed the answer")
    require(actual["raw"] == answer.raw[name], name + " raw mismatch")
    require(actual["local"] == answer.local[name], name + " alias mismatch")
    return datetime.fromisoformat(actual["useBy"])


def empty(call, name, state):
    actual = call("view")
    require(actual["state"] == state, name + " has stale state")
    for field in ("version", "paragraph", "raw", "local", "useBy"):
        require(actual[field] is None, name + " retained " + field)


def check_receipt(folder, permission, version):
    receipt = folder / "receipt.json"
    require(list(folder.iterdir()) == [receipt], "Unexpected files after revocation")
    data = json.loads(receipt.read_bytes())
    require(set(data) == {"format", "binding", "permission"}, "Unexpected receipt fields")
    require(data["format"] == "openangel-receipt-1" and re.fullmatch("[0-9a-f]{64}", data["binding"]),
            "Unexpected receipt format")
    require(data["permission"] == {"id": permission, "received": version, "state": "revoked"},
            "Unexpected data in the receipt")


@dataclass(frozen=True)
class Answer:
    text: str
    raw: dict[str, str | None]
    local: dict[str, str | None]


@dataclass(frozen=True)
class Scenario:
    terms: tuple[str, str]
    canonical: str
    answers: tuple[Answer, ...]
    expiry: bool = False

    @property
    def stop(self):
        return 5 if self.expiry else 30


def rows():
    runs = recorded()
    for i, case in enumerate(CASES):
        raw = {name: ids[i] for name, ids in runs["as-sent"].items()}
        local = {name: ids[i] for name, ids in runs["aliases"].items()}
        yield (case["question"], case["purpose"]), Answer(case["paragraph"], raw, local)


def plan(samples):
    groups = {}
    skipped = 0
    for terms, answer in samples:
        if terms in ROUTES:
            groups.setdefault(terms, []).append(answer)
        else:
            skipped += 1
    require(skipped == 8 and sorted(map(len, groups.values())) == [3, 3, 9, 22],
            "Unexpected supported and skipped case counts")
    scenarios = []
    for terms, answers in groups.items():
        seed, = (answer for answer in answers if answer.text == BENCH)
        rest = (answer for answer in answers if answer.text != BENCH)
        scenarios.append(Scenario(terms, ROUTES[terms], (seed, *rest)))
    control, = (s for s in scenarios if s.terms == EXPIRY_TERMS)
    scenarios.append(Scenario(control.terms, control.canonical, control.answers[:1], expiry=True))
    return scenarios


def check_expiry(calls, deadlines, seed):
    require(all(seed.local.values()), "Expiry control needs live matches")
    time.sleep(max(0, max(deadlines.values()).timestamp() - time.time()) + 0.1)
    for name, call in calls.items():
        empty(call, name, "expired")
        require(call("sync") == "updated", "Still-valid permission could not resume")
        active(call, name, seed, 1)
    print("PASS both SDKs lost the answer and match at useBy and recovered on read")


def check_survivor(forum, seed, version):
    require(forum("sync") in ("unchanged", "updated"), "Forum lost access when Orchard was revoked")
    active(forum, "forum", seed, version)


def replay(agent, clients, scenario, private):
    terms = scenario.terms
    seed = scenario.answers[0]
    calls, grants, deadlines = {}, {}, {}
    with tempfile.TemporaryDirectory() as temp:
        with ExitStack() as stack:
            for name, open_reader in (("orchard", studio), ("forum", assembly)):
                folder = Path(temp) / name
                folder.mkdir(mode=0o700)
                config = dict(clients[name], question=terms[0], purpose=terms[1],
                              canonical=scenario.canonical, stop=scenario.stop)
                calls[name] = stack.enter_context(open_reader(config, folder))
                empty(calls[name], name, "none")
                grants[name] = consent(agent, name, calls[name], terms, seed.text, private)
                deadline = active(calls[name], name, seed, 1)
                if scenario.expiry:
                    require(0 < deadline.timestamp() - time.time() <= 5, name + " has an unexpected deadline")
                    deadlines[grants[name], 1] = deadline
            require(grants["orchard"] != grants["forum"], "Approvals shared a permission")
            if scenario.expiry:
                check_expiry(calls, deadlines, seed)
                version = 1
            else:
                version = replay_answers(agent, calls, grants, scenario.answers)

            change(agent, calls["orchard"], grants["orchard"], "revoked")
            empty(calls["orchard"], "orchard", "revoked")
            check_survivor(calls["forum"], seed, version)
            change(agent, calls["forum"], grants["forum"], "revoked")
            empty(calls["forum"], "forum", "revoked")
        for name, permission in grants.items():
            check_receipt(Path(temp) / name, permission, version)
    if not scenario.expiry:
        print(f"PASS {len(scenario.answers)} entries per SDK, separate approvals, clear and revoke. {terms[1]}")
    return grants, version, deadlines


def replay_answers(agent, calls, grants, answers):
    for version, answer in enumerate(answers[1:], 2):
        for name, call in calls.items():
            change(agent, call, grants[name], "updated", answer.text)
            active(call, name, answer, version)

    restored = len(answers) + 1
    for name, call in calls.items():
        change(agent, call, grants[name], "cleared")
        empty(call, name, "cleared")
        change(agent, call, grants[name], "updated", answers[0].text)
        active(call, name, answers[0], restored)
    return restored


def check_revocations(entries, grants, version):
    revoked = {row["permission"]: i for i, row in enumerate(entries) if row["kind"] == "revoked"}
    require(all(p in revoked for p in grants.values()), "Missing revocation in owner history")
    between = entries[revoked[grants["orchard"]] + 1:revoked[grants["forum"]]]
    require(any(row["kind"] == "read" and row["permission"] == grants["forum"]
                and row["version"] == version for row in between),
            "No successful Forum read between the two revocations")


def check_deadlines(entries, deadlines):
    for (permission, version), deadline in deadlines.items():
        issued = next((row["at"] for row in entries if row["kind"] == "read"
                       and row["permission"] == permission and row["version"] == version), None)
        require(issued, "Missing issuing read in owner history")
        require(deadline == datetime.fromisoformat(issued) + timedelta(seconds=5),
                "Expiry deadline differs from five seconds after the issuing read")


def check_history(agent, clients, private, scenarios, approvals):
    entries = []
    after = pages = 0
    while after is not None:
        status, _, page = agent.call(f"/owner/history?after={after}", owner=True)
        require(status == 200 and private not in json.dumps(page), "Unexpected owner history")
        entries.extend(page["entries"])
        pages += 1
        require(page["after"] is None or page["after"] > after, "History did not advance")
        after = page["after"]
    expected = Counter((client, *run.terms, ACCOUNT, 2592000, run.stop)
                       for client in clients for run in scenarios)
    requested = Counter((row["clientId"], row["question"], row["purpose"], row["account"],
                         row["lastsSeconds"], row["stopWithinSeconds"])
                        for row in entries if row["kind"] == "requested")
    require(requested == expected, "SDK sent unexpected terms or an extra request")
    for grants, version, deadlines in approvals:
        check_revocations(entries, grants, version)
        check_deadlines(entries, deadlines)
    print(f"PASS original requests and independent reads confirmed across {pages} owner history pages")


def main():
    scenarios = plan(rows())
    with tempfile.TemporaryDirectory() as folder:
        draft = Path(folder) / "draft"
        private = "Detalhe privado " + secrets.token_hex(12) + "."
        draft.write_text(BENCH + "\n" + private + "\n", encoding="utf-8")
        with local_agent(enabled=False, extra=("--draft-file", draft)) as agent:
            agent.login()
            clients = {"orchard": register(agent, "orchard", 8081), "forum": register(agent, "forum", 8082)}
            approvals = [replay(agent, clients, run, private) for run in scenarios]
            check_history(agent, clients, private, scenarios, approvals)
    print("PASS 37 answers per app across eight permissions, plus two expiry controls. Eight cases skipped locally.")


if __name__ == "__main__":
    main()
