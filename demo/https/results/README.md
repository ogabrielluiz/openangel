# Private HTTPS observations

On 13 and 14 December 2026 the [two-app exercise](../README.md) ran with a Rust personal agent on a Mac mini and two apps on a MacBook. The personal agent accepted HTTPS from the app machine over a private network. The apps each used an HTTPS loopback origin on the MacBook. Firefox followed the normal sign-in, registration and consent pages.

## What the person shared

The driver approved a different pair of sentences for each app. The drafter works from [fixed sentences](../scenario.py). It also sees a note about a neighbour's order that neither app should receive.

| App | Shared preference | Extra fact approved only for this app | Visible effect |
| --- | --- | --- | --- |
| Lunch Club, TypeScript | Wraps and risotto | Twenty minutes to cook | A spinach hummus wrap and mushroom risotto appear in a 20-minute menu. |
| Market Day, Python | Wraps and risotto | A taste for frittata | The list includes tortillas, rice and eggs. |

A registration lets an app ask a question. The owner still has to approve sharing. In a separate run the driver [declined registration in Lunch Club and declined sharing in Market Day](declined-apps.jsonl). The [personal agent](declined-issuer.jsonl) registered only Market Day and prepared a preview for it. Neither app read an answer. Run `make https-lab-test` from the repository root to check that record too.

## Two machines on a private network

In the short run the owner signed out after both apps restarted. On signing back in, the browser landed on the owner's home page. The driver followed the link to Lunch Club's permission and stopped sharing. Lunch Club's next read reported revocation, and restoring its old credentials left it revoked. Market Day continued to show the approved shopping list. This run used the **Check for updates** button.

In the timed runs the owner added one note to replace wraps with curries and keep risotto. Lunch Club changed Monday's meal to coconut chickpea curry. Market Day replaced the tortillas with coconut milk. The time limit still applied only to the menu and the list still included eggs.

### Scheduled reads

Both [apps](steady-apps.jsonl) renewed version 1 before receiving version 2. The [gateway](steady-issuer.jsonl) observed 3,660.372 seconds between the first reads of each version for Lunch Club and 3,660.376 seconds for Market Day. The person made no second edit. Each app acknowledged version 2 before restart and read it again after restart.

The owner stopped Lunch Club just after a successful read. Lunch Club learned of the stop 1,829.238 seconds later on its next scheduled read. The stop did not interrupt Market Day. These settings give the app 61 minutes to use an answer, and the two SDKs normally check halfway through that window. The delay depends on when the person stops sharing.

### Service outage

After the edit, the [personal agent](outage-issuer.jsonl) stopped for 3,640 seconds. The gateway returned HTTP 503 for the first twelve seconds, then its HTTPS listener closed. The [apps](outage-apps.jsonl) retained the original deadlines through both failures. The last active samples came 1.936 seconds and 1.790 seconds before those deadlines. Both pages showed their standard selections while the agent was still down.

| App | First observation of local expiry after `useBy` | First read of version 1 to first read of version 2 |
| --- | --- | --- |
| Lunch Club | 94 ms | 3,661.474 s |
| Market Day | 35 ms | 3,661.260 s |

The expiry figures measure when the driver observed the empty answer. They cannot pinpoint when the app discarded it. After restart, both apps obtained the replacement on their own schedules. The owner then stopped sharing with Market Day. A manual check delivered the revocation. Restoring the app's earlier credentials left it revoked. Lunch Club continued to read version 2.

## Fifteen hours with the app tabs closed

