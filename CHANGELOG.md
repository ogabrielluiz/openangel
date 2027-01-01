# Changelog

This file lists what each draft of OpenAngel 0.2 changed, newest first. Drafts are tagged `v0.2.0-draft.N`. Each entry traces to a commit or a document in this repository. [INTEROPERABILITY.md](INTEROPERABILITY.md) has the test results for each draft.

Each entry says who has to act on it:

- **Company:** a rule for the organization operating the company agent changed.
- **Company agent:** a rule or a check a company agent meets changed.
- **Personal agent:** a rule or a check a personal agent meets changed.
- **No action:** documents, tools or checks only. No duty of any party changed.

[GOVERNANCE.md](GOVERNANCE.md) says what a draft means. Nothing here promises that a later draft keeps an earlier rule.

## Unreleased

- **Personal agent.** When the person approves a text that they refused, the whole refusal ends (section 5, rule 10, [proposal 0016](proposals/0016-approving-a-refused-text-ends-the-refusal.md)). In draft 8, typing the text or approving it for a new request ended only the limit on that text, and the limit on other texts went on. No message changes. The sample personal agent already ended the whole refusal.
  - A refusal ends only when the person types the refused text and approves it, approves it for another request, approves it when you ask about it because of rule 15, or removes a sentence so that what is left is that text. Each of these counts only for the same company, account, question and purpose (rule 10).
  - From then on, that refusal no longer keeps you from asking about another text or letting one of your own take effect (rule 10).
  - Keep what the person removed, and each text that they refused, in the record until the removal or the refusal ends. One that has ended need not be there, and it stays ended when an older copy of your store still has it. If you cannot tell an ended one from a lost one, treat it as lost (rule 15).
  - An agent that goes on waiting after an approval that ended a refusal still follows the rules, unless rule 3 makes it ask.
