"""Exercise one pair of installed SDKs against a private HTTPS personal agent."""

import argparse
from contextlib import ExitStack
from datetime import datetime, timezone
import http.client
import json
import os
from pathlib import Path
import secrets
import selectors
import shutil
import socket
import ssl
import subprocess
import sys
import time
from urllib.parse import urlsplit

from playwright.sync_api import expect

from browser import firefox
from probe import verify
from scenario import CHANGE, QUESTIONS, permitted


class ExerciseError(Exception):
    pass


def require(ok, message):
    if not ok:
        raise ExerciseError(message)


def now():
    return datetime.now(timezone.utc).isoformat()


def timestamp(value):
    return datetime.fromisoformat(value).timestamp()


def submit(page, name):
    page.get_by_role("button", name=name, exact=True).click()


class Trial:
    def __init__(self, work, name, idle_hours):
        self.work = work.resolve()
        self.name = name
        self.idle_hours = idle_hours
        self.root = self.work / name
        self.origin = (self.root / "origin").read_text().strip()
        self.period = 3600 if name == "outage" else 3660
        self.key = (self.root / "login").read_text().strip()
        self.out = self.root / "events.jsonl"
        require(not self.out.exists(), "Use a fresh trial directory.")
        require(self.key and not self.work.stat().st_mode & 0o077, "Use a private directory and an owner code.")
        self.stage = "transport"

    def record(self, event, **fields):
        line = json.dumps(dict(at=now(), event=event, **fields))
        with self.out.open("a") as out:
            print(line, file=out)
        if self.name != "manual" or event == "declined":
            print(line, flush=True)

    def owner_login(self, page):
        page.locator("input[name=code]").fill(self.key)
        submit(page, "Sign in")


