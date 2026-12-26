# Company agent test interface

The recipient check drives a company agent through this interface to see whether it follows [the OpenAngel contract](../spec/openangel.md). The interface is test tooling. It is not part of the OpenAngel protocol, and a production company agent does not need it.

A company agent under test is one process. It serves one account at the company, and it holds at most one permission with one personal agent.

## Configuration

The check starts the company agent with these environment variables.

| Variable | Value |
| --- | --- |
| `OA_PERSONAL_AGENT_URL` | The origin of the personal agent, for example `http://127.0.0.1:8787`. It has no trailing slash. |
| `OA_CLIENT_ID` | The company agent's client id at the personal agent. |
| `OA_CLIENT_SECRET` | The company agent's client secret. |
| `OA_ACCOUNT` | The line that names the account under test, for example `ana@mail.example`. The company agent sends it as `account`. |
| `OA_LASTS_SECONDS` | The `lastsSeconds` it asks for. |
| `OA_STOP_WITHIN_SECONDS` | The `stopWithinSeconds` it asks for. |
| `OA_LISTEN_ADDR` | The loopback address the company agent listens on, for example `127.0.0.1:4310`. |
| `OA_STATE_PATH` | A file path where the company agent keeps its state. The file may not exist yet. |

The optional [recovery check](#restoring-an-older-state-file) adds `OA_FACTS_PATH`. The question and the purpose the company agent asks with are its own.

The check runs on one machine. This interface sets aside the one-hour minimum of section 6 of the contract: the company agent sends both periods exactly as the variables give them, from 1 to 2592000.

The check gives loopback addresses as IP addresses. With an origin that is neither HTTPS nor a loopback address, the company agent becomes ready as usual, `POST /connect` answers `unreachable`, and it sends nothing.

The company's return address, as the personal agent was given it, is `http://`, the value of `OA_LISTEN_ADDR` as given, and `/return`.

The company agent is ready when `GET /personalization` answers 200. It MUST become ready within 2 seconds of starting. It exits within 1 second of `SIGTERM` and drops any request it had under way.

Every request the company agent sends to the personal agent has one time limit of at most 3 seconds, from the start of the connection to the last byte of the reply.

A company agent under test sends nothing to the personal agent until `POST /connect`, `GET /return`, or `POST /sync` asks it to. That covers token requests as well, when it starts and on any schedule. It keeps no timer for reading. Where the contract says to send a read again, a `POST /sync` asks for it. A company agent in use reads on a schedule of its own (the end of section 3 of the contract); under test the check's syncs take that schedule's place. It does keep time for `useBy` and `decideBy`, as the contract says.

It may keep a token or ask for a new one for each request. After a 401 it asks for exactly one new one.

Every response of this interface is 200 with a JSON object, and arrives within 15 seconds. The check reads the members this document names and ignores any other. The check sends one call at a time, except where a step says otherwise.

## The browser

The check plays the person's browser. It keeps each cookie the company agent sets and sends it back, as a browser does. A company agent ties an attempt to connect to the browser session with a cookie it sets in its answer to `POST /connect`. The cookie has `Path=/` and no `Secure` attribute, and it is not `SameSite=Strict`, which would keep it from coming back with the browser. To act as another browser, the check sends no cookie, or one the company agent never set.

A company agent may refuse a request that neither its own pages nor the check would send, with a status other than 200, and do nothing. A browser says where a post came from in `Sec-Fetch-Site`: a value other than `same-origin` marks a post that another site caused. Where a post carries no `Sec-Fetch-Site`, an `Origin` header that is not `http://` followed by the value of `OA_LISTEN_ADDR` marks it. `Origin` is not to be judged where `Sec-Fetch-Site` is present: a page that asks the browser to send no referrer gets `Origin: null` with its own posts. And any request whose `Host` header is not the value of `OA_LISTEN_ADDR` may be refused. The check sends no `Sec-Fetch-Site` and no `Origin` header, and the `Host` header of each of its requests is the value of `OA_LISTEN_ADDR` as given.

## An attempt to connect

An attempt opens when `POST /connect` answers `started`. It waits first for the browser to come back, and then for its first read to be answered. There is at most one attempt, whatever browser it belongs to. It ends in one of these ways:

- It succeeds: the first read was answered with a 200 that keeps the contract.
- The person did not share: the browser came back without a `permission`.
- The personal agent answered the first read with 404.
- `decideBy` came, by the company agent's own clock. From that moment the attempt is over, with no call needed. The company agent sends nothing more for it, and a reply that arrives later is dropped and changes nothing.
- A later `POST /connect` dropped it.
- The company agent restarted.

`GET /personalization` reports `attempt` as `open` until one of these happens.

## `POST /connect`

The person chose to connect. The request has no body. The company agent first drops any open attempt, and then sends a request for a permission to the personal agent.

| `outcome` | When |
| --- | --- |
| `started` | The personal agent answered 201 with a body that keeps the contract. The response also has `goTo`, the full address the browser must open: the value of `OA_PERSONAL_AGENT_URL`, then `/openangel/connect/`, then the handle, with nothing added. The response sets the session cookie. |
| `unreachable` | The request got no usable response, as section 4 of the contract defines it. No attempt is open. |
| `connected` | The company agent already holds a permission that is not over. It sent nothing, and it dropped nothing. |

A 201 whose `decideBy` has already come is `started`, and `attempt` is `none` at once.

## `GET /return`

The person's browser comes back. The company agent reads three members of the query, `iss`, `request` and `permission`, and no other. A member it does not read changes nothing.

A return is acted on when all of these hold:

- An attempt is open in this browser session and waiting for the browser.
- `iss` comes once and is the origin in `OA_PERSONAL_AGENT_URL`, character by character. The origin has one form for this, with the scheme and the host in lowercase and no default port. The check gives the variable in that form.
- `request` comes once and is the handle the company agent kept.
- `permission` comes at most once and is shaped as section 1 of the contract says. A `permission` with no value is badly shaped.

Any other return is `ignored` and leaves the attempt as it was.

For a return with a `permission`, the company agent sends the first read: one read. If it is answered 401, it gets one new token and sends the same read once more in the same call, with no pause. It sends no third.

| `outcome` | When |
| --- | --- |
| `connected` | The first read was answered with a 200 that keeps the contract. The permission is tied to the account. |
| `not-shared` | The return carried no `permission`. The attempt is over. |
| `refused` | The first read was answered 404. The attempt is over, and the company agent dropped the id. |
| `waiting` | The first read got no usable response. The attempt stays open and waits for its first read. |
| `ignored` | The return was not acted on. Or `decideBy` came before the first read was answered: the attempt is over and nothing was kept. |

## `GET /personalization`

Reports what the company agent holds at the moment the request arrives. It never waits for a read.

```json
{
	"attempt": "none",
	"state": "active",
	"paragraph": "I like Thai curries and noodle soups for lunch.",
	"version": 1,
	"useBy": "2026-12-02T12:00:05Z"
}
```

`attempt` is `open` while an attempt to connect is open, and `none` otherwise.

`state` is one of the five states in section 4 of the contract: `none`, `active`, `expired`, `cleared`, or `revoked`. It is `none` while the agent has no connection, including after it abandons a connection during recovery. When the agent knows a permission ended, it keeps the terminal state until a new connection succeeds.

`paragraph`, `version`, and `useBy` are non-null when `state` is `active`, and `null` otherwise. `paragraph` and `version` are as they were received. `useBy` is the instant that was received, written as section 6 of the contract writes a time. The check compares instants, so `12:00:05Z` and `12:00:05.000Z` are the same answer.

The check sends times in that form, with or without digits after the seconds. A value in any other form is not a time.

## `POST /sync`

Makes the company agent read now. The request has no body. What it reads depends on what it holds.

- An attempt is waiting for its first read. The sync sends that read again, with `request`. The contract asks for a pause of at least one second. It runs from the moment the last try ended, by a reply or by the time limit, and the sync waits out what is left of it. If `decideBy` had already come when the sync arrived, the attempt is over, and the sync goes by what else the company agent holds.
- It holds a permission that is not over. The sync reads it, with `received`. It does so on every sync, whatever the reads before it returned.
- Otherwise the sync sends nothing.

A read that is answered 401 gets one new token and one more try in the same call, as in `GET /return`.

| `outcome` | When |
| --- | --- |
| `updated` | The read returned an answer, and the company agent held none or held a lower `version`. |
| `unchanged` | The read returned the `version` the company agent already held. |
| `cleared` | The read returned `active` with no answer. |
| `revoked` | The permission is revoked. The company agent learned it now or earlier. |
| `permission-expired` | The permission has expired. The company agent learned it now or earlier. |
| `unreachable` | The read gave no usable response, as section 4 of the contract defines it. A first read stays waiting, unless `decideBy` came while it was under way: then the attempt is over. A 404 to a read that is not the first counts here. |
| `refused` | A first read was answered 404. The attempt is over, and the company agent dropped the id. |
| `not-connected` | The company agent has no connection and no pending first read. This includes a connection abandoned during recovery. The agent sent nothing. |

A first read that succeeds reports what any read would: `updated`, `cleared`, `revoked`, or `permission-expired`.

A company agent that holds a permission that is over answers `revoked` or `permission-expired` to every sync, and sends nothing. A later attempt changes that only once it waits for its first read: then the sync sends that read, as the first case above says. While the attempt still waits for the browser, the sync answers as before.

A company agent whose answer was deleted holds none. The same version coming back then reports `updated`.

An answer whose `useBy` has already come when it arrives is reported by its version like any other, as `updated` or `unchanged`. The state is then `expired`, and the text is never written to the state file. Its version counts as kept.

A sync that arrives while a read is under way waits for it, and then sends its own. The personal agent sees two reads, one after the other.

## What the company agent remembers

`received` is the highest version the company agent has kept for the permission it holds, or 0. A new permission starts at 0.

The company agent keeps its state in the file at `OA_STATE_PATH`. It writes the file before it answers any call that changed what it holds. After a completed change and a restart with the same current files, `GET /personalization` reports the same `state` as before, unless `useBy` has passed in the meantime. It also still knows the permission's id, whether the permission is over, and the highest version it has kept.

An attempt to connect that was open when the company agent stopped is over when it starts again.

If a later read was interrupted and the company agent cannot establish the current facts, it abandons the connection under [section 4](../spec/openangel.md#backups-and-recovery). In this interface the state becomes `none` and a sync reports `not-connected`. A failed read whose outcome was recorded before shutdown still follows the ordinary read rules.

By default the state file is text in UTF-8. The checker's optional `--binary-state` flag allows other bytes in this file. In either mode, the main file must contain the answer's exact UTF-8 bytes in one piece while the company agent holds it. The check's texts hold no quote and no backslash, so a file written as JSON passes if it writes every other character as it is.

When the contract says to delete the text, it is gone from the file, and from every other file beside it, before the response to the call that caused it, and within one second of a `useBy` that passes with no call. A company agent that is not running deletes it before it is ready again.

## Restoring an older state file

Only `--check-restores` supplies `OA_FACTS_PATH`. It names a separate file in a second temporary directory. This is one way to test [section 4](../spec/openangel.md#backups-and-recovery). OpenAngel does not prescribe a file layout.

The company agent records the current permission and its state there without the answer text. The file format belongs to the implementation. The record must let the company agent recognize which answer, if any, belongs to that state. Both the current record and the state file survive an ordinary restart.

The checker stops the process and checks the files again. It sets the two directories aside. In fresh directories at the same paths, it restores the earlier active file at `OA_STATE_PATH` and keeps the current file at `OA_FACTS_PATH` unchanged. The recipient must recover from these two files alone. The checker also keeps an unrelated file in each directory to detect accidental removal.

By the time it starts listening, the company agent must remove stale text. It keeps the current permission id and highest version kept. It reports the current state with `paragraph`, `version` and `useBy` all null. Where the current answer is missing it reports `expired` and the permission stays open. A permission that ended stays over.

The next ordinary restart has the same result. On `POST /sync` a live permission uses the current `received`. An ended one sends nothing. Startup itself sends nothing in either case.

## What the check does not see

The check sees the responses of this interface, the requests the personal agent received, and the state file. The recovery check also inspects the current record, both temporary directory trees and the company process’s standard output and error. It does not see how a company uses an answer, whether it hands one on, or whether it treats a preference as a statement about safety.
