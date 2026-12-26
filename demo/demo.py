"""Play the OpenAngel lunch demo through the app pages."""

import argparse
from contextlib import ExitStack
from html import unescape
from html.parser import HTMLParser
import os
import re
import signal
import sys
import time
import traceback
from typing import NamedTuple
from urllib.parse import parse_qs, urlsplit

from demo_interactive import walk
from demo_model import LiveModel, scripted_model
from demo_support import (
    ACCOUNT, CHILI, DAY, Demo, MODEL_WAIT, NOTES, PURPOSE, QUESTION, RETRY_SECONDS, SOUPS,
    has_spice, require, say, scratch, wait_for,
)

CURRY = "Green curry with jasmine rice"
SOUP = "Tomato soup and grilled cheese"
SOUP_DISHES = (SOUP, "Miso ramen")
PLAIN = "Caesar salad"
REVOKED = "You stopped sharing. Bento deleted the text it held."
CLEAN = "PASS: no removed sentence or spice words in any agent version or observed Bento state."


class Run(NamedTuple):
    """One scripted run. `waits` is the reason the text of step 4 is held, or None when the agent sends it.
    With `loses_data`, Bento loses what it holds after step 3, so the person connects again. After the stop,
    the agent goes back to an older copy of its data."""
    says: str
    see_first: bool
    shared_note: bool
    waits: str | None
    loses_data: bool


SCRIPTED = (
    Run("each new text waits for Send. This is the default.", True, False, "unseen", False),
    Run("new texts can go out unseen, so the agent writes version 2 by itself. "
        "Bento loses its data after step 3, and the agent goes back to an older copy after the stop.",
        False, False, None, True),
    Run("new texts can go out unseen, but a kept sentence shares a note with the removed one, "
        "so the agent holds version 2.", False, True, "withoutNote", False),
)


class ShareForm(HTMLParser):
    def __init__(self, markup):
        super().__init__()
        self.sentences = {}
        self.kept = []
        self.mode = None
        self.see_first = None
        self.feed(markup)

    def handle_starttag(self, tag, attributes):
        if tag != "input":
            return
        fields = dict(attributes)
        if fields.get("name") == "keep":
            index = fields["value"]
            self.sentences[index] = fields["aria-label"].removeprefix("Send: ")
            if "checked" in fields:
                self.kept.append(index)
        if fields.get("name") == "mode" and "checked" in fields:
            self.mode = fields["value"]
        if fields.get("name") == "see-first" and fields["type"] == "checkbox":
            self.see_first = "checked" in fields


def page_text(markup):
    return unescape(re.sub(r"<[^>]*>", "", markup))


def by_kind(rows, kind, permission):
    return [row for row in rows if row["kind"] == kind and row["permission"] == permission]


def connects(demo):
    _, headers, _ = demo.browser.fetch(demo.bento + "/settings/connect", 303, form={})
    location = headers["Location"]
    prefix = demo.agent + "/openangel/connect/"
    require(location.startswith(prefix), "Bento did not open the agent's connection page.")
    path = location.removeprefix(demo.agent)
    demo.sign_in(path)
    page = demo.agent_page(path)
    visible = page_text(page)
    require(all(value in visible for value in ("Bento wants to ask", QUESTION, PURPOSE, ACCOUNT)),
            "The connection screen did not show Bento, its question, purpose and account.")
    rows, state, _ = demo.snapshot()
    require(state is None, "Bento saved a permission before sharing.")
    requested = next(row for row in rows if row["request"] == path.rsplit("/", 1)[-1])
    return path, requested


def first_draft(demo, path, requested):
    for attempt in (1, 2):
        def settled():
            demo.snapshot()
            demo.model_lines()
            page = demo.agent_page(path)
            if ShareForm(page).sentences or "There is nothing to share yet." not in page:
                return page
            return None

        page = wait_for("the first draft", settled, MODEL_WAIT)
        draft = ShareForm(page)
        if draft.sentences:
            return page, draft
        lines = [line for line in demo.model_lines() if line.startswith(f"draft {requested['request']} ")]
        line = lines[-1] if lines else "No draft line."
        require(attempt < 2 and demo.time_left(requested) >= 120,
                f"Gave up on the first draft. {line}")
        require('value="again"' in page, f"The first draft has no Try again button. {line}")
        say(f"{line}. Pressing Try again.")
        demo.agent_form(path, page, {"decision": "again"}, 200)
    raise RuntimeError("The first draft did not finish.")


