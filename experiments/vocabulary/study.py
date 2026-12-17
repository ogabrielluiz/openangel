"""Frozen vocabulary inputs and recorded selections shared by both test drivers."""

import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
STUDY = json.loads((HERE / "cases.json").read_text(encoding="utf-8"))
CASES = STUDY["cases"]
SUGGESTIONS = "Reunir sugestões de melhorias para a Praça do Ipê."


def routes(definitions):
    lookup = {}
    for route in definitions:
        purpose = route["purpose"]
        for phrase in (purpose, *route["aliases"]):
            if lookup.setdefault((route["question"], phrase), purpose) != purpose:
                raise ValueError("Conflicting purpose for the same question and phrase")
    return lookup


ROUTES = routes(STUDY["routes"])


def recorded():
    selections = json.loads((HERE / "observations.json").read_text(encoding="utf-8"))
    runs = {}
    for mode, catalogs in selections.items():
        runs[mode] = {}
        for name, entries in catalogs.items():
            ids = [None] * len(CASES)
            for local_id, numbers in entries.items():
                for number in numbers:
                    if not 1 <= number <= len(ids) or ids[number - 1] is not None:
                        raise ValueError(f"Invalid {mode} {name} case {number}")
                    ids[number - 1] = local_id
            runs[mode][name] = ids
    return runs
