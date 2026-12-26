# OpenAngel 0.2 interoperability results

The repository contains a Rust personal agent and two company agents, Bento (TypeScript) and the reference recipient (Rust). The results below also cover three implementations built outside the repository.

- **Go personal agent.** An independent AI implementer used the 0.2 specification, the recorded examples and a description of the test controls. The implementer had no access to the Rust personal agent or the recipient check's source. The person entered the text directly.
- **Python personal agent and Node.js lunch app.** The draft 5 follow-up paired these two new implementations with each other and with each earlier implementation of the opposite role.

## `v0.2.0-draft.8` (2026-12-26 UTC)

On 26 December 2026 UTC we tested the [code at `c13f99c`](https://github.com/ogabrielluiz/openangel/tree/c13f99c3fbe24c750e0a74c1ec989dde79fb636e) on macOS with fictional data. Only documentation changed between this commit and the tag `v0.2.0-draft.8`. The checks used the Rust personal agent. The [message schemas](schema/) match Draft 7. The [recorded exchanges](examples/README.md) differ from Draft 7 only in the browser return, which now has `iss`.

| Company agent | Steps with the Rust personal agent | Steps with scripted replies | One-file restore cases |
| --- | --- | --- | --- |
| Rust reference recipient | 33/33 | 39/39 | 5/5 |
| Bento (TypeScript) | 33/33 | 39/39 | 5/5 |

The step `wrong-agent` is new. The [personal check](conformance/README.md#personal-agent-check) passed all six checks, including the sample's five-request limit, and now requires the agent's origin in each return. The checker reported the expected failure in each of its 198 test cases across 88 deliberate faults. The [restore cases](conformance/README.md#deletion-and-recovery-check) are about the company's side. The company agent keeps the answer in one file, and in another file how the connection stands. Each case put back an older copy of the first and left the second as it was. They do not establish protection when both files go back, backup retention or physical erasure.

In Chrome 159.0.8154.113 the test script approved the preview for Bento. It then deleted Bento's data and connected again, and the second yes ended the older permission. Bento kept its text while a new one waited, and got the new one after the script clicked **Send to Bento**. Then the script stopped sharing, and Bento cleared the text on its next read. The TypeScript and Python Reading Room examples each passed registration, consent, selection, update and revocation. These runs used the optional registration experiment for Reading Room.

In `make demo-check` the script stopped sharing and then put back a copy of the personal agent's data from before the stop. Bento's next read still returned `revoked`, and Bento deleted the text.

Everything except the two Chrome checks, `make browser-check` and `make sdk-browser-check`, also passed on Linux (Debian 13, arm64). We did not repeat the [Decidim example](demo/decidim/README.md), the exercise with two machines over HTTPS, or the runs with the Go and Python personal agents and the Node.js lunch app. Those three were built for earlier drafts. The proposals say what we tried by hand: [agents of Draft 7 with this version](proposals/0015-the-return-names-the-personal-agent.md#interoperability-results), and [older copies of the data under each company agent](proposals/0013-a-restore-does-not-undo-a-stop.md#interoperability-results).

To repeat the runs, follow the [release checklist](docs/releasing.md) for setup, the full checks, the walkthrough and both Chrome checks.

## `v0.2.0-draft.7` (2026-12-23 UTC)

On 18 December 2026 UTC we tested the [implementation at `366802e`](https://github.com/ogabrielluiz/openangel/tree/366802e543e38acd12c2cbd3de9cdd415b35a7de) on macOS with fictional data. Only documentation changed between this run and the release candidate. The checks used the Rust personal agent. The [message schemas](schema/) and [recorded exchanges](examples/README.md) match Draft 6.

| Company agent | Steps with the Rust personal agent | Steps with scripted replies | One-file restore cases |
| --- | --- | --- | --- |
| Rust reference recipient | 32/32 | 39/39 | 5/5 |
| Bento (TypeScript) | 32/32 | 39/39 | 5/5 |

The [personal check](conformance/README.md#personal-agent-check) passed all six checks, including the sample's five-request limit. The checker reported the expected failure in each of its 194 test cases across 85 deliberate faults. The [restore cases](conformance/README.md#deletion-and-recovery-check) replaced the answer file while the current record stayed intact. They do not establish protection against simultaneous rollback of both files, backup retention or physical erasure.

In Chrome 159.0.8154.110 the driver approved the preview for Bento, checked the update and stopped sharing. Bento cleared the text on its first read after the stop. The TypeScript and Python Reading Room examples each passed registration, consent, selection, update and revocation. These scripted browser runs used the optional registration experiment for Reading Room.

To repeat the runs, follow the [release checklist](docs/releasing.md) for setup, the full checks, the walkthrough and both Chrome checks.

### Open request limits

On 18 December 2026 UTC we tested [proposal 0003](proposals/0003-when-a-request-counts-as-open.md) on loopback. We used the ordinary Rust personal agent, the Rust reference recipient and Bento from [Draft 6](https://github.com/ogabrielluiz/openangel/tree/v0.2.0-draft.6) and [`3dc97cf`](https://github.com/ogabrielluiz/openangel/tree/3dc97cfb3d0dc2d0802654771d29ab89916efcb3). The new tests run against the unmodified programs. The Rust personal agent allows five pending decisions per company and sets a 15-minute deadline. Other implementations can choose different values.

| Check | Expected | Observed |
| --- | --- | --- |
| Fill the limit, obtain a token again and change the account | The same company gets 429. Another company can still ask. | Both personal agents returned 429 and 201 respectively. |
| Approve one request, withhold the browser return, then make the matching first read | One place opens immediately. The read still succeeds and frees no extra place. | Both accepted one request before the read, returned version 1 on the read and stayed full. |
| Decline one request | Exactly one place opens. | Both accepted one new request and refused the next with 429. |
| Drop the fifth 201, try again, then decline an earlier request | Neither the loss nor the 429 opens a browser attempt. A new attempt can start after the refusal. | Both company agents in each direction reported `unreachable` twice and then `started`. The personal agent recorded six creations and no permissions. |
| Let the four earlier requests expire before the lost one | Only four new requests fit. The fifth place opens at the lost request's own deadline. | With the Python SDK and a simulated clock, both personal agents accepted four and returned 429. They accepted one more after the later deadline. |

The [relay](experiments/request-retry/transport.py) reads the complete 201 and closes the connection. It forwards the personal agent's actual 429. The [clock test](implementations/personal-agent/tests/recorder/asking.rs) separately saw 429 one millisecond before the first deadline, then one 201 and one 429 for two submissions at the deadline.

Run these commands after [setup](CONTRIBUTING.md#run-the-checks) from a checkout with the Draft 6 tag.

```sh
six=$(mktemp -d)
git archive v0.2.0-draft.6 | tar -x -C "$six"
(cd "$six" && cargo build --locked --workspace --bins)
cargo build --locked --workspace --bins
cargo test --locked --test recorder asking::
export PYTHONPATH=conformance:sdks/python/src
for issuer in "$six" "$PWD"; do
  agent="$issuer/target/debug/openangel-agent"
  peer="$six"
  if [ "$issuer" = "$six" ]; then peer="$PWD"; fi
  python3 -I -B conformance/personal_check.py --agent "$agent" --open-limit 5
  python3 -B experiments/request-retry/check.py "$agent" --legacy
  python3 -B experiments/request-retry/company_limit.py "$agent" -- "$peer/target/debug/openangel-reference-recipient"
  python3 -B experiments/request-retry/company_limit.py "$agent" -- node "$peer/implementations/bento/src/main.ts"
done
```

All accounts and answers were fictional. The driver made the decisions. These two revisions share an implementation. The runs do not establish a retry delay, test human understanding or show how an arbitrary personal agent counts. Use [the optional check](conformance/README.md#checking-a-known-request-limit) with the limit configured for the agent under test.

### Scheduled updates

On 13 December 2026 we ran a Rust personal agent on one machine and two apps on another over private HTTPS. Lunch Club used the installed TypeScript SDK and Market Day used the installed Python SDK. The browser driver approved a different answer for each. One edit at the personal agent changed both apps on their own schedules, about 61 minutes after their first reads.

During a separate outage, both apps fell back to standard lists at expiry and recovered when the personal agent returned. In each timed run we revoked one permission and restored old app credentials. The revoked app stayed stopped and the other kept reading. The current receipts stayed outside the restore. A stop just after a successful read took about 30 minutes to reach Lunch Club on its schedule.

In a [single-machine run on 14 and 15 December](demo/https/results/README.md#fifteen-hours-with-the-app-tabs-closed), each app renewed 29 times during 15 hours with both app tabs closed. Both showed version 2 on reopening. After the owner's browser session expired, the driver signed back in and stopped just the meal planner.

The [observations and reproduction steps](demo/https/results/README.md) cover project-maintained apps, fixed fictional sentences and experimental registration. The SDKs and registration came after the draft 6 tag.

## `v0.2.0-draft.6` (2026-12-12 UTC)

We tested the draft 6 code at `90338ac` on loopback with fictional answers. Only documentation changed between this run and the release candidate. The [deletion and recovery check](conformance/README.md#deletion-and-recovery-check) restored an old answer file while keeping a separate current record. Each pair passed all five cases, covering replacement, clearing, revocation, permission expiry and local `useBy` expiry.

| Personal agent | Rust reference recipient | Bento |
| --- | --- | --- |
| Rust | 5/5 | 5/5 |
| Go | 5/5 | 5/5 |
| Python with an adapter for the owner test controls | 5/5 | 5/5 |

The ordinary [recipient check](conformance/README.md#recipient-check) ran separately. Both recipients passed all 71 steps, 32 with the Rust personal agent and 39 with a scripted peer. The checker’s self-test passed 194 cases across 85 deliberate faults. The Rust personal agent passed all five sender checks.

In Chrome 159.0.8154.59, Bento received the text approved on the Rust personal agent's screen and then the updated text. On the first read after **Stop sharing**, the personal agent returned no answer and Bento cleared the text it held.

**Volume restores.** We tested each recipient on one Mac with two disposable APFS disk images. One held the answer and the other held the current record. We copied both images while unmounted, restarted the recipient and revoked the permission. Restoring only the answer volume left both recipients revoked. Neither contacted the personal agent on restart or manual sync. Restoring both volumes brought back the old answer in both recipients before its `useBy`.

**Failed writes.** A read-only record could still match a backup after the recipient removed a stale answer. Restoring that backup before completing repair brought the answer back in both recipients. After recovery recorded local expiry, both rejected it. Follow the [startup recovery steps](docs/deletion.md#when-startup-fails) before restoring another file. These checks cannot establish a provider's backup isolation or retention period.

## Draft 5 follow-up (2026-12-11)

Two AI implementers using the same model worked in separate projects. They were instructed to use only the specification and examples from `v0.2.0-draft.5` for protocol behavior. No operating system sandbox enforced that separation. Both submissions were frozen before the first pairing.

This was an in-house test on loopback with fictional data. The SHA-256 digests of the original file manifests start with `b74ed85be800` for Python and `fb649008f6e2` for Node.js. They identify the submissions before test adapters or storage fixes.

### What worked

Each cell gives the final result from the [recipient check](conformance/README.md#recipient-check) shipped with draft 5. The Node.js column uses the original submission with a test adapter that substitutes a UTF-8 file for SQLite. In each run, 32 steps used the real personal agent fixture and 39 used a scripted peer. Some steps test conventions of the test interface.

| Personal agent | Reference recipient | Bento | Node.js lunch app with adapter |
| --- | --- | --- | --- |
| Rust, draft 5 | 71/71 | 71/71 | 71/71 |
| Go, `c68a2e2` | 71/71 | 71/71 | 71/71 |
| Python | 71/71 | 71/71 | 71/71 |

In Chrome 159.0.8154.59 all nine pairs delivered the approved text at version 1 and the replacement at version 2. After the person stopped sharing, the first read returned no answer and the recipient reported an empty answer. All nine runs used the real owner screens. Bento and the Node.js app used their normal pages and schedulers. For the reference recipient, the driver started the connection and requested subsequent reads through the test API.

In a separate run, the person shared a preference for pasta with both apps and a preference for coffee with the Node.js app alone. One edit at the Python personal agent changed pasta to soup for both apps. Coffee stayed out of Bento's answers. After the person stopped sharing with Bento, the other app received version 3. The Python agent used statements the person had selected for each app.

The [personal agent check](conformance/README.md#personal-agent-check) was added after the tag. All three senders returned an explicit null answer on expiry, both on a later read and on a first read that came after `askBy` but before `decideBy`. A copy reaching `useBy` alone left the permission active.

### What the first runs missed

The first Node.js adapter passed 70 of 71 steps with each personal agent. It reported an already closed request as unreachable. The [test interface](conformance/TEST-INTERFACE.md) expects a valid 201 to start an attempt that closes immediately when `decideBy` has passed. Correcting the adapter resolved that step without changing the app's wire behavior.

Separate HTTP tests used the original and revised apps' own routes and SQLite stores. A request already closed when the 201 arrived and a browser return at the deadline both led to zero permission reads. A timely return followed by a duplicate led to one. The tests used a controlled clock and reopened the database.

The original app cleared its screen on revocation, yet the old text remained in its open SQLite rollback journal. Five tests reproduced the problem on replacement, clearing, revocation, permission expiry and local expiry. The adapter used in the table could not reveal it.

With Node.js 26.14.0 and SQLite 3.54.1, setting the journal size limit to zero alone cleared the old bytes in all five tests. Dropping a reference to the initial record alone left the bytes in all five. The revised app made both changes. The Chrome runs with all three personal agents found no copy of either answer in the live database or its side files after revocation. These observations cover the files inspected at those times. They say nothing about backups or physical erasure.

### Inspecting SQLite after draft 5

The later [binary state option](conformance/README.md#what-the-check-can-see) let the test adapter use the app's own database. It still supplied the four test routes and controlled the read schedule. With both page sizes, the checker caught stale bytes in the original app after replacement, clearing, direct revocation and local expiry.

The revised app passed **70 of 71 steps with the default 4 KiB pages** and **71 of 71 with 16 KiB pages** against each of the three personal agents. Two earlier runs with Python missed the two-second startup limit. Both were inconclusive. The repeat ran the Python tests first and staggered the two launches, with the same two-second limit.

The one failure was `permissive-line / astral-limit`. The case sends 1,000 copies of a four-byte character. With 4 KiB pages, SQLite split the string across two pages. The app returned the correct text, but the file check failed because it looks for all 4,000 bytes in one piece. A separate test read the complete value from the database and through the app after a restart. After revocation, it found no complete copy of even one of those characters in the files it inspected. With a new database using 16 KiB pages, the string fit in one piece.

## `v0.2.0-draft.5`

At tagging, only the Rust personal agent was run. The follow-up above includes the later Go and Python runs.

The [recipient check](conformance/README.md) passed all 71 steps with the reference recipient and with Bento, including offline expiry. The recipient check's own test, `make recipient-check-selftest`, passed: the check caught all 194 deliberately broken cases.

The [Chrome check](conformance/CHROME.md) passed in Chrome 158.0.8127.108. Bento held the exact approved text at version 1 and the expected replacement at version 2. After the person clicked Stop sharing, the first read that followed returned no answer, and Bento cleared its held text.

Draft 5 moves the code under `implementations/` and `demo/` and gives each rule of the specification a BCP 14 keyword. The recorded examples are the same as in draft 4. [CHANGELOG.md](CHANGELOG.md) lists the readings the editor chose where the old wording left room. The Rust personal agent's runtime code is the same as in draft 4; only file paths in its test code changed with the move. So it still uses database schema version 20 and opens a draft 4 data directory.

## `v0.2.0-draft.4`

Only the Rust personal agent was run. The Go agent was not run again.

The [recipient check](conformance/README.md) passed all 71 steps with the reference recipient and with Bento, including offline expiry.

The [Chrome check](conformance/CHROME.md) passed in Chrome 158.0.8127.108. Bento held the exact approved text at version 1 and the expected replacement at version 2. After the person clicked Stop sharing, the first read that followed returned no answer, and Bento cleared its held text.

Draft 4 adds one rule a company agent meets: a request whose `question`, `purpose` or `account` holds a character Unicode marks Default_Ignorable_Code_Point gets 400. It also says how a personal agent uses `Sec-Fetch-Site` to tell the screen's own posts from another site's. In the Rust personal agent, the owner API's JSON decision route now works only when the agent starts with `OPENANGEL_TEST_ACTIONS=1`, because the screen is the person's only way to a permission (section 5, rule 1). The recipient check starts it that way.

The Rust personal agent uses database schema version 20 in draft 4 and requires a new data directory when moving from draft 3.

## `v0.2.0-draft.3`

### Browser results

The Chrome check starts in Bento's settings and uses the normal signed-in owner pages, here in Chrome 158.0.8127.91. With the first Go revision tested (`7919dfb`), clicking Share returned 403 on both attempts. Each attempt ended at that first failure. The Stop sharing failure on this revision was seen separately, in the walkthrough under `v0.2.0-draft.1` below.

Both the Rust personal agent and a later Go revision (`c68a2e2`) completed the Chrome check. Bento held the exact approved text at version 1 and the expected replacement at version 2. After the person clicked Stop sharing, the first read that followed returned no answer, and Bento cleared its held text. In Rust the owner entered a new private note and a scripted model drafted the update. In Go the owner entered the replacement text directly. The Chrome check runs against Bento. The recipient check covers offline expiry with each recipient.

Since this draft, the specification requires the no-referrer policy on every response from the consent path, including a redirect to sign in and an error. `v0.2.0-draft.2` required it only on the screen. The draft also says that HTML error pages there must prevent framing, and that a signed-in person must be able to submit the decision in a browser. [Protocol specification](spec/openangel.md)

### Recipient results

The recipient check passed all 71 steps in each pairing: Rust with the reference recipient, Rust with Bento, the later Go revision with the reference recipient, and the later Go revision with Bento. These runs include offline expiry. The Chrome check above covers the owner's decisions.

On `v0.2.0-draft.2`, the Rust/Bento run passed 70 of 71 steps. Its share-once check reported that the answer was already expired. The run did not record when the check sampled it. Pausing the checker while Bento kept running reproduced that message. Since `v0.2.0-draft.3`, the check reports a missed observation window as a fixture error with a nonzero exit. A recipient that reports a wrong deadline during the window still fails.

## `v0.2.0-draft.1`

Each personal agent ran with both recipients. Some steps in the recipient check use a scripted peer.

| Company agent | Rust personal agent | Go, first run | Go, repeated with the same programs |
| --- | --- | --- | --- |
| Reference recipient | 71 passed | 70 passed, 1 failed | 71 passed |
| Bento | 71 passed | 69 passed, 2 test fixture errors | 71 passed |

On the first reference run, the recipient read a share-once answer after its deadline. The two Bento errors happened when the test fixture missed its own observation window. Repeat timings support that explanation. The repeats with unchanged programs showed that a separately built personal agent could exchange approved answers and updates with both recipients.

The recipient check makes the person's decisions through a test control. In a separate walk through the Go agent in Chrome, a signed-in person could see the proposed answer. Clicking **Share** returned HTTP 403. Clicking **Stop sharing** on an existing permission also returned HTTP 403. The Go agent had refused submissions from its own pages. This applies to the Go build tested then.

## Reporting a result

When checking another implementation, record both browser actions next to the recipient-check result. A useful report names the program and browser versions, says whether the recipient received the approved text, and says what it held after its first read following a stop. Use fictional text.
