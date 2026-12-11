# 0008 References for named mechanisms

## Status

open

## Summary

The specification names several web mechanisms and does not cite where each is defined. Citing them as normative could add requirements that the text does not now have. This proposal lists the candidate references and says, for each, what citing it as normative could add.

## Problem

Section 11 lists four normative references: RFC 2119, RFC 6749, RFC 8174 and RFC 9457. It lists two informative references: RFC 3339 and the Unicode Standard. The text names these mechanisms and has no reference for them:

- Bearer tokens. Section 3 shows `Authorization: Bearer oa_Zr7wLpQx…` and section 2 shows `"token_type": "Bearer"`.
- Base64. Section 2 says the company agent "MUST form-encode the client id and the secret before the Base64 step".
- HTTP semantics. The text uses status codes, methods, headers, media types and redirects throughout. Section 6 says: "A company agent MUST NOT follow a redirect from `/openangel/token`, `/openangel/permissions`, or `/openangel/permissions/{id}`."
- JSON. Section 3 says the 400 applies when "The body is not a JSON object", and section 3 says: "The company agent MUST read the body as JSON, whatever media type the response names."
- `Cache-Control` and the idea of an HTTP cache. Section 6: "The personal agent MUST send `Cache-Control: no-store` on each."
- Origin. Section 1 gives the personal agent's origin, such as `https://personal-agent.example`, and section 5, rule 1 names the `Origin` header: "Under `Referrer-Policy: no-referrer`, Chrome sends `Origin: null` with the screen’s own posts."
- `Referrer-Policy`. Section 6: "The personal agent MUST send `Referrer-Policy: no-referrer` on every response from `/openangel/connect/{request}`, including a redirect to sign-in and an error."
- `Sec-Fetch-Site`. Section 5, rule 1: "When the browser sends `Sec-Fetch-Site`, the personal agent MUST use it to distinguish the screen’s own posts from another site’s."
- `SameSite`. Section 4: "The browser comes back from another site, so a cookie marked `SameSite=Strict` would not come with it."
- The form media type. Section 2 cites RFC 6749, section 2.3.1 and appendix B for the encoding of the id and the secret, and shows `application/x-www-form-urlencoded`. The encoding has a citation. The media type, as the name of a format, has none.
- Framing. Section 5, rule 1: "The personal agent MUST tell the browser never to show the screen inside another page." Section 6 says: "The personal agent MUST prevent framing of every HTML page it serves there, including an HTML error page (section 5, rule 1)." No header is named.

It matters to an implementer because each name has a defining document with its own rules. A reader who follows the name to that document may take on rules the specification did not intend, for example how `Cache-Control` directives combine, or how browsers treat `SameSite` by default. A reader who does not follow it must guess.

Some of these mechanisms are defined in documents that are not RFCs, and some in Internet-Drafts or living standards. The specification would then be citing a text that can change. This proposal did not check the current status of each document.

## The candidates

For each candidate, what citing it as normative could add. "Could" is meant: this proposal did not read each document against the specification line by line.

- RFC 6750, bearer tokens. It defines how a bearer token is sent in the `Authorization` header and the syntax of the credential. It also defines how a resource server answers a request with a missing or bad token, including a `WWW-Authenticate` challenge on a 401. The specification's 401 rows say only that the token is missing, unknown or expired. A normative citation could add the challenge to each 401 on the two permission paths.
- RFC 4648, Base64. It defines the Base64 alphabet and padding. The specification says "the Base64 step" and does not say which alphabet. A normative citation could fix the alphabet and the padding of the credential string in section 2.
- RFC 9110, HTTP semantics. It defines methods, status codes, header fields, media types, redirects and the 401 response. A normative citation could bind every use of those words to its definitions. It could also make rules of its own, such as how a recipient treats a header field it does not know, apply to both agents.
- RFC 8259, JSON. It defines the grammar of a JSON text, an object and a number. It says names in an object should be unique and that the behaviour of a receiver with repeated names is unpredictable. It requires UTF-8 for JSON exchanged between systems. A normative citation could settle what "a JSON object" is. It would not settle the points of proposal 0007, since it leaves repeated names and the meaning of `1.0` as a whole number to the application.
- RFC 9111, HTTP caching. It defines what a cache stores and the `no-store` directive. A normative citation could fix what `Cache-Control: no-store` means in section 6 and what "stored in an HTTP cache" covers, including shared and private caches. RFC 6749, which is already normative, binds token responses in its own words, so the token path may already carry extra rules from it.
- RFC 6454, origin. It defines the origin of a URI and the `Origin` header, including the value `null`. A normative citation could define "origin" in section 1 and section 6, including what a loopback origin is, and it could give the sentence about `Origin: null` a definition. The sentence describes what Chrome does, so a citation would not turn it into a duty for the personal agent.
- W3C Referrer Policy. It defines the `Referrer-Policy` header and the value `no-referrer`. A normative citation could fix what the header carries and what a browser does with it, so that the rule in section 6 points to one definition.
- W3C Fetch Metadata. It defines the `Sec-Fetch-Site` header and its values. A normative citation could define the values the personal agent tells apart, and how a browser sets the header. Section 5, rule 1 now uses `Sec-Fetch-Site` in a MUST, so the meaning of its values bears on a requirement.
- The Internet-Draft that revises RFC 6265, cookies and `SameSite`. It defines the `SameSite` attribute and the values `Strict`, `Lax` and `None`. A normative citation could define what "would not come with it" means for a `SameSite=Strict` cookie. The status of this draft was not checked for this proposal and may have changed. The specification uses `SameSite` once, as an example of what to avoid, so a normative citation of a draft would bind more than the text now uses.

## What changes for a company agent

Probably nothing in what it sends. It would have one place to read what `Bearer`, `SameSite` and form encoding mean. A citation of RFC 6750 or RFC 4648 could change what it sends in the `Authorization` header.

## What changes for a personal agent

It might gain duties. A normative citation of `Cache-Control` could pull in rules about other directives. A citation of `Referrer-Policy` or `Sec-Fetch-Site` ties the text to that document's wording. A citation of RFC 6750 could add a challenge header to each 401.

## Compatibility with earlier drafts

Citing as informative changes no behaviour. Citing as normative could make a behaviour that was allowed no longer allowed.

## Options considered

Cite each as informative, with a sentence saying the specification names the mechanism as used here and the cited document is for background.
- Company agent and personal agent: no new duty.
- Specification: new entries in section 11, which has the heading "Informative references" and holds two now, and a sentence on how the references are read.

Cite each as normative.
- Company agent: bound by, for example, how a bearer token is sent and how form encoding works.
- Personal agent: bound by the cited rules for each header. Some are in Internet-Drafts or living standards that change.
- Specification: new entries under "Normative references", and a check that the text agrees with each.

Cite some as normative, such as bearer tokens and form encoding, and leave browser-only mechanisms informative.
- Company agent: bound only where it sends the mechanism.
- Personal agent: bound where it sends a response.
- Specification: a reason for each split.

## Open questions

- For a living standard, does the specification cite a date or a version?
- Is `SameSite` cited at all, since it appears only as an example of what to avoid?
- Which document, if any, should the media type `application/x-www-form-urlencoded` point to? The keyword review named none.

## Decision

