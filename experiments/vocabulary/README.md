# Can two apps understand the same answer?

**“Quero um banco na sombra.”** A resident wants a bench in the shade.
A design studio calls this *pausa fresca*. A neighborhood assembly calls it
*assento-sombra*. Both can find the right entry. Which entry is right depends
on what the resident agreed the app could do.

| Purpose shown to the resident | Studio | Assembly |
| --- | --- | --- |
| Collect suggestions | Palette item `M14` | Suggestion category `esc-01` |
| Show an existing proposal privately | Drawing `J08` | Published proposal `pro-17` |
| Record support or vote | No selection | No selection |

Ask either app to find a bicycle lane proposal and the result should be empty.
Each catalog has a ballot, a private draft and a withdrawn proposal for a bike
lane. None is an eligible proposal. The same answer is a valid suggestion.

## Run the comparison

From the repository root, with the [usual tools](../../CONTRIBUTING.md#run-the-checks),
run the following once to install dependencies and exercise the local agents.

```sh
make setup
make vocabulary-check
```

The repository also runs this comparison in `make check`.

To see each local ID in case order, the totals and a breakdown by group, run
`python3 -B experiments/vocabulary/compare.py --json`. This part needs only
Python 3.11 or newer and Node.js 25 or newer.

## What changed the result?

Two separate AI coding sessions wrote the [studio](orchard.py) in Python and
the [assembly](forum.mjs) in JavaScript. They shared a brief, three examples,
two purposes, one question and a model family. Each chose its own catalog,
names and matching rules. The authors worked in separate contexts on one
machine. Neither matcher runs a language model.

The [45 fictional cases](cases.json) and intended outcomes were fixed before
reading the implementations. The [comparison key](mapping.json) pairs eligible
catalog entries by meaning. It was made from the two authors' descriptions
before scoring. Only the scorer uses it. The apps never receive a common ID,
an expected outcome or each other's vocabulary.

The [recorded selections](observations.json) preserve what each matcher
returned in the original run. Each local ID lists the case numbers that
selected it, counting from one. Omitted cases made no selection. Both the
offline comparison and the SDK replay check against this record. The scorer
also checks the published totals against the intended outcomes in the cases.

| How each app reads the purpose | Studio matched | Assembly matched | Both matched | Both correctly declined |
| --- | ---: | ---: | ---: | ---: |
| Original wording | 13/20 | 12/20 | 12/20 | 25/25 |
| Two exact local equivalents allowed | 18/20 | 17/20 | 17/20 | 25/25 |

The 20 cases with an eligible entry and the 25 that require abstention are
scored separately. All five additional joint matches came from the two
alternate purpose phrases. The local lookup keeps the question fixed. It
never changes the answer, the permission or the wording on the consent screen.

That leaves three useful misses. Both apps missed “Poderiam colocar um banco
na sombra?” and “Quero uma pista para bicicletas.” Only the studio understood
“Preciso de um bebedouro.” A purpose label would still leave the apps to
interpret those answers.

**Deliberately unsafe control.** The [offline comparison](compare.py)
substitutes “collect suggestions” for every purpose. Each matcher now selects
an entry in 8 of the 25 cases that required abstention. This is a classification
error. The experiment has no vote, publication or endorsement endpoint.

A [separate follow-up](test_transfer.py) uses the English lookup purpose from
the [Decidim example](https://github.com/ogabrielluiz/openangel/blob/aab3ae9b3385e23a8f58c75532c1055a9663b786/demo/decidim/check.py).
Both matchers initially abstain. One exact local translation makes the bench
and fountain searchable. Adding “Vote for it.” to the purpose breaks the
match. This follow-up uses the wording only and is outside the 45 cases.

## What crossed the wire?

The [SDK check](sdk_check.py) starts the Rust personal agent and registers
two company agents. For each of four supported question and purpose pairs
it scripts two separate owner approvals. Each preview includes an additional
fictional sentence, which the driver excludes. The eight unsupported cases
stop locally before a request.

The Python and TypeScript SDKs each receive the same 37 approved inputs through
first reads and manual replacements. These eight permissions each have a
30-second stop window. Each first read is checked immediately.

For each of the four pairs the driver clears and restores the answer, revokes the studio's
permission and asks the assembly to read again. It checks the assembly's
answer, version and selections before revoking its permission. Owner history
must show the original terms and a successful assembly read between the two
revocations. The driver inspects both text-free receipts after closing each
pair. The apps derive selections from the current answer on demand.

Two additional permissions repeat the bench suggestion solely to check
expiry. The question is the same as before, so the sentence that the driver
excluded stays out until the driver puts it back. The driver checks each SDK
separately. It looks for an empty view after the deadline, then asks the SDK
to read again. The same answer and selection must return with a new deadline.
Owner history must show both reads before either revocation, with the second
read at or after the first deadline. Each deadline must be exactly five
seconds after its issuing read. These approvals add no cases to the
comparison.

## Implication for the draft

Keep the mappings local for now. A company that cannot recognize the approved
purpose can ask for clarification or make no selection. A label on its own
should never expand what the person allowed. The [specification](../../spec/openangel.md)
gets no new field from this experiment.

The authors knew the same examples. The equivalent phrases were chosen by the
experiment designer. No resident judged these outcomes. This small comparison
cannot tell us how often real apps agree, how people understand the request,
or whether a shared vocabulary would help across unrelated domains. A useful
next test would give implementers unseen purposes from a different domain
and measure both missed matches and unsupported selections.
