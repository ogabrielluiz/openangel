# /// script
# requires-python = ">=3.10"
# dependencies = ["jsonschema"]
# ///
"""Check the schemas in schema/ and the recorded exchanges in examples/lunch-paragraph/wire/.

Reads only. Requires all message schemas and at least one recording.
Checks body types, JSON schemas, and the supplementary rules below.
"""

import json
from pathlib import Path
import re
import sys
from urllib.parse import parse_qsl

from jsonschema import Draft202012Validator
from referencing import Registry, Resource
from referencing.jsonschema import DRAFT202012

ROOT = Path(__file__).resolve().parents[1]
SCHEMA_DIR = ROOT / "schema"
WIRE_GLOB = "examples/lunch-paragraph/wire/*.json"

TOKEN = "/openangel/token"
PERMISSIONS = "/openangel/permissions"
PERMISSION = "/openangel/permissions/{id}"
PERMISSION_PATH = re.compile(r"/openangel/permissions/[^/?#]+")

COMMON = "common.schema.json"
TOKEN_RESPONSE = "token-response.schema.json"
TOKEN_ERROR = "token-error.schema.json"
PERMISSION_REQUEST = "permission-request.schema.json"
PERMISSION_CREATED = "permission-created.schema.json"
PERMISSION_READ = "permission-read.schema.json"
PROBLEM_DETAILS = "problem-details.schema.json"

# Request body kind and the only success status and body for each route.
BODY_RULES = {
    ("POST", TOKEN): ("form", 200, TOKEN_RESPONSE),
    ("POST", PERMISSIONS): (PERMISSION_REQUEST, 201, PERMISSION_CREATED),
    ("GET", PERMISSION): (None, 200, PERMISSION_READ),
}
REQUIRED_SCHEMAS = {
    COMMON, TOKEN_RESPONSE, TOKEN_ERROR, PERMISSION_REQUEST, PERMISSION_CREATED, PERMISSION_READ, PROBLEM_DETAILS,
}
MISSING = object()

TIME = re.compile(r"(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2}):(\d{2})(?:\.(\d{1,3}))?Z", re.ASCII)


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


def calendar_time(value):
    """Return comparable UTC calendar fields, including year zero."""
    match = TIME.fullmatch(value)
    if match is None:
        return None
    year, month, day, hour, minute, second = map(int, match.groups()[:6])
    leap_year = year % 4 == 0 and (year % 100 != 0 or year % 400 == 0)
    days = (31, 29 if leap_year else 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31)
    if not (1 <= month <= 12 and 1 <= day <= days[month - 1]):
        return None
    if hour > 23 or minute > 59 or second > 59:
        return None
    fraction = int((match[7] or "").ljust(3, "0"))
    return year, month, day, hour, minute, second, fraction


def semantic_problems(schema_name, body):
    """Check supplementary rules on bodies that passed their schema."""
    if schema_name == PERMISSION_REQUEST:
        for field in ("question", "purpose", "account"):
            yield from astral_problems(f".{field}", body[field], "section 3")
    elif schema_name == PERMISSION_CREATED:
        if calendar_time(body["decideBy"]) is None:
            yield ".decideBy: not a date that exists (section 6)"
    elif schema_name == PERMISSION_READ:
        ask_by = None
        if body["askBy"] is not None:
            ask_by = calendar_time(body["askBy"])
            if ask_by is None:
                yield ".askBy: not a date that exists (section 6)"
        if (answer := body["answer"]) is not None:
            use_by = calendar_time(answer["useBy"])
            if use_by is None:
                yield ".answer.useBy: not a date that exists (section 6)"
            elif ask_by is not None and use_by > ask_by:
                yield ".answer.useBy: later than askBy (section 3)"
            yield from astral_problems(".answer.text", answer["text"], "section 5, rule 4")


# Default_Ignorable_Code_Point, Unicode 16. The schema pattern holds the first list only.
DI_BMP = [
    (0x00AD, 0x00AD), (0x034F, 0x034F), (0x061C, 0x061C), (0x115F, 0x1160), (0x17B4, 0x17B5),
    (0x180B, 0x180F), (0x200B, 0x200F), (0x202A, 0x202E), (0x2060, 0x206F), (0x3164, 0x3164),
    (0xFE00, 0xFE0F), (0xFEFF, 0xFEFF), (0xFFA0, 0xFFA0), (0xFFF0, 0xFFF8),
]
DI_ASTRAL = [(0x1BCA0, 0x1BCA3), (0x1D173, 0x1D17A), (0xE0000, 0xE0FFF)]