On 14 and 15 December we ran all three services on one Mac mini using [`58e7e33`](https://github.com/ogabrielluiz/openangel/commit/58e7e338291f901bf00aaf531a0222e299aa2b46). This run used Node.js 26.14.0, Python 3.12.16, Playwright 1.65.3 and Firefox 159.0. The SDK packages were the same ones used on the two machines.

After both apps acknowledged version 2, the [browser driver](overnight-apps.jsonl) closed the two app tabs at 23:24:06 UTC and reopened them at 14:24:06 UTC the next day. The app processes kept running. The [personal agent](overnight-issuer.jsonl) recorded 29 renewals of version 2 for each app during those 15 hours. Every renewal arrived before the previous deadline. Both apps showed the current selection on the first view after reopening.

The owner's 12-hour sign-in had expired. After restarting both apps, the driver signed back in, opened the original Lunch Club permission and stopped sharing. Lunch Club learned about the stop on its next scheduled read, 1,829.296 seconds later. It stayed revoked through another restart. Market Day continued to receive version 2.

Two earlier attempts ended when the host restarted. The 15 hours here come from one uninterrupted run with fresh credentials and permissions.

## Check the observations

From the repository root, run the following with Python 3.11 or newer.

```sh
cd demo/https
python3 -B verify.py smoke results/smoke-apps.jsonl results/smoke-issuer.jsonl
python3 -B verify.py steady results/steady-apps.jsonl results/steady-issuer.jsonl
python3 -B verify.py outage results/outage-apps.jsonl results/outage-issuer.jsonl
python3 -B verify.py steady results/overnight-apps.jsonl results/overnight-issuer.jsonl --idle-hours 15
```

Each JSON line describes one observation in UTC. The two-machine runs used separate clocks. For timing within an agent, the checker uses that agent's own record.

- [Browser and app observations](smoke-apps.jsonl) include the selected preview, list checks, restart state and stop action. A `matched` view means the driver checked the returned rows against the expected selection and the rendered list against those rows. The driver also scanned the app's credentials, receipt and saved copy for the exercise's food and time terms.
- [Issuer observations](smoke-issuer.jsonl) include discovery, registrations, token issuance, draft inputs by category and successful reads. Each `matches` value records the gateway's exact comparison against the expected answer for that app and version, or the expected absence of an answer on revocation. `received` is the version the app acknowledged. `successful_reads` counts HTTP 200 replies including terminal replies.
- The [checker](../verify.py) reconciles the records. The records contain comparisons in place of answer text. They omit login codes, identifiers for connections, tokens, host addresses and screenshots. They support replaying the checks. They cannot independently reconstruct what the gateway saw.

## Reproduce the setup

The two-machine timed runs and refusal checks used [`734a56c`](https://github.com/ogabrielluiz/openangel/commit/734a56cdddb6b6d00f0a3a002c9ba57c4f92db8c). The short run used [`f3488db`](https://github.com/ogabrielluiz/openangel/commit/f3488dbbdef5558246a723fe5b497b065b5c188d). It exercises a correction to the driver. An earlier attempt with the tabs closed for 15 hours timed out looking for **Stop sharing** on the home page after sign-in. The agent never received that stop. We excluded the incomplete run.

The MacBook ran Node.js 25.2.1, Python 3.12.12, Playwright 1.65.3 and Firefox 159.0. The SDKs came from the `openangel-sdks` artifact of [build 48922765204](https://github.com/ogabrielluiz/openangel/actions/runs/48922765204) at `cb2bae6`. If the artifact has expired, use `make sdk-build` as described in the [setup instructions](../README.md). A rebuild may produce different package bytes.

| Installed package | SHA-256 |
| --- | --- |
| `openangel-sdk-0.1.0-alpha.1.tgz` | `367eb05ebe97c9bfab31971fd395c16b9d0b5b172ff7571d25a98444e812e46d` |
| `openangel_sdk-0.1.0a1-py3-none-any.whl` | `f16cb6344cb328758c12fa92d31cb325091d4565fc86583b9691e6dcf036890f` |

These are two apps maintained in this project. Registration and the SDKs came after the draft 6 tag. Both SDKs keep the answer in memory. Restart restores an old copy of app credentials while the receipt stays current in a different directory. Rolling back both directories together is outside this exercise. The [deletion checks](../../../conformance/README.md#deletion-and-recovery-check) cover the separate recipients that persist answer text.
