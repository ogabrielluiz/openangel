# Register an app with the owner's approval

This is the optional `owner-approval-v1` experiment. [Proposal 0011](../proposals/0011-owner-approved-registration.md) is open. [OpenAngel 0.2](../spec/openangel.md#7-not-in-02) leaves provisioning to the operator. The experiment adds a way to obtain the same client credentials without copying them between servers.

**Registration lets an app ask a question.** It gives the app no answer, owner token, notes or permission. The browser visits the personal agent twice on the first connection. First the person recognizes the app's address. Later they see its question, purpose, account and the exact answer they can share.

To see both sides together, [run Reading Room](../sdks/README.md#try-it-locally).

## Try the personal agent

From the repository root, use a private data directory.

```sh
cargo run --bin openangel-agent -- serve --data-dir data --allow-registration
curl http://127.0.0.1:8787/openangel/discovery
```

The agent listens on loopback. Sign in on its own page with the code from `data/sign-in-code`. Omit the flag to disable new registrations. The discovery document then shows `"registration": null` and the registration routes return 404. Existing credentials still work. The agent never needs a model to register an app.

Run `make registration-check` with Rust and Python 3.11 or newer to exercise both configurations, owner sign-in, refusal, expiry, exact return matching, restart and concurrent redemption.

## 1. Check the issuer

Start from a personal agent origin the app already trusts. The origin identifies a single person’s agent. Discovery finds capabilities at that origin. It does not locate a person by email. Configure an allowlist and network egress controls before accepting any user input. Never fetch an arbitrary URL supplied in a form or callback.

The company server sends `GET /openangel/discovery` with no credentials. A 200 has this shape when registration is enabled.

```json
{
  "issuer": "https://me.example",
  "version": "0.2",
  "tokenEndpoint": "https://me.example/openangel/token",
  "permissionsEndpoint": "https://me.example/openangel/permissions",
  "connectEndpoint": "https://me.example/openangel/connect/",
  "registration": {
    "profile": "owner-approval-v1",
    "endpoint": "https://me.example/openangel/registrations",
    "approvalEndpoint": "https://me.example/openangel/register/",
    "challengeMethod": "S256"
  }
}
```

Compare the issuer exactly with the configured origin, including any port. Require the version, profile, method and literal URLs above with that origin substituted. Refuse redirects and stop on a mismatch. Keep credentials bound to the issuer. Older agents can lack this route. For them, explicitly supply the credentials issued by the operator.

## 2. Start from the app

The customer chooses to connect while signed in to the app. Protect this action from cross-site submissions. Generate 32 random bytes on the app server and encode them as unpadded base64url. Keep this 43-character verifier secret. The challenge is the unpadded base64url encoding of SHA-256 of the ASCII verifier, the [S256 calculation](https://www.rfc-editor.org/rfc/rfc7636.html#section-4.2).

Send `POST /openangel/registrations` from the server with `Content-Type: application/json`. The following challenge is a test vector. Generate a fresh one for every attempt.

```json
{
  "returnAddress": "https://reports.example/agent/return",
  "codeChallenge": "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
}
```

The callback is a dedicated HTTPS route on a different origin. Use its exact canonical ASCII spelling, at most 1024 bytes. Include a non-root path with single slashes, letters, digits, dots, underscores, tildes and hyphens. Omit credentials, dot segments, percent escapes, queries and fragments. Loopback tests alone can use HTTP on a numeric loopback IP for both sides. Use separate hosts for app and agent because cookies span ports.

A 201 gives a random 43-character `registration` and a UTC `decideBy`. Keep them with the verifier, issuer, callback, account and signed-in session. Send that browser to `approvalEndpoint` followed by the registration handle. Retain only one live attempt for that session.

## 3. The owner decides

The personal agent authenticates the owner, displays the callback's origin and full address, and checks its own form token. It uses the origin as the company's name. The app cannot supply a display name. Only approve a request you started and recognize. A familiar origin does not establish which organization controls a particular path.

After a decision the browser goes to the original return address with `registration` and `iss` in the query. Approval adds `code`. A decline has no code. For example, with the random values shortened for display, an approval goes to

```text
https://reports.example/agent/return?registration=REGISTRATION&iss=https%3A%2F%2Fme.example&code=CODE
```

Check the session, account, return address, [issuer](https://www.rfc-editor.org/rfc/rfc9207.html#section-2.4), handle and deadline before acting. Ignore wrong-session returns, duplicate parameters and unknown fields. Consume a matching return once. End a declined attempt. Keep the query out of logs, analytics, referrers and caches. Redirect to a clean page after handling it.

## 4. Exchange the proof

The app server sends `POST /openangel/registrations/{registration}/exchange` with the original address, returned code and the secret verifier from step 2.

```json
{
  "returnAddress": "https://reports.example/agent/return",
  "code": "CODE",
  "codeVerifier": "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"
}
```

A 201 returns `clientId` and `clientSecret` as JSON strings. Store them in the app's secret store with the issuer and exact callback. A code is valid once for up to 60 seconds and never past the original ten-minute decision window. A failed or lost exchange needs a new attempt. Restarting the personal agent drops pending registrations. Issued credentials persist with only a hash of the secret in the agent's database.

The app can now use [the normal token and permission flow](../spec/openangel.md#2-getting-a-token). The permission return carries `iss`, `request` and optionally `permission`. Compare its `iss` with the issuer too. It never uses the registration code. Stopping sharing acts on the permission. It does not remove the registered client.

## Limits of the experiment

Both registration POSTs accept JSON objects with exactly the fields shown. The sample returns 400 or 422 for malformed inputs, 403 for browser-originated backend submissions, 413 above 4096 bytes, 404 for unusable proofs, and 429 at 128 outstanding attempts. A caller can occupy those slots until they expire. Apply rate limits at the ingress. Forward the expected Host header and set `--origin` behind HTTPS. Redact URLs, authorization headers and request and response bodies from logs.

The profile uses the S256 calculation and exact address matching. Its two POSTs are specific to OpenAngel. Interoperability with other registration protocols, organization identity verification, credential rotation and public hosting are outside this experiment.
