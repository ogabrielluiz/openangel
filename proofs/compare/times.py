# /// script
# requires-python = ">=3.10"
# dependencies = ["jsonschema"]
# ///
"""Compares the places in the public code that read or write a time with the proved program `time`.

    uv run --no-project --script compare/times.py cases CHECKOUT WORK
                                      writes the cases, and what the public code makes of each. CHECKOUT is a clean clone of
                                      the repository, and WORK is a new folder
    uv run --no-project --script compare/times.py compare WORK
                                      compares that with WORK/answers, which is what `answer` printed for WORK/cases

The texts are a time on each day of the first 400 years and of the years 1970 to 2199, each month from 00 to 99 with each day
from 00 to 99 in eight years, each hour with each minute and each second in the same way, the end of a day, all forms of what
stands after the seconds, and texts in which one or two characters are wrong. The public writers write 200,000 times, and the
program has to read each of them as the time that it was written for.
"""
import importlib.util, random, sys
from pathlib import Path

import public

# The program counts from the start of year 0, and the public code from the start of 1970.
START_OF_1970 = 62_167_219_200_000
END_OF_9999 = 253_402_300_800_000

READERS = ["conformance", "typescript", "python"]
WRITERS = ["agent", "typescript"]

CONFORMANCE = r"""
        let said: String = texts.iter().map(|text| match super::utc_time(text) {
            Ok(time) => format!("{}\n", time.timestamp_millis()),
            Err(_) => "none\n".into(),
        }).collect();
        std::fs::write(work.join("read-conformance"), said).unwrap();
"""
AGENT = r"""
        let _ = texts;
        let numbers = std::fs::read_to_string(work.join("numbers")).unwrap();
        let wrote: String = numbers.lines().map(|number| {
            let time: super::Timestamp = DateTime::from_timestamp_millis(number.parse().unwrap()).unwrap();
            format!("{}\n", serde_json::to_value(time).unwrap().as_str().unwrap())
        }).collect();
        std::fs::write(work.join("wrote-agent"), wrote).unwrap();
"""
TYPESCRIPT = r"""
const { parseInstant, formatInstant } = await import(library + 'core/time.ts');
write('read-typescript', texts().map(text => parseInstant(text) ?? 'none'));
const numbers = readFileSync(work + '/numbers', 'utf8').split('\n').slice(0, -1);
write('wrote-typescript', numbers.map(number => formatInstant(Number(number))));
"""


def texts(rng):
    def clock():
        return f"{rng.randrange(24):02}:{rng.randrange(60):02}:{rng.randrange(60):02}" + rng.choice(["", ".5", ".25", ".007"])
    days = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    times = []
    for year in (*range(400), *range(1970, 2200), *range(400, 1970, 7), *range(2200, 10000, 7)):
        leap = year % 4 == 0 and (year % 100 != 0 or year % 400 == 0)
        every_day = year < 400 or 1970 <= year < 2200
        for month in range(1, 13):
            last = days[month - 1] + (month == 2 and leap)
            for day in range(1, last + 1) if every_day else (1, last):
                times.append(f"{year:04}-{month:02}-{day:02}T{clock()}Z")
    yield from times
    for year in (0, 1900, 1999, 2000, 2024, 2026, 2100, 9999):
        for month in range(100):
            for day in range(100):
                yield f"{year:04}-{month:02}-{day:02}T{clock()}Z"
    for one in range(100):
        for other in range(100):
            yield f"2026-12-02T{one:02}:{other:02}:05Z"
            yield f"2026-12-02T{one:02}:59:{other:02}.250Z"
    for day in ["2024-02-28", "2026-12-02", "2026-12-31", "9999-12-31"]:
        for end in ["23:59:59.999", "23:59:60", "23:60:00", "24:00:00", "24:00:00.0", "24:00:00.001", "24:00:01"]:
            yield f"{day}T{end}Z"
    for rest in ["", "Z", ".Z", "z", "+00:00", "-00:00", "+01:00", "ZZ", " Z", "Z ", "Z\n"]:
        yield "2026-12-02T12:00:05" + rest
    for rest in [",5Z", ".5", ".5z", ".-1Z", ".1e1Z", ".٣Z"]:
        yield "2026-12-02T12:00:05" + rest
    for digits in range(1, 8):
        for _ in range(300):
            yield f"2026-12-02T12:00:05.{rng.randrange(10 ** digits):0{digits}}Z"
    wrong = "0123456789-:.TZtz +,/ \t\n\r\0eE_x²٣３é\u2212\u00a0"
    for _ in range(200_000):
        text = list(rng.choice(times))
        for _ in range(rng.choice([1, 1, 2])):
            at = rng.randrange(len(text))
            text[at:at + rng.randrange(2)] = rng.choice(wrong) * rng.randrange(1, 3) if rng.random() < 0.9 else ""
            if not text:
                break
        yield "".join(text)


