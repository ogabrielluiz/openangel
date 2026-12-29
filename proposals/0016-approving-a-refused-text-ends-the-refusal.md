# 0016 Approving a refused text ends the refusal

## Status

in the specification

## Summary

A refusal puts two limits on the personal agent. One is on the refused text, and the other is on every other text that it writes. In draft 8, the person can end the first one by approving the refused text for a new request, and the second one goes on. With this proposal, both end. Only the personal agent changes, and no message does.

## Problem

Section 5, rule 10 of draft 8 keeps a refused text out "until the person types it, approves it for a new request, or removes a sentence so that it is the text that is left". The other limit has an end of its own: "Until what the answer may say has changed since the refused text was written (rule 11), the personal agent MUST NOT ask about another text or let another version that it writes take effect."

- **The wait goes on after the person has changed their mind.** Bento asks Ana again, and her agent drafts a text for the new request. Then she adds a note, and her agent writes a new text for the permission that she already has. It has the same words as the draft. She refuses it there, and then approves those words for the new request. Her answer is now older than her newest note, so her agent may write another text (rule 11). By rule 10 it still has to wait for one more change, because of a refusal that she has taken back.
- **Rule 10 of draft 8 leaves one approval out of its list.** After a restore, rule 15 can make the personal agent ask about a text that the person refused. Rule 10 says that the person can approve it, but does not say that this ends the refusal.
- **Rule 15 does not say how long the record keeps a refusal or a removal.** It asks for "each text that the person refused, and what it was written from", and for "what the person removed, also when no text could be made without it". It does not say whether that includes a text that the person has approved since, or a sentence that they have put back.

The sample personal agent ends both limits. We noticed the difference when we compared it with a [proved program](../proofs/README.md#the-agents-in-this-repository) that followed draft 8 on this point. In 1,500 random histories, 6 of the 19,506 texts took effect although the program held them back for this reason.

## What changes for a company agent

Nothing.

## What changes for a personal agent

- A refusal ends only when the person later does one of these, for the same company, account, question and purpose:
  - They type the refused text and approve it.
  - They approve it on the decision screen for a request, even if that request is older than the refusal.
  - They approve it when the personal agent asks about it because of rule 15.
  - They remove a sentence, and what is left is the refused text.
- A late press on an old page, for a text that no longer waits, does not end a refusal.
- Both limits end with the refusal. The limit on other texts ends earlier if what the answer may say has changed since the refused text was written.
- Approving one text does not end the refusal of another.
- Rule 10 says more clearly that a refusal also counts for a newer permission if the yes to that one came first. The person can still have a page of the older permission open, and refuse a text there. This is no new rule.
- The record keeps what the person removed, and each text that they refused, until the removal or the refusal ends. One that has ended need not be there, and it stays ended when an older copy of the store still has it. An agent that cannot tell an ended one from a lost one treats it as lost (rule 15).

## Compatibility with earlier drafts

No message changes, so agents of draft 8 and this change work together in both directions. A personal agent that goes on waiting after an approval that ended a refusal follows this change too, with one exception. If rule 3 makes it ask the person to approve a new text, that refusal is no longer a reason to wait.

## Privacy and recovery

The company learns nothing new, and it can get a new version sooner. If the person sees each new text first, that version still needs their approval. If they turned that off, the next text can take effect although nothing has changed since the refused one was written.

An older copy of the store can still have a removal or a refusal that has ended, while the record no longer has it. The record has lost nothing then. An agent that cannot tell an ended one from a lost one still has to treat it as lost. The sample agent can tell. It numbers the changes in its record. Each of its starts has a random name, and the record keeps the number that it reached in each start. The store keeps the number of the last change that it has, and the name of the start in which it got that change. If the record reached at least that number in that start, it has every change that the store has. A removal or a refusal that only the store still has must then have ended. An agent can also keep an ended removal or refusal in the record and mark it as ended.

## Options considered

1. The approval ends the refusal, and both limits with it. The person says yes to the same words that they refused, so nothing is left to wait for. The personal agent has to keep a refusal only until it ends. The specification changes in rules 10 and 15, and in one sentence of section 9. This is the author's choice.
2. The limit on other texts goes on after the approval, as in draft 8. Someone who wants no other text from the same notes gets that. Someone who has changed their mind has to wait as well. The personal agent still has to keep what the refused text was written from after the person approved it. It keeps that in its store and its record, and takes it over to the next permission. Rules 10 and 15 still need words on an approval after a restore and on what the record keeps.
3. Leave rules 10 and 15 as they are. An agent that follows draft 8 stays as it is, and the sample agent has to change. Rule 10 still does not say what an approval after a restore ends.

## Open questions

- Someone can approve the refused words and still want no other text from the same notes. If they see each new text first, their agent asks them about the next one once it is due, and they can refuse it. If they turned that off, the next one can take effect without a question. No one has tried this with real people.
- Rule 5 says that a yes does not count "if more has to stay removed than when the screen was made", and that a refused text stays out like something removed. Does a text that the person refused after the screen was made count as more? The sample agent counts the yes. Under both readings, a yes to the refused text ends the refusal once it counts.

## Implementation evidence

At [`35e3d38`](https://github.com/ogabrielluiz/openangel/tree/35e3d3857b99a24c524c4a11be03ee7064b59233) the [Rust personal agent](../implementations/personal-agent/README.md#keep-an-answer-current) already ended a refusal in this way, so its behavior did not change. Three new tests came with this proposal, one for each way to end a refusal that the sample offers. They use fictional notes and a scripted model.

- **The person approves the refused text for a new request.** The agent then writes another text from the same notes. If the person approves other words, it does not. This is in the [tests for refused texts](../implementations/personal-agent/tests/recorder/browser/model/refresh/refused.rs).
- **They type the refused text.** In this test the company never says that a text arrived, so rule 3 makes the agent ask about a new one when they set the answer aside. After they refuse that one, the agent does not ask again. Once they have typed the refused text and set the answer aside again, the agent asks about another text from the same notes. This is in the same file.
- **They send the refused text when the agent asks about it after a restore.** The agent then asks about another text from the notes that the copy has. This is in the [tests for restores](../implementations/personal-agent/tests/recorder/browser/model/refresh/restored.rs).

The sample cannot remove a sentence from a text that is already shared, so no test covers that way to end a refusal.

Run `cargo test -p openangel-agent --test recorder -- refresh::refused refresh::restored` for these tests.

## Interoperability results

No message changes, so there is no new run with a company agent. The proved program now follows this proposal. In a [new comparison](../proofs/README.md#the-agents-in-this-repository) with the Rust personal agent, over the same 1,500 random histories, the agent no longer lets a text take effect that the program holds back because of a refusal. A script plays the person, the company and the model there. [What isn't covered](../proofs/README.md#what-isnt-covered) says what the comparison leaves out, and [Run the proofs](../proofs/running.md#the-code-in-this-repository) has the commands.

## Decision

On 29 December 2026 UTC the editor chose option 1. [Rule 10 in section 5](../spec/openangel.md#under-keep-current) now says when a refusal ends, and both limits end with it. Rule 15 now says that the record keeps a removal or a refusal until it ends. With option 2 or 3, the personal agent would have to wait because of a refusal that the person has taken back. With option 2, it would also have to keep more about that refusal. The open questions above stay open.
