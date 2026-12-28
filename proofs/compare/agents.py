"""Compares the proved programs `holding`, `reading`, `keeping` and `changing` with the public agents, on random histories.

    python3 compare/agents.py holding CHECKOUT WORK [HISTORIES]
                                      the company agent's code for what a company remembers
    python3 compare/agents.py reading CHECKOUT WORK [HISTORIES]
                                      the whole personal agent over HTTP. Each read is a case for `reading` and for `keeping`
    python3 compare/agents.py changing CHECKOUT WORK [HISTORIES]
                                      the whole personal agent. Each text that it writes by itself is a case
    python3 compare/agents.py compare WORK
                                      compares that with WORK/answers, which is what `answer` printed for WORK/cases

The first three write WORK/cases, one on each line as `answer` reads them, and WORK/real, what the public code answered.
WORK/about says which commit that was, and what the player did. CHECKOUT is a clean clone of the repository, and WORK is a new
folder.

For `changing`, the public code answers whether the text took effect. An agent may hold back a text that the rules allow. So
of the differences only a `yes` can break a rule, where the program says `no`. `compare` adds what the player knows about the
history of such a text, which need not be the reason.
"""
import collections, itertools, json, random, shutil, subprocess, sys
from pathlib import Path

import public

HERE = Path(__file__).resolve().parent


def crate(which, work, checkout, dependencies):
    """Compiles the program in the folder WHICH, which runs code of the checkout. It goes two folders deep in WORK, because
    the agent's tests make their scratch folders in `../../target`."""
    folder = work / "crates" / which
    (folder / "src").mkdir(parents=True)
    (work / "target").mkdir()
    for file in [*(HERE / which).iterdir(), HERE / "player.rs", HERE / "browser.rs"]:
        (folder / "src" / file.name).write_text(file.read_text().replace("CHECKOUT", str(checkout)))
    package = f'[package]\nname = "real-{which}"\nversion = "0.0.0"\nedition = "2024"\n[workspace]\n[dependencies]\n'
    (folder / "Cargo.toml").write_text(package + dependencies)
    for name in "Cargo.lock", "rust-toolchain.toml":
        shutil.copy(checkout / name, folder)
    # No history cuts the power, so SQLite is built not to wait for the disk.
    env = public.environment(work, LIBSQLITE3_FLAGS="-DSQLITE_NO_SYNC=1")
    subprocess.run(["cargo", "build", "--quiet", "--offline", "--release"], cwd=folder, env=env, check=True)
    return shutil.copy(Path(env["CARGO_TARGET_DIR"]) / "release" / f"real-{which}", work)


# ---- holding: random events, which the real code reads from the same file as `answer`

def histories(count):
    rng = random.Random(27)
    texts = ["x" + text.encode().hex() for text in ("", "a", "b", "ab", "é")]
    kinds, weights = ["active", "clock", "unusable", "lost", "empty", "revoked", "expired"], [60, 20, 10, 4, 6, 2, 2]
    for _ in range(count):
        now, events = 0, []
        for kind in rng.choices(kinds, weights, k=rng.randrange(0, 16)):
            now = max(0, now + rng.choice([-2, 0, 1, 1, 2, 3]))      # a clock may also be set back
            if kind == "clock":
                events.append(f"clock {now}")
            elif kind == "lost":
                events.append(kind)
            elif kind == "active":
                use_by = max(0, now + rng.randrange(-1, 7))
                events.append(f"read active {rng.choice(texts)} {rng.randrange(1, 5)} {use_by} {now}")
            else:
                events.append(f"read {kind} {now}")
        yield " ".join(["holding", *events])


def holding(checkout, work, count):
    program = crate("holding", work, checkout, f"""
openangel-conformance = {{ path = "{checkout}/conformance" }}
chrono = {{ version = "0.4", features = ["serde"] }}
serde = {{ version = "1", features = ["derive"] }}
serde_json = "1"
""")
    with open(work / "cases", "w") as cases:
        cases.writelines(one + "\n" for one in histories(count))
    with open(work / "cases") as cases, open(work / "real", "w") as real:
        subprocess.run([program], stdin=cases, stdout=real, check=True)
    return ""


