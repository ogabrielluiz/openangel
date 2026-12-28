# Run the proofs

This page says how to check [the proofs](README.md), how to plant mistakes in the programs, and how to compare an agent with them.

## What you need

- Linux on x86-64 with AVX2, Bash 4.4 or newer, Git, and Python 3.11 or newer. We used a Linux virtual machine on a Mac with an Apple processor, which runs x86-64 programs through Rosetta. In such a machine, run `export ROSETTA_DISABLE_AOT=1` first, or the compiler crashes at its start.
- 4 GB of memory for each proof that runs at the same time, and 9 GB for the proof of a whole executable.
- Rattle's compiler. In December 2026 there is none to download, so you have to build it. Clone [Rattle](https://github.com/anthropics/rattle) at commit `3237c1496bb7566637d2bacf51c67d8c984d4e56` and follow [its instructions](https://github.com/anthropics/rattle/tree/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle#building-from-source). The whole build takes four to six hours on 12 cores with 32 GB of memory. Stage 2 is enough here, so you can stop the build when it prints `Stage 3`.

Set these variables, and run the commands on this page in the folder `proofs`. The paths of `proofs` and `OUT` may not have a space, `*`, `?` or `[`.

```sh
CLONE=~/rattle                                # the clone that you built the compiler in
COMPILER=$CLONE/rattle/build/stage2/rattle
OUT=~/proofs-out                              # a new folder, for prove.sh and mistakes.py alone
```

## Check the proofs

```sh
(
  set -e
  for program in line time holding connecting reading keeping changing sharing; do
    ./prove.sh $program "$COMPILER" "$CLONE" "$OUT"
  done
)
```

Each proof ends with a line such as `connecting is proved, if what it uses keeps its promises: core holding`. The loop proves `holding` too, but not Rattle's library `core`. The command with `--verdict` below proves that too. If a proof fails, the compiler names the goal that is open, and the loop ends with an error.

The first run also prepares `core`, which takes a few minutes. After that each program takes 5 to 70 seconds.

`sharing` is a whole program, so the compiler can also prove its executable. That includes the proofs of the other seven programs, which `sharing` uses, and of `core`. The first time it took us about a quarter of an hour, and after that a few minutes.

```sh
./prove.sh sharing "$COMPILER" "$CLONE" "$OUT" --verdict
```

The proved executable is `$OUT/sharing.verdict`. The script runs it and expects that it ends with 0.

## Plant mistakes

```sh
JOBS=3 THREADS=2 ./mistakes.py "$COMPILER" "$CLONE" "$OUT"
```

This proves each program as it is, then with each harmless change, and then with each mistake. It prints a line for each of them, which begins with `ok` or `FAILED`. A mistake is `ok` if the proof fails at the function that has the mistake. [`planted.py`](planted.py) lists all of them. With three proofs at once it took us about 20 minutes.

## Compare an agent with the programs

First build the tool that gives the programs' answers.

```sh
compare/build.sh "$COMPILER" "$CLONE/rattle/build/stage2" "$OUT-answer"
```

The tool reads one case from each line, and prints what the program says to it. A text is an `x` and then its bytes in hexadecimal digits, so `x48656c6c6f` is `Hello`. In these two cases a company reads `Hello`, which is version 1 and has 3600 as its `useBy`. Then it looks at its clock.

```console
$ printf 'holding read active x48656c6c6f 1 3600 0 clock 3599\n' | "$OUT-answer/answer"
holds x48656c6c6f 1 3600 received 1
$ printf 'holding read active x48656c6c6f 1 3600 0 clock 3600\n' | "$OUT-answer/answer"
ranOut received 1
```

At 3600 the text has run out. The company still knows that the highest version it received is 1.

### Your own agent

Do something with your agent, write it down as a case, and compare the program's answer with what your agent did. For a company agent, write cases for `holding`, `connecting` and `asks`. For a personal agent, write cases for `reading`, `keeping` and `changing`. `line` and `time` fit both. [The source of the tool](compare/src/main.rt) says how to write each kind of case, and what the answers mean.

An agent may hold back a text that the rules allow. So for `changing` only one difference can break a rule: your agent let a text take effect, and the program says `no`.

### The code in this repository

These scripts write the cases for the code in this repository. We ran them on commit `eea6b42`. Later we ran those that use the Python SDK again with version `0.1.0a3`, and the one for `changing` on commit `35e3d38`. They reach into that code, so a later commit can need a change in them. They need Rust and Node.js 25 or newer, and `times.py` needs [uv](https://docs.astral.sh/uv/).

`CHECKOUT` is a clean clone of this repository. Run `cargo fetch` in it first. `WORK` is a new folder outside that clone, a different one for each row.

| What is compared | Write the cases | Compare the answers |
| --- | --- | --- |
| Every place that checks a line | `python3 compare/lines.py cases CHECKOUT WORK` | `python3 compare/lines.py compare WORK` |
| Every place that reads or writes a time | `uv run --no-project --script compare/times.py cases CHECKOUT WORK` | `uv run --no-project --script compare/times.py compare WORK` |
| What the reference company agent makes of a reply, for `holding` | `python3 compare/agents.py holding CHECKOUT WORK` | `python3 compare/agents.py compare WORK` |
| The personal agent, for `reading` and `keeping` | `python3 compare/agents.py reading CHECKOUT WORK` | `python3 compare/agents.py compare WORK` |
| The texts that the personal agent writes by itself, for `changing` | `python3 compare/agents.py changing CHECKOUT WORK` | `python3 compare/agents.py compare WORK` |
| Both SDKs, for `connecting` | `python3 compare/companies.py cases CHECKOUT WORK` | `python3 compare/companies.py compare WORK` |

Between the two commands, let the tool answer the cases:

```sh
"$OUT-answer/answer" < WORK/cases > WORK/answers
```

The tool needs Linux. Both commands of the table also run on a Mac, if you copy `WORK/cases` to the Linux machine and `WORK/answers` back.

The last command prints how many cases there are and how many of them have another answer. If there is one, it ends with 1. For `changing` it also prints what is known about the differences.
