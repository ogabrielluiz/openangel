# Changelog

This file lists what each draft of OpenAngel 0.2 changed, newest first. Drafts are tagged `v0.2.0-draft.N`. Each entry traces to a commit or a document in this repository. [INTEROPERABILITY.md](INTEROPERABILITY.md) has the test results for each draft.

Each entry says who has to act on it:

- **Company:** a rule for the organization operating the company agent changed.
- **Company agent:** a rule or a check a company agent meets changed.
- **Personal agent:** a rule or a check a personal agent meets changed.
- **No action:** documents, tools or checks only. No duty of any party changed.

[GOVERNANCE.md](GOVERNANCE.md) says what a draft means. Nothing here promises that a later draft keeps an earlier rule.

## Unreleased

- **No action.** The [retry experiment](experiments/request-retry/README.md#what-survives-a-restart) can recover the original request after the company agent restarts. The personal agent limits how many replies it stores per company. [Proposal 0002](proposals/0002-lost-reply-to-a-new-request.md) remains open. The default builds and SDKs are unchanged.

- **No action.** The [Rust personal agent](implementations/personal-agent/README.md#run-locally) follows the open proposals [0012](proposals/0012-see-each-new-text-first.md), [0013](proposals/0013-a-restore-does-not-undo-a-stop.md) and [0014](proposals/0014-a-new-yes-replaces-the-older-permission.md). It keeps what the person decided in a second file, `record.sqlite`. It does not open a data directory of draft 7. [Stop each permission in the old agent first](implementations/personal-agent/README.md#move-from-an-earlier-draft). Then start with a new directory and connect each company again.

- **No action.** The open proposal [0015](proposals/0015-the-return-names-the-personal-agent.md) adds `iss` to the browser return. The Rust personal agent sends it. Both SDKs, Bento and the reference company agent compare it, so they cannot connect to a personal agent of draft 7. The SDKs are now `0.1.0-alpha.2` for TypeScript and `0.1.0a2` for Python. The [recipient check](conformance/README.md#recipient-check) has a new step, `wrong-agent`, and the [personal check](conformance/README.md#personal-agent-check) requires `iss` in each return.

- **No action.** The [Rust personal agent](implementations/personal-agent/README.md) starts again after it was killed while it saved something. Before, it could refuse its own data directory and ask for a new one, although nothing in it was lost.

## v0.2.0-draft.7 (2026-12-23 UTC)

- **Personal agent.** [Proposal 0003](proposals/0003-when-a-request-counts-as-open.md) clarifies the [limit on open requests](spec/openangel.md#open-request-limits). If you enforce a limit, count a request from creation, even if the company agent loses the 201. Stop counting on approval, refusal or `decideBy`, whichever comes first. Count per company. A different token, account or browser for the same company does not give it a separate limit. A 429 creates no request. Approval frees a place before the first read, which still has the original deadline. The messages are unchanged.

- **No action.** The [retry experiment](experiments/request-retry/README.md) tests recovering a lost reply with a key. It needs a separate build and disposable storage. [Proposals 0001 and 0002](proposals/README.md#proposals) remain open.

- **No action.** The [vocabulary experiment](experiments/vocabulary/README.md) tests whether two apps with different terms can use an approved answer for the stated purpose. The apps keep their own mappings. No shared vocabulary or field was added.

- **No action.** A [two-app example](demo/suggestions/README.md) tests how Parks and a council use the same suggestion. Run `make suggestion-check` to catch a lookup that treats a suggestion as a vote. The Python [Reading Room](sdks/examples/reading_room.py) now starts on loopback without a reverse hostname lookup.

- **No action.** The [first-check guide](docs/implement.md) shows how to test a new company or personal agent against a working peer. If the checker cannot launch a program, it now names the agent that failed to start.

- **No action.** A [Decidim example](demo/decidim/README.md) uses a resident’s answer to find a public proposal. Run `make decidim-check` with Docker to verify that proposals, votes and likes stay unchanged. CI exercises the guide with a sample catalog.

- **No action.** CI now runs [the full interoperability suite](conformance/README.md) on pull requests and pushes to `main`. The [proposal process](proposals/README.md#evidence-before-acceptance) requires implementation and interoperability evidence before acceptance. New [issue forms](https://github.com/ogabrielluiz/openangel/issues/new/choose), [review guidance](CONTRIBUTING.md) and [design principles](docs/design-principles.md) explain how to contribute.

- **No action.** The [contribution guide](CONTRIBUTING.md) now covers a first change from a fork and a separate path for protocol proposals. `make setup` installs the Node dependencies used by CI.

- **No action.** The sample personal agent advertises its endpoints and offers [opt-in app registration](docs/registration.md). [Proposal 0011](proposals/0011-owner-approved-registration.md) remains open. Draft 6 credentials and permission messages are unchanged.

- **No action.** [Company SDKs for TypeScript and Python](sdks/README.md) add two local Reading Room examples. The SDKs can resume each other's connection from a private record without storing the answer. Bento now imports the shared TypeScript code from `sdks/typescript/src/core/`. Keep both directories in the checkout.

- **No action.** A [private HTTPS exercise](demo/https/README.md) connects two apps to a personal agent on another machine. The [recorded runs](demo/https/results/README.md) cover separate consents, a shared edit, an outage, revocation and restart. A [single-machine test](demo/https/results/README.md#fifteen-hours-with-the-app-tabs-closed) checks automatic renewal with both app tabs closed for 15 hours. Run `make https-lab-test` to check the records offline.

- **No action.** The README now opens with guardian angels, the idea OpenAngel is for, and shows the decision screen. The overview and the specification's abstract now say that the person decides what their agent shares, and for what purpose. The abstract said that the person approves a question before the company asks it. In 0.2 the company asks first, and then the person decides. No rule changed.

## v0.2.0-draft.6 (2026-12-12 UTC)

This is the first public release since draft 3. It includes the changes recorded below for the two local drafts, 4 and 5. If you are upgrading from draft 3, review the fresh storage requirements for both agents before starting either one.

- **Company and company agent.** [Proposal 0010](proposals/0010-copies-of-a-deleted-answer.md) defines which copies to delete on replacement, clearing, revocation and expiry. Section 4 covers operational storage, isolated backups with a finite lifetime and recovery without reviving old answers. No message changes. The personal agent’s history stays with the person.
- **Company agent.** The sample recipients now use a separate current record. An older state file alone cannot be used to upgrade. Use [fresh storage and new consent](docs/deletion.md#run-the-local-checks) if a trusted current record is unavailable.
- **No action.** `make check` now runs [five deletion and recovery cases](conformance/README.md#deletion-and-recovery-check) against each sample recipient. Use `make deletion-check` to run them separately.
- **No action.** The [recipient check](conformance/README.md#what-the-check-can-see) can inspect a binary state file with `--binary-state`. Both modes look for the exact UTF-8 bytes of the held answer and check for leftover copies in sibling files. The default still requires a UTF-8 state file.
- **Personal agent.** When a permission is `expired`, the personal agent MUST send `"answer": null` (section 3, [proposal 0009](proposals/0009-expired-answer.md)). The schema now rejects an answer with that status. The recorded exchange already follows this rule. The company agent still acts on `expired` even if a faulty sender includes text.
- **No action.** Sections 5 and 9 now distinguish what the protocol sends from what a company can infer. A company can compare versions even though it gets no edit or removal notice.
- **No action.** The first-read table in section 4 now spells out the existing status-first rule. A 200 with `revoked` or `expired` ends the permission even if the other members are missing. The browser return alone does not confirm the connection.
- **No action.** `make personal-check` checks a local personal agent's token and permission replies through expiry, answer removal, replacement and revocation. It covers expiry both before and after the first read. It uses local owner test controls. [Personal check instructions](conformance/README.md#personal-agent-check).

## v0.2.0-draft.5 (2026-12-11)

Tagged locally and never published on its own. Draft 6 includes these changes.

### Repository

- The repository is laid out as a protocol repository, with the specification first. The Rust personal agent moved from `personal-agent/` to `implementations/personal-agent/`. Bento, the example company agent, moved from `delivery-agent/` to `implementations/bento/`, and `app-reference/` moved into it. The walkthrough scripts, screens and the Chrome check moved from `scripts/` to `demo/`. (Commit bb18186.) No action.
- Where the specification and a recorded example or a schema disagree, the specification wins. The recorded examples and the schemas are informative. (Editor's decision for this round.) No action.
- New JSON Schemas in `schema/` for the messages, informative. `make check-schemas` checks that each is a valid schema and that every JSON body in the recorded exchanges validates against one. No action.
- Eight proposals in [proposals/](proposals/README.md), all open, on places where the specification leaves a choice or is silent. They change no rule. No action.
- New documents: an overview ([docs/overview.md](docs/overview.md)), this changelog, [CONTRIBUTING.md](CONTRIBUTING.md), [GOVERNANCE.md](GOVERNANCE.md), [SECURITY.md](SECURITY.md), [docs/releasing.md](docs/releasing.md), [docs/spec-style.md](docs/spec-style.md), [proposals/README.md](proposals/README.md), a spec question issue template and a pull request template. No action.
- `make check-docs` parses tracked files as CommonMark with tables and strikethrough. It checks local destinations in Markdown links, images and reference definitions, and in HTML `<a href>` and `<img src>` attributes. It lists lowercase protocol keywords in the specification. (Commit 7545e20 added the check.) `make check` runs the format and lint checks, the Rust tests, Bento's type check and tests, the Claude adapter's tests, the docs check and the schema check. (Commit a232be7 added the first version of `make check`. The schema check came later.) No action.
- A GitHub Actions workflow, `.github/workflows/check.yml`, runs `make check` on pushes and pull requests to `main`. (Commit 34fe229.) The workflow also installs `uv`, which the docs and schema checks need. No action.
- Live drafting settings (`DRAFT_ENDPOINT`, `DRAFT_MODEL`, `DRAFT_KEY_FILE`) are now required explicitly by the `make` targets that use them. (Commit a232be7.) No action.

### Specification

- The specification's rules use the BCP 14 keywords in capitals. Most name the party they bind as their subject; the conformance section says whom the others bind. [docs/spec-style.md](docs/spec-style.md) says how. **Company agent, personal agent:** the rules are worded afresh, so read the specification again. The conversion is meant to keep each rule's meaning. A change of meaning needs a proposal first.
- Where the old wording left room for more than one reading, the editor chose one when adding the keyword. Each party should check these:
  - **Company agent.** It MUST read a 200 body as JSON, whatever media type the response names (section 3). It MUST check that the text of a reply is a line of at most 1000 code points, and MUST NOT refuse a reply for any other property of the text (section 4).
  - **Company.** If the person shares once, the company MAY use the text for `lastsSeconds` and MUST NOT use it for longer (section 3).
  - **Personal agent.** When something has changed, it MAY write a new text (section 5, rules 11 and 14). One reading of the old wording made this a duty. If the person keeps the answer current, it MUST NOT replace a text on its own sooner than `lastsSeconds` after the text took effect (section 3). From `decideBy` on, it MUST NOT act on a yes (section 3). It MUST let a signed-in person submit the decision in a browser (section 3). It MUST let the person read the history and the text of every version (section 5, rule 8). It MUST answer with the status code whose meaning holds (section 3).
  - **Any party.** A response from an OpenAngel path MUST NOT be stored in an HTTP cache. This sentence names no party (section 6).
- New sections in [the specification](spec/openangel.md): an abstract, [status](spec/openangel.md#status-of-this-document), [conventions](spec/openangel.md#conventions), [conformance](spec/openangel.md#conformance), [security considerations](spec/openangel.md#8-security-considerations), [privacy considerations](spec/openangel.md#9-privacy-considerations), [IANA considerations](spec/openangel.md#10-iana-considerations) and [references](spec/openangel.md#11-references). The conformance section names the two conformance targets, the personal agent and the company agent. It is informative and adds no requirement. No action.

## v0.2.0-draft.4 (6e0a49f, 2026-12-10)

Tagged locally and never published on its own. Draft 6 includes these changes.

### Protocol text

- **Company agent must act.** `question`, `purpose` and `account` in a request hold no character that Unicode marks Default_Ignorable_Code_Point, such as the zero-width space U+200B. A request that breaks this gets 400. (Commit 0febb2e, clarified in 46c33ac. The README for draft 4 and INTEROPERABILITY.md name this as the one rule a company agent meets.) The specification adds that a company that needs joiners or variation selectors in these fields cannot ask yet (9550ccc).
- **Personal agent must act.** When the browser sends `Sec-Fetch-Site`, the personal agent uses it to tell the screen's own posts from another site's. The specification says Chrome sends `Origin: null` with those posts under `Referrer-Policy: no-referrer`. (Commit e931958; spec text in section 5, rule 1.)
- Clarified, no new duty: rule 6 of section 5 now says the company agent gets the changed text, or `answer` set to `null`, at its next read, and is not told that a sentence was removed. A company that stops reading is not told why its `useBy` passed. The recordings cover the messages between the two agents, not the browser steps. The spec's read example now shows `useBy` as recorded. (Commits 9550ccc, 237cd11.)
- The front page was rewritten around the parties, the flow and the promises, and later clarified: share once and keep current as two bullets, who changes the text, what `decideBy` and `useBy` mean, and what `lastsSeconds` means under each mode. (Commits d08adb4, 558a2d5, 237cd11, b0b8045, b587b2c, 464f8b6.) No action.

### Implementations

- **Personal agent (Rust).** It checks `Sec-Fetch-Site` on the sign-in posts too. (Commit 5b1f6ee.) The specification states this rule for the screen's posts only.
- **Personal agent (Rust).** It refuses a pending request whose text holds a default-ignorable character. The specification states no rule on pending requests. (Commit 30fca6e.)
- **Personal agent (Rust): needs a new data directory.** Draft 4 uses database schema version 20. An older directory is not opened. Keep the old directory and start with a new one. (Commits 1dd1486, 6e0a49f; INTEROPERABILITY.md.) A one-time upgrade was written in commit 764dd1d and replaced by this rule in 1dd1486, so the released agent has no upgrade.
- **Personal agent (Rust).** The browser sign-in code is its own file, `sign-in-code`, in the data directory. The owner token stays in `owner-token`. Browser sessions are cleared when the sign-in code is introduced or reissued. (Commits 78c5368, 1dd1486; implementations/personal-agent/README.md in 7e3c2dc.)
- **Personal agent (Rust).** The owner API's JSON decision route works only when the agent starts with `OPENANGEL_TEST_ACTIONS=1`. Otherwise it returns 404 after owner authentication. The agent then requires a loopback origin and prints a warning at startup and on its home page. The screen is the person's only way to a permission (section 5, rule 1). (Commits 7e3c2dc, 7b0e28f.)
- The demo scripts and the Chrome check clear that opt-in when they start a browser-facing agent. (Commit 5d2ff3c.) No action.

### Checks

- The recipient check passed all 71 steps with the reference recipient and with Bento, including offline expiry. It starts the Rust agent with `OPENANGEL_TEST_ACTIONS=1`. (INTEROPERABILITY.md; commit 7e3c2dc.)
- The Chrome check passed in Chrome 158.0.8127.108. (INTEROPERABILITY.md.)
- The Go agent was not run again on draft 4. (INTEROPERABILITY.md.)
- The recorder tests cover default-ignorable characters in requests and fetch metadata on consent posts. (Commits 30fca6e, 0febb2e, e931958.) No action.
- Documentation passages that an audit against the specification found wrong or misleading were fixed. (Commit e389576.) No action.

## v0.2.0-draft.3 (da57658, 2026-12-03)

### Protocol text

- **Personal agent must act.** The personal agent sends `Referrer-Policy: no-referrer` on every response from `/openangel/connect/{request}`, including a redirect to sign in and an error. In draft 2 only the screen carried it. (Commit 4353136; INTEROPERABILITY.md.)
- **Personal agent must act.** Every HTML page served on that path, including an HTML error page, prevents framing. Framing headers are optional on redirects and non-HTML errors. (Commit 4353136; INTEROPERABILITY.md.)
- **Personal agent must act.** A signed-in person can submit the decision in a browser with the screen's required headers in effect. (Commit 4353136.)

### Implementations

- The Rust personal agent sets the headers above in one place for the consent path. (Commit 4353136.)
- The demo's lunch change is an explicit replacement. (Commit e7a0e17.) No action.

### Checks

- New Chrome check, `make browser-check`, in which the person's decisions are made in Chrome and compared with what Bento holds. (Commits 87aa709, 5262cfc; [conformance/CHROME.md](conformance/CHROME.md).)
- **Company agent (when checked).** The recipient check tests share-once deadlines inside their observation windows. A missed window is reported as a fixture error with a nonzero exit. A recipient that reports a wrong deadline during the window still fails. (Commit ee7eff9; INTEROPERABILITY.md.)
- An implementation report issue template was added. (Commit 311cd65.) No action.
- Results: the recipient check passed 71 of 71 in each of four pairings (Rust and a later Go revision, each with the reference recipient and with Bento). The Chrome check passed with the Rust agent and the later Go revision. (INTEROPERABILITY.md.)

## v0.2.0-draft.2 (172619d, 2026-12-02)

- The repository is licensed under the Apache License 2.0, and this also covers the materials as published in draft 1. (Commit 172619d; LICENSE; README.) No action.
- No change to the protocol text, the implementations or the checks. (The commit changes `LICENSE`, `README.md` and three manifest files.)

## v0.2.0-draft.1 (781fb99, 2026-12-02)

The first public commit. It holds:

- The protocol text, `spec/openangel.md`.
- The Rust personal agent.
- Bento, a TypeScript example company agent, with its recorded pages.
- The recipient check, which tests company agents (71 steps).
- The recorded examples.
- Interoperability results for the Rust agent and a Go agent built by an independent AI implementer. These results are listed under draft 1 in [INTEROPERABILITY.md](INTEROPERABILITY.md).

## 0.1 to 0.2

In 0.1 the company agent started with a permission id. In 0.2 the company agent first sends a request, and the person decides in their own browser on their personal agent's screen. The company agent reads only after that. An implementer of 0.1 has to change the connection flow. (README of draft 4, "Draft status"; [spec/openangel.md](spec/openangel.md).)
