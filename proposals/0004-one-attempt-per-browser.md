# 0004 One attempt per browser

## Status

open

## Summary

The specification ties an attempt to connect to the browser session where the person chose to connect. The recipient check's test interface adds three rules the specification does not state: one open attempt in total, a new one replaces the old, and a restart drops it.

## Problem

Section 3 says: "The company agent MUST keep `request` and `decideBy` with the browser session in which the person chose to connect." Section 4 says: "A company agent MUST NOT act on a return in any browser session other than the one that holds that `request`, and MUST NOT act on a return more than once. A return in any other session MUST do nothing." Section 3 also says that a personal agent "MUST always allow at least one" open request, so it may allow more.

[The test interface](../conformance/TEST-INTERFACE.md) says: "There is at most one attempt, whatever browser it belongs to." Of `POST /connect` it says: "The company agent first drops any open attempt, and then sends a request for a permission to the personal agent." Among the ways an attempt ends it lists: "The company agent restarted." and "An attempt to connect that was open when the company agent stopped is over when it starts again."

So the test interface has three rules that the specification does not:
- One pending attempt across all browsers, not one per browser.
- A second browser's connect replaces the first browser's attempt.
- A restart drops the attempt.

On restarts, section 4 says what a company agent remembers: "A company agent MUST remember two more facts, across restarts and after it deletes a text." The two are whether the permission is over, and the highest version it has kept. An attempt is not among them, so the specification does not say what happens to one across a restart.

The specification's text would allow a company agent to hold one attempt per browser session, to keep an attempt across a restart, and to keep an old attempt when a new one starts. The test interface says it "is test tooling. It is not part of the OpenAngel protocol".

It matters to an implementer because a company agent that follows the specification and keeps two attempts at once would not follow the test interface, though the specification does not call that wrong. Also, a dropped attempt leaves its request open at the personal agent (see proposals 0002 and 0003).

## What changes for a company agent

Either it may keep several attempts, one per browser session, or it must keep one. Under the second wording the text says what happens to the first attempt's request. A restart rule would say whether the state file keeps `request` and `decideBy`.

## What changes for a personal agent

Nothing in how it answers, since it sees only requests and reads. It may see more requests open at once under the first wording.

## Compatibility with earlier drafts

A company agent that already keeps one attempt at a time follows either wording. One that keeps several would be non-conforming under the second.

## Options considered

Say it in the specification: at most one open attempt per company agent, a new one replaces the old, and a restart ends it.
- Company agent: simple state, but a person who connects on two devices loses the first attempt.
- Personal agent: more requests are abandoned and stay open until `decideBy`.
- Specification: three sentences in section 4, and an update to the test interface that points at them.

Say in the test interface that these are test-only rules, and say what the specification leaves free.
- Company agent: free to keep one attempt per browser session, and to keep an attempt across a restart.
- Personal agent: no change.
- Specification: perhaps a sentence that the number of open attempts is not fixed. The test interface needs a note, and the check cannot test a company agent that keeps several.

## Open questions

- Should a company that serves many people be one company agent with one attempt per account, or many? The test interface says one process serves one account.
- If a restart drops an attempt, should the company agent say so to the person?

## Decision

