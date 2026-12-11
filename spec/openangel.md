# OpenAngel 0.2

OpenAngel lets a company's agent ask a person's own agent a question the person approved. The person's agent holds the answer. That answer is the only personal content that reaches the company.

This document is the contract between the two agents. MUST and MUST NOT have the meanings RFC 2119 gives them.

Recorded exchanges between the two agents, from the token to the last read, are in [`examples/lunch-paragraph/`](../examples/lunch-paragraph/README.md). They do not record every refusal this document describes. The snippets in this document show shapes. The recorded exchanges are the tested truth.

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

Every OpenAngel path sits under the personal agent's origin:

- `/openangel/token`
- `/openangel/permissions`
- `/openangel/permissions/{id}`
- `/openangel/connect/{request}`, the screen where the person decides

A client id, a permission id, and the handle of a request are each made of ASCII letters, digits, `-`, and `_`, at most 128 of them. A permission id and a handle mean nothing to the company agent, and neither can be guessed.

## 2. Getting a token

The company agent proves who it is with the OAuth client credentials grant (RFC 6749, section 4.4) and HTTP Basic (section 2.3.1). The client id and the secret are form-encoded before the Base64 step, as appendix B of RFC 6749 describes, and the personal agent decodes them the same way.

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

The form needs nothing else, and the personal agent ignores any parameter it does not know (RFC 6749, section 3.2). The response always carries `expires_in`. The token identifies the company. It works for that company's requests and permissions, and for nothing else. A refused request has the error body of RFC 6749, section 5.2. A wrong id or secret is `invalid_client` with status 401.

## 3. Asking

A company agent asks in three steps. It sends a request. The person decides on their own agent's screen, and their browser carries the result back. Then the company agent reads the permission, as often as it needs to.

### Sending a request

A company agent sends a request only when the person has chosen to connect their agent in the company's app.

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
| `account` | How the person knows their account at the company, such as the address they sign in with. It MUST name the account that is signed in at the company in the browser where the person chose to connect. That account receives the answer. One line of at most 200 code points. |
| `lastsSeconds` | How long one text stands, in whole seconds, from 1 to 2592000, which is 30 days. If the person shares once, the company may use the text for this long and no longer. If the person keeps the answer current, the personal agent replaces a text no sooner than this long after it took effect. |
| `stopWithinSeconds` | How long the company may go on using a text after the person stops sharing, in whole seconds, from 1 to 2592000. |

`question`, `purpose` and `account` hold no character Unicode marks Default_Ignorable_Code_Point. A screen may leave such a character out when it shows the text, as with an answer (section 5, rule 4). A request that breaks this gets 400.

A line holds at least one character that is not white space, by the Unicode property White_Space. It holds no control character, which is U+0000 to U+001F and U+007F to U+009F, and neither of the separators U+2028 and U+2029. So it has no line break and no tab. It also holds none of the characters that only change the direction of text: U+061C, U+200E, U+200F, U+202A to U+202E, and U+2066 to U+2069. With one of those, a text could show on the person's screen in another order than it was sent.

All five members are required. The company does not propose whether the person shares once or keeps the answer current. The person chooses that.

| Status code | Meaning |
| --- | --- |
| 201 | A new request. `request` is its handle. `decideBy` is when the request ends. The personal agent sets it. |
| 400 | The body is not a JSON object, or a member is missing or breaks a rule above. |
| 401 | The token is missing, unknown, or expired. The company agent gets a new token and sends the request once more. |
| 429 | This company has too many requests open. Nothing started. A request can succeed again once one of them has ended. |

A request that gets no usable response starts nothing. The company agent may send another. A request that no browser is ever sent to gives nothing and ends at `decideBy`. A personal agent can limit how many requests a company has open at once, and it always allows at least one.

### The person decides

The company agent keeps `request` and `decideBy` with the browser session in which the person chose to connect. It sends that browser to `/openangel/connect/{request}` under the personal agent's origin, and adds nothing to that address.

The person decides there, on their own agent's screen (section 5). A signed-in person must be able to submit the decision in a browser with the screen's required headers in effect. How the person signs in to their personal agent is not part of this contract.

When the person has decided, the personal agent sends the browser to the company's return address. It adds `request`, and after a yes it adds `permission`, the id of the new permission.

