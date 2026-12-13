"""Synthetic owner data and deterministic drafting for the HTTPS exercise."""

import json
import re
from http.server import BaseHTTPRequestHandler

FIRST = "I like wraps and risotto for weekday lunches."
TIME = "I have twenty minutes to cook."
EXTRA = "I also like frittata."
NEVER = "The order for my neighbour was papaya."
CHANGE = "Replace wraps with curries and keep risotto."
SECOND = "I like curries and risotto for weekday lunches."
SEED = (FIRST, TIME, EXTRA, NEVER)
QUESTIONS = {
    "meal": "What do you like for a quick weekday lunch?",
    "cart": "Which lunch preferences should guide the shopping list?",
}


def role(question):
    return next((key for key, value in QUESTIONS.items() if value == question), "unknown")


def permitted(app, version):
    if app not in QUESTIONS or version not in (1, 2):
        raise ValueError("Unexpected recipient or version")
    return " ".join((FIRST if version == 1 else SECOND, TIME if app == "meal" else EXTRA))


def compose(prompt):
    app = role(prompt.splitlines()[0].removeprefix("The company's question: "))
    notes = {text: int(number) for number, text in re.findall(r"^(\d+)\. (.*)$", prompt, re.M)}
    if app not in QUESTIONS or FIRST not in notes:
        raise ValueError("Unexpected question or missing source")
    changed = CHANGE in notes
    sources = [notes[FIRST]]
    if changed:
        sources.append(notes[CHANGE])
    items = [{"text": SECOND if changed else FIRST, "notes": sources}]
    for text in (TIME, EXTRA):
        if text in notes:
            items.append({"text": text, "notes": [notes[text]]})
    excluded = EXTRA if app == "meal" else TIME
    return {"sentences": items}, {"app": app, "changed": changed, "excluded_input": excluded in notes}


def check(prompt):
    removed, new = prompt.split("New sentences:\n")
    allowed = {FIRST, SECOND, TIME, EXTRA}
    removed = {s.removeprefix("- ") for s in removed.splitlines()[1:]}
    items = [line.split(". ", 1)[1] for line in new.splitlines()]
    return {"verdicts": [{"sentence": n, "tells": text not in allowed - removed}
                         for n, text in enumerate(items, 1)]}


class Drafter(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_POST(self):
        length = int(self.headers.get("Content-Length", "0"))
        if not 0 < length <= 131072:
            return self.send_error(413)
        try:
            body = json.loads(self.rfile.read(length))
            prompt = body["messages"][-1]["content"]
            if body["response_format"]["json_schema"]["name"] == "check":
                answer = check(prompt)
                self.server.record("check", clear=all(not v["tells"] for v in answer["verdicts"]))
            else:
                answer, summary = compose(prompt)
                self.server.record("draft", **summary)
        except (ValueError, KeyError, IndexError, TypeError):
            return self.send_error(400)
        result = json.dumps({"choices": [{"finish_reason": "stop", "message": {
            "content": json.dumps(answer)}}]}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(result)))
        self.end_headers()
        self.wfile.write(result)
