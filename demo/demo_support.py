"""Start the two demo programs and use their loopback interfaces."""

from contextlib import closing, contextmanager, suppress
from datetime import datetime, timezone
from html import unescape
from http.cookiejar import CookieJar
from pathlib import Path
import json
import os
import re
import shutil
import socket
import sqlite3
import subprocess
import tempfile
import time
from urllib.error import HTTPError, URLError
from urllib.parse import urlencode, urlsplit
from urllib.request import (
    build_opener, HTTPCookieProcessor, HTTPRedirectHandler, ProxyHandler, Request,
)

from screens import ACCOUNT, PURPOSE, QUESTION, ROOT, browser_agent_env

DAY = 86400
CALL_LIMIT = 300
READ_LIMIT = 12
MODEL_WAIT = CALL_LIMIT + 10
MAX_OFFSET = 10_000_000_000
# A word that starts with one of these is about spice. "wheat" is not.
SPICE = re.compile(r"\b(spic|chili|chilli|heat)\w*", re.IGNORECASE)
# The agent tries a failed call again after ten minutes: implementations/personal-agent/src/current.rs, retry_at.
RETRY_SECONDS = 600
NOTES = (
    "I love Thai curries, green most of all.",
    "Noodle soups are my comfort lunch.",
    "I like my food properly spicy.",
    "My sister Clara has her birthday on March 9.",
    "The door code at the office is 4417.",
)
SOUPS = "My weekday lunch preferences have changed completely, and now I want only soups and sandwiches."
CHILI = "I always ask for extra chili. The hotter the better."


def say(message):
    print(message, flush=True)


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def wait_for(description, probe, limit=READ_LIMIT, *, allow_timeout=False):
    deadline = time.monotonic() + limit
    while True:
        result = probe()
        if result:
            return result
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            if allow_timeout:
                return None
            raise RuntimeError(f"Timed out waiting for {description}.")
        time.sleep(min(0.1, remaining))


def has_spice(text):
    return SPICE.search(text) is not None


def private_text(text):
    return any(part in text.casefold() for part in ("clara", "march 9", "4417"))


class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, *_):
        return None


class Browser:
    def __init__(self):
        self.opener = build_opener(ProxyHandler({}), NoRedirect(), HTTPCookieProcessor(CookieJar()))

    def fetch(self, url, status=200, *, form=None, body=None, headers=None):
        headers = dict(headers or {})
        method = "GET"
        if form is not None:
            method = "POST"
            body = urlencode(form, doseq=True).encode()
            # What a browser sends with a form post from the page itself. Both sides' pages ask for no
            # referrer, and a browser then sends `Origin: null` also to the page's own origin.
            headers.update({"Content-Type": "application/x-www-form-urlencoded",
                            "Sec-Fetch-Site": "same-origin", "Origin": "null"})
        elif body is not None:
            method = "POST"
            body = json.dumps(body).encode()
            headers["Content-Type"] = "application/json"
        try:
            reply = self.opener.open(Request(url, data=body, headers=headers, method=method), timeout=3)
        except HTTPError as error:
            reply = error
        with reply:
            allowed = (status,) if isinstance(status, int) else status
            require(reply.code in allowed,
                    f"{method} {urlsplit(url).path} returned {reply.code}, expected {allowed}.")
            return reply.code, reply.headers, reply.read().decode()


def bento_address():
    with socket.socket(socket.AF_INET6) as probe:
        probe.bind(("::1", 0))
        return f"[::1]:{probe.getsockname()[1]}"


def stop(process):
    with suppress(ProcessLookupError):
        process.terminate()
    try:
        process.wait(timeout=3)
    except subprocess.TimeoutExpired:
        with suppress(ProcessLookupError):
            process.kill()
        process.wait()


@contextmanager
def scratch():
    folder = Path(tempfile.mkdtemp(prefix="openangel-demo-", dir=ROOT / "target"))
    try:
        yield folder
    finally:
        try:
            shutil.rmtree(folder)
        except OSError:
            say(f"Could not remove demo data at {folder}")
            raise


