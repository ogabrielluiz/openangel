"""Reconcile an app trace with the personal agent's HTTPS observations."""

import argparse
from datetime import datetime
from itertools import pairwise
import json
from pathlib import Path


class EvidenceError(ValueError):
    pass


def require(ok, message):
    if not ok:
        raise EvidenceError(message)


def seconds(value):
    time = datetime.fromisoformat(value)
    require(time.tzinfo is not None, "Missing time zone.")
    return time.timestamp()


def at(row):
    return seconds(row["at"])


def select(rows, event, **where):
    return [row for row in rows if row["event"] == event and all(row[k] == v for k, v in where.items())]


def one(rows, event, **where):
    found = select(rows, event, **where)
    require(len(found) == 1, f"Expected one {event} event with {where}.")
    return found[0]


def check_reads(reads, period, version, stopped, victim):
    require(len(reads) >= 3, "Too few reads.")
    previous = None
    for index, row in enumerate(reads):
        require(row["matches"] is True, "The answer differed from the approved text.")
        receipt = row["received"]
        require(receipt == previous and (receipt is None or type(receipt) is int), "Wrong receipt on the wire.")
        terminal = victim and at(row) >= stopped
        if terminal:
            require(index == len(reads) - 1 and row["state"] == "revoked" and row["version"] is None
                    and row["use_by"] is None, "Unexpected read after revocation.")
        else:
            require(row["state"] == "active" and type(row["version"]) is int
                    and row["version"] in (1, 2), "Unexpected read.")
            require((previous or 1) <= row["version"] <= version, "Answer version went backwards.")
            require(period - 6 <= seconds(row["use_by"]) - at(row) <= period + 0.002,
                    "Wrong useBy relative to the gateway's observation.")
            previous = row["version"]
    require(reads[0]["version"] == 1 and previous == version, "Missing permission reads.")
    require(any(r["received"] == 1 for r in reads), "Missing initial receipt.")
    require(any(r["received"] == version and r["state"] == "active" for r in reads),
            "Missing acknowledgement of the last answer.")
    require(at(reads[-1]) > stopped, "No direct evidence after revocation.")
    if victim:
        require(reads[-1]["state"] == "revoked" and at(reads[-1]) < seconds(reads[-2]["use_by"]),
                "Did not observe revocation within the previous use window.")


def check_idle(client, server, hours):
    if not hours:
        require(not select(client, "tabs_closed") and not select(client, "reopening"), "Unexpected idle test.")
        return {}
    start = at(one(client, "tabs_closed", hours=hours))
    end = at(one(client, "reopening"))
    require(end - start >= 3600 * hours - 0.1, "Short idle interval.")
    require(not any(start < at(r) < end for r in client), "App interaction in the idle interval.")
    counts = {}
    for app in ("meal", "cart"):
        reads = select(server, "read", app=app)
        prior = [r for r in reads if at(r) <= start]
        require(prior and prior[-1]["version"] == prior[-1]["received"] == 2,
                "Missing acknowledgement at close.")
        until = seconds(prior[-1]["use_by"])
        count = 0
        for row in (r for r in reads if start < at(r) < end):
            require(row["version"] == 2 and row["received"] == 2 and at(row) < until < seconds(row["use_by"]),
                    "Gap in automatic renewal with the tabs closed.")
            until = seconds(row["use_by"])
            count += 1
        require(count >= hours and until > end, "Missing unattended renewals.")
        reopened = next((v for v in select(client, "view", app=app) if at(v) >= end), None)
        require(reopened and reopened["state"] == "active" and reopened["version"] == 2
                and seconds(reopened["use_by"]) >= until, "Missing renewed answer on reopening.")
        counts[app] = count
    return counts


