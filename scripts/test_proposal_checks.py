# /// script
# requires-python = ">=3.10"
# dependencies = ["markdown-it-py==4.3.0", "mdurl==0.1.2"]
# ///
import unittest

from proposal_checks import proposal_errors


PATH = "proposals/0001-example.md"
INDEX = "proposals/README.md"
IMPLEMENTATION = "[Runnable code](../example.py)"
RESULTS = "[Run](https://example.org/report)"


def proposal(status="open", decision="", implementation="", results=""):
    return {
        INDEX: f"""## Proposals

| Number | Title | Status |
| --- | --- | --- |
| [0001](0001-example.md) | Example | {status} |
""",
        PATH: f"""# 0001 Example

## Status

{status}

## Implementation evidence

{implementation}

## Interoperability results

{results}

## Decision

{decision}
""",
    }


class ProposalChecks(unittest.TestCase):
    def test_open_idea_needs_no_code_or_decision(self):
        self.assertEqual(list(proposal_errors(proposal())), [])

    def test_decline_needs_a_reason_but_no_prototype(self):
        self.assertTrue(list(proposal_errors(proposal("declined"))))
        self.assertEqual(list(proposal_errors(proposal("declined", "Covered elsewhere."))), [])

    def test_adoption_requires_both_kinds_of_evidence_and_a_decision(self):
        for status in ("accepted", "in the specification"):
            with self.subTest(status=status):
                good = proposal(status, "Agreed for compatibility.", IMPLEMENTATION, RESULTS)
                self.assertEqual(list(proposal_errors(good)), [])
                for old, new in [(IMPLEMENTATION, "Pending"), (RESULTS, f"`{RESULTS}`"),
                                 ("Agreed for compatibility.", "<!-- TODO -->")]:
                    self.assertTrue(list(proposal_errors({**good, PATH: good[PATH].replace(old, new)})))

    def test_unknown_status_and_disagreement_with_index(self):
        self.assertTrue(list(proposal_errors(proposal("approved"))))
        files = proposal()
        files[INDEX] = files[INDEX].replace("| open |", "| accepted |")
        self.assertTrue(list(proposal_errors(files)))

    def test_duplicate_number_or_missing_entry(self):
        files = proposal()
        files["proposals/0001-other.md"] = files[PATH]
        self.assertTrue(list(proposal_errors(files)))
        self.assertTrue(list(proposal_errors({INDEX: "", PATH: files[PATH]})))
        self.assertTrue(list(proposal_errors({INDEX: files[INDEX]})))

    def test_each_index_row_must_identify_its_own_proposal(self):
        for extra in ("[0002](0001-example.md)", "[0001](0001-example.md)", "0002"):
            with self.subTest(extra=extra):
                files = proposal()
                files[INDEX] += f"| {extra} | Extra | open |\n"
                self.assertTrue(list(proposal_errors(files)))

    def test_open_proposal_leaves_the_decision_to_the_editor(self):
        self.assertTrue(list(proposal_errors(proposal(decision="Approved."))))

    def test_fenced_example_is_not_evidence(self):
        files = proposal("accepted", "Agreed.", IMPLEMENTATION, f"```md\n{RESULTS}\n```")
        self.assertTrue(list(proposal_errors(files)))


if __name__ == "__main__":
    unittest.main()
