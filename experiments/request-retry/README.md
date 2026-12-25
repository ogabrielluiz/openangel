# What happens when the first reply goes missing?

A person tries to connect an app. The personal agent opens a request and sends
a 201. The connection drops before the company agent sees the reply. The company
has no link to show. A second click can fail because the first request took
the last slot.

The [open request rule](../../spec/openangel.md#open-request-limits) covers the lost reply.
The retry key and the offer to use it are experimental. Both stay out of the default builds.
The [restart check](#what-survives-a-restart) also kills the company agent
while the reply is in flight.

## Reproduce it

From the repository root, use the pinned Rust toolchain and Python 3.11 or later.

```sh
make retry-check
```

The standard `make check` includes this target. The first run uses the ordinary
personal agent from this checkout. The second uses a separate build with the
`request-retry` Cargo feature. Each run starts
fresh loopback processes, uses fictional data and scripts the owner's choices.
The experimental database format is deliberately incompatible with the normal
one. Use only disposable directories. To rerun just the process tests after
the build, use

```sh
PYTHONPATH=conformance:sdks/python/src python3 -B experiments/request-retry/company_restart.py \
  target/debug/openangel-agent target/retry/debug/openangel-agent
```

To run the first part against the published Draft 6 source and check the other
direction with both Draft 6 company agents, use a checkout with the tag and
Node.js 25 or later. The last two commands take a few minutes.

```sh
six=$(mktemp -d)
git archive v0.2.0-draft.6 | tar -x -C "$six"
(cd "$six" && cargo build --locked --workspace --bins)
make retry-check LEGACY_AGENT="$six/target/debug/openangel-agent"
checker="$six/target/debug/openangel-recipient-check"
trial="$PWD/target/retry/debug/openangel-agent"
"$checker" --work-dir target --agent "$trial" -- "$six/target/debug/openangel-reference-recipient"
"$checker" --work-dir target --agent "$trial" -- node "$six/implementations/bento/src/main.ts"
```

The recipient checker has 32 steps that use the personal agent and 39 that use
scripted replies. Only the first group exercises compatibility with the
experimental personal agent. One of its steps, `declined`, ends with an error. The
Draft 6 checker expects the request handle alone after a no, and the personal agent now
also [names itself](../../proposals/0015-the-return-names-the-personal-agent.md).
Neither Draft 6 company agent asks for retries.
The [company prototype](peer.py) implements the request step only.

The ordinary build also runs a [company agent against a full limit](company_limit.py).
The Rust reference recipient gets no link after a lost 201 or the next 429.
After the person declines one of the earlier requests, the next attempt starts.
To use the Draft 6 Bento app with this checkout's ordinary personal agent
after the commands above, run

```sh
PYTHONPATH=conformance:sdks/python/src python3 -B experiments/request-retry/company_limit.py \
  target/debug/openangel-agent -- node "$six/implementations/bento/src/main.ts"
```

## The lost reply

The [relay](transport.py) reads the entire successful reply from the personal
agent, then closes the company connection without forwarding it. Four requests
are already open. The Rust implementation allows five per company and gives a
person 15 minutes to decide. Both numbers are implementation choices.

| Company and personal agent | What the next attempt does |
| --- | --- |
| Ordinary Python SDK and Draft 6 | The SDK records no attempt. A manual retry gets 429. The lost request counts until its own deadline. |
| Prototype and Draft 6 | The token has no offer. The prototype sends one ordinary request and stops on loss. Starting over can create another request. |
| Ordinary SDK and experimental agent | Ordinary requests keep their existing behavior. Two successful identical submissions create two requests. |
| Prototype and experimental agent | One repeat recovers the same request and original `decideBy`. A new request still gets 429 until the person decides or a request expires. |

In the ordinary run the fifth request starts two minutes after the first
four. The driver drops its reply. Once the first four expire, four new
requests fit and the next gets 429. Only when the fifth reaches its own
deadline does one more fit.

The [checks](check.py) count requests in the owner's history. Losing a reply
and trying again grant no permission. After approval, the company still needs the
browser return and a first read with the matching request. Repeating a creation
after approval or refusal gives the original creation reply. It reveals no
decision, returns no permission and cannot reopen the consent page.

## What survives a restart?

In the first run, the company agent kept the retry key in memory. Killing
it before the 201 arrived and starting over produced two `requested` events
for one click. The [company prototype](peer.py) now lets the app resume that
click explicitly. The app supplies a fresh, private file path for each click
and keeps the original terms and signed-in session in its own store.

```python
start(origin, credentials, terms, action=path, session=session)
```

After an interruption the app can call the same function with `resume=True`.
It uses the same path, session, issuer, credentials and terms. A new click
uses a different path. Omitting both optional arguments still runs the
in-memory comparison.

Before the first keyed POST, the prototype syncs a [private record](pending.py)
containing the key, whether it has renewed after a 401, and an authentication
tag binding those fields to the click. If that POST gets a 401, it updates the
record before it asks for a new token. The record holds no credentials, session,
question, account, answer or permission. After a plain request, or with a
missing or damaged file, there is nothing to resume. A call with a different
session, issuer, credentials or terms stops and leaves the record for the
original click.

Only one worker can hold the file lock. A resume stops if the lock is taken.
A new click waits, because only a resume that came too early can hold its new
file, and that resume finds nothing and lets go. The worker with the lock
empties and syncs the record before it repeats the POST, including during
recovery. A crash after this point can cost the person the retry even if the
POST never left.

When an attempt finishes, it leaves an empty file, so the app cannot start that
click again by mistake. If the file cannot be emptied, the attempt keeps its
result, and a later resume may still use the record once. The app can remove
the file when it retires the click. Use an app-owned directory on a local
filesystem. Keep these files out of backups.

### Restart results

On 23 December 2026 UTC the [process tests](company_restart.py) ran on
macOS with the Python prototype and the Rust personal agent at
[`a2f4431`](https://github.com/ogabrielluiz/openangel/tree/a2f44316c91f1c6bca8a59c088c4d605b469ebf1).
The relay read the complete 201, killed the company process and withheld
the reply. A new process got the original inputs from the fixture. The
fictional question was “Where would you sit?” and the answer was “Under a tree.”

| Case | Expected | Observed |
| --- | --- | --- |
| Resume after the loss | Recover the same handle and deadline without another decision | Two identical 201s, one request, no permission. A scripted yes and a matching first read returned the answer. |
| Also restart the personal agent with its database | The reply survives | The original reply came back. History still held one request. |
| Four workers try to recover the fifth and last request | Only one can repeat the POST | One recovered the request, three stopped. The count stayed at five. |
| Kill the company again during the repeat | No third POST | Two 201s and one request. The next process stopped. |
| Lose the 201, then get a 401 on the repeat | One renewal, then the same key again | 201, 401 and 201 with one key. The original reply came back and history held one request. |
| Renew once after 401, lose the 201, then encounter another 401 or a different profile | No second renewal or fallback | The company stopped on 401. With a plain offer it sent no terms again. |
| Advance the issuer clock by 65 seconds | Even a new token cannot extend the original key | The repeat got 409. A fresh key made with an unused but expired prefix also got 409. The cached bearer still worked on the ordinary path. |
| Lose a plain reply | No repeat | The company stopped before requesting another token. |

The plain case passed with both the ordinary build and the published
[Draft 6](https://github.com/ogabrielluiz/openangel/tree/v0.2.0-draft.6)
personal agent. In the other direction, Draft 6's Rust reference recipient
and Bento each passed all 32 steps with the experimental personal agent and
39 steps with scripted replies. Both continued to use the ordinary path.

The [offline checks](test_peer.py) also change the session, account, issuer,
credentials and other terms, damage the record and force sync failures.
They resume from the record saved when a renewal began, and try to resume
while another worker holds the file.
The fixture submits the owner form over HTTP and reads the return URL
from the reply. It does not exercise a graphical browser, a real app's
session recovery, a human decision or a deployed network.

## What the experiment tells us

1. [When does a request count?](../../proposals/0003-when-a-request-counts-as-open.md)
   Section 3 now counts a request from creation until approval, refusal
   or `decideBy`. The approval case checks the count before the first read.
   A 429 creates no request. In this experiment it also consumes no key.
2. [How should a retry work?](../../proposals/0002-lost-reply-to-a-new-request.md)
   If the protocol adds retries, preserve the original deadline and scope a
   repeat to one authenticated company and the same terms. A distinct user
   action gets a new key. A second lost reply can still leave the person waiting.
3. [How do peers recognize support?](../../proposals/0001-version-in-the-messages.md)
   Agree on support before sending a question or relying on a repeat. A token
   response is early enough to do that for this operation. An unknown 404
   after sending the request is too late to guess that a plain retry is safe.

## What the prototype tries

The company adds `openangel_request_profiles=1` to the token form. The
experimental build offers `["plain-0.2","retry-2"]` under that name in the token
response. With no offer the company uses the ordinary route once. With a
malformed offer or no supported profile it sends no terms. An older issuer
could reject the extra form field. The Draft 6 Rust issuer accepts it.
The prototype accepts positive whole seconds in either JSON spelling,
including `3600` and `3600.0`.

With `retry-2` the company sends `{"key": …, "request": …}` to
`POST /openangel/experiments/retry-2/permissions`. A separate path keeps an
older server from silently ignoring a key. The company repeats the same
envelope once when the Python SDK transport reports status zero. That
includes a lost connection, an oversized reply and invalid JSON. A 201
with valid JSON but no usable request object stops the attempt.
The company renews a token at most once
after 401 and stops if the selected profile changes. The personal agent checks
the token before it reads the request, so a 401 creates nothing. The company
sends the same envelope again with the new token, as
[section 3](../../spec/openangel.md#sending-a-request) requires for an ordinary
request. One click sends at most three POSTs: the first, one repeat after a
loss and one after a 401. A restart adds no more. The company never retries a
429 automatically or falls back to the ordinary path after a keyed submission.

The personal agent includes `openangel_retry_prefix` in the token reply
alongside `retry-2`. It supplies a ten-digit string with a Unix expiry 30
seconds ahead on its clock. The company appends a dot and 128 random bits in
lowercase hexadecimal. The company gets a fresh token for each new request,
then keeps the original key even across a 401. A missing or malformed prefix
on a `retry-2` offer stops the attempt.

The prefix sets a short window. It grants no authority. The personal agent
authenticates the caller and accepts a future expiry at most 60 seconds away.
Both routes require a request object. An array of the five values, a malformed
envelope or invalid terms gets 400. An invalid or expired key, or
a change to any of the five validated terms under a live key, gets 409.
Comparison ignores member order and any inner members that the ordinary
parser ignores.

The [store](../../implementations/personal-agent/src/store/retry.rs) looks up a
repeat before checking the cap. It commits the request, history and reply
record together. The record holds the company ID, two hashes, the handle and
two deadlines. One hash covers the key, the other covers the company, key and
validated terms. This adds no second copy of the plaintext terms. A key
stops working at its deadline even when the record cannot be removed yet.

Quick decisions free open slots while the creation replies still take space.
The trial allows ten stored replies per company, enough for two groups of
five. At that limit a new keyed request gets 503 and creates nothing. The
company stops. A 429 still means the open-request limit. The [capacity
check](check.py) declined ten requests, recovered all ten original replies
and saw 409 for changed terms. Ordinary requests and another company's keys
still worked. After cleanup, a new key succeeded. Ten is a sample setting.

The personal agent schedules reply cleanup alongside its other deadlines.
If cleanup fails, the agent releases the store lock and retries after 250
milliseconds, at an earlier ordinary deadline or on a store change, whichever
comes first. An error other than contention also triggers a warning once
per failure period. A persistent failure can delay removal indefinitely.
Errors in the ordinary store still follow its existing failure policy.

The agent remembers the pending cutoff in memory so a clock setback cannot
make those replies usable while deletion is pending. Deletion and the update
to the persistent retirement time commit together. Replaying a saved reply or
changing the terms under a live key leaves the schedule alone.
A clock setback can also reject fresh keys until
time catches up. A crash before that commit loses the pending cutoff. If
the clock also rolls back, the restarted agent can only enforce the last
committed retirement time.

## Whose clock starts the window?

In the first prototype (`retry-1`) the company set the expiry on its own
clock. With the issuer 35 or 90 seconds ahead or behind, even the first
submission got 409. Using the issuer's prefix (`retry-2`) recovered a lost
201 at all seven offsets tested, from −90 to +90 seconds, in the loopback
fixture. Company agents that recognize only one of those profiles can still
use `plain-0.2` when it is explicitly offered. A renewal never changes the
selected path.

This change covers the retry key only. The company still checks `decideBy`
on its own clock. A cached token can outlive its retry prefix. Before using
this design with token reuse, decide how clients obtain fresh prefixes and
how much traffic that adds.

## Limits

The trial assumes one transactional issuer store, short network delays and
reasonably aligned clocks. A lost action file leaves no safe way to recover
the key. Restoring a spent file can undo the company's retry count. The
checks cover process death, a forced write failure and a clock setback.
They do not establish power-loss durability, safety after database rollback
or coordination across independent servers. The per-company cap bounds row
counts. Disk usage and time to deletion remain unbounded. The experiment
negotiates request creation only. Compatibility of permission reads and
browser returns remains open.
