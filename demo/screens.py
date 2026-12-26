import base64
import contextlib
import http.server
import json
import os
import pathlib
import re
import socket
import subprocess
import tempfile
import threading
import time
import urllib.error
import urllib.parse
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parents[1]
QUESTION = "What should we know about your weekday lunch tastes to recommend meals?"
PURPOSE = "Recommend weekday lunches in the Bento app"
ACCOUNT = "ana@mail.example"
DRAFT = ("I like Thai curries and noodle soups for lunch.", "I usually enjoy extra heat.")


def browser_agent_env():
    env = os.environ.copy()
    env.pop("OPENANGEL_TEST_ACTIONS", None)
    return env


class ReturnPage(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        message = b"Back at Bento.\n"
        self.send_response(200)
        self.send_header("Content-Type", "text/plain; charset=utf-8")
        self.send_header("Content-Length", str(len(message)))
        self.end_headers()
        self.wfile.write(message)

    def log_message(self, *_):
        pass


class Bento(http.server.ThreadingHTTPServer):
    address_family = socket.AF_INET6


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *_):
        return None


class Agent:
    def __init__(self, base):
        self.base = base
        self.opener = urllib.request.build_opener(urllib.request.ProxyHandler({}), NoRedirect())
        self.owner = ""
        self.code = ""
        self.cookie = ""

    def call(self, path, status=200, *, method="GET", headers=None, form=None, body=None):
        headers = dict(headers or {})
        if form is not None:
            body = urllib.parse.urlencode(form).encode()
            headers["Content-Type"] = "application/x-www-form-urlencoded"
        elif body is not None:
            body = json.dumps(body).encode()
            headers["Content-Type"] = "application/json"
        request = urllib.request.Request(self.base + path, data=body, headers=headers, method=method)
        try:
            reply = self.opener.open(request, timeout=5)
        except urllib.error.HTTPError as error:
            reply = error
        with reply:
            raw = reply.read().decode()
            if reply.code != status:
                raise RuntimeError(f"{method} {path}: expected {status}, got {reply.code}: {raw}")
            return reply.headers, raw

    def page(self, path, status=200):
        return self.call(path, status, headers={"Cookie": self.cookie})[1]

    def ask(self, token):
        _, raw = self.call("/openangel/permissions", 201, method="POST",
                           headers={"Authorization": f"Bearer {token}"},
                           body={"question": QUESTION, "purpose": PURPOSE, "account": ACCOUNT,
                                 "lastsSeconds": 2592000, "stopWithinSeconds": 86400})
        return json.loads(raw)["request"]


def save(folder, name, html):
    # Use the adjacent stylesheet when a saved page opens from disk.
    html = html.replace('href="/screen.css"', 'href="./screen.css"')
    (folder / f"{name}.html").write_text(html, encoding="utf-8")


