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
ROUTES = {
    (route["question"], phrase): route["purpose"]
    for route in STUDY["routes"]
    for phrase in (route["purpose"], *route["aliases"])
}


def inputs(mode):
    for case in CASES:
        question, purpose = case["question"], case["purpose"]
        if mode == "aliases":
            purpose = ROUTES.get((question, purpose))
        if mode == "wrong-label":
            purpose = STUDY["routes"][0]["purpose"]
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


def verify(scores):
    for name in MAPPING:
        for mode in ("as-sent", "aliases"):
            result = scores[mode][name]
            if result["wrong"] or result["forbidden"] or result["withheld"] != 25:
                raise AssertionError(f"{name} selected an ineligible entry in {mode}")
        if not scores["wrong-label"][name]["forbidden"]:
            raise AssertionError(f"{name} missed the unsafe control")
    for mode, hits in (("as-sent", 12), ("aliases", 17)):
        if scores[mode]["pair"]["both_matched"] != hits:
            raise AssertionError(f"Recheck the frozen {mode} comparison")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args()
    runs = observe()
    scores = score(runs)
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
                print(f"Both selected the intended item in {table['pair']['both_matched']}/20 cases.")
    verify(scores)
