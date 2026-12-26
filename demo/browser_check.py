# /// script
# requires-python = ">=3.10"
# dependencies = ["playwright==1.65.3"]
# ///
"""Exercise the Chrome owner pages and check the answers Bento actually holds."""

import argparse
from contextlib import ExitStack
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import tempfile
from urllib.error import URLError

from playwright.sync_api import Error as BrowserError, expect, sync_playwright

from demo_model import scripted_model
from demo_support import Browser, NOTES, SOUPS, bento_address, require, stop, wait_for
from screens import ACCOUNT, QUESTION, ROOT, browser_agent_env

REMOVED = NOTES[2]
FIRST = " ".join(NOTES[:2])
LASTS = 12
STOP_WITHIN = 8


def start(stack, args, env=None):
    process = subprocess.Popen(args, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env=env)
    stack.callback(stop, process)
    return process


def ready(process, url, expected=200):
    def probe():
        require(process.poll() is None, f"Local service exited with status {process.returncode}.")
        try:
            Browser().fetch(url, expected)
            return True
        except URLError:
            return False

    wait_for("a local service to start", probe)


def recipient_state(path):
    try:
        header, _, text = path.read_text().partition("\n")
        return json.loads(header), text
    except (FileNotFoundError, json.JSONDecodeError):
        return {}, ""


def owner_call(agent, owner_token, path, body=None):
    _, _, reply = Browser().fetch(agent + path, 201 if body is not None else 200,
                                  body=body, headers={"Authorization": f"Bearer {owner_token}"})
    return json.loads(reply)


def submit(page, label):
    button = page.get_by_role("button", name=label, exact=True)
    with page.expect_response(lambda r: r.request.is_navigation_request() and
                              r.request.method == "POST" and r.frame == page.main_frame) as pending:
        button.click()
    status = pending.value.status
    require(200 <= status < 400, f"{label} returned HTTP {status}.")
    return status


def verify_held(path, version, expected):
    def held():
        state, text = recipient_state(path)
        if state.get("held", {}).get("version") != version:
            return False
        require(text == expected, f"Bento held different text at version {version}.")
        return state["id"]

    return wait_for(f"Bento to hold version {version}", held, 2 * LASTS + STOP_WITHIN)


def start_services(folder, stack, go_binary):
    rust = go_binary is None
    data = folder / "owner"
    state_file = folder / "bento-state"
    with socket.socket() as port:
        port.bind(("127.0.0.1", 0))
        listen = f"127.0.0.1:{port.getsockname()[1]}"
    agent = "http://" + listen
    bento_listen = bento_address()
    bento = "http://" + bento_listen
    args = [go_binary or ROOT / "target/debug/openangel-agent", "serve", "--listen", listen, "--data-dir", data]
    if rust:
        endpoint, _ = stack.enter_context(scripted_model(fail_once=False, shared_note=False))
        args.extend(["--draft-endpoint", endpoint, "--draft-model", "browser-fixture"])
    personal = start(stack, args, browser_agent_env())
    ready(personal, agent + "/openangel/permissions/probe", 401)
    owner_token = (data / "owner-token").read_text().strip()
    code = (data / "sign-in-code").read_text().strip() if rust else owner_token
    if rust:
        for note in NOTES[:3]:
            owner_call(agent, owner_token, "/owner/notes", {"text": note})
    secret = owner_call(agent, owner_token, "/owner/clients", {
        "clientId": "bento", "name": "Bento", "returnAddress": bento + "/settings/return",
    })["clientSecret"]
    env = {k: v for k, v in os.environ.items() if not k.startswith(("OA_", "BENTO_"))}
    env.update(OA_PERSONAL_AGENT_URL=agent, OA_CLIENT_ID="bento", OA_CLIENT_SECRET=secret,
               OA_ACCOUNT=ACCOUNT, OA_LASTS_SECONDS=str(LASTS), OA_STOP_WITHIN_SECONDS=str(STOP_WITHIN),
               OA_LISTEN_ADDR=bento_listen, OA_STATE_PATH=str(state_file),
               OA_FACTS_PATH=str(folder / "bento-facts"), BENTO_SCHEDULER="on", BENTO_PAUSE_SECONDS="1")

    def start_bento():
        company = start(stack, ["node", ROOT / "implementations/bento/src/main.ts"], env)
        ready(company, bento + "/settings")
        return company

    company = start_bento()

    def lose_bento_data():
        stop(company)
        for path in folder.glob("bento-*"):
            path.unlink()
        start_bento()

    return agent, bento, owner_token, code, state_file, lose_bento_data


def connect(page, bento):
    page.goto(bento + "/settings")
    page.get_by_role("button", name="Personalize lunches with my agent").click()


def expect_preview(page, text):
    # The page hides a removed sentence with CSS alone.
    preview = page.locator(".panel--sends .out.if-something")
    expect(preview).to_have_text(text, use_inner_text=True, timeout=15000)


def remove_sentence(page):
    expect_preview(page, f"{FIRST} {REMOVED}")
    page.locator(".sentences li", has_text=REMOVED).get_by_text("Remove", exact=True).click()
    expect_preview(page, FIRST)


