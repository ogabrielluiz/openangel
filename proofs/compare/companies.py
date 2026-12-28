"""Compares the two public libraries for companies, in TypeScript and in Python, with the proved program `connecting`.

    python3 compare/companies.py cases CHECKOUT WORK [STORIES]
                                      plays random stories on both libraries, and writes the cases and what each library did.
                                      CHECKOUT is a clean clone of the repository, and WORK is a new folder
    python3 compare/companies.py compare WORK
                                      compares that with WORK/answers, which is what `answer` printed for WORK/cases

A story has what the app does, how time passes, and what the personal agent answers. The libraries run as they are, but their
clock, their timers, the connection to the personal agent and the file for the receipt are the story's own. There are two
kinds of cases. For each read that a library makes, and each time that it makes none when the app asks for one: what the read
carries. And each time that the app looks: what the company has.

A story can set the clock to another time, but not while a read is under way. No library may read between a request and the
return of the browser, so such a read stops the script.
"""
import json, math, random, re, sys, threading
from datetime import datetime, timedelta, timezone
from pathlib import Path
from types import SimpleNamespace

import agents, public

ISSUER, ADDRESS = "http://127.0.0.1:8080", "http://127.0.0.1:8081/return"
START = datetime(2026, 12, 2, 12, tzinfo=timezone.utc)      # time 0 in a case


# ---- The stories. A time is a number of milliseconds. In a reply, @500 is the time half a second after it arrives.

def reply(rng):
    """How long the reply takes, its status or 0 if there is no connection, its body, and what a case calls it."""
    took = rng.choice([0, 0, 1, 50, 250, 500, 1000, 2000])
    active = {"status": "active", "question": "Which food do you like?", "purpose": "To suggest a menu", "askBy": None}
    use_by = rng.choice([-1000, -1, 0, 1, 250, 500, 1000, 1500, 3000, 10_000, 130_000])
    ask_by = rng.choice([None, None, None, use_by, use_by + 1, use_by + 5000])
    text, version = rng.choice(["a", "b", "ab", "é"] * 12 + ["é" * 1000]), rng.randrange(1, 5)
    answer = {"text": text, "version": rng.choice([version] * 9 + [float(version)]), "useBy": f"@{use_by}"}
    good = {**active, "askBy": None if ask_by is None else f"@{ask_by}", "answer": answer}
    match rng.choices(["active", "empty", "revoked", "expired", "unknown", "unusable"], [55, 9, 3, 3, 5, 25])[0]:
        case "active":
            return took, 200, json.dumps(good), f"active x{text.encode().hex()} {version} @{use_by}"
        case "empty":
            return took, 200, json.dumps({**active, "answer": None, "note": "a later version can have more"}), "empty"
        case "revoked" | "expired" as status:
            return took, 200, json.dumps({"status": status, **rng.choice([{}, {"answer": 5}])}), status
        case "unknown":
            return took, 404, "", "unknown"
    wrong = [{**good, "askBy": "soon"}, {**good, "askBy": f"@{use_by - 1}"}, {**good, "answer": "a"}, {**good, "status": "on"}]
    wrong += [{name: value for name, value in good.items() if name != left_out} for left_out in good]
    for name, values in {"text": ["", " ", "a\nb", "a" * 1001, 5], "version": [0, -1, 1.5, "1", True, 2 ** 53, None],
                         "useBy": ["soon", None, 5]}.items():
        wrong += [{**good, "answer": {**answer, name: value}} for value in values]
    body = json.dumps(rng.choice(wrong))
    said = [(0, ""), (500, ""), (503, ""), (401, ""), (302, ""), (200, "{"), (200, "[]")] + 5 * [(200, body)]
    return took, *rng.choice(said), "unusable"


def story(rng):
    def connect():
        """How long the person can decide, and when the browser comes back."""
        return "connect", rng.choice([0, 500, 1000, 1500, 2000, 3000, 5000, 60_000]), rng.choice([0, 0, 0, 500, 1000])
    acts = [connect()]
    for _ in range(rng.randrange(1, 14)):
        match rng.choices(["wait", "look", "sync", "set", "restart", "crash", "connect"], [30, 25, 22, 10, 4, 4, 5])[0]:
            case "wait":
                acts.append(("wait", rng.choice([1, 250, 500, 999, 1000, 1001, 1500, 3000, 61_000])))
            case "set":
                acts.append(("set", rng.choice([-3000, -1000, -500, -1, 1, 500, 1000, 3000])))
            case "crash":
                acts.append(("crash", rng.choice([0, 1, 250, 500])))
            case "connect":
                acts.append(connect())
            case other:
                acts.append((other,))
    # How long a token takes, its status, and for how many seconds the company can use it.
    tokens = [(rng.choice([0, 500, 1000]), rng.choice([200, 200, 500]), rng.choice([1, 2, 3600]))
              for _ in range(rng.randrange(4))]
    return {"acts": [*acts, ("sync",), ("look",)], "replies": [reply(rng) for _ in range(12)], "tokens": tokens}