def astral_problems(path, text, section):
    for code_point in map(ord, text):
        if any(lo <= code_point <= hi for lo, hi in DI_ASTRAL):
            yield f"{path}: U+{code_point:04X} is Default_Ignorable_Code_Point ({section})"
            return


def check_default_ignorable(schemas):
    """The BMP pattern must catch every BMP member of the set and nothing else.
    The astral members are left out of the pattern on purpose; the pattern must not catch them
    and the description of visibleLine must name them."""
    definitions = schemas[COMMON]["$defs"]
    visible = definitions["visibleLine"]
    bmp_ref = {"$ref": "#/$defs/defaultIgnorableBmp"}
    if not any(part.get("not") == bmp_ref for part in visible.get("allOf", [])):
        yield "visibleLine: missing exclusion of defaultIgnorableBmp"
    pattern = definitions.get("defaultIgnorableBmp", {}).get("pattern")
    if pattern is None:
        yield "defaultIgnorableBmp: missing pattern"
        return
    if re.search(r"\\U[0-9A-Fa-f]", pattern) or "\\u{" in pattern:
        yield "defaultIgnorableBmp: holds a \\U or \\u{} escape, which ECMA 262 without the u flag does not read"
    regex = re.compile(pattern)
    wanted = {cp for lo, hi in DI_BMP for cp in range(lo, hi + 1)}
    for cp in range(0x10000):
        if 0xD800 <= cp <= 0xDFFF:
            continue
        if bool(regex.search(chr(cp))) != (cp in wanted):
            yield f"defaultIgnorableBmp: U+{cp:04X} is {'caught' if cp not in wanted else 'missed'} against the Unicode 16 list"
            return
    text = visible["description"]
    for lo, hi in DI_ASTRAL:
        if f"U+{lo:04X}" not in text:
            yield f"visibleLine description: does not name the left-out range starting U+{lo:04X}"
    for lo, hi in DI_ASTRAL:
        for cp in (lo, hi):
            if regex.search(chr(cp)):
                yield f"defaultIgnorableBmp: catches U+{cp:04X}, which the description says it leaves out"


def json_path(error):
    out = ""
    for part in error.absolute_path:
        out += f"[{part}]" if isinstance(part, int) else f".{part}"
    return out


def exchange_problems(request, response, validators):
    """Yield problems for the two messages in one recorded or synthetic exchange."""
    path, _, query = request["path"].partition("?")
    route = PERMISSION if PERMISSION_PATH.fullmatch(path) else path
    method, status = request["method"], response.get("status")
    rule = BODY_RULES.get((method, route))
    headers = request.get("headers", {})
    if not isinstance(headers, dict):
        yield "request.headers: not an object"
        headers = {}
    if rule is None or type(status) is not int or not (status == rule[1] or 400 <= status < 600):
        yield f"no matching exchange: {method} {request['path']} {status}"
        return
    if route == PERMISSION and status < 500 and status not in (401, 404):
        keys = {key for key, _ in parse_qsl(query, keep_blank_values=True)}
        if not keys.intersection(("request", "received")):
            yield f"response.status: {status} on a read without request or received (section 3)"
    elif route == TOKEN and status != 401:
        body = response.get("body")
        if isinstance(body, dict) and body.get("error") == "invalid_client" and any(
            name.lower() == "authorization" and isinstance(value, str) and re.match(r"Basic +\S", value, re.I)
            for name, value in headers.items()
        ):
            yield f"response.status: {status} for invalid_client with Basic authentication, expected 401 (section 2)"

    request_kind, success_status, response_kind = rule
    if status != success_status:
        if route == TOKEN:
            request_kind = "optional form"
            response_kind = TOKEN_ERROR if status < 500 else "optional object"
        else:
            response_kind = PROBLEM_DETAILS
            if route == PERMISSIONS:
                request_kind = "any JSON"

    for side, kind, message in (
        ("request", request_kind, request),
        ("response", response_kind, response),
    ):
        body = message.get("body", MISSING)
        if kind == "any JSON":
            continue
        if kind is None:
            if body is not MISSING and body is not None:
                yield f"{side}.body: expected no body"
        elif kind in ("form", "optional form"):
            if not (isinstance(body, str) or (kind == "optional form" and body is MISSING)):
                yield f"{side}.body: expected a form string"
        elif kind == "optional object":
            if body is not MISSING and not isinstance(body, dict):
                yield f"{side}.body: expected a JSON object or no body"
        else:
            errors = sorted(validators[kind].iter_errors(body), key=json_path)
            for error in errors:
                detail = "missing body" if body is MISSING else error.message
                yield f"{side}.body{json_path(error)}: {detail} (schema/{kind})"
            if not errors:
                for problem in semantic_problems(kind, body):
                    yield f"{side}.body{problem}"