def cases(checkout, work):
    about = public.commit(checkout)
    work.mkdir(parents=True)
    rng = random.Random(28)
    all_texts = list(texts(rng))
    public.write_texts(work, all_texts)
    numbers = [-START_OF_1970, -START_OF_1970 + 1, -1, 0, 1, END_OF_9999 - 1000, END_OF_9999 - 1]
    numbers += [rng.randrange(-START_OF_1970, END_OF_9999) // unit * unit for unit in (1, 1000) for _ in range(100_000)]
    (work / "numbers").write_text("".join(f"{number}\n" for number in numbers))
    public.copy(checkout, work, {
        "conformance/src/lib.rs": public.rust(CONFORMANCE),
        "implementations/personal-agent/src/domain/mod.rs": public.rust("        use chrono::DateTime;\n" + AGENT),
    })
    public.run(work, TYPESCRIPT, {"openangel-conformance": ["--lib"], "openangel-agent": ["--lib"]})

    _, wire = public.python_library(work)
    python = (wire.instant(text) for text in all_texts)
    (work / "read-python").write_text("".join("none\n" if time is None else f"{round(time * 1000)}\n" for time in python))
    schemas = importlib.util.spec_from_file_location("check_schemas", work / "copy/scripts/check-schemas.py")
    schemas.loader.exec_module(check := importlib.util.module_from_spec(schemas))
    schema = (check.calendar_time(text) for text in all_texts)
    (work / "read-schemas").write_text("".join("none\n" if time is None else "a time\n" for time in schema))

    with open(work / "cases", "w") as out:
        out.writelines(f"time x{text.encode().hex()}\n" for text in all_texts)
        for writer in WRITERS:
            out.writelines(f"time x{line.encode().hex()}\n" for line in (work / f"wrote-{writer}").read_text().splitlines())
    (work / "about").write_text(about)
    print(len(all_texts), "texts, and", len(numbers), "times for each writer")


def compare(work):
    all_texts = [text.decode() for text in (work / "texts").read_bytes().split(b"\xff")]
    numbers = (work / "numbers").read_text().split()
    proved = (work / "answers").read_text().split("\n")[:-1]
    assert len(proved) == len(all_texts) + len(WRITERS) * len(numbers), len(proved)
    proved = ["none" if one == "none" else str(int(one) - START_OF_1970) for one in proved]
    print((work / "about").read_text(), end="")
    print(sum(one != "none" for one in proved[:len(all_texts)]), "of the texts are times")

    different = 0

    def report(name, shown, expected, said):
        nonlocal different
        assert len(said) == len(expected), (name, len(said))
        wrong = [f"{text!r}: {theirs}, and the program says {ours}"
                 for text, ours, theirs in zip(shown, expected, said) if ours != theirs]
        different += len(wrong)
        print(f"{name}: {len(wrong)} of {len(said)} differ" + "".join(f"\n  {one}" for one in wrong[:5]))

    of_texts = proved[:len(all_texts)]
    for reader in READERS:
        report(f"{reader} reads", all_texts, of_texts, (work / f"read-{reader}").read_text().splitlines())
    a_time = ["none" if one == "none" else "a time" for one in of_texts]
    report("the check of the schemas reads", all_texts, a_time, (work / "read-schemas").read_text().splitlines())
    for at, writer in enumerate(WRITERS):
        wrote = (work / f"wrote-{writer}").read_text().splitlines()
        first = len(all_texts) + at * len(numbers)
        report(f"{writer} writes", wrote, proved[first:first + len(numbers)], numbers)
    return different != 0


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["cases", checkout, work]:
            cases(Path(checkout).resolve(), Path(work).resolve())
        case ["compare", work]:
            sys.exit(compare(Path(work).resolve()))
        case _:
            sys.exit(__doc__)
