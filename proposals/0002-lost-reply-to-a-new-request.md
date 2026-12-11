# 0002 A lost reply to a new request

## Status

open

## Summary

If the 201 that answers a new request is lost, the company agent has no handle and cannot start the attempt. The personal agent may still hold the request until `decideBy`, and it may count against the company's limit. The specification already says that a request no browser reaches ends at `decideBy`. It does not link that to a lost 201.

## Problem

Section 3, after the status table, says: "A request that gets no usable response starts nothing. The company agent MAY send another." Section 4 lists when a request gives no usable response, and the first case is: "The connection fails or times out, for the token request or for the request or read itself."

For the company agent this is true. It has no `request` and no `decideBy`, so it has nothing to send a browser to. For the personal agent it can be false. It may have created the request and sent the 201, and the reply never arrived.

The specification already says part of what follows. Section 3 says: "A request that no browser is ever sent to gives nothing and ends at `decideBy`." The 429 row says: "This company has too many requests open. Nothing started. A request can succeed again once one of them has ended." Section 3 also says: "A personal agent MAY limit how many requests a company has open at once. It MUST always allow at least one."

What the text does not say is that a request whose 201 was lost is one of those requests, so that it counts against the limit until `decideBy`. A company agent that retries after a lost 201 can get a 429, because its first request is still open. With a limit of one, the person cannot connect until `decideBy`. The company agent cannot know when that is, because `decideBy` was in the lost reply. The specification offers no way to look up that request, cancel it, or make a second POST mean the same request. The paths in section 1 do not include one for it.

It matters to an implementer because the retry rule ("MAY send another") works until it meets a limit, and the specification does not say how long the wait is or whether the company agent can shorten it.

## What changes for a company agent

Depends on the option. It might send a key with each new request, call a new path, or simply wait.

## What changes for a personal agent

Depends on the option. It might store a key with each request, serve a new path, or change nothing.

## Compatibility with earlier drafts

The specification is silent on a request member or header that a personal agent does not know (proposal 0007 asks this for members). If a personal agent ignored an unknown key, an older company agent would keep today's behaviour, and it would never call a new path. This is an assumption, not something the text says. Whether a personal agent may refuse a request that lacks a key is part of the option.

## Options considered

An idempotency key. The company agent sends a value it makes up with each new request. A second request with the same key from the same company returns the same `request` and `decideBy`.
- Company agent: makes a key, keeps it until it has a usable reply, and sends the same key on a retry.
- Personal agent: stores each key with its request for as long as the request is open, and answers a repeat with the same body. It must say what it does when the same key comes with a different body.
- Specification: a new member or header, a rule for repeats, and a limit on key length and alphabet.

A way to look up or cancel a request, for example a path under `/openangel/permissions` that names a request handle. A lost 201 gives no handle, so a lookup would need something else to find the request by, such as the key above or a list of the company's open requests.
- Company agent: calls it before or after a retry.
- Personal agent: serves a new path, with its own authorisation and its own 404 rules.
- Specification: a new path in section 1, and a new answer to "starts nothing".

Say what is now only implied: a lost 201 can leave a request open until `decideBy`, it counts against the limit, and the company agent waits. What this adds to section 3 is the link between a lost reply and the limit, and the fact that the wait cannot be known to the company agent. It adds nothing about how to shorten the wait.
- Company agent: nothing new. It may have to wait up to the personal agent's `decideBy` period before it can try again.
- Personal agent: nothing new. It might have to say how long `decideBy` is, since the company agent cannot learn it from a lost reply.
- Specification: a sentence in section 3 and a change to "starts nothing".

## Open questions

- How long is `decideBy` after the request, in a typical deployment? The specification does not fix it.
- Should the answer to a repeat with the same key be the same `decideBy`, or a new one?
- Does a request that the person never saw count the same as one they declined, for the limit? Proposal 0003 asks a part of this.

## Decision

