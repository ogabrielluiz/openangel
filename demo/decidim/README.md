# Find a bench without casting a vote

A resident asks a private guide to find an existing proposal for Praça do Ipê. She approves “Quero um banco na sombra.” (I’d like a bench in the shade.) She leaves out her reason.

Two proposals in [Decidim](https://decidim.org/) have the same title, *New bench*. Both mention seating and shade. The parent of the **Shade** term changes its meaning.

| Proposal | Provides | Missing | What the guide shows |
| --- | --- | --- | --- |
| New bench, in full sun | Seating | Shade | Nothing |
| New bench, in the shade | Seating, Shade | | This proposal |
| Fountain | Drinking water | | Nothing until she asks for water |

The resident gave the guide permission to look something up. A neighbor has already voted for and liked the shaded bench. Nothing the resident does in this walkthrough should add, change or remove anyone’s public participation.

## Run it

Use a local Docker engine running Linux containers, Python 3.11 or newer, Rust and Make. From the repository root run

```sh
make decidim-check
```

The first build downloads a Ruby image, Debian packages and gems. It can take several minutes. No hosted Decidim instance, account, model or API key is needed. The container runs with networking disabled, uses a temporary PostgreSQL database and is removed on exit. Docker keeps its build cache. During migration Rails may warn about PostgreSQL type `to_regclass` (OID 2205). Check the exit status and the five `PASS` lines.

For the fast check, run `make decidim-test`. It uses a sample GraphQL response with the same Rust agent and Python SDK. This is the version included in `make check` and CI. Only `make decidim-check` runs Decidim and inspects PostgreSQL.

## What crosses each boundary

1. The [fixture](fixture/square.rb) boots Decidim 0.32.3 on Rails with PostgreSQL 15. It enables creating proposals, voting and liking. An anonymous Rails integration session posts a [fixed GraphQL query](fixture/proposals.graphql) to Decidim’s `/api` route in process. It reads the public catalog **before** the resident connects. The container waits for end of input and rejects any byte from the guide.
2. The [driver](check.py) provisions a fictional account and scripts the Rust personal agent’s sign-in and approval forms over loopback. It passes the browser return URL to the Python SDK. The resident first declines, then shares just the bench sentence with Square Guide.
3. The [guide](guide.py) maps two Portuguese sentences to features in this particular catalog. It reads the SDK’s current answer for each lookup. A match needs every requested feature under *Provides* and none under *Missing*. The guide ignores unpublished and withdrawn proposals. It refuses partial catalogs, leaves ambiguous matches unselected and has no Decidim credentials or action interface. A negation or “Vote por mim.” (Vote for me.) produces no selection.
4. The driver edits the answer, clears it, restores it and lets the five-second test deadline pass without a refresh. It checks that the selection disappears, resumes after a fresh read and disappears again when the guide reads the revocation. Reopening the SDK keeps the permission stopped. The guide’s temporary directory holds only its [receipt](../../sdks/README.md#storage-and-trust).
5. The fixture reads all proposal, vote and like rows again and compares them with the rows from before the query. A change to an existing row fails even if all three counts stay the same.

To check the detector, in a disposable copy insert this line immediately before the final `abort "Participation changed"` in [square.rb](fixture/square.rb) and rerun `make decidim-check`.

```ruby
Decidim::Proposals::VoteProposal.call(Decidim::Proposals::Proposal.last, neighbor)
```

The neighbor now casts an extra vote in the test database. Expect `Participation changed` and a nonzero exit.

## Scope

This example exercises the existing [purpose rule](../../spec/openangel.md#other-limits-on-use). The guide keeps the mapping local. OpenAngel carries the approved answer and the request’s purpose. Neither taxonomy terms nor Decidim actions are part of the protocol.

The catalog is a single snapshot of a fictional process with one proposals component. The mapping depends on its English taxonomy labels. This exercise covers neither general language understanding nor changes to the catalog after the lookup starts. The comparisons observe the three tables at two points and the guide’s receipt directory. They cannot detect a write undone between observations, prove deletion from other stores, or attest to another company’s behavior. The resident’s decisions are scripted. There is no browser UI or live public participation in this check.
