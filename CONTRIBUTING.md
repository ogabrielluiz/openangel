# Contributing to OpenAngel

Anyone can ask a question, report an implementation attempt, review a pull request or propose a change. You can contribute from a fork. The [specification](spec/openangel.md) defines the protocol. The examples, schemas and software help people implement it.

**Keep private data out of public discussions.** Use fictional examples. Remove credentials, sign-in links, personal notes, addresses and identifying logs. [Report vulnerabilities privately](SECURITY.md). The [code of conduct](CODE_OF_CONDUCT.md) applies to all project discussions.

## A first contribution

Compare [an empty answer](examples/lunch-paragraph/wire/bento-reads-empty.json) with [a revoked permission](examples/lunch-paragraph/wire/bento-reads-revoked.json). Both say `"answer": null`. Which response tells the company agent to stop reading the permission? Find the rule in [section 4 of the specification](spec/openangel.md). If the answer was hard to find, suggest a link or example where you expected to see it.

You can also [browse open issues](https://github.com/ogabrielluiz/openangel/issues) or [report a partial implementation](https://github.com/ogabrielluiz/openangel/issues/new?template=implementation-report.md). Include the draft tag or commit you tried.

## Which change are you making?

- **Unclear rule.** [Ask a spec question](https://github.com/ogabrielluiz/openangel/issues/new?template=spec-question.md) with the sentence and two possible readings.
- **Bug.** [Report a reproducible problem](https://github.com/ogabrielluiz/openangel/issues/new?template=bug-report.md) or send a fix with a regression test. A fix that brings an implementation, SDK or checker into line with the existing specification needs no proposal.
- **Editorial change.** Send a pull request directly for a typo, clearer wording, a better example or a broken link when the meaning stays the same.
- **New or changed rule.** Start with a [proposal](proposals/README.md#how-to-write-one). Open a pull request for the proposal alone, with status `open`. Anyone can submit one. The [editor](GOVERNANCE.md) records the decision in the proposal.
- **Implementing an accepted rule.** Link the accepted proposal in a separate pull request. Update the specification, overview and [changelog](CHANGELOG.md), plus any affected schemas, examples, checks and implementations. Follow the [spec style guide](docs/spec-style.md).

Changes to duties, messages, status codes or defaults change the protocol. If you're unsure, describe the expected behavior in an issue first.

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

Open a pull request against `ogabrielluiz/openangel:main`. Explain what a reader or implementer will see change. List the checks you ran and any you skipped. Respond to review on the same branch. If `main` moves, update your branch and rerun the affected checks.

## Run the checks

For documentation, start with `make check-docs`. You need Git, Make and [uv](https://docs.astral.sh/uv/). The link checker reads tracked files, so stage new documents first. Use `make check-schemas` for schemas and recorded exchanges. Only run `make examples` when you intend to record a different exchange, and explain why.

For the full local check, use macOS or Linux with IPv6 loopback. Install rustup, Python 3.11 or newer, uv, Node.js 25 or newer, npm and pnpm 10.32.1. Rustup reads [the pinned toolchain](rust-toolchain.toml). Run these commands from the repository root.

```sh
make setup
make check
make demo-check
```

`make setup` installs both sets of Node dependencies from their lockfiles. CI runs these same commands. The walkthrough uses a scripted model and fictional notes. You need no model account, API key or hosted service.

If `python3 --version` shows an older system Python, you can run the same checks with a temporary Python selection. This leaves the system interpreter in place.

```sh
uv run --no-project --python 3.12 make setup check demo-check
```

`make check` covers formatting, lint, tests, both recipients' [recovery checks](conformance/README.md#deletion-and-recovery-check), [registration and SDKs](sdks/README.md#verification), the [offline HTTPS exercise](demo/https/README.md), documentation and schemas.

For changes under `implementations/`, `sdks/`, `conformance/` or `demo/`, also run the role-specific checks.

```sh
make personal-check
make recipient-check-reference
make recipient-check-bento
make recipient-check-selftest
```

Run `make browser-check` for screen or browser flow changes and `make sdk-browser-check` for registration or SDK example changes. Both need Chrome. If you run a live HTTPS trial, report the revision, each machine's role, the scenario and the outcome of checking both traces. Keep the raw traces and login files private.

## Licence

Contributions are under the [Apache License 2.0](LICENSE), as section 5 of that licence says. There is no contributor licence agreement and no sign-off.
