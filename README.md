# OpenAngel 0.2

OpenAngel lets a company's agent ask a person's own agent one question, for a stated purpose. If the person says yes, the company gets one short text that answers it. That text is the only personal content that reaches the company.

Three parties take part. This page uses these names throughout.

| Name | What it is | What it runs |
| --- | --- | --- |
| **person** | The human the answer is about. | A browser, which carries the decision between the two agents. |
| **personal agent** | The person's own agent. It serves one person, holds what it knows about them, asks them to approve, and answers company agents. | The server side of the protocol: the token, permission and decision-screen paths under its origin. |
| **company agent** | The agent a company runs. It asks one question and uses the answer. | The client side of the protocol: it gets a token, sends a request, and reads the answer. |

Other files in this repository say "owner" for the person, and "app", "company" or "recipient" for the company agent. They mean the same parties.

For example, a lunch app called Bento asks Ana's personal agent: "What should we know about your weekday lunch tastes to recommend meals?" Ana sees the text her agent would send, "I like Thai curries and noodle soups for lunch.", and says yes. Bento can use that text for recommending lunches, and nothing else.

## How a request goes

```mermaid
sequenceDiagram
    participant P as Person (browser)
    participant C as Company agent
    participant A as Personal agent
    Note over C,A: Set up beforehand (step 1 below)
    P->>C: Chooses to connect their agent in the company's app
    C->>A: Ask for a token (client id and secret)
    A-->>C: Bearer token
    C->>A: Send the request (question, purpose, account, lastsSeconds, stopWithinSeconds)
    A-->>C: 201 with request handle and decideBy
    C->>P: Send the browser to the connect screen for that request
    P->>A: Opens the decision screen
    Note over P,A: Person reads the question, purpose, account and exact text. Chooses share once or keep current. Says yes or no.
    A->>P: Send the browser to the return address with request, and permission after a yes
    P->>C: Browser arrives at the return address
    C->>A: First read, with request
    A-->>C: 200 with status, question, purpose, askBy, answer (text, version, useBy)
    loop To keep using the answer, before each useBy
        C->>A: Read again, with received
        A-->>C: 200 with the current answer, or revoked, or expired
    end
```

In words, with the lunch example:

1. **Setup.** Before anything happens, Bento is given three things: the personal agent's origin, a client id and a client secret. The personal agent is given two: Bento's name and Bento's return address. Version 0.2 has no message for handing these over.
2. **Token.** Ana chooses to connect her agent in Bento's app. Bento sends `POST /openangel/token` with its client id and secret, as OAuth client credentials. It gets a bearer token that works for Bento's requests and nothing else.
3. **Request.** Bento sends `POST /openangel/permissions` with a `question`, a `purpose`, an `account` (the account Ana is signed in to at Bento, which receives the answer), `lastsSeconds` (under share once, how long Bento may use the text; under keep current, the least time before the personal agent replaces it) and `stopWithinSeconds` (how long, at most, Bento may keep using a text after Ana stops sharing). The reply is 201 with a `request` handle and `decideBy`, the deadline for the whole attempt: Ana must decide, and the personal agent must have answered Bento's first read, before it. The request gives Bento nothing yet.
4. **Decision.** Bento sends Ana's browser to `/openangel/connect/{request}` on her personal agent. Ana reads the question, the purpose, the account and the exact text, chooses share once or keep current, and says yes or no. She decides on her own agent's screen, not Bento's.
5. **Return.** Her personal agent sends the browser back to Bento's return address with `request`, and after a yes also `permission`, the id of the new permission. This is the only way Bento learns the id, so the id reaches only the browser where Ana decided, and the answer goes to the account signed in to Bento there. Bento acts on the return only in the browser session that holds that request, and only once. After a no, only `request` comes back.
6. **First read.** Bento reads `GET /openangel/permissions/{id}?request=…`. A 200 carries `status`, `question`, `purpose`, `askBy` (under share once, the time the permission ends; under keep current, `null`) and `answer`. The answer has `text`, `version` and `useBy`.
7. **Later reads.** Once a read with `request` has returned 200, every read carries `received`, the highest version Bento has kept (0 if none), instead of `request`. Bento reads again whenever it chooses. To keep using the answer, it needs a read that returns it before each `useBy`.

