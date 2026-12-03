# OpenAngel 0.2 · Public draft

OpenAngel lets an app ask your personal agent one question for a stated purpose. You review the exact answer and choose whether to share it once or let your agent keep it current. The app receives the answer you authorized. Your underlying notes stay outside the company-facing API.

For example, a lunch app could ask what you like to eat on weekdays. You could approve “I like soups and sandwiches.” The app can read that answer until its use deadline. If you enable **Keep current**, a later version can reach the app automatically. When you stop sharing, a cooperating app discards its copy on learning of the stop or when its deadline expires. [Follow the exchange](examples/lunch-paragraph/README.md).

**Draft status.** The current public edition is tagged `v0.2.0-draft.3`. Chrome now exercises Share and Stop sharing in the Rust personal agent and a corrected revision of the independently written Go agent. The original Go revision refused both actions. [Interoperability results](INTEROPERABILITY.md).

## Read or try the draft

- [Protocol specification](spec/openangel.md) covers the request, approval, answer versions, deadlines and revocation.
- [Recorded exchanges](examples/README.md) show synthetic requests and responses, including approval, updates, expiry and revocation.
- [Personal agent](personal-agent/README.md) is the Rust reference implementation. [Bento](delivery-agent/NOTES.md) is the TypeScript example of a company agent. The [recipient check](conformance/README.md) includes a second recipient in Rust.

Run the local walkthrough with Rust (the toolchain is pinned for rustup), Node.js 25 or newer, Python 3 and `make`:

```sh
git clone https://github.com/ogabrielluiz/openangel.git
cd openangel
git switch --detach v0.2.0-draft.3
make demo-check
```

The walkthrough starts the Rust personal agent and Bento on loopback with a scripted drafting model. It exercises approval, a later update and revocation without a model account. To run the recipient check with the Rust reference recipient, use `make recipient-check-reference`. To run it with Bento, use `make recipient-check-bento`.

To exercise the owner's actual buttons in Chrome and inspect what Bento holds after each step, run `make browser-check`. [Browser check prerequisites and instructions](conformance/CHROME.md).

## Implementation notes

Version 0.1 expected the company to start with a permission ID. Version 0.2 adds a request and a decision in the person's browser before the first read. Implementers of 0.1 need to update the connection flow to speak this draft.

The protocol's privacy boundary describes what the company receives. An owner can configure local drafting or a hosted model. With the optional Claude Code adapter, Anthropic processes the supplied drafting and exclusion-check inputs. A recipient check can observe protocol messages and local deletion in its fixture. What an app does with a previously received answer elsewhere requires separate evidence.

If you try the draft in an app you maintain, we would like to hear what preference your app needed and where you first needed help. A partial attempt is welcome. [Report an implementation attempt](https://github.com/ogabrielluiz/openangel/issues/new?template=implementation-report.md). For questions about ambiguous requirements, include the draft tag and the behavior you expected in [GitHub Issues](https://github.com/ogabrielluiz/openangel/issues).

The name draws on the guardian angel idea in Scott Alexander's [Against Against Handover](https://www.astralcodexten.com/p/against-against-handover) and Gwern's [Guardian Angels](https://gwern.net/guardian-angel).

## License

OpenAngel's original specification, documentation, examples, and source code are licensed under the [Apache License, Version 2.0](LICENSE). This grant also covers those materials as published in [the first public draft](https://github.com/ogabrielluiz/openangel/releases/tag/v0.2.0-draft.1). Third-party materials retain their respective licenses. See [third-party notices](THIRD-PARTY-NOTICES.md).
