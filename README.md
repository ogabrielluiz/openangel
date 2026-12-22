# OpenAngel 0.2

OpenAngel is an open protocol that lets people decide what their personal agent shares with each app, and for what purpose.

After a person connects their agent to an app, the app asks one question and says what the answer is for. The person reads the exact answer on their own agent's screen, and can edit it, share it or say no.

OpenAngel 0.2 is a draft. The latest published draft is [`v0.2.0-draft.6`](https://github.com/ogabrielluiz/openangel/releases/tag/v0.2.0-draft.6). [CHANGELOG.md](CHANGELOG.md) says what each draft changed. [INTEROPERABILITY.md](INTEROPERABILITY.md) has test results by draft.

## Example

Ana's personal agent is an AI assistant that keeps notes on what she likes. She connects it to Bento, a lunch app. Bento asks, "What should we know about your weekday lunch tastes to recommend meals?"

| The only personal content Bento gets | What Bento does not get |
| --- | --- |
| "I like Thai curries and noodle soups for lunch." | Ana's notes and conversations, and anything she took out before sharing |

Ana can share that one answer for a set time, or let her agent keep it current. If her agent keeps it current, it can update the answer when her notes change, and Bento can receive the new version before Ana sees it. She can stop sharing at any time. Another app needs its own question and its own yes.

The specification sets rules for Bento. Bento may use the answer only to recommend weekday lunches. The answer comes with a use-by time, and Bento has to check with Ana's agent before then to keep using it. When a check shows that Ana stopped sharing, or the use-by time passes, Bento has to stop using the answer and [delete it](docs/overview.md#what-gets-deleted). A backup can keep a copy for a limited time. The protocol [cannot check](docs/overview.md#what-can-be-checked-and-what-is-trusted) that Bento follows these rules.

The specification calls the software on Bento's side the **company agent**.

## Start here

Read [how it works](docs/overview.md), with the flow and the lunch example, then [the specification](spec/openangel.md), which is the authority.

Writing your own agent? [Run your first check](docs/implement.md) with a working peer, then replace one side with your code. You can start with one HTTP route.

Building an app? Try the [TypeScript and Python SDKs](sdks/README.md) in the working tree. Both examples show **Connect with OpenAngel**, let the owner register the app, then ask separately about reading preferences. The SDKs also accept credentials provisioned by an operator. The [registration experiment](docs/registration.md) is optional and came after Draft 6.

To try two apps with one personal agent, run the [private HTTPS exercise](demo/https/README.md). A meal planner and a shopping assistant get different answers. One new note changes both, and the owner can stop either connection separately.

## Documents

| Path | What it is | Status |
| --- | --- | --- |
| [spec/openangel.md](spec/openangel.md) | The protocol specification. | Normative |
| [docs/overview.md](docs/overview.md) | How OpenAngel works, in plain words. | Informative |
| [docs/implement.md](docs/implement.md) | How to check your own agent against a working peer. | Informative |
| [docs/registration.md](docs/registration.md) | Discover a personal agent and register an app with the owner's approval. | Experimental |
| [docs/deletion.md](docs/deletion.md) | How to test deletion in a company’s stores and during recovery. | Informative |
| [schema/](schema/) | JSON Schemas for each JSON message body. | Informative |
| [examples/](examples/README.md) | Recorded exchanges between the two agents, with [the lunch example](examples/lunch-paragraph/README.md), which follows the flow in the overview. | Informative |
| [conformance/](conformance/README.md) | Checks for company and personal agents. | Informative |
| [implementations/](implementations/README.md) | The Rust personal agent and Bento, a TypeScript company agent. | Informative |
| [sdks/](sdks/README.md) | TypeScript and Python packages for company agents, with runnable examples. | Experimental |
| [demo/](demo/README.md) | Walkthroughs, a [private HTTPS exercise](demo/https/README.md), the [public square](demo/suggestions/README.md) and [Decidim](demo/decidim/README.md) examples, the Chrome check and a Claude Code adapter for drafting. | Informative |
| [experiments/](experiments/) | Trials outside the specification: [retrying after a lost reply](experiments/request-retry/README.md) and [how two apps interpret the same answer](experiments/vocabulary/README.md). | Experimental |
| [proposals/](proposals/README.md) | Proposed changes to the specification. | Informative |
| [CHANGELOG.md](CHANGELOG.md) | What each draft changed. | Informative |
| [INTEROPERABILITY.md](INTEROPERABILITY.md) | Test results by draft. | Informative |
| [CONTRIBUTING.md](CONTRIBUTING.md) | How to contribute. | Informative |
| [GOVERNANCE.md](GOVERNANCE.md) | How decisions are made. | Informative |
| [SECURITY.md](SECURITY.md) | How to report a security problem. | Informative |

## Try it

Run the local walkthrough from the root of this checkout. It needs Rust (the toolchain is pinned for rustup), Node.js 25 or newer, Python 3 and `make`.

```sh
make demo-check
```

The walkthrough starts the Rust personal agent and Bento on loopback with a scripted drafting model. The **drafting model** is the model a personal agent can use to write the text of an answer from the notes it holds. Scripting it means the walkthrough needs no model account. It exercises approval, a later update and revocation.

- Run `make registration-check` to exercise [optional app registration](docs/registration.md) with a real personal agent.
- Run `make recipient-check-reference` or `make recipient-check-bento` to check what a company agent sends, keeps and deletes. [Recipient check instructions](conformance/README.md#recipient-check).
- Run `make deletion-check` to restore a stale file after each deletion in both example company agents. [How to check other copies and backups](docs/deletion.md).
- In the development checkout, run `make personal-check` to check the personal agent's wire replies through expiry, answer removal, replacement and revocation using local owner test controls. [Personal check instructions and scope](conformance/README.md#personal-agent-check).
- Run `make browser-check` to exercise the person's actual buttons in Chrome and inspect what Bento holds after each step. [Browser check prerequisites and instructions](conformance/CHROME.md).

## Contribute

Start with a [good first issue](https://github.com/ogabrielluiz/openangel/labels/good%20first%20issue) or [set up a development checkout](CONTRIBUTING.md#run-the-checks). You can send fixes from a fork. The [design principles](docs/design-principles.md) explain how we evaluate changes. Join the [roadmap discussion](https://github.com/ogabrielluiz/openangel/issues/2) to suggest priorities.

- Trying OpenAngel in an app? [Report what worked and where you got stuck](https://github.com/ogabrielluiz/openangel/issues/new?template=implementation-report.yml). Partial attempts are welcome.
- Found an ambiguity or a bug? [Open an issue](https://github.com/ogabrielluiz/openangel/issues/new/choose). [Report security problems privately](SECURITY.md).
- Want to change a rule? [Read the open proposals or submit one](proposals/README.md). [Governance](GOVERNANCE.md) explains who decides.

## Name

The name draws on the guardian angel idea in Scott Alexander's [Against Against Handover](https://www.astralcodexten.com/p/against-against-handover) and Gwern's [Guardian Angels](https://gwern.net/guardian-angel).

## License

OpenAngel's original specification, documentation, examples, and source code are licensed under the [Apache License, Version 2.0](LICENSE). This grant also covers those materials as published in [the first public draft](https://github.com/ogabrielluiz/openangel/releases/tag/v0.2.0-draft.1). Third-party materials retain their respective licenses. See [third-party notices](THIRD-PARTY-NOTICES.md).
