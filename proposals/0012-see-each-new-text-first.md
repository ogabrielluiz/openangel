# 0012 The person sees each new text first

## Status

in the specification

## Summary

Under keep current, the person sees each new text before the company can read it. They can turn this off on the decision screen. Only the personal agent changes, and no message does.

## Problem

Section 5, rule 10 of draft 7 says that a version the personal agent writes "MAY be read by the company from the moment it takes effect". It adds: "The person might not have seen it first."

The person approved only the first text. The company writes the question, and a personal agent can hand that question to a model together with private notes. A company can word a question so that the model adds a note that does not answer it. The person can take that note out on the decision screen. In a later text, the note reaches the company before the person has seen it. A stop does not take it back.

In a local trial with fictional notes, two of four such wordings made a small model add an unrelated note in 3 to 6 of every 12 drafts. The other two wordings added none, and neither did a larger hosted model. The trial is not in this repository.

## What changes for a company agent

Nothing. While a new text waits, the company agent goes on reading the current one. It does not learn that a text waits, or whether the person sees each text first.

## What changes for a personal agent

- Under keep current, the decision screen shows one more term: the person sees each new text first. It is on until the person turns it off. The screen says that without it the company can read a text the person has not seen.
- While it is on, a text the personal agent writes takes effect only when the person approves that exact text.
- The personal agent asks once the text is due and the company agent has said that the current version arrived. It asks again no sooner than `lastsSeconds` after it last asked. These limits do not cover a text that rule 3 makes it ask about, or one that waits only because of rule 12.
- When the person refuses a text, the current one stays. Until something has changed in what the answer may say, the personal agent asks about no other text, and lets no other text of its own take effect. This also holds when rule 3 makes it ask.
- The refused text does not take effect later, and the personal agent does not ask about it again. This also holds when the person turned the choice off and the text waited for another reason, and when the text had stopped waiting before the person refused it. The refusal ends when the person approves the same words in another way, for example by typing them. If the person refuses a text that the company can already read, the personal agent tells them so.
- If the person approves a text and it does not take effect, the personal agent says so. When a click brings a page with another text, the second click of a double click does not decide on that one. The personal agent drops a text that can no longer take effect.
- It protects each screen on which the person approves a text, removes something, sets the answer aside or stops sharing in the same way as the decision screen (rule 1). Another website can then do none of these, and cannot show such a screen inside its own page.

A text that the person writes or edits still takes effect at once. So does the text without a sentence that the person removed (rule 6). The personal agent makes that text from the last one alone, so it says nothing that the last one did not.

## Compatibility with earlier drafts

No message changes, so agents of draft 7 and this change work together in both directions. A company agent sees a new version later, or not at all if the person refuses it.

Nobody made this choice on a screen of draft 7. For a permission from an earlier draft, the personal agent shows each new text first.

## Privacy and recovery

The person can catch a detail that does not belong in an answer before the company has it. This works only if they read the text. If they turn the choice off, the problem above remains for that permission.

The personal agent has to remember what the person refused, also when its data goes back to an older copy. [Proposal 0013](0013-a-restore-does-not-undo-a-stop.md) covers that. No protocol test can show what the screen said, or whether the person read it.

## Options considered

1. On until the person turns it off. The personal agent needs one more term on the screen, and a place where a text waits. It already needs that place for rule 12. A text stands for at least `lastsSeconds`, so the person is asked at most once in that time for each permission. The specification changes rule 10 and the sentences that say the opposite. This is the author's choice.
2. Always on. It is the safest, and it needs the shortest text. A person who wants an answer to stay current without them cannot have that.
3. Leave rule 10 as it is. Nobody has to change, and the problem remains.

## Open questions

- How does the person change this choice for a permission they already have? In the sample agent they stop sharing, wait until the company has read that, connect again and make the other choice.
- Do people notice an unrelated detail on the screen? No one has tried this with real people.

## Implementation evidence

At [`c13f99c`](https://github.com/ogabrielluiz/openangel/tree/c13f99c3fbe24c750e0a74c1ec989dde79fb636e) the [Rust personal agent](../implementations/personal-agent/README.md#keep-an-answer-current) has the choice on its decision screen and holds each new text until the person sends it. Its [browser tests](../implementations/personal-agent/tests/recorder/browser/model/refresh/seen_first.rs) use fictional notes and a scripted model. They cover a text that the person sends, a refusal and the wait after it, the ways in which a text stops waiting before the person sends or refuses it, and what the company gets in the meantime. The [tests for a refused text](../implementations/personal-agent/tests/recorder/browser/model/refresh/refused.rs) let the agent write the same words again, with the choice on and off. The sample cannot remove a sentence from a text that is already shared, so nothing covers the text after such a removal.

Run `cargo test -p openangel-agent --test recorder -- seen_first refresh::refused` for these tests, and `make demo-check` for the walkthrough with the choice on and off.

## Interoperability results

The [Chrome check](../conformance/CHROME.md) pairs the Rust personal agent with Bento, whose code did not change. Bento held the first text while the new one waited, and got the new one after the person clicked Send to Bento.

## Decision

On 25 December 2026 UTC the editor chose option 1. [Rule 10 in section 5](../spec/openangel.md#under-keep-current) now has the person see each new text first, until they turn that off on the decision screen. With option 2 nobody could let an answer stay current without looking at each text. With option 3 a text that the person has not seen would go on reaching the company. Someone who turns the choice off lets the company read texts that they have not seen, for that one permission. Apart from the cases that rule 10 names, and after a restore (rule 15), the personal agent waits at least `lastsSeconds`, the time that the company asked for, before it asks again about the same permission. The open questions above stay open. In the sample agent the person stops sharing and connects again to change the choice.
