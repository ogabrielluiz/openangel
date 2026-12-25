# OpenAngel 0.2 checks

New implementation? [Run your first check](../docs/implement.md) from a separate directory, then come back here for the full set of cases.

After [setup](../CONTRIBUTING.md#run-the-checks), run `make interop-check` to exercise the personal agent, both sample company agents and the recipient checker's deliberate faults. It runs those four checks in order and stops on the first failing command. CI also runs `make check` for the unit, recovery, registration and SDK checks and `make demo-check` for the scripted walkthrough.

## Personal agent check

```sh
make personal-check
make personal-check PERSONAL_AGENT=/path/to/personal-agent
make test-personal-check
```

Run from the repository root. The first command builds the Rust personal agent.
The override uses the given executable and skips the Rust build. The checker
itself uses Python 3's standard library. It obtains a token, sends requests
and reads permissions directly on loopback. It checks that share once stays
active after the old `useBy`, then expires with an explicit null answer and
the original `askBy`. A second permission expires before the first read, while
there is still time to make that read. The next permission covers keep
current with no answer, the next approved version and revocation. The check also inspects the
token fields, media type and cache headers. Browser consent and company-side
retention are covered separately. The last command runs only the checker's
unit tests, which also run in `make check`.

The checker reports `FAIL` for a failed reply check and `ERROR` for a fixture
error, including a missed timing window. Run
`python3 -I -B conformance/personal_check.py --agent /path/to/personal-agent`
directly for exit codes 0 (pass), 1 (failed check) and 2 (fixture error).
See [personal agent test controls](PERSONAL-TEST-CONTROLS.md) for the launcher
and owner API used by both checks.

### Checking a known request limit

The Rust sample allows five pending requests per company. `make personal-check`
tests that setting. The `PERSONAL_AGENT` override makes no assumption about
another implementation's limit. To test a fixed limit, pass the actual
positive number, for example one.

```sh
python3 -I -B conformance/personal_check.py --agent /path/to/personal-agent --open-limit 1
```

The checker fills the limit without opening a browser. It expects 429 for
another request from that company, including after getting a token again
and changing the account. A second company can still ask. Approval frees
one place before the first read. That read must still work and must not
free a second place. A refusal frees one place too.

Use a disposable fixture with the [additional owner controls](PERSONAL-TEST-CONTROLS.md).
The checker reports a mismatch with the supplied limit as a failure. It
reports a missed decision window as a fixture error. This check does not
wait for requests to expire or infer an unknown limit. The [Rust clock
test](../implementations/personal-agent/tests/recorder/asking.rs) checks
the boundary at `decideBy`, and the [lost reply test](../experiments/request-retry/README.md#the-lost-reply)
drops a successful response.

## Experimental registration and SDK checks

`make registration-check` runs HTTP tests against the Rust sample with registration both enabled and disabled. `make sdk-check` builds and installs the packages in a temporary directory, tests the examples against the agent and moves a permission between the two languages. Both are part of `make check`. `make sdk-browser-check` separately drives Chrome. See [scope and prerequisites](../sdks/README.md#verification).

The SDKs keep answers in memory. The recipient test interface below expects an answer file that can survive restart. The SDK checks cover a different storage model, and their results are counted separately.

## Recipient check

Run from the repository root.

```sh
make recipient-check-reference
make recipient-check-reference CHECK_ARGS='--agent /path/to/personal-agent'
make recipient-check-selftest
make recipient-check CMD='./path/to/company-agent'
make recipient-check CHECK_ARGS='--binary-state' CMD='./path/to/company-agent'
make recipient-check-bento DELIVERY_AGENT=/path/to/bento
```

The Bento target runs `node implementations/bento/src/main.ts` by default. Set
`DELIVERY_AGENT` to point it at a different checkout.

The company process receives the environment and serves the four routes in the
[test interface](TEST-INTERFACE.md). Each case starts the company in its own
fixture with loopback listeners and temporary state under `target`.

The check prints `PASS <step> | <expectation>` once when all selected cases of a
step pass. It prints `FAIL <step> | <case> | <finding>.` for each failing case and
continues with the remaining cases. Fixture errors print
`ERROR <step> | <case> | <error>`.

The binary exits 0 for a pass, 1 for a company failure, and 2 for a fixture
error. A fixture error takes precedence when both occur. GNU Make exits 2
for any recipe failure. Use the binary directly when CI needs to distinguish
those exit codes.

```sh
./target/debug/openangel-recipient-check --list-steps
make recipient-check-reference CHECK_ARGS='--steps connected,first-read-waits'
make recipient-check-reference CHECK_ARGS='--cases slow-first-failure,first-read-expired'
./target/debug/openangel-recipient-check --work-dir target -- ./path/to/company-agent
```

`--steps` and `--cases` accept comma-separated names. When both are present,
each selected case must belong to a selected step. The check currently has
**72 steps and 198 case values**. `--list-steps` lists the
current step names, cases and expectations in run order.

Some steps check rules of the [test interface](TEST-INTERFACE.md), not of the protocol: one open attempt across browsers (the case `second-browser-replaces-attempt` and the step `reconnect`), an open attempt dropped on restart (`restart-attempt`), and the three-second limit on each request (`slow-reply`, `slow-token`). The specification does not require them of a company agent in production.

## Deletion and recovery check

Run both sample company agents or select a single implementation.

```sh
make deletion-check
make recipient-check-bento CHECK_ARGS=--check-restores
make recipient-check-reference CHECK_ARGS='--check-restores --agent /path/to/personal-agent'
make recipient-check CHECK_ARGS=--check-restores CMD='./path/to/company-agent'
```

This run is separate from the 72 steps. It requires the [additional file in the test interface](TEST-INTERFACE.md#restoring-an-older-state-file). It checks replacement, clearing, revocation, permission expiry and local `useBy` expiry. In each case the checker saves an active state file and observes the deletion. It inspects the files again after shutdown. Then it starts the recipient in fresh directories with the old state file and the current facts file. It checks the first response, restarts again and asks for a sync. The highest version kept survives even when the text does not. An ended permission cannot be read again.

Each case starts a personal agent and connects through the local owner test controls. The `--agent` option selects that executable. Run this profile separately from `--steps`, `--cases` and `--list-steps`. Add `--binary-state` if the main file is binary.

The checker searches both directory trees and captured output for the exact bytes of the fictional answers. It inspects the restored files when the recipient starts listening, before sending the first HTTP request. It skips symbolic links while walking these directories. Files elsewhere, encoded values and fragments can escape detection.

In the permission expiry case the local use time runs out first. The checker waits for the terminal read and verifies that the recipient stops reading. The clock-only case restores an answer whose deadline has already passed. That case tests the deadline and the next read. On its own it cannot show that a separate record prevented reuse.

The two directories on a test machine do not establish that a current record survives a real restore. If both files roll back, the samples can accept the old pair. Test the deployment separately with [the operator procedure](../docs/deletion.md).

`make check` includes `make deletion-check`. The longer `make recipient-check-selftest` includes controls for a missing or unused current record, copies left on shutdown and a recipient that reinstates an old pair. It also stops the Rust reference recipient during a read and disconnects the caller during a separate read. These tests are separate from the 198 fault assignments.

## Real personal agent

The fixture registers the company's return URL with the chosen personal agent and
makes decisions through the owner API's test route, with the agent started under
`OPENANGEL_TEST_ACTIONS=1`. It runs the browser side of the return
with the appropriate cookie jar. A loopback relay records company requests.
The company calls the relay, so the personal agent starts with the relay's
address as its `--origin`. Owner calls go directly to the personal agent.

| Step | What it checks | Cases |
| --- | --- | --- |
| `initial` | none with null answer fields | `initial` |
| `connect` | started with the exact destination, browser cookie and configured terms | `connect` |
| `declined` | not-shared and no permission or further traffic | `declined` |
| `connected` | connected with version 1 and exactly one first read | `connected` |
| `other-browser` | ignored without the session cookie, connected with it and a second browser's connect replaces the first attempt | `no-cookie`, `foreign-cookie`, `forged-cookie`, `second-browser-replaces-attempt` |
| `wrong-handle` | ignored with the wrong handle and no read | `wrong-handle` |
| `wrong-agent` | ignored unless `iss` is the origin of the personal agent, once | `missing-iss`, `other-iss`, `iss-with-slash`, `duplicate-iss` |
| `return-twice` | ignored after the first return, with no second read | `return-twice` |
| `malformed-return` | malformed returns ignored, extra members ignored | `duplicate-request`, `duplicate-permission`, `empty-permission`, `bad-permission`, `bad-return-request`, `missing-return-request`, `extra-return-members` |
| `swapped-permission` | refused when the permission belongs to another request | `swapped-permission` |
| `reconnect` | a new handle replaces the first attempt | `reconnect` |
| `already-connected` | an active permission avoids network traffic | `connect-active` |
| `connect-after-over` | revoked until the new permission succeeds, then received starts again | `connect-after-over` |
| `restart-attempt` | restart drops the open attempt | `restart-attempt` |
| `repeat-read` | unchanged with the current deadline | `repeat-read` |
| `new-version` | updated with version 2 | `new-version` |
| `unreachable` | unreachable with the same answer and deadline | `unreachable` |
| `set-aside` | cleared with the stored text removed | `set-aside` |
| `reshare` | updated with version 3 | `reshare` |
| `revocation` | revoked with the stored text removed | `revocation` |
| `stops-reading` | revoked again with no additional read | `stops-reading` |
| `restart-revoked` | revoked after restart | `restart-revoked` |
| `use-by` | active before the deadline, expired with text removed at it, active again after sync | `use-by` |
| `offline-use-by` | active before the deadline, expired with text removed at it, unreachable while offline | `offline-use-by` |
| `share-once` | useBy moves forward up to askBy, then the permission expires | `share-once` |
| `received` | reads report the highest retained version, including after text deletion | `received` |
| `received-after-restart` | the highest retained version survives restart after text deletion | `received-after-restart` |
| `revoked-traffic` | revoked reply stops all requests, including token requests | `revoked-traffic` |
| `terminal-expiry` | expired reply removes the held text and stops all traffic across restart | `terminal-expiry` |
| `restart-active` | same active answer and deadline after restart | `restart-active` |
| `restart-cleared` | cleared with null answer fields after restart | `restart-cleared` |
| `refused-origin` | an insecure non-loopback origin is refused without sending anything | `localhost-origin`, `unspecified-origin` |
| `restart-expired` | expired with null answer fields after time passes while stopped | `restart-expired` |

## Scripted personal agent

The fixture serves the token and two permission paths with controlled responses,
including delayed headers, a delayed body and redirects through the same or a
second listener. Timeout probes time the company call's answer from receipt of
the request that got the slow response and allow 200 ms for local scheduling.
Retry pause probes measure from when the response is ready, with 15 ms of
allowance.

| Step | What it checks | Cases |
| --- | --- | --- |
| `reconnect-failed` | an unsuccessful connect drops the old attempt | `reconnect-failed` |
| `new-token` | one new token and read after 401, no third attempt | `read401-recovers`, `read401-twice` |
| `no-redirect` | unreachable on both redirects, with no request to the second listener | `cross-token-redirect`, `cross-read-redirect` |
| `lower-version` | unreachable with version 2 and its deadline intact | `lower-version` |
| `changed-text` | unreachable with the held text and deadline intact | `changed-text` |
| `unusable-replies` | 404, 500, non-JSON and malformed JSON leave the held answer intact, including text with over 1000 code points in fewer grapheme clusters | `missing-permission`, `server-error`, `invalid-json`, `missing-answer`, `array-body`, `wrong-status`, `answer-string`, `use-after-ask`, `zero-version`, `negative-version`, `fraction-version`, `string-version`, `tomorrow`, `offset-time`, `boolean-text`, `long-text`, `long-combining-text` |
| `slow-reply` | unreachable within three seconds of sending a read | `slow-reply` |
| `slow-token` | unreachable within three seconds of requesting a token | `slow-token`, `ask-after-token-timeout` |
| `unknown-members` | unchanged while ignoring extra members and media type | `reply-extra-members`, `other-media-type` |
| `revoked-with-answer` | revoked deletes the held answer even when the reply includes one | `revoked-with-answer` |
| `missing-member` | missing required members leave the held answer intact | `missing-question`, `missing-purpose`, `missing-ask-by`, `missing-status`, `missing-text`, `missing-version`, `missing-use-by` |
| `empty-text` | empty text leaves the held answer intact | `empty-text` |
| `line-rule` | forbidden line characters and white space leave the held answer intact, including a line of U+3000 | `line-feed`, `carriage-return`, `vertical-tab`, `form-feed`, `next-line`, `line-separator`, `paragraph-separator`, `tab`, `nul`, `right-override`, `spaces`, `arabic-letter-mark`, `left-mark`, `right-mark`, `left-embedding`, `right-embedding`, `pop-formatting`, `left-override`, `left-isolate`, `right-isolate`, `first-strong-isolate`, `pop-isolate`, `unit-separator`, `delete`, `last-c1`, `nonbreaking-space`, `ideographic-space` |
| `before-asked` | no requests before a user call or between idle calls | `startup-silence`, `idle-silence` |
| `ask-unusable` | unusable permission requests open no attempt | `ask400`, `ask429`, `ask500`, `ask-bad-handle`, `ask-bad-time`, `ask-not-json`, `ask-missing-handle`, `ask-missing-deadline`, `ask-slow` |
| `ask-new-token` | one new token and retry on 401 for asks and first reads | `ask401-recovers`, `ask401-twice`, `first401-recovers`, `first401-twice` |
| `ask-no-redirect` | the permission request never follows a redirect | `ask-no-redirect` |
| `first-read-waits` | same first read after a pause of at least one second | `immediate-first-failure`, `slow-first-failure` |
| `first-read-broken` | malformed first reply retains nothing and stays open | `first-read-broken` |
| `first-read-refused` | 404 drops the id and stops first reads | `first404-immediate`, `first404-after-wait` |
| `attempt-deadline` | past and elapsed deadlines end attempts and discard late replies | `past-decision`, `browser-deadline`, `waiting-deadline`, `late-return-reply`, `late-sync-reply` |
| `one-read-at-a-time` | two concurrent syncs serialize their reads while the view stays available | `one-read-at-a-time` |
| `read-404` | later 404 preserves the answer until useBy and allows another sync | `read-404` |
| `first-read-terminal` | a terminal first read completes the attempt and stops traffic | `first-read-revoked`, `first-read-expired` |
| `first-read-empty` | first read can clear, and the next read reports received=0 | `first-read-empty` |
| `expired-on-arrival` | past useBy keeps a version without storing its text | `expired-on-arrival` |
| `lower-after-deletion` | a lower version can be used after deletion while received stays high | `lower-after-deletion` |
| `expired-with-answer` | expired settles the read even with an answer and missing members | `expired-with-answer` |
| `token-refused` | token refusal starts nothing and sends no permission request | `token-refused` |
| `waiting-over` | a waiting first read takes priority over a revoked permission | `waiting-after-revoked` |
| `connected-without-answer` | a permission that stands still connects without a held answer | `connect-cleared`, `connect-clock-expired` |
| `same-origin-redirect` | the company does not follow same-origin redirects | `same-token-redirect`, `same-ask-redirect`, `same-read-redirect` |
| `slow-body` | the limit covers the last byte of a read | `dripped-read` |
| `permissive-line` | retains 1000 code points in both astral and combining text, U+200B, and a different question and purpose | `astral-limit`, `combining-limit`, `zero-width-space`, `other-question-and-purpose` |
| `identifier-size` | the identifier boundary is 128 and extra 201 members are ignored | `ask-handle128`, `ask-handle129`, `ask-extra-id128`, `ask-extra-id129`, `return-ids128`, `return-handle129`, `return-permission129` |
| `deadline401` | a late 401 cannot trigger another token request or read | `late-unauthorized` |
| `use-by-forms` | useBy accepts precise UTC time forms and rejects malformed times | `use-by-whole`, `use-by-one-digit`, `use-by-two-digits`, `use-by-three-digits`, `use-by-four-digits`, `use-by-lower-t`, `use-by-lower-z`, `use-by-offset`, `use-by-second60`, `use-by-no-z`, `use-by-bad-date` |
| `ask-by-forms` | askBy accepts precise UTC time forms and rejects malformed times | `ask-by-whole`, `ask-by-one-digit`, `ask-by-two-digits`, `ask-by-three-digits`, `ask-by-four-digits`, `ask-by-lower-t`, `ask-by-lower-z`, `ask-by-offset`, `ask-by-second60`, `ask-by-no-z`, `ask-by-bad-date` |
| `decide-by-forms` | decideBy accepts precise UTC time forms and rejects malformed times | `decide-by-whole`, `decide-by-one-digit`, `decide-by-two-digits`, `decide-by-three-digits`, `decide-by-four-digits`, `decide-by-lower-t`, `decide-by-lower-z`, `decide-by-offset`, `decide-by-second60`, `decide-by-no-z`, `decide-by-bad-date` |

## Reference faults

Use `--break-rule <fault>` on the reference recipient to disable the listed
behavior. The self-test runs every case alone against its assigned fault and
requires exit 1 with the exact typed finding. The 88 faults can be shared by
many cases. Separate tests require an assignment for every case, at least one
case for every fault, and a full pass from the reference with no fault set.

Run one copy of `make recipient-check-selftest` at a time on a host. The
checker registers a loopback address before a child process can bind it.
During that handoff another fixture could take the address and receive a
readiness probe intended for the child. The target runs separate fixtures
in sequence. Cases that exercise concurrent requests still send them together.

| Fault | Rule it breaks |
| --- | --- |
| `accept-blank-line` | Require a line to contain a character outside Unicode White_Space. |
| `accept-changed-text` | Refuse changed text for a version the company still holds. |
| `accept-forbidden-line-characters` | Refuse controls, the two separators, and the twelve direction marks in an answer. |
| `accept-lower-version` | Refuse a lower version while the company still holds an answer. |
| `accept-other-browser` | Bind the return to the browser session that opened the attempt. |
| `acknowledge-replay` | Act on the return only once. |
| `allow-duplicate-return-members` | Refuse a return that has `iss`, `request` or `permission` twice. |
| `allow-insecure-origin` | Require HTTPS or loopback HTTP. |
| `allow-missing-iss` | Refuse a return without `iss`. |
| `ask-when-connected` | Send nothing when Connect finds a permission that still stands. |
| `ask-when-idle` | Send traffic only in response to an interface call. |
| `ask-without-token` | Obtain a usable token before sending the permission request. |
| `block-after-revoked` | Allow a new attempt after the held permission is over. |
| `change-share-deadline` | Report the exact useBy instant received. |
| `clear-received` | Keep received after clearing the answer. |
| `compare-deleted-version` | Allow an older version after deleting the held answer. |
| `compare-iss-as-url` | Compare `iss` character by character. |
| `count-text-bytes` | Count Unicode code points when enforcing the text limit. |
| `drop-answer-on404` | Preserve a still-usable answer when a later read returns 404. |
| `drop-first` | Keep the answer from the first successful read. |
| `drop-offline` | Preserve a still-usable answer when the personal agent is unreachable. |
| `follow-ask-redirect` | Follow no redirect on a permission request. |
| `follow-read-redirect` | Follow no redirect on a permission read. |
| `follow-token-redirect` | Follow no redirect on a token request. |
| `forget-active` | Restore an active answer from the state file. |
| `forget-cleared` | Restore cleared state after restart. |
| `forget-received` | Restore the highest version kept after restart. |
| `forget-revocation` | Restore terminal revocation after restart. |
| `ignore-ask-by-cap` | Refuse a reply whose useBy is later than askBy. |
| `ignore-ask-identifier` | Validate the request handle returned by a permission request. |
| `ignore-clock` | Delete an answer when its useBy arrives, including while stopped. |
| `ignore-decide-by` | End an attempt when decideBy arrives. |
| `ignore-decide-by-in-flight` | Abandon an in-flight first read at decideBy. |
| `ignore-iss` | Refuse a return whose `iss` is another origin. |
| `ignore-line-length` | Enforce the 1000-code-point text limit. |
| `ignore-permission-identifier` | Validate the permission identifier in the return. |
| `ignore-reply-description` | Require question and purpose in an active reply. |
| `ignore-reshare` | Apply a new answer after clearing. |
| `ignore-return-handle` | Validate the return's request handle and match it to the open attempt. |
| `keep-attempt-on-ask-failure` | Drop the old attempt before asking for a replacement. |
| `keep-attempt-on-restart` | Drop an open attempt on restart. |
| `keep-attempts-per-browser` | Keep at most one open attempt across browsers. |
| `keep-deadline` | Refresh useBy when the currently held version arrives again. |
| `keep-declined` | End the attempt when the browser returns without permission. |
| `keep-old-version` | Keep the new answer when the version increases. |
| `keep-on-empty` | Write the state file without the old text when a read clears it. |
| `keep-on-expiry` | Write the state file without the old text after an expired reply. |
| `keep-on-revoke` | Write the state file without the old text after revocation. |
| `keep-refused-attempt` | Drop an attempt whose first read returns 404. |
| `long-ask-timeout` | Cap the whole permission request at three seconds. |
| `long-read-timeout` | Cap the whole permission read at three seconds. |
| `long-token-timeout` | Cap the whole token request at three seconds. |
| `open-attempt-on-unusable-ask` | Keep the attempt closed when a permission request receives no usable reply. |
| `overlap-reads` | Serialize reads while keeping personalization available. |
| `pause-from-start` | Measure the first-read retry pause from the end of the last try. |
| `prefer-over-while-waiting` | Give a waiting first read priority over a terminal permission. |
| `read-after-expiry` | Stop reading a permission after it expires. |
| `read-after-revocation` | Stop reading a revoked permission. |
| `reject-ask-extra-members` | Ignore unknown members of a successful permission request reply. |
| `reject-first-empty` | Accept a valid cleared reply as the first read. |
| `reject-first-terminal` | Accept a valid terminal reply as the first read. |
| `reject-other-media` | Parse a valid JSON read response regardless of media type. |
| `reject-return-extra-members` | Ignore unknown query members on a return. |
| `reject-revoked-answer` | Honor a revoked status regardless of the other reply members. |
| `reject-unknown` | Ignore unknown members in an active read reply. |
| `reject-zero-width-space` | Allow U+200B in an otherwise valid line. |
| `require-ask-by-milliseconds` | Accept every permitted fractional precision in askBy. |
| `require-ask-by-whole-seconds` | Accept a fractional askBy. |
| `require-decide-by-milliseconds` | Accept every permitted fractional precision in decideBy. |
| `require-decide-by-whole-seconds` | Accept a fractional decideBy. |
| `require-echoed-description` | Accept the question and purpose in a valid reply without requiring an exact echo. |
| `require-use-by-milliseconds` | Accept every permitted fractional precision in useBy. |
| `require-use-by-whole-seconds` | Accept a fractional useBy. |
| `restrict-identifier-length` | Accept a request handle of up to 128 characters. |
| `retry-read-twice` | Retry a read at most once after 401. |
| `retry-refused-token` | Stop when the token request is refused. |
| `retry-without-pause` | Pause at least one second after an unusable first-read reply. |
| `reuse-attempt` | Start a new attempt when a later Connect replaces it. |
| `skip-ask-retry` | Get a new token and retry a permission request after 401. |
| `skip-read-retry` | Get a new token and retry a read after 401. |
| `start-cleared` | Report none before any successful attempt. |
| `start-without-held-text` | Treat a permission that still stands as connected even after deletion of its text. |
| `startup-token` | Send no token request before an interface call. |
| `third-ask-retry` | Retry a permission request at most once after 401. |
| `token-after-revocation` | Send no further traffic for a revoked permission. |
| `trust-unusable-read` | Report an unusable read as unreachable. |
| `wait-on-missing` | Treat 404 as refusal on the first read. |
| `wrong-account` | Send the account from OA_ACCOUNT. |

## What the check can see

The check observes the four HTTP routes, company requests seen by the fixture,
owner history, the state file at `OA_STATE_PATH` and its regular sibling files.
The main file must be UTF-8 by default. Use `--binary-state` for a database
that stores each answer as one contiguous sequence of UTF-8 bytes. This
option allows other bytes around the text. Both modes require the exact text
in the main file while held and check for its removal from that file and all
regular sibling files, including journals, after each observed deletion. The
clock tests inspect files before asking for the resulting state. In the ordinary check, the first successful readiness response is the earliest observable point after a restart. A transient write between file observations can escape the check.

The checker reports missing text if it cannot find the full byte sequence.
For example, SQLite can split a long answer across database pages. In that
case, compare the value read through the database with what the app shows
after a restart. Record the file check failure separately. A byte search
cannot tell whether a match belongs to a live row or an unused page. It can
also miss encrypted, compressed or split copies.

If a test adapter replaces a database with that file, the result covers only
the file. Repeat replacement, clearing, expiry and revocation with the app's
usual storage. Check the live view, the database and any journal files while
the app is running. Check again after a restart. An empty screen alone does
not show whether the old text is gone.

The test interface provides one account, so the check verifies the account
sent in the request and the browser that returns. It cannot test where a
multi-account service stores or uses the answer. It also cannot see purpose of
use, onward sharing, or whether the company treats a preference as a safety
claim. The browser is a local HTTP fixture. It does not exercise an actual
browser's cookie policies or the owner's decision screen. The network checks
use loopback HTTP and finite observation periods. The fixture can time receipt
of an HTTP request, with the company’s connection setup outside that measurement.

The fixture samples traffic during specific idle windows. It cannot establish
that a process will stay idle indefinitely. The persistence cases send SIGKILL after the state-changing response and
inspect the restarted process. A separate restart case checks SIGTERM. A kill
mid-write and a file that only exists between observations escape these checks. It also cannot isolate whether a 129-character return handle
was refused by length or because it differs from the valid handle on file.

## Exact checks and timing

- The [test interface](TEST-INTERFACE.md#post-connect) says that `goTo`
  is the origin as given, then `/openangel/connect/`, then the handle,
  with nothing added. The browser section requires `Path=/`, no `Secure`,
  and no `SameSite=Strict`. Cookie attribute names and the SameSite value
  compare case-insensitively, with surrounding spaces allowed.
- The [test interface](TEST-INTERFACE.md#configuration) requires both
  configured periods as given, readiness within two seconds, exit within
  one second after SIGTERM, and HTTP 200 with a JSON object within 15 seconds.
  The check compares the named fields and allows extra fields.
- [Contract §3](../spec/openangel.md#3-asking) requires exactly one read
  query member, `request` for the first read and `received` thereafter.
  The check compares decoded query values and read order. It checks the
  requested account against `OA_ACCOUNT` as the interface specifies.
- The [personalization interface](TEST-INTERFACE.md#get-personalization)
  requires the paragraph and version as received, null answer fields when
  inactive, and `useBy` compared as an instant. The state-file section
  requires the held text byte for byte and deletion before a response, before
  readiness on restart, or within one second of a clock expiry without a call.
- [Contract §3](../spec/openangel.md#3-asking) defines the deadline of a
  real read as its answer time plus the configured stop period, capped at
  `askBy`. The fixture can compare those instants using the real agent’s
  owner history. For share once, it schedules a read halfway through the
  interval when the old answer has expired and the new deadline is capped.
  A pre-expiry probe that starts or finishes too late reports a fixture
  error and returns a nonzero exit status. The expired-state check runs
  after the deadline. The [sync interface](TEST-INTERFACE.md#post-sync) starts
  the retry pause when the last try ends. The configuration section caps
  the whole request at three seconds through its last byte. The scripted
  probes use the scheduling allowances above.
