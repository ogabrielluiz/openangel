# /// script
# requires-python = ">=3.10"
# dependencies = ["markdown-it-py==4.3.0", "mdurl==0.1.2"]
# ///
"""Check local links, images, reference definitions and proposal records in tracked Markdown files.

Parse CommonMark with raw HTML, tables and strikethrough. Bare-URL autolinking
is unnecessary because a bare URL is never a local path. Check HTML <a href>
and <img src> and resolve fragments against headings, IDs and named anchors.
Each block's inline content is rendered to HTML and read by one HTML parser,
so raw-text elements such as <style> hide what they contain, as in a browser.
Destinations are percent-encoded as GitHub does, without trimming them.
A link in a long paragraph reports the paragraph's first line. HTML blocks
report each tag's line. List lowercase protocol keywords in the spec.

Known limits, for Markdown this repository does not contain: the HTML parser
starts fresh at each Markdown block, so a raw-text element such as <style>
that spans a blank line can show links or anchors that a browser would hide.
YAML front matter is read as Markdown, so it can add heading anchors that
GitHub would not.
"""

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

from markdown_it import MarkdownIt
import mdurl

from proposal_checks import proposal_errors


ROOT = Path(__file__).resolve().parents[1]
SPEC = "spec/openangel.md"
KEYWORDS = re.compile(r"\b(?:must not|should not|must|should|shall|required|may)\b")
MARKDOWN = MarkdownIt("commonmark").enable(["table", "strikethrough"])
# Percent-encode destinations as GitHub does, without trimming characters such as U+00A0.
MARKDOWN.normalizeLink = mdurl.encode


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


def collect_html(html_text, line, raw_block, links, anchors):
    parser = DocumentHtml()
    parser.feed(html_text)
    parser.close()
    for tag_line, target in parser.targets:
        links.append((line + (tag_line - 1 if raw_block else 0), target))
    anchors.update(parser.anchors)


def heading_slug(inline, env, slugs):
    parts = []
    for token in inline.children:
        if token.type in ("text", "code_inline"):
            parts.append(token.content)
        elif token.type == "image":
            alt = MARKDOWN.renderer.renderInlineAsText(token.children, MARKDOWN.options, env)
            parts.append(alt.replace("\n", " "))
        elif token.type == "softbreak":
            parts.append("\n")

    title = "".join(parts).strip().lower()
    base = "".join(
        "-" if char == " " else char
        for char in title
        if char in "-_ " or unicodedata.category(char)[0] in "LMN"
    )
    slug = base
    suffix = 1
    while slug in slugs:
        slug = f"{base}-{suffix}"
        suffix += 1
    return slug


def scan_document(text):
    env = {}
    tokens = MARKDOWN.parse(text, env)
    definitions = [*env.get("references", {}).values(), *env.get("duplicate_refs", [])]
    links = [(definition["map"][0] + 1, definition["href"]) for definition in definitions]
    slugs = set()
    anchors = set()
    for index, token in enumerate(tokens):
        if token.type == "html_block":
            collect_html(token.content, token.map[0] + 1, True, links, anchors)
        elif token.type == "inline":
            line = token.map[0] + 1
            if tokens[index - 1].type == "heading_open":
                slugs.add(heading_slug(token, env, slugs))
            rendered = MARKDOWN.renderer.renderInline(token.children, MARKDOWN.options, env)
            collect_html(rendered, line, False, links, anchors)
    return sorted(links), slugs | anchors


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

    for problem in proposal_errors(markdown):
        print(problem, file=sys.stderr)
        failures += 1

    print(f"Lowercase protocol keywords in {SPEC}:")
    for line, text in enumerate(markdown[SPEC].splitlines(), 1):
        for keyword in KEYWORDS.findall(text):
            print(f"{SPEC}:{line}: {keyword}")
    return int(failures != 0)


if __name__ == "__main__":
    sys.exit(main())
