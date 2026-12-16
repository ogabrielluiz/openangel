# Governance

## The editor

The owner of [ogabrielluiz/openangel](https://github.com/ogabrielluiz/openangel) is the sole editor. The editor decides what goes into the specification. Anyone can propose a change, review it or publish an implementation report. Repository write access gives a collaborator permission to push a working branch. Only the editor decides proposals and publishes drafts.

How the editor might hand the work over or add editors is not decided.

## How a proposal moves

A proposal is a file in [proposals/](proposals/README.md). It has one of four states.

1. **Open.** Someone has written the proposal and it is under discussion.
2. **Accepted.** The editor has reviewed the [implementation and interoperability evidence](proposals/README.md#evidence-before-acceptance) and decided that the rule should change. The proposal records the decision and the reason.
3. **In the specification.** The change is in [spec/openangel.md](spec/openangel.md), with the overview, schemas, examples and [CHANGELOG.md](CHANGELOG.md) changed to match.
4. **Declined.** The editor has decided not to make the change. The proposal records the decision and the reason.

The editor's decision is written in the proposal itself. An accepted proposal does not set a date for the change.

The [roadmap discussion](https://github.com/ogabrielluiz/openangel/issues/2) collects possible priorities and release criteria. A comment, label or checklist there cannot change the specification or commit the project to a release.

Merging an open proposal puts it on the record for discussion. Its status stays open until the editor records a decision. [Editorial fixes and changes that implement an existing rule](CONTRIBUTING.md#which-change-are-you-making) do not need a proposal.

## How changes land

Use a pull request to change `main`. Anyone can comment or suggest revisions. The branch must be up to date, the `check` job must pass and review conversations must be resolved. The editor reviews contributions as [code owner](.github/CODEOWNERS). The editor can merge their own pull requests without a second reviewer. The same checks apply.

## How a draft is published

The editor follows [the release checklist](docs/releasing.md), tags a reviewed commit on `main` with an annotated tag named `v0.2.0-draft.N`, and publishes the GitHub release.

## What a draft means today

OpenAngel 0.2 is a draft. Drafts have changed rules. Draft 4, for example, added a rule that company agents meet: a request holds no default-ignorable character in `question`, `purpose` or `account`. [CHANGELOG.md](CHANGELOG.md) lists every change, and says which ones a company agent or a personal agent has to act on.

Nothing in this repository promises that a later draft keeps a rule, a message or a data format of an earlier one.
