# 0002 A lost reply to a new request

## Status

open

## Summary

If a 201 gets lost, the company agent has no link to show, yet the request can take the last place under the company's limit. [Proposal 0003](0003-when-a-request-counts-as-open.md) settled how to count that request. This proposal asks whether the company agent should have a way to recover it.

## Problem

[Section 3](../spec/openangel.md#sending-a-request) says “A lost 201 can leave a request open at the personal agent even though the company agent has no handle for it.” Section 4 includes a failed connection or a timeout among the cases that give no usable response.

If the personal agent allows one open request and no browser reaches the first request, a second submission gets 429 until `decideBy`. The company agent cannot know when that is, because `decideBy` was in the lost reply. The specification offers no way to look up that request, cancel it, or make a second POST mean the same request. The [retry experiment](../experiments/request-retry/README.md) tries one way to recover the handle.

## What changes for a company agent

Depends on the option. It might send a key with each new request, call a new path, or simply wait.

## What changes for a personal agent

Depends on the option. It might store a key with each request, serve a new path, or change nothing.

## Compatibility with earlier drafts

If an older personal agent ignores an unknown key, repeating the POST can create a second request. [Proposal 0007](0007-json-details.md) asks how to handle unknown members. The experiment uses a separate path and offers it before the company sends the question. Older company agents keep using the ordinary path. The trial requires a disposable database. Existing installations have no migration to perform.

## Options considered

An idempotency key. The company agent sends a value it makes up with each new request. A second request with the same key from the same company returns the same `request` and `decideBy`.
- Company agent: makes a key, keeps it until it has a usable reply, and sends the same key on a retry.
- Personal agent: stores each key with its request for as long as the request is open, and answers a repeat with the same body. It must say what it does when the same key comes with a different body.
- Specification: a new member or header, a rule for repeats, and a limit on key length and alphabet.

A way to look up or cancel a request, for example a path under `/openangel/permissions` that names a request handle. A lost 201 gives no handle, so a lookup would need something else to find the request by, such as the key above or a list of the company's open requests.
- Company agent: calls it before or after a retry.
- Personal agent: serves a new path, with its own authorisation and its own 404 rules.
- Specification: a new path in section 1, and rules for finding a request when its handle was lost.

Keep the counting rule from proposal 0003 and add no recovery mechanism.
- Company agent: nothing new. It may have to wait up to the personal agent's `decideBy` period before it can try again.
- Personal agent: no new operation or stored key.
- Specification: no further change to section 3.

## Open questions

- How long is `decideBy` after the request, in a typical deployment? The specification does not fix it.
- Should the answer to a repeat with the same key be the same `decideBy`, or a new one?
- How should a repeat work if the person has decided or the original deadline has passed?
- Is a short recovery window worth keeping a record on both sides? What should happen when the personal agent runs out of space for replies?

## Implementation evidence

At [`a2f4431`](https://github.com/ogabrielluiz/openangel/tree/a2f44316c91f1c6bca8a59c088c4d605b469ebf1), the [Python company prototype](../experiments/request-retry/peer.py) can recover one interrupted request. The app identifies the original click and session. Its [private file](../experiments/request-retry/pending.py) binds the key to the original terms without storing the question, account, credentials or answer. Losing that file ends recovery.

The [Rust personal agent](../implementations/personal-agent/src/store/retry.rs) saves each creation reply under its key. If the same company repeats the key with the same terms while the agent still accepts that key, it gets the original handle and deadline. If the agent no longer accepts the key, or the terms differ, a valid request gets 409. The token reply offers an expiry 30 seconds ahead. The experiment's README has [the full rules](../experiments/request-retry/README.md#what-the-prototype-tries). The agent keeps up to ten reply records per company in this experiment. A repeat reveals no decision and grants no permission. The browser return, first read, answer expiry and revocation rules stay the same.

## Interoperability results

The [restart results](../experiments/request-retry/README.md#restart-results) and [reproduction commands](../experiments/request-retry/README.md#reproduce-it) cover a lost 201, a full request limit, a second crash, a stale key and older peers. With the fictional bench question, the company recovered the same request after both agents restarted. With a Draft 6 personal agent it sent no repeat. The checks used loopback HTTP and scripted owner decisions. The trial has one implementation of each side of the keyed exchange.

## Decision