```
https://bento.example/agent/return?request=r_Jm4tQ9wZc2Hx&permission=p_Vd3nK8sQ2xYb
```

After a no, the browser comes back with `request` alone. If the person leaves the screen without deciding, nothing comes back.

`decideBy` ends the whole attempt, for both sides. From then on a yes does nothing. The personal agent answers the first read of a new permission with 200 only before `decideBy`. A permission whose first read it has not answered that way by then is removed.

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

| Status code | Meaning |
| --- | --- |
| 200 | The permission, as below. |
| 401 | The token is missing, unknown, or expired. The company agent gets a new token and reads once more. |
| 404 | This company has no permission with that id that it may read this way. The response is the same whether the id is unknown, belongs to another company, or fails a rule for the query below. |

Every read carries exactly one of two things in its query. While an attempt to connect has not yet succeeded, it is `request`. After that it is `received`. The personal agent answers 404 to a read that carries neither.

| In the query | Meaning |
| --- | --- |
| `request` | The handle of the request the permission came from. The company agent sends it until one read has been answered with a 200 that keeps this contract. The personal agent answers 404 unless the permission came from that request. |
| `received` | The highest version the company agent has kept for this permission, or 0 when it has kept none. Every later read carries it. The personal agent ignores a number higher than any version it has sent. Until it has answered one read with `request` with 200, it answers 404 to a read with `received`. |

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
| `version` | Starts at 1. Rises each time a new text takes effect, and never goes down. A new text takes the next number even after a time with no answer. It can rise by more than 1 between two reads. Under keep current, a higher number does not show that the person saw the text. |
| `useBy` | The company may use this text until this time. The company agent compares it with its own clock. |

`answer` is `null` in three cases.

- `status` is `active`, and the person has nothing to share now.
- `status` is `revoked`. The person ended the permission.
- `status` is `expired`. The permission was to share once, and its time is over.

**The use time.** Each read that returns an answer returns a new `useBy`: the time the personal agent answers plus `stopWithinSeconds`, and never later than `askBy`. This one rule holds whether the person shares once or keeps the answer current. A company agent that stops reading stops using the text within `stopWithinSeconds` of its last read.

**Share once.** The person shares one text. The personal agent never replaces it on its own. Only the person changes it: they can edit it, and the edited text is the next version, or set it aside, and then `answer` is `null`. `askBy` is the time they first approved it plus `lastsSeconds`. A company agent can read as often as it likes before then, so a failed attempt loses nothing. From `askBy` on, `status` is `expired`, unless the person has revoked the permission. A revoked permission stays `revoked`.

**Keep current.** `askBy` is `null`. The personal agent may replace the text with a new version without anyone asking (section 5). The company agent sees the new version at its next read.

**A read never writes.** A read returns what the personal agent holds when it answers. It never makes the personal agent write a new answer. A text the person approves takes effect at once. A text the personal agent writes takes effect on the personal agent's own clock, under the rules of section 5.

A 200 has one shape. Its body is a JSON object, whatever media type the response names. `status` is one of its three values. `question` and `purpose` are strings. `askBy` is `null` or a time. `answer` is `null` or an object whose `text` is a line as defined above, whose `version` is a whole number of at least 1, and whose `useBy` is a time. When `askBy` is a time, `useBy` is not later than it.

How often a company agent reads is its own choice. To go on using an answer, it needs one read that returns it before each `useBy`. Its own scheduler can do this with no person and no browser present.

## 4. What the company agent does

### Connecting

A company agent acts on a return only in the browser session that holds that `request`, and only once. A return in any other session does nothing. A browser session is the company's own way to know the same browser again, such as a cookie it sets when the person chooses to connect. The browser comes back from another site, so a cookie marked `SameSite=Strict` would not come with it. Once the company agent has acted on a return, a later one does nothing, also while the first read is still being sent again. It takes a `request` and a `permission` from the returning browser and nothing else: never a text, a status, or a decision. A return in which either is given twice, or is not shaped as section 1 says, does nothing.

A return with no `permission` means the person did not share. The attempt is over.

A return with `permission` is not yet a yes. The company agent reads that permission with `request` set to the handle it kept.

