# Contributing to OpenAngel

Anyone can ask a question, report an implementation attempt, review a pull request or propose a change. You can contribute from a fork. The [specification](spec/openangel.md) defines the protocol. The examples, schemas and software help people implement it.

**Keep private data out of public discussions.** Use fictional examples. Remove credentials, sign-in links, personal notes, addresses and identifying logs. [Report vulnerabilities privately](SECURITY.md). The [code of conduct](CODE_OF_CONDUCT.md) applies to all project discussions.

## A first contribution

Browse [good first issues](https://github.com/ogabrielluiz/openangel/labels/good%20first%20issue) for tasks with a concrete check. Read the discussion and mention what you plan to try so others can avoid duplicating work. You can open a pull request from a fork without asking for an assignment.

Compare [an empty answer](examples/lunch-paragraph/wire/bento-reads-empty.json) with [a revoked permission](examples/lunch-paragraph/wire/bento-reads-revoked.json). Both say `"answer": null`. Which response tells the company agent to stop reading the permission? Find the rule in [section 4 of the specification](spec/openangel.md). If the answer was hard to find, suggest a link or example where you expected to see it.

You can also [report a partial implementation](https://github.com/ogabrielluiz/openangel/issues/new?template=implementation-report.yml) or [discuss the roadmap](https://github.com/ogabrielluiz/openangel/issues/2). Include the draft tag or commit you tried.

## Which change are you making?

- **Unclear rule.** [Ask a spec question](https://github.com/ogabrielluiz/openangel/issues/new?template=spec-question.yml) with the sentence and two possible readings, or identify a gap.
- **Bug.** [Report a reproducible problem](https://github.com/ogabrielluiz/openangel/issues/new?template=bug-report.yml) or send a fix with a regression test. A fix that brings an implementation, SDK or checker into line with the existing specification needs no proposal.
- **Improvement.** [Describe the problem and a useful outcome](https://github.com/ogabrielluiz/openangel/issues/new?template=improvement.yml). For a large change, discuss the approach before investing in implementation.
- **Editorial change.** Send a pull request directly for a typo, clearer wording, a better example or a broken link when the meaning stays the same.
- **New or changed rule.** Start with a [proposal](proposals/README.md#how-to-write-one). Open a pull request for the proposal alone, with status `open`. Anyone can submit one. The [editor](GOVERNANCE.md) records the decision in the proposal.
- **Implementing an accepted rule.** Link the accepted proposal in a separate pull request. Update the specification, overview and [changelog](CHANGELOG.md), plus any affected schemas, examples, checks and implementations. Follow the [spec style guide](docs/spec-style.md).

Changes to duties, messages, status codes or defaults change the protocol. Read the [design principles](docs/design-principles.md) and [evidence needed for acceptance](proposals/README.md#evidence-before-acceptance). If you're unsure, describe the expected behavior in an issue first.

## How we triage issues

1. The forms apply a category and `needs triage`. Anyone can help reproduce a report, link related work or ask a focused question. Avoid requesting private data.
2. A maintainer checks for duplicates, identifies the affected draft and records the next step. Link the original before closing a duplicate. State what is missing if the report cannot yet be reproduced.
3. Remove `needs triage` once the next step is clear. Use `help wanted` for work someone can pick up. Add `good first issue` when the scope is small and the issue names the files, expected result and a way to verify it.
4. For a rule change, link the proposal and keep its decision there. For a fix, link the pull request. When closing an issue, leave the resolution or reason visible.

## Open a pull request

[Fork the repository](https://github.com/ogabrielluiz/openangel/fork). Replace `YOUR-LOGIN` with your GitHub account and choose a branch name that describes the change.

```sh
git clone https://github.com/YOUR-LOGIN/openangel.git
cd openangel
git remote add upstream https://github.com/ogabrielluiz/openangel.git
git fetch upstream
git switch -c clarify-empty-answer upstream/main
```

Collaborators can branch from an up-to-date `main` in their own checkout. Keep one change per pull request. Stage the files you meant to change, including new Markdown files. Run the relevant checks below, then review and push your branch.

```sh
git diff --cached --check
git diff --cached
git commit -m "Clarify when a company agent stops reading"
git push -u origin HEAD
```

Open a pull request against `ogabrielluiz/openangel:main`. Use the [PR template](.github/PULL_REQUEST_TEMPLATE.md) to describe the change, compatibility with older peers, privacy impact and verification. Mark irrelevant sections as such. Respond to review on the same branch. If `main` moves, update your branch and rerun the affected checks.

If AI helped produce a contribution, say briefly what it did and what you verified. Review the entire diff and take responsibility for what you submit. [AGENTS.md](AGENTS.md) gives tools the same working conventions.

## Run the checks

For documentation or proposals, start with `make check-docs`. You need Git, Make and [uv](https://docs.astral.sh/uv/). The checker reads tracked files, so stage additions and removals first. Use `make check-schemas` for schemas and recorded exchanges. Only run `make examples` when you intend to record a different exchange, and explain why.

For the full local check, use macOS or Linux with IPv6 loopback. Install rustup, Python 3.11 or newer, uv, Node.js 25 or newer, npm and pnpm 10.32.1. Rustup reads [the pinned toolchain](rust-toolchain.toml). Run these commands from the repository root.

```sh
make setup
make check
make demo-check
make interop-check
```

`make setup` installs both sets of Node dependencies from their lockfiles. CI runs these same commands. The walkthrough uses a scripted model and fictional notes. You need no model account, API key or hosted service.

If `python3 --version` shows an older system Python, you can run the same checks with a temporary Python selection. This leaves the system interpreter in place.

```sh
uv run --no-project --python 3.12 make setup check demo-check interop-check
```

`make check` covers formatting, lint, tests, both recipients' [recovery checks](conformance/README.md#deletion-and-recovery-check), [registration and SDKs](sdks/README.md#verification), the [offline HTTPS exercise](demo/https/README.md), documentation and schemas.

`make interop-check` runs the [protocol checks](conformance/README.md) in order. To reproduce one failure, run just `make personal-check`, `make recipient-check-reference`, `make recipient-check-bento` or `make recipient-check-selftest`. The last one verifies that deliberate faults are caught.

Run `make browser-check` for screen or browser flow changes and `make sdk-browser-check` for registration or SDK example changes. Both need Chrome. If you run a live HTTPS trial, report the revision, each machine's role, the scenario and the outcome of checking both traces. Keep the raw traces and login files private.

## Licence

Contributions are under the [Apache License 2.0](LICENSE), as section 5 of that licence says. There is no contributor licence agreement and no sign-off.