- **No action.** The sample personal agent refused a read whose `received` had ten digits or more with a 404. It now reads a number of any length, and ignores one above every version it has sent, as section 3 says.
- **No action.** The new [proofs](proofs/README.md) are eight small programs that follow rules of the specification. A compiler checks their proofs. A tool gives the programs' answers, so you can compare your own agent with them.
- **No action.** The Python SDK is now `0.1.0a3`, and reads times as section 6 says. `0.1.0a2` refused every time in the year 0000, and with Python 3.14 or newer it accepted `24:00:00` as a time.
- **Privacy fix. No action, unless you have drafted with Claude Code.** If you still do, update your copy of this repository and restart [the adapter](implementations/personal-agent/README.md#draft-with-claude-code) with the same key file. If your agent runs an older draft than 8, take [these steps](implementations/personal-agent/README.md#move-from-an-earlier-draft) instead. When a company's question, its purpose or a note held an `@` in front of the path of a file or folder, Claude Code opened it on your computer and sent what it found to Anthropic, or to another service if your Claude Code settings name one, together with the prompt. The adapter now turns that off, but an administrator's setting can turn it on again.
  - The contents went out when you opened the company's request, before you decided anything. If your agent kept the answer current, they went out again with each later draft whose prompt still held the path.
  - A draft could repeat the contents. The company could then read them in the answer that you approved. If your agent kept the answer current, the company could also read them in a later text that you had not seen. Up to draft 7, your agent could send such a text without asking you. In draft 8, it can do so only if you turned off **Show me each new text first**.
  - To see whether a company may have tried this, look for such a path in the questions and purposes that `GET /owner/history` lists. Read every page (`after` gets the next one). If you moved to draft 8, look in the history of your old agent too.
- **Privacy fix. No action, unless a model has written drafts for your sample personal agent, or for an agent of your own.** Such a draft could hold something private that the company's question did not ask for. The sample agent now gives its model stricter instructions. A model can still make a mistake, so look at each draft.
  - **From the purpose.** The model that drafts your answer reads the company's question and its purpose. In tests with made-up notes, a purpose such as "To plan a menu that fits your health and your budget" often brought notes about a medicine and a late rent into the draft. So did some purposes that asked for such a note. The agent now tells its model that the purpose can make the question narrower, never wider, even if it speaks of safety.
  - **From an open question.** In the same tests, a question such as "Has anything changed since your last order?" often brought a note about a separation or about money into the draft. A draft also often gave a private note as the reason for an answer. The agent now tells its model to leave out a private reason that the question does not ask for. When the question is open, the model should leave out every private matter, except what the company has to know to keep you safe, such as an allergy.
  - **When a draft leaves out too much.** Some drafts are now shorter or empty. A draft can leave out something that you want the company to know, even if one of your notes asks to tell it. Then tell the company yourself. Do that with an allergy in any case, because a company must not treat an answer as a statement about safety (section 4).
  - **From your Claude Code account.** When you sign in to Claude Code with an account, it sends the email address of that account with each request. A draft could hold that address, or a first name from it. The adapter now tells the model to leave the address out. It also refuses a draft with an email address that is in neither your notes nor the company's text.
  - **What a company could read.** You saw such a text in the draft before you first shared it. If your agent kept the answer current, the company could also read one in a later text that you had not seen. Up to draft 7, your agent could send such a text without asking you. In draft 8, it can do so only if you turned off **Show me each new text first**.
  - **If you run the sample agent of draft 8**, take these steps in order. The update rewrites nothing that your agent already wrote, not even the draft of an open request.
    1. Open the page of each active permission. Press **Stop sharing** if a text there says too much, either the one that the company can read or the one under **Waiting for you**. Press it too if the page says that the company can read a new text before you have seen it.
    2. Update your copy of this repository, build the agent again and restart it. If you draft with Claude Code, restart [the adapter](implementations/personal-agent/README.md#draft-with-claude-code) too, with the same key file.
    3. To share again where you stopped, connect again from the company's app. An app on one of the SDKs can ask again once it has read that you stopped. The page of the old permission then lists a later read, marked **Nothing**. Read the new draft before you share it, and leave **Show me each new text first** on.
  - **If you run the sample agent of an older draft**, follow [these steps](implementations/personal-agent/README.md#move-from-an-earlier-draft) instead. They stop each permission before you update.
  - **If you no longer run the agent**, leave it off. Its permissions are still active, so companies could read your answers again if you start it. While it is off, each company has to stop using an answer within the period that you approved.
  - **To see what a company could read until now**, look at the `version` entries of `GET /owner/history`. Read every page (`after` gets the next one). If the agent is off, or if this release cannot open its data, run `sqlite3 data/openangel.sqlite "SELECT event FROM history"` instead, with your data directory in place of `data`. If you moved to draft 8, do the same with the data directory of your old agent.
  - **If you wrote your own personal agent**, check what it tells its model about the purpose and about private matters. If it calls Claude Code itself, keep the email address of the account out of its drafts too. Then show the person each text that a company can read and each text that waits, because a model with the old instructions wrote them.

## v0.2.0-draft.8 (2026-12-26 UTC)

The entries below sum up each change, and the [specification](spec/openangel.md) has the exact rules. Update in this order.

1. If your app uses one of the SDKs, [install the new one](sdks/README.md#install-a-package) first. The SDKs of draft 7 ignore the new browser return, and the new SDKs ignore the old one. If the people who use your app run personal agents of draft 7, keep the SDKs of draft 7 until those agents change.
2. If you run the sample personal agent, [stop each permission in the old one](implementations/personal-agent/README.md#move-from-an-earlier-draft). Keep it running until the page of each permission lists a later read, marked **Nothing**, or until the period that the page names has passed. The company then knows that you stopped, or had to stop using your answer.
3. Start the new personal agent with a new data directory. Add each company again, give it its new credentials, and connect again from each app. The new agent cannot stop what the old one shares.

- **Company agent and personal agent.** The browser's return now names the personal agent ([proposal 0015](proposals/0015-the-return-names-the-personal-agent.md)). It is the only message that changes. The [recorded example](examples/lunch-paragraph/README.md) shows it.
  - **Personal agent.** Add `iss`, your own origin, to the return, after a yes and after a no (section 3).
  - **Company agent.** Compare `iss` with the origin of the personal agent that you asked. A return that names another one, or none, does nothing (section 4).
  - A company agent with this rule cannot connect to a personal agent of draft 7. The TypeScript and Python SDKs of draft 7 ignore a return that has `iss`, so change them first. The new ones are `0.1.0-alpha.2` for TypeScript and `0.1.0a2` for Python.

- **Personal agent.** Under keep current, the person sees each new text before the company can read it, unless they turn that off (section 5, rule 10, [proposal 0012](proposals/0012-see-each-new-text-first.md)). Drafts up to 7 let a version take effect before the person had seen it. No message changes.
  - Show this as a choice on the decision screen. Seeing each new text first is the choice until the person changes it. Say there that, if they turn it off, the company can read a text that they have not seen (rule 10).
  - Do not tell the company whether they turned it off, or that a text waits (rule 10).
  - While there is a current version, ask the person to approve a text only when that text is due and the company agent has said that the current version arrived. Do not ask again sooner than `lastsSeconds` after you last asked. Rule 10 names the texts that these two limits do not cover. While the answer is set aside, there is no current version (rule 14).
  - When the person refuses a text, the current one stays. Do not let the refused text take effect or ask about it again, until they type it, approve it for a new request, or remove a sentence from the current text so that what remains is the refused text (rule 10).
  - After a refusal, ask about no other text, and let no other text of your own take effect, until what the answer may say has changed since the refused text was written. Neither this limit nor the one on the refused text covers a text that rule 15 makes you ask about (rule 10).
  - Count a refusal also when the text no longer waits or the permission has ended. If the person refuses a text that the company can already read, tell them so (rule 10).
  - If the person approves a waiting text and it does not take effect, tell them that it was not sent. Drop a text that can no longer take effect (rule 13).
  - When the person removes a sentence from a text already shared, the text without it still takes effect at once. Make it from the last text alone, so that it says nothing that the last one did not (rule 6). Drop a waiting text that says something the person removed (rule 12).
  - After a press, the next screen can show another text or other terms. Do not count the second press of a double click as a decision on those (rule 1).
  - Protect every other screen on which the person approves a text, removes something, puts it back, sets the answer aside or stops sharing in the same way as the decision screen. Do not count a post that another website makes the browser send, and never let another page show the screen inside it (rule 1).
  - For a permission from an earlier draft, show each new text first.

- **Personal agent.** A new yes ends the older permission for the same company, account, question and purpose (section 5, rule 5, [proposal 0014](proposals/0014-a-new-yes-replaces-the-older-permission.md)). Compare the account, the question and the purpose with all white space taken out. A company with a second client id counts as another company. No message changes. A company that asks the same question twice, for the same account and purpose, loses the first permission with the second yes.
  - Name on the decision screen the active permission that a yes would end. If that is no longer right, or if more has to stay removed than when the screen was made, do not count the yes, and show the screen as it is now (rule 5).
  - End the older permission in the same step as the yes, as if the person had revoked it. Say in the history that a new yes ended it (rule 5).
  - In that step, also end each open request for the same company, account, question and purpose that came before the one that the person answered. It no longer counts as open (section 3). A later request stays open (rule 5).
  - What the person removed from their last answer stays out of the new one, also when that permission has ended, when the company never read it or when a restore lost it. The same holds for what that answer took over from an earlier one, and for each text that they refused (rule 5).
  - A removal ends when the person puts it back, or when they approve a text into which they typed it. On the decision screen, removing a sentence or putting it back counts only with the yes (rule 6).
  - After a newer yes, count a refusal on a page of the older permission for the newer one (rule 10).
  - If the company never reads the new permission, do not bring the older one back (rule 2).
  - Until the company has read the new permission, keep a way back to the company for the browser session that said yes. Answer the same yes by sending the browser back again. After any other press or visit, say that the person already shared an answer, and offer the way back. Both end at `decideBy`, and also when the person stops the permission or a newer yes ends it (rule 2).
  - When the person tries to stop a permission that has ended, or that you removed because the company never read it, while a newer one for the same question goes on, say that nothing was stopped and lead them to the newer one (rule 7).
  - If a person already has two such permissions from an earlier draft, end all but the newest.

- **Personal agent.** A restore of older data no longer undoes a stop, a removal, a refusal or an answer set aside (section 5, rule 15, [proposal 0013](proposals/0013-a-restore-does-not-undo-a-stop.md)). No message changes.
  - Keep a record of these decisions in a place that a restore does not change. Rule 15 lists what it holds. Write each change to the record before you change the data. Record each of them also when the data has lost the permission.
  - Answer each read from the record and the data together, in the order that rule 15 gives. If the data has lost the permission, answer 404, also when the record says that it ended. Any other permission that has ended returns `revoked` or `expired`, also when the restore lost its newest text.
  - If a restore lost the newest text of an active permission whose answer is not set aside, fail its reads with a 5xx. Ask the person to approve a text or to set the answer aside. If they remove something then, set the answer aside, in place of the text without it. The 5xx ends when they approve a text, when the answer is set aside or when they stop sharing.
  - Give each text that takes effect a version above the highest one in the record. Treat each request in the record as decided. A yes also ends an older permission that only the record knows. The screen cannot name that one, and the yes still counts.
  - If the record is missing, or lacks a change that the data has, answer no read, except with a 5xx.
  - When you add the record to data from an earlier draft, fill it from that data once, before you answer a read. After that, a missing record counts as lost, and the line above applies.

- **Personal agent.** If you run the [sample personal agent](implementations/personal-agent/README.md), [stop each permission in the old one first](implementations/personal-agent/README.md#move-from-an-earlier-draft). The new agent does not open a data directory of draft 7. Start it with a new directory, and connect each company again. It keeps the record in `record.sqlite`. It follows the changes above, except in five places.
  - It cannot remove a sentence from a text already shared (rule 6). To leave one out, stop sharing, wait until the company has read that, connect again and remove the sentence before you share.
  - When the person clears a sentence and shares, it does not check whether the others say the same thing (rule 6). Read them before you share.
  - When nothing is left that the answer may say, it leaves the answer in place and does not set it aside (rule 14).
  - When its check says that a new text tells something that was removed, it asks the person and does not drop that text (rule 12).
  - Only **Put back** ends a removal. Typing the words into a text that the person approves does not (rule 6).

- **No action.** The [sample personal agent](implementations/personal-agent/README.md) starts again after it was killed while it saved something. Before, it could refuse its own data directory and ask for a new one, although nothing in it was lost.

- **No action.** The [recipient check](conformance/README.md#recipient-check) has a new step, `wrong-agent`. The [personal check](conformance/README.md#personal-agent-check) requires the personal agent's origin in each return.

- **No action.** The [retry experiment](experiments/request-retry/README.md#what-survives-a-restart) can recover the original request after the company agent restarts. The personal agent limits how many replies it stores per company. [Proposal 0002](proposals/0002-lost-reply-to-a-new-request.md) remains open. The experiment does not change the default builds or the SDKs.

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