Two fields matter on every read. `useBy` is the time until which Bento may use the text. Every read that returns an answer sets a new one: the moment the personal agent answers that read, plus `stopWithinSeconds`, never later than `askBy` when `askBy` is a time. `received` tells the personal agent which version arrived. A version takes effect at the moment reads start returning it. Under keep current, a version the personal agent writes takes effect only after Bento has said the current one arrived. A text Ana approves herself takes effect at once. Both fields are explained in [section 3 of the specification](spec/openangel.md), and when a new version takes effect in section 5.

## What the company gets, and what it never learns

The company learns three things: whether the person said yes, whether they share once or keep the answer current, and the text, with its versions. After a no, it knows only that the person said no.

It never gets the person's notes or conversations. It never learns that a sentence was removed or edited, or that anything was left out. The text has no excerpt of the notes and nothing that lets the company look them up.

## Share once or keep current

The person chooses, on the decision screen. The company does not propose it. In both modes the text can change after the first read.

- **Share once.** Only Ana changes the text. An edit she approves becomes the next version. If she sets the text aside, reads return `active` with no answer, and the permission stays. The personal agent never writes a new text on its own. The permission ends at `askBy`.
- **Keep current.** Ana can change the text in the same ways, and the personal agent may also write later versions on its own, within the limits below.

The company can tell which applies from `askBy`: a time under share once, `null` under keep current. From `askBy`, a share-once permission is `expired`, unless the person stopped sharing first. Each read returns the version current at that moment, so a version replaced before the company's next read never reaches it.

## Keep current: versions the person has not seen

Under keep current, a later version can reach the company before the person has seen it. The person approves the first text, and also approves that the personal agent may write later ones. The person can read every version afterwards, and can stop sharing at once.

The personal agent keeps to these limits (section 5, rules 10 to 14, of the specification):

- A version is built only from what the personal agent holds that answers the question.
- It leaves out everything the person removed.
- It is one line of plain text.
- It takes effect no sooner than `lastsSeconds` after the version before it took effect.
- It takes effect only after the company said the current version arrived.
- Only one new version takes effect at a time.
- If the person wrote some of the text in their own words, or the personal agent cannot be sure a new text keeps the person's edits and leaves out everything removed, it does not send the text. It shows the person and waits for approval.

## When the person stops

From the moment the person stops sharing, every read returns `revoked` with no answer. Nothing is pushed to the company. It learns at its next read, and then it deletes the text at once and never reads that permission again.

A text sent just before the stop may still be in use. The company may use it until its `useBy`, which is at most `stopWithinSeconds` after the read that returned it. A company that stops reading stops using the text within `stopWithinSeconds` of its last read.

## What can be checked, and what is trusted

The company cannot check from outside how the personal agent keeps its rules in section 5 of the specification: that a text comes only from what answers the question, that nothing removed comes back, that the person saw the first text. The person relies on their own personal agent for these. The person can read its history of every request, read and version.

The person cannot see from the protocol whether the company deletes the text or limits its use. The specification binds the company, but the protocol cannot show that it keeps its side. The recipient check (see below) tests some company behaviour on a local test setup. What a company does with an answer elsewhere needs separate evidence.

## What 0.2 leaves out

- Registering: a company getting its client id and secret, or a personal agent getting a company's name and return address, over the wire.
- More than one person per personal agent.
- A hint that tells the company to read now. It learns of a stop or a new version at its next read.
- A way for the person to see each later version under keep current before the company can read it.
- An answer, or a company's question, purpose or account, that needs joiners or variation selectors (invisible characters that join letters or emoji, or choose how a character is drawn), which covers some scripts and many emoji.
- Other formats, such as ranking a company's menu items.

