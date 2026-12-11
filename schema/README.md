# JSON Schemas

These schemas describe the JSON bodies of OpenAngel 0.2. They are informative. Where a schema and [`spec/openangel.md`](../spec/openangel.md) differ, the specification wins. Each schema says in its `$comment` that it is informative, and each constraint in it names the section it comes from.

The schemas use JSON Schema draft 2020-12. Their `$id` values are plain file names, and `$ref` values between them are file names too, so a validator needs the files loaded side by side. Where the specification leaves something open, such as members a body does not name, the schema leaves it open.

| File | Message |
| --- | --- |
| [`token-response.schema.json`](token-response.schema.json) | `POST /openangel/token`, 200 |
| [`token-error.schema.json`](token-error.schema.json) | `POST /openangel/token`, any 4xx |
| [`permission-request.schema.json`](permission-request.schema.json) | `POST /openangel/permissions` request body, when the response is 201 |
| [`permission-created.schema.json`](permission-created.schema.json) | `POST /openangel/permissions`, 201 |
| [`permission-read.schema.json`](permission-read.schema.json) | `GET /openangel/permissions/{id}`, 200 |
| [`problem-details.schema.json`](problem-details.schema.json) | `POST /openangel/permissions` and `GET /openangel/permissions/{id}`, any 4xx or 5xx |
| [`common.schema.json`](common.schema.json) | No message. Definitions the others use: handle, time, line, period. |

## What the schemas are checked against

Run `make check-schemas` to check the seven required schema files, the recorded exchanges and the script's synthetic exchanges. [`scripts/check-schemas.py`](../scripts/check-schemas.py) checks each schema file for draft 2020-12 validity and its informative notice. It requires at least one recording in [`examples/lunch-paragraph/wire/`](../examples/lunch-paragraph/README.md).

The checker matches the request method and path, then accepts the success status for that route or a 4xx or 5xx, subject to two status rules. A permission read whose query carries neither `request` nor `received` must get 404, 401 or a 5xx. An `invalid_client` response to a token request that carries an `Authorization: Basic ...` header must get 401. Any other method, path or status fails, including redirects. Every body covered by the table goes through its schema validator and must be an object. For a token 5xx allowed by these rules, the response body can be any JSON object or absent. The checker applies no response schema in that case because the specification is silent.

A successful token request must carry a form string. A token request that receives a 4xx or 5xx may carry a form string, including an empty one, or omit its body. A permission request that receives a 4xx or 5xx may carry any JSON value or omit its body. The two status rules use the read's query keys or the token request's Basic header and response error. Other refusal checks cover the message shapes. A permission read request always carries no body, recorded as null or an omitted member.

| Schema | Recorded exchanges |
| --- | --- |
| `token-response` | `bento-token`, `tiffin-token` |
| `token-error` | none recorded |
| `permission-request` | `bento-asks`, `bento-asks-again`, `tiffin-asks` |
| `permission-created` | `bento-asks`, `bento-asks-again`, `tiffin-asks` |
| `permission-read` | `bento-first-read`, `bento-acknowledges`, `bento-reads-version-2`, `bento-reads-empty`, `bento-reads-revoked`, `tiffin-first-read`, `tiffin-reads-expired` |
| `problem-details` | `bento-no-query`, `bento-wrong-request`, `tiffin-reads-bento-id` |

The same exchange checker runs against the recordings and synthetic cases that should pass or fail. The Python pass checks the calendar and deadline comparison for the time fields below. It also checks supplementary Default_Ignorable_Code_Point characters in the three permission request fields and the permission read's answer text.

## What a schema cannot say

- That a date exists. The script checks `decideBy`, `askBy` when it is a time, and `answer.useBy`. It applies the RFC 3339 leap-year rule, including to year 0000.
- That `useBy` is not later than `askBy`. The script checks this one.
- That `account` names the account signed in at the company, that `question` and `purpose` match what was asked, and every rule of sections 4 and 5 about what an agent does.
- That a company in a deployment asks for no period under one hour (section 6). The schema accepts 1 second, because section 3 does.
- That a problem detail carries the status of the response. The checker also leaves the status of `invalid_client` responses without a Basic header to the route's general status rules.

## Regular expressions

Every pattern is written to read the same in Python's `re` and in ECMA-262 without the `u` flag. Each anchored pattern ends with `(?!\n)` after `$`, so a trailing line feed is refused in both. The `defaultIgnorableBmp` pattern uses `\uXXXX` escapes for the Unicode 16 Basic Multilingual Plane set. The checker tests it against the full BMP set and requires `visibleLine` to exclude it. The synthetic exchanges exercise representative BMP characters, the line separator U+2028 and supplementary characters through `question`, `purpose`, `account` and `answer.text` on successful exchanges. The Python sender check covers U+1BCA0 to U+1BCA3, U+1D173 to U+1D17A and U+E0000 to U+E0FFF. The Unicode 16 list may lag a later version.

## Where the specification is silent, and the schemas are open

- The personal agent sends `"answer": null` for both `expired` (section 3) and `revoked` (section 5, rule 7). An `expired` read also carries an `askBy` time. Active and revoked reads can carry either form of `askBy`. Even if the body fails this check, a company agent acts on `expired` or `revoked` as soon as it sees that status (section 4).
- The text of an answer: the Default_Ignorable rule is the personal agent's (section 5, rule 4). The schema checks it as a sender-side check. A company agent MUST NOT refuse a reply on that basis (section 4).
- A number written with a fraction, such as `1.0`: JSON Schema `integer` accepts it. The specification says "whole" and does not say whether this form counts.
- `token_type` accepts any case. Problem details allow every member to be omitted and a `status` from 100 to 599.

The token success schema uses a nonnegative `expires_in` as in RFC 6749 appendix A.14. The token error schema checks the character sets of `error`, `error_description` and `error_uri` defined by RFC 6749 section 5.2 and appendix A.7–A.9. The `error_uri` check allows an empty reference and checks percent escapes. It leaves the rest of the RFC 3986 URI-reference grammar unchecked.
