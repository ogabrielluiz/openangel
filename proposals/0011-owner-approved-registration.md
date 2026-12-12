# 0011 Owner-approved app registration

## Status

open

## Summary

An app that knows the address of a personal agent can learn whether the owner can register it in the browser. Registration supplies credentials. The owner makes a separate decision for every question.

## Problem

Section 1 says “Version 0.2 defines no message for handing these over (section 7).” Today someone has to provision a client id and secret for each pairing before the app can send its first question. An app cannot tell whether an agent can do this for the owner.

## What changes for a company agent

An app that opts in starts with a trusted origin. It checks the advertised endpoints, keeps a one-use verifier in the signed-in session and redeems a short-lived code at that same origin. It still has to ask for permission. It keeps the credentials on its server.

## What changes for a personal agent

The agent can advertise an optional registration endpoint. Before issuing credentials it shows the signed-in owner the app's origin and return address. The registered name comes from the origin. A cap and an expiry time bound the number of unanswered requests.

## Compatibility with earlier drafts

The [experiment](../docs/registration.md) runs alongside Draft 6. No existing message changes. An older agent can continue to use provisioned credentials. No company has to send a secret to an address it learns from another server.

## Options considered

1. Keep provisioning out of band. Neither implementation changes. Every new pairing needs help from whoever operates both servers.
2. Let any client register itself. The company can start asking immediately. The personal agent has to deal with requests from unrecognized apps, and the specification would need a trust policy.
3. Add an optional owner decision. Both agents implement a short exchange. There is one extra decision on the first visit. An operator can leave the feature off. The experiment implements this option.

## Open questions

Should an agent offer an owner a list of registered apps and a way to rotate or withdraw a client's credentials independently of its permissions? Should an app have to prove control of an origin beyond receiving the browser return? How should a company learn which personal agent a person trusts?

## Decision
