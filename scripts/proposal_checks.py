"""Check proposal records and their index. Reviewers assess the evidence itself."""

import re

from markdown_it import MarkdownIt
from markdown_it.tree import SyntaxTreeNode


INDEX = "proposals/README.md"
PROPOSAL = re.compile(r"proposals/([0-9]{4})-[a-z0-9-]+\.md")
STATES = {"open", "accepted", "in the specification", "declined"}
EVIDENCE = ("Implementation evidence", "Interoperability results")
MARKDOWN = MarkdownIt("commonmark").enable("table")


def sections(text):
    groups = {}
    current = []
    for block in SyntaxTreeNode(MARKDOWN.parse(text)).children:
        if block.tag == "h2":
            current = groups.setdefault(block.children[0].content, [])
        else:
            current.extend(block.walk())
    return groups


def entries(index):
    for row in sections(index).get("Proposals", []):
        if row.tag != "tr" or len(row.children) != 3 or row.children[0].tag != "td":
            continue
        number, _, status = row.children
        links = [node for node in number.walk() if node.type == "link"]
        if len(links) != 1:
            yield number.children[0].content, "", ""
            continue
        label = "".join(child.content for child in links[0].children)
        yield label, "proposals/" + links[0].attrs["href"], status.children[0].content


def proposal_errors(markdown):
    if INDEX not in markdown:
        yield f"Missing proposal index {INDEX}"
        return
    indexed = {}
    for number, path, status in entries(markdown[INDEX]):
        match = PROPOSAL.fullmatch(path)
        if not match or number != match[1] or path not in markdown:
            yield f"{INDEX}: link {number!r} to a tracked proposal with the same number"
            continue
        if number in indexed:
            yield f"{INDEX}: duplicate proposal number {number}"
        indexed[number] = path, status

    for path, text in markdown.items():
        match = PROPOSAL.fullmatch(path)
        if not match:
            continue
        parts = sections(text)
        status = " ".join(n.content for n in parts.get("Status", []) if n.type == "inline")
        if indexed.get(match[1]) != (path, status):
            yield f"{path}: number, filename and status must match {INDEX}"
        if status not in STATES:
            yield f"{path}: missing or unknown status {status!r}"
            continue
        decided = any(n.type == "text" and n.content.strip() for n in parts.get("Decision", []))
        if status == "open" and decided:
            yield f"{path}: leave the decision empty while the proposal is open"
        if status != "open" and not decided:
            yield f"{path}: record the editor's reason under '## Decision'"
        if status in {"accepted", "in the specification"}:
            for name in EVIDENCE:
                if not any(n.type == "link" and n.attrs["href"] for n in parts.get(name, [])):
                    yield f"{path}: link the supporting work under '## {name}'"