NEGATIVE = [
    (PERMISSION_REQUEST, "member missing", {"question": "q", "purpose": "p", "account": "a", "lastsSeconds": 60}),
    (PERMISSION_REQUEST, "lastsSeconds is 0", {"question": "q", "purpose": "p", "account": "a", "lastsSeconds": 0, "stopWithinSeconds": 1}),
    (PERMISSION_REQUEST, "lastsSeconds above 30 days", {"question": "q", "purpose": "p", "account": "a", "lastsSeconds": 2592001, "stopWithinSeconds": 1}),
    (PERMISSION_REQUEST, "question has a line break", {"question": "a\nb", "purpose": "p", "account": "a", "lastsSeconds": 1, "stopWithinSeconds": 1}),
    (PERMISSION_REQUEST, "question is only white space", {"question": " 　", "purpose": "p", "account": "a", "lastsSeconds": 1, "stopWithinSeconds": 1}),
    (PERMISSION_REQUEST, "purpose has a zero width space", {"question": "q", "purpose": "p​q", "account": "a", "lastsSeconds": 1, "stopWithinSeconds": 1}),
    (PERMISSION_REQUEST, "account has a direction mark", {"question": "q", "purpose": "p", "account": "a‮b", "lastsSeconds": 1, "stopWithinSeconds": 1}),
    (PERMISSION_REQUEST, "account over 200 code points", {"question": "q", "purpose": "p", "account": "a" * 201, "lastsSeconds": 1, "stopWithinSeconds": 1}),
    (PERMISSION_CREATED, "bad handle", {"request": "r 1", "decideBy": "2026-12-01T12:15:00Z"}),
    (PERMISSION_CREATED, "offset time", {"request": "r_1", "decideBy": "2026-12-01T12:15:00+00:00"}),
    (PERMISSION_READ, "askBy missing", {"status": "active", "question": "q", "purpose": "p", "answer": None}),
    (PERMISSION_READ, "unknown status", {"status": "paused", "question": "q", "purpose": "p", "askBy": None, "answer": None}),
    (PERMISSION_READ, "revoked with an answer", {"status": "revoked", "question": "q", "purpose": "p", "askBy": None, "answer": {"text": "t", "version": 1, "useBy": "2026-12-01T12:15:00Z"}}),
    (PERMISSION_READ, "version 0", {"status": "active", "question": "q", "purpose": "p", "askBy": None, "answer": {"text": "t", "version": 0, "useBy": "2026-12-01T12:15:00Z"}}),
    (PERMISSION_READ, "text over 1000 code points", {"status": "active", "question": "q", "purpose": "p", "askBy": None, "answer": {"text": "t" * 1001, "version": 1, "useBy": "2026-12-01T12:15:00Z"}}),
    (PERMISSION_READ, "lowercase z in useBy", {"status": "active", "question": "q", "purpose": "p", "askBy": None, "answer": {"text": "t", "version": 1, "useBy": "2026-12-01T12:15:00z"}}),
    (TOKEN_RESPONSE, "no expires_in", {"access_token": "t", "token_type": "Bearer"}),
    (TOKEN_ERROR, "no error", {"error_description": "x"}),
    (PERMISSION_READ, "trailing line feed after useBy", {"status": "active", "question": "q", "purpose": "p", "askBy": None, "answer": {"text": "t", "version": 1, "useBy": "2026-12-01T12:15:00Z\n"}}),
    (PERMISSION_CREATED, "handle with a trailing line feed", {"request": "r_1\n", "decideBy": "2026-12-01T12:15:00Z"}),
    (PERMISSION_CREATED, "time with a trailing line feed", {"request": "r_1", "decideBy": "2026-12-01T12:15:00Z\n"}),
    (PERMISSION_CREATED, "four fraction digits", {"request": "r_1", "decideBy": "2026-12-01T12:15:00.1234Z"}),
    (PERMISSION_CREATED, "seconds 60", {"request": "r_1", "decideBy": "2026-12-01T12:15:60Z"}),
    (PERMISSION_CREATED, "handle over 128", {"request": "r" * 129, "decideBy": "2026-12-01T12:15:00Z"}),
    (PERMISSION_REQUEST, "question has a soft hyphen", {"question": "a\u00adb", "purpose": "p", "account": "a", "lastsSeconds": 1, "stopWithinSeconds": 1}),
    (PERMISSION_REQUEST, "question has a variation selector", {"question": "a\ufe0fb", "purpose": "p", "account": "a", "lastsSeconds": 1, "stopWithinSeconds": 1}),
    (PERMISSION_REQUEST, "question over 500 code points", {"question": "q" * 501, "purpose": "p", "account": "a", "lastsSeconds": 1, "stopWithinSeconds": 1}),
    (PERMISSION_REQUEST, "purpose over 500 code points", {"question": "q", "purpose": "p" * 501, "account": "a", "lastsSeconds": 1, "stopWithinSeconds": 1}),
    (PERMISSION_REQUEST, "stopWithinSeconds is 0", {"question": "q", "purpose": "p", "account": "a", "lastsSeconds": 1, "stopWithinSeconds": 0}),
    (PERMISSION_REQUEST, "lastsSeconds is a string", {"question": "q", "purpose": "p", "account": "a", "lastsSeconds": "60", "stopWithinSeconds": 1}),
    (PERMISSION_REQUEST, "question has a tab", {"question": "a\tb", "purpose": "p", "account": "a", "lastsSeconds": 1, "stopWithinSeconds": 1}),
    (PERMISSION_REQUEST, "question has U+2028", {"question": "a\u2028b", "purpose": "p", "account": "a", "lastsSeconds": 1, "stopWithinSeconds": 1}),
    (PERMISSION_READ, "askBy is a number", {"status": "active", "question": "q", "purpose": "p", "askBy": 5, "answer": None}),
    (PERMISSION_READ, "answer member missing", {"status": "active", "question": "q", "purpose": "p", "askBy": None}),
    (PERMISSION_READ, "answer without useBy", {"status": "active", "question": "q", "purpose": "p", "askBy": None, "answer": {"text": "t", "version": 1}}),
    (PERMISSION_READ, "answer text with a line break", {"status": "active", "question": "q", "purpose": "p", "askBy": None, "answer": {"text": "a\nb", "version": 1, "useBy": "2026-12-01T12:15:00Z"}}),
    (TOKEN_RESPONSE, "token_type not Bearer", {"access_token": "t", "token_type": "Basic", "expires_in": 1}),
    (TOKEN_RESPONSE, "token_type with a trailing line feed", {"access_token": "t", "token_type": "Bearer\n", "expires_in": 1}),
    (TOKEN_RESPONSE, "expires_in a string", {"access_token": "t", "token_type": "Bearer", "expires_in": "3600"}),
    (PERMISSION_READ, "expired with askBy null", {"status": "expired", "question": "q", "purpose": "p", "askBy": None, "answer": None}),
    (PERMISSION_READ, "expired with an answer", {"status": "expired", "question": "q", "purpose": "p", "askBy": "2026-12-01T12:15:00Z", "answer": {"text": "t", "version": 1, "useBy": "2026-12-01T12:15:00Z"}}),
    (TOKEN_RESPONSE, "negative expires_in", {"access_token": "t", "token_type": "Bearer", "expires_in": -1}),
    (TOKEN_ERROR, "error is empty", {"error": ""}),
    (TOKEN_ERROR, "error has a quote", {"error": 'invalid"request'}),
    (TOKEN_ERROR, "error has a backslash", {"error": "invalid\\request"}),
    (TOKEN_ERROR, "error has non-ASCII text", {"error": "inválid"}),
    (TOKEN_ERROR, "error has an interior line feed", {"error": "invalid\nrequest"}),
    (TOKEN_ERROR, "error has a trailing line feed", {"error": "invalid_request\n"}),
    (TOKEN_ERROR, "error_description is empty", {"error": "invalid_request", "error_description": ""}),
    (TOKEN_ERROR, "error_description has a trailing line feed", {"error": "invalid_request", "error_description": "Wrong grant\n"}),
    (TOKEN_ERROR, "error_uri has a space", {"error": "invalid_request", "error_uri": "https://example.com/bad grant"}),
    (TOKEN_ERROR, "error_uri has a bare percent", {"error": "invalid_request", "error_uri": "%"}),
    (TOKEN_ERROR, "error_uri has a malformed percent escape", {"error": "invalid_request", "error_uri": "%zz"}),
    (PROBLEM_DETAILS, "status is a string", {"status": "404"}),
    (PROBLEM_DETAILS, "body is an array", []),
]

