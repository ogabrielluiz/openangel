# /// script
# requires-python = ">=3.10"
# dependencies = ["jsonschema"]
# ///
"""Check the JSON Schemas in schema/ and the recorded bodies in examples/*/wire/.

Reads only. Exits 1 when a schema is invalid, a body fails its schema, or a
JSON body has no matching schema.
"""

import json
from pathlib import Path
import re
import sys

from jsonschema import Draft202012Validator
from referencing import Registry, Resource
from referencing.jsonschema import DRAFT202012

ROOT = Path(__file__).resolve().parents[1]
SCHEMA_DIR = ROOT / "schema"
WIRE_GLOB = "examples/lunch-paragraph/wire/*.json"

TOKEN = "/openangel/token"
PERMISSIONS = "/openangel/permissions"
PERMISSION = re.compile(r"^/openangel/permissions/[^/?#]+$")

TIME = re.compile(r"^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2}):(\d{2})(?:\.(\d{1,3}))?Z$")


def load_schemas():
    schemas = {}
    for path in sorted(SCHEMA_DIR.glob("*.schema.json")):
        schemas[path.name] = json.loads(path.read_text(encoding="utf-8"))
    return schemas


def build_registry(schemas):
    registry = Registry()
    for name, schema in schemas.items():
        registry = registry.with_resource(
            name, Resource.from_contents(schema, default_specification=DRAFT202012)
        )
    return registry


def request_schema(request):
    """Schema name for a recorded request body, or None."""
    path = request["path"].split("?", 1)[0]
    if request["method"] == "POST" and path == PERMISSIONS:
        return "permission-request.schema.json"
    return None


def response_schema(request, response):
    """Schema name for a recorded response body, or None."""
    method = request["method"]
    path = request["path"].split("?", 1)[0]
    status = response["status"]
    if path == TOKEN and method == "POST":
        return "token-response.schema.json" if status == 200 else "token-error.schema.json"
    if path == PERMISSIONS and method == "POST":
        return "permission-created.schema.json" if status == 201 else "problem-details.schema.json"
    if PERMISSION.match(path) and method == "GET":
        return "permission-read.schema.json" if status == 200 else "problem-details.schema.json"
    return None


def calendar_time(value):
    """Parse a time the pattern accepts. Return None when no calendar has it."""
    from datetime import datetime, timezone

    m = TIME.match(value)
    if m is None:
        return None
    year, month, day, hour, minute, second = (int(g) for g in m.groups()[:6])
    fraction = int((m.group(7) or "0").ljust(3, "0"))
    if year == 0:
        return None  # datetime has no year 0; the specification names no year 0000 either way, so it is refused here
    try:
        base = datetime(year, month, day, hour, minute, second, tzinfo=timezone.utc)
    except ValueError:
        return None
    return (base - datetime(1970, 1, 1, tzinfo=timezone.utc)).total_seconds() + fraction / 1000


def time_strings(body):
    """Every string of a read or create body that must be a time."""
    if not isinstance(body, dict):
        return
    for key in ("decideBy", "askBy"):
        if isinstance(body.get(key), str):
            yield f"$.{key}", body[key]
    answer = body.get("answer")
    if isinstance(answer, dict) and isinstance(answer.get("useBy"), str):
        yield "$.answer.useBy", answer["useBy"]


def semantic_problems(schema_name, body):
    """Rules of the specification that a JSON Schema cannot state."""
    if schema_name not in ("permission-read.schema.json", "permission-created.schema.json"):
        return
    for where, value in time_strings(body):
        if calendar_time(value) is None:
            yield f"{where}: not a date that exists (section 6)"
    if schema_name == "permission-read.schema.json":
        answer = body.get("answer")
        ask_by = body.get("askBy")
        if isinstance(answer, dict) and isinstance(ask_by, str):
            use_by, limit = calendar_time(answer["useBy"]), calendar_time(ask_by)
            if use_by is not None and limit is not None and use_by > limit:
                yield "$.answer.useBy: later than askBy (section 3, 'A 200 has one shape')"


# Default_Ignorable_Code_Point, Unicode 16. The schema pattern holds the first list only.
DI_BMP = [
    (0x00AD, 0x00AD), (0x034F, 0x034F), (0x061C, 0x061C), (0x115F, 0x1160), (0x17B4, 0x17B5),
    (0x180B, 0x180F), (0x200B, 0x200F), (0x202A, 0x202E), (0x2060, 0x206F), (0x3164, 0x3164),
    (0xFE00, 0xFE0F), (0xFEFF, 0xFEFF), (0xFFA0, 0xFFA0), (0xFFF0, 0xFFF8),
]
DI_ASTRAL = [(0x1BCA0, 0x1BCA3), (0x1D173, 0x1D17A), (0xE0000, 0xE0FFF)]


