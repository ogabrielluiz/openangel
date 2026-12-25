"""Run the Reading Room examples using only the installed SDK packages."""

import argparse
import http.client
import json
import re
import selectors
import shutil
import signal
import subprocess
import sys
import tempfile
from contextlib import contextmanager
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from registration_fixture import ROOT, local_agent

INITIAL = "I like stories about the ocean."
OMITTED = "I collect vintage postcards."
UPDATE = "I like space and the <night> sky."
ACCOUNT = "reader@example.test"
LANGUAGES = ("typescript", "python")


def require(condition, detail):
    if not condition:
        raise AssertionError(detail)


def command(*args, cwd):
    subprocess.run(args, cwd=cwd, check=True)


def installed(folder, *, check_types=True):
    packages = ROOT / "target/sdks"
    command("shasum", "-a", "256", "-c", "SHA256SUMS", cwd=packages)
    source = ROOT / "sdks/examples"
    for name in ("reading-room.html", "room.css", "stories.json", "reading_room.py", "reading-room.mts"):
        shutil.copyfile(source / name, folder / name)
    (folder / "package.json").write_text('{"name":"openangel-demo","private":true,"type":"module"}')
    command(
        "npm",
        "install",
        "--offline",
        "--ignore-scripts",
        "--no-audit",
        "--no-fund",
        "--no-package-lock",
        packages / "openangel-sdk-0.1.0-alpha.2.tgz",
        cwd=folder,
    )
    if check_types:
        modules = ROOT / "sdks/typescript/node_modules"
        command(
            modules / ".bin/tsc",
            "--noEmit",
            "--strict",
            "--module",
            "nodenext",
            "--target",
            "es2024",
            "--lib",
            "esnext",
            "--types",
            "node",
            "--typeRoots",
            modules / "@types",
            "reading-room.mts",
            cwd=folder,
        )
    command("uv", "venv", "--quiet", "--python", sys.executable, "venv", cwd=folder)
    python = folder / "venv/bin/python"
    command(
        "uv",
        "pip",
        "install",
        "--quiet",
        "--no-index",
        "--no-deps",
        "--python",
        python,
        packages / "openangel_sdk-0.1.0a2-py3-none-any.whl",
        cwd=folder,
    )
    return {"typescript": ["node", "reading-room.mts"], "python": [python, "-I", "-B", "reading_room.py"]}


@contextmanager
def room(folder, program, issuer, data, port=0):
    data.mkdir(mode=0o700, exist_ok=True)
    with subprocess.Popen([*program, issuer, data, str(port)], cwd=folder, stdout=subprocess.PIPE) as proc:
        try:
            with selectors.DefaultSelector() as events:
                events.register(proc.stdout, selectors.EVENT_READ)
                require(events.select(timeout=10), "The app did not start in ten seconds.")
                url = proc.stdout.readline().decode().strip()
                require(
                    re.fullmatch(r"http://\[::1\]:\d+", url), "The app did not announce a loopback address."
                )
            yield App(url)
        finally:
            if proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    proc.kill()


class App:
    def __init__(self, origin):
        self.origin = origin
        self.port = urlsplit(origin).port
        self.cookie = None

    def call(self, path, *, post=False, status=200, signed=True, bad_origin=False):
        if path.startswith(self.origin + "/"):
            path = path[len(self.origin) :]
        require(path.startswith("/") and not path.startswith("//"), "The app returned a different address.")
        fields = {}
        if signed and self.cookie:
            fields["Cookie"] = self.cookie
        if post:
            fields["Origin"] = "https://other.example" if bad_origin else self.origin
        conn = http.client.HTTPConnection("::1", self.port, timeout=8)
        try:
            conn.request("POST" if post else "GET", path, headers=fields)
            reply = conn.getresponse()
            require(
                reply.status == status, f"App expected {status}, got {reply.status} on {path.split('?')[0]}."
            )
            require(reply.headers.get("Cache-Control") == "no-store", "App response is cacheable.")
            if reply.headers.get("Set-Cookie"):
                self.cookie = reply.headers["Set-Cookie"].split(";", 1)[0]
            return reply.headers.get("Location") if status == 303 else reply.read().decode()
        finally:
            conn.close()

    def check(self, state, *, sync=False, expected=None):
        if sync:
            require(self.call("/refresh", post=True, status=303) == "/", "Refresh did not return to the app.")
        page = self.call("/")
        require(f'data-state="{state}"' in page, "Expected Reading Room state " + state)
        require(OMITTED not in page, "An unchecked sentence reached the app.")
        if expected:
            require(expected in page, "Missing expected story or escaped answer.")
        if state != "active":
            require(INITIAL not in page and "night" not in page, "The app still renders old text.")

    def start(self):
        return self.call("/connect", post=True, status=303)


def decide(agent, url, *, register=False, approve=True):
    if register:
        path, _, csrf = agent.page(url)
        require(path.startswith("/openangel/register/"), "Expected app registration.")
        form = {"csrf": csrf, "registration": path.split("/")[-1], "decision": "register" if approve else "decline"}
    else:
        path, html, csrf, preview = agent.preview(url)
        require(ACCOUNT in html and INITIAL in html and OMITTED in html, "The consent details changed.")
        first = re.search(r'name="keep" value="(\d+)"', html)
        form = {"csrf": csrf, "preview": preview, "keep": first[1],
                "mode": "current", "decision": "share" if approve else "none"}
        if older := re.search(r'name="replaces" value="([^"]+)"', html):
            form["replaces"] = older[1]
    status, headers, _ = agent.call(path, form=form, headers={"Sec-Fetch-Site": "same-origin"})
    require(status == 200 and headers.get("Refresh", "").startswith("0; url="), "Owner decision failed.")
    return headers["Refresh"][7:]