# Bodies the schemas accept on purpose, where the specification does not forbid them.
POSITIVE = [
    (PERMISSION_READ, "digits and capitals in a text", {"status": "active", "question": "q", "purpose": "p", "askBy": None, "answer": {"text": "I like Thai curries 2026", "version": 1, "useBy": "2026-12-01T12:15:00Z"}}),
    (PERMISSION_READ, "expired with a null answer", {"status": "expired", "question": "q", "purpose": "p", "askBy": "2026-12-01T12:15:00Z", "answer": None}),
    (PERMISSION_READ, "revoked with askBy a time (specification silent)", {"status": "revoked", "question": "q", "purpose": "p", "askBy": "2026-12-01T12:15:00Z", "answer": None}),
    (TOKEN_RESPONSE, "expires_in can be zero", {"access_token": "t", "token_type": "Bearer", "expires_in": 0}),
    (TOKEN_ERROR, "RFC 6749 error detail", {"error": "invalid_request", "error_description": "Wrong grant", "error_uri": "https://example.com/bad-grant"}),
    (TOKEN_ERROR, "error_uri is empty", {"error": "invalid_request", "error_uri": ""}),
    (TOKEN_ERROR, "error_uri has a percent escape", {"error": "invalid_request", "error_uri": "https://example.test/a%20b"}),
    (TOKEN_RESPONSE, "token_type bearer in lower case", {"access_token": "t", "token_type": "bearer", "expires_in": 1}),
    (PROBLEM_DETAILS, "empty problem detail", {}),
    (PERMISSION_REQUEST, "period of 1 second (floor binds deployments)", {"question": "q", "purpose": "p", "account": "a", "lastsSeconds": 1, "stopWithinSeconds": 1}),
]

