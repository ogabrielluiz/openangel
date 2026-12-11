# Governance

## The editor

OpenAngel has one editor: the owner of the GitHub repository ogabrielluiz/openangel. The editor decides what goes into the specification. Anyone can propose a change. The editor accepts or declines it.

How the editor might hand the work over or add editors is not decided.

## How a proposal moves

A proposal is a file in [proposals/](proposals/README.md). It has one of four states.

1. **Open.** Someone has written the proposal and it is under discussion.
2. **Accepted.** The editor has decided that the rule should change. The proposal records the decision and the reason.
3. **In the specification.** The change is in [spec/openangel.md](spec/openangel.md), with the overview, schemas, examples and [CHANGELOG.md](CHANGELOG.md) changed to match.
4. **Declined.** The editor has decided not to make the change. The proposal records the decision and the reason.

The editor's decision is written in the proposal itself. An accepted proposal does not set a date for the change.

Editorial fixes ([CONTRIBUTING.md](CONTRIBUTING.md)) do not need a proposal.

## How a draft is published

The editor publishes a draft by following [docs/releasing.md](docs/releasing.md). A draft is an annotated tag named `v0.2.0-draft.N`. Publishing the branch, the tag and a GitHub release is the editor's step.

## What a draft means today

OpenAngel 0.2 is a draft. Drafts have changed rules. Draft 4, for example, added a rule that company agents meet: a request holds no default-ignorable character in `question`, `purpose` or `account`. [CHANGELOG.md](CHANGELOG.md) lists every change, and says which ones a company agent or a personal agent has to act on.

Nothing in this repository promises that a later draft keeps a rule, a message or a data format of an earlier one.
