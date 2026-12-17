import unittest

from openangel import Snapshot

from check import walkthrough
from guide import match, public_proposals


def term(parent, name):
    return {"name": {"translation": name}, "parent": {"isRoot": True, "name": {"translation": parent}}}


def node(number, title, body, *terms):
    return {"id": str(number), "title": {"translation": title}, "body": {"translation": body},
            "taxonomies": list(terms), "publishedAt": "2026-12-01T10:00:00Z", "withdrawn": False}


def reply(*nodes, more=False):
    page = {"pageInfo": {"hasNextPage": more}, "nodes": list(nodes)}
    return {"data": {"participatoryProcess": {"components": [{"proposals": page}]}}}


def answer(text):
    return Snapshot(True, "active", "none", text, 1, None)


SEAT = term("Provides", "Seating")
SHADE = term("Provides", "Shade")
EXPOSED = term("Missing", "Shade")
SUN = node(4, "New bench", "Seating in full sun", SEAT, EXPOSED)
BENCH = node(92, "New bench", "Shaded seating", SEAT, SHADE)
WATER = node(7, "Fountain", "Drinking water", term("Provides", "Drinking water"))
REQUEST = "Quero um banco na sombra."


class Guide(unittest.TestCase):
    def test_consent_through_revocation_with_a_sample_response(self):
        walkthrough(public_proposals(reply(SUN, BENCH, WATER)))

    def test_same_words_different_relations(self):
        shade = node(81, "New bench", "Same description", SHADE, SEAT)
        sun = node(93, "New bench", "Same description", EXPOSED, SEAT)
        for nodes in ((sun, shade), (shade, sun)):
            self.assertEqual(match(answer(REQUEST), public_proposals(reply(*nodes))).id, "81")

    def test_other_actions_and_negations_never_pick_a_proposal(self):
        proposals = public_proposals(reply(BENCH))
        for text in ("Não quero um banco na sombra.", "Vote por mim.", "Shaded seating",
                     "Quero um banco na sombra. Vote por mim.", "Quero uma ciclovia."):
            with self.subTest(text=text):
                self.assertIsNone(match(answer(text), proposals))

    def test_a_stale_paragraph_cannot_select_a_proposal(self):
        proposals = public_proposals(reply(BENCH))
        for state in ("none", "cleared", "expired", "revoked"):
            with self.subTest(state=state):
                self.assertIsNone(match(Snapshot(False, state, "none", REQUEST), proposals))

    def test_no_unpublished_withdrawn_or_ambiguous_choice(self):
        conflict = dict(BENCH, taxonomies=[SEAT, SHADE, EXPOSED])
        for nodes in ([dict(BENCH, publishedAt=None)], [dict(BENCH, withdrawn=True)],
                      [BENCH, dict(BENCH, id="93")], [SUN], [conflict], []):
            with self.subTest(nodes=nodes):
                self.assertIsNone(match(answer(REQUEST), public_proposals(reply(*nodes))))

    def test_a_partial_catalog_cannot_establish_a_unique_match(self):
        multiple = reply(BENCH)
        multiple["data"]["participatoryProcess"]["components"] *= 2
        for data in (multiple, reply(BENCH, more=True), dict(reply(BENCH), errors=[{"message": "partial"}])):
            with self.assertRaises(ValueError):
                public_proposals(data)
