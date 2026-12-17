"""Match a current OpenAngel answer against a public Decidim catalog."""

from dataclasses import dataclass

from openangel import Snapshot


@dataclass(frozen=True)
class Proposal:
    id: str
    title: str
    description: str
    terms: frozenset[tuple[str, str]]

    def provides(self, feature: str) -> bool:
        return ("Provides", feature) in self.terms and ("Missing", feature) not in self.terms


def public_proposals(response: dict) -> list[Proposal]:
    if response.get("errors"):
        raise ValueError("Decidim returned GraphQL errors")
    components = response["data"]["participatoryProcess"]["components"]
    pages = [component["proposals"] for component in components if "proposals" in component]
    if len(pages) != 1 or pages[0]["pageInfo"]["hasNextPage"] is not False:
        raise ValueError("Expected one complete proposals component")
    proposals = []
    for node in pages[0]["nodes"]:
        if not node["publishedAt"] or node["withdrawn"] is not False:
            continue
        terms = frozenset(
            (term["parent"]["name"]["translation"], term["name"]["translation"])
            for term in node["taxonomies"]
            if term["parent"] and term["parent"]["isRoot"]
        )
        proposals.append(Proposal(node["id"], node["title"]["translation"], node["body"]["translation"], terms))
    return proposals


def match(snapshot: Snapshot, proposals: list[Proposal]) -> Proposal | None:
    if snapshot.state != "active":
        return None
    wanted = {
        "Quero um banco na sombra.": ("Seating", "Shade"),
        "Quero um bebedouro.": ("Drinking water",),
    }.get(snapshot.paragraph)
    if not wanted:
        return None
    matches = [p for p in proposals if all(p.provides(feature) for feature in wanted)]
    return matches[0] if len(matches) == 1 else None
