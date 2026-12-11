# 0003 When a request counts as open for the 429 limit

## Status

open

## Summary

The specification lets a personal agent limit the requests a company has open, and says a company that is over the limit gets 429. It does not say which requests count as open or when one stops counting.

## Problem

The rules about the limit are these sentences.

- The 429 row, section 3: "This company has too many requests open. Nothing started. A request can succeed again once one of them has ended."
- Section 3, after the table: "A personal agent MAY limit how many requests a company has open at once. It MUST always allow at least one."
- Section 3, the 201 row: "`decideBy` is when the request ends. The personal agent MUST set it."

What these say: there may be a limit, it is per company, it is at least one, a 429 starts nothing, and a request ends at `decideBy`.

What they do not say:
- Whether a request ends before `decideBy` when the person says no. Section 3 says: "After a no, the personal agent MUST send the browser back with `request` alone." It does not say the request has ended.
- Whether a request ends when the person says yes, when the first read is answered with 200, or only at `decideBy`.
- Whether a request whose permission has succeeded counts at all. Section 5, rule 2 begins: "Until the person says yes, the personal agent MUST NOT make a permission or give the company a text."
- Whether the limit is published, and whether a 429 says when to try again. The 429 row names no header.
- Whether the limit counts per company agent or per browser. The text says only that it is per company: "a company has open".

It matters to an implementer because a company agent that gets 429 cannot tell whether waiting a minute helps or whether it needs the person to act.

## What changes for a company agent

It would know when a 429 can clear, and how long to wait before trying again.

## What changes for a personal agent

It would know which of its requests to count, and when to stop counting each.

## Compatibility with earlier drafts

A personal agent that counts more strictly than a new text allows would, under that text, have to count less. A company agent that retries after a 429 would see it clear sooner, or later, than it did.

## Options considered

Say a request is open from the 201 until the first of: `decideBy`, a return with no `permission`, or the first read answered 200.
- Company agent: can predict when a retry works, and learns that a no frees the slot.
- Personal agent: has to record the end of each request and may have to release a slot when the person says no.
- Specification: three sentences in section 3, and a statement that the limit is not published.

Say a request is open until `decideBy`, whatever the person does.
- Company agent: a person who says no and tries again at once may still meet a 429 with a limit of one.
- Personal agent: nothing to release early.
- Specification: one sentence.

Leave it to each personal agent, and say so. Add that a 429 gives no guarantee about when a retry succeeds.
- Company agent: must treat 429 as "try later" with a backoff of its own.
- Personal agent: free to choose, with no promise to anyone.
- Specification: one sentence in section 3.

## Open questions

- Should a 429 carry a hint of when to retry? That would add a member or header.
- Does the limit apply to requests only, or also to token requests?
- Should the minimum of one stay if proposal 0002 is accepted in some form?

## Decision

