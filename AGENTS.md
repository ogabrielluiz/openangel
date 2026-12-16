# Working on OpenAngel

Read [CONTRIBUTING.md](CONTRIBUTING.md) and the [design principles](docs/design-principles.md). Check the request, the current branch and the working tree before editing. Preserve other people's changes. Work on a branch or a fork.

## Find the authority

- [spec/openangel.md](spec/openangel.md) defines the protocol. Use its names for the person, the personal agent, the company agent and the company. Examples, schemas and implementations can contain bugs.
- Check the draft tag or commit relevant to the task. Experimental registration and SDK behavior on `main` can differ from a published tag.
- A change to a message, duty, status code or default starts with an [open proposal](proposals/README.md). Keep proposed rules separate from the specification until the editor accepts them. Never invent a decision, test result, reviewer or attribution.

## Keep examples safe to share

Use fictional notes, accounts and answers. Inspect logs and diffs before quoting them. Keep keys, tokens, sign-in links, private addresses and personal records out of commits and reports. Use [private reporting](SECURITY.md) for vulnerabilities.

The scripted walkthrough runs locally. Get authorization before using a hosted model, deploying an app, contacting anyone or publishing work. Stay within the requested scope and avoid duplicate issues or repeated bot comments.

## Verify the change

- Stage new documents before `make check-docs`. Run `make check-schemas` for messages or recorded exchanges. Edit the recorder source for intentional changes to generated examples and review the output of `make examples`.
- For behavior changes, reproduce the problem, add a focused regression case and run it after the fix. The complete CI sequence is `make setup check demo-check interop-check`. See the [contribution guide](CONTRIBUTING.md#run-the-checks) for targeted checks and browser coverage.
- Report what changed, the exact checks run, any skipped or failed checks and the limits of the evidence. Distinguish scripted observations from human decisions and implementation tests from deployment guarantees.
- Disclose material AI assistance when submitting a contribution. A contributor is responsible for the diff and evidence they submit. Follow the [editor and release process](GOVERNANCE.md).