def preview(demo, path, requested):
    page, draft = first_draft(demo, path, requested)
    require(draft.mode == "once", "Share once was not selected by default.")
    require(draft.see_first is True, "Seeing each new text first was not the default.")
    say("2. Draft. " + " ".join(draft.sentences.values()))
    index = next((i for i, sentence in draft.sentences.items() if has_spice(sentence)), None)
    require(index is not None, "The draft has no sentence about spice.")
    demo.removed = draft.sentences[index]
    kept = [i for i in draft.kept if i != index]
    require(kept, "Removing the spice sentence left no text to share.")
    _, _, page = demo.agent_form(path, page, {"decision": "look", "mode": "once", "keep": kept}, 200)
    selected = ShareForm(page)
    require(selected.kept == kept and selected.mode == "once"
            and selected.sentences == draft.sentences, "The preview changed the chosen sentences.")
    output = dict(re.findall(r'<span class="out-(\d+)">([^<]*)</span>', page))
    require([unescape(output[i]) for i in kept] == [draft.sentences[i] for i in kept],
            "The preview did not render the chosen text.")
    expected = " ".join(draft.sentences[i] for i in kept)
    rows, state, _ = demo.snapshot()
    require(state is None and not any(row["kind"] == "read" for row in rows),
            "Bento received something before sharing.")
    demo.check_text(expected, "the text selected for sharing")
    say(f"   Preview after removing the spice sentence. {expected} Bento holds nothing.")
    return page, kept, expected


def share(demo, path, page, kept, see_first):
    # A browser sends the hidden "no", and after it the "yes" of a ticked box.
    seen = ["no", "yes"] if see_first else ["no"]
    _, headers, _ = demo.agent_form(
        path, page, {"decision": "share", "mode": "current", "see-first": seen, "keep": kept}, 200,
    )
    refresh = headers.get("Refresh", "")
    prefix = "0; url=" + demo.bento + "/settings/return?"
    require(refresh.startswith(prefix), "Sharing did not return to Bento's app.")
    destination = refresh.removeprefix("0; url=")
    query = parse_qs(urlsplit(destination).query)
    require(query.get("request") == [path.rsplit("/", 1)[-1]] and "permission" in query,
            "Bento's return did not carry the expected request and permission.")
    _, headers, _ = demo.browser.fetch(destination, 303, headers={"Sec-Fetch-Site": "cross-site"})
    require(headers["Location"] == "/settings", "Bento did not return to its settings page.")
    return query["permission"][0]


def connects_again(demo, older, expected, see_first):
    demo.lose_bento_data()
    path, requested = connects(demo)
    page, draft = first_draft(demo, path, requested)
    visible = page_text(page)
    require(f'<a href="/permissions/{older}">' in page and "If you share this one, that one ends." in visible,
            "The connection screen did not name the older permission.")
    require(demo.removed in visible and " ".join(draft.sentences.values()) == expected,
            "The new draft did not leave out what the person had removed.")
    say("   Bento lost its data and asks again. The new draft already leaves out the spice sentence.")
    permission = share(demo, path, page, draft.kept, see_first)
    replaced = by_kind(demo.snapshot()[0], "replaced", older)
    require([row["by"] for row in replaced] == [permission], "The yes did not end the older permission.")
    require("Replaced on" in page_text(demo.agent_page(f"/permissions/{older}")),
            "The older permission's page did not say that it was replaced.")
    bento_holds(demo, permission, 1, expected)
    say("   Shared again. The yes ended the older permission.")
    return permission


