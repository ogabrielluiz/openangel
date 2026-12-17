"""Replay the frozen comparison through two separate, scripted owner approvals per purpose."""

import json
import re
import secrets
import tempfile
import time
from collections import Counter
from contextlib import ExitStack
from datetime import datetime
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from registration_fixture import local_agent

from compare import CASES, ROUTES, SUGGESTIONS, recorded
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


def view(call, name, state, results=None, index=None, version=None):
    actual = call("view")
    require(actual["state"] == state and actual["version"] == version, name + " has stale state")
    if state == "active":
        require(actual["paragraph"] == CASES[index]["paragraph"], name + " changed the answer")
        require(actual["raw"] == results["as-sent"][name][index], name + " raw mismatch")
        require(actual["local"] == results["aliases"][name][index], name + " alias mismatch")
        return datetime.fromisoformat(actual["useBy"]).timestamp()
    for field in ("paragraph", "raw", "local", "useBy"):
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


def plan(cases):
    groups = {}
    for index, case in enumerate(cases):
        terms = case["question"], case["purpose"]
        if terms in ROUTES:
            groups.setdefault(terms, []).append(index)
    require(len(cases) == 45 and sorted(map(len, groups.values())) == [3, 3, 9, 22],
            "Unexpected supported and skipped case counts")
    require(EXPIRY_TERMS in groups, "Missing expiry control")
    for indexes in groups.values():
        seeds = [i for i in indexes if cases[i]["paragraph"] == BENCH]
        require(len(seeds) == 1, "Expected one bench example per purpose")
        indexes.remove(seeds[0])
        indexes.insert(0, seeds[0])
    return groups


def check_expiry(agent, calls, grants, results, index, version):
    deadlines = []
    for name, call in calls.items():
        require(results["aliases"][name][index], "Expiry control needs a live match")
        change(agent, call, grants[name], "updated", BENCH)
        deadline = view(call, name, "active", results, index, version)
        require(0 < deadline - time.time() <= 6, name + " has an unexpected local deadline")
        deadlines.append(deadline)
    time.sleep(max(0, max(deadlines) - time.time()) + 0.1)
    for name, call in calls.items():
        view(call, name, "expired")
        require(call("sync") == "updated", "Still-valid permission could not resume")
        view(call, name, "active", results, index, version)
    print("PASS both SDKs lost the answer and match at useBy and recovered on read")


def check_survivor(forum, results, index, version):
    require(forum("sync") in ("unchanged", "updated"), "Forum lost access when Orchard was revoked")
    view(forum, "forum", "active", results, index, version)


def replay(agent, clients, terms, indexes, private, results):
    expire = terms == EXPIRY_TERMS
    seed = indexes[0]
    calls, grants = {}, {}
    with tempfile.TemporaryDirectory() as temp:
        with ExitStack() as stack:
            for name, open_reader in (("orchard", studio), ("forum", assembly)):
                folder = Path(temp) / name
                folder.mkdir(mode=0o700)
                config = dict(clients[name], question=terms[0], purpose=terms[1],
                              canonical=ROUTES[terms], stop=5 if expire else 30)
                calls[name] = stack.enter_context(open_reader(config, folder))
                view(calls[name], name, "none")
                grants[name] = consent(agent, name, calls[name], terms, BENCH, private)
                view(calls[name], name, "active", results, seed, 1)
            require(grants["orchard"] != grants["forum"], "Approvals shared a permission")
            for version, index in enumerate(indexes[1:], 2):
                for name, call in calls.items():
                    change(agent, call, grants[name], "updated", CASES[index]["paragraph"])
                    view(call, name, "active", results, index, version)

            version = len(indexes)
            if expire:
                version += 1
                check_expiry(agent, calls, grants, results, seed, version)

            version += 1
            for name, call in calls.items():
                change(agent, call, grants[name], "cleared")
                view(call, name, "cleared")
                change(agent, call, grants[name], "updated", BENCH)
                view(call, name, "active", results, seed, version)

            change(agent, calls["orchard"], grants["orchard"], "revoked")
            view(calls["orchard"], "orchard", "revoked")
            check_survivor(calls["forum"], results, seed, version)
            change(agent, calls["forum"], grants["forum"], "revoked")
            view(calls["forum"], "forum", "revoked")
        for name, permission in grants.items():
            check_receipt(Path(temp) / name, permission, version)
    print(f"PASS {len(indexes)} entries per SDK, separate approvals, clear and revoke. {terms[1]}")
    return grants, version


def check_revocations(entries, grants, version):
    revoked = {row["permission"]: i for i, row in enumerate(entries) if row["kind"] == "revoked"}
    between = entries[revoked[grants["orchard"]] + 1:revoked[grants["forum"]]]
    require(any(row["kind"] == "read" and row["permission"] == grants["forum"]
                and row["version"] == version for row in between),
            "No successful Forum read between the two revocations")


def check_history(agent, clients, private, groups, approvals):
    entries = []
    after = pages = 0
    while after is not None:
        status, _, page = agent.call(f"/owner/history?after={after}", owner=True)
        require(status == 200 and private not in json.dumps(page), "Unexpected owner history")
        entries.extend(page["entries"])
        pages += 1
        require(page["after"] is None or page["after"] > after, "History did not advance")
        after = page["after"]
    expected = Counter((client, q, p) for client in clients for q, p in groups)
    requested = Counter((row["clientId"], row["question"], row["purpose"])
                        for row in entries if row["kind"] == "requested")
    require(requested == expected, "SDK sent unexpected terms or an extra request")
    for grants, version in approvals:
        check_revocations(entries, grants, version)
    print(f"PASS original requests and independent reads confirmed across {pages} owner history pages")


def main():
    groups = plan(CASES)
    results = recorded()
    with tempfile.TemporaryDirectory() as folder:
        draft = Path(folder) / "draft"
        private = "Detalhe privado " + secrets.token_hex(12) + "."
        draft.write_text(BENCH + "\n" + private + "\n", encoding="utf-8")
        with local_agent(enabled=False, extra=("--draft-file", draft)) as agent:
            agent.login()
            clients = {"orchard": register(agent, "orchard", 8081), "forum": register(agent, "forum", 8082)}
            approvals = [replay(agent, clients, terms, indexes, private, results)
                         for terms, indexes in groups.items()]
            check_history(agent, clients, private, groups, approvals)
    print("PASS 37 answers per app across eight permissions. Eight unsupported contexts skipped locally.")


if __name__ == "__main__":
    main()