# ---- The library in Python. company.mjs does the same with the one in TypeScript.

class Crash(BaseException):
    """The company's program stops in the middle of a read."""


class Reply(SimpleNamespace):
    def __enter__(self):
        return self

    def __exit__(self, *_):
        pass


class Player:
    def __init__(self, library, story, say):
        self.library, self.story, self.say = library, story, say
        self.passed, self.set_by = 100_000, 0           # how much time has passed, and by how much the clock was set
        self.timers, self.late, self.running = [], [], None
        self.reading, self.crash_at = False, None
        self.round, self.reads = 0, 0
        self.receipt = self.last = None
        self.events = None                              # what the company has heard since the browser came back

    def now(self):
        return self.passed + self.set_by

    def stamp(self, time):
        return (START + timedelta(milliseconds=time)).isoformat(timespec="milliseconds").replace("+00:00", "Z")

    def fill(self, text, form):
        return re.sub(r"@(-?\d+)", lambda found: form(self.now() + int(found[1])), text)

    def heard(self, event):
        if self.events is not None:
            self.events.append(event)

    def case(self, kind, said, *more):
        if self.events is not None:
            self.say(" ".join(map(str, [kind, self.decide_by, *more, *self.events])), said)

    # -- What the library finds in the place of its clock, its timers, the connection and its file

    def replace(self):
        recipient, wire = self.library._recipient, self.library._wire
        recipient.time = wire.time = SimpleNamespace(time=lambda: (START + timedelta(milliseconds=self.now())).timestamp())
        recipient.threading = SimpleNamespace(**{**vars(threading), "Timer": self.timer, "current_thread": lambda: self.running})
        recipient.ReceiptFile = lambda *_: SimpleNamespace(read=lambda: self.receipt, write=self.write)
        nothing = lambda *_, **__: None
        wire.threading = SimpleNamespace(Timer=lambda *_, **__: SimpleNamespace(start=nothing, cancel=nothing))
        connection = lambda *_, **__: SimpleNamespace(connect=nothing, sock=None, close=nothing, request=self.request,
                                                      getresponse=lambda: self.reply)
        wire.http = SimpleNamespace(client=SimpleNamespace(HTTPConnection=connection, HTTPException=OSError))

    def write(self, receipt):
        self.receipt, self.last = receipt, receipt or self.last

    def timer(self, seconds, run):
        timer = SimpleNamespace(at=self.passed + max(1, math.ceil(seconds * 1000)), run=run)      # as in Node.js
        timer.start = lambda: self.timers.append(timer)
        timer.cancel = lambda: timer in self.timers and self.timers.remove(timer)
        return timer

    def fire(self, timer):
        if self.reading and timer.run.__name__ == "_background":
            self.late.append(timer)                     # it waits for the read that is under way
            return
        before, self.running = self.running, timer
        self.heard(f"clock {self.now()}")
        timer.run()
        self.running = before

    def wait(self, time):
        end = self.passed + time
        while due := [timer for timer in self.timers if timer.at <= end]:
            first = min(due, key=lambda timer: timer.at)
            first.cancel()
            self.passed = max(self.passed, first.at)
            self.fire(first)
        self.passed = max(self.passed, end)

    def request(self, method, path, *_):
        if method == "POST" and path == "/openangel/permissions":
            self.round += 1
            self.events, self.decide_by = None, self.now() + self.lasts
            self.reply = self.answer(201, json.dumps({"request": f"r{self.round}", "decideBy": self.stamp(self.decide_by)}))
            return
        if path == "/openangel/token":
            took, status, lasts = self.story["tokens"].pop(0) if self.story["tokens"] else (0, 200, 3600)
            said, body = None, json.dumps({"access_token": "t", "token_type": "Bearer", "expires_in": lasts})
        else:
            assert self.events is not None, f"it reads {path} before the browser is back"
            self.reads += 1
            read = path.replace(f"/openangel/permissions/p{self.round}?request=r{self.round}", "request")
            read = re.sub(rf"^/openangel/permissions/p{self.round}\?received=(\d+)$", r"received \1", read)
            self.case("asks", read, self.now())
            took, status, body, said = self.story["replies"].pop(0) if self.story["replies"] else (100, 503, "", "unusable")
        self.reading = True
        if self.crash_at is not None and self.crash_at <= self.passed + took:
            self.wait(self.crash_at - self.passed)
            raise Crash
        self.wait(took)
        self.reading = False
        self.heard(f"read {self.fill(said, str)} {self.now()}" if said else f"clock {self.now()}")
        if not status:
            raise ConnectionRefusedError
        self.reply = self.answer(status, self.fill(body, self.stamp))

    def answer(self, status, body):
        return Reply(status=status, length=0, read=lambda _: body.encode())

    # -- What the story does

    def open(self):
        angel = self.library.OpenAngel(ISSUER, ADDRESS)
        self.recipient = angel.recipient(angel.credentials("menu", "secret"), account="Ana", question="Which food do you like?",
                                         purpose="To suggest a menu", facts_path="receipt")

    def call(self, work, *words):
        self.heard(f"clock {self.now()}")
        result = work(*words)
        while self.late:
            self.fire(self.late.pop(0))
        return result

    def connect(self, lasts, back):
        self.lasts = lasts
        try:
            self.call(self.recipient.start, "browser")
        except self.library.OpenAngelError:             # it is connected or trying, it got no token, or time is up already
            return
        self.wait(back)
        self.events = []
        self.call(self.recipient.finish, "browser", f"{ADDRESS}?iss={ISSUER}&request=r{self.round}&permission=p{self.round}")

    def sync(self):
        before = self.reads
        if self.call(self.recipient.sync) != "unreachable" and self.reads == before:
            self.case("asks", "none", self.now())

    def look(self):
        it = self.call(self.recipient.current)
        ours = self.last is not None and self.last.id == f"p{self.round}"
        if it.attempt == "open":
            has = "trying"
        elif it.state == "none" or not ours:            # it can still show an older permission that is over
            has = "unconnected"
        elif it.state == "active":
            use_by = (datetime.fromisoformat(it.use_by) - START) // timedelta(milliseconds=1)
            has = f"holds x{it.paragraph.encode().hex()} {it.version} {use_by} received {self.last.received}"
        else:
            has = f"{'cleared' if it.state == 'cleared' else 'ranOut' if it.connected else 'over'} received {self.last.received}"
        self.case("connecting", has)

    def set(self, by):
        self.set_by += by

    def restart(self):
        """The company knows no longer where the permission stands if a read was under way, or if none had succeeded yet."""
        connected = self.last is not None and self.last.id == f"p{self.round}"
        self.heard("lost" if connected and not self.reading else "abandoned")
        self.timers, self.late, self.running, self.reading, self.crash_at = [], [], None, False, None
        self.open()

    def crash(self, after):
        self.crash_at = self.passed + after
        try:
            self.call(self.recipient.sync)
        except Crash:
            pass
        self.restart()

    def play(self):
        self.replace()
        self.open()
        for act, *numbers in self.story["acts"]:
            getattr(self, act)(*numbers)


def cases(checkout, work, count=40_000):
    about = public.commit(checkout)
    work.mkdir(parents=True)
    rng = random.Random(29)
    (work / "stories").write_text("".join(json.dumps(story(rng)) + "\n" for _ in range(int(count))))
    public.copy(checkout, work, {})
    public.run(work, (Path(__file__).parent / "company.mjs").read_text(), {})
    public.python_library(work)
    import openangel
    with open(work / "stories") as stories, open(work / "cases-python", "w") as asked, open(work / "real-python", "w") as real:
        def say(case, said):
            asked.write(case + "\n")
            real.write(said + "\n")
        for line in stories:
            Player(openangel, json.loads(line), say).play()
    for name in "cases", "real":
        (work / name).write_bytes((work / f"{name}-typescript").read_bytes() + (work / f"{name}-python").read_bytes())
    for library in "typescript", "python":
        about += f"{library}: {agents.tally(work / f'real-{library}')}\n"
    (work / "about").write_text(about)
    print(about, end="")


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["cases", checkout, work, *count]:
            cases(Path(checkout).resolve(), Path(work).resolve(), *count)
        case ["compare", work]:
            sys.exit(agents.compare(Path(work)))
        case _:
            sys.exit(__doc__)
