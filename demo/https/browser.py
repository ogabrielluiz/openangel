"""Launch Firefox with a private test root in an otherwise empty NSS profile."""

from contextlib import contextmanager
from pathlib import Path
import os
import shutil
import tempfile
from playwright.sync_api import sync_playwright


@contextmanager
def firefox(ca, *, headless=True):
    with tempfile.TemporaryDirectory(prefix="openangel-https-") as temp, sync_playwright() as driver:
        home = Path(temp).resolve()
        for folder in ("Library/Application Support/Firefox/Profiles", "Library/Caches/Firefox/Profiles",
                       "Library/Preferences", "Documents", "Downloads", "profile"):
            (home / folder).mkdir(parents=True)
        profile = str(home / "profile")
        for name in ("cert9.db", "key4.db"):
            shutil.copyfile(ca.parent / "nss" / name, Path(profile, name))
        env = {k: os.environ[k] for k in ("PATH", "TMPDIR", "LANG", "DISPLAY", "USER", "LOGNAME") if k in os.environ}
        browser = driver.firefox.launch_persistent_context(
            profile, env={**env, "HOME": str(home), "CFFIXED_USER_HOME": str(home)},
            headless=headless, service_workers="block",
            firefox_user_prefs={"network.proxy.type": 0, "browser.cache.disk.enable": False,
                                "browser.sessionstore.resume_from_crash": False},
        )
        browser.set_default_timeout(15000)
        try:
            yield browser
        finally:
            browser.close()
