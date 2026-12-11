"""Check local Markdown links and list lowercase protocol keywords."""

import html
import os
from pathlib import Path, PurePosixPath
import posixpath
import re
import string
import subprocess
import sys
import unicodedata
from urllib.parse import unquote, urlsplit


ROOT = Path(__file__).resolve().parents[1]
SPEC = "spec/openangel.md"
KEYWORDS = re.compile(r"\b(?:must not|should not|must|should|shall|required|may)\b")

FENCE = re.compile(r"^ {0,3}(`{3,}|~{3,})(.*)$")
ATX = re.compile(r"^ {0,3}#{1,6}(?:[ \t]+|$)(.*)$")
SETEXT = re.compile(r"^ {0,3}(?:=+|-+)[ \t]*$")
ESCAPE = re.compile(r"\\([" + re.escape(string.punctuation) + r"])")

LABEL = r"(?:\\.|[^\[\]\\]|\[(?:\\.|[^\[\]\\])*\])*"
DESTINATION = r"(?:<(?P<angle>[^<>\n]*)>|(?P<bare>(?:\\.|[^\s()<>\\]|\((?:\\.|[^()\s\\])*\))*))"
TITLE = r'''(?:[ \t\n]+(?:"[^"]*"|'[^']*'|\([^()]*\)))?'''
DEFINITION = re.compile(
    rf"^ {{0,3}}\[(?P<ref_id>{LABEL})\]:[ \t]*{DESTINATION}{TITLE}[ \t]*$",
    re.MULTILINE,
)
LINK_TOKEN = re.compile(
    r"\\."
    r"|(?<!`)(?P<ticks>`+)(?!`).*?(?<!`)(?P=ticks)(?!`)"
    rf"|\[(?P<label>{LABEL})\]\([ \t\n]*{DESTINATION}{TITLE}[ \t\n]*\)"
    rf"|\[(?P<ref_text>{LABEL})\](?:\[(?P<ref_id>{LABEL})\])?",
    re.DOTALL,
)


def outside_fences(text):
    """Blank out fenced code while preserving source line numbers."""
    fence = ""
    for line in text.splitlines():
        content = re.sub(r"^(?: {0,3}>[ \t]?)+", "", line)
        match = FENCE.match(content)
        if fence:
            if match and match[1].startswith(fence) and not match[2].strip():
                fence = ""
            yield ""
        elif match and (match[1][0] == "~" or "`" not in match[2]):
            fence = match[1]
            yield ""
        else:
            yield line


def destination(match):
    return match["angle"] if match["angle"] is not None else match["bare"]


def reference_key(label):
    return " ".join(label.split()).casefold()


def markdown_links(text, references):
    line = 1
    for block in re.split(r"(\n[ \t]*\n)", text):
        for match in LINK_TOKEN.finditer(block):
            target = destination(match)
            if match["ref_text"] is not None:
                key = reference_key(match["ref_id"] or match["ref_text"])
                target = references.get(key)
            if target is not None:
                yield line + block.count("\n", 0, match.start()), target
        line += block.count("\n")


def heading_slugs(text, references):
    def visible_text(match):
        if match["label"] is not None:
            return match["label"]
        if match["ref_text"] is not None:
            key = reference_key(match["ref_id"] or match["ref_text"])
            if key in references:
                return match["ref_text"]
        return match[0]

    slugs = set()
    previous = ""
    for line in text.splitlines():
        heading = ATX.match(line)
        if heading:
            title = re.sub(r"(?:^|[ \t]+)#+[ \t]*$", "", heading[1])
        elif previous.strip() and SETEXT.fullmatch(line):
            title = previous
        else:
            previous = line
            continue
        previous = ""

        title = LINK_TOKEN.sub(visible_text, title)
        title = re.sub(r"<[^>]+>", "", title)
        title = html.unescape(ESCAPE.sub(r"\1", title)).strip().lower()
        base = "".join(
            "-" if char in " \t" else char
            for char in title
            if char in "-_ \t" or unicodedata.category(char)[0] in "LMN"
        )
        slug = base
        suffix = 1
        while slug in slugs:
            slug = f"{base}-{suffix}"
            suffix += 1
        slugs.add(slug)
    return slugs


def link_problem(source, destination_text, tracked, directories, headings):
    target_url = html.unescape(ESCAPE.sub(r"\1", destination_text))
    if re.match(r"^[a-zA-Z][a-zA-Z0-9+.-]*:|^//", target_url):
        return None
    url = urlsplit(target_url)

    path = unquote(url.path)
    target = source
    if path:
        base = "" if path.startswith("/") else posixpath.dirname(source)
        target = posixpath.normpath(posixpath.join(base, path.lstrip("/")))
    if target in directories:
        return None
    if target not in tracked or path.endswith("/"):
        return f"{target} is not a tracked path"
    if (fragment := unquote(url.fragment)) and target in headings:
        if fragment not in headings[target]:
            return f"{target} has no heading with anchor #{fragment}"
    return None


def main():
    index = subprocess.check_output(["git", "ls-files", "-z"], cwd=ROOT)
    tracked = {os.fsdecode(path) for path in index.split(b"\0") if path}
    directories = {str(parent) for path in tracked for parent in PurePosixPath(path).parents}
    markdown = {
        path: (ROOT / path).read_text(encoding="utf-8")
        for path in sorted(tracked)
        if path.lower().endswith(".md")
    }

    documents = {}
    headings = {}
    for path, text in markdown.items():
        text = "\n".join(outside_fences(text))
        references = {}
        for match in DEFINITION.finditer(text):
            references.setdefault(reference_key(match["ref_id"]), destination(match))
        text = DEFINITION.sub(lambda match: "\n" * match[0].count("\n"), text)
        documents[path] = text, references
        headings[path] = heading_slugs(text, references)

    failures = 0
    for path, (text, references) in documents.items():
        for line, target in markdown_links(text, references):
            if problem := link_problem(path, target, tracked, directories, headings):
                print(f"{path}:{line}: {target}: {problem}", file=sys.stderr)
                failures += 1
    print(f"Checked {len(markdown)} tracked Markdown files and found {failures} broken links.")

    print(f"Lowercase protocol keywords in {SPEC}:")
    for line, text in enumerate(markdown[SPEC].splitlines(), 1):
        for keyword in KEYWORDS.findall(text):
            print(f"{SPEC}:{line}: {keyword}")
    return int(failures != 0)


if __name__ == "__main__":
    sys.exit(main())
