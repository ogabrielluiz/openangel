"""A private, single-person agent for the registration and installed SDK tests."""

import http.client
import json
import os
import re
import selectors
import subprocess
import tempfile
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

    def move(self, seconds):
        (self.root / "offset").write_text(str(seconds))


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
            with selectors.DefaultSelector() as selector:
                selector.register(proc.stderr, selectors.EVENT_READ)
                captured = b""
                while selector.select(timeout=5):
                    block = os.read(proc.stderr.fileno(), 4096)
                    if not block:
                        break
                    captured += block
                    match = re.search(rb"Listening on 127[.]0[.]0[.]1:(\d+)\r?\n", captured)
                    if match:
                        yield LocalAgent(root, int(match[1]))
                        return
                raise AssertionError("the personal agent did not start with the selected options")
        finally:
            if proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait()
            proc.stderr.close()
