"""A private, single-person agent for the registration and installed SDK tests."""

import http.client
import json
import os
import re
import selectors
import subprocess
import tempfile
import time
from contextlib import contextmanager
from pathlib import Path
from urllib.parse import urlencode, urlsplit

ROOT = Path(__file__).resolve().parents[1]


class LocalAgent:
    def __init__(self, root, port):
        self.root = root
        self.origin = f"http://127.0.0.1:{port}"
        self.port = port
        self.cookie = None

    def call(self, path, body=None, *, form=None, owner=False, headers=None, method=None):
        data = None
        fields = {}
        if body is not None:
            data = json.dumps(body)
            fields["Content-Type"] = "application/json"
        if form is not None:
            data = urlencode(form)
            fields["Content-Type"] = "application/x-www-form-urlencoded"
        if owner:
            fields["Authorization"] = "Bearer " + (self.root / "owner-token").read_text().strip()
        if self.cookie:
            fields["Cookie"] = self.cookie
        conn = http.client.HTTPConnection("127.0.0.1", self.port, timeout=4)
        try:
            conn.request(method or ("GET" if data is None else "POST"), path, data, fields | (headers or {}))
            reply = conn.getresponse()
            if reply.headers.get("Set-Cookie"):
                self.cookie = reply.headers["Set-Cookie"].split(";", 1)[0]
            content = reply.read().decode()
            if reply.headers.get_content_type() == "application/json":
                content = json.loads(content)
            return reply.status, reply.headers, content
        finally:
            conn.close()

    def login(self, next_path="/"):
        code = (self.root / "sign-in-code").read_text().strip()
        status, headers, _ = self.call("/sign-in", form={"code": code, "next": next_path})
        if status != 303 or headers["Location"] != next_path or not self.cookie:
            raise AssertionError("owner sign-in failed")

    def page(self, url):
        target = urlsplit(url)
        if target.scheme + "://" + target.netloc != self.origin or target.query or target.fragment:
            raise AssertionError("unexpected approval address")
        status, _, html = self.call(target.path)
        if status != 200:
            raise AssertionError(f"approval page returned {status}")
        return target.path, html, re.search('name="csrf" value="([^"]+)"', html)[1]

    def find(self, url, pattern, missing):
        until = time.monotonic() + 5
        while True:
            path, page, csrf = self.page(url)
            if not path.startswith("/openangel/connect/"):
                raise AssertionError("Expected a separate permission question")
            found = re.search(pattern, page)
            if found:
                return path, page, csrf, found
            if time.monotonic() >= until:
                raise AssertionError(missing)
            time.sleep(0.025)

    def preview(self, url):
        path, page, csrf, preview = self.find(url, r'name="preview" value="([^"]+)"', "No preview arrived")
        return path, page, csrf, preview[1]

    def put_back(self, url, removed):
        """A draft from a file cannot leave out what the last answer left out."""
        path, _, csrf, button = self.find(url, r'name="put-back" value="([^"]+)" aria-label="Put back: ([^"]+)"',
                                          "A removed sentence came back by itself")
        form = {"csrf": csrf, "mode": "once", "put-back": button[1]}
        status, _, _ = self.call(path, form=form, headers={"Sec-Fetch-Site": "same-origin"})
        if status != 200 or button[2] != removed:
            raise AssertionError("Could not put the removed sentence back")

    def move(self, seconds):
        (self.root / "offset").write_text(str(seconds))


def wait_for_port(proc, timeout=5):
    deadline = time.monotonic() + timeout
    tail = b""
    with selectors.DefaultSelector() as selector:
        selector.register(proc.stderr, selectors.EVENT_READ)
        while (left := deadline - time.monotonic()) > 0 and selector.select(left):
            block = os.read(proc.stderr.fileno(), 4096)
            if not block:
                try:
                    code = proc.wait(timeout=max(0, deadline - time.monotonic()))
                except subprocess.TimeoutExpired:
                    break
                causes = (
                    (b"is in use", "directory in use"),
                    (b"database is locked", "database locked"),
                    (b"databasebusy", "database locked"),
                    (b"addrinuse", "address in use"),
                    (b"sqlite", "database error"),
                )
                reason = next((label for match, label in causes if match in tail.lower()), "startup failed")
                raise AssertionError(f"Personal agent exit {code} ({reason})")
            tail = (tail + block)[-8192:]
            match = re.search(rb"Listening on 127[.]0[.]0[.]1:(\d+)\r?\n", tail)
            if match:
                return int(match[1])
    raise AssertionError(f"Personal agent timed out after {timeout} seconds")


@contextmanager
def local_agent(enabled=True, *, directory=None, extra=(), program=ROOT / "target/debug/openangel-agent"):
    with tempfile.TemporaryDirectory(prefix="openangel-registration-") as temp:
        root = Path(directory or temp)
        command = [
            str(program),
            "serve",
            "--listen",
            "127.0.0.1:0",
            "--data-dir",
            str(root),
            "--clock-offset-file",
            str(root / "offset"),
            *extra,
        ]
        if enabled:
            command.append("--allow-registration")
        env = {k: v for k, v in os.environ.items() if k != "OPENANGEL_TEST_ACTIONS"}
        proc = subprocess.Popen(command, stderr=subprocess.PIPE, stdout=subprocess.DEVNULL, env=env)
        try:
            yield LocalAgent(root, wait_for_port(proc))
        finally:
            if proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait()
            proc.stderr.close()
