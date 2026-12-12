# /// script
# requires-python = ">=3.11"
# dependencies = ["playwright==1.65.3"]
# ///
"""Use both installed company agents through the normal owner and app controls."""

import argparse
import json
import tempfile
from pathlib import Path
from urllib.parse import urlsplit

from playwright.sync_api import Error, expect, sync_playwright
from sdk_check import (
    INITIAL,
    LANGUAGES,
    OMITTED,
    UPDATE,
    author,
    installed,
    no_copy,
    require,
    room,
)


def check(folder, program, language, browser):
    data = folder / language
    mobile = language == "python"
    size = {"width": 390, "height": 844} if mobile else {"width": 1200, "height": 850}
    with author(folder) as agent, room(folder, program, agent.origin, data) as app:
        page = browser.new_page(viewport=size)
        page.set_default_timeout(10000)
        step = "opening the local app"
        events = []
        page.on(
            "response",
            lambda response: events.append((urlsplit(response.url).path.split("/")[1], response.status)),
        )
        try:
            page.goto(app.origin)
            step = "choosing Connect with OpenAngel"
            page.get_by_role("button", name="Connect with OpenAngel").click()
            page.locator("input[name=code]").fill((agent.root / "sign-in-code").read_text().strip())
            step = "signing in"
            page.get_by_role("button", name="Sign in").click()
            expect(page.get_by_text(app.origin + "/return", exact=True)).to_be_visible()
            step = "registering the app"
            page.get_by_role("button", name="Register app").click()
            expect(page.locator("input[name=keep]")).to_have_count(2)
            require(
                not agent.call("/owner/permissions", owner=True)[2]["permissions"], "Unexpected permission."
            )
            step = "excluding a sentence and sharing the preview"
            page.locator("label[for=keep-1]").click()
            expect(page.locator("#keep-1")).not_to_be_checked()
            page.locator("input[name=mode][value=current]").check()
            expect(page.locator(".panel--sends .out.if-something")).to_have_text(INITIAL, use_inner_text=True)
            step = "sharing the selected answer"
            page.get_by_role("button", name="Share", exact=True).click()
            expect(page.locator("section[data-state=active] p")).to_have_text(INITIAL)
            expect(page.get_by_role("heading", level=1)).to_have_text("A forest beneath the waves")
            expect(page).to_have_url(app.origin + "/")
            require(OMITTED not in page.content(), "Excluded sentence reached the browser.")
            require(
                page.evaluate("document.documentElement.scrollWidth <= innerWidth"),
                "The app overflowed the viewport.",
            )
            step = "refreshing the app"
            pid = json.loads((data / "facts.json").read_bytes())["permission"]["id"]
            require(agent.call("/owner/answers/" + pid, {"text": UPDATE}, owner=True)[0] == 200, "Edit failed.")
            page.get_by_role("button", name="Check for updates").click()
            expect(page.locator("section[data-state=active] p")).to_have_text(UPDATE)
            expect(page.get_by_role("heading", level=1)).to_have_text("The night sky from a city roof")
            step = "stopping sharing"
            page.goto(agent.origin + "/permissions/" + pid)
            page.get_by_role("button", name="Stop sharing", exact=True).click()
            page.goto(app.origin)
            page.get_by_role("button", name="Check for updates").click()
            expect(page.locator("section[data-state=revoked] h2")).to_have_text("Sharing has stopped")
            require(UPDATE not in page.locator("body").inner_text(), "An answer survived revocation.")
            no_copy(data)
            print(
                f"PASS {language} at {size['width']}px, registration, consent, selection, update and revocation"
            )
        except Error:
            raise AssertionError(
                f"{language} failed while {step}. Last routes and statuses {events[-8:]}"
            ) from None
        finally:
            page.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--chrome")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="openangel-browser-") as name, sync_playwright() as driver:
        folder = Path(name)
        programs = installed(folder, check_types=False)
        browser = driver.chromium.launch(channel="chrome", executable_path=args.chrome, chromium_sandbox=True)
        try:
            print("Chrome", browser.version)
            for language in LANGUAGES:
                check(folder, programs[language], language, browser)
        finally:
            browser.close()


if __name__ == "__main__":
    main()
