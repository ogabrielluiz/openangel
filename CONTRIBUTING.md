# Contributing

OpenAngel 0.2 is a draft. The [specification](spec/openangel.md) is the authority. Examples and schemas are informative. [GOVERNANCE.md](GOVERNANCE.md) says who decides.

## Ways to contribute

- **An unclear or conflicting rule.** Open an issue with the [spec question template](https://github.com/ogabrielluiz/openangel/issues/new?template=spec-question.md). Give the draft tag, the section, the exact sentence and the two readings.
- **An attempt to implement.** Open an issue with the [implementation report template](https://github.com/ogabrielluiz/openangel/issues/new?template=implementation-report.md). A partial attempt is welcome.
- **A change to a rule.** Write a proposal in [proposals/](proposals/README.md) first. See below.
- **An editorial fix.** Open a pull request.

## Editorial and normative

A change is **editorial** when it changes no duty of any party and no message. Examples: a typo, a broken link, a clearer sentence with the same meaning, a better example that records the same exchange.

Every other change is **normative**. It needs an accepted proposal before a pull request. This includes a new or changed rule, a changed message, a changed status code and a changed default. When you are unsure which one a change is, treat it as normative and ask in an issue.

A change to a rule also changes the overview, the schemas (if a message changes), the examples (if a recorded exchange changes) and [CHANGELOG.md](CHANGELOG.md). See [docs/spec-style.md](docs/spec-style.md).

## What a pull request must pass

Run `make check`. It runs the format and lint checks, the Rust tests, Bento's type check and tests, the [deletion and recovery check](conformance/README.md#deletion-and-recovery-check) for both sample recipients, the unit tests for the personal agent checker and Claude adapter, the docs check and the schema check. The full check also runs the [registration and installed SDK checks](sdks/README.md#verification). Use Python 3.11 or newer, `uv`, Node.js 25 or newer, npm and pnpm. First run `pnpm install --frozen-lockfile` in both `implementations/bento` and `sdks/typescript`.

If the pull request touches `implementations/`, `sdks/`, `conformance/` or `demo/`, also run:

```sh
make personal-check
make recipient-check-reference
make recipient-check-bento
make recipient-check-selftest
make demo-check
```

`make check` includes the offline [HTTPS exercise checks](demo/https/README.md). If you run a live trial, record the revision, the two machines' roles, the chosen scenario and the result of checking both traces. Keep all login files and keys out of the repository.

`make browser-check` needs Chrome. Run it when a change touches the screens or the browser steps. Run `make sdk-browser-check` for changes to registration or the SDK examples. The pull request template asks which checks you ran.

Do not run `make examples` unless your change records a different exchange on purpose. Say so in the pull request.

## Licence

Contributions are under the Apache License 2.0, as section 5 of that licence says. There is no contributor licence agreement and no sign-off.

## Conduct

Be civil and stay on the work. Criticise the text, not the person.