| That read is answered with | What the company agent MUST do |
| --- | --- |
| a 200 that keeps this contract | Tie the permission to the account the request named. Treat the body as any other read. The attempt has succeeded. |
| 404 | Drop the id. The attempt is over. |
| anything else, or nothing | Send the same read again, after a pause of at least one second. A 401 is first answered as for any read, with a new token and one more try at once. A 200 that breaks this contract counts here. |

Until the attempt has succeeded, this table alone says what the company agent does with a reply. The table under "Holding an answer" starts to apply only then.

At `decideBy` on the company agent's own clock, an attempt that has not succeeded is over. The company agent stops, drops the handle and any id that came with it, and ignores any reply that arrives later. A person who wants to connect starts again.

One case leaves something behind. If the personal agent answers the first read just before `decideBy` and the reply is lost, it holds a permission that the company agent has dropped. That permission gives nothing away. The person can see in their history that it was never read again, and can end it.

### Holding an answer

A company agent is always in one of five states for a permission.

| State | Meaning |
| --- | --- |
| `none` | It has never received an answer. |
| `active` | It holds an answer and may use it. |
| `expired` | It holds no answer, because the one it held reached its `useBy` or because the permission expired. |
| `cleared` | The latest read said the person has nothing to share. |
| `revoked` | A read said the permission is revoked. |

Only a read or the clock changes the state.

A company agent remembers two more facts, across restarts and after it deletes a text. One is whether the permission is over. It is over once a read returns `revoked` or `expired`. A company agent never reads a permission that is over. The state `expired` alone does not say so, because an answer can also run out while the permission stands. The other is the highest version it has kept, or 0. Every read after the attempt to connect has succeeded carries it as `received`.

| What happens | State after | What the company agent MUST do |
| --- | --- | --- |
| A read returns `active` with an answer. | `active` | Keep `text`, `version`, and `useBy` in place of whatever it held. |
| A read returns `active` with `answer` set to `null`. | `cleared` | Delete the answer it holds right away, even if its `useBy` has not come. |
| A read returns `revoked`. | `revoked` | Delete the answer it holds right away. Never read this permission again. |
| A read returns `expired`. | `expired` | Delete the answer it holds right away. Never read this permission again. |
| The clock reaches the `useBy` of the answer it holds. | `expired` | Delete the answer. Use nothing until a read returns one. |
| A read gives no usable response. | unchanged | Nothing. The answer it holds stays usable until its `useBy`. It reads again when it chooses, and it may stop reading a permission that keeps answering 404. |

A `useBy` that has already come when its answer arrives is handled by the clock rule at once.

A request or a read gives no usable response in four cases.

- The connection fails or times out, for the token request or for the request or read itself.
- The token request is refused.
- The reply has a status code other than 200 for a read, or 201 for a request. A 401 is the one exception. The company agent throws its token away, gets a new one, and sends once more, however new the old token was. If that second try does not succeed either, it gave no usable response.
- A 200 or a 201 breaks this contract. The company agent ignores all of such a reply, its `useBy` included.

While an attempt to connect has not yet succeeded, the table under "Connecting" decides what the company agent does, in place of the table and the list above.

A company agent looks at `status` first. When it is `revoked` or `expired`, that settles the read, and nothing else in the body matters, not even whether the rest has the shape of section 3. Otherwise a 200 breaks this contract in three cases: it lacks the shape of section 3, its `version` is lower than the version the company agent holds, or its `version` is the same and its `text` differs. A 201 breaks this contract when `request` is not a handle as section 1 defines one, or `decideBy` is not a time.

Of a text, a company agent checks that it is a line of at most 1000 code points, and no more. Rule 4 of section 5 is the personal agent's to keep. So is the match of `question` and `purpose` with what the company asked: a difference there is no reason for a company agent to refuse a reply.

Once a company agent has deleted an answer, it holds no version, and any version may come next.

`revoked` is final. Nothing a company agent receives later changes it.

A company agent sends one read at a time for a permission. A reply that arrives after a later read was answered could otherwise undo it.

Three more rules bind the company.

- It uses an answer only for the purpose the person approved.
- It MUST NOT hand an answer to another company. The person said yes to this company and to no other. A service the company pays to run its own agent, such as a hosted model, is part of that agent. A service that uses the answer for its own ends is another company.
- An answer is a preference. It is never a statement about safety, such as an allergy.

A company agent MUST ignore any member of a response that this contract does not name.

## 5. What the personal agent does

