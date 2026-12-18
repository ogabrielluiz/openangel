# What happens when the first reply goes missing?

A person tries to connect an app. The personal agent opens a request and sends
a 201. The connection drops before the company agent sees the reply. The company
has no link to show. A second click can fail because the first request took
the last slot.

This experiment informs three open proposals. It leaves the [0.2 specification](../../spec/openangel.md)
and the default builds unchanged on the wire.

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
one. Use only disposable directories.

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
experimental personal agent. Neither Draft 6 company agent asks for retries.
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

## Three questions for the editor

1. [When does a request count?](../../proposals/0003-when-a-request-counts-as-open.md)
   Clarify that the personal agent can have an open request even when the
   company has no usable reply. In this implementation the slot opens again
   on approval, refusal or `decideBy`. The approval case checks the slot
   before the first permission read. A refused 429 consumes no key or slot.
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
after 401 and stops if the selected profile changes. It never retries a 429
automatically or falls back to the ordinary path after a keyed submission.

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

Keep the exact encoding open. The trial assumes a shared transactional store,
short network delays and reasonably aligned clocks. The checks include
overlapping requests, a personal-agent restart, a forced write failure and a
clock setback. They do not exercise loss of the company's in-memory key,
rollback of the entire database, or a fleet of independent servers. Rapid
decisions can create many short-lived records despite the open-request cap.
Assess storage limits and retry windows before adopting a format. This
experiment negotiates one operation. It leaves compatibility of permission
reads and browser returns unresolved.
