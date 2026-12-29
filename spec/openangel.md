# OpenAngel 0.2

## Abstract

OpenAngel lets a person decide what their personal agent shares with each company, and for what purpose. After the person chooses to connect in the company's app, the company agent sends one question and one purpose. The personal agent shows the person the question, the purpose and the exact text that would be sent. The person can edit that text, share it or say no. The shared text is the answer. It is the only personal content that reaches the company. The company agent reads it, and reads it again to go on using it. The person can share the answer once, or let the personal agent keep it current. Under keep current, the company can read a text that the personal agent wrote only after the person has seen it, unless they turn that off. The person can stop sharing at any time.

This document is the contract between the two agents.

## Status of this document

This is a draft of OpenAngel 0.2. Published drafts are git tags named `v0.2.0-draft.N`. `CHANGELOG.md` in the repository root says what each changed. Version 0.2 defines no protocol version identifier in its messages.

Proposed changes and open questions are in [`proposals/`](../proposals/README.md). Unclear or conflicting rules can be reported as [issues](https://github.com/ogabrielluiz/openangel/issues).

## Conventions

The key words "MUST", "MUST NOT", "REQUIRED", "SHALL", "SHALL NOT", "SHOULD", "SHOULD NOT", "RECOMMENDED", "NOT RECOMMENDED", "MAY", and "OPTIONAL" in this document are to be interpreted as described in BCP 14 [[RFC2119]](#normative-references) [[RFC8174]](#normative-references) when, and only when, they appear in all capitals, as shown here.

The recorded exchanges in [`examples/lunch-paragraph/`](../examples/lunch-paragraph/README.md) run from the token to the last read. They are informative. They do not record every refusal this document describes. A recording can show a detail this document leaves open, such as an extra header. That detail is one implementation's choice. Where this document and a recording or a schema disagree, this document wins. The snippets in this document show shapes and are informative too.

## Conformance

This document has two conformance targets: a personal agent and a company agent. [Names](#names) defines both. This document also binds two other parties: a company, which runs a company agent, and a deployment, the two agents as they run for real use rather than in a test on one machine. They are not conformance targets.

The requirements of section 4 apply to the company agent except where they bind the company. So do the sentences of sections 1, 2, 3, 5 and 6 whose subject is the company agent.

A requirement whose subject is the company binds the organization. Section 4 binds the company on use, disclosure, safety, deletion, backups and recovery. Sections 3 and 5 limit how long the company can use an answer. Section 6 sets a floor on the periods it asks for.

The requirements of section 5 apply to the personal agent. So do the sentences of sections 1, 2, 3 and 6 whose subject is the personal agent.

A sentence of sections 1, 2, 3 or 6 whose subject is a message, or a member of one, binds the party that sends that message. So the rules on `version` and `useBy` bind the personal agent.

Two sentences of section 6 bind deployments: the one on HTTPS for the personal agent's origin and the company's return address, and the one on keeping each side's clock within 30 seconds of true time. In that sentence, each side means the personal agent and the company agent. Two more sentences of section 6 name no party. The one on HTTP caches binds any party that would store a response from an OpenAngel path, and the personal agent's part of it is the `Cache-Control: no-store` header. The one on problem details binds the personal agent, which sends the responses of the two permission paths. The rest of section 6 names its party: a company agent, a personal agent, or a company.

A company agent cannot check the rules of section 5 from outside. Section 5 says the person relies on their own agent for them. The recipient check in [`conformance/`](../conformance/README.md) tests company agents only.

This section is informative. It adds no requirement.

## Names

| Name | Meaning |
| --- | --- |
| person | The human the answer is about. |
| personal agent | The person's agent. It serves one person. It holds what it knows about them, asks them for approval, and answers company agents. |
| company agent | The agent a company runs. It asks one question and uses the answer. |
| request | A company's ask, before the person has decided. |
| permission | The person's yes to one company asking one question for one purpose. |
| answer | The text the personal agent holds for one permission. Each new text that takes effect is a new version. |

## 1. What each side is given

A company agent is given three things: the origin of the personal agent, such as `https://personal-agent.example`, a client id, and a client secret. The personal agent is given two: the company's name, and the company's return address, such as `https://bento.example/agent/return`. Version 0.2 defines no message for handing these over (section 7).

The personal agent MUST serve every OpenAngel path under its origin:

- `/openangel/token`
- `/openangel/permissions`
- `/openangel/permissions/{id}`
- `/openangel/connect/{request}`, the screen where the person decides

A client id, a permission id, and the handle of a request are each made of ASCII letters, digits, `-`, and `_`, at most 128 of them. A permission id and a handle mean nothing to the company agent, and the personal agent MUST make them so that neither can be guessed.

## 2. Getting a token

The company agent MUST prove who it is with the OAuth client credentials grant (RFC 6749, section 4.4) and HTTP Basic (section 2.3.1). The company agent MUST form-encode the client id and the secret before the Base64 step, as appendix B of RFC 6749 describes. The personal agent MUST decode them the same way.

```http
POST /openangel/token HTTP/1.1
Authorization: Basic YmVudG86czNjcjN0
Content-Type: application/x-www-form-urlencoded

grant_type=client_credentials
```

```json
{
	"access_token": "oa_Zr7wLpQx…",
	"token_type": "Bearer",
	"expires_in": 3600
}
```

The form needs nothing else. The personal agent MUST ignore any parameter it does not know (RFC 6749, section 3.2). The personal agent MUST carry `expires_in` in every token response. The token identifies the company. The personal agent MUST accept the token only for that company's requests and permissions. The personal agent MUST give a refused token request the error body of RFC 6749, section 5.2. The personal agent MUST answer a wrong id or secret with `invalid_client` and status 401.

## 3. Asking

A company agent asks in three steps. It sends a request. The person decides on their own agent's screen, and their browser carries the result back. Then the company agent reads the permission, as often as it needs to.

### Sending a request

A company agent MUST NOT send a request unless the person has chosen to connect their agent in the company's app.

```http
POST /openangel/permissions HTTP/1.1
Authorization: Bearer oa_Zr7wLpQx…
Content-Type: application/json

{
	"question": "What should we know about your weekday lunch tastes to recommend meals?",
	"purpose": "Recommend weekday lunches in the Bento app",
	"account": "ana@mail.example",
	"lastsSeconds": 2592000,
	"stopWithinSeconds": 86400
}
```

```json
{
	"request": "r_Jm4tQ9wZc2Hx",
	"decideBy": "2026-12-01T12:15:00Z"
}
```

| Member | Meaning |
| --- | --- |
| `question` | What the company asks. One line of at most 500 Unicode code points. |
| `purpose` | What the company will use the answer for, in its own words. One line of at most 500 code points. |
| `account` | How the person knows their account at the company, such as the address they sign in with. The company agent MUST name the account that is signed in at the company in the browser where the person chose to connect. That account receives the answer. One line of at most 200 code points. |
| `lastsSeconds` | How long one text stands, in whole seconds, from 1 to 2592000, which is 30 days. If the person shares once, the company MAY use the text for up to this long, subject to section 4. The company MUST NOT use it for longer. If the person keeps the answer current, the personal agent MUST NOT replace a text on its own sooner than this long after it took effect. |
| `stopWithinSeconds` | How long the company MAY go on using a text after the person stops sharing, in whole seconds, from 1 to 2592000. |

`question`, `purpose` and `account` hold no character Unicode marks Default_Ignorable_Code_Point. A screen can leave such a character out when it shows the text, as with an answer (section 5, rule 4). The personal agent MUST answer a request that breaks this with 400.

A line holds at least one character that is not white space, by the Unicode property White_Space. It holds no control character, which is U+0000 to U+001F and U+007F to U+009F, and neither of the separators U+2028 and U+2029. So it has no line break and no tab. It also holds none of the characters that only change the direction of text: U+061C, U+200E, U+200F, U+202A to U+202E, and U+2066 to U+2069. With one of those, a text could show on the person's screen in another order than it was sent.

The company agent MUST send all five members. The company does not propose whether the person shares once or keeps the answer current. The person chooses that.

The personal agent MUST answer with the status code whose meaning holds.

| Status code | Meaning |
| --- | --- |
| 201 | A new request. `request` is its handle. The personal agent MUST set `decideBy`, the deadline for the decision and the first read. |
| 400 | The body is not a JSON object, or a member is missing or breaks a rule above. |
| 401 | The token is missing, unknown, or expired. The company agent MUST get a new token and send the request once more. |
| 429 | This company has reached its limit of open requests. The personal agent MUST NOT create a request for this submission. |

Without a usable response (section 4), the company agent has no browser attempt to continue for this submission. The company agent MAY send another request. A lost 201 can leave a request open at the personal agent even though the company agent has no handle for it.

### Open request limits

A personal agent MAY limit how many permission requests a company has open at once. The personal agent MUST always allow at least one per company. The token identifies the company (section 2). A different token, account or browser for the same company does not give it a separate limit.

If it sets a limit, the personal agent MUST count each request from the moment it creates it, even if the company agent never receives the 201. The personal agent MUST stop counting the request as soon as the person says yes, the person says no, a yes to a later request ends it (section 5, rule 5) or `decideBy` arrives, whichever comes first.

A yes frees a place before the browser returns or the company agent makes its first read. The same `decideBy` still applies to that read. A 429 gives no assurance about when another request will succeed.

### The person decides

The company agent MUST keep `request` and `decideBy` with the browser session in which the person chose to connect. It MUST send that browser to `/openangel/connect/{request}` under the personal agent's origin, and MUST NOT add anything to that address.

The person decides there, on their own agent's screen (section 5). The personal agent MUST let a signed-in person submit the decision in a browser with the screen's required headers in effect. How the person signs in to their personal agent is not part of this contract.

When the person has decided, the personal agent MUST send the browser to the company's return address. It MUST add `iss`, its own origin, and `request`. After a yes it MUST also add `permission`, the id of the new permission.

```
https://bento.example/agent/return?iss=https%3A%2F%2Fpersonal-agent.example&request=r_Jm4tQ9wZc2Hx&permission=p_Vd3nK8sQ2xYb
```

An origin can be written in more than one way. In `iss` the personal agent MUST use the ASCII serialization of RFC 6454, section 6.2. The scheme and the host are in lowercase, and there is a port only when it is not the default one for the scheme.

After a no, the personal agent MUST send the browser back with `iss` and `request` alone. If the person leaves the screen without deciding, nothing comes back.

`decideBy` ends the whole attempt, for both sides. From then on the personal agent MUST NOT act on a yes. The personal agent MUST NOT answer the first read of a new permission with 200 unless it does so before `decideBy`. The personal agent MUST remove a permission whose first read it has not answered that way by then.

The company learns the permission's id only from this return. So the id reaches the browser that decided, and no other. The answer goes to the account the request named, which is the one signed in at the company in that browser when the person chose to connect. The screen shows that name, so a person who decides in someone else's browser can see whose account it is.

### Reading a permission

```http
GET /openangel/permissions/p_Vd3nK8sQ2xYb?received=1 HTTP/1.1
Authorization: Bearer oa_Zr7wLpQx…
```

```json
{
	"status": "active",
	"question": "What should we know about your weekday lunch tastes to recommend meals?",
	"purpose": "Recommend weekday lunches in the Bento app",
	"askBy": null,
	"answer": {
		"text": "I like Thai curries and noodle soups for lunch.",
		"version": 1,
		"useBy": "2026-12-02T12:00:10Z"
	}
}
```

The personal agent MUST answer with the status code whose meaning holds.

| Status code | Meaning |
| --- | --- |
| 200 | The permission, as below. |
| 401 | The token is missing, unknown, or expired. The company agent MUST get a new token and read once more. |
| 404 | This company has no permission with that id that it can read this way. The personal agent MUST make the response the same whether the id is unknown, belongs to another company, or fails a rule for the query below. |

The company agent MUST put exactly one of two things in the query of every read. While an attempt to connect has not yet succeeded, it MUST be `request`. After that it MUST be `received`. The personal agent MUST answer 404 to a read that carries neither.

| In the query | Meaning |
| --- | --- |
| `request` | The handle of the request the permission came from. The company agent MUST send it until one read has been answered with a 200 that keeps this contract. The personal agent MUST answer 404 unless the permission came from that request. |
| `received` | The highest version the company agent has kept for this permission, or 0 when it has kept none. The company agent MUST carry it in every later read. The personal agent MUST ignore a number higher than any version it has sent. Until it has answered one read with `request` with 200, it MUST answer 404 to a read with `received`. |

| Member | Meaning |
| --- | --- |
| `status` | `active`, `revoked`, or `expired`. |
| `question` | The question the person approved. |
| `purpose` | The use the person approved, in the company's words. |
| `askBy` | `null` when the person chose to keep the answer current. A time when they chose to share once. |
| `answer` | The current answer, or `null`. |

An answer has three members.

| Member | Meaning |
| --- | --- |
| `text` | The answer. One line of plain text of at most 1000 Unicode code points. |
| `version` | It MUST start at 1. It MUST rise each time a new text takes effect, and MUST NOT go down. A new text MUST take the next number even after a time with no answer. It can rise by more than 1 between two reads. Under keep current, a higher number does not show that the person saw the text. |
| `useBy` | The company MAY use this text until this time unless section 4 requires earlier deletion. The company agent MUST compare it with its own clock. |

`answer` is `null` in three cases.

- `status` is `active`, and the person has nothing to share now.
- `status` is `revoked`. The person ended the permission.
- `status` is `expired`. The permission was to share once, and its time is over. When it returns `expired`, the personal agent MUST set `answer` to `null`.

**The use time.** Each read that returns an answer MUST return a new `useBy`: the time the personal agent answers plus `stopWithinSeconds`, or `askBy` if `askBy` is a time and is earlier. These rules hold whether the person shares once or keeps the answer current. A company agent that stops reading stops using the text within `stopWithinSeconds` of its last read.

**Share once.** The person shares one text. The personal agent MUST NOT replace it on its own. Only the person changes it: they can edit it, and the edited text is the next version, or set it aside, and then `answer` is `null`. `askBy` is the time they first approved it plus `lastsSeconds`. A company agent MAY read as often as it likes before then, so a failed attempt loses nothing. From `askBy` on, `status` MUST be `expired`, unless the person has revoked the permission. A revoked permission MUST stay `revoked`.

**Keep current.** `askBy` is `null`. The personal agent MAY write a new version without anyone asking for one. The new version takes effect when the person approves it, or without approval if they turned off seeing each new text first (section 5, rule 10). The company agent sees it at its next read answered with 200.

**A read never writes.** A read returns what the personal agent holds when it answers. The personal agent MUST NOT write a new answer because of a read. A text the person approves MUST take effect at once. Any other text takes effect on the personal agent's own clock, under the rules of section 5.

The personal agent MUST send a 200 that has one shape. Its body is a JSON object. The company agent MUST read the body as JSON, whatever media type the response names. `status` is one of its three values. `question` and `purpose` are strings. `askBy` is `null` or a time. `answer` is `null` or an object whose `text` is a line as defined above, whose `version` is a whole number of at least 1, and whose `useBy` is a time. When `askBy` is a time, `useBy` is not later than it.

A company agent MAY choose how often it reads. To go on using an answer, it needs one read that returns it before each `useBy`. Its own scheduler can do this with no person and no browser present.

## 4. What the company agent does

### Connecting

A company agent MUST NOT act on a return in any browser session other than the one that holds that `request`, and MUST NOT act on a return more than once. A return in any other session MUST do nothing. A browser session is the company's own way to know the same browser again, such as a cookie it sets when the person chooses to connect. The browser comes back from another site, so a cookie marked `SameSite=Strict` would not come with it. Once the company agent has acted on a return, a later one MUST do nothing, also while the first read is still being sent again.

The company agent MUST compare `iss`, character by character, with the origin of the personal agent to which it sent that request, written as section 3 says. A return that has no `iss`, has it twice, or has another value MUST do nothing.

The company agent takes `iss`, `request` and `permission` from the returning browser and MUST NOT take anything else: never a text, a status, or a decision. A return in which `request` or `permission` is given twice, or is not shaped as section 1 says, MUST do nothing.

Any other return with no `permission` means the person did not share. The attempt is over.

A return with `permission` is not yet a yes. The company agent MUST read that permission with `request` set to the handle it kept.

| That read is answered with | What the company agent MUST do |
| --- | --- |
| a 200 with `status` set to `revoked` or `expired`, regardless of the other members | Tie the permission to the account the request named. The attempt has succeeded, but the permission is already over. Apply the rules for that status under "Holding an answer". |
| a 200 with `status` set to `active` that keeps this contract | Tie the permission to the account the request named. Treat the body as any other read. The attempt has succeeded. |
| 404 | Drop the id. The attempt is over. |
| anything else, or nothing | Send the same read again, after a pause of at least one second. A 401 is first answered as for any read, with a new token and one more try at once. |

Until the attempt has succeeded, this table alone says what the company agent does with a reply. The table under "Holding an answer" starts to apply only then.

At `decideBy` on the company agent's own clock, an attempt that has not succeeded is over. The company agent MUST stop, drop the handle and any id that came with it, and ignore any reply that arrives later. A person who wants to connect starts again.

One case leaves something behind. If the personal agent answers the first read just before `decideBy` and the reply is lost, it holds a permission that the company agent has dropped. That permission gives nothing away. The person can see in their history that it was never read again, and can end it. A new yes for the same question, account and purpose ends it too (section 5, rule 5).

### Holding an answer

A company agent tracks one of five local states for each connection.

| State | Meaning |
| --- | --- |
| `none` | It has no connection. |
| `active` | It holds an answer and MAY use it. |
| `expired` | It holds no answer because the text ran out, the permission expired or recovery lost the active answer. |
| `cleared` | The latest read said the person has nothing to share. |
| `revoked` | A read said the permission is revoked. |

A read, the clock or recovery as described below can change the state.

For each connection it keeps, a company agent MUST remember two more facts across restarts and after it deletes a text. One is whether the permission is over. It is over once a read returns `revoked` or `expired`. A company agent MUST NOT read a permission that is over. The state `expired` alone does not say so, because an answer can also run out while the permission stands. The other is the highest version it has kept, or 0. The company agent MUST carry it as `received` in every read after the attempt to connect has succeeded.

| What happens | State after | What the company agent MUST do |
| --- | --- | --- |
| A read returns `active` with an answer. | `active` | Keep `text`, `version`, and `useBy` in place of whatever it held. |
| A read returns `active` with `answer` set to `null`. | `cleared` | Delete the answer it holds right away, even if its `useBy` has not come. |
| A read returns `revoked`. | `revoked` | Delete the answer it holds right away. Never read this permission again. |
| A read returns `expired`. | `expired` | Delete the answer it holds right away. Never read this permission again. |
| The clock reaches the `useBy` of the answer it holds. | `expired` | Delete the answer. Use nothing until a read returns one. |
| A read gives no usable response. | unchanged | Nothing. The answer it holds stays usable until its `useBy`. It MAY read again when it chooses, and it MAY stop reading a permission that keeps answering 404. |

The company agent MUST handle a `useBy` that has already come when its answer arrives by the clock rule at once.

A request or a read gives no usable response in four cases.

- The connection fails or times out, for the token request or for the request or read itself.
- The token request is refused.
- The reply has a status code other than 200 for a read, or 201 for a request. A 401 is the one exception. The company agent MUST throw its token away, get a new one, and send once more, however new the old token was. If that second try does not succeed either, it gave no usable response.
- A 200 or a 201 breaks this contract. The company agent MUST ignore all of such a reply, its `useBy` included.

While an attempt to connect has not yet succeeded, the table under "Connecting" decides what the company agent does, in place of the table and the list above.

A company agent MUST look at `status` first. When it is `revoked` or `expired`, that settles the read. The company agent MUST NOT let anything else in the body change the result, not even whether the rest has the shape of section 3. Otherwise a 200 breaks this contract in three cases: it lacks the shape of section 3, its `version` is lower than the version the company agent holds, or its `version` is the same and its `text` differs. A 201 breaks this contract when `request` is not a handle as section 1 defines one, or `decideBy` is not a time.

Of a text, a company agent MUST check that it is a line of at most 1000 code points, and MUST NOT refuse a reply for any other property of the text. Rule 4 of section 5 is the personal agent's to keep. So is the match of `question` and `purpose` with what the company asked. A difference there MUST NOT make a company agent refuse a reply.

Once a company agent has deleted an answer, it holds no version to compare with the next answer. Any version can come next. The highest version it has kept still determines `received`.

`revoked` is final. A company agent MUST NOT let anything it receives later change it.

A company agent MUST send only one read at a time for a permission. A reply that arrives after a later read was answered could otherwise undo it.

A company agent MUST ignore any member of a response that this contract does not name.

### Deleting an answer

The deletion time for a held answer is the first of these events.

- The company agent accepts a different version in its place.
- The company agent accepts `active` with no answer.
- A read settles the permission as `revoked` or `expired`.
- The company agent's clock reaches the held answer's `useBy`.

A usable read of the same answer replaces its `useBy`. An unsuccessful read leaves that time unchanged. After deletion, a new usable read of a permission that still stands can supply the same version again.

A copy is the answer or any part the company keeps from it, including a preference it extracts or a representation it can decode. Each copy belongs to the permission and version that supplied it. Identical words in a later read or another permission do not excuse keeping a copy due for deletion.

A copy held for the company by a service provider counts as the company's copy. The company MUST use only providers that let it meet the rules on deletion, backups and recovery.

Every copy outside the isolated backups described below is an operational copy. This includes copies in databases, journals, temporary files, logs, queues, caches, indexes and replicas. A copy remains until neither the company nor its providers can recover its content from that copy using the records and keys they retain. Hiding a row while its text remains readable in a journal leaves a copy.

At deletion time the company agent MUST stop using the answer. At the same time the company MUST stop all other use of the answer, including work already under way. The company MUST prevent a queued or repeated operation from putting the old answer back into use.

At deletion time the company agent MUST delete its operational copies. The company MUST delete all other operational copies at the same time. The only exception to this timing is for a store that is unavailable or a replica that has fallen behind.

In that case the company MUST block access to the affected copies from deletion time except to remove them. The company MUST remove the copies as soon as the store allows it, before any return to service.

Before using a store, the company MUST document a finite limit on that delay, measured from deletion time. The company MUST meet that limit even if the store never returns to service.

### Backups and recovery

Only a copy already in an isolated backup at deletion time qualifies for this exception. The company MAY retain it solely for disaster recovery. The company MUST restrict access to people and processes authorized to restore the data or test recovery, and only for those tasks. A standby that can serve requests or run ordinary jobs is operational storage.

Before backing up an answer, the company MUST record a finite maximum retention period in its backup policy. The period starts when the copy first enters backup storage. By the end of that period the company MUST delete that copy and every copy made from it, including test restores. The company MUST NOT restart the period by copying, updating or restoring a backup.

The company MUST NOT use a restore to renew a permission or extend an answer's `useBy`. Before returning a restored store to service, the company MUST check its contents against current records that did not roll back with it. The company MUST apply intervening deletions, elapsed `useBy` times and the original backup retention limits before any request or background job can use the data.

To resume a connection after a restart or restore, the company agent MUST establish the permission id, whether the permission ended, the highest version it kept and which answer, if any, it can still use. The company agent MUST preserve that highest version and whether the permission ended. The company agent MUST NOT read an ended permission, even to check whether it ended.

If the current records show a held answer but its text is missing or cannot be verified against those records, the company agent MUST treat the loss as a local `useBy` expiry. The company agent MUST delete any unverified text. Only a new usable read can supply text.

If the current permission facts cannot be established, the company agent MUST abandon the connection. This can happen if a crash leaves the outcome of a read unknown. The company agent MUST NOT read the old permission or resume a saved attempt. The company MUST apply the deletion rules above to all affected copies, including restored data and preferences extracted from them, as soon as recovery finds the loss. After abandonment the company agent has no connection (`none`). Abandonment sends no message and does not mean the person revoked permission. The person can choose to connect again.

### Other limits on use

These rules bind the company.

- It MUST use an answer only for the purpose the person approved.
- It MUST NOT hand an answer to another company. The person said yes to this company and to no other. A service the company pays to run its own agent, such as a hosted model, is part of that agent. A service that uses the answer for its own ends is another company.
- An answer is a preference. The company MUST NOT treat it as a statement about safety, such as an allergy.

## 5. What the personal agent does

A company agent cannot check these rules from the outside. The person relies on them.

### For every permission

1. **The person decides, on their own agent's screen.** The screen MUST show which company is asking, by the name the personal agent was given. It MUST show the company's question, its purpose, and the account that will receive the answer, each as plain text. It MUST show the exact text that would be sent, whether it is shared once or kept current, how long a text stands, and how long the company may go on using the text after the person stops sharing. Rules 5 and 10 each add a term to these. Share once MUST be the choice until the person changes it. The personal agent MUST treat only what the signed-in person does on that screen as a decision. Opening the screen is not one, and neither is a request that another website makes the browser send. When the browser sends `Sec-Fetch-Site`, the personal agent MUST use it to distinguish the screen’s own posts from another site’s. Under `Referrer-Policy: no-referrer`, Chrome sends `Origin: null` with the screen’s own posts. For an already signed-in person, where a browser sends no `Sec-Fetch-Site`, the personal agent MUST rely on its own per-session check. The personal agent MUST tell the browser never to show the screen inside another page. The personal agent MUST protect in the same way every other screen on which the person approves a text, removes something, puts it back, sets the answer aside or stops sharing. The personal agent MUST count a decision at most once. It MUST NOT count a decision for any text or terms other than those the screen showed at that moment. It MUST NOT count a decision made at or after `decideBy`. After a press, the next screen can show another text or other terms. The personal agent MUST NOT count the second press of a double click as a decision on those. The personal agent MUST NOT create a permission in any other way.
2. **A request gives nothing.** Until the person says yes, the personal agent MUST NOT make a permission or give the company a text. After a no, or after silence, the personal agent MUST NOT create a permission. The personal agent MUST remove a permission whose first read it has not answered with 200 by `decideBy`. It MUST NOT bring back the older permission that the yes ended, and what the person removed stays removed (rule 5). A screen for a request that is over, or that never existed, MUST say only that there is nothing to decide. One case is different. A browser shows only the reply to the last press, so after a yes the person can lose the way back to the company. When the browser session that said yes sends the same yes again, as in a double click, the personal agent MUST send the browser back again (section 3). After any other press or visit in that session for the same request, the personal agent MUST say that the person already shared an answer, and offer the way back. Neither counts as another decision. Both end when the company has read the new permission, when the person stops it, when rule 5 ends it or at `decideBy`.
3. **The first text is one the person saw.** Version 1 MUST be exactly the text the person approved, edits included. Until the company agent has said that a text the person approved arrived, the personal agent MUST NOT let a text take effect unless the person approves it. If that never happens, for example because version 1 was set aside before it arrived, the personal agent MUST ask the person to approve a new text.
4. **Nothing else leaves.** An answer MUST NOT carry any excerpt of the notes or conversations it was written from, or anything that would let the company look them up. What the person chose to leave out MUST NOT be sent, and the fact that something was left out MUST NOT be sent either. An answer MUST NOT hold any character that a screen can leave out when it shows the text, such as U+200B or U+E0041. The person could not be sure of having seen it. These are the characters Unicode marks Default_Ignorable_Code_Point.
5. **One company, one question, one purpose.** Anything else MUST be a new request and a new yes. A change to either period MUST also be a new request and a new yes.

    The personal agent MUST keep at most one permission active for the same company, account, question and purpose. Two accounts, questions or purposes are the same when they are equal, code point by code point, once all white space (section 3) is taken out. A screen does not show every difference in white space. A company with two client ids counts as two companies. The personal agent MUST name on the screen the active permission that a yes would replace. That is one of the terms (rule 1). When the person says yes, the personal agent MUST end that permission in the same step, as if the person had revoked it. If the screen is no longer right about the permission that a yes would replace, or if more has to stay removed than when the screen was made, the personal agent MUST NOT count the yes. It MUST then show the person the screen as it is now. The personal agent MUST say in the history that a new yes ended the older permission.

    The yes also reaches the open requests for the same company, account, question and purpose that came before this one. The personal agent MUST end each of them in the same step. A company agent that starts again can have dropped the earlier request. It would ignore a yes to that one, and the yes would still end the permission that the company uses.

    What the person removed from the last permission for the same company, account, question and purpose MUST stay removed from the new one. The same holds for what the last one took over from an earlier one, and for each text that the person refused (rule 10). The last permission is the one that the person's latest yes made, also when it has ended, when rule 2 removed it, or when the store has lost it (rule 15). Rule 6 says when a removal ends, and rule 10 says when a refusal ends.
6. **A removed sentence stays removed.** When the person removes a sentence, what it says MUST be left out from that moment. On the decision screen, removing a sentence counts only when they say yes. A sentence removed before sharing MUST NOT be in version 1. When the person removes a sentence from a text already shared, the text without it MUST take effect at once, as a text the person approved. The personal agent MUST make that text from the last one alone. The new text MUST NOT say anything that the last one did not. If the personal agent cannot make that text, it MUST set the answer aside. A text MUST NOT say what was removed, however it is worded and whatever it later comes from, until the person ends the removal. They end it when they approve a text into which they typed it, or when they put it back on their own agent's screen. On the decision screen, putting it back counts only when they say yes. Nothing else ends it, and approving a text that the personal agent wrote does not. The personal agent MUST check each new text against what is still removed before the text takes effect. The company agent gets the changed text, or `answer` set to `null`, at its next read answered with 200. The personal agent MUST NOT tell it that a sentence was removed. An answer sent just before can still be on its way, and the company MAY use it until its `useBy` unless section 4 requires earlier deletion. So a removal reaches the company within `stopWithinSeconds`, as a stop does.
7. **Stopping is immediate.** From the moment the person revokes a permission, every read of that permission that the personal agent answers with 200 MUST return `revoked` with no answer. An answer sent just before that moment can still be on its way. Its `useBy` was set before the person stopped. If the person tries to stop a permission that has already ended, or that rule 2 removed, while a newer one for the same question goes on (rule 5), the personal agent MUST tell them that nothing was stopped, and lead them to the newer one.
8. **A history for the person.** The personal agent MUST record each request and what the person decided, which company read, when, which version it was sent, and which version it said had arrived. It MUST record each new version and when it took effect, each text it held back, and each revocation. The personal agent MUST let the person read it, and read the text of every version.
9. **Tokens last as promised.** The personal agent MUST accept a token until its `expires_in` seconds have passed.

### Under keep current

Rules 10 to 14 apply only when the person chose to keep the answer current.

10. **What keep current means.** The person approves the question, the purpose, the first text, and this: the personal agent MAY write later versions. The text that rule 6 asks for after a removal does not count as a version the personal agent writes. A version the personal agent writes
    - MUST be built only from what the personal agent holds that answers the question,
    - MUST leave out everything the person removed (rule 6),
    - MUST be one line, as section 3 defines it,
    - MUST take effect no sooner than `lastsSeconds` after the version before it took effect, whoever wrote that one, unless the person approves it (rule 11), and
    - MUST NOT take effect until the person has seen that exact text and approved it, unless the person chose otherwise on the decision screen.

    The personal agent MUST show this choice on the screen, as one of the terms (rule 1). Seeing each new text first MUST be the choice until the person changes it. The screen MUST say that, if the person turns this off, the company can read a text that the person has not seen. The personal agent MUST NOT tell the company whether the person turned it off, or that a text waits.

    While there is a current version, the personal agent MUST NOT ask the person to approve a text until that text is due and the company agent has said that the current version arrived. The personal agent MUST NOT ask again sooner than `lastsSeconds` after it last asked, whatever the reason was then. These two limits do not cover a text that rule 3 or 15 makes it ask about, or one that waits only because of rule 12.

    When the person refuses a text, the current one stays. The refusal ends only when the person later does one of these, for the same company, account, question and purpose as the refused text (rule 5):
    - They type that text and approve it.
    - They approve it on the decision screen for a request, even if that request is older than the refusal.
    - They approve it when the personal agent asks about it because of rule 15.
    - They remove a sentence, and what is left is that text (rule 6).

    Until the refusal ends, the personal agent MUST NOT let the refused text take effect or ask about it again. While the refusal has not ended and what the answer may say has not changed since the refused text was written (rule 11), the personal agent MUST NOT ask about another text or let another version that it writes take effect. Both limits also hold when rule 3 makes it ask. Neither covers the text that rule 15 makes it ask about, even if the person refused that text. The personal agent MUST count a refusal also when the text no longer waits or the permission has ended. Until the refusal ends, the personal agent MUST count it also for a newer permission for the same company, account, question and purpose (rule 5), whether the yes to that one came before the refusal or after it. If the person refuses a text that the company can already read, the personal agent MUST tell them so. The person can read every version in their personal agent, and can stop sharing at once.
11. **When a new version is written.** The personal agent works on its own clock. It MUST compare what the answer may say now with what the current version was written from, without calling its model. What the answer may say is what the personal agent holds that answers the question, less what the person removed. If nothing has changed, the text and the version MUST stay the same, and the model MUST NOT be called. If something has changed, it MAY write a new text. If that text equals the current one, the text and the version MUST stay the same too. It MAY write a text before the text is due. The text MUST NOT take effect unless all of these hold: it is due, rules 3, 10 and 13 let it, and, while there is a current version, the company agent has said that version arrived. The personal agent MUST NOT start any of this because of a read. A text the person approves themselves MUST take effect at once, whatever the company agent has said and however long ago the last version took effect. The wait of `lastsSeconds` MUST start again from it.
12. **Unsure means ask.** If the person typed words of their own, or the personal agent cannot be sure that an edit carries forward or that a new text leaves out everything removed, it MUST NOT let any new text take effect. It MUST show the person the text it would have sent, and wait. A new version MUST NOT then take effect unless the person approves it. Where the personal agent could not be sure about a removal, that approval takes the place of the check in rule 6. It ends no removal. The personal agent MUST NOT let anything about this reach the company. Rules 6 and 14 come first, also for a text that waits as rule 10 says. The personal agent MUST NOT keep a waiting text that says something the person removed. If nothing is left that the answer may say, the personal agent MUST drop a waiting text and set the answer aside (rule 14).
13. **One new version at a time.** A new version MUST take effect in one step. That step MUST succeed only if, at that moment, the permission is still `active`, the version the text was written from is still the current one, and nothing was removed since. Two writers at the same moment MUST give at most one new version. If the person stops sharing while a text is being written, the step MUST fail, and the personal agent MUST NOT give that text to the company. If the person approves a waiting text and it does not take effect, the personal agent MUST tell them that it was not sent, whatever the reason was. The personal agent MUST drop a text that can no longer take effect.
14. **Nothing left is not trouble.** If the personal agent finds nothing left that the answer may say, it MUST set the answer aside, and reads MUST return `active` with `answer` set to `null`. The permission MUST stay. If something later appears that the answer may say, a new version MAY follow, as rule 11 says. When the person sets the answer aside themselves, a new version MUST have the person's own approval. While the answer is set aside, whoever did it, there is no current version. A text written then can take effect only while there is still none (rule 13). The personal agent MUST NOT answer `active` with no answer because of its own trouble. If it cannot tell, it MUST fail the read with a 5xx. The company agent keeps its text until its `useBy`.

### After a restore

Rule 15 applies to every permission.

15. **A restore does not undo a stop or a removal.** The store is where the personal agent keeps permissions and answers. It can come back as an older copy, for example after a disk fails. The personal agent MUST NOT let that copy undo a stop, a removal or an answer set aside. The personal agent MUST keep a record in a place that restoring the store does not change. In it the personal agent MUST keep each request that the person decided on or that rule 5 ended. For each permission it MUST keep
    - its company, account, question and purpose,
    - whether and when it ended as rule 5 or rule 7 says,
    - what the person removed, also when no text could be made without it, until the removal ends (rule 6),
    - each text that the person refused, with what it was written from, until the refusal ends (rule 10),
    - whether the answer is set aside now, and whether the person or the personal agent did that, and
    - the highest version.

    The personal agent MUST write each change to the record before it changes the store. It MUST also record a stop, a removal, a refusal or an answer set aside when the store has lost the permission. A newer copy of the store can bring that permission back. The personal agent MUST answer each read from the store and the record together. The first of these that holds decides:
    - If the store has a change that belongs in the record and is not there, for example because the record is lost, the personal agent MUST NOT answer, except with a 5xx. A removal or a refusal that has ended need not be there, and it stays ended when an older copy of the store still has it. If the personal agent cannot tell an ended one from a lost one, it MUST treat it as lost.
    - If the store does not know the permission, if rule 2 removes it or if section 3 calls for a 404, the personal agent MUST answer 404.
    - If the record says that the permission ended, and `askBy` had not come by then, `status` MUST be `revoked`.
    - If `askBy` has come, `status` MUST be `expired`.
    - If the record says that the answer is set aside, `status` MUST be `active` and `answer` MUST be `null`.
    - If the store lacks the highest version, the personal agent MUST fail the read with a 5xx.

    While the store lacks the highest version, the text it has can be an old one. For rule 13, the last version that the store has is then the current one. The personal agent MUST NOT let a text of its own take effect then. While the permission is active and its answer is not set aside, it MUST ask the person to approve a text that says nothing they removed, or to set the answer aside. When the person removes something then, the personal agent MUST set the answer aside, in place of the text that rule 6 asks for.

    When a text takes effect, the personal agent MUST give it a version above the highest one in the record. The personal agent MUST treat each request in the record as decided. When rule 5 ends an older permission, the personal agent MUST also end one that only the record knows. The screen cannot name that one, and the yes still counts.

    The record does not bring back a permission that the store has lost, or one whose first read it has lost. The company's next read of it gets a 404, and the company stops using its text by `useBy` (section 4). A new request can connect the person again. Everything else in the store, the history included, can be as old as the copy. The personal agent then no longer knows when it last asked the person, so it can ask again before `lastsSeconds` have passed.

### What the company can see

After a yes, the browser returns a permission id. The company agent confirms the connection with the first usable read (section 4). A read shows the sharing mode, the status of the permission and any current answer with its version and time limit (section 3). The protocol sends no notice that the person edited or removed a sentence, or that a text waits for them. A company that has seen two versions can compare them and infer what changed.

## 6. Transport

- Deployments MUST use HTTPS, for the personal agent's origin and for the company's return address. A company agent MUST refuse an origin that is not HTTPS, unless its host is a loopback address: an IP address from `127.0.0.1` to `127.255.255.255`, or `::1`. A name is not one, `localhost` included, because a name can be made to point elsewhere. The recorded examples and the local demo use loopback HTTP.
- A company agent MUST NOT follow a redirect from `/openangel/token`, `/openangel/permissions`, or `/openangel/permissions/{id}`. A redirect could carry its token or its secret to another host. The two browser steps are ordinary navigations.
- The company agent MUST send a request to `/openangel/permissions` as `application/json`. The personal agent MUST send a 201 from it, and a 200 from `/openangel/permissions/{id}`, as `application/json`.
- A response from any OpenAngel path MUST NOT be stored in an HTTP cache. The personal agent MUST send `Cache-Control: no-store` on each.
- The personal agent MUST send `Referrer-Policy: no-referrer` on every response from `/openangel/connect/{request}`, including a redirect to sign-in and an error. The personal agent MUST prevent framing of every HTML page it serves there, including an HTML error page (section 5, rule 1). The personal agent MAY omit framing headers on redirects and non-HTML errors.
- A status code other than 200 or 201 from the two permission paths carries its meaning in the code. Its body MUST be a problem detail (RFC 9457) for a human to read.
- A time has one form: `2026-12-02T12:00:05Z`, or with one to three digits after the seconds, `2026-12-02T12:00:05.250Z`. It is in UTC, with a capital `T` and a capital `Z`, a date that exists, and seconds from 00 to 59. RFC 3339 allows this form among others. Any other form is not a time: more digits, an offset such as `+00:00`, or a small `z`. A time has come once a clock reads that time or later.
- A company agent MUST judge `useBy` and `decideBy` by its own clock. So every period in this contract holds only as closely as the two clocks agree. In a deployment each side MUST keep its clock within 30 seconds of true time, so that the two agree to within one minute, and a company MUST NOT ask for a period shorter than one hour. Shorter periods are for tests on one machine.

## 7. Not in 0.2

- **Registering.** A company getting its client id and its secret over the wire, or a personal agent getting a company's name and return address that way.
- **More than one person.** A personal agent serves one person. One that served several would have to tie each request to one of them.
- **A hint to read now.** A company learns that the person stopped sharing, or that a new version exists, at its next read answered with 200. If it does not read, its `useBy` still passes, and it stops using the text without learning why. Nothing is pushed to the company.
- **Every script.** Some scripts and many emoji need joiners or variation selectors. Rule 4 of section 5 keeps those out of an answer, so a text that needs them cannot be shared yet. A company that needs joiners or variation selectors in `question`, `purpose` or `account` cannot ask yet.
- **Other formats.** For example, ranking a company's menu items.

## 8. Security considerations

This section is informative. It adds no requirement.

- A token names one company and works for that company's requests and permissions only (section 2). It works until its `expires_in` seconds have passed (section 5, rule 9).
- A permission id and the handle of a request are made so that they cannot be guessed (section 1). A read of an id that is unknown, belongs to another company, or fails the query rules gets the same 404 (section 3).
- The permission id reaches only the browser that decided. The company agent acts on a return once, and only in the browser session that holds the request (sections 3 and 4).
- A return names the personal agent that sent it. The company agent compares that name with the personal agent it asked, and a return from another one does nothing (sections 3 and 4). OAuth calls the problem behind this a mix-up ([RFC 9700](#informative-references), section 4.4).
- Only what the signed-in person does on the personal agent's screen is a decision. The personal agent tells the screen's own posts from another site's with `Sec-Fetch-Site`, or, for an already signed-in person, with its own per-session check where the browser sends none (section 5, rule 1). The screens on which the person approves a later text, removes something, puts it back, sets the answer aside or stops sharing have the same protection.
- A decision counts once, for the exact text and terms the screen showed, and only before `decideBy` (section 5, rule 1).
- A company writes its own question. It can word one so that the model that drafts the answer adds something that does not answer it. The person sees the first text, and also each new text that the personal agent writes unless they turned that off (section 5, rules 1 and 10).
- One permission is active for one company, account, question and purpose. So a stop or a removal reaches every answer that the company can still read on that account for that question and purpose (section 5, rule 5). A question or a purpose that differs by one word is another one, with its own permission. So is one with a letter that only looks the same, and so is one from a second client id of the same company.
- A stop, a removal, a refusal and an answer set aside outlast a restore of the personal agent's store, as long as the record does not go back with it (section 5, rule 15).
- A deployment uses HTTPS for both the personal agent's origin and the company's return address. A company agent refuses any other origin unless its host is a loopback address (section 6).
- A company agent does not follow a redirect from the token and permission paths, so a redirect cannot carry its token or secret to another host (section 6).
- A response from an OpenAngel path is not stored in an HTTP cache, and the personal agent sends `Cache-Control: no-store` on each (section 6).
- Every response from the decision screen carries `Referrer-Policy: no-referrer`, and its HTML pages prevent framing (section 5, rule 1; section 6).
- A line in `question`, `purpose` and `account` holds no character Unicode marks Default_Ignorable_Code_Point and no character that only changes the direction of text, so the person sees what was sent (section 3). An answer holds no character a screen can leave out (section 5, rule 4).
- A personal agent can limit open requests per company. A successful request after a 429 does not tell the company whether the person said yes, said no or let a request expire (section 3).
- The two sides keep their clocks within 30 seconds of true time (section 6).
- A company agent cannot check the rules of section 5 from outside, and the person relies on them (section 5).

## 9. Privacy considerations

This section is informative. It adds no requirement.

- A read shows the company the sharing mode and the permission's current status. It also shows the answer, if any, its version and when the company has to stop using it. A read can skip versions that changed between reads (sections 3 and 4).
- The answer carries no excerpt of the notes or conversations it was written from. The personal agent leaves out what the person excluded and sends no notice of an exclusion, edit or removal (section 5, rules 4 and 6).
- The company can infer changes by comparing versions it has seen. Removing a sentence cannot undo an earlier disclosure (section 5, last paragraph).
- When the person says yes again for the same question, account and purpose, a read of the older permission returns `revoked`. It does not say why (section 5, rule 5).
- After a no, the company learns that the person said no, because the browser comes back without a permission. If the person leaves without deciding, nothing comes back (section 3).
- After a stop, every read the personal agent answers with 200 returns `revoked`, and such a read tells the company. A read that fails tells it nothing, and a company that never reads again is never told why its text ran out (section 4; section 5, rule 7; section 7). Its use of the text has a limit of its own. Every `useBy` the personal agent sent before the stop is at most `stopWithinSeconds` after the stop, and an answer sent just before can still be on its way. So the company stops using the text at the read that returns `revoked` or within `stopWithinSeconds` of the stop, whichever comes first, give or take the clock difference that section 6 allows (section 3, the use time; section 5, rules 6 and 7).
- If the person shares once, the company can use the text for `lastsSeconds` and no longer (section 3). Under keep current, the company can read each new version from the moment it takes effect. Before that, the person sees each new text that the personal agent writes, unless they turned that off on the decision screen (section 5, rule 10). When they remove a sentence, the text without it takes effect at once and says nothing new (section 5, rule 6). The personal agent does not tell the company whether they turned it off. The company can guess it from the times at which new versions appear.
- The company is bound to use an answer only for the purpose the person approved, not to hand it to another company, and not to treat it as a statement about safety (section 4). Nothing in the protocol lets the personal agent check this.
- A company deletes operational copies when it replaces or loses the right to use an answer. An isolated backup can retain the text for a finite period. A restore cannot renew permission. The protocol provides no proof of deletion or physical erasure. The value of `received` reports the highest version kept (sections 3 and 4).
- The person has a history of each request, decision, read, version and revocation, and can read the text of every version (section 5, rule 8).
- The record that outlasts a restore holds what the person removed and each text that they refused, at least until that removal or refusal ends. It is as private as the store (section 5, rule 15).
- A note on scope: this document limits what a personal agent builds a text from, when it calls its drafting model, and what a text can say (section 5, rules 10 and 11). It does not say which model writes the text or where that model runs. If the model is hosted, what the personal agent sends to it is outside this document.

## 10. IANA considerations

This document asks IANA for nothing.

## 11. References

### Normative references

- **[RFC2119]** Bradner, S., "Key words for use in RFCs to Indicate Requirement Levels", BCP 14, RFC 2119, March 1997, <https://www.rfc-editor.org/rfc/rfc2119>.
- **[RFC6454]** Barth, A., "The Web Origin Concept", RFC 6454, December 2011, <https://www.rfc-editor.org/rfc/rfc6454>.
- **[RFC6749]** Hardt, D., Ed., "The OAuth 2.0 Authorization Framework", RFC 6749, October 2012, <https://www.rfc-editor.org/rfc/rfc6749>.
- **[RFC8174]** Leiba, B., "Ambiguity of Uppercase vs Lowercase in RFC 2119 Key Words", BCP 14, RFC 8174, May 2017, <https://www.rfc-editor.org/rfc/rfc8174>.
- **[RFC9457]** Nottingham, M., Wilde, E., and S. Dalal, "Problem Details for HTTP APIs", RFC 9457, July 2023, <https://www.rfc-editor.org/rfc/rfc9457>.
- **[UNICODE]** The Unicode Consortium, "The Unicode Standard" (no version: see [proposals/0005](../proposals/0005-the-unicode-version.md)). This document uses the properties White_Space and Default_Ignorable_Code_Point, and rules in sections 3 and 5 depend on them.

### Informative references

Mechanisms this document names without a reference, such as HTTP and its headers, JSON, bearer tokens and Base64, are the subject of [proposals/0008](../proposals/0008-references-for-named-mechanisms.md).

- **[RFC3339]** Klyne, G. and C. Newman, "Date and Time on the Internet: Timestamps", RFC 3339, July 2002, <https://www.rfc-editor.org/rfc/rfc3339>.
- **[RFC9700]** Lodderstedt, T., Bradley, J., Labunets, A., and D. Fett, "Best Current Practice for OAuth 2.0 Security", BCP 240, RFC 9700, January 2025, <https://www.rfc-editor.org/rfc/rfc9700>.
