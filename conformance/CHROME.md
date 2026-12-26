# Owner decisions in Chrome

From the repository root, run the check with a current Google Chrome installation, Node.js 25 or newer, the repository's Rust toolchain, Python 3.10 or newer, and [uv](https://docs.astral.sh/uv/). The first run uses uv to install the pinned Python Playwright dependency.

```sh
make browser-check
```

The default run starts the Rust personal agent with a scripted loopback model and Bento with its scheduler enabled. The check opens a fresh headless Chrome session, starts in Bento's settings, signs in to the personal agent, removes one sentence, inspects the exact proposed text, selects keep current, and clicks Share. It compares Bento's stored answer with the preview.

Next, it deletes Bento's data and connects again. The page must link to the older permission and leave out the sentence that was removed before. The check clicks Put back, removes the sentence again and clicks Share. The history must say that the new permission replaced the older one.

The check then enters a changed preference in the owner's page and waits until the home page says that a text is waiting. It checks that Bento still holds the first text, clicks Send to Bento, waits for Bento to hold the exact new text at version 2, and clicks Stop sharing. The check inspects the first recorded read after that click and verifies that Bento's stored state says revoked with no held text.

To exercise the independently authored Go personal agent, supply its executable. The Go agent is not in this repository. The executable must accept the same `serve --listen <address> --data-dir <path>` flags as `openangel-agent`. Its author chose manual drafting, so for this run the owner types the first answer and uses the owner's replacement form for the update.

```sh
PYTHONDONTWRITEBYTECODE=1 uv run --no-project --script demo/browser_check.py --go-agent /path/to/personal-agent
```

Use `--chrome /path/to/chrome` to select a specific Chrome executable. Each run uses synthetic text, new loopback ports, temporary data, and a clean browser profile. With an installed browser and dependencies the exchange runs locally. The JSON output records the browser version, personal-agent binary digest, and observed outcomes. A failed action ends the check with a nonzero exit status.

The separate [recipient check](README.md) covers expiry while the personal agent is offline (`offline-use-by`). Its automated consent control exercises a different path from the Chrome owner workflow.