# ---- the whole personal agent: random steps on it, which reading/main.rs and changing/main.rs take

def play(which, checkout, work, count):
    program = crate(which, work, checkout, f"""
openangel-agent = {{ path = "{checkout}/implementations/personal-agent" }}
axum = "0.8"
base64 = "0.23"
chrono = "0.4"
reqwest = {{ version = "0.13", default-features = false, features = ["json"] }}
rusqlite = {{ version = "0.43", features = ["bundled"] }}
serde = {{ version = "1", features = ["derive"] }}
serde_json = "1"
serde_urlencoded = "0.7"
tempfile = "3"
tokio = {{ version = "1", features = ["macros", "rt-multi-thread", "net", "time", "sync"] }}
url = "2"
""")
    # Several agents at once, each with its own files.
    parts = [work / f"part{at}" for at in range(5)]
    runs = []
    for at, part in enumerate(parts):
        part.mkdir()
        seeds = f"{count * at // len(parts)}..{count * (at + 1) // len(parts)}"
        with open(part / "did", "w") as did, open(part / "log", "w") as log:
            runs.append(subprocess.Popen([program, part / "cases", part / "real", seeds], stdout=did, stderr=log))
    if any([run.wait() for run in runs]):
        sys.exit(f"a player stopped, see {work}/part*/log")
    for name in "cases", "real":
        with open(work / name, "wb") as whole:
            for part in parts:
                whole.write((part / name).read_bytes())
    did = sum((collections.Counter(json.loads((part / "did").read_text())) for part in parts), collections.Counter())
    return f"{count} histories: {dict(sorted(did.items()))}\n"


# ---- the comparison

def tally(answers):
    with open(answers) as lines:
        counts = collections.Counter(line.split(maxsplit=1)[0] for line in lines)
    return f"the public code answered {dict(counts.most_common())}" if counts else sys.exit(f"{answers} has no answer")


def compare(work):
    """Prints how many cases have another answer. In WORK/real, what the player knows about a case stands after a tab. It sorts
    the differences by that, and prints the first five of a sort if nothing is known or a text took effect."""
    cases, different = collections.defaultdict(list), collections.Counter()
    with open(work / "cases") as asked, open(work / "real") as real, open(work / "answers") as answers:
        for case, theirs, ours in itertools.zip_longest(asked, real, answers):
            if None in (case, theirs, ours):
                sys.exit("the files don't have the same number of lines")
            kind = case.split(maxsplit=1)[0]
            cases[kind].append(hash(case))
            theirs, _, known = theirs.rstrip("\n").partition("\t")
            if theirs != ours.rstrip("\n"):
                different[kind, known] += 1
                if (not known or theirs == "yes") and different[kind, known] <= 5:
                    print(f"case:         {case}public code:  {theirs}\nthe program:  {ours}")
    if not cases:
        sys.exit("there are no cases")
    print((work / "about").read_text(), end="")
    for kind, hashes in cases.items():
        reasons = [(times, known) for (of, known), times in different.most_common() if of == kind]
        times = sum(times for times, _ in reasons)
        print(f"{kind}: {len(hashes)} cases, {len(set(hashes))} of them distinct, and {times} have another answer")
        for times, known in reasons:
            print(f"{times:8}  {known or 'for no reason that the player knows'}")
    return bool(different)


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["holding" | "reading" | "changing" as which, checkout, work, *count]:
            checkout, work = Path(checkout).resolve(), Path(work).resolve()
            about = public.commit(checkout)
            work.mkdir(parents=True)
            count = int(count[0]) if count else {"holding": 1_000_000, "reading": 300, "changing": 1500}[which]
            did = holding(checkout, work, count) if which == "holding" else play(which, checkout, work, count)
            (work / "about").write_text(about + did + tally(work / "real") + "\n")
            print((work / "about").read_text(), end="")
        case ["compare", work]:
            sys.exit(compare(Path(work)))
        case _:
            sys.exit(__doc__)