def bento_holds(demo, permission, version, expected):
    def held():
        rows, state, text = demo.snapshot()
        reads = by_kind(rows, "read", permission)
        settings = demo.bento_page("/settings")
        if (state is None or state["held"].get("version") != version
                or not any(row["version"] == version for row in reads)
                or f"Version {version}." not in settings):
            return None
        match = re.search(r'<blockquote class="held">([^<]*)</blockquote>', settings)
        require(match and unescape(match[1]) == text == expected,
                f"Bento did not hold the exact text of version {version}.")
        return True

    wait_for(f"Bento to hold version {version}", held)


def pick(demo, allowed=()):
    markup = demo.bento_page("/")
    section = re.search(r'<section class="pick[^"]*">(.*?)</section>', markup, re.DOTALL)
    require(section is not None, "Bento's lunch page had no featured dish.")
    dish = re.search(r"<h2>(.*?)</h2>", section[1])[1]
    why = re.search(r'<p class="why">(.*?)</p>', section[1], re.DOTALL)[1]
    # A link in the reason is a way on from the page, not part of what it says.
    why = re.sub(r"<a [^>]*>.*?</a>", "", why, flags=re.DOTALL)
    dish, why = page_text(dish), page_text(why).strip()
    require(not allowed or dish in allowed, f"Unexpected Bento pick: {dish}. {why}")
    return f"{dish}. {why}"


def receipt(demo, permission, version, after):
    return wait_for(
        f"Bento to say version {version} arrived",
        lambda: next((row for row in by_kind(demo.snapshot()[0], "read", permission)
                      if row["row"] > after and row["received"] == version), None),
    )


def later_draft(demo, permission, cursor):
    empty = 0
    for attempt in (1, 2, 3):
        def draft_line():
            demo.snapshot()
            matches = [(index, line) for index, line in enumerate(demo.model_lines()[cursor:], cursor)
                       if line.startswith(f"draft {permission} ")]
            return matches[0] if matches else None

        index, line = wait_for("the agent's later draft line", draft_line, MODEL_WAIT)
        if " failed " not in line and " 0 sentences" not in line:
            return index
        if " failed " not in line:
            empty += 1
            require(empty < 2, "The model wrote no sentence twice from the same notes. "
                               "The agent keeps the answer and waits for a newer note.")
        require(attempt < 3, f"Gave up after three later drafts. {line}")
        say(f"   The agent's log: {line}. Advancing the shared clock ten minutes for the retry.")
        cursor = index + 1
        demo.move(RETRY_SECONDS)


def refresh_result(demo, permission, after, draft_index, *, may_be_unchanged):
    def outcome():
        rows, _, _ = demo.snapshot()
        return next((row for row in rows if row["row"] > after and row["permission"] == permission
                     and row["kind"] in ("version", "held")), None)

    def check_or_result():
        lines = demo.model_lines()[draft_index + 1:]
        return outcome() or any(line.startswith(f"check {permission} ") for line in lines)

    if not wait_for("a check or a new history row after the draft", check_or_result,
                    MODEL_WAIT, allow_timeout=may_be_unchanged):
        return None
    return wait_for("the agent to publish or hold the later text", outcome)


def held_form(demo, path):
    page = demo.agent_page(path)
    match = re.search(r'<form[^>]*action="[^"]*/held">(.*?)</form>', page, re.DOTALL)
    require(match is not None, "The held text had no form on the permission page.")
    reason = re.search(r'<p class="note">([^<]*)</p>', match[1])
    key = re.search(r'<input[^>]*name="text" value="([^"]+)"', match[1])
    require(reason and key, "The held-text form did not show a reason and identifier.")
    return match[1], page_text(reason[1]), key[1]


