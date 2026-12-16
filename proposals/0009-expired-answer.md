# 0009 No answer on an expired permission

## Status

in the specification

## Summary

When a personal agent returns `expired`, it must send `answer` as `null`. The company agent still acts on `status` first.

## Problem

Section 3 of draft 5 says "`answer` is `null` in three cases." One of them is "`status` is `expired`. The permission was to share once, and its time is over." The list has no requirement keyword. The [recorded read](../examples/lunch-paragraph/wire/tiffin-reads-expired.json) has a null answer, but the draft 5 schema accepts text too.

Section 4 tells the company agent to act on `expired` even if the rest of the body is malformed. That protects the company against using the text. It cannot prevent the text from reaching the company after the permission ends.

## What changes for a company agent

Nothing. The company agent still deletes any text it holds and stops reading the permission, even if the response includes text.

## What changes for a personal agent

On an expired permission the personal agent sends the usual 200 body with an `askBy` time and `"answer": null`. It never sends the old answer in that body. The end of a single answer's `useBy` does not by itself end the permission.

## Compatibility with earlier drafts

The recorded example already follows the rule. An older company agent following section 4 handles the same response. An older personal agent that sends text with `expired` needs to change.

## Options considered

1. Require a null answer. The personal agent can use the same representation as for revocation. One sentence in section 3 settles the sender's duty. The company agent keeps its existing rule.
2. Leave the list as it is. Neither agent has to change, but the specification leaves room for a sender to disclose text after expiry. A recipient that discards the text still receives it.

## Open questions

None for this change.

## Implementation evidence

Added after adoption. The [Rust personal agent](../implementations/personal-agent/src/store/company.rs) loads an answer only while the permission is active. The [recorded expired reply](../examples/lunch-paragraph/wire/tiffin-reads-expired.json) keeps `askBy` and sends `"answer": null`.

## Interoperability results

The [Draft 5 follow-up](../INTEROPERABILITY.md#draft-5-follow-up-2026-12-11) records three personal agents returning an explicit null answer on expiry, including a first read after `askBy`. An elapsed `useBy` alone left the permission active. Reproduce the sender checks with [`make personal-check`](../conformance/README.md#personal-agent-check).

## Decision

Require a null answer. Once the permission ends, a read can tell the company that it expired without disclosing the text again.
