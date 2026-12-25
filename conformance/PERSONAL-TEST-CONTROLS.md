# Personal agent test controls

The [personal check](README.md#personal-agent-check) starts the executable as
`serve --listen 127.0.0.1:<port> --data-dir <temporary-state>` with
`OPENANGEL_TEST_ACTIONS=1` and the caller's `PATH`. The real-agent fixture in
the recipient check uses the same owner controls. It adds
`--origin http://127.0.0.1:<relay-port>` to the launch arguments, because the
company reaches the agent through a relay. Each `returnTo` has the agent's
origin as `iss`: that address, or the listen address without `--origin`. The
direct check allows five seconds for startup. The recipient check allows
two. By then an unauthenticated `GET /openangel/permissions/probe` should
return 401 and the state directory should contain a file called `owner-token`
with the owner bearer token on one line. Keep all state in that directory.
Both checks stop the process and remove the directory at exit. A launcher
script should use `exec` to start the agent. Handle SIGTERM within one second
for the recipient check.

Send JSON for the owner posts below and authenticate each owner call with
the bearer token.

| Owner request | Body | Expected reply |
| --- | --- | --- |
| `POST /owner/clients` | `clientId`, `name`, `returnAddress` | 201 with `clientSecret` |
| `POST /owner/requests/{request}` | `decision: "share"`, `mode: "shareOnce"` or `"keepCurrent"`, and `text` | 200 with `returnTo`, the registered URL plus `iss`, `request` and `permission` |
| `DELETE /owner/answers/{permission}` | Empty | 204 when the answer is set aside |
| `POST /owner/answers/{permission}` | `text` | 200 with a JSON object when a replacement is approved |
| `DELETE /owner/permissions/{permission}` | Empty | 204 when the permission is revoked |

The direct check uses the returned client secret for the standard OAuth grant. It
takes the permission ID from `returnTo` without navigating there and uses
`request` on the first wire read and `received` on later reads. The test asks
for six seconds of sharing and a two-second use period. For a second request
it asks for one second of sharing and waits until that second has passed
before the first read. Pick a `decideBy` that leaves time for this read.
The agent and checker run on the same machine. The checker rounds the
start and end of the observed interval down to the precision of the wire
timestamp before comparing deadlines. It reports an unsupported owner
control or a missed timing window as a fixture error.

With [`--open-limit N`](README.md#checking-a-known-request-limit), the direct
check also registers a second company and uses the `doNotShare` control
below. Allow time for the checker to fill the configured limit and exercise
both decisions before the first deadline. It checks capacity after approval
without following the browser return, then makes the first read.

### Additional controls for the recipient check

| Owner request | Body | Expected reply |
| --- | --- | --- |
| `GET /owner/requests/{request}` | Empty | 200 with the original `account`, `lastsSeconds` and `stopWithinSeconds` |
| `POST /owner/requests/{request}` | `decision: "doNotShare"` | 200 with `returnTo`, the registered URL plus `iss` and `request` alone |
| `GET /owner/history` | Empty | 200 with `entries` in chronological order and `after: null` |

Return 404 for an unknown or closed request. The recipient check reads
history immediately after the reply. Include the permission ID in
`permission` and the timestamp used to calculate the deadline in `at`.
Use `kind: "version"` when a version takes effect and `kind: "read"` for
each 200 read. For a read, include the returned `version`, or `null` when
there was no answer.

### Scope

The launch arguments and owner controls are conventions for these local
fixtures and are outside the protocol. Enable scripted decisions only on
loopback with disposable state. The sender must send an explicit null answer
when expired or revoked. A company agent follows the separate status-first
rule and acts on either terminal status even if a faulty sender includes an
answer. [Protocol sections 3 and 4](../spec/openangel.md#3-asking).