CALENDAR = [
    ("year 0000", "0000-01-01T00:00:00Z", True),
    ("29 February in year zero", "0000-02-29T00:00:00Z", True),
    ("30 February", "2026-02-30T12:00:00Z", False),
    ("31 April", "2026-04-31T12:00:00Z", False),
    ("29 February in a common year", "2027-02-29T12:00:00Z", False),
    ("29 February in a leap year", "2028-02-29T12:00:00Z", True),
    ("29 February in a century divisible by 400", "2000-02-29T12:00:00Z", True),
    ("29 February in a century not divisible by 400", "2100-02-29T12:00:00Z", False),
]

ASK = {"question": "q", "purpose": "p", "account": "a", "lastsSeconds": 1, "stopWithinSeconds": 1}
CREATED = {"request": "r_1", "decideBy": "2026-12-01T12:15:00Z"}
READ = {
    "status": "active", "question": "q", "purpose": "p", "askBy": None,
    "answer": {"text": "t", "version": 1, "useBy": "2026-12-01T12:15:00Z"},
}
TOKEN_REQUEST = {"method": "POST", "path": TOKEN, "body": "grant_type=client_credentials"}
TOKEN_OK = {"status": 200, "body": {"access_token": "t", "token_type": "Bearer", "expires_in": 1}}
ASK_REQUEST = {"method": "POST", "path": PERMISSIONS, "body": ASK}
ASK_OK = {"status": 201, "body": CREATED}
READ_REQUEST = {"method": "GET", "path": "/openangel/permissions/p_1?request=r_1", "body": None}
READ_OK = {"status": 200, "body": READ}


