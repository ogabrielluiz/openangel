# 0014 A new yes replaces the older permission

## Status

in the specification

## Summary

A company can ask a person the same question again while it still has a permission from the first time. With this proposal, the new yes ends the older permission. What the person removed from the older answer stays out of the new one, and so does a text that they refused. Only the personal agent changes, and no message does.

## Problem

Section 5, rule 5 of draft 7 says that anything other than one company, one question and one purpose "MUST be a new request and a new yes". It does not say what happens when the company sends the same question again. That happens when a company loses its data, or when the person connects a second time. After the second yes, both permissions are active.

- **A stop ends one of them.** The person stops the newer permission and thinks that sharing has ended. The company can still read the older one.
- **A removal reaches one of them.** The person removes a sentence, and the other answer still has it.
- **A removal is forgotten.** Rule 6 says that "A later version MUST NOT say what was removed". It speaks of versions of one permission. The first text of the new one can say it again, and so can every later text.

## What changes for a company agent

Nothing in the messages. A read of the older permission returns `revoked`, which company agents already handle. A company agent that means to keep both loses the older one with the yes. It also loses each earlier request for the same question that the person has not decided.

## What changes for a personal agent

- It keeps at most one permission active for the same company, account, question and purpose. White space does not count in that comparison, because a screen does not show every difference in it. Everything else has to be equal, code point by code point.
- The decision screen names the permission that a yes would end. When the person says yes, the personal agent ends it in the same step, as if the person had stopped it. The history says that a new yes ended it.
- The yes also ends each open request for the same question that came before this one. The company gave those up when it asked again. If one stayed open, a yes on its page would end the permission that the company uses, and the company would ignore the new one.
- If the yes would end another permission than the one on the screen, or none, it does not count. Neither does a yes on a screen from before the person removed something. The screen shows the change, and the person decides again.
- A browser shows only the reply to its last press, so the person can lose the way back to the company after the yes. Until the company has read the new permission, the browser that said yes can go back. The same form, as in a double click, leads there at once. Any other press or visit gets a page that says that the person already shared an answer, with a way back and a way to that answer. This ends early if the permission is stopped or replaced.
- After the yes, the page of the older permission leads to the newer one. If the person stops the older one there, the personal agent says that nothing was stopped and leads to the newer one. It does so also when it has removed the older one because the company never read it.
- What the person removed from the last answer that they shared to this question stays out of the new one. So does what that answer had taken over from the one before. This holds also when that permission has ended or was never read.
- A text that the person refused under that permission, as in [proposal 0012](0012-see-each-new-text-first.md), stays refused under the new one. It counts there too if the person refuses it only after the new yes, on a page that was still open. This ends when the person types the same words, approves them for the new request, or removes a sentence so that they are what is left.
- A removal ends when the person types what they removed into a text that they approve, or puts it back on their own agent's screen. That screen is protected like the decision screen (rule 1). On the decision screen itself, removing something or putting it back counts only when they say yes. Nothing else ends a removal. Approving a text that the personal agent wrote does not.

With [proposal 0013](0013-a-restore-does-not-undo-a-stop.md), the personal agent also keeps these things through a restore. Its record then also holds the company, account, question and purpose of each permission, what the person removed, and each request that a yes to a later one ended. A yes also ends an older permission that a restore lost. The screen cannot name that one. If a removal names notes by number, as in the sample agent, the record also has to keep the highest number that a note ever had. Otherwise a new note can get the number of a removed one.

## Compatibility with earlier drafts

No message changes, so agents of draft 7 and this change work together in both directions. A person can already have two active permissions for one question from an earlier draft. The personal agent then has to end all but the newest. The sample agent has not tried this, because it starts with new data.

## Privacy and recovery

A stop, a removal or an answer set aside now reaches everything that the company can still read for that question. The company sees that the older permission is `revoked`. The read does not say why, or that something was removed.

