# Run your first OpenAngel check

Suppose a neighborhood app wants to suggest events. Its **company agent** asks which activities the person enjoys. The **personal agent** lets the person see the question, the purpose and the proposed answer. If the person approves “gardening, walking”, the company agent can read those words and use them to suggest events.

Start with two working agents. Then replace [the company agent](#write-one-company-route) or [the personal agent](#try-a-personal-agent). You can write either in any language.

The [specification](../spec/openangel.md) defines what the agents send each other. The checker uses extra local controls to act as the app, the browser and the owner. Keep those controls on loopback with fictional data. Run only programs you trust. The company process inherits your shell environment.

## Check your setup

Use a shell on macOS or Linux with Git, [rustup](https://rustup.rs/), a C compiler and Python 3.11 or newer for the Python examples. The first build may download the [pinned Rust toolchain](../rust-toolchain.toml). You need no account, model or API key.

Start in a directory where you can clone the public repository. If you already have a checkout, start at `git rev-parse HEAD` in its root. Keep the commit ID with your results. These commands use the tools on `main`, which follow Draft 8. Draft 8 adds `iss` to the browser return ([proposal 0015](../proposals/0015-the-return-names-the-personal-agent.md)). The other permission messages are the same as in drafts 6 and 7.

```sh
git clone --depth 1 https://github.com/ogabrielluiz/openangel.git
cd openangel
git rev-parse HEAD
cargo build --locked --workspace --bins --target-dir target
repo=$PWD
check="$repo/target/debug/openangel-recipient-check"
person="$repo/target/debug/openangel-agent"
company="$repo/target/debug/openangel-reference-recipient"
```

Keep the same shell open. Create a temporary directory outside the checkout. The checker starts and stops both processes for you.

```sh
work=$(mktemp -d)
cd "$work"
pwd
"$check" --agent "$person" --steps initial,connect,declined,connected -- "$company"
```

Expect four `PASS` lines. Each case starts fresh. In `declined`, the person says no. In `connected`, the checker sees the company agent read version 1 from the personal agent.

**`--agent` selects the personal executable. Everything after `--` is the company command and its arguments.** Keep one side unchanged while you work on the other.

## Write one company route

The checker first asks what the app holds. This Python server reports the empty state over the [company test interface](../conformance/TEST-INTERFACE.md#get-personalization). It sends no protocol messages. It skips access logs because the browser return you'll add later carries identifiers in the URL.

```sh
cat > company.py <<'PY'
import os
from http.server import BaseHTTPRequestHandler
from socketserver import TCPServer


class Company(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path != "/personalization":
            self.send_error(404)
            return
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(
            b'{"attempt":"none","state":"none","paragraph":null,"version":null,"useBy":null}'
        )

    def log_message(self, *args):
        pass


host, port = os.environ["OA_LISTEN_ADDR"].split(":")
if host != "127.0.0.1":
    raise SystemExit("Use the local checker")
TCPServer((host, int(port)), Company).serve_forever()
PY
"$check" --steps initial -- python3 -I company.py
```

Expect `PASS initial | none with null answer fields`. Leaving out `--agent` uses `openangel-agent` beside the checker.

**Try a failure on purpose.** The next step acts as a person choosing to connect.

```sh
"$check" --steps connect -- python3 -I company.py
```

Expect `FAIL connect` and exit code 1. Python answers HTTP 501 because the program has no `do_POST`. The next job is to handle `POST /connect`. The [recorded exchange](../examples/lunch-paragraph/README.md) shows the messages on the wire.

## Get to the first answer

Change the step as you add each behavior. Read the [configuration](../conformance/TEST-INTERFACE.md#configuration) from the environment. Be ready within two seconds and wait for the checker to initiate a connection.

| Run with `--steps` | What to implement |
| --- | --- |
| `connect` | On `POST /connect`, [get a token](../spec/openangel.md#2-getting-a-token) and [ask one question](../spec/openangel.md#sending-a-request). Tie the returned handle to this browser and account. Set a session cookie and return `goTo`. |
| `declined` | On [`GET /return`](../conformance/TEST-INTERFACE.md#get-return), check the browser session, the request handle and `iss`, the origin of the personal agent you asked. A valid return without `permission` ends the attempt. Show the usual events. |
| `connected` | When the browser brings back a permission ID, [read the permission](../spec/openangel.md#connecting) with `?request=` and the saved handle. Take the answer only from the personal agent. Save the result before responding. |
| `other-browser,wrong-handle,wrong-agent,return-twice` | Ignore returns in the wrong session, with a different request, from another personal agent, or after the first return. |
| `new-version,set-aside,reshare,revocation` | On [`POST /sync`](../conformance/TEST-INTERFACE.md#post-sync), use `?received=` with the highest version kept for this permission, or 0 if none. An active permission can have no answer. A revoked or expired permission ends reads. |

These commands still use the reference company. To check your program, replace `"$company"` with your whole command, for example `python3 -I company.py`. Keep each argument separate. If you set `company` instead, give it just the path of one executable. A launcher script should use `exec` so the checker can stop the agent.

List the cases, try one by name, then run the suite. Run the last command separately once you support [`OA_FACTS_PATH`](../conformance/TEST-INTERFACE.md#restoring-an-older-state-file).

```sh
"$check" --list-steps
"$check" --cases first-read-expired -- "$company"
"$check" -- "$company"
"$check" --check-restores -- "$company"
```

The full run has [33 steps with the personal executable](../conformance/README.md#real-personal-agent) and [39 with scripted replies](../conformance/README.md#scripted-personal-agent). The five restore cases put back an older copy of the file that holds the answer. They do not change the file that says how the connection stands. [Check your actual storage and backups](deletion.md) separately.

**Try the product, too.** Approve “gardening, walking” and check the app suggests a community garden day. Remove the answer and check the app returns to the general list. Approve “music”, then revoke. Verify the suggestions stop using that preference when the agent learns of revocation or reaches `useBy`, whichever comes first. The checker can't see the event list.

In the test interface the checker triggers reads with `POST /sync`. In your app, decide when to refresh. Enforce [the deadline on a held answer](../spec/openangel.md#holding-an-answer) even if the personal agent is offline.

## Try a personal agent

The [personal test controls](../conformance/PERSONAL-TEST-CONTROLS.md) describe the launch arguments, owner token and local choices. The direct check needs only Python and a personal executable. To skip the Rust build, set `repo` to the absolute path of the checkout and `person` to the absolute path of your executable.

```sh
python3 -I -B "$repo/conformance/personal_check.py" --agent "$person"
```

Expect five `PASS` lines covering expiry, clearing, resuming and revoking. If you started with the sample, set `person` to your executable and repeat.

To test the pair, follow [Check your setup](#check-your-setup) to build the tools and set `check` and `company`. Set `person` back to your executable. Implement the [additional owner controls](../conformance/PERSONAL-TEST-CONTROLS.md#additional-controls-for-the-recipient-check). The recipient checker gives the personal agent two seconds to start, compared with five in the direct check.

```sh
"$check" --agent "$person" --steps declined,connected,revocation -- "$company"
```

Also try the [person's decision](../spec/openangel.md#the-person-decides) with scripted choices disabled. Can they see the exact text, decline, and later stop sharing?

## Read a result

- `PASS` (exit 0 if all checks pass) covers the selected behavior. Record which cases you ran.
- `FAIL` (exit 1) identifies a failed check. For a recipient failure, read the step and case names before the finding. Reproduce just that case.
- `ERROR` (exit 2) means the setup prevented a verdict. If a program couldn't start, check its path, execute permission and interpreter.

If a process starts but exits before it's ready, the recipient checker reports `FAIL` for the company agent under test. It reports `ERROR` for the personal agent it needs as a peer. The direct personal check also treats a startup failure as `ERROR`.

If a Python server starts too slowly, check for a hostname lookup in `HTTPServer.server_bind`. It can take longer than the two-second startup window even on loopback. The starter uses `TCPServer` with the numeric address to skip that lookup.

These are the direct commands' exit codes. GNU Make returns 2 for any failed recipe. If you're stuck, [report even a partial attempt](https://github.com/ogabrielluiz/openangel/issues/new?template=implementation-report.yml) with the commit ID, case and first unexpected result. Leave out credentials, sign-in links, personal data and raw logs.