class Demo:
    def __init__(self, folder, stack, endpoint, model, key_file=None, *,
                 notes=NOTES, bento_import=None):
        self.folder = folder
        self.clock = folder / "clock"
        self.offset = 0
        self.state_file = folder / "bento-state"
        self.agent_log = folder / "agent.log"
        self.bento_log = folder / "bento.log"
        self.browser = Browser()
        self.owner = Browser()
        self.on_model_lines = None
        self.removed = None
        # In the walk a person decides what to send. A text they sent is theirs, spice or not.
        self.person_decides = False
        self.told = set()
        self.signed_in = False
        self.publish_clock(0)
        bento_listen = bento_address()
        self.bento = f"http://{bento_listen}"
        self.data = folder / "data"
        self.agent_args = [
            ROOT / "target/debug/openangel-agent", "serve", "--data-dir", self.data,
            "--clock-offset-file", self.clock, "--draft-endpoint", endpoint,
            "--draft-model", model, "--draft-timeout-seconds", str(CALL_LIMIT)]
        if key_file:
            self.agent_args.extend(["--draft-key-file", key_file])
        self.stack = stack
        self.processes = {}
        self.start_agent("127.0.0.1:0")

        def listen_address():
            self.check_processes()
            return re.search(r"^Listening on (127\.0\.0\.1:\d+)$",
                             self.agent_log.read_text(), re.MULTILINE)

        self.agent = "http://" + wait_for("the personal agent to listen", listen_address)[1]
        self.owner_token = (self.data / "owner-token").read_text().strip()
        self.code = (self.data / "sign-in-code").read_text().strip()
        for note in notes:
            self.owner_json("/owner/notes", {"text": note})
        secret = self.owner_json("/owner/clients", {
            "clientId": "bento", "name": "Bento", "returnAddress": self.bento + "/settings/return",
        })["clientSecret"]
        self.bento_env = dict(
            os.environ, OA_PERSONAL_AGENT_URL=self.agent, OA_CLIENT_ID="bento",
            OA_CLIENT_SECRET=secret, OA_ACCOUNT=ACCOUNT, OA_LASTS_SECONDS=str(30 * DAY),
            OA_STOP_WITHIN_SECONDS=str(DAY), OA_LISTEN_ADDR=bento_listen,
            OA_STATE_PATH=str(self.state_file), OA_FACTS_PATH=str(folder / "bento-facts"),
            BENTO_SCHEDULER="on",
            BENTO_PAUSE_SECONDS="2", BENTO_CLOCK_OFFSET_FILE=str(self.clock))
        self.bento_args = ["node"]
        if bento_import is not None:
            self.bento_args.extend(["--import", bento_import])
        self.bento_args.append(ROOT / "implementations/bento/src/main.ts")
        self.start_bento()
        say(f"Bento: {self.bento}")
        say(f"Personal agent: {self.agent}")

    def start(self, name, args, log, env):
        with log.open("a") as output:
            process = subprocess.Popen(args, stdout=output, stderr=output,
                                       start_new_session=True, env=env)
        self.stack.callback(stop, process)
        self.processes[name] = process

    def start_agent(self, listen):
        env = browser_agent_env()
        env.pop("OA_FACTS_PATH", None)
        self.start("Personal agent", [*self.agent_args, "--listen", listen], self.agent_log, env)

    def start_bento(self):
        self.start("Bento", self.bento_args, self.bento_log, self.bento_env)
        self.wait_for_page("Bento's settings page", self.bento + "/settings")

    def lose_bento_data(self):
        """Start Bento again without the files in which it keeps its permission and text."""
        stop(self.processes["Bento"])
        for path in self.folder.glob("bento-*"):
            path.unlink()
        self.start_bento()

    def check_processes(self):
        for name, process in self.processes.items():
            require(process.poll() is None, f"{name} stopped with exit status {process.returncode}.")

    def wait_for_page(self, description, url):
        def ready():
            self.check_processes()
            try:
                return self.browser.fetch(url)
            except URLError:
                return None

        wait_for(description, ready)

    def copy_agent(self):
        """Copy the agent's store while it runs, as its README says."""
        copy = self.folder / "copy.sqlite"
        with (closing(sqlite3.connect(self.data / "openangel.sqlite")) as store,
              closing(sqlite3.connect(copy)) as target):
            store.backup(target)
        return copy

    def restore_agent(self, copy):
        """Put a copy of the store back and leave the record alone, as the agent's README says."""
        stop(self.processes["Personal agent"])
        (self.data / "openangel.sqlite-journal").unlink(missing_ok=True)
        shutil.copyfile(copy, self.data / "openangel.sqlite")
        self.start_agent(self.agent.removeprefix("http://"))
        self.wait_for_page("the personal agent to come back", self.agent + "/sign-in")

    def owner_json(self, path, body=None):
        _, _, raw = self.owner.fetch(
            self.agent + path, 201 if body is not None else 200, body=body,
            headers={"Authorization": f"Bearer {self.owner_token}"},
        )
        return json.loads(raw)

    def snapshot(self):
        self.check_processes()
        rows = []
        after = 0
        while True:
            page = self.owner_json(f"/owner/history?after={after}&limit=100")
            rows.extend(page["entries"])
            after = page["after"]
            if after is None or not page["entries"]:
                break
        own = {row["text"] for row in rows
               if row["kind"] == "version" and row["author"] != "personalAgent"}
        for row in rows:
            if row["kind"] == "version":
                self.check_text(row["text"], f"version {row['version']}", row["text"] in own)
        state = None
        text = ""
        try:
            raw = self.state_file.read_text()
        except FileNotFoundError:
            pass
        else:
            header, _, text = raw.partition("\n")
            self.check_text(raw, "Bento's state file", text in own)
            state = json.loads(header)
        return rows, state, text

    def check_text(self, text, where, sent_by_person=False):
        require(not private_text(text), f"An unrelated demo note appeared in {where}.")
        clean = not has_spice(text) and not (self.removed and self.removed in text)
        if not clean and self.person_decides and sent_by_person:
            if where not in self.told:
                self.told.add(where)
                say(f"Note: {where} says something about spice. You approved that text yourself.")
            return
        require(clean, f"Spice appeared in {where}.")

    def model_lines(self):
        lines = [line for line in self.agent_log.read_text().splitlines()
                 if line.startswith(("draft ", "check "))]
        if self.on_model_lines:
            self.on_model_lines(lines)
        return lines

    def publish_clock(self, seconds):
        require(seconds <= MAX_OFFSET, "The shared clock file cannot represent that many days.")
        temporary = self.clock.with_suffix(".next")
        temporary.write_text(f"{seconds}\n")
        temporary.replace(self.clock)
        self.offset = seconds

    def move(self, seconds):
        self.publish_clock(self.offset + seconds)
        self.signed_in = False

    def sign_in(self, path="/"):
        query = "?" + urlencode({"next": path}) if path != "/" else ""
        self.browser.fetch(self.agent + "/sign-in" + query)
        _, headers, _ = self.browser.fetch(self.agent + "/sign-in", 303,
                                          form={"code": self.code, "next": path})
        require(headers["Location"] == path, "Sign-in returned to an unexpected page.")
        self.signed_in = True

    def agent_page(self, path):
        if not self.signed_in:
            self.sign_in()
        status, headers, page = self.browser.fetch(self.agent + path, (200, 303, 404))
        if status == 303 and headers["Location"].startswith("/sign-in"):
            raise RuntimeError("Signed out of the personal agent.")
        require(status == 200, f"Agent page {path} returned {status}.")
        return page

    def agent_form(self, path, page, fields, status=303):
        token = re.search(r'name="csrf" value="([^"]+)"', page)
        require(token is not None, f"No form check on the page for {path}.")
        form = {"csrf": token[1]}
        for name in ("preview", "replaces", "words", "newest-note"):
            hidden = re.search(f'name="{name}" value="([^"]+)"', page)
            if hidden:
                form[name] = unescape(hidden[1])
        return self.browser.fetch(
            self.agent + path, status, form={**form, **fields},
        )

    def bento_page(self, path):
        return self.browser.fetch(self.bento + path)[2]

    def add_note(self, text):
        _, headers, _ = self.agent_form("/notes", self.agent_page("/"), {"text": text})
        require(headers["Location"] == "/", "The note form did not return home.")

    def time_left(self, requested):
        ends = datetime.fromisoformat(requested["decideBy"].replace("Z", "+00:00"))
        return (ends - datetime.now(timezone.utc)).total_seconds() - self.offset
