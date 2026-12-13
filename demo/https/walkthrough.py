"""Open three signed-in tabs. The person makes every registration and sharing decision."""

import argparse
from contextlib import ExitStack, contextmanager
import os
from pathlib import Path
import sys

from playwright.sync_api import expect

from browser import firefox
from probe import verify
from run import App, ExerciseError, Trial, require, submit


@contextmanager
def signed_in(trial, browser):
    with ExitStack() as stack:
        owner = browser.new_page()
        owner.goto(trial.origin + "/")
        trial.owner_login(owner)
        expect(owner.get_by_label("Tell your agent")).to_be_visible()
        apps = [App(trial, name, browser) for name in ("meal", "cart")]
        for app in apps:
            stack.callback(app.stop)
            app.start()
            app.check("none")
        apps[0].page.bring_to_front()
        yield owner, apps


def check_refusals(trial, apps):
    for app in apps:
        trial.stage = app.name + "_decline"
        initial = app.defaults
        submit(app.page, "Connect with OpenAngel")
        registered = app.name == "cart"
        if registered:
            submit(app.page, "Register app")
            submit(app.page, "Don’t share")
        else:
            submit(app.page, "Decline")
        app.page.wait_for_url(app.origin + "/")
        app.check("none")
        require(app.defaults == initial and not app.receipt.exists(), "Declining changed the answer.")
        require((app.root / "state/client.json").exists() == registered, "Unexpected registration.")
        trial.record("declined", app=app.name, registered=registered)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("work", type=Path)
    parser.add_argument("--check-refusals", action="store_true",
                        help="Decline registration in one app and decline sharing in the other, then exit.")
    args = parser.parse_args()
    os.umask(0o077)
    trial = Trial(args.work, "manual", 0)
    ca = trial.work / "certs/test-ca.pem"
    try:
        verify(trial.origin, ca)
        with firefox(ca, headless=args.check_refusals) as browser, signed_in(trial, browser) as (_, apps):
            if args.check_refusals:
                check_refusals(trial, apps)
                return
            print("Use the fictional notes only. No app has permission yet.")
            print("Choose Connect with OpenAngel in either app. Review each consent separately.")
            input("Press Return here to stop the apps and close the test browser. ")
    except KeyboardInterrupt:
        return
    except Exception as error:
        detail = str(error) if isinstance(error, ExerciseError) else type(error).__name__
        sys.exit(f"The walkthrough stopped at {trial.stage} ({detail}).")


if __name__ == "__main__":
    main()
