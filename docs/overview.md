# How OpenAngel works

This page explains OpenAngel 0.2 in plain words. It is informative, and where it and [the specification](../spec/openangel.md) differ, the specification wins.

OpenAngel is an open protocol that lets people decide what their personal agent shares with each company, and for what purpose. After a person connects their personal agent in a company's app, the company's agent asks one question and says what the answer is for. The person reads the exact answer on their own agent's screen, and can edit it, share it or say no. They can share it once, or let their agent keep it current. Under keep current, the company can read a text that the agent wrote only after they have seen it, unless they turn that off. The answer is the only personal content that reaches the company.

Three parties take part. This page uses these names throughout.

| Name | What it is | What it runs |
| --- | --- | --- |
| **person** | The human the answer is about. | A browser, which carries the decision between the two agents. |
| **personal agent** | The person's own agent. It serves one person, holds what it knows about them, asks them to approve, and answers company agents. | The server side of the protocol: the token, permission and decision-screen paths under its origin. |
| **company agent** | The agent a company runs. It asks one question and uses the answer. | The client side of the protocol: it gets a token, sends a request, and reads the answer. |

Other files in this repository say "owner" for the person, and "app", "company" or "recipient" for the company agent. They mean the same parties.

For example, a lunch app called Bento asks Ana's personal agent: "What should we know about your weekday lunch tastes to recommend meals?" Ana sees the text her agent would send, "I like Thai curries and noodle soups for lunch.", and says yes. Bento may use that text only to recommend weekday lunches.

## How a request goes

```mermaid
sequenceDiagram
    participant P as Person (browser)
    participant C as Company agent
    participant A as Personal agent
    Note over C,A: Set up beforehand (step 1 below)
    P->>C: Chooses to connect their agent in the company's app
    C->>A: Ask for a token (client id and secret)
    A-->>C: Bearer token
    C->>A: Send the request (question, purpose, account, lastsSeconds, stopWithinSeconds)
    A-->>C: 201 with request handle and decideBy
    C->>P: Send the browser to the connect screen for that request
    P->>A: Opens the decision screen
    Note over P,A: Person reads the question, purpose, account and exact text. Chooses share once or keep current. Says yes or no.
    A->>P: Send the browser to the return address with iss and request, and permission after a yes
    P->>C: Browser arrives at the return address
    C->>A: First read, with request
    A-->>C: 200 with status, question, purpose, askBy, answer (text, version, useBy)
    loop To keep using the answer, before each useBy
        C->>A: Read again, with received
        A-->>C: 200 with the current answer, or revoked, or expired
    end
```

In words, with the lunch example:

1. **Setup.** Before anything happens, Bento is given three things: the personal agent's origin, a client id and a client secret. The personal agent is given two: Bento's name and Bento's return address. Version 0.2 has no message for handing these over.
2. **Token.** Ana chooses to connect her agent in Bento's app. Bento sends `POST /openangel/token` with its client id and secret, as OAuth client credentials. It gets a bearer token that works for Bento's requests and nothing else.
3. **Request.** Bento sends `POST /openangel/permissions` with a `question`, a `purpose`, an `account` (the account Ana is signed in to at Bento, which receives the answer), `lastsSeconds` (under share once, how long Bento may use the text; under keep current, the least time before the personal agent replaces it) and `stopWithinSeconds` (how long, at most, Bento may keep using a text after Ana stops sharing). The reply is 201 with a `request` handle and `decideBy`, the deadline for the whole attempt: Ana must decide, and the personal agent must have answered Bento's first read, before it. The request gives Bento nothing yet.
4. **Decision.** Bento sends Ana's browser to `/openangel/connect/{request}` on her personal agent. Ana reads the question, the purpose, the account and the exact text, chooses share once or keep current, and says yes or no. She decides on her own agent's screen, not Bento's.
5. **Return.** Her personal agent sends the browser back to Bento's return address with `iss`, which is the agent's own origin, and `request`. After a yes it adds `permission`, the id of the new permission. This is the only way Bento learns the id, so the id reaches only the browser where Ana decided, and the answer goes to the account signed in to Bento there. Bento acts on the return only in the browser session that holds that request, only if `iss` is the agent it asked, and only once. After a no, only `iss` and `request` come back. If Ana loses her way after a yes, she can open the request again in the same browser and go back to Bento, until Bento has made its first read.
6. **First read.** Bento checks the id with `GET /openangel/permissions/{id}?request=…`. A 200 carries `status`, `question`, `purpose`, `askBy` and `answer`. The answer is either `null` or an object with `text`, `version` and `useBy`. If the first 200 says `revoked` or `expired`, Bento knows the permission is already over, even if other fields are missing.
7. **Later reads.** Once the connection succeeds, every later read carries `received`, the highest version Bento has kept (0 if none), instead of `request`. While the permission stands, Bento reads again whenever it chooses. To keep using the answer, it needs a read that returns it before each `useBy`.

