"""Compares the places in the public code that decide what one line of text is with the proved program `line`.

    python3 compare/lines.py cases CHECKOUT WORK
                                      writes the cases, and what the public code says to each. CHECKOUT is a clean clone of
                                      the repository, and WORK is a new folder
    python3 compare/lines.py compare WORK
                                      compares that with WORK/answers, which is what `answer` printed for WORK/cases

The texts are each of the 1,112,064 characters of Unicode, alone and between two letters, and random texts around each limit.
Every text is tried with every limit of section 3.
"""
import ast, json, random, re, sys
from pathlib import Path

import public

LIMITS = [200, 500, 1000]       # an account, a question or a purpose, and an answer

# What the public code says goes into a file for each of these, with its limit, and with whether it also refuses a character
# that a screen can leave out (Default_Ignorable_Code_Point), which is no part of a line.
PLACES = {
    "reference-answer": (1000, False),
    "agent-account": (200, False),              # it looks for such a character in a request apart from this
    "agent-question": (500, False),
    "agent-purpose": (500, False),
    "agent-answer": (1000, True),
    "typescript-account": (200, True),
    "typescript-question": (500, True),
    "typescript-answer": (1000, False),
    "python-account": (200, True),
    "python-question": (500, True),
    "python-answer": (1000, False),
    "schema-in-javascript": (1000, False),
    "schema-in-python": (1000, False),
}

REFERENCE = r"""
        let said: String = texts.iter().map(|text| {
            let body = serde_json::json!({"status": "active", "question": "q", "purpose": "p", "askBy": null,
                "answer": {"text": text, "version": 1, "useBy": "2026-12-27T12:00:00Z"}});
            let reply = super::decode(super::Rules::default(), reqwest::StatusCode::OK, Some(body), false);
            if reply.is_some() { "yes\n" } else { "no\n" }
        }).collect();
        std::fs::write(work.join("reference-answer"), said).unwrap();
"""
AGENT = r"""
        let places: [(&str, fn(String) -> bool); 4] = [
            ("agent-account", |text| super::Account::parse(text).is_some()),
            ("agent-question", |text| super::Question::parse(text).is_some()),
            ("agent-purpose", |text| super::Purpose::parse(text).is_some()),
            ("agent-answer", |text| super::AnswerText::parse(text).is_some()),
        ];
        for (place, says) in places {
            let said: String = texts.iter().map(|text| if says(text.to_string()) { "yes\n" } else { "no\n" }).collect();
            std::fs::write(work.join(place), said).unwrap();
        }
"""
TYPESCRIPT = "\nexport { checkInput };\n"
SCRIPT = r"""
const { isLine } = await import(library + 'core/parse.ts');
const { checkInput, OpenAngelError } = await import(library + 'index.ts');
function passes(text, limit) {
	try {
		checkInput(text, limit);
		return true;
	} catch (error) {
		if (error instanceof OpenAngelError) return false;
		throw error;
	}
}
const patterns = JSON.parse(process.env.PATTERNS).map(([pattern, wanted]) => [new RegExp(pattern, 'u'), wanted]);
const places = {
	'typescript-account': text => passes(text, 200),
	'typescript-question': text => passes(text, 500),
	'typescript-answer': text => isLine(text, 1000),
	'schema-in-javascript': text =>
		patterns.every(([pattern, wanted]) => pattern.test(text) === wanted) && [...text].length <= 1000,
};
const all = texts();
for (const [place, says] of Object.entries(places)) write(place, all.map(text => says(text) ? 'yes' : 'no'));
"""


def texts():
    for code in range(0x110000):
        if not 0xD800 <= code <= 0xDFFF:
            yield chr(code)
            yield "a" + chr(code) + "a"
    rng = random.Random(27)
    white = "\t \x85\xa0\u1680\u2003\u2028\u202f\u205f\u3000"
    for _ in range(40000):
        length = rng.randrange(0, 7)
        yield "".join(rng.choice(["a", "é", "語", "🍲", rng.choice(white), chr(rng.randrange(0x3100))]) for _ in range(length))
    for limit in LIMITS:
        for _ in range(1500):
            text = [rng.choice(["a", "é", "語", "🍲", " "]) for _ in range(limit + rng.choice([-1, 0, 1]))]
            if rng.random() < 0.3:
                text[rng.randrange(len(text))] = rng.choice(["\u202e", "\u2029", "\x7f", "\u3000", "\u200b"])
            yield "".join(text)
            yield rng.choice(white) * rng.choice([limit, limit + 1])


def left_out(checks):
    """A pattern for the characters that a screen can leave out. It comes from the lists in scripts/check-schemas.py, which none
    of the places uses."""
    body = ast.parse(checks.read_text()).body
    values = {ast.unparse(node.targets[0]): node.value for node in body if isinstance(node, ast.Assign)}
    ranges = ast.literal_eval(values["DI_BMP"]) + ast.literal_eval(values["DI_ASTRAL"])
    return re.compile("[" + "".join(f"{chr(first)}-{chr(last)}" for first, last in ranges) + "]")


