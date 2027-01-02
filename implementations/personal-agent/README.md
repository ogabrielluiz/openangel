# OpenAngel personal agent

The personal agent serves [OpenAngel 0.2](../../spec/openangel.md). A company obtains a bearer token, sends a request, and reads the resulting permission after the person agrees. The [recorded exchanges](../../examples/lunch-paragraph/README.md) show the company messages and the address the browser returns to. The person reviews the request and decides what to share in their agent's browser pages.

## Run locally

```sh
make serve DATA_DIR=data
```

The default listener is `127.0.0.1:8787`. The binary accepts `serve --listen <address> --data-dir <path>`. Use a loopback address and port `0` to let the OS pick a free port. The server prints the bound address and owner token file path. For deployment, put the loopback listener behind an HTTPS reverse proxy.

The data directory holds the owner token in `owner-token`, the browser code in `sign-in-code`, a lock, and two SQLite files. The store, `openangel.sqlite`, holds your notes, the requests, the answers and the history. The record, `record.sqlite`, says what you decided. It also holds the company, account, question and purpose of each permission, what you left out of each answer, and each text that you declined, at least until you approve it. The agent needs it when a company asks you the same question again and [after a restore](#back-up-and-restore). Keep both files where only you can read them. The agent opens a new store or one with the current schema version, 21. Drafts 4 to 7 use version 20 and keep no record, so this release does not open their data directories. See [how to move from an earlier draft](#move-from-an-earlier-draft). If a newer version wrote the files, open them with that version.

### Move from an earlier draft

The new agent starts empty. It does not take over your notes, companies, permissions or history, or what you left out of an answer, and it cannot stop a permission that the old agent gave. So do the first three steps with the old version, before you update the code.

If you turned the old agent off some time ago, do not start it for this. Companies could read your answers again. Wait until the period that you approved for each answer has passed since you turned it off, and begin with step 4.

1. If you draft with Claude Code, first stop [the adapter](#draft-with-claude-code), because an old one can still open files. The old agent writes no new text without it. In the old agent, open each active permission and press **Stop sharing**. If that agent does not start and says `Unsupported OpenAngel database format`, run `sqlite3 data/openangel.sqlite "PRAGMA integrity_check"` once and start it again.
2. Leave the old agent running until each of those pages lists a later read, marked **Nothing**. The company then knows that you stopped. An app on one of the SDKs normally reads again within half the period that the page names, or at once when it calls `sync()`. A company that does not read again has to stop using your answer within that period, so you can go on when it has passed. If the page says that the company has not read your answer yet, you can go on at once.
3. Stop the old agent, and keep its data directory.
4. Start the new agent with a new data directory. If you draft with Claude Code, stop the old adapter if it still runs, and start the one from the new code with the same key file. Add your notes and your companies again. To list the notes of the old agent, run `sqlite3 -json data/openangel.sqlite "SELECT text FROM notes"`, with its data directory in place of `data`.
5. Give each company its new credentials. An app on one of the SDKs of draft 7 needs the new SDK first, because it ignores the return of this agent. Then connect again from each app.

An app on one of the SDKs refuses to ask again if it has not read that its permission is over. It also refuses if its client id is new, or if the new agent has another address. It then needs [a new receipt file](../../sdks/README.md#storage-and-trust).

## Optional app registration

The public `GET /openangel/discovery` document describes this agent's endpoints. Add `--allow-registration` to `serve` to let the signed-in owner register an app from its browser request. This gives the app credentials to ask questions. Each question still needs the owner's separate approval. See [the experimental exchange and deployment limits](../../docs/registration.md).

## Browser pages

Sign in with the code in the data directory's `sign-in-code` file. Deleting that file and restarting the agent issues a new code and signs every browser out. Open `/openangel/connect/{request}` to review a company's question, choose which sentences to share, and choose whether to share once or keep the answer current. The screen shows the periods the company asked for. The home page lists permissions and links to their details and stop controls. It says **A text is waiting for you** next to a company while a text needs your approval.

Use **Tell your agent** and **Keep this note** on the home page to add a private note. The agent trims the surrounding whitespace and requires one nonempty line of at most 500 Unicode code points. The notes appear newest first. For an answer you keep current, a new note can contribute to a later version under the usual sharing rules. `POST /owner/notes` does not apply the one-line, 500-code-point rule. It takes any text that is not blank, within its 64 KiB body limit, so a note added there can be longer than the page allows.

When you open a request, the agent saves the list of notes for the draft and starts writing. While it writes, the page locks the sharing options and reloads every two seconds. A ready draft lets you choose sentences. If you clear one and share, the agent does not check whether the others say the same thing, so read them first. If writing fails, use **Try again**. An unfinished request resumes with the same notes and exclusions after a restart. **Don’t share** works throughout.

A draft can lack something that you want to share, even if one of your notes asks to tell the company. The agent tells its model to answer only the question, and to leave private matters out when the question is open, such as "Has anything changed since your last order?" The page has no box for a text of your own, so tell the company yourself.

To leave out one preference when a sentence combines several, open **Leave out a preference**. Choose the notes to exclude and click **Update preview**. The agent writes from the remaining notes and checks that the new text leaves out what you removed. Review the new preview and click **Share** when it shows what you want the company to receive. If the agent cannot confirm the exclusions, you can try again, put one back or decline.

If you already share an answer to the same question with that company, for the same account and purpose, the page says so and links to it. Spaces make no difference, because you cannot always see them. When you share the new answer, the older permission ends at once, and its page links to the new one. If you press **Stop sharing** on an old copy of that page, the agent says that nothing was stopped and leads you to the new one. Earlier requests for the same question end too, so an old tab cannot replace your new answer.

A click on **Share** counts only while the page is up to date. If something changed since you opened it, nothing is shared, and the page asks you to look again. On every page, the buttons that decide something appear a second after the page itself, so the second click of a double click cannot decide on a page that you have not read.

If the way back to the company fails after you shared, open the request again in the same browser. The page takes you back to the company, or to what you shared. A second click on **Share** takes you back at once. This works until the company has read your answer, and for at most 15 minutes after it asked. After that the agent removes an answer that the company never read, and you have to connect again.

What you left out of your last answer to a question stays out when the same question comes again, even if that permission has ended. The page lists it under **Left out of this answer and later updates**. Only **Put back** lets the agent use it again. What you leave out or put back on this page counts for later answers only if you then share.

The browser pages use the listen address as their origin. Set `--origin` to the agent's own HTTPS origin when it sits behind a proxy. The origin must have no credentials, path, query, or fragment. Each return to a company names this origin in `iss`. A company agent that reached the agent at another origin does nothing with the return.
The pages use the machine's time zone by default. Set `--time-zone UTC` or supply a fixed offset such as `--time-zone=-03:00`.

Run `make screens` from the repository root to see the pages. It starts the personal agent and a stand-in for Bento's return page (not the app in `implementations/bento/`). It saves seven pages and four renders of each under `target/`, prints the address of a second request that is still open and the sign-in code, and serves both sides until interrupted. Rendering needs Google Chrome and the macOS `sips` tool, so it runs on macOS only. Use `make screens CHROME=/path/to/chrome` to override the default Chrome path in `/Applications`.

## Keep an answer current

The first shared version is exactly what you approve. If you choose **Keep current**,
the agent can write a new text when your notes change. It shows you each new text, and
the company gets it only if you send it. Until then the company reads the current one.

To let new texts go out by themselves, clear **Show me each new text first** before you
share. A new text can then reach the company before you have seen it. The permission page
shows which one you chose. The company cannot tell. To change it, stop sharing.
When the page lists a later read, marked **Nothing**, the company knows that you stopped.
Then connect again.

These texts wait for you even when the box is clear.

- Every new text after you typed an answer yourself.
- Every new text after you set the answer aside.
- Every text the check is unsure of or cannot check.
- Every text written without a note your current answer comes from.

When you removed nothing, the agent skips the check.

The agent calls its model only when it has a note it may send that is newer
than every note it used last time. If you
set the first answer aside before the company said any version arrived, the
agent can write from the same notes and ask you to approve the text, unless you
declined a text that came from them and haven't approved it since. A new text waits until
the company says it got the current one and until
`lastsSeconds` have passed since that one took effect. If you see each new text first, or
if you set the answer aside, the agent also waits `lastsSeconds` after it last asked you.
A company read never waits for the model.
A draft with the same text or the same cited notes leaves the current version
in place.

Each note keeps its number. The agent leaves excluded notes out of later drafts
for that permission and out of your next answer to the same question. If you
remove a sentence, the notes it came from also stay out, even if a sentence
you kept came from the same note. The agent first picks up to 25 notes and 4,000 characters
from the notes behind the current answer, newest first. It then fills the rest
with the newest notes that fit, including notes it passed over the first time.
It sends up to 50 notes and 8,000 characters in note number order. If a draft
leaves out a note behind the current answer, the new text waits for you. This
keeps happening while a note behind the current answer is left out. You can
send a waiting text drawn from few enough notes to fit (25 notes and 4,000
characters always fit), type an answer yourself (every later text then waits
for you), or stop sharing. A new note that finds no room brings no call by
itself. Only a note longer than 4,000 characters can find no room. A note behind
the current answer can also say something you removed if the removed
sentence cited a different note. Whenever that note is sent, only the check can
keep a new text from repeating what you removed. If you see each new text first,
you can catch it too.

If you excluded a note or removed a sentence, the agent asks the model whether
each new sentence tells what you removed. The check receives the excluded note
text, the removed sentences, and the numbered proposed sentences. A text waits for you if any verdict says it tells,
if a verdict is missing, or if the check fails. Sentences from a file cite no
notes, so removing one does not take any notes out. The file drafter cannot
answer the check, so every later proposed version waits for you on a permission
with a removed sentence. If the same question comes again, its draft fails until
you put the sentence back.

The permission page shows the waiting text and why it needs your approval.
Choose **Send to** and the company's name to send that text at once and restart the wait. If
the text is no longer waiting, or the agent cannot save your choice, the agent says
that nothing was sent.

Choose **Don't send** to leave the current answer in place. It counts even if the text
is no longer waiting, or if you have shared a newer answer to the question since. If you
already share that text, the agent tells you so.

The agent won't write again from the same notes after you decline a text. It won't send
that text later or ask you about it again, even after you answer the same question again.
All of this ends when you type the same words yourself or share them in a new answer.
After you [went back to a copy](#back-up-and-restore), the agent can ask you about that
text again. If you send it then, all of this ends too.

Both buttons appear a second after the page. A click can bring a page with another
text, and the second click of a double click cannot decide on that one.

You can also stop sharing from the page. The owner's JSON routes let you write an answer yourself or
set it aside. Revising, setting the answer aside, or stopping sharing throws
away any waiting text and any text the agent was writing.

A failed draft leaves the answer in place. As long as the permission is in
the same state, the agent waits at least ten minutes from the failure on its
clock before trying again, even if the clock moved back during the call. A
restart clears that wait. The first empty draft counts as a failure. After
two empty drafts from the same notes, the agent remembers those notes and
waits for a newer note before calling again. With no notes to send, it makes
no call and leaves the answer in place.

Only you can set the answer aside in this version of the agent. Notes can't
be removed after sharing yet. The automatic set-aside in contract rule 14
and the last sentence of rule 12 need support for removing notes after sharing.

The check is a small model's judgment about each sentence separately. Two
sentences can together tell something that neither tells on its own. It has
been tried only with one removed sentence and up to twelve notes, not with more
than one removed sentence, a note with two facts, or larger sets of notes.
What you leave out adds up over your answers to one question, so the check can
get several removed sentences.

## Back up and restore

Copy the store with SQLite's own command. It works while the agent runs. With the
timeout, it waits up to five seconds if the agent is saving something. The agent waits
about as long for another program. If one locks the store for longer, the agent can stop
with `database is locked`. Start it again when that program is done.

```sh
sqlite3 -cmd ".timeout 5000" data/openangel.sqlite ".backup 'copy.sqlite'"
```

The copy holds your private notes, so keep it where only you can read it. Leave the
record out of the backup.

To go back to a copy:

1. Stop the agent.
2. Put the copy in the place of `openangel.sqlite`. Delete `openangel.sqlite-journal`
   if it is there.
3. If you signed a browser out since the copy, delete `sign-in-code`. Otherwise that
   browser can be signed in again for up to 12 hours.
4. Start the agent.

Leave `record.sqlite` and `record.sqlite-journal` as they are. The agent writes each
decision to the record before it changes the store. When it finds that the store is
behind, it puts these things right before it answers anyone.

- A permission that you stopped or replaced stays ended, and an answer you set aside
  stays aside.
- A text that you declined and haven't approved since stays declined, and the agent still
  waits for a newer note before it writes another one.
- You cannot decide a request a second time. If the copy is from before you shared, it
  does not have that permission, and the company has to ask again. An app on one of the
  SDKs refuses to do that until it gets [a new receipt file](../../sdks/README.md#storage-and-trust).
- If the copy does not have your newest text, the permission page shows you the last
  text it has. The company's reads fail with a 503 until you send that text, refuse it,
  or write another. If you refuse it, your answer is set aside. A company agent keeps its
  own text until `useBy`, as in any outage.
- A new version takes a number above every earlier one.
- What you left out of your last answer to a question stays out of the next one. A new
  note never takes the number of an earlier one, because the list of what you left out
  names notes by number.

If the copy is from before you shared, you can still press **Stop sharing** or **Don’t send**
on a page that you have open. The record keeps it, so it also counts if you go on to a newer
copy. The history shows the stop, unless the copy is from before you added the company.

Everything else since the copy is lost, such as notes, reads and the rest of the history.
The agent also forgets when it last asked you about a text, so it can ask about another
one sooner.

If the store is lost or damaged and you have no copy, start the agent with the record
alone. Take a damaged `openangel.sqlite` and its journal out of the directory first. The
agent makes a new store without notes or companies. Add your notes again. Add each
company with the client id that it had, and give it the new client secret. Then connect
again from each app. An app on one of the SDKs needs a new receipt file for that. What you
left out of your last answers stays out only for a company with the same client id. An app
that registers itself gets a new one.

The agent does not start without its record, with a damaged or older one, or with the
record of another store. If the right one is gone, do steps 4 and 5 of
[the move from an earlier draft](#move-from-an-earlier-draft). The agent cannot tell when
the store and the record both went back. If you restore whole directories or disks, keep
the record outside of them and name the file with `--record <FILE>` at every start. It
holds the text of what you left out, so keep it where only you can read it.

## Move the clock for a demo

Pass `--clock-offset-file <path>` to `openangel-agent serve`. For a demo with
Bento, point `BENTO_CLOCK_OFFSET_FILE` and this flag at the same file. The personal
agent reads it each time it needs the time, and while it waits for a deadline it
checks at least every 250 milliseconds. Without the flag the agent uses real time.

The file adds a number of seconds to real time. Use an optional `+` or `-` followed
by one to eleven ASCII digits, with optional whitespace around the number. The
magnitude must be at most 10,000,000,000. An absent, empty, unreadable, or invalid
file adds zero. Both sides read the file by this one rule, so one file moves both
clocks by the same amount.

Always replace the file. Write a new file beside it and rename it over the old
one. Writing in place can expose an empty file and move both clocks back to real
time until the write finishes. For example, to move both clocks 30 days ahead
when their file is `demo-offset`, run:

```sh
printf '%s\n' 2592000 > demo-offset.next
mv demo-offset.next demo-offset
```

The moved time governs sessions, tokens, request deadlines, share-once expiry,
when a version is due, and when the agent tries again after a failed model call.
Model call limits, the elapsed seconds in model log lines, and the waiting
page's two-second reload use real time.

Moving the clock back makes nothing new due and preserves what was written
while the clock was ahead. Versions that took effect, reads, and history stay.
Open requests and unread permissions removed when their decision deadline
passed stay gone. Share-once permissions whose end was recorded stay ended.
Sessions cleared by a sign-in and tokens cleared by getting a new token stay
gone. A session or token that nothing cleared can work again once the clock
reads a time before its expiry. Retry and version due times are evaluated
against the moved clock, so a due time can be in the future again. If the clock
moves back while a call is running and a new call would have to wait, the
agent discards the running call's result. A failure counts for ten minutes
from the time on the agent's clock when it happened. If you move the clock back to
before a failure, the wait grows by as much.

History stays in the order it was written. Reads and versions use the time the
agent saw when it wrote them. Expirations are recorded at their deadlines.
After a move back, a later history entry can show an earlier time.

Use the flag only for demos and tests. It deliberately breaks the contract's
rule that a deployment keep its clock within 30 seconds of true time. Never
use it with a real company. The first startup line names the file and says
the clock can move. The pages show the moved time without any indication.

## Draft on this machine

Set these flags on `openangel-agent serve`.

| Flag | What it does |
| --- | --- |
| `--draft-endpoint` | Base URL of a local OpenAI-compatible HTTP server, such as `http://127.0.0.1:18841/v1`. |
| `--draft-model` | Model name, required with the endpoint. |
| `--draft-key-file` | Optional file containing a bearer key. The agent reads and trims it at startup. |
| `--draft-effort` | `none`, `minimal`, `low`, `medium`, or `high`. Defaults to `low`. |
| `--draft-timeout-seconds` | Whole seconds allowed per call, starting when it takes its turn. Defaults to 120. |
| `--draft-file` | Fixed draft with one sentence per line. Use it without a model endpoint. |

The model receives the company's question and purpose and up to 50 eligible notes,
listed oldest first under their fixed numbers. For a first draft the agent picks
the newest notes that fit within 8,000 characters. For later drafts, it starts
with the newest eligible notes behind the current answer that fit within 25
notes and 4,000 characters. The remaining space goes to the newest eligible
notes that fit, including notes behind the answer passed over in the first
part. The agent replaces line breaks with spaces before sending each note.
The draft message omits the account line and sharing terms. Without a file or endpoint,
the agent produces an empty draft.

The agent tells the model to answer the company's question and nothing else. When the
question is open, such as "Has anything changed since your last order?", the model should
leave out every private matter, except what the company has to know to keep you safe, such
as an allergy. A model can still tell too much, and it can leave out something that you
want the company to know. Read each draft with both in mind. A company must not treat an
answer as a statement about safety ([section 4](../../spec/openangel.md#4-what-the-company-agent-does)),
so tell it about an allergy yourself as well.

The endpoint must use plain HTTP to a loopback IP address because the agent sends
private text there. A loopback port forwarded to another machine defeats that
protection. The agent makes one model call at a time across drafting and checking.
A waiting page goes ahead of queued background work. A call already running keeps
its turn, so a page can wait for that call. The agent closes a first draft call
when its request ends and closes any call when it reaches its limit. The model
server may continue working after the agent drops its connection. A reply over
one mebibyte counts as a failure.

The agent logs the request ID for a first draft and the permission ID for later
drafts and checks. Each line has the outcome, seconds, and sentence count. Private
text and the bearer key stay out of the log. A failed first draft can be retried
from the page or by reopening the request after a restart.

`make draft-live` uses a temporary data directory and three example notes. Pass the URL and model name of your local OpenAI-compatible server and the file containing its bearer key. For a server that accepts calls without a key, pass `DRAFT_KEY_FILE=` as in this example.

```sh
make draft-live \
  DRAFT_ENDPOINT=http://127.0.0.1:8000/v1 \
  DRAFT_MODEL=local-model \
  DRAFT_KEY_FILE=
```

### Draft with Claude Code

Install Claude Code, sign in using its standard configuration directory, and make sure
`claude` is on your `PATH`. The adapter passes only the home, executable path, user,
locale, and temporary-directory environment variables to Claude. API keys, provider
overrides, custom configuration-directory variables, and proxy variables are not forwarded.
Some of your own Claude Code settings still apply, such as a language or a gateway for its
requests. So do settings that an administrator installed.

When a text holds an `@` in front of the path of a file or folder, Claude Code normally
opens it and sends what it finds to the model. The adapter turns that off for every text
that it passes on, such as a company’s question or your notes. An administrator’s setting
can turn it on again.

If you signed in to Claude Code with an account, it sends the email address of that account
with each request, and no documented setting stops it. Anthropic knows the address already,
but the company may not. The adapter tells the model to write nothing from it. It also
refuses a draft with an email address that is in neither your notes nor the company’s text.
A model can still make a mistake and write a part of the address, or your name. So look at
each draft before you share it, and leave **Show me each new text first** on.

From the repository root, start the loopback adapter in one terminal.

```sh
make claude-server CLAUDE_KEY_FILE="$HOME/.local/share/openangel/claude-adapter.key"
```

The adapter creates a private bearer key at the path you pass in `CLAUDE_KEY_FILE`
on first use. In a second terminal, select Claude Code for the live drafting check.

```sh
make draft-live \
  DRAFT_ENDPOINT=http://127.0.0.1:18842/v1 \
  DRAFT_MODEL=claude-sonnet-5-5 \
  DRAFT_KEY_FILE="$HOME/.local/share/openangel/claude-adapter.key"
```

For `make demo` or `make demo-live`, replace `draft-live` in the command above
and keep all three variable assignments. For `openangel-agent serve`,
pass those values to `--draft-endpoint`, `--draft-model`, and `--draft-key-file`.
The adapter supports `low`, `medium`, and `high` effort. It accepts OpenAngel's fixed
`max_tokens` field for compatibility and bounds the reply by bytes and time.

By default, Anthropic processes the supplied drafting notes and exclusion-check text in the cloud.
The adapter starts one Claude Code call at a time with tools disabled. An abandoned
request, including one waiting behind another call, may still run until its own
110-second deadline. Ctrl+C stops the adapter and its active call. Failure logs contain
only fixed labels, never prompts or provider error text. The server targets macOS and
Linux; one slow local connection can delay other requests. Run `make test-claude-server`
to test it with a fake CLI.

## Owner API

All owner calls require `Authorization: Bearer <owner-token>`. JSON bodies use `Content-Type: application/json` and may be at most 64 KiB. Malformed JSON returns 400, an invalid member returns 422, and an oversized body returns 413.

### Register a company

`POST /owner/clients` accepts the company name, an identifier of 1 to 128 ASCII letters, digits, hyphens, or underscores, and a fixed return address. Use HTTPS or loopback HTTP. The address must have no credentials, query, or fragment. An existing client identifier returns 409.

```json
{"clientId":"bento","name":"Bento","returnAddress":"https://bento.example/agent/return"}
```

The 201 response gives `clientId` and `clientSecret`. Give the company those credentials and the personal agent origin.

### Review and decide a request

`GET /owner/requests/{request}` returns the company's `client` name and ID, the `question`, `purpose`, `account`, `lastsSeconds`, `stopWithinSeconds`, and `decideBy`. A request is available for 15 minutes and can be decided once. Unknown, decided, and expired requests return the same 404.

Use the browser to decide. For scripts in tests, start the agent with `OPENANGEL_TEST_ACTIONS=1` in its process environment. The agent requires a loopback origin and displays a warning at startup and on its home page. With test actions enabled, send `POST /owner/requests/{request}` with one of these decisions. Otherwise the route returns 404 after owner authentication.

```json
{"decision":"share","text":"I like Thai curries and noodle soups for lunch.","mode":"keepCurrent"}
```

```json
{"decision":"doNotShare"}
```

A share decision requires `mode`. Use `shareOnce` to share once, `keepCurrent` to see each new text first, or `keepCurrentUnseen` to let new texts go out unseen. A yes creates the permission and its first version together, and ends an active permission for the same company, account, question and purpose. What you left out of your last answer to that question stays out of later versions. The agent does not check the text you send here against it. Both decisions return 200 with a `returnTo` URL containing `iss`, `request` and, after a yes, `permission`. Send the browser to that address. The company first reads the permission with `?request=<handle>` before `decideBy`, then sends its highest retained version as `?received=<version>`. An unread permission is removed at `decideBy`.

Both periods are whole seconds from 1 to 2592000. A share-once permission expires `lastsSeconds` after the first approval. In either mode each answer has a `useBy` of the read time plus `stopWithinSeconds`, capped at the permission's expiry when it has one.

### View and change permissions

| Request | Result |
| --- | --- |
| `GET /owner/permissions` | List permissions. Filter with `?status=active`, `revoked`, or `expired`. A permission that a newer one replaced is `revoked`. |
| `POST /owner/answers/{id}` | Approve the exact text in `{"text":"..."}` as the next version in either mode. It takes effect immediately. |
| `DELETE /owner/answers/{id}` | Set the answer aside. The permission stays active with no answer until the person approves new text or the permission ends. |
| `GET /owner/answers/{id}` | List versions with their exact text, `effectiveAt`, and `author`. The author is `person` for approved text and `personalAgent` for automatic versions. |
| `DELETE /owner/permissions/{id}` | Revoke an active permission immediately. A permission that has ended or was already revoked keeps its status. If a newer permission for the same question goes on, the reply is a 409 that names it. |
| `GET /owner/history` | Read flat activity records for requests, decisions, reads, versions, held text and its outcome, answers set aside, revocations, replacements, expiries, and unread permissions removed at `decideBy`. |
| `GET /owner/notes`, `POST /owner/notes` | List private notes or add one with `{"text":"..."}`. |

A read row records `version` sent, `received` reported by the company, and `highestReceived` accepted so far. A reported value above the highest version already sent does not advance `highestReceived`. `received` is null after a read with `request`, and after a reported number above `4294967295`, which is too high for any version here. Version rows preserve the exact text, including for permissions removed before their first read. A `held` row records the proposed text, its ID, and the reason. The resulting row is `heldSent`, `heldDropped`, or `heldDiscarded` if another owner action superseded it. The hold reasons are `unsure`, `personAside`, `typed`, `withoutNote`, `unseen`, and `newestLost`. `setAside` records the owner's action. `replaced` says that a newer yes ended the permission, and `by` is the id of the new one. `requestReplaced` says that a yes to a later request for the same question ended this request, and `by` is the id of that request. `decisionLost` says that you had decided the request, but a restore lost what followed.

History returns `entries` and `after`. Pass `?after=<row>` with the returned row number for the next page. A null value means the page contains the newest row. The default page holds 50 entries and the maximum is 100.