The older permission ends with the yes, also when the company never reads the new one. This happens when the browser does not come back, or when the company's return page fails. The person can then open the request again in the same browser and go back, until the new permission is removed at `decideBy`. It also happens when the person starts over at the company and then says yes on the first page while the second one is still undecided. The company then has no permission, and the person has to connect again.

The personal agent has to keep what the person removed after the permission has ended. The sample agent keeps it for as long as it has its record.

## Options considered

1. End the older permission with the yes. Company agents do not change. The personal agent finds the older permission, names it on the screen and ends it in one step. The specification changes in rules 2, 5, 6, 7 and 10. This is the author's choice.
2. End the older permission when the company first reads the new one. A connection that fails halfway then leaves the older one in place. Until that read both are active, and every stop and removal has to reach both.
3. Refuse a second request while the first permission is active. The specification needs a new refusal, and company agents have to handle it. A company that lost its data cannot connect until the person finds the older permission and stops it.

## Open questions

- A question that differs by one word is another question, and its permission stands beside the first. Stopping one leaves the other. The same goes for a letter that only looks the same, such as a Cyrillic one. Should the screen show everything that the person shares with that company?
- A company with a second client id is another company to the personal agent (section 2). This happens when an app loses its credentials too and registers again. Its question then finds no older permission and no removal. Should the person say, when they add the company, that it is one they already have?
- Two personal agents of one person do not know each other's permissions.
- Do people understand why a detail is missing from a new draft? The sample agent lists it beside the draft with a button to put it back. No one has tried this with real people.

## Implementation evidence

At [`c13f99c`](https://github.com/ogabrielluiz/openangel/tree/c13f99c3fbe24c750e0a74c1ec989dde79fb636e) the [Rust personal agent](../implementations/personal-agent/README.md#browser-pages) names and links the older permission on its decision screen, and ends it with the yes. It is stricter than this proposal in one way. Only the button ends a removal, so a text that the person types does not. Its [tests for the older permission](../implementations/personal-agent/tests/recorder/browser/replace.rs) and its [tests for removals](../implementations/personal-agent/tests/recorder/browser/model/refresh/carried.rs) use fictional notes and a scripted model. They cover two open pages for one question, an earlier request that is still open, another press or visit after the yes, spaces that a screen does not show, a stop on the page of the older permission, three answers in a row, a new permission that is never read, and a restore. The [tests for refused texts](../implementations/personal-agent/tests/recorder/browser/model/refresh/refused.rs) follow a refusal into the new permission, before and after the new yes.

Run `cargo test -p openangel-agent --test recorder -- replace carried refresh::refused` for these tests.

## Interoperability results

All these runs use the Rust personal agent, and no company agent changed.

- `make demo-check` pairs it with Bento. In the second run Bento loses its data and asks again. The new draft leaves out the sentence that the person had removed. The yes ends the older permission, and Bento gets the new one. The [Chrome check](../conformance/CHROME.md) does the same with real clicks and also puts the sentence back.
- `make sdk-check` connects two copies of one app, each with its own data. The first copy still has the older permission. Its next read returns `revoked`, and it deletes the answer. The [check](../conformance/sdk_check.py) runs this once with the TypeScript SDK as the first copy and once with the Python SDK.

The reference company agent and Bento were each tried once, with two copies that share one client id. After the second yes the first copy read `revoked` and deleted its text. No script in the repository repeats this.

## Decision

On 26 December 2026 UTC the editor chose option 1. With [rule 5 in section 5](../spec/openangel.md#for-every-permission) the yes ends the older permission in the same step. Rules 2, 6, 7 and 10 say what the yes means for the way back to the company, for what the person removed, for a stop and for a refused text. Option 2 would leave both permissions active until the company reads the new one, and each stop and removal would have to reach both. Option 3 would need a new refusal in the messages. A company that lost its data could then not connect again until the person finds the older permission and stops it. A company agent that means to keep two permissions for the same account, question and purpose loses the older one with the yes. A question that differs by one word counts as another question, so the yes does not end the permission for it. The open questions above stay open.