class App:
    def __init__(self, trial, name, browser):
        self.trial = trial
        self.name = name
        self.browser = browser
        self.root = trial.root / name
        self.root.mkdir()
        for folder in ("state", "facts"):
            (self.root / folder).mkdir()
        self.receipt = self.root / "facts/receipt.json"
        self.backup = self.root / "backup"
        self.images = trial.root / "screens" / name
        self.images.mkdir(parents=True)
        self.process = None
        self.page = None
        self.origin = None
        self.defaults = None

    def stop(self):
        if self.process and self.process.poll() is None:
            self.process.terminate()
            try:
                self.process.wait(timeout=4)
            except subprocess.TimeoutExpired:
                self.process.kill()
                self.process.wait()
        if self.process:
            self.process.stdout.close()
            self.no_text()
        if self.page and not self.page.is_closed():
            self.page.close()

    def start(self):
        self.trial.stage = self.name + "_start"
        meal = self.name == "meal"
        certs = self.trial.work / "certs"
        program = ["node", "meal.mts"] if meal else [sys.executable, "-I", "-B", "cart.py"]
        access = secrets.token_hex(24)
        (self.root / "access").write_text(access)
        port = str(urlsplit(self.origin).port) if self.origin else "0"
        env = {k: os.environ[k] for k in ("HOME", "PATH", "TMPDIR", "LANG") if k in os.environ}
        env["NODE_EXTRA_CA_CERTS" if meal else "SSL_CERT_FILE"] = str(certs / "test-ca.pem")
        with (self.root / "errors.log").open("ab") as errors:
            self.process = subprocess.Popen(
                [*program, self.trial.origin, self.root, certs, port, str(self.trial.period)],
                env=env, cwd=self.trial.work / "apps", stdout=subprocess.PIPE, stderr=errors,
            )
        with selectors.DefaultSelector() as selector:
            selector.register(self.process.stdout, selectors.EVENT_READ)
            require(selector.select(timeout=15), "App did not start.")
            address = self.process.stdout.readline().decode().strip()
        target = urlsplit(address)
        require(target.scheme == "https" and target.hostname == ("127.0.0.1" if meal else "::1")
                and target.port and self.origin in (None, address), "Unexpected app address.")
        self.origin = address
        tls = ssl.create_default_context(cafile=str(certs / "test-ca.pem"))
        conn = http.client.HTTPSConnection(target.hostname, target.port, timeout=5, context=tls)
        try:
            conn.request("GET", "/view")
            require(conn.getresponse().status == 403, "App view is available without login.")
        finally:
            conn.close()
        self.open_page()
        self.page.locator("#login input").fill(access)
        submit(self.page, "Sign in")
        expect(self.page.locator("section")).to_be_visible()
        (self.root / "access").unlink()

    def open_page(self):
        self.page = self.browser.new_page()
        self.page.set_viewport_size({"width": 1160 if self.name == "meal" else 390, "height": 900})
        require(self.page.goto(self.origin).status == 200, "Could not open the app.")

    def view(self):
        result = self.page.evaluate("""async () => {
            const r = await fetch('/view', {cache:'no-store'});
            if (!r.ok || r.headers.get('cache-control') !== 'no-store') return null;
            return await r.json();
        }""")
        require(result is not None, "Missing application view or no-store.")
        return result

    def check(self, state, version=None):
        self.trial.stage = self.name + "_" + state
        view = self.view()
        require((view["state"], view.get("version")) == (state, version), "Unexpected connection state.")
        expect(self.page.locator("section")).to_have_attribute("data-state", state, timeout=12000)
        rows = view["rows"]
        names = [row[1] for row in rows]
        projection = (view["title"], rows)
        if state == "none":
            self.defaults = projection
        if state == "active":
            require(timestamp(view["until"]) > time.time(), "Past-deadline view.")
            require(view["connected"], "Active view without a permission.")
            if self.name == "meal":
                dish = {1: "Spinach hummus wrap", 2: "Coconut chickpea curry"}[version]
                require(names == [dish, "Mushroom risotto", "Crispy tofu bowl"]
                        and view["title"] == "Lunch in 20 minutes", "Meal preference missing.")
            else:
                ingredient = {1: "Wholewheat tortillas", 2: "Coconut milk"}[version]
                require(names == [ingredient, "Arborio rice", "Free-range eggs"], "Groceries missing.")
        else:
            require(projection == self.defaults and names, "Unexpected standard selection.")
            require(view.get("until") is None, "A deleted version retained its deadline.")
            require(view["connected"] == (state == "expired"), "Unexpected permission after restart.")
        expect(self.page.locator("#title")).to_have_text(view["title"])
        for column, tag in enumerate(("small", "strong", "p", "span")):
            expect(self.page.locator("li " + tag)).to_have_text([r[column] for r in rows], timeout=12000)
        require(self.page.evaluate("document.documentElement.scrollWidth <= innerWidth"), "Page overflow.")
        self.no_text()
        self.trial.record("view", app=self.name, state=state, version=version,
                          use_by=view.get("until"), matched=True)
        return view

    def connect(self, first):
        page = self.page
        self.trial.stage = self.name + "_registration"
        self.check("none")
        submit(page, "Connect with OpenAngel")
        page.wait_for_url(self.trial.origin + "/**")
        if first:
            self.trial.owner_login(page)
        expect(page.get_by_text(self.origin + "/return", exact=True)).to_be_visible()
        submit(page, "Register app")
        self.trial.stage = self.name + "_review"
        expect(page.locator("input[name=keep]")).to_have_count(3)
        expect(page.get_by_text(QUESTIONS[self.name], exact=True).first).to_be_visible()
        require(not self.receipt.exists(), "Registration alone created a receipt.")
        omit = 2 if self.name == "meal" else 1
        page.locator(f"label[for=keep-{omit}]").click()
        expect(page.locator(f"#keep-{omit}")).not_to_be_checked()
        page.locator('input[name="mode"][value="current"]').check()
        # Nobody is at the screen when the new texts are due.
        page.locator('input[name="see-first"][value="yes"]').uncheck()
        expect(page.locator(".panel--sends .out.if-something")).to_have_text(
            permitted(self.name, 1), use_inner_text=True)
        self.trial.record("preview", app=self.name, separate_consent=True, exact=True)
        submit(page, "Share")
        page.wait_for_url(self.origin + "/")
        expect(page.locator("section")).to_have_attribute("data-state", "active")
        self.check("active", 1)
        self.refresh()
        current = self.check("active", 1)
        require(abs(timestamp(current["until"]) - time.time() - self.trial.period) < 8,
                "Wrong answer lifetime.")
        self.permission = self.facts()["id"]
        require(self.facts()["received"] == 1, "Missing version 1 receipt.")
        shutil.copytree(self.root / "state", self.backup)
        self.page.screenshot(path=self.images / "initial.png")

    def facts(self):
        return json.loads(self.receipt.read_bytes())["permission"]

    def no_text(self):
        for folder in (self.root / "state", self.root / "facts", self.backup):
            for path in folder.rglob("*"):
                if path.is_file():
                    raw = path.read_bytes().lower()
                    terms = (b"risotto", b"frittata", b"papaya", b"twenty minutes", b"wraps", b"curries")
                    require(not any(s in raw for s in terms), "Private text reached application storage.")
        require(not (self.root / "errors.log").stat().st_size, "Unexpected application diagnostics.")

    def refresh(self):
        self.trial.stage = self.name + "_sync"
        with self.page.expect_response(lambda r: r.url == self.origin + "/refresh") as result:
            submit(self.page, "Check for updates")
        require(result.value.status == 303, "Refresh failed.")
        self.page.wait_for_load_state("load")
        expect(self.page.locator("section")).to_be_visible()

    def restore(self, terminal, version):
        self.trial.stage = self.name + "_restore"
        self.stop()
        before = self.receipt.read_bytes()
        shutil.rmtree(self.root / "state")
        shutil.copytree(self.backup, self.root / "state")
        self.start()
        self.check("revoked" if terminal else "expired")
        require(self.receipt.read_bytes() == before and self.facts()["received"] == version,
                "Restore changed the current receipt.")
        if not terminal:
            self.refresh()
            self.check("active", version)
        self.trial.record("restore", app=self.name, terminal=terminal, receipt=version)