A company agent cannot check these rules from the outside. The person relies on them.

### For every permission

1. **The person decides, on their own agent's screen.** The screen shows which company is asking, by the name the personal agent was given. It shows the company's question, its purpose, and the account that will receive the answer, each as plain text. It shows the exact text that would be sent, whether it is shared once or kept current, how long a text stands, and how long the company may go on using the text after the person stops sharing. Share once is the choice until the person changes it. Only what the signed-in person does on that screen is a decision. Opening the screen is not one, and neither is a request that another website makes the browser send. When the browser sends `Sec-Fetch-Site`, the personal agent uses it to distinguish the screen’s own posts from another site’s. Under `Referrer-Policy: no-referrer`, Chrome sends `Origin: null` with the screen’s own posts. For an already signed-in person, where a browser sends no `Sec-Fetch-Site`, the personal agent relies on its own per-session check. The personal agent tells the browser never to show the screen inside another page. A decision counts once, for the exact text and terms the screen showed at that moment, and only before `decideBy`. There is no other way to a permission.
2. **A request gives nothing.** Until the person says yes, there is no permission and no text for the company. A no creates nothing, and so does silence. A permission whose first read the personal agent has not answered with 200 by `decideBy` is removed, as if the person had not decided. A screen for a request that is over, or that never existed, says only that there is nothing to decide.
3. **The first text is one the person saw.** Version 1 is exactly the text the person approved, edits included. Until the company agent has said that a text the person approved arrived, only texts the person approves take effect. If that never happens, for example because version 1 was set aside before it arrived, the personal agent asks the person to approve a new text.
4. **Nothing else leaves.** An answer carries no excerpt of the notes or conversations it was written from, and nothing that would let the company look them up. What the person chose to leave out is never sent, and neither is the fact that something was left out. An answer holds no character that a screen may leave out when it shows the text, such as U+200B or U+E0041. The person could not be sure of having seen it. These are the characters Unicode marks Default_Ignorable_Code_Point.
5. **One company, one question, one purpose.** Anything else is a new request and a new yes. So is a change to either period.
6. **A removed sentence stays removed.** When the person removes a sentence, what it says is left out from that moment. A sentence removed before sharing is not in version 1. When the person removes a sentence from a text already shared, the text without it takes effect at once, as a text the person approved. If the personal agent cannot make that text, it sets the answer aside. No later version says what was removed, however it is worded and whatever it later comes from. The personal agent checks each new text against what was removed before the text takes effect. The company agent gets the changed text, or `answer` set to `null`, at its next read, and is not told that a sentence was removed. An answer sent just before may still be on its way, and the company may use it until its `useBy`. So a removal reaches the company within `stopWithinSeconds`, as a stop does.
7. **Stopping is immediate.** From the moment the person revokes a permission, every read the personal agent answers returns `revoked` with no answer. An answer sent just before that moment may still be on its way. Its `useBy` was set before the person stopped.
8. **A history for the person.** The personal agent records each request and what the person decided, which company read, when, which version it was sent, and which version it said had arrived. It records each new version and when it took effect, each text it held back, and each revocation. The person can read it, and can read the text of every version.
9. **Tokens last as promised.** A token works until its `expires_in` seconds have passed.

### Under keep current

Rules 10 to 14 apply only when the person chose to keep the answer current.

10. **What keep current means.** The person approves the question, the purpose, the first text, and this: the personal agent may write later versions. A version the personal agent writes
    - is built only from what the personal agent holds that answers the question,
    - leaves out everything the person removed (rule 6),
    - is one line, as section 3 defines it,
    - takes effect no sooner than `lastsSeconds` after the version before it took effect, whoever wrote that one, and
    - may be read by the company from the moment it takes effect. The person can read every version in their personal agent from then on, and can stop sharing at once. The person may not have seen it first.
