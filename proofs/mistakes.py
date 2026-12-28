#!/usr/bin/env python3
"""Proves the programs as they are. Then it plants a mistake in a copy, one at a time, and expects that the proof fails at the
function with the mistake. It also makes changes that do no harm, and expects that the program is still proved. All of them
are in planted.py.

usage: mistakes.py COMPILER CLONE OUT [PROGRAM..]    the first three are those of prove.sh
JOBS copies are proved at once, 2 if it isn't set.
"""

import os
import re
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from planted import HARMLESS, MISTAKES

HERE = Path(__file__).resolve().parent
# What the compiler says when a claim doesn't hold, or when a fact isn't about what the proof uses it for. An error about a name
# or a sign would only say that the text has a slip.
CLAIM_FAILS = re.compile("has goals that its tactic doesn't prove|the goal fails|found no proof|types differ|but this has type"
                         "|`rw`: no occurrence of the path's left endpoint")


def prove(compiler, clone, out, name, old, new):
    """Changes a copy of the program, unless `old` is empty. Returns whether it is proved, the claims that fail, and all that the
    compiler printed. A claim is a function and the name of its goal."""
    with tempfile.TemporaryDirectory() as folder:
        folder = Path(folder)
        for crate in MISTAKES:                      # the program may use the crates beside it
            shutil.copytree(HERE / crate, folder / crate)
        (source,) = (folder / name / "src").glob("*.rt")
        if old:
            text = source.read_text()
            assert text.count(old) == 1, f"{name}/src/{source.name} has to have this once: {old}"
            source.write_text(text.replace(old, new))

        made = folder / "out"                       # what is slow to make stays where it is
        made.mkdir()
        for one in Path(out).resolve().iterdir():
            if one.name.split(".")[0] not in MISTAKES:
                (made / one.name).symlink_to(one)
        answers = folder / name / "proofs" / "Lib.antt"
        while True:
            run = subprocess.run([HERE / "prove.sh", folder / name, compiler, clone, made], capture_output=True, text=True)
            printed = run.stdout + run.stderr
            # A mistake can take a goal away. Its answer goes too, since a refusal for a missing name would say nothing.
            gone = "|".join(map(re.escape, re.findall(r"has no `(\S+)-goal`", printed)))
            before = answers.read_text()
            after = re.sub(rf"^pub ({gone}) .*\n(?:(?:\1 | ).*\n)*", "", before, flags=re.M) if gone else before
            if after == before:
                break
            answers.write_text(after)
        lines = before.splitlines()

    # The compiler names the goals that its tactic can't prove. If an answer in proofs/ fails, it names the line. Two kinds of
    # goal are not the promise, so they don't count: `overflow_..` says that a number stays in its range, and `..-requires-..`
    # that another function is called as it asks.
    claims = []
    for error in re.split(r"^(?=error: )", printed, flags=re.M)[1:]:
        if not CLAIM_FAILS.search(error):
            continue
        if found := re.match(r"error: `(\w+)` has goals", error):
            claims += [(found[1], goal) for goal in re.findall(r"^ +goal (\S+), line", error, re.M)]
        elif found := re.search(r"^ *--> \S+/proofs/Lib\.antt:(\d+):", error, re.M):
            heads = [head[1] for line in lines[:int(found[1])] if (head := re.match(r"pub (\S+) \{𝓁\} : needs\.", line))]
            claims += [tuple(head.split("-", 1)) for head in heads[-1:]]
    claims = [claim for claim in dict.fromkeys(claims) if not re.match("overflow_|.*-requires", claim[1])]
    return run.returncode == 0, claims, printed


def main():
    compiler, clone, out, *names = sys.argv[1:]
    names = names or list(MISTAKES)
    subprocess.run([HERE / "prove.sh", HERE / names[0], compiler, clone, out], check=True)      # makes what the copies share
    failures = 0
    with ThreadPoolExecutor(int(os.environ.get("JOBS", 2))) as pool:
        runs = []
        for name in names:
            harmless = [("nothing is different", "", ""), *HARMLESS[name]]
            for words, old, new, function in [*((*one, None) for one in harmless), *MISTAKES[name]]:
                runs.append((name, words, function, pool.submit(prove, compiler, clone, out, name, old, new)))
        for name, words, function, run in runs:
            proved, claims, printed = run.result()
            if function is None:
                right, what = proved, f"{name}, still proved: {words}"
            else:
                open_goals = [goal for where, goal in claims if where == function]
                right, what = not proved and bool(open_goals), f"{name}, at `{function}`: {words} (open: {', '.join(open_goals)})"
            failures += not right
            print("ok    " if right else "FAILED", what, flush=True)
            if not right:
                print(printed[-3000:], flush=True)
    return failures != 0


if __name__ == "__main__":
    sys.exit(main())