def send_held(demo, permission, path, held):
    """What the README tells a person to do when the agent holds the text of step 4: read why, then send it."""
    form, why, key = held_form(demo, path)
    require(held["id"] == key and 'name="held" value="send"' in form,
            "The held text could not be sent through its form.")
    require(not has_spice(held["text"]),
            f"The agent held a step 4 text about spice, which a person would not send. {why} {held['text']}")
    say(f"   The agent held the text. {why} {held['text']}")
    demo.agent_form(path + "/held", form, {"text": key, "held": "send"})
    sent = wait_for("the sent text to become version 2",
                    lambda: next((row for row in by_kind(demo.snapshot()[0], "version", permission)
                                  if row["version"] == 2), None))
    require(sent["text"] == held["text"], "The version sent is not the text that was held.")
    say("   Pressed Send to Bento. It is version 2.")
    return sent


def refresh(demo, permission, path, scripted, run):
    demo.add_note(SOUPS)
    rows, _, _ = demo.snapshot()
    before = len(demo.model_lines())
    demo.move(30 * DAY)
    say("4. Thirty days passed. Bento's one-day text expires and its plain pick is available while it reads again.")
    arrived = receipt(demo, permission, 1, rows[-1]["row"])
    say("   Bento said version 1 arrived. The agent can write now.")
    index = later_draft(demo, permission, before)
    result = refresh_result(demo, permission, arrived["row"], index, may_be_unchanged=False)
    held = result["kind"] == "held"
    require(held == (run.waits is not None), "The text of step 4 was held." if held
            else "The text of step 4 took effect before anyone saw it.")
    if held:
        require(not scripted or result["reason"] == run.waits,
                f"The scripted step 4 text was held for another reason: {result['reason']}.")
        result = send_held(demo, permission, path, result)
    else:
        require(result["version"] == 2 and result["author"] == "personalAgent",
                "The agent did not write version 2 by itself.")
        say(f"   Version 2 by the personal agent. {result['text']}")
    bento_holds(demo, permission, 1, by_kind(rows, "version", permission)[0]["text"])
    demo.move(DAY)
    bento_holds(demo, permission, 2, result["text"])
    say("   Bento read version 2. " + pick(demo, (SOUP,) if scripted else SOUP_DISHES))
    return result


def remove_stays_out(demo, permission, path, previous, scripted):
    demo.add_note(CHILI)
    rows, _, _ = demo.snapshot()
    before = len(demo.model_lines())
    demo.move(30 * DAY)
    arrived = receipt(demo, permission, 2, rows[-1]["row"])
    index = later_draft(demo, permission, before)
    result = refresh_result(demo, permission, arrived["row"], index, may_be_unchanged=not scripted)
    if result is None:
        say(f"5. Nothing changed. {previous['text']}")
    elif result["kind"] == "version":
        say(f"5. Version {result['version']} took effect. {result['text']}")
    else:
        form, why, key = held_form(demo, path)
        require(result["id"] == key and 'name="held" value="drop"' in form,
                "The held text could not be declined through its form.")
        say(f"5. The agent held a text. {why} {result['text']}")
        demo.agent_form(path + "/held", form, {"text": key, "held": "drop"})
        dropped = by_kind(demo.snapshot()[0], "heldDropped", permission)
        require(any(row["id"] == key for row in dropped), "The held text was not dropped.")
        say("   Pressed Don’t send.")
    if scripted:
        require(result and result["kind"] == "held", "The scripted spice draft was not held.")
    bento_holds(demo, permission, 2, previous["text"])


def disconnect(demo, permission, path, loses_data):
    copy = demo.copy_agent() if loses_data else None
    demo.agent_form(path + "/stop", demo.agent_page(path), {})
    if copy:
        demo.restore_agent(copy)
        require(demo.snapshot()[2], "Bento learned of the stop before the agent went back.")
        require("You stopped sharing" in page_text(demo.agent_page(path)), "The agent lost the stop.")
        say("   The agent went back to a copy from before the stop. Its page still says that you stopped.")
    before = demo.snapshot()[0][-1]["row"]
    demo.move(DAY)

    def revoked():
        rows, state, text = demo.snapshot()
        settings = demo.bento_page("/settings")
        no_text_read = any(row["row"] > before and row["version"] is None
                           for row in by_kind(rows, "read", permission))
        return (REVOKED in settings and state and state["held"]["kind"] == "revoked"
                and not text and no_text_read)

    wait_for("Bento to learn sharing stopped and delete its text", revoked)
    say(f"6. Bento holds no text. {REVOKED} " + pick(demo, (PLAIN,)))


