# 0003 When a request counts as open for the 429 limit

## Status

in the specification

## Summary

A personal agent can limit the number of requests a company has open. A request counts from creation until the person approves, the person declines or `decideBy` arrives, whichever comes first. A lost reply can leave the personal agent waiting for a decision while the company agent has no link to show.

## Problem

[Draft 6, section 3](https://github.com/ogabrielluiz/openangel/blob/v0.2.0-draft.6/spec/openangel.md#3-asking) said “A request that gets no usable response starts nothing.” Its 429 row said “This company has too many requests open. Nothing started. A request can succeed again once one of them has ended.”

Suppose the personal agent allows one open request. It creates one and sends a 201. The connection breaks before the company agent gets the handle. Can another request fit? And if the person says yes but closes the browser before it returns to the company, does the personal agent still count that request?

## What changes for a company agent

A missing reply leaves no browser attempt to continue. Another submission can get 429 even if the company agent knows of no open attempt. A 429 supplies neither the missing handle nor a time when another try will succeed. After approval the first read still needs the original handle and deadline.

## What changes for a personal agent

Count pending decisions for the company the token identifies. A change of browser, account or token for that company does not reset the count. Creation takes one place even if delivery fails. Either decision frees it immediately, before any browser return or read. Silence frees it at `decideBy`. A 429 takes no place.

## Compatibility with earlier drafts

No field, status code or path changes. A new company agent can still meet an older personal agent that counts approvals until the first read or the deadline. An older company agent can find that a new request succeeds sooner after a decision. Neither side can infer a retry time from the 429.

A personal agent that counts delivered replies or waits for a first read to free a place needs to change its count. The Rust personal agent in Draft 6 already counts pending decisions. No store migration is needed there.

## Privacy and recovery

A company can notice when there is room for a new request. A yes, a no and an elapsed deadline can all explain that observation. Only the normal browser return and matching first read can establish a connection. A lost 201 by itself grants no permission. The change adds no lookup of requests, disclosure of notes, or change to revocation or answer recovery.

## Options considered

1. **Count pending decisions.** The personal agent tracks creation and a single decision or deadline. The company agent can try again after a decision even if the browser never returned. Section 3 needs to distinguish the count from the first-read deadline.
2. **Count until the first successful read, a refusal or the deadline.** The personal agent must track first reads for the limit. An abandoned return after approval can block the company again. Section 3 would also have to define how unsuccessful reads affect the count.
3. **Count until the deadline regardless of a decision.** This needs only a timer and a short rule. With a limit of one, a person who declines and immediately changes their mind cannot start over until the deadline.
4. **Leave the choice to each personal agent.** No change to existing implementations, but companies would still encounter different behavior after the same decision.

## Open questions

Should a 429 give a retry hint? Should a company be able to recover a lost 201? A hint could reveal timing and a new request could use the place first. [Proposal 0002](0002-lost-reply-to-a-new-request.md) remains open. No retry schedule, key or discovery mechanism follows from this decision.

## Implementation evidence

At [`3dc97cf`](https://github.com/ogabrielluiz/openangel/tree/3dc97cfb3d0dc2d0802654771d29ab89916efcb3) the [Rust personal agent](../implementations/personal-agent/src/store/company.rs) counts [open requests](../implementations/personal-agent/src/store/schema.sql) by client. Its [five places and 15-minute window](../implementations/personal-agent/src/domain/request.rs) are sample settings. The [clock test](../implementations/personal-agent/tests/recorder/asking.rs) sends two requests at the first deadline. The [loss relay](../experiments/request-retry/transport.py) can discard a complete 201 after the agent creates a request.

## Interoperability results

The [open request report](../INTEROPERABILITY.md#open-request-limits) gives the commands and results for Draft 6 and the working tree. The tests used fictional accounts, two company registrations, scripted decisions and real HTTP on loopback. The [personal check](../conformance/personal_check.py) also works with a different known limit.

## Decision

On 18 December 2026 UTC the editor chose option 1. [Section 3](../spec/openangel.md#open-request-limits) counts the decisions the person still has to make. Losing a reply cannot undo creation, and an abandoned browser return cannot keep a decided request in that count. With a limit of one, losing a reply can still leave the person waiting until a deadline the company cannot see. Recovering the missing reply is a separate question.
