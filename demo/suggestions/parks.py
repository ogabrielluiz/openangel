"""A parks catalog. Derive search results only while the approved answer is usable."""

import json
import secrets
import sys

from openangel import OpenAngel

DESIGNS = {
    "bench-in-sun": {"seat"},
    "bench-under-tree": {"seat", "shade"},
    "water-fountain": {"drinking-water"},
    "bike-path": {"cycling"},
}

REQUESTS = {
    "Quero um banco na sombra.": {"seat", "shade"},
    "Quero um bebedouro.": {"drinking-water"},
    "Quero uma ciclovia.": {"cycling"},
}


def view(snapshot):
    wanted = REQUESTS.get(snapshot.paragraph)
    return {
        "state": snapshot.state, "version": snapshot.version,
        "paragraph": snapshot.paragraph, "useBy": snapshot.use_by,
        "catalog": list(DESIGNS),
        "results": [name for name, features in DESIGNS.items() if wanted and wanted <= features],
    }


def reply(value):
    print(json.dumps(value), flush=True)


def main():
    config = json.loads(input())
    app = OpenAngel(config["issuer"], config["address"])
    session = secrets.token_urlsafe()
    with app.recipient(
        app.credentials(config["client"], config["secret"]),
        account=config["account"], question=config["question"], purpose=config["purpose"],
        facts_path="receipt.json", stop_within_seconds=config["stop"], auto_refresh=False,
    ) as reader:
        reply("ready")
        for line in sys.stdin:
            request = json.loads(line)
            match request["op"]:
                case "start":
                    reply(reader.start(session))
                case "finish":
                    reply(reader.finish(session, request["callback"]))
                case "sync":
                    reply(reader.sync())
                case "view":
                    reply(view(reader.current()))
                case _:
                    raise ValueError("Unknown test operation")


if __name__ == "__main__":
    main()
