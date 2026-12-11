# OpenAngel 0.2

OpenAngel lets a company's agent ask a person's own agent one question, for a stated purpose. If the person says yes, the company gets one short text that answers it. That text is the only personal content that reaches the company.

OpenAngel 0.2 is a draft. The latest tagged draft is `v0.2.0-draft.5`. [CHANGELOG.md](CHANGELOG.md) says what each draft changed. [INTEROPERABILITY.md](INTEROPERABILITY.md) has test results by draft.

## Start here

Read [how it works](docs/overview.md), with the flow and the lunch example, then [the specification](spec/openangel.md), which is the authority.

## Documents

| Path | What it is | Status |
| --- | --- | --- |
| [spec/openangel.md](spec/openangel.md) | The protocol specification. | Normative |
| [docs/overview.md](docs/overview.md) | How OpenAngel works, in plain words. | Informative |
| [schema/](schema/) | JSON Schemas for each JSON message body. | Informative |
| [examples/](examples/README.md) | Recorded exchanges between the two agents, with [the lunch example](examples/lunch-paragraph/README.md), which follows the flow in the overview. | Informative |
| [conformance/](conformance/README.md) | The recipient check, which tests company agents. | Informative |
| [implementations/](implementations/README.md) | The Rust personal agent and Bento, a TypeScript company agent. | Informative |
| [demo/](demo/README.md) | Walkthrough scripts, screens, the Chrome check and drafting-model adapters. | Informative |
| [proposals/](proposals/README.md) | Proposed changes to the specification. | Informative |
| [CHANGELOG.md](CHANGELOG.md) | What each draft changed. | Informative |
| [INTEROPERABILITY.md](INTEROPERABILITY.md) | Test results by draft. | Informative |
| [CONTRIBUTING.md](CONTRIBUTING.md) | How to contribute. | Informative |
| [GOVERNANCE.md](GOVERNANCE.md) | How decisions are made. | Informative |
| [SECURITY.md](SECURITY.md) | How to report a security problem. | Informative |

## Try it

Run the local walkthrough with Rust (the toolchain is pinned for rustup), Node.js 25 or newer, Python 3 and `make`:

```sh
git clone https://github.com/ogabrielluiz/openangel.git
cd openangel
git switch --detach v0.2.0-draft.5
make demo-check
```

The walkthrough starts the Rust personal agent and Bento on loopback with a scripted drafting model. The **drafting model** is the model a personal agent can use to write the text of an answer from the notes it holds. Scripting it means the walkthrough needs no model account. It exercises approval, a later update and revocation.

To run the recipient check with the Rust reference company agent, use `make recipient-check-reference`. To run it with Bento, use `make recipient-check-bento`.

To exercise the person's actual buttons in Chrome and inspect what Bento holds after each step, run `make browser-check`. [Browser check prerequisites and instructions](conformance/CHROME.md).

The two checks in more detail:

- The **recipient check** is a test program for company agents, which other files call recipients. It runs a real personal agent, makes the person's decisions through a test control, records what a company agent sends, and checks what it keeps and deletes. It includes a second company agent in Rust. See [conformance/README.md](conformance/README.md).
- The **Chrome check** drives the person's actual buttons in Chrome against Bento. See [conformance/CHROME.md](conformance/CHROME.md).

## Contribute

If you try the draft in an app you maintain, we would like to hear what preference your app needed and where you first needed help. A partial attempt is welcome. [Report an implementation attempt](https://github.com/ogabrielluiz/openangel/issues/new?template=implementation-report.md). For questions about ambiguous requirements, include the draft tag and the behavior you expected in [GitHub Issues](https://github.com/ogabrielluiz/openangel/issues). To propose a change or to find out how to take part, see [CONTRIBUTING.md](CONTRIBUTING.md) and [proposals/](proposals/README.md).

## Name

The name draws on the guardian angel idea in Scott Alexander's [Against Against Handover](https://www.astralcodexten.com/p/against-against-handover) and Gwern's [Guardian Angels](https://gwern.net/guardian-angel).

## License

OpenAngel's original specification, documentation, examples, and source code are licensed under the [Apache License, Version 2.0](LICENSE). This grant also covers those materials as published in [the first public draft](https://github.com/ogabrielluiz/openangel/releases/tag/v0.2.0-draft.1). Third-party materials retain their respective licenses. See [third-party notices](THIRD-PARTY-NOTICES.md).