def with_body(message, body):
    message = message.copy()
    if body is MISSING:
        message.pop("body", None)
    else:
        message["body"] = body
    return message


def json_case_exchange(name, body):
    """Supply a valid counterpart for a case that varies just one JSON body."""
    if name == PERMISSION_REQUEST:
        return with_body(ASK_REQUEST, body), ASK_OK
    request, status = {
        TOKEN_RESPONSE: (TOKEN_REQUEST, 200),
        TOKEN_ERROR: (TOKEN_REQUEST, 400),
        PERMISSION_CREATED: (ASK_REQUEST, 201),
        PERMISSION_READ: (READ_REQUEST, 200),
        PROBLEM_DETAILS: (READ_REQUEST, 404),
    }[name]
    return request, with_body({"status": status}, body)


def self_test_cases():
    for cases, accepted in ((NEGATIVE, False), (POSITIVE, True)):
        for name, label, body in cases:
            yield label, accepted, *json_case_exchange(name, body)
    for label, time, accepted in CALENDAR:
        yield label, accepted, *json_case_exchange(PERMISSION_CREATED, {**CREATED, "decideBy": time})

    for label, body in (("string", "oops"), ("null", None), ("missing", MISSING)):
        for name in (PERMISSION_REQUEST, PERMISSION_CREATED):
            yield f"{name}: {label} body", False, *json_case_exchange(name, body)
    for label, body, accepted in (
        ("string", "oops", False), ("object", {}, False), ("null", None, True), ("missing", MISSING, True),
    ):
        yield f"GET with {label} body", accepted, with_body(READ_REQUEST, body), READ_OK
    for label, body in (("object", {}), ("null", None), ("missing", MISSING)):
        yield f"token request with {label} body", False, with_body(TOKEN_REQUEST, body), TOKEN_OK
    yield "unknown route", False, {**ASK_REQUEST, "path": "/openangel/unknown"}, ASK_OK
    yield "wrong method", False, {**ASK_REQUEST, "method": "GET"}, ASK_OK
    for request, ok, wrong_success in (
        (ASK_REQUEST, ASK_OK, 200), (READ_REQUEST, READ_OK, 201), (TOKEN_REQUEST, TOKEN_OK, 201),
    ):
        for status in (100, wrong_success, 302):
            yield f"{request['path']} status {status}", False, request, {**ok, "status": status}

    for status, title in ((500, "Internal Server Error"), (503, "Service Unavailable")):
        problem = {"status": status, "body": {"status": status, "title": title}}
        yield f"read {status} with a problem detail", True, READ_REQUEST, problem
        for label, body in (("string", "oops"), ("missing", MISSING)):
            yield f"read {status} with a {label} body", False, READ_REQUEST, with_body(problem, body)

    # The request from bento-no-query.json, replayed with different responses.
    no_query = {
        **READ_REQUEST, "path": "/openangel/permissions/p_AAAAAAAAAAk",
        "headers": {"authorization": "Bearer oa_at_AAAAAAAAAAQ"},
    }
    for status, accepted in ((418, False), (404, True), (401, True), (503, True)):
        yield f"bento-no-query with {status}", accepted, no_query, {"status": status, "body": {"status": status}}
    yield "bento-no-query with 200", False, no_query, READ_OK
    for query, accepted in (("other=1", False), ("request=", True), ("received=", True)):
        request = {**no_query, "path": f"{no_query['path']}?{query}"}
        yield f"read with ?{query} and 418", accepted, request, {"status": 418, "body": {"status": 418}}

    for status in (418, 429, 599):
        problem = {"status": status, "body": {"status": status}}
        yield f"create {status} with a problem detail", True, ASK_REQUEST, problem
    yield "create 429 with an array body", False, ASK_REQUEST, {"status": 429, "body": []}

    token_error = {"status": 429, "body": {"error": "invalid_request"}}
    yield "token 429 with an OAuth error", True, TOKEN_REQUEST, token_error
    yield "token 429 without an OAuth error", False, TOKEN_REQUEST, with_body(token_error, {})
    invalid_client = {"status": 400, "body": {"error": "invalid_client"}}
    basic_request = {**TOKEN_REQUEST, "headers": {"Authorization": "Basic YmVudG86d3Jvbmc="}}
    yield "token 429 with Basic and invalid_client", False, basic_request, {**invalid_client, "status": 429}
    yield "token 401 with Basic and invalid_client", True, basic_request, {**invalid_client, "status": 401}
    yield "token 400 with invalid_client and no Authorization", True, TOKEN_REQUEST, invalid_client
    yield "token 400 with invalid_client and null headers", False, {**TOKEN_REQUEST, "headers": None}, invalid_client
    lowercase_basic = {**basic_request, "headers": {"authorization": "basic YmVudG86d3Jvbmc="}}
    yield "token 503 with lowercase Basic and invalid_client", False, lowercase_basic, {**invalid_client, "status": 503}
    for label, body, accepted in (
        ("problem detail", {"status": 500, "title": "Internal Server Error"}, True),
        ("unchecked object", {"status": "not a number"}, True),
        ("missing body", MISSING, True),
        ("string body", "oops", False),
    ):
        yield f"token 500 with {label}", accepted, TOKEN_REQUEST, with_body({"status": 500}, body)

    ask_error = {"status": 400, "body": {"status": 400, "title": "Bad Request"}}
    for label, body in (
        ("lastsSeconds is 0", {**ASK, "lastsSeconds": 0}),
        ("null body", None), ("string body", "oops"), ("missing body", MISSING),
    ):
        # The invalid forms above are also tested against 201 by the request schema cases.
        yield f"refused create with {label}", True, with_body(ASK_REQUEST, body), ask_error
    for label, body, accepted in (
        ("empty form", "", True), ("missing body", MISSING, True),
        ("object body", {}, False), ("null body", None, False),
    ):
        yield f"refused token with {label}", accepted, with_body(TOKEN_REQUEST, body), token_error
    read_error = {"status": 404, "body": {"status": 404}}
    for label, body, accepted in (
        ("null body", None, True), ("missing body", MISSING, True),
        ("string body", "oops", False), ("object body", {}, False),
    ):
        yield f"refused read with {label}", accepted, with_body(READ_REQUEST, body), read_error

    boundaries = [cp for lo, hi in DI_ASTRAL for cp in (lo, hi)]
    for points, accepted in (
        ([0x00AD, 0x200B, 0x2060, 0xFEFF, 0x2028], False),
        ([0xE0041, *boundaries], False),
        ([0x1BCA4, 0x1D172, 0x1D17B, 0xE1000], True),
    ):
        for code_point in points:
            text = f"a{chr(code_point)}b"
            for field in ("question", "purpose", "account"):
                yield (
                    f"{field} with U+{code_point:04X}", accepted,
                    *json_case_exchange(PERMISSION_REQUEST, {**ASK, field: text}),
                )
            read = {**READ, "answer": {**READ["answer"], "text": text}}
            yield f"answer.text with U+{code_point:04X}", accepted, *json_case_exchange(PERMISSION_READ, read)


