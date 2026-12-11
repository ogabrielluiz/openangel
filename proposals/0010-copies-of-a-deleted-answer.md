# 0010 Copies of a deleted answer

## Status

open

## Summary

When a company agent deletes an answer, which copies must go with it? The choice affects local storage, logs and recovery from a backup. No option changes the messages between the agents.

## Problem

For a read that returns `revoked`, [section 4](../spec/openangel.md#holding-an-answer) tells the company agent to “Delete the answer it holds right away. Never read this permission again.” It also requires deletion when a read returns `expired` or an active permission has no answer, and when the held answer reaches `useBy`. A replacement takes the place of the previous answer.

In the [draft 5 follow-up](../INTEROPERABILITY.md#draft-5-follow-up-2026-12-11), the screen and the current database row showed no answer after revocation. The old text was still readable in the database's rollback journal. Closing the app before checking its files could hide the problem.

The [test interface](../conformance/TEST-INTERFACE.md#what-the-company-agent-remembers) checks for the text in the state file and in “every other file beside it”. That rule describes a local test. It does not settle what a company must do with a journal elsewhere, a log entry, a replica or a backup. Section 6 already forbids storing a response in an HTTP cache.

## What changes for a company agent

Depending on the option, a company agent might have to change what it writes, how it commits a deletion or what it restores after a crash. It still needs to remember whether the permission is over and the highest version it kept. Neither fact requires storing the text.

## What changes for a personal agent

Nothing on the wire. The personal agent can see what the company acknowledges. It cannot tell from that acknowledgment which copies remain.

## Compatibility with earlier drafts

Old and new agents can exchange the same messages. An existing company agent could pass the recipient check through a test adapter and still need a change to its ordinary storage.

## Options considered

1. **Define deletion by what the running application can use.** Remove the answer from the current record and any cache used to serve it. Require a restart or restore to respect the deletion. Test that the old text cannot be served or used again through the app. This takes a short clarification in section 4 and leaves the readable journal in the example outside the rule.
2. **Include readable copies in operational storage.** Cover the company's live database files, journals, logs, queues and replicas. A company might avoid logging answers or change how it commits them. Test with a distinctive fictional answer, inspect these stores while the app is open, then check again after restart. Section 4 would need to define control of a store, timing across replicas and how a restored backup is reconciled before use.
3. **Include recoverable copies in backups.** A company might keep answer text out of backups altogether. Test recovery from a snapshot taken before the deletion. Specifying this option would require rules about retention, unavailable backups and what counts as irrecoverable. A loopback exchange alone cannot establish that result.

All three leave the personal agent's duties unchanged.

## Open questions

- How soon must a company bring an offline replica up to date, and what can the replica serve before then?
- How can a restore preserve a later revocation without reading a permission that is already over?
- If two permissions carry the same words, how should a test distinguish the deleted copy from one the company can still use?
- When a version changes but some sentences stay, what should the test look for?

## Decision
