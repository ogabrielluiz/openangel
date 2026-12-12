# Releasing a draft

This is the checklist to prepare a draft `v0.2.0-draft.N`. Publishing is the editor's step. [GOVERNANCE.md](../GOVERNANCE.md) says what a draft means.

## Before tagging

1. Run the full bar from the repository root. First run `pnpm install --frozen-lockfile` in both `implementations/bento` and `sdks/typescript`. See [the SDK checks](../sdks/README.md#verification) for local prerequisites.
   - `make check` (includes `make deletion-check` for both recipients)
   - `make personal-check`
   - `make recipient-check-reference`
   - `make recipient-check-bento`
   - `make recipient-check-selftest`
   - `make demo-check`
   - `make browser-check` (needs Chrome)
2. Check that the recorded examples did not change:

   ```sh
   git rev-parse HEAD:examples
   ```

   The value matches the last tag's value (`git rev-parse v0.2.0-draft.<N-1>:examples`), unless the draft changes a message on purpose. If it does, run `make examples`, review the diff, and say so in the changelog.
3. In [CHANGELOG.md](../CHANGELOG.md), move the "Unreleased" entries under a heading for the new tag, with the date. The tag names the commit. Start a new empty "Unreleased" section.
4. Add an entry to [INTEROPERABILITY.md](../INTEROPERABILITY.md), newest first, with the results from step 1: the steps passed for each recipient, the five recovery results separately, the Chrome version and the personal agents that ran. Give storage and backup observations their own scope. See [the operator checks](deletion.md).
5. Update the status line in [README.md](../README.md) to name the new tag. Check that the walkthrough runs from that checkout.
6. Commit those changes. Run `make check` again on that commit, so the release documents are checked too. Then create an annotated tag on it:

   ```sh
   git tag -a v0.2.0-draft.N -m "OpenAngel 0.2 draft N: <one line>"
   ```

## Publishing

The editor pushes the branch and the tag, and creates the GitHub release. Nothing else in this checklist publishes anything.
