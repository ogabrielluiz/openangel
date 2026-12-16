# 0010 Copies of a deleted answer

## Status

in the specification

## Summary

When a company agent deletes an answer, which copies must go with it? The choice affects local storage, logs and recovery from a backup. No option changes the messages between the agents.

## Problem

For a read that returns `revoked`, section 4 of draft 5 tells the company agent to “Delete the answer it holds right away. Never read this permission again.” It also requires deletion when a read returns `expired` or an active permission has no answer, and when the held answer reaches `useBy`. A replacement takes the place of the previous answer.

In the [draft 5 follow-up](../INTEROPERABILITY.md#draft-5-follow-up-2026-12-11), the screen and the current database row showed no answer after revocation. The old text was still readable in the database's rollback journal. Closing the app before checking its files could hide the problem.

The [test interface](../conformance/TEST-INTERFACE.md#what-the-company-agent-remembers) checks for the text in the state file and in “every other file beside it”. That rule describes a local test. It does not settle what a company must do with a journal elsewhere, a log entry, a replica or a backup. Section 6 already forbids storing a response in an HTTP cache.

## What changes for a company agent

A company agent deletes the old answer from the stores it controls, including its journals. It checks current permission facts before it resumes after a restore. It still needs to remember whether the permission is over and the highest version it kept. Neither fact requires storing the text.

## What changes for a personal agent

Nothing on the wire. The personal agent can see what the company acknowledges. It cannot tell from that acknowledgment which copies remain.

## Compatibility with earlier drafts

Old and new agents can exchange the same messages. An existing company agent could pass the recipient check through a test adapter and still need a change to its ordinary storage.

## Options considered

1. **Define deletion by what the running application can use.** Remove the answer from the current record and any cache used to serve it. Require a restart or restore to respect the deletion. Test that the old text cannot be served or used again through the app. This takes a short clarification in section 4 and leaves the readable journal in the example outside the rule.
2. **Include readable copies in operational storage.** Cover the company's live database files, journals, logs, queues and replicas. A company might avoid logging answers or change how it commits them. Test with a distinctive fictional answer, inspect these stores while the app is open, then check again after restart. Section 4 would need to define control of a store, timing across replicas and how a restored backup is reconciled before use.
3. **Include recoverable copies in backups.** A company might keep answer text out of backups altogether. Test recovery from a snapshot taken before the deletion. Specifying this option would require rules about retention, unavailable backups and what counts as irrecoverable. A loopback exchange alone cannot establish that result.

All three leave the personal agent's duties unchanged.

## Questions considered

- How soon must a company bring an offline replica up to date, and what can the replica serve before then?
- How can a restore preserve a later revocation without reading a permission that is already over?
- If two permissions carry the same words, how should a test distinguish the deleted copy from one the company can still use?
- When a version changes but some sentences stay, what should the test look for?

## Implementation evidence

Added after adoption. [Bento](../implementations/bento/src/recovery-store.ts) and the [Rust reference recipient](../conformance/src/bin/reference/recovery.rs) consult a separate record before serving a recovered answer.

## Interoperability results

The [Draft 6 results](../INTEROPERABILITY.md#v020-draft6-2026-12-12-utc) record five recovery scenarios per company agent with the Rust personal agent. Run [`make deletion-check`](../conformance/README.md#deletion-and-recovery-check) to restore old state while keeping the current record. This does not cover rolling both files back together or a provider's backups. The [operator checks](../docs/deletion.md) describe the additional evidence needed.

## Decision

The editor chose the following rule, which combines options 2 and 3.

> Delete live copies, including journals and replicas. Isolate backups, limit retention, and prevent recovery from reviving answers.

## How the working draft applies the decision

[Section 4](../spec/openangel.md#deleting-an-answer) spells out the following details for review. The decision above sets the scope. It does not specify a storage design or a universal number of days.

- The company remains responsible for copies its providers hold for it. Each copy belongs to the permission and version that supplied it.
- The company records and enforces finite limits for removal during outages and for backup retention. The backup period runs from the first time that copy enters backup storage.
- If the company agent can establish that the permission stands but has lost the current answer, its local state is `expired`. It keeps the receipt and can read again. If it cannot establish the current permission facts, it abandons the connection. Its state is then `none`, and it cannot read the old permission.

## Reasons

A readable journal defeated the first option in the draft 5 study. Immediate destruction of every backup would rule out snapshots that cannot be edited in place. The chosen rule requires isolation and a finite lifetime for those copies.

A replica that misses a deletion cannot serve the affected data until it applies the deletion. Taking a replica offline cannot turn it into a backup. Recovery needs current facts independent of the snapshot. If those facts are lost, the old connection is abandoned. A new permission requires a new decision.

Each version and permission has its own authority. Test with a distinct phrase in the old version and a second phrase that stays. Check the source of the words still in use. A search for matching bytes alone cannot settle this. See the [storage checks](../docs/deletion.md).
