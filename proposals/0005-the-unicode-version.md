# 0005 The Unicode version

## Status

open

## Summary

The specification names two Unicode properties and gives no Unicode version. The reference personal agent takes its data for the two from two different places. The versions of those may differ from each other and from other implementations.

## Problem

Section 3 says: "`question`, `purpose` and `account` hold no character Unicode marks Default_Ignorable_Code_Point." and "A line holds at least one character that is not white space, by the Unicode property White_Space." Section 5, rule 4 says: "These are the characters Unicode marks Default_Ignorable_Code_Point." None names a version of Unicode. Section 11 lists the Unicode Standard as an informative reference and marks it "no version".

Both properties may change between Unicode versions. A newly assigned character may be marked Default_Ignorable_Code_Point. A character that one version leaves out of the set may be in it in the next. The Unicode stability policy limits some changes to property values. This proposal did not check how far it covers these two properties, so it says "may".

The reference personal agent has its own table of ranges in `implementations/personal-agent/src/domain/default_ignorable.rs`. [THIRD-PARTY-NOTICES.md](../THIRD-PARTY-NOTICES.md) says it uses "data from the Unicode Character Database" and links the Unicode License v3. It names no version of the data. The table in the source gives ranges and no version either. The table has the range 0x180B to 0x180F. To this proposal's knowledge, U+180F is Default_Ignorable_Code_Point only from Unicode 14.0, so the table is from 14.0 or later. This was not checked against the Unicode Character Database files.

The White_Space check is not in that table. The reference checks it in `implementations/personal-agent/src/domain/mod.rs` with the Rust standard library (`str::trim`), so its data comes from the Rust toolchain. `rust-toolchain.toml` pins that toolchain, and neither file names a Unicode version. The reference therefore takes the two properties from two sources, which need not agree on a version.

It matters to an implementer because two personal agents built from different Unicode versions can disagree about the same line. One accepts a request that the other answers with 400. One sets an answer aside because it holds a character the other allows. Section 4 limits a company agent's own check of a text to this: "Of a text, a company agent MUST check that it is a line of at most 1000 code points, and MUST NOT refuse a reply for any other property of the text." So the difference shows only between personal agents.

## What changes for a company agent

It would know which version to use if it checks a line before it sends. Today it need not, since section 4 puts the rule on the personal agent.

## What changes for a personal agent

It would use the named version or a later one, depending on the option.

## Compatibility with earlier drafts

An earlier draft is not part of this question. A personal agent built on another version would have to say that it differs or update its data.

## Options considered

Name one Unicode version in the specification.
- Company agent: can check a line exactly if it wants to.
- Personal agent: uses that version's data. A newer character is not rejected until the text moves to a newer version.
- Specification: names a version and needs a rule for when it changes. The reference needs its table and its use of the standard library to match it.

Say "the version the personal agent's platform provides", with a floor, for example "version N or later".
- Company agent: cannot check exactly, and the specification says so.
- Personal agent: free to follow its library, but two agents may differ for a time.
- Specification: a floor and a sentence on differences.

Say nothing and have the reference code and the notice record the versions it uses.
- Company agent: no change.
- Personal agent: the reference one records its versions. Others choose their own.
- Specification: no change, though the silence stays.

## Open questions

- Which version does the Rust standard library of the pinned toolchain hold for White_Space? The files do not say, and this proposal did not look it up.
- If a version is named, who updates it when Unicode publishes a new one, and does that count as a change of the contract?

## Decision