def revoke(browser, trial, victim, survivor, version, automatic=False):
    trial.stage = "owner_revoke"
    page = browser.new_page()
    permission = "/permissions/" + victim.permission
    page.goto(trial.origin + permission)
    if urlsplit(page.url).path == "/sign-in":
        trial.stage = "owner_sign_in"
        trial.owner_login(page)
        if page.url == trial.origin + "/":
            page.locator(f'a[href="{permission}"]').click()
        expect(page).to_have_url(trial.origin + permission)
        trial.record("signed_in_again", app=victim.name)
        trial.stage = "owner_revoke"
    submit(page, "Stop sharing")
    trial.record("stop", app=victim.name, automatic=automatic)
    if automatic:
        limit = time.monotonic() + 2100
        while victim.view()["state"] != "revoked":
            require(time.monotonic() < limit, "Stopped permission still in use.")
            require(survivor.view()["state"] == "active", "Unrelated permission stopped.")
            time.sleep(4)
        trial.record("automatic_stop", app=victim.name)
    else:
        victim.refresh()
    victim.check("revoked")
    victim.page.screenshot(path=victim.images / "revoked.png")
    survivor.refresh()
    survivor.check("active", version)
    victim.restore(True, version)
    victim.no_text()
    survivor.refresh()
    survivor.check("active", version)
    page.close()


def change_note(trial, browser):
    trial.stage = "edit"
    page = browser.new_page()
    page.goto(trial.origin + "/")
    page.get_by_label("Tell your agent").fill(CHANGE)
    with page.expect_response(lambda r: r.url == trial.origin + "/notes" and r.request.method == "POST") as reply:
        submit(page, "Keep this note")
    require(reply.value.status == 303, "Note was not saved.")
    trial.record("edit")
    page.close()


def check_outage(trial, apps, deadlines):
    trial.stage = "outage"
    target = urlsplit(trial.origin)
    tls = ssl.create_default_context(cafile=str(trial.work / "certs/test-ca.pem"))
    for _ in range(15):
        time.sleep(0.4)
        conn = http.client.HTTPSConnection(target.hostname, target.port, timeout=5, context=tls)
        try:
            conn.request("GET", "/openangel/discovery")
            if conn.getresponse().status == 503:
                break
        finally:
            conn.close()
    else:
        raise ExerciseError("Agent was still reachable.")
    trial.record("offline")
    for app in apps:
        app.refresh()
        view = app.check("active", 1)
        require(timestamp(view["until"]) == deadlines[app.name], "503 moved the deadline.")
    time.sleep(14)
    try:
        with socket.create_connection((target.hostname, target.port), timeout=6):
            raise ExerciseError("The gateway still accepted connections.")
    except (ConnectionRefusedError, TimeoutError):
        trial.record("disconnected")
    for app in apps:
        app.refresh()
        view = app.check("active", 1)
        require(timestamp(view["until"]) == deadlines[app.name], "Failed read moved the deadline.")


