# Two apps on a private network

One person tells their personal agent that they like wraps and risotto. Lunch Club asks about quick lunches. Market Day asks what to buy. The person shares the time limit only with Lunch Club and their taste for frittata only with Market Day. One new note replaces wraps with curry for both apps.

This exercise uses the [Rust personal agent](../../implementations/personal-agent/README.md), its browser screens, the [registration experiment](../../docs/registration.md) and the two [installed SDKs](../../sdks/README.md). The apps adapt the Reading Room examples. Lunch Club also uses [Bento's dish picker](../../implementations/bento/src/pick.ts). They have separate accounts, origins, credentials, permissions and storage. The draft and exclusion check use a [small set of fictional sentences](scenario.py). Use only those sentences here.

To check the saved results without a network, run `make https-lab-test` from the repository root with Python 3.11 or newer. This replays [observations](results/) and tests the checker with altered evidence. A live run takes real time.

## Choose a run

| Trial | What to look for | Allow |
| --- | --- | --- |
| `smoke` | Register, share, restore both apps and sign out. Sign back in, revoke Lunch Club, restore it again and read Market Day. | A minute |
| `steady` | Both apps renew and then use curry automatically. After the restarts, Lunch Club notices revocation on its own schedule. | Two hours |
| `outage` | The agent stops. Each app sees HTTP 503, then loses the connection, returns to its standard selection at expiry and recovers on its own. Revoke Market Day this time. | 75 minutes |
| `manual` | Make each decision in your own test browser. | Up to the configured lifetime |

Use two machines you control on one private network, with no inbound forwarding. The personal agent listens behind a temporary TLS gateway on the first machine. The gateway accepts only the second machine's IPv4 address and blocks the owner API. The two app servers and Firefox run on the second machine. Their HTTPS return addresses are IPv4 and IPv6 loopback. The gateway and drafting fixture talk to the Rust process over loopback on the first machine.

**Keep this lab private.** The login files, test keys, issued app credentials, screenshots and owner database are sensitive even with the test data. Use two fresh, owner-only directories outside the checkout. The apps share a local user account with the test driver, so there is no OS isolation between them. Use a test machine you trust. Never add the temporary CA to system trust.

## 1. Prepare both machines

Start in the same revision of this repository on both machines. Use Python 3.11 or newer. Keep both machines awake with their clocks synchronized. Run the following on **each** machine and keep the shell open.

```sh
umask 077
WORK=$(mktemp -d)
python3 -B demo/https/clocks.py > "$WORK/clock-start.json"
```

The optional clock sanity check sends two HTTPS HEAD requests with curl to Google and Apple. It uses the Date headers and rejects a difference above ten seconds, including transit time and rounding. A cached response can also fail the check. Use trusted time synchronization on each machine throughout the run as required by [section 6](../../spec/openangel.md#6-transport).

On the **agent machine**, install the repository's Rust toolchain with rustup and run the following.

```sh
cargo build --locked --bin openangel-agent
printf '%s\n' "$WORK"
```

On the **app machine**, use Node.js 25 or newer, npm, uv, OpenSSL 3 or newer, NSS `certutil`, SSH and IPv6 loopback. Copy [lab.env.example](lab.env.example) to `$WORK/lab.env` and edit it. Set `AGENT_WORK` to the directory printed by the agent machine. Choose the SSH destination for that machine and the two private addresses used on the LAN. Keep `TRIAL=smoke` for the first run.

```sh
. "$WORK/lab.env"
export PLAYWRIGHT_BROWSERS_PATH="$WORK/browsers"
uv venv --python 3.12 "$WORK/venv"
PY="$WORK/venv/bin/python"
uv pip install --python "$PY" playwright==1.65.3
"$PY" -m playwright install firefox
```

Use the unpacked `openangel-sdks` artifact from a trusted [main branch build](https://github.com/ogabrielluiz/openangel/actions/workflows/check.yml?query=branch%3Amain), or build the packages with pnpm 10.

```sh
pnpm --dir sdks/typescript install --frozen-lockfile
make sdk-build
PACKAGES="$PWD/target/sdks"
```

For downloaded packages, skip the build and set `PACKAGES` to the directory containing the tarball, wheel and `SHA256SUMS`. The manifest checks the bytes. Its trust depends on where you got it.

```sh
"$PY" -B demo/https/stage.py "$WORK" "$PACKAGES"
"$PY" -B demo/https/certificates.py "$WORK/certs" "$AGENT_IP"
scp -p "$WORK/certs/personal.pem" "$WORK/certs/personal.key" "$AGENT_SSH:$AGENT_WORK/"
```

The signing key is temporary. Each service has a different two-day certificate. The app processes trust the lab CA for their own requests. Firefox loads it in an empty profile created for the exercise. Only the personal agent's leaf certificate and key need to cross machines.

## 2. Start one issuer

On the **agent machine**, set `AGENT_IP`, `APP_IP` and `TRIAL` to the same values. For example, replace the addresses below with the ones in your file.

```sh
AGENT_IP=10.20.30.40
APP_IP=10.20.30.41
TRIAL=smoke
IDLE_HOURS=0
set --
if [ "$TRIAL" = outage ]; then set -- --outage; fi
python3 -B demo/https/issuer.py --binary "$PWD/target/debug/openangel-agent" \
  --directory "$WORK/$TRIAL" --certs "$WORK" --host "$AGENT_IP" --peer "$APP_IP" \
  --lifetime "$((10800 + 3600 * IDLE_HOURS))" "$@"
```

Leave this process running. It writes `origin` in the trial directory when ready. It creates a new owner and seeds four fictional notes. Never point this at a real owner database.

## 3. Run the apps

On the **app machine**, transfer the sign-in code for the temporary owner through SSH. The controller signs in to the personal agent's page. Neither app needs this code. Never transfer the owner API token.

```sh
. "$WORK/lab.env"
mkdir "$WORK/$TRIAL"
scp "$AGENT_SSH:$AGENT_WORK/$TRIAL/origin" "$WORK/$TRIAL/origin"
scp "$AGENT_SSH:$AGENT_WORK/$TRIAL/owner/sign-in-code" "$WORK/$TRIAL/login"
```

For an automated run, start the browser driver and then reconcile the two records. A nonzero exit or an incomplete trace means the run has no passing result.

```sh
"$PY" -B demo/https/run.py "$WORK" "$TRIAL" --idle-hours "$IDLE_HOURS"
scp "$AGENT_SSH:$AGENT_WORK/$TRIAL/events.jsonl" "$WORK/$TRIAL/issuer.jsonl"
"$PY" -B demo/https/verify.py "$TRIAL" "$WORK/$TRIAL/events.jsonl" \
  "$WORK/$TRIAL/issuer.jsonl" --idle-hours "$IDLE_HOURS"
```

For the [unattended test](results/README.md#fifteen-hours-with-the-app-tabs-closed), set `TRIAL=steady` and `IDLE_HOURS=15` on both sides before starting. After version 2 arrives, both app tabs close. The processes must renew while the tabs stay closed. The checker requires reads with advancing deadlines, no gap in coverage and the current answer on each app's first view after reopening. For a single-machine check, set the peer and host to that machine's same private IPv4 address and use different work directories. Label such a run separately.

The personal agent's [owner session](../../implementations/personal-agent/src/store/session.rs) lasts 12 hours. The apps can still renew their permissions after the owner signs out. When the browser asks the owner to sign in again, the driver uses the test login code and follows the link for the original permission before choosing **Stop sharing**. The short run forces sign-out to exercise that path without the wait.

### Try the decisions yourself

Use a fresh `manual` trial and transfer the two files as above. Run the following in a graphical session instead of the automatic driver.

```sh
"$PY" -B demo/https/walkthrough.py "$WORK"
```

1. Choose **Connect with OpenAngel** in Lunch Club. Register the app. The next screen asks separately about sharing. Uncheck the sentence about frittata and choose **Keep current**. Clear **Show me each new text first**, because in this exercise the new texts go out with nobody at the screen. Then choose **Share**.
2. Make the same choices in Market Day but uncheck the sentence about cooking time. Look for tortillas, rice and eggs.
3. On the personal agent's tab enter `Replace wraps with curries and keep risotto.` and choose **Keep this note**. Each app should change on a scheduled read after an hour.
4. Choose **Stop sharing** on one permission. In that app choose **Check for updates** to see the standard selection. The other app should still be connected.
5. Press Return in the terminal to close the browser and the two apps.

**When does sharing stop?** The personal agent stops returning the answer when the owner revokes permission. An app can still have the previous answer until it learns about the stop or reaches `useBy`. The apps in this exercise normally check halfway through a 61-minute window. A stop just after a read can take about half an hour to reach the app. **Check for updates** asks the app to read now. If the personal agent is offline, a failed read cannot extend the deadline.

To run just the refusals in a fresh manual trial, add `--check-refusals`. This declines registration for Lunch Club and declines sharing after registering Market Day. It checks that neither app has a permission.

## 4. Inspect and clean up

The browser driver writes its observations to `events.jsonl` and screenshots to `screens/` under the trial directory. The gateway records each successful permission read with its version, deadline, acknowledgement and an exact-text comparison. It omits the answer, permission id and credentials. The [checker](verify.py) compares the two traces and fails on a missing stop, a bad deadline or a different answer.

Stop the issuer with Ctrl+C and check both clocks again. To run another case, choose a new trial name in the file and on the agent machine, then repeat steps 2 and 3. To repeat the same case, use fresh directories. Once finished, remove the two private work directories including the owner database, browsers, credentials and test keys. Keep only the non-sensitive observations you need.

## How to interpret the result

- **Automatic update.** Both SDKs use their own schedulers. Opening a list reads local state. The driver acknowledges the initial answer and later checks the version 2 receipt. It never requests a successful manual refresh to obtain version 2.
- **Outage.** The personal process stops after the note is saved. The gateway first returns 503 for twelve seconds. The listener then closes. The service starts again at the same address with the same database after 3,640 seconds. The apps each have a 3,600-second window. No clock is moved.
- **Recovery.** Both SDKs keep the text in memory. The driver restores the earlier app credential directory, leaving the current receipt untouched. An active app starts without text until it reads again. A revoked app must stay revoked. Use the separate [deletion checks](../../conformance/README.md#deletion-and-recovery-check) for recipients that persist answer text. Protect receipts outside the backup boundary in a deployment.
- **Scope.** The check covers the fixed questions, sentences, menus and two test accounts. The browser checks the returned lists and layout. The storage scan checks literal terms in the app state, receipt and saved credentials. The exercise cannot establish semantic privacy for arbitrary prose, provider retention, physical erasure, recommendation quality or independent adoption.
