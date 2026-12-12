# Check deletion and recovery at a company

Use this procedure on an isolated installation with fictional answers. [Section 4 of the specification](../spec/openangel.md#deleting-an-answer) defines the duties of the company and the company agent. These checks cover the stores you inspect. OpenAngel has no remote proof of deletion.

When the person stops sharing, the company agent may still have an answer. It must stop using it as soon as it learns the permission ended or reaches the answer's `useBy`, whichever comes first. Recovery cannot extend that time.

## Choose the copies to inspect

1. List every place the application writes an answer or a preference it takes from one. Include database journals, temporary files, logs, queues, caches, indexes, replicas and services that process the answer for the company.
2. List the backups separately. Read the backup policy. Record who can read each copy, when it first entered backup storage and when its retention period ends. A standby that serves traffic belongs on the first list.
3. Give the first answer two distinctive fictional phrases. Replace one phrase and keep the other in the next version. Give a different permission the same second phrase. Keep the expected results and test inputs outside the stores you inspect.
4. Confirm you can find the old phrase where the application holds it. Try the application's own reader as well as a file search. An encoded value or a string split across pages can escape a byte search.

Run the same checks on copies held for you by service providers. If a provider cannot remove a copy or limit its retention, keep answer text out of that service.

## Exercise each deletion

Start each row with an active answer. Inspect the application and its stores while the process is running. Repeat after a restart. Record the permission, version, time and outcome without copying answer text into the report.

| Trigger | What to verify |
| --- | --- |
| Accept a replacement | The old phrase disappears. The retained phrase comes from the replacement. A queued job for the old version cannot put it back. |
| Accept `active` with no answer | The text disappears. The next read still reports the highest version kept. |
| Read `revoked` | Revoke while text is held. Check for deletion before any other read. No more reads go to that permission. |
| Read `expired` | Verify a terminal response actually arrived. The company agent never reads that permission again. |
| Reach `useBy` without an answer to a new read | Stop the peer. Observe the files without first calling an application route that might perform cleanup. Only a later usable read can supply text again. |

Check that the other permission still works. If identical words remain, identify which permission or version supplies them. A match alone cannot tell you.

## Interrupt a read

Stop the process during a later read. Try once just after the response arrives and again while the application is writing the new state. Check what the first request sees. An unresolved read could have reported a revocation. If the outcome cannot be established, the old connection cannot be resumed.

Also let a failed request finish, then restart. An answer still within its use time keeps its original `useBy`. Let a different read cross `useBy` while it is in flight. Verify that the text disappears on time and a terminal reply still ends the permission.

## Bring a replica back online

1. Disconnect a replica before deletion. Try to serve the old answer from it while the primary accepts the deletion. If the replica cannot learn the result, it needs to stay out of service for this data.
2. Reconnect the replica with customer traffic and workers still blocked. Apply outstanding deletions first. Check the maximum removal time recorded for an outage. Include a retired replica that will never reconnect.
3. Replay a job queued before the deletion. Inspect the replica and the job's outputs before reopening traffic. The job cannot rely on the old answer.

## Restore a backup from before deletion

Stage the backup in isolation. Keep network calls, workers and customer requests disabled. Include a case where the snapshot's original `useBy` is still in the future.

- With independent current records, check which permission and version remain usable. Preserve the highest version kept. Apply every later deletion. Check each answer’s `useBy` and the retention period for each backup copy. Do this before the first request, including requests from a scheduler.
- With a current record of revocation or permission expiry, check that a manual refresh sends no read. A read to ask whether a permission ended is itself a failure.
- Without reliable current records, discard the restored answer and connection in staging. Start with fresh storage and require a new decision. Do not reuse a pending request, callback or permission id from the snapshot.

Repeat the recovery after interrupting it. If you retain the backup, keep it isolated. Verify that every copy is gone by the end of its original retention period. Include incremental backups and test restores.

## Run the local checks

Run `make deletion-check` in the repository root. It exercises the [company test interface](../conformance/TEST-INTERFACE.md) against both example recipients. For a different company agent, see the [checker instructions](../conformance/README.md).

The examples use one running process per account. `OA_STATE_PATH` holds the state. The current record defaults to that path with `.facts` appended. This arrangement catches replacement of one file. It cannot detect a rollback of the whole directory.

- Before first use, set `OA_FACTS_PATH` to protected storage that survives a restore of the state volume. Keep both live files out of routine backups.
- If the independent record survives, start with it. The samples check it before listening for requests. A missing active answer can be fetched again only for an open permission.
- If a crash interrupts a later read, the samples can lose the connection even if the request never reached the personal agent. This avoids sending another read to a permission that might have ended.

The five cases restore only the state file after a completed change. The first restart after each change uses fresh directories with the old state file and the current record. These cases do not interrupt writes, test live replication, inspect provider storage, verify a retention schedule or establish physical erasure. They leave the person's own agent and its history intact.

## When startup fails

Keep the affected files out of service and restrict access to cleanup. If the current record is trustworthy, restore write access and restart within the company's outage limit. Verify that the old text is gone before allowing traffic. When the directory blocks file replacement, both examples try to remove stale text by overwriting a writable state file. A fully read-only store can still contain the text.

If an open permission has lost its answer, the examples keep its id and highest version. If the current record is writable but its directory prevents replacement, they try to record local expiry in place and still refuse startup.

**Finish repair before restoring another file.** If the current record was read-only, it can still match a backup of the lost answer. Restoring that answer now could put it back into use. When you can establish that only the text was lost and the permission still stands, keep the answer file absent. Restore write access and restart in isolation. Verify local expiry, the permission id and the highest version before enabling traffic or scheduled reads. Only a new usable read can supply the answer.

A link at a temporary file path blocks startup. Both examples leave it alone and still clean up separate files they can identify. Establish who owns the link and its target before removing anything.

If you cannot establish the current permission facts, quarantine both files and any temporary copies. This can happen after a failed write, a rollback of both files, a missing or damaged current record, or an upgrade from a single state file. Remove the old copies under the deletion rule. Start with two unused paths and ask the person to connect again. Never manufacture a current record from restored state.

Both examples refuse to start if they find their temporary files without a current record. The Rust reference recipient also stops if the state directory contains a name beginning with `.oa-state-` and ending in exactly six ASCII letters or digits. Older releases used these names. Even a partial file can contain text. The recipient leaves these files untouched because the name alone cannot identify the owner. Establish who owns each file before moving or deleting it.
