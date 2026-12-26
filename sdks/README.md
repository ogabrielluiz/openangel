# Connect an app to OpenAngel

The TypeScript and Python SDKs implement the company side of [OpenAngel 0.2](../spec/openangel.md). Each one asks a single question for a single signed-in account. The app gets the owner's answer and can check for changes. It never needs the person's sign-in code, owner token or notes.

These SDKs are server-side previews. They need a personal agent that names itself in the browser's return ([proposal 0015](../proposals/0015-the-return-names-the-personal-agent.md)). A personal agent of Draft 6 or Draft 7 does not. For one of those, use the SDKs from the tag `v0.2.0-draft.7`. An app that already has a permission from such an agent can go on reading it with these SDKs, but it cannot connect again. You can use credentials supplied by the operator. If the personal agent supports the optional [registration experiment](../docs/registration.md), the owner can approve a new client in the browser.

## Try it locally

Reading Room is a small, single-browser app with a fictional account. It asks which topics the reader likes and uses the answer to select a story. Both examples run locally with fixed text and need no model or service account.

Use macOS or Linux with IPv6 loopback, rustup, Node.js 25 or newer with npm, pnpm 10, Python 3.11 or newer, uv and Make. From the repository root, run one example at a time.

```sh
pnpm --dir sdks/typescript install --frozen-lockfile
make sdk-demo SDK=typescript
```

For the [Python app](examples/reading_room.py), use `make sdk-demo SDK=python`. The [TypeScript app](examples/reading-room.mts) and the Python app use the same [stories and question](examples/stories.json).

1. Open the printed Reading Room URL and choose **Connect with OpenAngel**. The first browser to visit takes the fictional account.
2. Sign in on the personal agent's page with the code in the file named by the terminal. Check that the app address matches Reading Room, then choose **Register app**. Registration gives the app a client id and secret. It has no permission yet.
3. On the next screen remove the postcard sentence, select **Keep current** and choose **Share**. Reading Room should choose *A forest beneath the waves*.
4. Visit the personal agent’s home page in the same browser. Open the permission and select **Stop sharing**. Return to Reading Room and choose **Check for updates**. The answer disappears and the default story returns.

To connect again, first choose **Put back** beside the postcard sentence. The agent remembers that you removed it, and the fixed text of this demo cannot leave it out.

Stop with Ctrl+C. The launcher removes the demo's temporary files. The examples bind to loopback and store a credential in a private temporary file to exercise restarts. Use your app's real authentication, a secret store and protected persistent storage for an integration.

The [private HTTPS exercise](../demo/https/README.md) pairs both packages with a single personal agent on another machine. It covers different consents, scheduled updates, a service outage and recovery from an earlier app backup.

## Install a package

