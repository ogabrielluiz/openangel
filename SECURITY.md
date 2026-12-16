# Security

## Report privately

[Report a vulnerability to the repository owner](https://github.com/ogabrielluiz/openangel/security/advisories/new) using GitHub's private vulnerability reporting. You can also open the repository's Security tab and choose **Report a vulnerability**. Keep the details out of public issues, commits and pull requests.

Give the affected tag or commit, the component, a short reproduction with fictional data, and what an unauthorized party could read or do. If a protocol rule is involved, link the section. When possible, include the expected behavior and the observed result.

Never include real notes, keys, sign-in links, tokens, private addresses or unredacted traces. If you accidentally exposed a credential, revoke it at its source.

## Scope

- Protocol flaws, such as a company agent reading an answer the person did not approve.
- Security problems in the personal agent, company agents, SDKs, conformance tools or scripts maintained in this repository. Include the command or deployment assumptions needed to reproduce the problem.
- A problem in how OpenAngel handles data sent to a hosted model. Report flaws in the provider's own service directly to the provider.

The [demo tools](demo/README.md) are for walkthroughs. A successful local demonstration does not establish that a deployment is secure. [The overview](docs/overview.md) explains what a hosted model sees.

## Bounty

There is no bounty.
