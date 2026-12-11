# 0006 Recorded refusals

## Status

open

## Summary

`examples/` records only 200, 201 and 404 responses. The specification describes 400, 401, 429 and other refusals that have no recording. The specification now says that a recording is informative and that the specification wins, so what is open is whether to add recordings, not which source is true.

## Problem

The section "Conventions" says of the recorded exchanges in `examples/lunch-paragraph/`: "They are informative. They do not record every refusal this document describes." It also says: "Where this document and a recording or a schema disagree, this document wins." So the specification is the authority over the recordings, and a missing recording leaves no rule open.

The refusals the specification describes include 401 `invalid_client` from the token path (section 2), and 400, 401 and 429 from the request path, and 401 and 404 from the read path (section 3). The files in `examples/lunch-paragraph/wire/` carry only the status codes 200, 201 and 404.

For a 400, a 401 or a 429 the only source is the prose. The prose says the code and, for the token, the body form (RFC 6749, section 5.2). Section 6 says: "Its body MUST be a problem detail (RFC 9457) for a human to read." It does not say which members the problem detail has.

It matters to an implementer because a refusal with no recording has no example to compare with. A company agent's handling of a 401 (get a new token, try again once) is a rule that the recorded exchanges never exercise.

The repository regenerates the recordings with `make examples`. `make test` runs `cargo test --workspace`, which includes the test `lunch_examples_match_real_exchanges` in `implementations/personal-agent/tests/recorder/main.rs`. That test compares the recorded bytes with a fresh recording. Adding recordings changes `examples/` and what that test compares.

## What changes for a company agent

Nothing in the rules. It would have recordings to test its handling of a refusal against.

## What changes for a personal agent

Nothing in the rules. The reference personal agent would have to produce the same recordings, and another one could compare.

## Compatibility with earlier drafts

None. Recordings are informative, and the specification wins where they disagree.

## Options considered

Add recordings of 400, 401 and 429 to `examples/`.
- Company agent: more to test with.
- Personal agent: the reference one must produce them. A 429 needs five requests open at once, because the reference has a fixed limit of five open requests (`MAX_OPEN_REQUESTS` in `implementations/personal-agent/src/domain/request.rs`), or the limit has to become settable.
- Specification: the sentence "They do not record every refusal this document describes." can go, or shrink. `examples/` changes, and so does whatever checks it.

Record them somewhere else and leave `examples/` as it is. The "Reference faults" table in `conformance/README.md` lists rules that the reference recipient can be made to break. It does not list recorded refusals, so a new place would be needed.
- Company agent: recordings would be about the check, not the wire.
- Personal agent: none.
- Specification: a sentence pointing to them.

Keep the sentence as it is. The refusal's form is its code and its prose rule.
- Company agent and personal agent: no change.
- Specification: no change.

## Open questions

- Which refusals count? A 404 for a read with neither query member is already recorded (`bento-no-query`). The three 404 causes in section 3 share one response, so one more recording may cover them.
- Should the problem detail's members be fixed, so a recording means something?

## Decision

