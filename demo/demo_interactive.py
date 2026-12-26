"""Follow the browser demo and take clock moves from the terminal."""

import os
import re
import select
import sys

from demo_support import CHILI, DAY, RETRY_SECONDS, SOUPS, say


def walk(demo):
    say("Open exactly these addresses.")
    say(f"Sign-in code: {demo.code}")
    say(f"Demo data: {demo.folder}")
    say("1. In Bento's settings, choose “Personalize lunches with my agent.” Sign in with the code.")
    say("   You have fifteen minutes from the click on Personalize to decide.")
    say("2. Remove the sentence about spice and read the exact text Bento would get.")
    say("3. Choose Keep current, leave “Show me each new text first” ticked, and choose Share.")
    say("   In Bento, open Lunch today to see its pick.")
    say(f"4. On your agent's home page enter “{SOUPS}” and keep the note. Type 30 here.")
    say("   When your agent's home page says that a new text is waiting, open Bento there, read the text")
    say("   and choose Send to Bento. Type 1 when prompted, then reload Bento's lunch page.")
    say(f"5. On your agent's home page enter “{CHILI}” and keep the note. Type 30 here.")
    say("   If a new text is waiting on the permission page, choose Don’t send.")
    say("6. Open the agent's permission page and choose Stop sharing. Type 1 when prompted.")
    say("   Reload Bento's settings and lunch pages. Press Ctrl-C here to stop both programs.")

    events = Events(demo)
    terminal = sys.stdin.fileno()
    pending = b""
    while True:
        events.poll()
        readable, _, _ = select.select([terminal], [], [], 0.1)
        if not readable:
            continue
        block = os.read(terminal, 4096)
        if not block:
            return
        pending += block
        while b"\n" in pending:
            line, pending = pending.split(b"\n", 1)
            events.poll()
            events.move(line.strip())


class Events:
    def __init__(self, demo):
        self.demo = demo
        self.last_row = 0
        self.shared = False
        self.revoked = False
        self.received = set()
        self.failures = 0
        self.empty = 0
        self.last_call = 0

    def poll(self):
        rows, _, _ = self.demo.snapshot()
        for row in rows:
            if row["row"] > self.last_row:
                self.event(row)
                self.last_row = row["row"]
        self.model_calls()

    def event(self, row):
        kind = row["kind"]
        if kind == "shared":
            self.shared = True
            self.revoked = False
            self.received.clear()
        elif kind == "read":
            version = row["version"]
            received = row["received"]
            if version is not None:
                say(f"Bento read version {version}.")
            elif self.revoked:
                say("Bento read again after you stopped sharing and received no text.")
            if received and received not in self.received and not self.revoked:
                self.received.add(received)
                say(f"Bento said version {received} arrived. Your agent may write now. "
                    "A draft takes about forty seconds.")
        elif kind == "version" and row["author"] == "personalAgent":
            say(f"Your agent wrote version {row['version']} by itself. "
                "Type 1 to let a day pass: Bento reads again after half a day.")
        elif kind == "held":
            say("A new text is waiting for you. Open Bento on your agent's home page.")
        elif kind == "heldSent":
            say(f"You sent the text as version {row['version']}. "
                "Type 1 to let a day pass: Bento reads again after half a day.")
        elif kind == "heldDropped":
            say("You did not send the text. The answer stays as it was.")
        elif kind == "revoked":
            self.revoked = True
            say("You stopped sharing. Bento does not know until it reads. Type 1.")

    def model_calls(self):
        lines = self.demo.model_lines()
        for line in lines[self.last_call:]:
            if line.startswith("draft r_") and " failed " in line:
                say("The first draft failed. Press Try again on your agent's page.")
            if line.startswith("draft p_"):
                self.later_call(line)
        self.last_call = len(lines)

    def later_call(self, line):
        if " failed " not in line and " 0 sentences" not in line:
            self.failures = 0
            self.empty = 0
            return
        if " failed " not in line:
            self.empty += 1
            if self.empty == 2:
                say("The model wrote no sentence twice from the same notes. "
                    "Your agent keeps the answer and waits for a newer note.")
                return
        self.failures += 1
        if self.failures == 3:
            say("The personal agent's later draft failed three times. The demo is stopping.")
            raise RuntimeError("The agent gave up on a later draft.")
        self.demo.move(RETRY_SECONDS)
        say("The later draft failed. Advanced the shared clock ten minutes for the retry.")

    def move(self, line):
        digits = line.lstrip(b"0")
        if not re.fullmatch(rb"[0-9]+", line) or not digits or len(digits) > 6:
            say("Enter a whole number of days from 1 up that fits the shared clock.")
            return
        if not self.shared:
            say("Share an answer before moving the clock.")
            return
        days = int(digits)
        _, state, _ = self.demo.snapshot()
        try:
            self.demo.move(days * DAY)
        except RuntimeError as error:
            say(str(error))
            return
        whole_days, seconds = divmod(self.demo.offset, DAY)
        extra = f" and {seconds // 60} minutes" if seconds else ""
        say(f"Clock: {whole_days} days{extra} ahead. "
            f"You are signed out of your agent. The code is {self.demo.code}.")
        if days >= 30 and state and state["held"].get("version") == 1 and not self.revoked:
            say("Bento's text ran out because it was good for one day. "
                "Bento is reading again and its pick is the plain one for a moment.")
