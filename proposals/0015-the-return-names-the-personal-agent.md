# 0015 The return names the personal agent

## Status

in the specification

## Summary

After a decision, the browser goes back to the company with a request handle and, after a yes, a permission id. Nothing in that return says which personal agent it comes from. With this proposal the personal agent adds its own origin to the return, as `iss`. The company agent compares it with the personal agent that it asked. A return that names another one, or none, does nothing.

## Problem

Section 3 of draft 7 says what the personal agent adds to the company's return address: "It MUST add `request`, and after a yes it MUST add `permission`, the id of the new permission." The company agent checks `request` against the handle that it kept, in the browser session that it kept it for (section 4, "Connecting").

Both of these checks use what the company agent already has. Neither tells it who made the return. That matters because each person has their own personal agent, and a company agent works with many. They can all send the browser to the same return address. When a return comes from another personal agent than the one that the company asked, the company cannot see the difference. It then takes the permission id to the personal agent that it asked, which did not make it and should not have it.

OAuth has the same problem, calls it a mix-up, and gives two ways to prevent it ([RFC 9700, section 4.4](https://www.rfc-editor.org/rfc/rfc9700.html#section-4.4)).

## What changes for a company agent

- It compares `iss` with the origin of the personal agent to which it sent that request. The comparison is character by character, as in [RFC 9207, section 2.4](https://www.rfc-editor.org/rfc/rfc9207.html#section-2.4).
- A return that has no `iss`, has it twice, or has another value does nothing. The attempt stays open, and the right return still counts.
- It keeps the origin in the one form that `iss` has. That is the form of [RFC 6454, section 6.2](https://www.rfc-editor.org/rfc/rfc6454.html#section-6.2): the scheme and the host in lowercase, and no default port. An origin that a person typed can differ from it.

## What changes for a personal agent

- It adds `iss`, its own origin in that form, to each return, after a yes and after a no. Every path of a personal agent is under its one origin, so the origin is enough to name it.
- It has to know the origin at which companies reach it. An agent behind a proxy cannot take it from the address that it listens on.

## Compatibility with earlier drafts

- **New company agent, draft 7 personal agent.** The return has no `iss`, so it does nothing. The company never reads the permission, and the personal agent removes it at `decideBy`. The person can only connect after their personal agent changes.
- **Draft 7 company agent, new personal agent.** It depends on what the company agent does with a member that it does not know. Bento and the reference company agent ignore it and go on. Both SDKs refuse the whole return and answer `ignored`. They have to change before personal agents send `iss`.

No message says which of the two a peer supports. See [proposal 0001](0001-version-in-the-messages.md).

## Privacy and recovery

The company already knows the origin, because it sent the browser there. The origin is now also in the address of the return, beside the request handle and the permission id. An origin can contain a person's name. A company keeps the query of a return out of its logs and referrers, as the [SDK guide](../sdks/README.md) already says. Nothing changes for recovery.

## Options considered

1. Add `iss` to the return. One new member in a redirect, and one comparison in the company agent. OAuth uses the same name for the same purpose, and the [app registration experiment](../docs/registration.md#3-the-owner-decides) already sends it in its own return. This is the author's choice.
2. Give each personal agent its own return address. A company registers another address with each personal agent, and refuses a return that arrives at the address of another one. No message changes. A company that uses one address for all of them gets no error, and no protection either. RFC 9700 says to use this way only when no other is available.
3. Describe the risk in section 8 and require nothing. A company agent that works with one personal agent does not have this problem. Every other company agent has to find its own answer, and a check cannot test it.

## Open questions

- A personal agent can be reachable at two origins, for example one at home and one outside. The sample agent knows one, so a company that asked at the other origin ignores the return. Should `iss` follow the origin at which the company asked?
- Should the company agent tell the person when it ignores a return that names another agent? The samples show their usual page.
- The comparison does not help when a permission id becomes known in another way. Then only the account line on the person's screen shows for whom the answer is.

## Implementation evidence

At [`c13f99c`](https://github.com/ogabrielluiz/openangel/tree/c13f99c3fbe24c750e0a74c1ec989dde79fb636e) the [Rust personal agent](../implementations/personal-agent/README.md) sends `iss` with each return. Its [process test](../implementations/personal-agent/tests/recorder/process.rs) starts it with `--origin HTTP://127.0.0.1:80/` and expects `http://127.0.0.1`. The reference company agent, Bento and both SDKs compare it.

The [recipient check](../conformance/README.md#real-personal-agent) has a new step, `wrong-agent`. It sends a return without `iss`, with another origin, with a slash at the end, and with the right value twice. Each has to do nothing, and the right return has to connect after it. The [personal check](../conformance/README.md#personal-agent-check) now requires the agent's origin in each return.

Run these commands from the repository root.

```sh
cargo test -p openangel-agent --test recorder -- a_return_names
make recipient-check-reference CHECK_ARGS='--steps wrong-agent'
make recipient-check-bento CHECK_ARGS='--steps wrong-agent'
make personal-check
```

## Interoperability results

- `make recipient-check-reference` and `make recipient-check-bento` pair each company agent with the Rust personal agent. Both pass all 72 steps, with a yes, a no and the four returns above.
- `make sdk-check` pairs both SDKs with the Rust personal agent. Each connects and handles a refusal. The [TypeScript tests](../sdks/typescript/test/sdk.test.mjs) and the [Python tests](../sdks/python/tests/test_sdk.py) repeat the four returns against a scripted personal agent.
- For the older peers, the recipient check of draft 7 ran the draft 7 reference company agent and Bento with the new personal agent. Both passed every step with it except `declined`. There the older check itself stops, because it expects the request handle alone after a no. The SDK packages of draft 7 got a return with `iss` by hand, and both answered `ignored`. No script in the repository repeats these runs.

A company agent that works with two personal agents at once has not been tried.

## Decision

On 26 December 2026 UTC the editor chose option 1. The personal agent adds `iss` to the return ([section 3](../spec/openangel.md#the-person-decides)), and the company agent compares it ([section 4](../spec/openangel.md#connecting)). Option 2 changes no message, but a company that uses one address for all personal agents gets no error and no protection. Option 3 would leave each company agent to find its own answer, and a check could not test it. The price of option 1 is that some agents of draft 7 cannot connect with agents that follow this rule. The SDKs have to change before personal agents send `iss`. Nobody but the author has reviewed this rule. The open questions above stay open.