def main():
    schemas = load_schemas()
    missing = REQUIRED_SCHEMAS - schemas.keys()
    recordings = sorted(ROOT.glob(WIRE_GLOB))
    if missing:
        for name in sorted(missing):
            print(f"FAIL schema/{name}: missing required schema")
    if not recordings:
        print(f"FAIL no recordings match {WIRE_GLOB}")
    if missing or not recordings:
        return 1

    failures = 0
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
    if failures:
        return 1
    registry = build_registry(schemas)
    validators = {name: Draft202012Validator(schema, registry=registry) for name, schema in schemas.items()}
    print(f"checked {len(schemas)} schemas")

    for path in recordings:
        record = json.loads(path.read_text(encoding="utf-8"))
        for problem in exchange_problems(record["request"], record["response"], validators):
            print(f"FAIL {path.relative_to(ROOT)}: {problem}")
            failures += 1
    print(f"checked {len(recordings)} recorded exchanges")

    cases = list(self_test_cases())
    for label, accepted, request, response in cases:
        problems = list(exchange_problems(request, response, validators))
        if accepted and problems:
            print(f"FAIL self-test {label}: {'; '.join(problems)}")
            failures += 1
        elif not accepted and not problems:
            print(f"FAIL self-test {label}: accepted an exchange it should refuse")
            failures += 1
    print(f"checked {len(cases)} synthetic exchanges")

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
