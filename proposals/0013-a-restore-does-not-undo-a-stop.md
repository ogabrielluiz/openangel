# 0013 A restore does not undo a stop or a removal

## Status

in the specification

## Summary

A personal agent can come back with an older copy of its data. This proposal keeps that copy from undoing what the person decided in the meantime. The personal agent keeps a small record of those decisions where a restore does not change it, and answers each read from its data and the record together. No message changes.

## Problem

Section 5, rule 7 of draft 7 says that from the moment the person revokes a permission, every read answered with 200 "MUST return `revoked` with no answer". The draft does not say what happens when the personal agent's data goes back to a copy from before that moment. The old data says that the permission is active, and nothing in it tells the personal agent otherwise. The company reads the old answer again. The person was told that sharing had stopped, so they have no reason to look.

Other decisions are undone in the same way.

- An answer that the person set aside is back.
- A request that the person decided can be decided again. Rule 1 says that a decision counts at most once.
- A text that the person refused can take effect, or the personal agent can ask about it again.
- A version number is used again for another text. Section 3 says that it "MUST NOT go down".

Section 4 already covers this for the company. Before a restored store returns to service, the company checks it "against current records that did not roll back with it". Section 5 asks nothing like it of the personal agent.

## What changes for a company agent

Nothing in the messages. After a restore that lost the newest text, reads fail with a 5xx until the person has approved a text or set the answer aside. The company agent already handles that as a read with no usable response, and keeps its own text until `useBy`.

## What changes for a personal agent

- It keeps a record in a place that restoring its data does not change. The record holds each request the person decided on. For each permission it holds whether and when it ended, whether the answer is set aside, the highest version, and each text that the person refused, with what it was written from.
- It writes each change to the record before it changes its data. A change that reaches only the record counts. A stop, a removal, a refusal and an answer set aside also count when the data has lost the permission, because newer data can bring it back.
- It answers each read from both. What the record says has ended is `revoked`, unless sharing once had run out before that. What the record says is set aside is `active` with no answer. A text that the record says the person refused stays refused, and the personal agent goes on waiting for a change, as [proposal 0012](0012-see-each-new-text-first.md) describes.
- If its data lacks the highest version, it fails the read with a 5xx, and no text of its own takes effect. It asks the person to approve a text or to set the answer aside. The limits in proposal 0012 do not cover this text. If the person approves it, it takes effect, also when they had refused the same words. If the person removes something in the meantime, the personal agent sets the answer aside.
- A new text takes a version above the highest one in the record.
- If the record is missing, or lacks a change that the data has, it answers no read, except with a 5xx.

The record does not bring back what the data has lost. If the copy is older than the permission or its first read, reads return 404. To connect the person again, the company has to send a new request.

## Compatibility with earlier drafts

No message changes, so agents of draft 7 and this change work together in both directions. A draft 7 personal agent has no record, and what a restore undid before the change stays undone. When it adds the record to data that it already has, it fills the record from that data once, before it answers a read. It does not do this after a record was lost.

## Privacy and recovery

The record in the sample agent holds ids, version numbers, times and the texts that the person refused. For [proposal 0014](0014-a-new-yes-replaces-the-older-permission.md) it also holds the company, account, question and purpose of each permission, and what the person left out of the answer. That can be the text of a note, and a refused text can say something private too. The record needs the same protection as the data.

The record helps only if it stays when the data goes back. If a whole machine is restored, both go back together, and the personal agent cannot tell. The operator has to keep the record elsewhere.

Everything else comes back as old as the copy. That includes the history, the reads the person can see, and notes that they deleted since. The personal agent also forgets when it last asked, so it can ask about another text sooner than proposal 0012 allows.

## Options considered

1. Keep a record outside the data. The personal agent writes twice for each decision, and its operator has one more file to look after. The specification gets one new rule. This is the author's choice.
2. End every permission after a restore. The person connects each company again. The personal agent has to notice the restore first, and for that it also needs something outside the data.
3. Put it in a guide for operators and leave the rules as they are. Nobody has to change. A stop can still be undone without anyone noticing.

## Open questions

- How does the person go on when the record is lost too? The sample agent does not start. The person begins with new data and approves new permissions.
- If the data lost a permission that the person had stopped, `revoked` would make the company delete its text at once. With 404 it can go on using the text until `useBy`, and the SDKs refuse to ask again. The record knows enough to answer `revoked`. The sample agent answers 404.

## Implementation evidence

At [`c13f99c`](https://github.com/ogabrielluiz/openangel/tree/c13f99c3fbe24c750e0a74c1ec989dde79fb636e) the [Rust personal agent](../implementations/personal-agent/README.md#back-up-and-restore) keeps its record in `record.sqlite`, or in the file named with `--record`. Its [browser tests](../implementations/personal-agent/tests/recorder/browser/restore.rs) put an older copy of the data back after a stop, a refusal, a yes, an answer set aside and a newer text. They also cover five ways out of a lost text, a page that was open during the restore, a stop and a refusal that the data could not save, and a stop and an answer set aside while the data lacks the permission. The [tests with a scripted model](../implementations/personal-agent/tests/recorder/browser/model/refresh/restored.rs) do the same with a text that waits for the person or that they refused. The [process tests](../implementations/personal-agent/tests/recorder/process.rs) start the agent with no record, an old one, one from another agent, and one that lacks a change that newer data has. They also start it after a kill in the middle of a save.

Run `cargo test -p openangel-agent --test recorder -- restor a_record a_kill` for these tests. They use fictional notes.

## Interoperability results

[`make demo-check`](../demo/demo.py) pairs the Rust personal agent with Bento, whose code did not change. In its second run the person stops sharing, and the agent goes back to a copy from before the stop. Bento's next read returns `revoked`, and Bento deletes the text.

The reference company agent, Bento and both SDKs were each tried once with two more copies. No script in the repository repeats this.

- **A copy from before the yes.** Each read gives `unreachable`, and the company agent keeps its text until `useBy`. None of the four asked again, because each still held the permission. The SDKs refuse until the app gives them a new receipt file.
- **A copy without the newest text.** Reads give `unreachable` until the person decides about the text that their agent shows. If they send it, the next read gives `updated` with that text. If they refuse it, the next read gives `cleared` and no text.

## Decision

On 26 December 2026 UTC the editor chose option 1. [Rule 15 in section 5](../spec/openangel.md#after-a-restore) asks the personal agent to keep a record of the person's decisions in a place that a restore does not change. It also says how the personal agent answers a read from its data and the record together. Option 2 also needs something outside the data, and the person would have to connect every company again after each restore. Option 3 would leave a stop that can be undone without anyone noticing. The rule does not help when the record goes back together with the data, so whoever runs the personal agent has to keep the record somewhere else. For a permission that the data has lost, rule 15 asks for a 404, also when the person had stopped it. Whether `revoked` would be better is still open.
