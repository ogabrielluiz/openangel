# Personal agent test controls

The [personal check](README.md#personal-agent-check) starts the executable as
`serve --listen 127.0.0.1:<port> --data-dir <temporary-state>` with
`OPENANGEL_TEST_ACTIONS=1` and the caller's `PATH`. The real-agent fixture in
the recipient check uses the same launch arguments and owner controls. The
direct check waits for an unauthenticated `GET /openangel/permissions/probe`
to return 401, then reads the bearer token from `owner-token` in the state
directory. It stops the process and removes the directory at exit. A launcher
script should use `exec` to start the agent.

Send JSON for the owner posts below and authenticate each owner call with
the bearer token.

| Owner request | Body | Expected reply |
| --- | --- | --- |
| `POST /owner/clients` | `clientId`, `name`, `returnAddress` | 201 with `clientSecret` |
| `POST /owner/requests/{request}` | `decision: "share"`, `mode: "shareOnce"` or `"keepCurrent"`, and `text` | 200 with `returnTo`, the registered URL plus `request` and `permission` |
| `DELETE /owner/answers/{permission}` | Empty | 204 when the answer is set aside |
| `POST /owner/answers/{permission}` | `text` | 200 with a JSON object when a replacement is approved |
| `DELETE /owner/permissions/{permission}` | Empty | 204 when the permission is revoked |

The check uses the returned client secret for the standard OAuth grant. It
takes the permission ID from `returnTo` without navigating there and uses
`request` on the first wire read and `received` on later reads. The test asks
for six seconds of sharing and a two-second use period so both deadlines can
be observed on one machine. It compares timestamps with the local request
intervals at the precision of the wire times.

The launch arguments and owner controls are conventions for these local
fixtures and are outside the protocol. Enable scripted decisions only on
loopback with disposable state. The sender must send an explicit null answer
when expired or revoked. A company agent follows the separate status-first
rule and acts on either terminal status even if a faulty sender includes an
answer. [Protocol sections 3 and 4](../spec/openangel.md#3-asking).
