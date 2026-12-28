# OpenAngel 0.2

OpenAngel is an open protocol for guardian angels, the personal AI agents that will know you well and work for you. The idea comes from [Gwern Branwen's essay](https://gwern.net/guardian-angel). We want everyone to be able to have one they trust, and OpenAngel is the part that lets it talk to the apps and companies they deal with.

A lot of companies are building their own agents, and a lunch app's agent, for example, will want to know what you like to eat. With OpenAngel it asks your angel, and your angel writes a short answer from what it knows about you. You read the answer, change it if you like, and decide whether the app gets it. You can connect the same angel to many apps, and each one gets an answer to its own question.

![Ana's decision screen. Bento, a lunch app, asks what it should know about her weekday lunch tastes so it can recommend meals. Her agent drafted two sentences and she removed one. Bento receives only "I like Thai curries and noodle soups for lunch."](docs/images/decision-screen.png)

This is the agent in this repository, at the moment Ana decides what to tell a lunch app called Bento. It drafted two sentences from its notes about her, and she took one out. She can share the answer once or let her angel keep it current, and she can stop whenever she likes. You can [run this agent on your own computer](sdks/README.md#try-it-locally) with a small example app. The example uses fixed text, so it needs no AI model or account.

OpenAngel 0.2 is a draft. This checkout describes [`v0.2.0-draft.8`](CHANGELOG.md#v020-draft8-2026-12-26-utc). See [published drafts](https://github.com/ogabrielluiz/openangel/releases), [changes by draft](CHANGELOG.md) and [interoperability results](INTEROPERABILITY.md).

## What Bento gets

The answer is the only personal content Bento gets. It does not get Ana's notes or conversations, and her angel does not tell it that she took a sentence out. The overview lists [what else Bento can learn](docs/overview.md#what-bento-can-learn).

Bento may use the answer only to recommend weekday lunches. The answer comes with a use-by time, and Bento has to check with Ana's angel before then to keep using it. If Ana stops sharing, Bento finds out at its next check. It then has to stop using the answer and [delete it](docs/overview.md#what-gets-deleted), and it has to do the same when the use-by time passes. A backup can keep a copy for a limited time. The protocol [cannot check](docs/overview.md#what-can-be-checked-and-what-is-trusted) that Bento follows these rules.

If Ana lets her angel keep the answer current, the answer can change when her notes do. Bento gets a text that her angel wrote only after she has seen it, unless she turns that off. Another app needs its own question and its own yes.

The protocol covers what Bento receives. [Where Ana's angel runs its AI model](docs/overview.md#hosted-models) is up to her.

The specification calls Ana's angel her **personal agent**, and the software on Bento's side the **company agent**.

## Start here

Read [how it works](docs/overview.md), with the flow and the lunch example, then [the specification](spec/openangel.md), which is the authority.

Writing your own agent? [Run your first check](docs/implement.md) with a working peer, then replace one side with your code. You can start with one HTTP route.

Building an app? Try the [TypeScript and Python SDKs](sdks/README.md). Both examples show **Connect with OpenAngel**, let the owner register the app, then ask separately about reading preferences. The SDKs also accept credentials provisioned by an operator. The [registration experiment](docs/registration.md) is optional.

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
| [proofs/](proofs/README.md) | Eight small programs that follow rules of the specification, with proofs that a compiler checks, and a tool that gives their answers, to compare an agent with. | Experimental |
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
- Run [`make personal-check`](conformance/README.md#personal-agent-check) to check expiry, answer removal, replacement, revocation and the sample personal agent's [limit on open requests](conformance/README.md#checking-a-known-request-limit).
- Run `make browser-check` to exercise the person's actual buttons in Chrome and inspect what Bento holds after each step. [Browser check prerequisites and instructions](conformance/CHROME.md).

## Contribute

Start with a [good first issue](https://github.com/ogabrielluiz/openangel/labels/good%20first%20issue) or [set up a development checkout](CONTRIBUTING.md#run-the-checks). You can send fixes from a fork. The [design principles](docs/design-principles.md) explain how we evaluate changes. Join the [roadmap discussion](https://github.com/ogabrielluiz/openangel/issues/2) to suggest priorities.

- Trying OpenAngel in an app? [Report what worked and where you got stuck](https://github.com/ogabrielluiz/openangel/issues/new?template=implementation-report.yml). Partial attempts are welcome.
- Found an ambiguity or a bug? [Open an issue](https://github.com/ogabrielluiz/openangel/issues/new/choose). [Report security problems privately](SECURITY.md).
- Want to change a rule? [Read the open proposals or submit one](proposals/README.md). [Governance](GOVERNANCE.md) explains who decides.

## Name

The name draws on the guardian angel idea in Scott Alexander's [Against Against Handover](https://www.astralcodexten.com/p/against-against-handover) and Gwern's [Guardian Angels](https://gwern.net/guardian-angel). Neither author is involved in OpenAngel.

## License

OpenAngel's original specification, documentation, examples, and source code are licensed under the [Apache License, Version 2.0](LICENSE). This grant also covers those materials as published in [the first public draft](https://github.com/ogabrielluiz/openangel/releases/tag/v0.2.0-draft.1). Third-party materials retain their respective licenses. See [third-party notices](THIRD-PARTY-NOTICES.md).