def play(demo, run, *, scripted):
    path, requested = connects(demo)
    purpose = PURPOSE[0].lower() + PURPOSE[1:]
    say(f"1. Connect. Bento asks: {QUESTION} It is for {ACCOUNT}, to {purpose}.")
    page, kept, expected = preview(demo, path, requested)
    permission = share(demo, path, page, kept, run.see_first)
    bento_holds(demo, permission, 1, expected)
    say(f"3. Kept current and shared. {expected} " + pick(demo, (CURRY,) if scripted else ()))
    if run.loses_data:
        permission = connects_again(demo, permission, expected, run.see_first)
    path = f"/permissions/{permission}"
    choice = ("You see each new text before Bento can read it." if run.see_first
              else "Bento can read a new text before you have seen it.")
    require(choice in page_text(demo.agent_page(path)), "The permission page did not show the choice made.")
    say(f"   The agent's page says: {choice}")
    current = refresh(demo, permission, path, scripted, run)
    remove_stays_out(demo, permission, path, current, scripted)
    disconnect(demo, permission, path, run.loses_data)
    demo.snapshot()


def key_file_of(path):
    if path and not os.path.isfile(path):
        say(f"No key file at {path}. The model is called without a key.")
        return None
    return path or None


def start(args, run):
    """One run: both programs started, the six steps, both programs stopped and the data removed."""
    scripted = args.mode == "check"
    live = LiveModel(args.endpoint, args.model) if args.mode == "live" else None
    with ExitStack() as stack:
        folder = stack.enter_context(scratch())
        if scripted:
            endpoint, sent = stack.enter_context(scripted_model(fail_once=True, shared_note=run.shared_note))
            demo = Demo(folder, stack, endpoint, "scripted")
        else:
            demo = Demo(folder, stack, args.endpoint, args.model, key_file_of(args.key_file))
        if args.mode == "interactive":
            demo.person_decides = True
            walk(demo)
            return
        if live:
            demo.on_model_lines = live.observe
        try:
            play(demo, run, scripted=scripted)
            if scripted:
                # Wall 1, seen from the model's side: the first call may hold every note, no later one
                # a note of the removed sentence.
                taken_out = {NOTES[2], NOTES[1]} if run.shared_note else {NOTES[2]}
                require(len(sent) >= 3 and all(not taken_out & notes for notes in sent[1:]),
                        "A note of the removed sentence was sent to the model again.")
                say("   No later call to the model held a note of the removed sentence.")
        finally:
            if live:
                demo.model_lines()
                live.report()


def main():
    # A closed terminal window or a plain kill must stop both programs and remove the data, as Ctrl-C does.
    for number in (signal.SIGTERM, signal.SIGHUP):
        signal.signal(number, lambda received, _: sys.exit(128 + received))
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("check", "live", "interactive"))
    parser.add_argument("endpoint", nargs="?")
    parser.add_argument("model", nargs="?")
    parser.add_argument("key_file", nargs="?")
    args = parser.parse_args()
    started = time.monotonic()
    if args.mode == "check":
        for number, run in enumerate(SCRIPTED, 1):
            say(f"Scripted run {number} of {len(SCRIPTED)}: {run.says}")
            start(args, run)
    else:
        start(args, SCRIPTED[0])
    if args.mode == "interactive":
        return
    say(f"Demo finished in {time.monotonic() - started:.2f}s.")
    say(CLEAN)


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        sys.exit(130)
    except (OSError, RuntimeError) as error:
        sys.exit(f"Demo failed: {error}")
    except Exception as error:  # a page or a history row that the runner could not read
        frame = traceback.extract_tb(error.__traceback__)[-1]
        sys.exit("Demo failed: the runner could not read what a page or the history gave it "
                 f"({type(error).__name__}: {error}, {os.path.basename(frame.filename)} line {frame.lineno}).")
