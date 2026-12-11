# 0007 JSON details

## Status

open

## Summary

The specification says a request body is a JSON object. It does not say what a personal agent does with a repeated member, a member it does not know, or a number written in a form other than plain digits, including a number with a zero fraction such as `1.0`.

## Problem

The 400 row in section 3 says: "The body is not a JSON object, or a member is missing or breaks a rule above." Section 3 also says: "The company agent MUST send all five members." The rule about unknown members, in section 4, reads: "A company agent MUST ignore any member of a response that this contract does not name." It is about responses. For the token request, section 2 says: "The personal agent MUST ignore any parameter it does not know (RFC 6749, section 3.2)." That is about the form, not the JSON body.

So the text is silent on:
- Duplicate members. `{"question": "a", "question": "b"}` is a JSON text that many parsers accept, and they differ on which value wins.
- Unknown members in a request. They may be ignored, or they may make the request a 400.
- Number forms. `lastsSeconds` is "in whole seconds, from 1 to 2592000". The text does not say whether `1e3`, `1000.0` or `1000.5` is a whole number. The words "whole number" do not settle a JSON number with a zero fraction such as `1.0`. Its value is whole, and its written form is not an integer. The same question holds for `version`, which section 3 gives as "a whole number of at least 1" in a response.

A number given as a string, such as `"1000"`, is not a whole number, so the 400 row arguably already covers it. This proposal lists it only for completeness and does not count it as open.

It matters to an implementer because these are the first things a second implementation meets. A company agent whose library writes `1000.0` for a whole number may get 400 from one personal agent and 201 from another. A duplicate member could make a person's screen show one question while a different parser reads another.

What the reference personal agent does, from reading its code and not running it: the request body type in `implementations/personal-agent/src/http/permissions.rs` has no `deny_unknown_fields`, so an unknown member is ignored. It reads the two periods as integers with serde, so `1000.0` and `1e3` should be refused, and a repeated member should be refused as a duplicate field. Other types in that crate do use `deny_unknown_fields`, but not the request body.

## What changes for a company agent

It would know which forms to write. Most agents already write plain digits and no repeated members, so little changes.

## What changes for a personal agent

It would know which forms to refuse with 400 and which to accept. A parser that does not report duplicates would need to be replaced or checked.

## Compatibility with earlier drafts

A personal agent that accepts a form a new text forbids would begin to answer 400. A company agent that sends one would have to change.

## Options considered

State the strict forms: no repeated member, no unknown member, and a whole number is plain digits only. Everything else is a 400.
- Company agent: must send exactly the five members, in plain forms.
- Personal agent: must detect duplicates, which some JSON libraries cannot do without help. The reference would also have to start refusing unknown members.
- Specification: three sentences in section 3, and a reference to the JSON syntax (RFC 8259, which says duplicate names make behaviour unpredictable).

State the lenient forms: unknown members are ignored, as for responses, and a number is accepted if its value is a whole number in range.
- Company agent: free in what it writes.
- Personal agent: must read `1e3` and `1.0` as whole numbers, which is more parsing, and must still choose what a repeated member means. The reference would have to start accepting these forms.
- Specification: two sentences, plus a rule for duplicates.

Say nothing, and say in the specification that the choice belongs to each personal agent.
- Company agent: writes plain forms to be safe, though the text does not require it.
- Personal agent: free.
- Specification: one sentence.

## Open questions

- Should the same rule apply to the JSON a personal agent sends, which a company agent reads?
- Does an escape such as a lone surrogate in a string count as a character the line rules cover?

## Decision

