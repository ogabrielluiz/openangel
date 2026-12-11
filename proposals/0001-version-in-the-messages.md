# 0001 A version in the messages

## Status

open

## Summary

OpenAngel 0.2 puts no version identifier on the wire. A company agent and a personal agent cannot tell from a message which version of the contract the other follows. This proposal lists ways to carry one.

## Problem

The document is titled "OpenAngel 0.2", but no message carries that number. The section "Status of this document" says so: "Version 0.2 defines no protocol version identifier in its messages." Section 1 lists the paths under the personal agent's origin: `/openangel/token`, `/openangel/permissions`, `/openangel/permissions/{id}` and `/openangel/connect/{request}`. None has a version segment. The token response (section 2) has `access_token`, `token_type` and `expires_in`. The 201 (section 3) has `request` and `decideBy`.

So the specification states the absence. What it leaves open is what happens when two agents follow different versions. Take a company agent that reads a permission with its id and no query member. Section 3 says: "The company agent MUST put exactly one of two things in the query of every read." and "The personal agent MUST answer 404 to a read that carries neither." The 404 row says: "The personal agent MUST make the response the same whether the id is unknown, belongs to another company, or fails a rule for the query below." So the 404 does not tell the company agent that the cause is a version difference. (The changelog, under "0.1 to 0.2", records that in 0.1 the company agent started with a permission id. It does not record what a 0.1 read looked like, and this proposal did not check.)

It matters to an implementer because a mismatch looks like a missing permission. A company agent may then drop a permission that is fine, and a person who sees only "it stopped working" has nothing to act on.

Section 4 says: "A company agent MUST ignore any member of a response that this contract does not name." So a new member in a response is safe for a 0.2 company agent. The specification says nothing about what a personal agent does with a request header or a request member it does not know (proposal 0007 asks the second part).

## What changes for a company agent

Under any option except the last, it would send or read a version and decide what to do when the other side's version differs. Under the last option nothing changes.

## What changes for a personal agent

Under any option except the last, it would send or read a version and say what it does with a version it does not support. Under the last option nothing changes.

## Compatibility with earlier drafts

An agent that follows an earlier draft sends and reads no version, so it gets none of the benefit. Only agents that follow the changed text can use it. A personal agent that sees no version would have to say whether it treats that as an earlier version, as 0.2, or as an error.

## Options considered

A request header, for example one that names the version, sent on every request to an OpenAngel path.
- Company agent: adds one header to each request.
- Personal agent: reads it, and decides what a missing or unknown value means. A response needs its own place to say which version it speaks, or the company agent learns nothing back.
- Specification: names the header and says where it applies, including to the browser steps, where a company agent sends no request of its own.

A member in the token response or in the 201.
- Company agent: reads it from a message it already gets. It learns the version before it asks a question (token) or when it asks (201). Because members it does not name are ignored, a 0.2 company agent is unaffected.
- Personal agent: adds a member to a response it already writes. A company agent that has not got a token yet cannot read it, so the first message cannot be checked.
- Specification: adds one member to section 2 or 3.

A discovery document at a fixed path under the origin that lists the versions a personal agent supports.
- Company agent: one more request before the first token, and a rule for what to do when no version matches.
- Personal agent: serves one more path with its own caching rule. Section 6 says: "A response from any OpenAngel path MUST NOT be stored in an HTTP cache." So a new path would need a decision there.
- Specification: a new path in section 1 and a new document shape.

Keep none, and rely on the origin. A deployment would say which version it runs, in a way that section 1 does not now describe. Section 1 lists what a company agent is given: the origin, a client id and a client secret. A version would be a fourth thing, or part of the origin.
- Company agent: nothing. A mismatch still shows as a 404.
- Personal agent: nothing.
- Specification: perhaps a sentence saying that a version is a matter of the deployment, and what a company agent does with an unexplained 404.

## Open questions

- Should a version be one number for the whole contract, or one per path?
- Does a personal agent that supports several versions need a way to say so?
- What should a company agent do when the personal agent speaks a version it does not know?

## Decision

