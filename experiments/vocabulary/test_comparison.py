import unittest
from copy import deepcopy
from unittest.mock import patch

import compare
import study


class Comparison(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.runs = compare.observe()

    def test_a_lost_solo_match_changes_the_published_result(self):
        for mode in ("as-sent", "aliases"):
            with self.subTest(mode=mode):
                runs = deepcopy(self.runs)
                runs[mode]["orchard"][15] = None
                with self.assertRaisesRegex(AssertionError, "orchard"):
                    compare.verify(compare.score(runs))

    def test_one_unsafe_selection_cannot_stand_in_for_eight(self):
        runs = deepcopy(self.runs)
        for ids in runs["wrong-label"].values():
            for i, case in enumerate(compare.CASES):
                if case["expect"] is None and i != 5:
                    ids[i] = None
        with self.assertRaisesRegex(AssertionError, "wrong-label"):
            compare.verify(compare.score(runs))

    def test_another_wrong_selection_with_the_same_score_is_detected(self):
        runs = deepcopy(self.runs)
        ids = runs["wrong-label"]["forum"]
        ids[5], ids[22] = ids[22], ids[5]
        self.assertEqual(compare.score(runs), compare.score(self.runs))
        with self.assertRaisesRegex(AssertionError, "forum.*case 6"):
            compare.verify_observations(runs)

    def test_the_unsafe_control_has_a_fixed_purpose(self):
        before = list(compare.inputs("wrong-label"))
        with patch.object(compare, "ROUTES", study.routes(reversed(study.STUDY["routes"]))):
            self.assertEqual(list(compare.inputs("wrong-label")), before)

    def test_one_phrase_cannot_resolve_to_two_purposes(self):
        first, second = deepcopy(study.STUDY["routes"])
        second["aliases"].append(first["purpose"])
        with self.assertRaisesRegex(ValueError, "purpose"):
            study.routes([first, second])
