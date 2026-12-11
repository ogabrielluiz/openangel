# How the specification is written

These rules apply to [spec/openangel.md](../spec/openangel.md). A change to a rule is normative and starts as a proposal ([CONTRIBUTING.md](../CONTRIBUTING.md)).

## Requirement words

- Requirement words are those of BCP 14 (RFC 2119 and RFC 8174). They carry that meaning only in capitals: MUST, MUST NOT, REQUIRED, SHOULD, SHOULD NOT, RECOMMENDED, MAY, OPTIONAL.
- Each normative sentence names the party it binds as its subject: the company agent, the personal agent, the company, or a deployment.
- Write one requirement per sentence where possible.
- Possibility is "can", not lowercase "may".
- Lowercase "must", "should" and "may" are not used for requirements. `make check-docs` lists them.
- `make check-docs` checks local destinations in inline and reference-style Markdown links and images, and in HTML `<a href>` and `<img src>` attributes in tracked Markdown files. It recognizes Markdown headings, HTML `id` attributes and `<a name>` as fragment targets. It skips fenced and inline code and HTML comments. HTML inside a Markdown link label is checked, and text in a Markdown destination or title is read as part of the link.

## Informative parts

The abstract, the status, the conformance section, the security and privacy considerations, the IANA considerations, the references, examples and snippets are informative. The conformance section says which sentences bind which party and adds no requirement. These parts use no capital requirement words. They can point to a rule but do not add one.

## Headings and numbers

- Headings of numbered sections keep their exact text, so links to them keep working.
- The rules of section 5 keep their numbers. Other documents refer to them as "rule 4 of section 5".

## When a rule changes

The same change goes to:

- [docs/overview.md](overview.md);
- `schema/`, if a message changes;
- `examples/`, if a recorded exchange changes;
- [CHANGELOG.md](../CHANGELOG.md).

A new rule starts as a proposal. See [GOVERNANCE.md](../GOVERNANCE.md).

## Words

Use the repository's names for the parties: the person, the personal agent, the company agent, and "the company" for the organisation. Use plain words and short sentences.
