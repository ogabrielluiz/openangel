# Releasing a draft

This is the checklist to prepare a draft `v0.2.0-draft.N`. Publishing is the editor's step. [GOVERNANCE.md](../GOVERNANCE.md) says what a draft means.

## Before tagging

1. Run `make setup` from the repository root, then run the following checks. See [the SDK checks](../sdks/README.md#verification) for local prerequisites.
   - `make check` (includes `make deletion-check` for both recipients)
   - `make interop-check` (personal agent, both recipients and the checker self-test)
   - `make demo-check`
   - `make browser-check` (needs Chrome)
   - `make sdk-browser-check` when registration or the SDK examples changed (needs Chrome)
2. Check that the recorded examples did not change:

   ```sh
   git rev-parse HEAD:examples
   ```

   The value matches the last tag's value (`git rev-parse v0.2.0-draft.<N-1>:examples`), unless the draft changes a message on purpose. If it does, run `make examples`, review the diff, and say so in the changelog.
3. If an SDK changed since the last tag, check that it has a new version number. With the old number, `pip install` keeps the SDK that an app already has.
4. In [CHANGELOG.md](../CHANGELOG.md), move the "Unreleased" entries under a heading for the new tag, with the date. The tag names the commit. Start a new empty "Unreleased" section.
5. Add an entry to [INTEROPERABILITY.md](../INTEROPERABILITY.md), newest first, with the results from step 1: the steps passed for each recipient, the five recovery results separately, the Chrome version and the personal agents that ran. Give storage and backup observations their own scope. See [the operator checks](deletion.md).
6. Update the status line in [README.md](../README.md) to name the new tag. Check that the walkthrough runs from that checkout.
7. Commit the release documents on a branch, run `make check` and [open a pull request](../CONTRIBUTING.md#open-a-pull-request). Once it merges, confirm that the checks passed on the exact commit you intend to tag on `main`. If the merged code differs from the version you tested, repeat the affected checks.
8. Fetch the upstream repository and its tags. In the commands below, `origin` is `ogabrielluiz/openangel`. Replace `N` with the draft number. Verify the commit and check that the tag is unused before tagging.

   ```sh
   git fetch origin main --tags
   git log -1 origin/main
   git tag --list v0.2.0-draft.N
   git tag -a v0.2.0-draft.N origin/main -m "OpenAngel 0.2 draft N: <one line>"
   ```

## Publishing

The editor pushes only the new draft tag with `git push origin refs/tags/v0.2.0-draft.N`, verifies its target and creates the GitHub release. Leave published draft tags in place. Use a new draft for corrections.