Two fields matter on every read. `useBy` is the time until which Bento may use the text. Every read that returns an answer sets a new one: the moment the personal agent answers that read, plus `stopWithinSeconds`, never later than `askBy` when `askBy` is a time. `received` tells the personal agent which version arrived. A version takes effect at the moment reads start returning it. Under keep current, a text that the personal agent writes takes effect when Ana approves it, or without her approval if she turned off seeing each new text first. Before her agent sends a text without her approval, it waits until Bento has said that the current one arrived. A text that Ana writes or approves takes effect at once. Both fields are explained in [section 3 of the specification](../spec/openangel.md), and when a new version takes effect in section 5.

## If Bento loses the reply

Suppose Ana's agent lets Bento have one open request at a time. It creates a request, but the 201 reply gets lost. Bento has no link to show Ana. If she tries again right away, Bento gets 429. Her agent is still waiting for a decision on the first request. The 429 creates no second request.

With no decision, her agent frees the place at `decideBy`.

When the reply does arrive and Ana says yes or no, the place is free at once. After a yes, Bento still needs the browser return and the first read before the original deadline. Getting room for another request tells Bento nothing certain about Ana's choice.

## What Bento can learn

After a yes, the browser gives Bento a permission id. Bento confirms the connection with the first usable read. It can see the sharing mode, the permission's status and the current answer, if any. Each answer has a version and a deadline for using it.

Suppose Bento first reads "I like Thai curries and noodle soups for lunch." and later reads "I like noodle soups for lunch." OpenAngel sends no notice that Ana edited the answer. Bento can still see that the mention of curry disappeared. Removing it does not undo the first disclosure.

Bento gets no excerpts from Ana's notes or conversations and no way to look them up through OpenAngel. If Ana leaves a detail out before sharing, her agent sends neither the detail nor a notice that she left something out.

## Share once or keep current

The person chooses, on the decision screen. The company does not propose it. In both modes the text can change after the first read.

- **Share once.** Only Ana changes the text. An edit she approves becomes the next version. If she sets the text aside, reads return `active` with no answer, and the permission stays. The personal agent never writes a new text on its own. The permission ends at `askBy`.
- **Keep current.** Ana can change the text in the same ways, and the personal agent can also write later versions, within the limits below.

The company sees an `askBy` time under share once and `null` under keep current. From `askBy` on, a share-once permission is `expired` unless the person stopped sharing first. The personal agent returns `"answer": null` with `expired`. The company agent deletes the text and stops reading even if a faulty sender includes an answer.

The `useBy` deadline applies to one copy of the text. It can pass while the permission is still active. Each read returns the version current at that moment, so a version replaced before the company's next read never reaches it.

## Keep current: the person sees each new text first

Under keep current, the personal agent can write a new text when what it knows about Ana changes. It shows her that exact text, and she sends it or refuses it. Until then Bento goes on reading the current one, and is not told that another text waits.

Ana can turn this off on the decision screen. The screen says that Bento can then read a text she has not seen. She can read every version afterwards, and can stop sharing at once.

When she removes a sentence from a text that Bento already has, the text without it takes effect at once. It says nothing new.

The personal agent keeps to these limits (section 5, rules 10 to 14, of the specification):

- A version is built only from what the personal agent holds that answers the question.
- It leaves out everything the person removed.
- It is one line of plain text.
- It takes effect only when the person approves it, unless they turned that off.
- Without the person's approval, it takes effect no sooner than `lastsSeconds` after the version before it, and only after the company said the current version arrived.
- Only one new version takes effect at a time.
- If the person wrote some of the text in their own words, or the personal agent cannot be sure a new text keeps the person's edits and leaves out everything removed, it does not send the text. It shows the person and waits for approval, also if they turned off seeing each new text first.

