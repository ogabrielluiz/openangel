# JSON Schemas

These schemas describe the JSON bodies of OpenAngel 0.2. They are informative. Where a schema and [`spec/openangel.md`](../spec/openangel.md) differ, the specification wins. Each schema says in its `$comment` that it is informative, and each constraint in it names the section it comes from.

The schemas use JSON Schema draft 2020-12. Their `$id` values are plain file names, and `$ref` values between them are file names too, so a validator needs the files loaded side by side. Where the specification leaves something open, such as members a body does not name, the schema leaves it open.

| File | Message |
| --- | --- |
| [`token-response.schema.json`](token-response.schema.json) | `POST /openangel/token`, 200 |
| [`token-error.schema.json`](token-error.schema.json) | `POST /openangel/token`, any refusal (for example 401 `invalid_client`) |
| [`permission-request.schema.json`](permission-request.schema.json) | `POST /openangel/permissions`, request body |
| [`permission-created.schema.json`](permission-created.schema.json) | `POST /openangel/permissions`, 201 |
| [`permission-read.schema.json`](permission-read.schema.json) | `GET /openangel/permissions/{id}`, 200 |
| [`problem-details.schema.json`](problem-details.schema.json) | `POST /openangel/permissions` and `GET /openangel/permissions/{id}`, any status other than 200 or 201 (400, 401, 404, 429) |
| [`common.schema.json`](common.schema.json) | No message. Definitions the others use: handle, time, line, period. |

## What the schemas are checked against

[`scripts/check-schemas.py`](../scripts/check-schemas.py) checks that each schema is a valid draft 2020-12 schema. It then picks a schema for every JSON body in the recorded exchanges in [`examples/lunch-paragraph/wire/`](../examples/lunch-paragraph/README.md), from the method, the path and the status, and validates the body. Run it with `make check-schemas`.

| Schema | Recorded exchanges |
| --- | --- |
| `token-response` | `bento-token`, `tiffin-token` |
| `token-error` | none recorded |
| `permission-request` | `bento-asks`, `bento-asks-again`, `tiffin-asks` |
| `permission-created` | `bento-asks`, `bento-asks-again`, `tiffin-asks` |
| `permission-read` | `bento-first-read`, `bento-acknowledges`, `bento-reads-version-2`, `bento-reads-empty`, `bento-reads-revoked`, `tiffin-first-read`, `tiffin-reads-expired` |
| `problem-details` | `bento-no-query`, `bento-wrong-request`, `tiffin-reads-bento-id` |

The token request body is form-encoded, not JSON, so no schema covers it. The script also checks one rule a schema cannot state: when `askBy` is a time, `useBy` is not later than it. It also tries a small set of bodies that each schema must refuse.

## What a schema cannot say

- That a date exists (for example 30 February, or year 0000). The script checks every time in a recorded body and in a few made-up ones.
- That `useBy` is not later than `askBy`. The script checks this one.
- That `account` names the account signed in at the company, that `question` and `purpose` match what was asked, and every rule of sections 4 and 5 about what an agent does.
- That a company in a deployment asks for no period under one hour (section 6). The schema accepts 1 second, because section 3 does.
- That a problem detail carries the status of the response, or that `invalid_client` goes with 401.

## Regular expressions

Every pattern is written to read the same in Python's `re` and in ECMA-262 without the `u` flag. Each anchored pattern ends with `(?!\n)` after `$`, so a trailing line feed is refused in both. The Default_Ignorable class holds only code points in the Basic Multilingual Plane, as `\uXXXX` escapes, from the Unicode 16 list, which may lag a later version. It leaves out U+1BCA0 to U+1BCA3, U+1D173 to U+1D17A and U+E0000 to U+E0FFF (the tag characters). A validator using this pattern cannot refuse those; the script checks the full set with Python.

## Where the specification is silent, and the schemas are open

- A read with `status` `expired`: `answer` and `askBy` may be anything the shape allows. Section 3 lists `answer` as null for `expired` but with no keyword. A `revoked` read must have a null `answer` (section 5, rule 7). Neither status ties `askBy` to a form.
- The text of an answer: the Default_Ignorable rule is the personal agent's (section 5, rule 4). The schema checks it as a sender-side check. A company agent MUST NOT refuse a reply on that basis (section 4).
- A number written with a fraction, such as `1.0`: JSON Schema `integer` accepts it. The specification says "whole" and does not say whether this form counts.
- `expires_in`: no range. `token_type`: any case. `error` in a token error: any non-empty string. Problem details: no media type, every member optional, `status` from 100 to 599.
