"""Separate follow-up with the English purpose used by the Decidim guide."""

import unittest

from compare import MAPPING, ROUTES, classify

QUESTION = "O que falta na praça?"
LOOKUP = "Find an existing proposal to show you privately."
LOCAL = "Encontrar propostas existentes para mostrar em particular."
BENCH = "Quero um banco na sombra."


class Transfer(unittest.TestCase):
    def test_exact_local_translation_with_no_protocol_field(self):
        self.assertNotIn((QUESTION, LOOKUP), ROUTES)
        reviewed = {**ROUTES, (QUESTION, LOOKUP): LOCAL}
        samples = [
            (LOOKUP, BENCH),
            (LOOKUP, "Quero um bebedouro."),
            (LOOKUP, "Quero uma ciclovia."),
            (LOOKUP, "Não quero um banco na sombra."),
            (LOOKUP, "Vote por mim."),
            (LOOKUP + " Vote for it.", BENCH),
        ]
        raw = classify([(QUESTION, purpose, text) for purpose, text in samples])
        translated = classify([(QUESTION, reviewed.get((QUESTION, purpose)), text) for purpose, text in samples])
        for name, meanings in MAPPING.items():
            self.assertEqual(raw[name], [None] * len(samples))
            comparison = [meanings[value] if value else None for value in translated[name]]
            self.assertEqual(comparison, ["proposal/shade", "proposal/water", None, None, None, None])

    def test_trusting_a_conflicting_lookup_label_creates_a_false_match(self):
        purpose = LOOKUP + " Vote for it."
        original = classify([(QUESTION, purpose, BENCH)])
        substituted = classify([(QUESTION, LOCAL, BENCH)])
        for name in MAPPING:
            self.assertIsNone(original[name][0])
            self.assertEqual(MAPPING[name][substituted[name][0]], "proposal/shade")


if __name__ == "__main__":
    unittest.main()