def check_default_ignorable(schemas):
    """The BMP pattern must catch every BMP member of the set and nothing else.
    The astral members are left out of the pattern on purpose; the pattern must not catch them
    and the description of visibleLine must name them."""
    visible = schemas["common.schema.json"]["$defs"]["visibleLine"]
    pattern = visible["allOf"][1]["not"]["pattern"]
    if re.search(r"\\U[0-9A-Fa-f]", pattern) or "\\u{" in pattern:
        yield "visibleLine pattern: holds a \\U or \\u{} escape, which ECMA 262 without the u flag does not read"
    regex = re.compile(pattern)
    wanted = {cp for lo, hi in DI_BMP for cp in range(lo, hi + 1)}
    for cp in range(0x10000):
        if 0xD800 <= cp <= 0xDFFF:
            continue
        if bool(regex.search(chr(cp))) != (cp in wanted):
            yield f"visibleLine pattern: U+{cp:04X} is {'caught' if cp not in wanted else 'missed'} against the Unicode 16 list"
            return
    text = visible["description"]
    for lo, hi in DI_ASTRAL:
        if f"U+{lo:04X}" not in text:
            yield f"visibleLine description: does not name the left-out range starting U+{lo:04X}"
    for lo, hi in DI_ASTRAL:
        for cp in (lo, hi):
            if regex.search(chr(cp)):
                yield f"visibleLine pattern: catches U+{cp:04X}, which the description says it leaves out"


def json_path(error):
    out = "$"
    for part in error.absolute_path:
        out += f"[{part}]" if isinstance(part, int) else f".{part}"
    return out