def check_update(name, client, server, reads, app):
    note = at(one(server, "new_note"))
    require(at(reads[1]) < note, "Missing initial acknowledgement before the edit.")
    refreshed = one(server, "draft", app=app, changed=True)
    require(refreshed["excluded_input"] is False and at(refreshed) > note,
            "Unexpected input to a new draft.")
    delivered = next((r for r in reads if r["version"] == 2), None)
    require(delivered and at(delivered) > at(refreshed), "Missing replacement.")
    elapsed = at(delivered) - at(reads[0])
    require(3600 <= elapsed <= 4360, "Replacement outside the expected deployment window.")
    updated = one(client, "automatic_update", app=app, version=2)
    require(updated["use_by"] == delivered["use_by"] and at(updated) > at(one(client, "edit")),
            "Automatic delivery did not match the wire.")
    require(select(client, "view", app=app, state="active", version=2, use_by=delivered["use_by"]),
            "The scheduled answer did not reach the app.")
    result = {"first_to_second_s": round(elapsed, 3)}
    if name == "steady":
        renewal = one(client, "renewed", app=app)
        require(at(renewal) < at(updated) and any(r["version"] == r["received"] == 1
                and r["use_by"] == renewal["use_by"] and at(r) > note for r in reads),
                "Missing scheduled version 1 renewal.")
        require(not select(client, "expired", app=app), "Unexpected local expiry.")
        return result
    before = one(client, "before_expiry", app=app)
    expired = one(client, "expired", app=app)
    deadline = seconds(reads[1]["use_by"])
    offline = at(one(client, "offline"))
    down = at(one(client, "disconnected"))
    kept = [v for v in select(client, "view", app=app, state="active", version=1) if at(v) > offline]
    require(len(kept) == 2 and at(kept[0]) < down < at(kept[1]) < at(before)
            and all(seconds(v["use_by"]) == deadline for v in kept), "A failed read moved the deadline.")
    require(0 < before["remaining_s"] <= 2 and 0 <= deadline - at(before) <= 2
            and 0 <= at(expired) - deadline <= 2, "Missed expiry.")
    require(abs(at(expired) - deadline - expired["delta_s"]) < 0.02, "Wrong expiry observation time.")
    fallback = select(client, "view", app=app, state="expired")[0]
    require(at(expired) <= at(fallback) < at(one(server, "restarted")) and at(fallback) < at(updated),
            "No verified offline fallback.")
    result["expiry_observed_after_s"] = round(at(expired) - deadline, 3)
    return result


def check_views(client, reads, app, version, victim):
    views = select(client, "view", app=app)
    require(views and views[0]["state"] == "none" and all(v["matched"] is True for v in views),
            "Unexpected browser results.")
    for v in views:
        if v["state"] == "active":
            require(any(r["version"] == v["version"] and r["use_by"] == v["use_by"] for r in reads)
                    and seconds(v["use_by"]) > at(v), "Displayed answer did not match a live read.")
        else:
            require(v["version"] is None and v["use_by"] is None, "Empty view retained answer metadata.")
    preview = one(client, "preview", app=app)
    require(preview["exact"] is True and preview["separate_consent"] is True
            and at(views[0]) < at(preview), "Incomplete preview.")
    require(len(views) >= 3 and at(preview) < at(views[1])
            and (version == 1 or at(views[2]) < at(one(client, "edit")))
            and all(view["version"] == 1 and view["use_by"] == read["use_by"]
                    for view, read in zip(views[1:3], reads[:2], strict=True)),
            "Missing initial answer or acknowledgement in the app.")
    restored = one(client, "restore", app=app, terminal=False, receipt=version)
    prior = [v for v in views if at(v) < at(restored)]
    require(len(prior) > 2 and prior[-2]["state"] == "expired" and prior[-1]["version"] == version,
            "No restart fallback and reread.")
    reread = next(i for i, row in enumerate(reads) if row["use_by"] == prior[-1]["use_by"])
    require(any(row["received"] == version for row in reads[:reread]),
            "Missing acknowledgement before restart.")
    stopped = at(one(client, "stop"))
    require(at(restored) < stopped, "Missing recovery before revocation.")
    after = [v for v in views if at(v) > stopped]
    expected = "revoked" if victim else "active"
    require(len(after) >= 2 and all(v["state"] == expected for v in after), "Wrong post-stop views.")
    if victim:
        final = one(client, "restore", app=app, terminal=True, receipt=version)
        require(at(final) > at(after[-1]), "No terminal restart.")


def check_owner_return(client, name, hours, victim):
    restored = [at(one(client, "restore", app=app, terminal=False)) for app in ("meal", "cart")]
    if hours:
        require(at(one(client, "reopening")) < min(restored), "Expected both restores after reopening.")
    ready = max(restored)
    if name == "smoke":
        signed_out = at(one(client, "signed_out"))
        require(ready < signed_out, "Expected sign-out after both restores.")
        ready = signed_out
    else:
        require(not select(client, "signed_out"), "Unexpected sign-out in a timed test.")
    if name == "smoke" or hours >= 12 or select(client, "signed_in_again"):
        returned = one(client, "signed_in_again")
        require(returned["app"] == victim, "Returned to the wrong permission.")
        require(ready < at(returned) < at(one(client, "stop")), "Expected sign-in before stopping sharing.")