The personal agent shows Ana a new text only once the current one has stood for `lastsSeconds` and Bento has said that it arrived. After that it waits at least `lastsSeconds` before it asks again. If she turned off seeing each new text first, these two limits do not cover the texts in the last point of the list. After a refusal it also waits until what it knows has changed. Until then it neither asks about another text nor sends one of its own. A text that she refused does not come back unless she types it and approves it, approves it when Bento asks the same question again, or removes a sentence so that what is left is that text. Any of these ends the refusal, and the wait with it. After a restore that lost her newest text, her agent asks at once. It can ask about a text that she refused, and her approval then ends that refusal too.

## When Bento asks the same question again

Suppose Bento loses its data and asks Ana the same question again, for the same purpose and account. Her agent's screen names the permission she already gave. When she says yes, that permission ends and the new one takes its place, so there is one permission to stop. If Bento asked several times before she answered, the older requests end too. If Bento's first read then never comes, she has none, and she can connect again.

A sentence that she removed from the older answer stays out of the new one. It can come back only if she puts it back, or types it into a text that she approves. On the decision screen, what she removes or puts back counts only when she says yes.

## When the person stops

From the moment the person stops sharing, every read returns `revoked` with no answer. Nothing is pushed to the company. It learns at its next read, and then it deletes the text at once and never reads that permission again.

A text sent just before the stop can still be in use. Use ends at the first read that reports the stop or at the answer’s `useBy`, whichever comes first. That deadline is at most `stopWithinSeconds` after the read that returned the answer. A company that stops reading stops using the text within `stopWithinSeconds` of its last read.

## When the personal agent goes back to an older copy

Suppose Ana stopped sharing with Bento yesterday. Today her disk fails, and she restores a copy of her agent's data from last week. In that copy Bento still has its permission.

Her agent also keeps a small record in another place, one that the restore does not change. The record says what she decided, refused, stopped, removed and set aside, so it is as private as the rest of the data. The agent checks it before it answers Bento, and Bento still gets `revoked`.

Suppose she had not stopped sharing, and the copy lacks her newest text. Bento's reads then fail until she has approved a text or set the answer aside.

If the record goes back together with the data, her agent cannot tell. So the record has to be kept somewhere else.

## What gets deleted

Suppose Ana replaces "I like curry and soup" with "I like soup." As soon as Bento accepts the replacement, the old answer goes. Bento can still use "soup" under the new version. It cannot keep a curry preference in a search index or use a queued job to put it back. Another app with its own permission keeps its own answer.

Bento also deletes the text when a read reports no answer, revocation or permission expiry, or when its clock reaches `useBy`. Live copies include journals, logs, caches, replicas and copies a provider holds for Bento. A replica that missed the deletion stays out of use for that data until it catches up. Even a retired replica has a time limit for removal.

An isolated backup can keep the old text for a documented, finite period. Copying the backup does not restart that period. A restore needs current records before it can serve anyone. If Bento knows the permission ended, it never asks for that answer again. If it cannot establish the current facts after a restore or an interrupted read, it abandons the old connection. Ana can connect again. Her own agent still keeps her history.

See [deletion and recovery in section 4](../spec/openangel.md#deleting-an-answer) and [how to check a company’s stores](deletion.md).

## What can be checked, and what is trusted

The company cannot check from outside how the personal agent keeps its rules in section 5 of the specification: that a text comes only from what answers the question, that nothing removed comes back, that the person saw a text before the company could read it. The person relies on their own personal agent for these. The person can read its history of every request, read and version.

The person cannot see from the protocol whether the company deletes the text or limits its use. The specification binds the company, but the protocol cannot show that it keeps its side. The recipient check (see [conformance/README.md](../conformance/README.md)) tests some company behaviour on a local test setup. What a company does with an answer elsewhere needs separate evidence.

## What 0.2 leaves out

- Registering: a company getting its client id and secret, or a personal agent getting a company's name and return address, over the wire.
- More than one person per personal agent.
- A hint that tells the company to read now. It learns of a stop or a new version at its next read.
- An answer, or a company's question, purpose or account, that needs joiners or variation selectors (invisible characters that join letters or emoji, or choose how a character is drawn), which covers some scripts and many emoji.
- Other formats, such as ranking a company's menu items.

## Hosted models

A person can set up their personal agent with a local drafting model or a hosted one. By default, the optional Claude Code adapter sends Anthropic the inputs the personal agent gives its drafting model and its **removal check**. The removal check is the personal agent's test that a new text leaves out everything the person removed (rule 6 of section 5). The protocol's privacy boundary describes only what the company receives.
