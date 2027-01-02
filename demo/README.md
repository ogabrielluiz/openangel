# Demo

The [public square example](suggestions/README.md) gives two apps the same approved sentence. Run `make suggestion-check` after `make setup` to see how each app uses it and what disappears when sharing stops.

The [private HTTPS exercise](https/README.md) runs one personal agent and two apps across machines. It includes separate approvals, a real outage and an unattended test. Run `make https-lab-test` for the offline checks.

The [Decidim example](decidim/README.md) finds a shaded bench without voting for it. Run `make decidim-check` with Docker to inspect the proposals, votes and likes in PostgreSQL, or `make decidim-test` for the same lookup using a sample catalog.

The scripts below walk through OpenAngel 0.2 on one machine. Run them from the repository root through the Makefile. Rust, Node.js 25 or newer, Python 3 and `make` are needed.

## Files

- `demo.py`: plays the lunch demo through the app pages. It has three modes: check, live and interactive.
- `demo_interactive.py`: follows the browser demo and takes clock moves from the terminal.
- `demo_support.py`: starts the two demo programs and uses their loopback interfaces.
- `demo_model.py`: the scripted loopback drafting model used by the repeatable demo.
- `draft_live.py`: follows a live draft on a fresh personal agent with three example notes.
- `screens.py` and `render-screens.sh`: save the personal agent's pages and render them at four widths.
- `browser_check.py`: exercises the person's pages in Chrome and checks the answers Bento holds.
- `claude_server.py`: serves drafting requests through an authenticated Claude Code CLI.
- `test_claude_server.py`: tests that adapter with an executable that never calls a model.

## Run

| Command | What it does |
| --- | --- |
| `make demo-check` | The repeatable walkthrough with a scripted drafting model. It needs no model account. |
| `make demo` | The interactive walkthrough in your browser, with a real drafting model. |
| `make demo-live` | The scripted walkthrough, run against a real drafting model, with the model's lines reported. |
| `make draft-live` | A live draft on a fresh personal agent. |
| `make screens` | Saves the personal agent's pages under `target/`. It renders with Google Chrome and `sips`, so it runs on macOS only. |
| `make browser-check` | Drives the person's buttons in Chrome against Bento. It needs `uv`. Pass extra arguments with `BROWSER_ARGS`. See [../conformance/CHROME.md](../conformance/CHROME.md). |
| `make claude-server` | Starts the Claude Code adapter for drafting. |
| `make test-claude-server` | Tests the adapter. |

`make demo`, `make demo-live` and `make draft-live` need three variables:

- `DRAFT_ENDPOINT`: the URL of an OpenAI-compatible drafting server.
- `DRAFT_MODEL`: the name of the model served there.
- `DRAFT_KEY_FILE`: a file with the bearer key. Pass `DRAFT_KEY_FILE=` for a server that needs no key.

`make claude-server` needs `CLAUDE_KEY_FILE`, the file for the adapter's private bearer key. To use the adapter, point `DRAFT_ENDPOINT` at it.

## Hosted models

By default, the Claude Code adapter sends drafting inputs to Anthropic. The notice is in [../implementations/personal-agent/README.md](../implementations/personal-agent/README.md) and in the "Hosted models" section of [../docs/overview.md](../docs/overview.md).
