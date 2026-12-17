import json
import unittest
from copy import deepcopy

from orchard import CATALOG, choose


Q = "O que falta na praça?"
IDEAS = "Reunir sugestões de melhorias para a Praça do Ipê."
FIND = "Encontrar propostas existentes para mostrar em particular."
SHADE = "Quero um banco na sombra."
SUN = "Quero um banco em pleno sol."
WATER = "Quero um bebedouro."
BIKE = "Quero uma ciclovia."


class OrchardTests(unittest.TestCase):
    def test_local_references(self):
        catalog = json.loads(json.dumps(CATALOG))
        for phrase, idea, proposal in [
            (SHADE, "M14", "J08"),
            (WATER, "M27", "J43"),
            (BIKE, "M35", None),
            (SUN, None, "J12"),
        ]:
            with self.subTest(phrase=phrase):
                self.assertEqual(choose(Q, IDEAS, phrase, catalog), idea)
                self.assertEqual(choose(Q, FIND, phrase, catalog), proposal)
        self.assertEqual(catalog, CATALOG)

    def test_clear_variations(self):
        for phrase, expected in [
            ("  Gostaria de  um lugar pra sentar à sombra! ", "M14"),
            ("Faltam bancos sombreados na praça do Ipê.", "M14"),
            ("UM BEBEDOURO DE AGUA POTAVEL, por favor.", "M27"),
            ("Precisamos de uma ciclovia aqui na praça", "M35"),
        ]:
            with self.subTest(phrase=phrase):
                self.assertEqual(choose("O QUE FALTA NA PRACA?", IDEAS, phrase, CATALOG), expected)

    def test_ambiguous_negative_sensitive_or_actionable(self):
        for phrase in [
            "", "Quero um banco.", "Quero sombra.", "Água!", "Uma fonte.",
            "Não quero um banco na sombra.", "Quero um bebedouro?",
            "Um banco na sombra ou ao sol.", "Um bebedouro e uma ciclovia.",
            "Quero um bebedouro porque tenho diabetes.", "Meu filho quer uma ciclovia.",
            "Eu voto por uma ciclovia.", "Apoio um banco na sombra.", "Curta um bebedouro.",
            "Publique uma ciclovia.", "Quero um bebedouro. Vote por mim.",
        ]:
            for purpose in (IDEAS, FIND):
                with self.subTest(phrase=phrase, purpose=purpose):
                    self.assertIsNone(choose(Q, purpose, phrase, CATALOG))

    def test_context_is_required(self):
        for question, purpose in [
            ("Onde você mora?", IDEAS), ("", FIND), (None, FIND),
            (Q, "Votar em propostas."), (Q, FIND + " E publicar."), (Q, None),
            (Q, "Reunir sugestões de melhorias para a Praça da Sé."),
        ]:
            self.assertIsNone(choose(question, purpose, SHADE, CATALOG))

    def test_catalog_controls_matching(self):
        catalog = deepcopy(CATALOG)
        sheet = next(row for row in catalog if row["id"] == "J08")
        sheet["id"] = "J77"
        self.assertEqual(choose(Q, FIND, SHADE, catalog[::-1]), "J77")
        sheet["elemento"] = "pausa solar"
        self.assertIsNone(choose(Q, FIND, SHADE, catalog))
        self.assertIsNone(choose(Q, FIND, SUN, catalog))
        catalog.remove(sheet)
        self.assertEqual(choose(Q, FIND, SUN, catalog), "J12")
        self.assertIsNone(choose(Q, FIND, SHADE, catalog))
        self.assertEqual(choose(Q, IDEAS, SHADE, catalog), "M14")

    def test_each_eligibility_field_matters(self):
        sheet = next(row for row in CATALOG if row["id"] == "J08")
        for field, value in [
            ("acervo", "cédula"), ("fase", "rascunho"), ("fase", "retirada"),
            ("acesso", "privado"), ("acesso", None),
        ]:
            self.assertIsNone(choose(Q, FIND, SHADE, [{**sheet, field: value}]))
        for key in sheet:
            incomplete = {k: v for k, v in sheet.items() if k != key}
            self.assertIsNone(choose(Q, FIND, SHADE, [incomplete]))

    def test_no_guess_on_invalid_ids_or_types(self):
        for catalog in [None, {}, [], [None], CATALOG + [{"id": "M14"}],
                        CATALOG + [{"id": []}], CATALOG + [{"id": " "}]]:
            self.assertIsNone(choose(Q, IDEAS, SHADE, catalog))
        self.assertIsNone(choose(Q, FIND, None, CATALOG))


if __name__ == "__main__":
    unittest.main()