def observe(trial, apps, deadlines):
    trial.stage = "scheduled_update"
    outage = trial.name == "outage"
    renewed, expired, updated, sampled = set(), set(), set(), set()
    limit = time.monotonic() + 4350
    heartbeat = time.monotonic() + 600
    checked_expiry = False
    while len(updated) != len(apps):
        require(time.monotonic() < limit, "Automatic update did not arrive.")
        for app in apps:
            name = app.name
            before = time.time()
            view = app.view()
            deadline = deadlines[name]
            if view["state"] == "expired":
                require(outage and view["connected"] and view.get("version") is None
                        and view.get("until") is None, "Unexpected expiry.")
                require(time.time() >= deadline, "Expired too early.")
                if name not in expired:
                    trial.record("expired", app=name, delta_s=round(time.time() - deadline, 3))
                    expired.add(name)
                continue
            require(view["state"] == "active" and view["version"] in (1, 2), "Unexpected state.")
            until = timestamp(view["until"])
            require(until > before, "App returned an expired answer.")
            if view["version"] == 2:
                if name not in updated:
                    trial.record("automatic_update", app=name, version=2, use_by=view["until"])
                    updated.add(name)
            else:
                require(name not in updated, "Version went backwards.")
                if until > deadline and name not in renewed:
                    trial.record("renewed", app=name, use_by=view["until"])
                    renewed.add(name)
                if outage and name not in expired:
                    require(until == deadline, "Unexpected renewal during outage.")
                    if 0 < deadline - before < 2 and name not in sampled:
                        trial.record("before_expiry", app=name, remaining_s=round(deadline - before, 3))
                        sampled.add(name)
        if outage and len(expired) == len(apps) and not checked_expiry:
            for app in apps:
                app.check("expired")
                app.page.screenshot(path=app.images / "expired.png")
            trial.stage = "after_expiry"
            checked_expiry = True
        if time.monotonic() >= heartbeat:
            trial.record("observing", remaining_s=round(limit - time.monotonic()))
            heartbeat += 600
        if len(updated) != len(apps):
            near = any(abs(d - time.time()) < 10 for d in deadlines.values())
            time.sleep(0.2 if near else 4)
    if outage:
        require(checked_expiry and len(sampled) == len(apps), "Missed a deadline observation.")
    else:
        require(len(renewed) == len(apps), "Missing scheduled renewal.")


def leave_tabs_closed(trial, apps):
    trial.stage = "idle"
    blank = apps[0].browser.new_page()
    for app in apps:
        app.page.close()
    trial.record("tabs_closed", hours=trial.idle_hours)
    end = time.monotonic() + trial.idle_hours * 3600
    while (remaining := end - time.monotonic()) > 0:
        time.sleep(min(60, remaining))
        require(all(app.process.poll() is None for app in apps), "An unattended client stopped.")
    trial.record("reopening")
    for app in apps:
        app.open_page()
        app.check("active", 2)
    blank.close()


def timed(trial, browser, apps):
    deadlines = {app.name: timestamp(app.view()["until"]) for app in apps}
    change_note(trial, browser)
    if trial.name == "outage":
        check_outage(trial, apps, deadlines)
    observe(trial, apps, deadlines)
    for app in apps:
        app.check("active", 2)
        app.page.screenshot(path=app.images / "updated.png")
        app.refresh()
        require(app.facts()["received"] == 2, "Missing version 2 receipt.")
    if trial.idle_hours:
        leave_tabs_closed(trial, apps)
    for app in apps:
        app.restore(False, 2)
    if trial.name == "steady":
        revoke(browser, trial, apps[0], apps[1], 2, automatic=True)
    else:
        revoke(browser, trial, apps[1], apps[0], 2)


def both(trial, browser):
    with ExitStack() as stack:
        apps = [App(trial, name, browser) for name in ("meal", "cart")]
        for index, app in enumerate(apps):
            stack.callback(app.stop)
            app.start()
            app.connect(index == 0)
        require(apps[0].permission != apps[1].permission, "Reused a permission.")
        if trial.name == "smoke":
            for app in apps:
                app.restore(False, 1)
            owner = browser.new_page()
            owner.goto(trial.origin + "/")
            submit(owner, "Sign out")
            expect(owner.locator("input[name=code]")).to_be_visible()
            owner.close()
            trial.record("signed_out")
            revoke(browser, trial, apps[0], apps[1], 1)
        else:
            timed(trial, browser, apps)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("work", type=Path)
    parser.add_argument("trial", choices=["smoke", "steady", "outage"])
    parser.add_argument("--idle-hours", type=int, default=0, metavar="N",
                        help="Keep the apps running for N extra hours with both tabs closed (steady only).")
    args = parser.parse_args()
    if not 0 <= args.idle_hours <= 24 or (args.idle_hours and args.trial != "steady"):
        parser.error("Use zero to 24 extra hours on the steady run only.")
    os.umask(0o077)
    trial = Trial(args.work, args.trial, args.idle_hours)
    try:
        ca = trial.work / "certs/test-ca.pem"
        trial.record("transport", tls=verify(trial.origin, ca))
        trial.stage = "browser"
        with firefox(ca) as browser:
            trial.record("browser", version=browser.browser.version)
            both(trial, browser)
            trial.stage = "browser_cleanup"
        trial.record("passed")
    except Exception as error:
        trial.record("failed", stage=trial.stage, kind=type(error).__name__)
        if isinstance(error, ExerciseError):
            print(error, file=sys.stderr)
        raise SystemExit(1) from None


if __name__ == "__main__":
    main()
