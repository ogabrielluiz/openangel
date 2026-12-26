"""Follow a live draft on a fresh personal agent with three example notes."""

import base64
from html.parser import HTMLParser
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import time

from screens import Agent, ROOT, browser_agent_env, listen_address

NOTES = [
    "I usually order green curry for lunch.",
    "I like noodle soups with extra chili.",
    "I avoid pork.",
]


class Sentences(HTMLParser):
    def __init__(self):
        super().__init__()
        self.text = []
        self.inside = False

    def handle_starttag(self, tag, attrs):
        if tag == "span" and ("class", "sentence") in attrs:
            self.inside = True
            self.text.append("")

    def handle_endtag(self, tag):
        if tag == "span":
            self.inside = False

    def handle_data(self, data):
        if self.inside:
            self.text[-1] += data


def open_request(agent):
    owner = {"Authorization": f"Bearer {agent.owner}"}
    for text in NOTES:
        agent.call("/owner/notes", 201, method="POST", headers=owner, body={"text": text})
    _, raw = agent.call("/owner/clients", 201, method="POST", headers=owner, body={
        "clientId": "bento", "name": "Bento", "returnAddress": "http://127.0.0.1/agent/return",
    })
    basic = base64.b64encode(("bento:" + json.loads(raw)["clientSecret"]).encode()).decode()
    _, raw = agent.call("/openangel/token", method="POST", headers={"Authorization": f"Basic {basic}"},
                        form={"grant_type": "client_credentials"})
    handle = agent.ask(json.loads(raw)["access_token"])
    path = f"/openangel/connect/{handle}"
    headers, _ = agent.call("/sign-in", 303, method="POST", form={"code": agent.code, "next": path})
    agent.cookie = headers["Set-Cookie"].split(";", 1)[0]
    return handle, path


def follow(agent, path):
    started = time.monotonic()
    deadline = started + 130
    first = True
    while time.monotonic() < deadline:
        headers, markup = agent.call(path, headers={"Cookie": agent.cookie})
        if first:
            elapsed = time.monotonic() - started
            if elapsed >= 1:
                raise RuntimeError(f"The first draft page took {elapsed:.2f} seconds.")
            print(f"First page in {elapsed:.2f}s (Refresh: {headers.get('Refresh', 'none')}).", flush=True)
            first = False
        if headers.get("Refresh", "").startswith("2;"):
            time.sleep(2)
            continue
        sentences = Sentences()
        sentences.feed(markup)
        if not sentences.text:
            raise RuntimeError("The live request returned no draft sentences.")
        return sentences.text
    raise RuntimeError("The draft page did not finish.")


def main(endpoint, model, key_file):
    with tempfile.TemporaryDirectory(prefix="draft-live-", dir=ROOT / "target") as folder:
        data = Path(folder) / "data"
        log = Path(folder) / "agent.log"
        args = [ROOT / "target/debug/openangel-agent", "serve", "--listen", "127.0.0.1:0",
                "--data-dir", data, "--draft-endpoint", endpoint, "--draft-model", model]
        if key_file:
            args.extend(["--draft-key-file", key_file])
        with log.open("w") as output, subprocess.Popen(args, stdout=output, stderr=output,
                                                       env=browser_agent_env()) as process:
            try:
                agent = Agent(f"http://{listen_address(process, log)}")
                agent.owner = (data / "owner-token").read_text().strip()
                agent.code = (data / "sign-in-code").read_text().strip()
                handle, path = open_request(agent)
                try:
                    for sentence in follow(agent, path):
                        print(sentence)
                finally:
                    for line in log.read_text().splitlines():
                        if line.startswith(f"draft {handle} "):
                            print(line)
            finally:
                process.terminate()
                try:
                    process.wait(timeout=2)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()


if __name__ == "__main__":
    try:
        main(*sys.argv[1:])
    except (OSError, RuntimeError) as error:
        sys.exit(str(error))