11. **When a new version is written.** The personal agent works on its own clock. It compares what the answer may say now with what the current version was written from, without calling its model. What the answer may say is what the personal agent holds that answers the question, less what the person removed. If nothing has changed, the text and the version stay the same, and the model is not called. If something has changed, it writes a new text. If that text equals the current one, nothing changes either. It may write a text before the text is due. The text takes effect only when it is due, only if rules 3 and 13 let it, and, while there is a current version, only after the company agent has said that version arrived. A read never starts any of this. A text the person approves themselves takes effect at once, whatever the company agent has said and however long ago the last version took effect. The wait of `lastsSeconds` starts again from it.
12. **Unsure means ask.** If the person typed words of their own, or the personal agent cannot be sure that an edit carries forward or that a new text leaves out everything removed, it lets no new text take effect. It shows the person the text it would have sent, and waits. A new version then takes effect only when the person approves it. Nothing about this reaches the company. Rules 6 and 14 come first: a text that says something the person removed is never kept, and a held text does not keep an answer alive when nothing is left to say.
13. **One new version at a time.** A new version takes effect in one step. That step succeeds only if, at that moment, the permission is still `active`, the version the text was written from is still the current one, and nothing was removed since. Two writers at the same moment give at most one new version. If the person stops sharing while a text is being written, the step fails, and the company never sees that text.
14. **Nothing left is not trouble.** If the personal agent finds nothing left that the answer may say, it sets the answer aside, and reads return `active` with `answer` set to `null`. The permission stays. If something later appears that the answer may say, a new version may follow, as rule 11 says. When the person sets the answer aside themselves, a new version needs the person's own approval. The personal agent never answers `active` with no answer because of its own trouble. If it cannot tell, it fails the read with a 5xx, and the company agent keeps its text until its `useBy`.

A company learns three things from all of this: whether the person said yes, whether they share once or keep the answer current, and the text. After a no it knows the person said no, because the browser comes back without a permission. It never learns that a sentence was removed or edited.

## 6. Transport

- Deployments MUST use HTTPS, for the personal agent's origin and for the company's return address. A company agent MUST refuse an origin that is not HTTPS, unless its host is a loopback address: an IP address from `127.0.0.1` to `127.255.255.255`, or `::1`. A name is not one, `localhost` included, because a name can be made to point elsewhere. The recorded examples and the local demo use loopback HTTP.
- A company agent MUST NOT follow a redirect from `/openangel/token`, `/openangel/permissions`, or `/openangel/permissions/{id}`. A redirect could carry its token or its secret to another host. The two browser steps are ordinary navigations.
- A request to `/openangel/permissions` is `application/json`. A 201 from it and a 200 from `/openangel/permissions/{id}` are `application/json`.
- No response from any OpenAngel path is to be stored or cached. The personal agent sends `Cache-Control: no-store` on each.
- The personal agent MUST send `Referrer-Policy: no-referrer` on every response from `/openangel/connect/{request}`, including a redirect to sign-in and an error. Every HTML page served there, including an HTML error page, must prevent framing as required by section 5, rule 1. Framing headers are optional on redirects and non-HTML errors.
- A status code other than 200 or 201 from the two permission paths carries its meaning in the code. Its body is a problem detail (RFC 9457) for a human to read.
- A time has one form: `2026-12-02T12:00:05Z`, or with one to three digits after the seconds, `2026-12-02T12:00:05.250Z`. It is in UTC, with a capital `T` and a capital `Z`, a date that exists, and seconds from 00 to 59. RFC 3339 allows this form among others. Any other form is not a time: more digits, an offset such as `+00:00`, or a small `z`. A time has come once a clock reads that time or later.
- A company agent judges `useBy` and `decideBy` by its own clock. So every period in this contract holds only as closely as the two clocks agree. In a deployment each side MUST keep its clock within 30 seconds of true time, so that the two agree to within one minute, and a company MUST NOT ask for a period shorter than one hour. Shorter periods are for tests on one machine.

## 7. Not in 0.2

- **Registering.** A company getting its client id and its secret over the wire, or a personal agent getting a company's name and return address that way.
- **More than one person.** A personal agent serves one person. One that served several would have to tie each request to one of them.
- **A hint to read now.** A company learns that the person stopped sharing, or that a new version exists, at its next read. If it does not read, its `useBy` still passes, and it stops using the text without learning why. Nothing is pushed to the company.
- **Seeing a version first.** Under keep current, the person may not have seen a version before the company can read it.
- **Every script.** Some scripts and many emoji need joiners or variation selectors. Rule 4 of section 5 keeps those out of an answer, so a text that needs them cannot be shared yet. A company that needs joiners or variation selectors in `question`, `purpose` or `account` cannot ask yet.
- **Other formats.** For example, ranking a company's menu items.
