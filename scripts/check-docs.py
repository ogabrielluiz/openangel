"""Check inline and reference-style Markdown links and images in tracked files.

Also check local destinations in raw HTML <a href> and <img src> attributes.
Use Markdown headings, HTML IDs and named anchors as fragment targets.
Skip fenced and inline code and HTML comments. List lowercase protocol keywords in the spec.
"""

import html
from html.parser import HTMLParser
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

FENCE_MARGIN = r"^(?: {0,3}>[ \t]?)* {0,3}"
FENCE = rf"{FENCE_MARGIN}(?:(?P<backticks>`{{3,}})(?!`)[^`\n]*|(?P<tildes>~{{3,}})[^\n]*)$"
ATX = re.compile(r"^ {0,3}#{1,6}(?:[ \t]+|$)(.*)$")
SETEXT = re.compile(r"^ {0,3}(?:=+|-+)[ \t]*$")
ESCAPE = re.compile(r"\\([" + re.escape(string.punctuation) + r"])")

LABEL_CHAR = r"\\[^\n]|[^\[\]\\\n]|\n(?![ \t]*\n)"
LABEL = rf"(?:{LABEL_CHAR}|\[(?:{LABEL_CHAR})*\])*"
DESTINATION = r"(?:<(?P<angle>[^<>\n]*)>|(?P<bare>(?:\\.|[^\s()<>\\]|\((?:\\.|[^()\s\\])*\))*))"
LINK_SPACE = r"(?:[ \t]|\n(?![ \t]*\n))"
TITLE = rf'''(?:{LINK_SPACE}+(?:"[^"]*"|'[^']*'|\([^()]*\)))?'''
LINK = (
    rf"(?:(?P<definition>^ {{0,3}})\[(?P<ref_label>{LABEL})\]:[ \t]*"
    rf"|\[(?P<label>{LABEL})\]\({LINK_SPACE}*)"
    rf"{DESTINATION}{TITLE}(?(definition)[ \t]*$|{LINK_SPACE}*\))"
)
REFERENCE = rf"\[(?P<ref_text>{LABEL})\](?:\[(?P<ref_id>{LABEL})\])?"
INLINE_CODE = r"(?<!`)(?P<ticks>`+)(?!`)(?:(?!\n[ \t]*\n)[\s\S])*?(?<!`)(?P=ticks)(?!`)"
COMMENT = r"(?P<comment><!--[\s\S]*?(?:-->|\Z))"
INLINE_SKIP = re.compile(rf"{INLINE_CODE}|{ESCAPE.pattern}|{COMMENT}")
DOCUMENT_TOKEN = re.compile(
    rf"{FENCE}|{INLINE_SKIP.pattern}|{LINK}|{REFERENCE}",
    re.MULTILINE,
)


class DocumentHtml(HTMLParser):
    def __init__(self):
        super().__init__()
        self.targets = []
        self.anchors = set()

    def handle_starttag(self, tag, attrs):
        target_attr = {"a": "href", "img": "src"}.get(tag)
        for name, value in attrs:
            if value is None:
                continue
            if name == target_attr:
                self.targets.append((self.getpos()[0], value.strip(string.whitespace)))
            if name == "id" or (tag == "a" and name == "name"):
                self.anchors.add(value)


def destination(match):
    return match["angle"] if match["angle"] is not None else match["bare"]


def reference_key(label):
    return " ".join(label.split()).casefold()


def mask_spans(text, spans):
    """Remove spans while keeping the source line of every remaining character."""
    parts = []
    pos = 0
    for start, end in spans:
        parts.extend((text[pos:start], "\n" * text.count("\n", start, end)))
        pos = end
    parts.append(text[pos:])
    return "".join(parts)


def scan_document(text):
    references = {}
    markdown_targets = []
    reference_uses = []
    html_spans = []
    heading_spans = []
    pos = 0
    line = 1
    while match := DOCUMENT_TOKEN.search(text, pos):
        start, end = match.span()
        line += text.count("\n", pos, start)
        fence = match["backticks"] or match["tildes"]
        if fence:
            closing = re.compile(rf"{FENCE_MARGIN}{fence}{fence[0]}*[ \t]*$", re.MULTILINE)
            close = closing.search(text, end)
            end = close.end() if close else len(text)
            heading_spans.append((start, end))
            html_spans.append((start, end))
        elif match["comment"] is not None:
            heading_spans.append((start, end))
            html_spans.append((start, end))
        elif match["ref_text"] is not None:
            reference_uses.append((line, reference_key(match["ref_id"] or match["ref_text"])))
            html_spans.extend(part.span() for part in INLINE_SKIP.finditer(text, start, end))
        elif (target := destination(match)) is not None:
            if match["ref_label"] is not None:
                references.setdefault(reference_key(match["ref_label"]), target)
                heading_spans.append((start, end))
                label = "ref_label"
            else:
                markdown_targets.append((line, target))
                label = "label"
            # Keep HTML in the label and hide anything in the destination or title.
            html_spans.extend(part.span() for part in INLINE_SKIP.finditer(text, *match.span(label)))
            html_spans.append((match.end(label) + 1, end))
        else:
            html_spans.append((start, end))
        pos = end
        line += text.count("\n", start, end)

    markdown_targets.extend((line, references[key]) for line, key in reference_uses if key in references)
    links = [(line, html.unescape(ESCAPE.sub(r"\1", target))) for line, target in markdown_targets]
    parser = DocumentHtml()
    parser.feed(mask_spans(text, html_spans))
    parser.close()
    anchors = heading_slugs(mask_spans(text, heading_spans), references) | parser.anchors
    return sorted(links + parser.targets), anchors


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

        title = DOCUMENT_TOKEN.sub(visible_text, title)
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


def link_problem(source, target_url, tracked, directories, anchors):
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
    if (fragment := unquote(url.fragment)) and target in anchors:
        if fragment not in anchors[target]:
            return f"{target} has no anchor #{fragment}"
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
    anchors = {}
    for path, text in markdown.items():
        documents[path], anchors[path] = scan_document(text)

    failures = 0
    for path, links in documents.items():
        for line, target in links:
            if problem := link_problem(path, target, tracked, directories, anchors):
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
