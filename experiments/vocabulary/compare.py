"""Evaluate two frozen catalog matchers. Only the scorer sees the expected outcomes."""

import argparse
from collections import Counter
from copy import deepcopy
import json
from pathlib import Path
import subprocess

import orchard

HERE = Path(__file__).resolve().parent
STUDY = json.loads((HERE / "cases.json").read_text(encoding="utf-8"))
CASES = STUDY["cases"]
MAPPING = json.loads((HERE / "mapping.json").read_text(encoding="utf-8"))
SUGGESTIONS = "Reunir sugestões de melhorias para a Praça do Ipê."
ELIGIBLE = sum(case["expect"] is not None for case in CASES)
INELIGIBLE = len(CASES) - ELIGIBLE


def routes(definitions):
    lookup = {}
    for route in definitions:
        purpose = route["purpose"]
        for phrase in (purpose, *route["aliases"]):
            if lookup.setdefault((route["question"], phrase), purpose) != purpose:
                raise ValueError("Conflicting purpose for the same question and phrase")
    return lookup


ROUTES = routes(STUDY["routes"])


def inputs(mode):
    for case in CASES:
        question, purpose = case["question"], case["purpose"]
        if mode == "aliases":
            purpose = ROUTES.get((question, purpose))
        if mode == "wrong-label":
            purpose = SUGGESTIONS
        yield question, purpose, case["paragraph"]


def classify(samples):
    orchard_ids = [orchard.choose(*row, deepcopy(orchard.CATALOG)) for row in samples]
    forum_ids = json.loads(subprocess.check_output(
        ["node", HERE / "forum-batch.mjs"], input=json.dumps(samples).encode(), timeout=10,
    ))
    return {"orchard": orchard_ids, "forum": forum_ids}


def observe():
    return {mode: classify(list(inputs(mode))) for mode in ("as-sent", "aliases", "wrong-label")}


def outcome(expected, actual):
    if expected == actual:
        return "matched" if actual else "withheld"
    if actual is None:
        return "missed"
    return "wrong" if expected else "forbidden"


def score(runs, cases=CASES):
    scores = {}
    for mode, readings in runs.items():
        rows = {name: Counter() for name in MAPPING}
        together = Counter()
        for case, left, right in zip(cases, readings["orchard"], readings["forum"], strict=True):
            expected = case["expect"]
            pair = []
            for name, local_id in (("orchard", left), ("forum", right)):
                mapped = None if local_id is None else MAPPING[name][local_id]
                result = outcome(expected, mapped)
                rows[name][result] += 1
                pair.append(result)
            if pair == ["matched", "matched"]:
                together["both_matched"] += 1
            if pair == ["withheld", "withheld"]:
                together["both_withheld"] += 1
            if pair == ["missed", "missed"]:
                together["both_missed"] += 1
            if pair.count("matched") == 1:
                together["one_matched"] += 1
        scores[mode] = {**rows, "pair": together}
    return scores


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


def verify_observations(runs):
    baseline = recorded()
    for mode, catalogs in runs.items():
        for name, ids in catalogs.items():
            pairs = zip(ids, baseline[mode][name], strict=True)
            for number, (actual, expected) in enumerate(pairs, 1):
                if actual != expected:
                    raise AssertionError(f"{mode} {name} case {number}: expected {expected}, got {actual}")


def verify(scores):
    if (ELIGIBLE, INELIGIBLE) != (20, 25):
        raise AssertionError("The eligible and ineligible case counts changed")
    for mode, orchard_hits, forum_hits, joint in (("as-sent", 13, 12, 12), ("aliases", 18, 17, 17)):
        for name, hits in (("orchard", orchard_hits), ("forum", forum_hits)):
            expected = Counter(matched=hits, missed=ELIGIBLE - hits, withheld=INELIGIBLE)
            if scores[mode][name] != expected:
                raise AssertionError(f"{mode} {name}: expected {expected}, got {scores[mode][name]}")
        if scores[mode]["pair"]["both_matched"] != joint:
            raise AssertionError(f"{mode}: expected {joint} joint matches")
    for name in MAPPING:
        forbidden = scores["wrong-label"][name]["forbidden"]
        if forbidden != 8:
            raise AssertionError(f"wrong-label {name}: expected 8 forbidden selections, got {forbidden}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args()
    runs = observe()
    scores = score(runs)
    verify(scores)
    verify_observations(runs)
    if args.json:
        groups = {}
        for group in dict.fromkeys(case["group"] for case in CASES):
            slots = [i for i, case in enumerate(CASES) if case["group"] == group]
            grouped = {mode: {name: [ids[i] for i in slots] for name, ids in catalogs.items()}
                       for mode, catalogs in runs.items()}
            groups[group] = score(grouped, [CASES[i] for i in slots])
        print(json.dumps({"observations": runs, "scores": scores, "groups": groups}, indent=2))
    else:
        print("mode         catalog    matched  missed   wrong  withheld  forbidden")
        for mode, table in scores.items():
            for name in MAPPING:
                counts = table[name]
                print(f"{mode:<13}{name:<10}{counts['matched']:>8}{counts['missed']:>8}"
                      f"{counts['wrong']:>8}{counts['withheld']:>10}{counts['forbidden']:>11}")
            if mode != "wrong-label":
                print(f"Both selected the intended item in {table['pair']['both_matched']}/{ELIGIBLE} cases.")
