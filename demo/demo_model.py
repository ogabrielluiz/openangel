"""The loopback model used by the repeatable demo."""

from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
import re
import threading
import time
from urllib.error import URLError

from demo_support import Browser, CHILI, NOTES, SOUPS, require, say


class ScriptedModel(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_POST(self):
        request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        kind = request["response_format"]["json_schema"]["name"]
        prompt = request["messages"][-1]["content"]
        if kind == "check":
            candidates = prompt.split("New sentences:\n", 1)[1].splitlines()
            answer = {"verdicts": [
                {"sentence": index, "tells": "chili" in text.lower()}
                for index, text in enumerate(candidates, 1)
            ]}
        else:
            notes = {text: int(number) for number, text in
                     re.findall(r"^(\d+)\. (.*)$", prompt, re.MULTILINE)}
            self.server.sent.append(set(notes))
            if CHILI in notes:
                choices = (SOUPS, CHILI)
            elif SOUPS in notes:
                if self.server.fail_once:
                    self.server.fail_once = False
                    self.send_error(503)
                    return
                choices = (SOUPS,)
            else:
                choices = tuple(note for note in NOTES[:3] if note in notes)
            answer = {"sentences": [{"text": text, "notes": [notes[text]]} for text in choices]}
            if choices == NOTES[:3] and self.server.shared_note:
                # The sentence about spice also comes from the note about noodle soups.
                answer["sentences"][2]["notes"].append(notes[NOTES[1]])
        body = json.dumps({"choices": [{"finish_reason": "stop", "message": {"content": json.dumps(answer)}}]}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


@contextmanager
def scripted_model(*, fail_once, shared_note):
    """Yields the model's address and the list of what each draft call was sent, as sets of note texts."""
    with ThreadingHTTPServer(("127.0.0.1", 0), ScriptedModel) as server:
        server.fail_once = fail_once
        server.shared_note = shared_note
        server.sent = []
        worker = threading.Thread(target=server.serve_forever)
        worker.start()
        try:
            yield f"http://127.0.0.1:{server.server_port}/v1", server.sent
        finally:
            server.shutdown()
            worker.join()


class LiveModel:
    def __init__(self, endpoint, model):
        self.calls = []
        self.last_finished = None
        self.first_idle = os.environ.get("DEMO_MODEL_IDLE", "unknown")
        require(self.first_idle in ("yes", "no", "unknown"),
                "DEMO_MODEL_IDLE must be yes, no or unknown.")
        health = endpoint.rstrip("/").removesuffix("/v1") + "/health"
        try:
            Browser().fetch(health, (200, 401, 403, 404))
        except (URLError, OSError, RuntimeError) as error:
            raise RuntimeError(f"The model at {endpoint} did not answer its health probe.") from error
        say(f"Model available: {model} at {endpoint}")

    def observe(self, lines):
        for line in lines[len(self.calls):]:
            match = re.search(r" (\d+\.\d+)s \d+ sentences", line)
            finished = time.monotonic()
            idle = self.first_idle
            if self.last_finished is not None:
                idle = "yes" if finished - float(match[1]) - self.last_finished > 600 else "no"
            self.calls.append((line, idle))
            self.last_finished = finished

    def report(self):
        for line, idle in self.calls:
            say(f"Model call: {line}. Idle more than ten minutes before the call: {idle}.")
