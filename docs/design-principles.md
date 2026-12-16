# Design principles

Use these questions to review a change. They explain what the project values. The [specification](../spec/openangel.md) defines the rules.

## Can the person tell what they are sharing?

Name the recipient, account, question and purpose. Show the exact first answer before approval. Distinguish a single answer from permission to keep it current. Registering an app only lets it ask.

A useful review exercise is to show someone the approval screen and ask what the app will learn after the next update. Compare their prediction with an actual read.

## Can the company do its job with less information?

Start with the smallest useful answer. The personal agent can know why the person has a preference. The company may only need the preference. Keep private source material, excluded facts and unrelated context out of answers and diagnostics.

Try an example where revealing the reason would matter to the person. Check the answer after a change as well as at setup.

## Can two permissions stay independent?

One change to a person's notes can matter to several apps. Each app still has its own question, permission, exclusions and lifetime. Try stopping one connection while keeping the other useful. Check what each company actually receives.

## What happens when something goes wrong?

Distinguish a missing answer from a permission that has ended. Explain what an agent can use during an outage, how a retry affects state and what happens if a process restarts with old data. Name the limit on stale use rather than promising an instant stop.

The [deletion guide](deletion.md) separates observations on the wire from evidence that only an operator can provide about stores, logs and backups.

## Can another implementation reproduce the result?

Describe observable messages and decisions in terms of the two agents. Avoid depending on a particular model, SDK, storage engine or user interface. Compare older and newer peers in both directions. State which checks used a scripted peer and which ran real implementations.

The [recorded exchanges](../examples/README.md) and [interoperability reports](../INTEROPERABILITY.md) are starting points. A change that needs a new rule belongs in a [proposal](../proposals/README.md).