def schema_patterns(schemas):
    """The rule for a line in the schemas: each pattern in it, and whether a line has to match it or must not. It first looks
    whether each text has that rule and the limit of section 3."""
    common, request, read = (json.loads((schemas / f"{name}.schema.json").read_text())
                             for name in ("common", "permission-request", "permission-read"))
    texts = {**request["properties"], "text": read["$defs"]["answer"]["properties"]["text"]}
    for name, limit in {"account": 200, "question": 500, "purpose": 500, "text": 1000}.items():
        texts[name].pop("description", None)
        if texts[name] != {"allOf": [{"$ref": "common.schema.json#/$defs/visibleLine"}], "maxLength": limit}:
            sys.exit(f"the schemas have another rule for `{name}` than this script knows: {texts[name]}")
    visible = common["$defs"]["visibleLine"]
    visible.pop("description", None)
    if visible != {"allOf": [{"$ref": "#/$defs/line"}, {"not": {"$ref": "#/$defs/defaultIgnorableBmp"}}]}:
        sys.exit(f"the schemas have another rule for a visible line than this script knows: {visible}")
    rule, patterns = common["$defs"]["line"], []
    for clause in rule["allOf"]:
        clause.pop("$comment", None)
        match list(clause.items()):
            case [("pattern", pattern)]:
                patterns.append((pattern, True))
            case [("not", {"pattern": pattern, **more})] if not more:
                patterns.append((pattern, False))
            case _:
                sys.exit(f"the schemas' rule for a line has a clause that this script doesn't know: {clause}")
    rest = {name: value for name, value in rule.items() if name not in ("description", "allOf")}
    if rest != {"type": "string"}:
        sys.exit(f"the schemas' rule for a line has more than this script knows: {rest}")
    return patterns


def cases(checkout, work):
    about = public.commit(checkout)
    work.mkdir(parents=True)
    all_texts = list(texts())
    public.write_texts(work, all_texts)
    with open(work / "cases", "w") as out:
        for limit in LIMITS:
            out.writelines(f"line {limit} x{text.encode().hex()}\n" for text in all_texts)

    public.copy(checkout, work, {
        "conformance/src/bin/reference/validation.rs": public.rust(REFERENCE),
        "implementations/personal-agent/src/domain/mod.rs": public.rust(AGENT),
        "sdks/typescript/src/index.ts": TYPESCRIPT,
    })
    patterns = schema_patterns(work / "copy/schema")
    public.run(work, SCRIPT, {"openangel-conformance": ["--bin", "openangel-reference-recipient"], "openangel-agent": ["--lib"]},
               PATTERNS=json.dumps(patterns))

    _, wire = public.python_library(work)
    for place, says in {
        "python-account": lambda text: wire.line(text, 200, request=True),
        "python-question": lambda text: wire.line(text, 500, request=True),
        "python-answer": lambda text: wire.line(text, 1000),
        "schema-in-python": lambda text:
            all(bool(re.search(pattern, text)) == wanted for pattern, wanted in patterns) and len(text) <= 1000,
    }.items():
        (work / place).write_text("".join("yes\n" if says(text) else "no\n" for text in all_texts))
    (work / "about").write_text(about)
    print(len(all_texts), "texts, with", len(LIMITS), "limits")


def compare(work):
    all_texts = [text.decode() for text in (work / "texts").read_bytes().split(b"\xff")]
    answers, count = (work / "answers").read_text().split(), len(all_texts)
    assert len(answers) == count * len(LIMITS), (len(answers), count)
    proved = {limit: answers[count * at:count * (at + 1)] for at, limit in enumerate(LIMITS)}
    pattern = left_out(work / "copy/scripts/check-schemas.py")
    has_one = [pattern.search(text) is not None for text in all_texts]

    print((work / "about").read_text(), end="")
    different = 0
    for place, (limit, refuses_left_out) in PLACES.items():
        said = (work / place).read_text().split()
        assert len(said) == count, (place, len(said))
        wrong = [
            text for text, is_line, has, theirs in zip(all_texts, proved[limit], has_one, said)
            if theirs != ("no" if refuses_left_out and has else is_line)
        ]
        different += len(wrong)
        print(f"{place}: {len(wrong)} of {count} differ")
        for text in wrong[:5]:
            print(f"  {text[:20]!r}, {len(text)} characters")
    print("lines among them:", {limit: proved[limit].count("yes") for limit in LIMITS})
    return different != 0


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["cases", checkout, work]:
            cases(Path(checkout).resolve(), Path(work).resolve())
        case ["compare", work]:
            sys.exit(compare(Path(work).resolve()))
        case _:
            sys.exit(__doc__)
