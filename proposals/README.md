# Proposals

A proposal is how a rule of OpenAngel changes. It sets out a problem in the current specification, the ways to fix it, and what each way costs the company agent and the personal agent.

A proposal changes nothing by itself. The rules are the text of [the specification](../spec/openangel.md). A rule changes only when the editor accepts a proposal and the specification text is changed. A proposal that is not accepted has no effect, and nothing here says when or whether one will be.

## Statuses

Each proposal has a status line.

| Status | Meaning |
| --- | --- |
| open | Written down. The editor has not decided. |
| accepted | The editor has decided to make the change. The specification text has not changed yet. |
| in the specification | The specification text now says it. |
| declined | The editor decided not to make the change. The proposal stays, with the reason. |

## How to write one

1. Check the table and [open pull requests](https://github.com/ogabrielluiz/openangel/pulls) for related work. Copy [TEMPLATE.md](TEMPLATE.md) to a new file in this folder using the next free four-digit number and a short name in lowercase letters, digits and hyphens, like `0001-short-name.md`.
2. Set the status to `open`. Quote the specification sentence you are writing about and give its section. Fill in the template and leave the Decision heading empty.
3. Add an `open` row to the table below. If another proposal takes the same number first, renumber yours before merging.
4. [Open a pull request](../CONTRIBUTING.md#open-a-pull-request) with just the proposal and its row. You can start with an idea and a test plan. Keep prototypes on a branch, in a separate repository or in a clearly marked experiment. Save changes to the protocol for a separate pull request after acceptance.

Describe the problem before the answer. Give two or three options and what each costs each party. A proposal may say which option its author prefers, but the editor decides.

## Evidence before acceptance

An open proposal is a place to discuss a problem. To move a rule to `accepted`, the editor first reviews the evidence below. Keep it in the proposal when the rule moves to `in the specification`.

1. Under **Implementation evidence**, link runnable code and identify the revision, setup and fictional inputs. A small prototype is enough if it demonstrates the change.
2. Under **Interoperability results**, link a reproducible report. Name the implementations on both sides, give the commands, and compare the expected and observed behavior. Exercise the changed path and a failure or refusal. Identify simulated steps and missing coverage. See [reporting a result](../INTEROPERABILITY.md#reporting-a-result).
3. Explain what an older peer in each role observes, any migration and the effect on privacy. For operator duties that a wire test cannot show, describe the separate operational check and its limits.

The editor records the decision and its rationale, including unresolved objections. A decline needs a reason and can happen before there is code. The records for [expiry](0009-expired-answer.md) and [deletion](0010-copies-of-a-deleted-answer.md) link earlier results retrospectively.

Run `make check-docs` after staging the proposal. It checks the index, status and decision, and looks for Markdown links under the two evidence headings for adopted rules. Reviewers still need to assess the evidence, including external links.

## Who decides

The editor decides. See [GOVERNANCE.md](../GOVERNANCE.md).

## Proposals

| Number | Title | Status |
| --- | --- | --- |
| [0001](0001-version-in-the-messages.md) | A version in the messages | open |
| [0002](0002-lost-reply-to-a-new-request.md) | A lost reply to a new request | open |
| [0003](0003-when-a-request-counts-as-open.md) | When a request counts as open for the 429 limit | in the specification |
| [0004](0004-one-attempt-per-browser.md) | One attempt per browser | open |
| [0005](0005-the-unicode-version.md) | The Unicode version | open |
| [0006](0006-recorded-refusals.md) | Recorded refusals | open |
| [0007](0007-json-details.md) | JSON details | open |
| [0008](0008-references-for-named-mechanisms.md) | References for named mechanisms | open |
| [0009](0009-expired-answer.md) | No answer on an expired permission | in the specification |
| [0010](0010-copies-of-a-deleted-answer.md) | Copies of a deleted answer | in the specification |
| [0011](0011-owner-approved-registration.md) | Owner-approved app registration | open |
| [0012](0012-see-each-new-text-first.md) | The person sees each new text first | in the specification |
| [0013](0013-a-restore-does-not-undo-a-stop.md) | A restore does not undo a stop or a removal | in the specification |
| [0014](0014-a-new-yes-replaces-the-older-permission.md) | A new yes replaces the older permission | in the specification |
| [0015](0015-the-return-names-the-personal-agent.md) | The return names the personal agent | in the specification |
| [0016](0016-approving-a-refused-text-ends-the-refusal.md) | Approving a refused text ends the refusal | in the specification |

## Known gaps not yet written up

These are places where the specification is silent and an implementer has to choose. Each was checked against the current text. None has a proposal yet. Where the text answers part of a gap, the gap says what is left.

- The shortest permitted id. Section 1 gives "at most 128" characters and no minimum.
- How a read's query is parsed. Section 3 says the company agent MUST put exactly one of two things in the query, and that the personal agent MUST answer 404 to a read that carries neither. The text already answers a read that has no member, and a read with both, since exactly one is required. What is open: a repeated member, an unknown member, and a `received` that is not a plain whole number.
- What the return address may contain. Section 1 gives the return address "such as" a plain URL. The specification does not say what the personal agent does when it already has a query or a fragment, or which redirect status it uses to send the browser back.
- A change of account in the middle of an attempt. Section 3 says the answer goes to the account the request named, and section 4 says the company agent MUST tie the permission to the account the request named. What is open: whether the company agent MUST refuse a return when the session now shows another account.