NEGATIVE = [
    ("permission-request.schema.json", "member missing", {"question": "q", "purpose": "p", "account": "a", "lastsSeconds": 60}),
    ("permission-request.schema.json", "lastsSeconds is 0", {"question": "q", "purpose": "p", "account": "a", "lastsSeconds": 0, "stopWithinSeconds": 1}),
    ("permission-request.schema.json", "lastsSeconds above 30 days", {"question": "q", "purpose": "p", "account": "a", "lastsSeconds": 2592001, "stopWithinSeconds": 1}),
    ("permission-request.schema.json", "question has a line break", {"question": "a\nb", "purpose": "p", "account": "a", "lastsSeconds": 1, "stopWithinSeconds": 1}),
    ("permission-request.schema.json", "question is only white space", {"question": " 　", "purpose": "p", "account": "a", "lastsSeconds": 1, "stopWithinSeconds": 1}),
    ("permission-request.schema.json", "purpose has a zero width space", {"question": "q", "purpose": "p​q", "account": "a", "lastsSeconds": 1, "stopWithinSeconds": 1}),
    ("permission-request.schema.json", "account has a direction mark", {"question": "q", "purpose": "p", "account": "a‮b", "lastsSeconds": 1, "stopWithinSeconds": 1}),
    ("permission-request.schema.json", "account over 200 code points", {"question": "q", "purpose": "p", "account": "a" * 201, "lastsSeconds": 1, "stopWithinSeconds": 1}),
    ("permission-created.schema.json", "bad handle", {"request": "r 1", "decideBy": "2026-12-01T12:15:00Z"}),
    ("permission-created.schema.json", "offset time", {"request": "r_1", "decideBy": "2026-12-01T12:15:00+00:00"}),
    ("permission-read.schema.json", "askBy missing", {"status": "active", "question": "q", "purpose": "p", "answer": None}),
    ("permission-read.schema.json", "unknown status", {"status": "paused", "question": "q", "purpose": "p", "askBy": None, "answer": None}),
    ("permission-read.schema.json", "revoked with an answer", {"status": "revoked", "question": "q", "purpose": "p", "askBy": None, "answer": {"text": "t", "version": 1, "useBy": "2026-12-01T12:15:00Z"}}),
    ("permission-read.schema.json", "version 0", {"status": "active", "question": "q", "purpose": "p", "askBy": None, "answer": {"text": "t", "version": 0, "useBy": "2026-12-01T12:15:00Z"}}),
    ("permission-read.schema.json", "text over 1000 code points", {"status": "active", "question": "q", "purpose": "p", "askBy": None, "answer": {"text": "t" * 1001, "version": 1, "useBy": "2026-12-01T12:15:00Z"}}),
    ("permission-read.schema.json", "lowercase z in useBy", {"status": "active", "question": "q", "purpose": "p", "askBy": None, "answer": {"text": "t", "version": 1, "useBy": "2026-12-01T12:15:00z"}}),
    ("token-response.schema.json", "no expires_in", {"access_token": "t", "token_type": "Bearer"}),
    ("token-error.schema.json", "no error", {"error_description": "x"}),
    ("permission-read.schema.json", "trailing line feed after useBy", {"status": "active", "question": "q", "purpose": "p", "askBy": None, "answer": {"text": "t", "version": 1, "useBy": "2026-12-01T12:15:00Z\n"}}),
    ("permission-created.schema.json", "handle with a trailing line feed", {"request": "r_1\n", "decideBy": "2026-12-01T12:15:00Z"}),
    ("permission-created.schema.json", "time with a trailing line feed", {"request": "r_1", "decideBy": "2026-12-01T12:15:00Z\n"}),
    ("permission-created.schema.json", "four fraction digits", {"request": "r_1", "decideBy": "2026-12-01T12:15:00.1234Z"}),
    ("permission-created.schema.json", "seconds 60", {"request": "r_1", "decideBy": "2026-12-01T12:15:60Z"}),
    ("permission-created.schema.json", "handle over 128", {"request": "r" * 129, "decideBy": "2026-12-01T12:15:00Z"}),
    ("permission-request.schema.json", "question has a soft hyphen", {"question": "a\u00adb", "purpose": "p", "account": "a", "lastsSeconds": 1, "stopWithinSeconds": 1}),
    ("permission-request.schema.json", "question has a variation selector", {"question": "a\ufe0fb", "purpose": "p", "account": "a", "lastsSeconds": 1, "stopWithinSeconds": 1}),
    ("permission-request.schema.json", "question over 500 code points", {"question": "q" * 501, "purpose": "p", "account": "a", "lastsSeconds": 1, "stopWithinSeconds": 1}),
    ("permission-request.schema.json", "purpose over 500 code points", {"question": "q", "purpose": "p" * 501, "account": "a", "lastsSeconds": 1, "stopWithinSeconds": 1}),
    ("permission-request.schema.json", "stopWithinSeconds is 0", {"question": "q", "purpose": "p", "account": "a", "lastsSeconds": 1, "stopWithinSeconds": 0}),
    ("permission-request.schema.json", "lastsSeconds is a string", {"question": "q", "purpose": "p", "account": "a", "lastsSeconds": "60", "stopWithinSeconds": 1}),
    ("permission-request.schema.json", "question has a tab", {"question": "a\tb", "purpose": "p", "account": "a", "lastsSeconds": 1, "stopWithinSeconds": 1}),
    ("permission-request.schema.json", "question has U+2028", {"question": "a\u2028b", "purpose": "p", "account": "a", "lastsSeconds": 1, "stopWithinSeconds": 1}),
    ("permission-read.schema.json", "askBy is a number", {"status": "active", "question": "q", "purpose": "p", "askBy": 5, "answer": None}),
    ("permission-read.schema.json", "answer member missing", {"status": "active", "question": "q", "purpose": "p", "askBy": None}),
    ("permission-read.schema.json", "answer without useBy", {"status": "active", "question": "q", "purpose": "p", "askBy": None, "answer": {"text": "t", "version": 1}}),
    ("permission-read.schema.json", "answer text with a line break", {"status": "active", "question": "q", "purpose": "p", "askBy": None, "answer": {"text": "a\nb", "version": 1, "useBy": "2026-12-01T12:15:00Z"}}),
    ("token-response.schema.json", "token_type not Bearer", {"access_token": "t", "token_type": "Basic", "expires_in": 1}),
    ("token-response.schema.json", "token_type with a trailing line feed", {"access_token": "t", "token_type": "Bearer\n", "expires_in": 1}),
    ("token-response.schema.json", "expires_in a string", {"access_token": "t", "token_type": "Bearer", "expires_in": "3600"}),
    ("token-error.schema.json", "error is empty", {"error": ""}),
    ("problem-details.schema.json", "status is a string", {"status": "404"}),
    ("problem-details.schema.json", "body is an array", []),
]