def verify(name, client, server, hours=0):
    timed = name != "smoke"
    version = 2 if timed else 1
    victim = "cart" if name == "outage" else "meal"
    period = 3600 if name == "outage" else 3660
    require(name in {"smoke", "steady", "outage"} and 0 <= hours <= 24 and (not hours or name == "steady"),
            "Unknown scenario.")
    for trace in (client, server):
        require(trace and all(at(x) <= at(y) for x, y in pairwise(trace)), "Empty or unordered trace.")
    require(client[-1] == one(client, "passed") and not select(client, "failed"), "Incomplete app trace.")
    require(one(server, "started") == server[0] and one(client, "browser")["version"], "Missing startup.")
    require(all(r["event"] not in {"gateway_error", "unexpected_read", "cache_error"} for r in server),
            "A gateway check failed.")
    discovery = select(server, "discovery")
    require(len(discovery) >= 3 and all(row["tls"] in ("TLSv1.2", "TLSv1.3")
            for row in [one(client, "transport"), *discovery]), "Missing TLS discovery checks.")
    registrations = select(server, "registered")
    tokens = select(server, "token_issued")
    require(len(registrations) == 2, "Missing registrations.")
    require(len(select(client, "edit")) == len(select(server, "new_note")) == int(timed), "Wrong edit count.")
    require(len(select(server, "draft")) == 2 * version and len(select(server, "check")) == 2 * int(timed)
            and all(c["clear"] is True for c in select(server, "check")), "Unexpected drafts or verdicts.")
    require(all(r["app"] in ("meal", "cart") for r in select(server, "read")), "Unknown recipient.")
    stopped = at(one(server, "revoked"))
    automatic = name == "steady"
    require(one(client, "stop")["app"] == victim and one(client, "stop")["automatic"] is automatic,
            "Wrong revocation test.")
    if automatic:
        require(at(one(client, "automatic_stop", app=victim)) > at(one(client, "stop")), "No automatic stop.")
    if name == "outage":
        off = at(one(server, "offline"))
        up = at(one(server, "restarted"))
        require(up - off >= 3639 and at(one(server, "new_note")) < off < at(one(server, "disconnected")) < up,
                "Missing issuer shutdown and restart.")
        require(len(select(server, "unavailable")) >= 3 and not any(
            off < at(r) < up for r in select(server, "read")), "Unexpected service during outage.")
    else:
        require(not any(r["event"] in {"offline", "disconnected", "restarted", "unavailable"} for r in server),
                "Unexpected outage.")
    report = {"scenario": name, "idle_renewals": check_idle(client, server, hours)}
    check_owner_return(client, name, hours, victim)
    for app, registration in zip(("meal", "cart"), registrations, strict=True):
        initial = one(server, "draft", app=app, changed=False)
        require(initial["excluded_input"] is True, "Initial draft did not include the fact to remove.")
        require(any(at(registration) < at(token) < at(initial) for token in tokens),
                "Missing token between registration and first draft.")
        reads = select(server, "read", app=app)
        check_reads(reads, period, version, stopped, app == victim)
        require(at(initial) < at(reads[0]), "Read before initial draft.")
        check_views(client, reads, app, version, app == victim)
        if app == victim:
            report["stop_to_revoked_read_s"] = round(at(reads[-1]) - stopped, 3)
        report[app] = check_update(name, client, server, reads, app) if timed else {}
        report[app]["successful_reads"] = len(reads)
    return report


def load(path):
    return [json.loads(line) for line in path.read_text().splitlines()]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("scenario", choices=["smoke", "steady", "outage"])
    parser.add_argument("apps", type=Path)
    parser.add_argument("issuer", type=Path)
    parser.add_argument("--idle-hours", type=int, default=0)
    args = parser.parse_args()
    try:
        result = verify(args.scenario, load(args.apps), load(args.issuer), args.idle_hours)
    except (ValueError, TypeError, KeyError, IndexError, OSError, OverflowError) as error:
        detail = str(error) if isinstance(error, EvidenceError) else type(error).__name__
        parser.exit(1, "Evidence check failed. " + detail + "\n")
    print(json.dumps(result, indent=2))