def share_again(page, bento, older):
    """What Bento asks after it lost its data. The yes ends the older permission."""
    connect(page, bento)
    expect_preview(page, FIRST)
    expect(page.get_by_role("link", name="an answer to this question")).to_have_attribute(
        "href", f"/permissions/{older}")
    submit(page, f"Put back: {REMOVED}")
    remove_sentence(page)
    page.get_by_role("radio", name=re.compile("Keep current", re.I)).check()
    submit(page, "Share")


def check(folder, stack, go_binary, chrome, observations):
    agent, bento, owner_token, code, state_file, lose_bento_data = start_services(folder, stack, go_binary)
    rust = go_binary is None
    driver = stack.enter_context(sync_playwright())
    browser = driver.chromium.launch(channel="chrome", executable_path=chrome, chromium_sandbox=True)
    stack.callback(browser.close)
    observations["chrome"] = browser.version
    page = browser.new_page()
    page.set_default_timeout(15000)
    connect(page, bento)
    page.locator("input[name=code]").fill(code)
    submit(page, "Sign in")
    expect(page.get_by_text(QUESTION, exact=True)).to_be_visible()
    page.get_by_role("radio", name=re.compile("Keep (it )?current", re.I)).check()
    if rust:
        remove_sentence(page)
    else:
        preview = page.get_by_label("The text that would be sent", exact=False)
        preview.fill(FIRST)
        expect(preview).to_have_value(FIRST)
    observations["share_http"] = submit(page, "Share")
    permission = verify_held(state_file, 1, FIRST)
    observations["bento_v1_matches_preview"] = True

    if rust:
        older = permission
        lose_bento_data()
        share_again(page, bento, older)
        permission = verify_held(state_file, 1, FIRST)
        replaced = [row["by"] for row in owner_call(agent, owner_token, "/owner/history")["entries"]
                    if row["kind"] == "replaced" and row["permission"] == older]
        require(replaced == [permission], "The second yes did not end the older permission.")
        observations["second_yes_ended_the_older_permission"] = True

    page.goto(agent)
    if rust:
        page.get_by_label("Tell your agent").fill(SOUPS)
        submit(page, "Keep this note")

        def waiting():
            page.reload()
            return page.get_by_text("A text is waiting for you", exact=True).count()

        wait_for("the new text to wait for the person", waiting, 2 * LASTS)
        page.locator(f'a[href="/permissions/{permission}"]').click()
        expect(page.get_by_text(SOUPS, exact=True)).to_be_visible()
        require(recipient_state(state_file)[1] == FIRST, "Bento held a text that the person had not sent.")
        observations["bento_waits_for_send"] = True
        submit(page, "Send to Bento")
    else:
        page.get_by_role("textbox", name="New text").fill(SOUPS)
        submit(page, "Use this text from now on")
    require(verify_held(state_file, 2, SOUPS) == permission, "The update belonged to a different permission.")
    observations["bento_v2_matches_update"] = True
    observations["stop_http"] = submit(page, "Stop sharing")

    def revoked():
        state, text = recipient_state(state_file)
        return state.get("id") == permission and state.get("held", {}).get("kind") == "revoked" and text == ""

    wait_for("Bento's scheduled read to clear the held answer", revoked, STOP_WITHIN + 2)
    events = [row for row in owner_call(agent, owner_token, "/owner/history")["entries"]
              if row.get("permission") == permission]
    stop_index = next(i for i, event in enumerate(events) if event["kind"] in {"revoke", "revoked"})
    reads = [row for row in events[stop_index + 1:] if row["kind"] == "read"]
    require(reads and reads[0]["version"] is None, "The first read after Stop must carry no answer.")
    observations["first_read_after_stop_empty"] = True
    observations["bento_cleared_held_text"] = True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--go-agent", type=Path, help="executable for the independently authored Go agent")
    parser.add_argument("--chrome", help="path to the Google Chrome executable (default: installed Chrome channel)")
    options = parser.parse_args()
    binary = options.go_agent.resolve() if options.go_agent else None
    observations = {"agent": "Go" if binary else "Rust", "recipient": "Bento"}
    try:
        agent_binary = binary or ROOT / "target/debug/openangel-agent"
        observations["agent_binary_sha256"] = sha256(agent_binary.read_bytes()).hexdigest()
        with tempfile.TemporaryDirectory(prefix="openangel-browser-") as folder, ExitStack() as stack:
            check(Path(folder), stack, binary, options.chrome, observations)
    except (BrowserError, AssertionError) as error:
        observations["error"] = type(error).__name__ + " while using the browser"
        observations["detail"] = str(error).splitlines()[0].split(" at http")[0]
    except (RuntimeError, OSError) as error:
        observations["error"] = str(error)
    observations["result"] = "fail" if "error" in observations else "pass"
    print(json.dumps(observations, indent=2), flush=True)
    return int(observations["result"] == "fail")


if __name__ == "__main__":
    raise SystemExit(main())