## Read or try the draft

- The [protocol specification](spec/openangel.md) is the authority. This page simplifies it.
- [Recorded exchanges](examples/README.md) show synthetic requests and replies between the two agents, including approval, updates, expiry and revocation. The person's browser steps are described in prose. The [lunch example](examples/lunch-paragraph/README.md) follows the flow above.
- The [personal agent](implementations/personal-agent/README.md) is the Rust reference implementation.
- [Bento](implementations/bento/README.md) is a TypeScript example of a company agent: a small lunch app that acts as the company.
- The **recipient check** is a test program for company agents, which other files call recipients. It runs a real personal agent, makes the person's decisions through a test control, records what a company agent sends, and checks what it keeps and deletes. It includes a second company agent in Rust. See [conformance/README.md](conformance/README.md).
- The **Chrome check** drives the person's actual buttons in Chrome against Bento. See [conformance/CHROME.md](conformance/CHROME.md).

Run the local walkthrough with Rust (the toolchain is pinned for rustup), Node.js 25 or newer, Python 3 and `make`:

```sh
git clone https://github.com/ogabrielluiz/openangel.git
cd openangel
git switch --detach v0.2.0-draft.4
make demo-check
```

The walkthrough starts the Rust personal agent and Bento on loopback with a scripted drafting model. The **drafting model** is the model a personal agent can use to write the text of an answer from the notes it holds. Scripting it means the walkthrough needs no model account. It exercises approval, a later update and revocation.

To run the recipient check with the Rust reference company agent, use `make recipient-check-reference`. To run it with Bento, use `make recipient-check-bento`.

To exercise the person's actual buttons in Chrome and inspect what Bento holds after each step, run `make browser-check`. [Browser check prerequisites and instructions](conformance/CHROME.md).

## Draft status

The current public edition is tagged `v0.2.0-draft.4`. Version 0.1 expected the company to start with a permission id. Version 0.2 adds a request and a decision in the person's browser before the first read, so implementers of 0.1 need to update the connection flow. Draft 4 adds one rule a company agent meets: `question`, `purpose` and `account` hold no character that a screen may leave out, such as the zero-width space U+200B (the characters Unicode marks Default_Ignorable_Code_Point), or the request gets 400. [Interoperability results](INTEROPERABILITY.md) cover the Rust personal agent and a Go personal agent that an independent AI implementer built from the specification, the recorded examples and a description of the test controls. The Go agent is not in this repository.

## Hosted models

A person can set up their personal agent with a local drafting model or a hosted one. With the optional Claude Code adapter, Anthropic processes the inputs the personal agent gives its drafting model and its **removal check**. The removal check is the personal agent's test that a new text leaves out everything the person removed (rule 6 of section 5). The protocol's privacy boundary describes only what the company receives.

## Report an attempt

If you try the draft in an app you maintain, we would like to hear what preference your app needed and where you first needed help. A partial attempt is welcome. [Report an implementation attempt](https://github.com/ogabrielluiz/openangel/issues/new?template=implementation-report.md). For questions about ambiguous requirements, include the draft tag and the behavior you expected in [GitHub Issues](https://github.com/ogabrielluiz/openangel/issues).

## Name

The name draws on the guardian angel idea in Scott Alexander's [Against Against Handover](https://www.astralcodexten.com/p/against-against-handover) and Gwern's [Guardian Angels](https://gwern.net/guardian-angel).

## License

OpenAngel's original specification, documentation, examples, and source code are licensed under the [Apache License, Version 2.0](LICENSE). This grant also covers those materials as published in [the first public draft](https://github.com/ogabrielluiz/openangel/releases/tag/v0.2.0-draft.1). Third-party materials retain their respective licenses. See [third-party notices](THIRD-PARTY-NOTICES.md).