The packages are not on npm or PyPI. For the SDKs of a published draft, check out its tag and build them. For the newest ones, use the `openangel-sdks` artifact from a successful [main branch check](https://github.com/ogabrielluiz/openangel/actions/workflows/check.yml?query=branch%3Amain), or build `main`. Building needs the tools that [the local example](#try-it-locally) lists. The package names below refer to local files. Neither package needs runtime dependencies from a registry.

```sh
pnpm --dir sdks/typescript install --frozen-lockfile
make sdk-build
(cd target/sdks && shasum -a 256 -c SHA256SUMS)
```

From your server project, install the package for your language. Replace the sample directory with the directory containing the unpacked artifact or your checkout's `target/sdks`.

```sh
npm install /path/to/sdks/openangel-sdk-0.1.0-alpha.2.tgz
python -m pip install /path/to/sdks/openangel_sdk-0.1.0a2-py3-none-any.whl
```

## Add the button

Configure a trusted agent origin and the exact HTTPS return route for the app. Keep one SDK object for the signed-in session during registration. Use a server-side session id bound to the current account. Reject duplicate session cookies or a changed account. Protect the initial POST against cross-site submissions. Never build the issuer or return route from an incoming Host header.

On the user's first click, start registration and redirect the browser to the returned URL. The SDK checks discovery automatically. At the callback pass the original session id and the full callback URL, reconstructed from the configured return address and the original query. A declined registration returns `null` or `None`. End the flow there. For an approval, store the credentials securely and start the question that prompted the user's click.

### TypeScript

```ts
import { OpenAngel } from '@openangel/sdk';

const app = new OpenAngel('https://me.example', 'https://reader.example/return');
const registrationPage = await app.startRegistration(sessionId);

// On the registration return in the same browser
const credentials = await app.finishRegistration(sessionId, registrationReturn);
if (credentials) {
  const reader = await app.recipient(credentials, {
    account: signedInAccount,
    question: 'What topics do you enjoy reading about?',
    purpose: 'Choose a story for your Reading Room home page',
    factsPath: privatePathForAccount,
  });
  const questionPage = await reader.start(sessionId);

  // On the separate permission return
  const result = await reader.finish(sessionId, permissionReturn);
  const current = await reader.current();
  if (current.paragraph !== null) chooseStory(current.paragraph);
}
```

[Complete TypeScript routes](examples/reading-room.mts) · [Package](typescript/README.md)

### Python

```python
from openangel import OpenAngel

app = OpenAngel("https://me.example", "https://reader.example/return")
registration_page = app.start_registration(session_id)

# On the registration return in the same browser
credentials = app.finish_registration(session_id, registration_return)
if credentials is not None:
    reader = app.recipient(
        credentials,
        account=signed_in_account,
        question="What topics do you enjoy reading about?",
        purpose="Choose a story for your Reading Room home page",
        facts_path=private_path_for_account,
    )
    question_page = reader.start(session_id)

    # On the separate permission return
    result = reader.finish(session_id, permission_return)
    current = reader.current()
    if current.paragraph is not None:
        choose_story(current.paragraph)
```

[Complete Python routes](examples/reading_room.py) · [Package](python/README.md)

These fragments show the sequence across requests. Keep the recipient alive between requests. Return a redirect after each start. The registration callback has `registration`, and the permission callback has `request`. Both name the personal agent in `iss`, and the SDK compares it with the origin that you gave to `OpenAngel`. Keep both queries out of logs and referrers. Send `Cache-Control: no-store` and immediately redirect to a clean page. Escape the paragraph as untrusted text. Never run instructions it might contain.

## Work with an existing client

For an operator-provisioned client or a returning reader, use `app.credentials(clientId, clientSecret)` with the two values from your secret store. Bind the stored credentials to the original issuer and return address. This path skips discovery. Open the recipient with the same account, question, purpose, periods and receipt file as before. Call `start` only after a person's explicit connect action and only if no connection or request exists.

| Operation | Result |
| --- | --- |
| `app.discover()` | The verified issuer, version and `canRegister` or `can_register`. A missing discovery route on an older agent is an error. |
| `reader.start(session)` | Browser URL for the question. The SDK handles client authentication, including one token renewal on 401. |
| `reader.finish(session, callback)` | `connected`, `not-shared`, `ignored`, `refused` or `waiting`. Only a matching first read establishes the connection. A successful read can already say the permission ended. |
| `reader.current()` | A snapshot with `connected`, `attempt`, `state`, `paragraph`, `version` and `useBy` or `use_by`. Only `active` has a usable paragraph. Read a new snapshot for each use. |
| `reader.sync()` | An explicit read. Possible outcomes include `updated`, `unchanged`, `cleared`, `unreachable`, `revoked`, `permission-expired` and `not-connected`. |
| `reader.close()` | Stops timers and releases the recipient. Closing a local object sends no revocation. Await this in TypeScript. |

Catch `OpenAngelError` for rejected registration returns, invalid configuration and storage failures. Keep a receipt write failure offline until the current records are trusted. A permission return gives `ignored` when it is in another session, names another personal agent in `iss`, or comes a second time. A first read in `waiting` retries after at least one second until the decision deadline. A later failed read preserves a still-usable answer until its original deadline.

Default periods are 30 days for `lastsSeconds` and one day for `stopWithinSeconds`. Python uses `lasts_seconds` and `stop_within_seconds`. The personal agent sets each actual `useBy`. The SDK normally reads again halfway to it. Set `autoRefresh: false` or `auto_refresh=False` for an app that schedules later reads itself. Initial retries and local expiry remain active. Leave the worker running for scheduled reads.

## Storage and trust

- Give each connection its own receipt file, at a private, stable path (`factsPath` or `facts_path`) and with a single writer. This file is the record of the connection. It is not the `record.sqlite` of a personal agent. Keep it outside anything that can roll back. It contains a binding digest, permission id, highest received version and recovery state. Treat it as sensitive metadata. It contains no paragraph, token or client secret.
- The SDK keeps the current paragraph in memory. After an ordinary restart a previously active permission has state `expired` with `connected` true. Call `sync()` to get a fresh answer. A terminal permission stays terminal. An interrupted later read leaves an empty permission record. Start again with fresh consent. Never replace it with an earlier copy.
- The two previews can take turns using the same record and credentials with an identical configuration. Close one before opening the other. A missing record means a fresh installation. A damaged or mismatched record blocks startup. If the record might have rolled back, the SDK cannot establish that it is current.
- A personal agent can lose the permission, for example when it moves to a new data directory or goes back to a copy from before the yes. Every read then gives `unreachable`, and `start` is refused. The SDK cannot tell this from an outage. Once you know that the permission is gone, give the connection a new receipt file at another path and start again with fresh consent. Credentials with another client id, or a personal agent at another address, need a new one too.
- Your app is responsible for copies it makes, including cached views, indexes, logs, vendor copies and backups. Follow [the deletion rules](../docs/deletion.md). Receiving a new value or losing access also invalidates derived information. Do not keep a snapshot past its deadline.
- Allowlist personal agent origins and restrict network egress. The SDK checks URL shape and refuses HTTP redirects. It cannot decide which machines your service should trust. Use numeric loopback HTTP only for tests on one computer.

## Verification

`make suggestion-check` runs the [public square example](../demo/suggestions/README.md) with both SDKs from this checkout. It checks that a suggestion stays within its approved purpose even when the council has a ballot item with identical wording. It runs as part of `make sdk-check`.

`make sdk-check` builds the wheel and tarball, runs both test suites, installs the packages in a temporary project, checks the TypeScript consumer and starts each app against the Rust personal agent. It tests refusal, browser and callback binding, sentence selection, updates, withdrawal, resumption and revocation. It also hands the same connection to the other language and back. This check runs in `make check`.

`make sdk-browser-check` separately exercises both apps in Chrome using Playwright. It signs in, registers, excludes a sentence, shares the preview, refreshes the recommendation and stops sharing. Set `BROWSER_ARGS='--chrome "/path/to/chrome"'` to select a Chrome executable.

These checks exercise loopback software and synthetic inputs. They do not certify a hosted deployment, every copy of a company's data or compatibility with a later release.