# Bodies the schemas accept on purpose, where the specification does not forbid them.
POSITIVE = [
    ("permission-read.schema.json", "digits and capitals in a text", {"status": "active", "question": "q", "purpose": "p", "askBy": None, "answer": {"text": "I like Thai curries 2026", "version": 1, "useBy": "2026-12-01T12:15:00Z"}}),
    ("permission-read.schema.json", "expired with an answer (specification silent)", {"status": "expired", "question": "q", "purpose": "p", "askBy": None, "answer": {"text": "t", "version": 1, "useBy": "2026-12-01T12:15:00Z"}}),
    ("permission-read.schema.json", "expired with askBy null (specification silent)", {"status": "expired", "question": "q", "purpose": "p", "askBy": None, "answer": None}),
    ("permission-read.schema.json", "revoked with askBy a time (specification silent)", {"status": "revoked", "question": "q", "purpose": "p", "askBy": "2026-12-01T12:15:00Z", "answer": None}),
    ("token-response.schema.json", "token_type bearer in lower case", {"access_token": "t", "token_type": "bearer", "expires_in": 1}),
    ("problem-details.schema.json", "empty problem detail", {}),
    ("permission-request.schema.json", "period of 1 second (floor binds deployments)", {"question": "q", "purpose": "p", "account": "a", "lastsSeconds": 1, "stopWithinSeconds": 1}),
]

# Bodies that pass the schemas but name no date, which only the script catches.
CALENDAR = [
    ("year 0000", "0000-01-01T00:00:00Z"),
    ("30 February", "2026-02-30T12:00:00Z"),
    ("31 April", "2026-04-31T12:00:00Z"),
    ("29 February in a common year", "2027-02-29T12:00:00Z"),
]


def main():
    failures = 0
    schemas = load_schemas()
    if not schemas:
        print("no schemas found in schema/")
        return 1
    registry = build_registry(schemas)
    validators = {}
    for name, schema in schemas.items():
        try:
            Draft202012Validator.check_schema(schema)
        except Exception as error:
            print(f"FAIL schema/{name}: not a valid schema: {error}")
            failures += 1
            continue
        if not schema.get("$comment", "").startswith("Informative."):
            print(f"FAIL schema/{name}: $comment: missing the informative statement")
            failures += 1
        validators[name] = Draft202012Validator(schema, registry=registry)
    print(f"checked {len(schemas)} schemas")

    checked = 0
    skipped = 0
    for path in sorted(ROOT.glob(WIRE_GLOB)):
        rel = path.relative_to(ROOT)
        record = json.loads(path.read_text(encoding="utf-8"))
        request, response = record["request"], record["response"]
        for side, name, body in (
            ("request", request_schema(request), request.get("body")),
            ("response", response_schema(request, response), response.get("body")),
        ):
            if body is None or isinstance(body, str):
                skipped += 1
                continue
            if name is None:
                print(f"FAIL {rel}: {side}.body: no schema matches {request['method']} {request['path']} {response['status']}")
                failures += 1
                continue
            if name not in validators:
                failures += 1
                continue
            checked += 1
            errors = sorted(validators[name].iter_errors(body), key=lambda e: list(map(str, e.absolute_path)))
            for error in errors:
                print(f"FAIL {rel}: {side}.body{json_path(error)[1:]}: {error.message} (schema/{name})")
                failures += 1
            if not errors:
                for problem in semantic_problems(name, body):
                    print(f"FAIL {rel}: {side}.body{problem}")
                    failures += 1
    print(f"checked {checked} JSON bodies, skipped {skipped} (no body, or a form body)")

    for name, label, body in NEGATIVE:
        if name in validators and validators[name].is_valid(body):
            print(f"FAIL schema/{name}: accepts a body it should refuse: {label}")
            failures += 1
    print(f"checked {len(NEGATIVE)} bodies the schemas must refuse")

    for name, label, body in POSITIVE:
        if name in validators and not validators[name].is_valid(body):
            print(f"FAIL schema/{name}: refuses a body the specification allows: {label}")
            failures += 1
    print(f"checked {len(POSITIVE)} bodies the schemas must accept")

    for label, value in CALENDAR:
        body = {"request": "r_1", "decideBy": value}
        if "permission-created.schema.json" in validators and not validators["permission-created.schema.json"].is_valid(body):
            print(f"FAIL calendar case {label}: the pattern was expected to accept {value}")
            failures += 1
        if not list(semantic_problems("permission-created.schema.json", body)):
            print(f"FAIL scripts: accepts a time no calendar has: {label}")
            failures += 1
    print(f"checked {len(CALENDAR)} times no calendar has")

    if "common.schema.json" in schemas:
        for problem in check_default_ignorable(schemas):
            print(f"FAIL {problem}")
            failures += 1

    if failures:
        print(f"{failures} failure(s)")
        return 1
    print("ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