def no_copy(data):
    for path in data.rglob("*"):
        if path.is_file():
            raw = path.read_bytes()
            for answer in (INITIAL, OMITTED, UPDATE):
                require(answer.encode() not in raw, "App storage contains answer text.")


def exercise(folder, programs, language, agent):
    other = "python" if language == "typescript" else "typescript"
    data = folder / ("data-" + language)
    with room(folder, programs[language], agent.origin, data) as app:
        port = app.port
        app.check("none")
        app.call("/connect", post=True, bad_origin=True, status=403)
        declined = decide(agent, app.start(), register=True, approve=False)
        require(app.call(declined, status=303) == "/", "Declining registration started a question.")
        require(not (data / "client.json").exists(), "Declining registration saved a client.")
        registered = decide(agent, app.start(), register=True)
        app.call(registered, signed=False, status=403)
        app.call(registered + "&iss=fake", status=400)
        question = app.call(registered, status=303)
        require((data / "client.json").stat().st_mode & 0o077 == 0, "The credential file is not private.")
        permissions = agent.call("/owner/permissions", owner=True)[2]["permissions"]
        require(not permissions, "Registration granted personal data.")
        rejected = decide(agent, question, approve=False)
        app.call(rejected, status=303)
        app.check("none")
        returned = decide(agent, app.start())
        permission = parse_qs(urlsplit(returned).query)["permission"][0]
        app.call(returned, signed=False, status=403)
        app.call(returned, status=303)
        app.call(returned, status=303)
        app.check("active", expected="A forest beneath the waves")
        require(INITIAL in app.call("/"), "The app did not render the selected answer.")
        no_copy(data)
    print(
        f"PASS {language} installed package, decline, approval, separate sharing, session and replay controls"
    )
    with room(folder, programs[other], agent.origin, data, port) as app:
        app.check("expired")
        app.check("active", sync=True, expected=INITIAL)
        answer = "/owner/answers/" + permission
        require(agent.call(answer, {"text": UPDATE}, owner=True)[0] == 200, "Owner update failed.")
        app.check("active", sync=True, expected="The night sky from a city roof")
        require("&lt;night&gt;" in app.call("/"), "The answer was not escaped.")
        require(agent.call(answer, method="DELETE", owner=True)[0] == 204, "Owner clearance failed.")
        app.check("cleared", sync=True)
        require(agent.call(answer, {"text": INITIAL}, owner=True)[0] == 200, "Owner resumption failed.")
        app.check("active", sync=True, expected=INITIAL)
        revoke = "/owner/permissions/" + permission
        require(agent.call(revoke, method="DELETE", owner=True)[0] == 204, "Owner revocation failed.")
        app.check("revoked", sync=True)
        no_copy(data)
    with room(folder, programs[language], agent.origin, data, port) as app:
        app.check("revoked")
        snapshot = json.loads((data / "facts.json").read_bytes())["permission"]
        require(snapshot["state"] == "revoked" and snapshot["received"] == 3, "Lost the final receipt.")
    print(f"PASS {language} to {other} and back, recovery, update, clearance, resumption and terminal restart")
    replaced(folder, programs, language, other, agent, data, port)


def replaced(folder, programs, language, other, agent, registered, port):
    """Two copies of one app connect. The first one learns that the second yes ended its permission."""
    copies = [(programs[name], folder / f"{language}-copy-{name}") for name in (language, other)]
    for program, data in copies:
        data.mkdir(mode=0o700)
        shutil.copy(registered / "client.json", data)
        with room(folder, program, agent.origin, data, port) as app:
            app.check("none")
            question = app.start()
            agent.put_back(question, OMITTED)
            app.call(decide(agent, question), status=303)
            app.check("active", expected=INITIAL)
    program, data = copies[0]
    with room(folder, program, agent.origin, data, port) as app:
        app.check("expired")
        app.check("revoked", sync=True)
        no_copy(data)
    states = [row["status"] for row in agent.call("/owner/permissions", owner=True)[2]["permissions"]]
    require(states.count("active") == 1, "The second yes left the older permission active.")
    print(f"PASS {language} deleted its answer after a second yes, given to a {other} copy of the app")


@contextmanager
def author(folder):
    draft = folder / "fictional.txt"
    draft.write_text(INITIAL + "\n" + OMITTED + "\n")
    with local_agent(extra=("--draft-file", str(draft))) as agent:
        yield agent


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--demo", choices=LANGUAGES)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="openangel-installed-") as name:
        folder = Path(name)
        programs = installed(folder)
        if args.demo:
            with (
                author(folder) as agent,
                room(folder, programs[args.demo], agent.origin, folder / "data") as app,
            ):
                print(f"Open {app.origin}/ and choose Connect with OpenAngel.")
                print(f"Sign in to {agent.origin} using the code in {agent.root / 'sign-in-code'}.")
                print(
                    "Use one browser. Press Ctrl+C here to stop and delete these temporary files.", flush=True
                )
                try:
                    signal.pause()
                except KeyboardInterrupt:
                    pass
            return
        for language in LANGUAGES:
            with author(folder) as agent:
                agent.login()
                exercise(folder, programs, language, agent)


if __name__ == "__main__":
    main()
