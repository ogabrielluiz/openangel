# Does a suggestion count as a vote?

Two apps ask a resident **“O que falta na praça?”** (What’s missing from the square?) to collect ideas for improving Praça do Ipê. The resident approves the same sentence for each app separately.

> Quero um banco na sombra.
>
> I’d like a bench in the shade.

Parks looks for a design with both a seat and shade. The council has an idea for shaded seating **and a ballot item with the same wording**. A lookup by text alone can turn the resident’s suggestion into a vote label, even when the approved sentence arrives word for word.

## Run the check

Install the [development tools](../../CONTRIBUTING.md#run-the-checks) and run these commands from the repository root.

```sh
make setup
make suggestion-check
```

The check runs locally with fictional data and no model account. Expect seven `PASS` lines. The pause near the end lets the council’s answer expire. The same check runs in `make sdk-check` and CI.

## What each app can do

[The test cases](case.json) give the expected results independently of the apps. The apps have different vocabularies for the same request. The only approved purpose is collecting suggestions.

| Answer | [Parks](parks.py) design | [Council](council.mjs) idea |
| --- | --- | --- |
| Quero um banco na sombra. | Bench under a tree | Shaded seating |
| Quero um bebedouro. | Water fountain | Drinking water |
| Quero uma ciclovia. | Bike path | None. Only a ballot item matches. |
| Não quero um banco na sombra. | None | None |

The council restricts its lookup to ideas. To see the failure, remove `item.kind === 'idea' &&` from the lookup in a disposable copy and run the check again. It should stop at `council classified a suggestion as a vote`. The fixture has no voting endpoint.

To try this with another app, pick two entries in its own vocabulary that describe the same thing but allow different actions. Check the result against the approved purpose, then remove the allowed entry. The app should leave the answer unclassified if the only match would exceed that purpose.

## What the check observes

1. The [driver](check.py) signs in to the Rust personal agent and submits its HTML forms over loopback HTTP. It declines once, then approves only the first sentence of each preview. A fictional family detail stays out of both answers. The two SDKs read different permissions.
2. The driver checks the exact paragraph and the result each app derives from it. Changing or revoking the Parks answer leaves the council’s suggestion intact.
3. Both apps compute results from a fresh SDK snapshot. Clearing the council answer removes its result. With automatic refresh off, the result also disappears at `useBy`. A fresh read can restore it while the permission is active. After the council reads revocation, the result is gone. Both public catalogs stay available.
4. The driver inspects each app’s temporary directory. The SDK keeps a [receipt](../../sdks/README.md#storage-and-trust) with no answer or selected label. Apps that persist their own indexes or cached results must also follow the [deletion rules](../../spec/openangel.md#deleting-an-answer).

These small apps use fixed phrase tables and the Python and TypeScript SDKs from this checkout. The driver passes the return URLs directly to the SDKs and reads the apps’ views over process pipes. It scripts the resident’s choices. It does not test language understanding, browser behavior or deployment security.

The [purpose rule](../../spec/openangel.md#other-limits-on-use) applies however an app organizes its data. The test can see the apps’ results because they expose them to the driver. A personal agent cannot verify downstream use from an OpenAngel exchange alone. The catalog IDs and the distinction between ideas and votes stay local to the apps.