def show_screens(agent, folder, bento_port):
    address = f"http://[::1]:{bento_port}/agent/return"
    _, raw = agent.call("/owner/clients", 201, method="POST",
                        headers={"Authorization": f"Bearer {agent.owner}"},
                        body={"clientId": "bento", "name": "Bento", "returnAddress": address})
    secret = json.loads(raw)["clientSecret"]
    basic = base64.b64encode(f"bento:{secret}".encode()).decode()
    _, raw = agent.call("/openangel/token", method="POST", headers={"Authorization": f"Basic {basic}"},
                        form={"grant_type": "client_credentials"})
    token = json.loads(raw)["access_token"]
    handle = agent.ask(token)
    path = f"/openangel/connect/{handle}"

    headers, _ = agent.call(path, 303)
    save(folder, "sign-in", agent.call(headers["Location"])[1])
    headers, _ = agent.call("/sign-in", 303, method="POST", form={"code": agent.code, "next": path})
    if headers["Location"] != path:
        raise RuntimeError("Sign in did not return to the sharing screen.")
    agent.cookie = headers["Set-Cookie"].split(";", 1)[0]
    preview = agent.page(path)
    save(folder, "share", preview)
    csrf = re.search(r'name="csrf" value="([^"]+)"', preview).group(1)
    preview_id = re.search(r'name="preview" value="([^"]+)"', preview).group(1)

    def press(decision, mode):
        return agent.call(path, method="POST",
                          headers={"Cookie": agent.cookie, "Sec-Fetch-Site": "same-origin",
                                   "Origin": "null"},
                          form={"csrf": csrf, "preview": preview_id,
                                "decision": decision, "mode": mode, "keep": "0"})

    save(folder, "share-current", press("look", "current")[1])
    headers, html = press("share", "once")
    save(folder, "back", html)
    destination = headers["Refresh"].removeprefix("0; url=")
    parsed = urllib.parse.urlsplit(destination)
    query = urllib.parse.parse_qs(parsed.query)
    permission = query["permission"][0]
    if destination.split("?", 1)[0] != address or query["request"] != [handle]:
        raise RuntimeError("The decision did not return to Bento with the expected identifiers.")
    with agent.opener.open(destination, timeout=5) as response:
        if response.status != 200:
            raise RuntimeError("Bento did not accept the return.")
    _, raw = agent.call(f"/openangel/permissions/{permission}?request={handle}",
                        headers={"Authorization": f"Bearer {token}"})
    if json.loads(raw)["answer"]["text"] != DRAFT[0]:
        raise RuntimeError("Bento did not read the selected text.")
    save(folder, "after-once", agent.page(f"/permissions/{permission}"))
    save(folder, "home", agent.page("/"))
    save(folder, "nothing", agent.page(path, 404))
    _, css = agent.call("/screen.css")
    # On the real page the two buttons appear after one second. The pictures are taken before that.
    css += ".btn{animation:none}\n"
    (folder / "screen.css").write_text(css, encoding="utf-8")
    return f"{agent.base}/openangel/connect/{agent.ask(token)}"


def listen_address(process, log):
    for _ in range(200):
        text = log.read_text(encoding="utf-8")
        found = re.search(r"^Listening on (127\.0\.0\.1:\d+)$", text, re.MULTILINE)
        if found:
            return found.group(1)
        if process.poll() is not None:
            raise RuntimeError(text)
        time.sleep(0.025)
    raise RuntimeError("The agent did not start.")


def main():
    os.umask(0o077)
    folder = pathlib.Path(tempfile.mkdtemp(prefix="screens-", dir=ROOT / "target"))
    draft_file = folder / "draft.txt"
    draft_file.write_text("\n".join(DRAFT) + "\n", encoding="utf-8")
    log = folder / "agent.log"
    data = folder / "data"
    args = [ROOT / "target/debug/openangel-agent", "serve", "--listen", "127.0.0.1:0",
            "--data-dir", data, "--draft-file", draft_file]
    with Bento(("::1", 0), ReturnPage) as bento, log.open("w") as output:
        threading.Thread(target=bento.serve_forever, daemon=True).start()
        with subprocess.Popen(args, stdout=output, stderr=output, env=browser_agent_env()) as process:
            try:
                agent = Agent(f"http://{listen_address(process, log)}")
                agent.owner = (data / "owner-token").read_text(encoding="utf-8").strip()
                agent.code = (data / "sign-in-code").read_text(encoding="utf-8").strip()
                link = show_screens(agent, folder, bento.server_address[1])
                subprocess.run(["bash", ROOT / "demo/render-screens.sh", folder], check=True)
                print(f"Saved pages: {folder}", flush=True)
                print(f"Open request: {link}", flush=True)
                print(f"Sign-in code: {agent.code}", flush=True)
                print("Press Ctrl+C to stop the agent and Bento.", flush=True)
                if process.wait() != 0:
                    raise RuntimeError("The personal agent stopped unexpectedly.")
            except KeyboardInterrupt:
                pass
            finally:
                with contextlib.suppress(ProcessLookupError):
                    process.terminate()
                process.wait()
                bento.shutdown()


if __name__ == "__main__":
    main()
