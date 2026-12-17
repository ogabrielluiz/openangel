"""Single-browser, loopback example using an installed OpenAngel wheel."""

import html
import json
import os
import re
import secrets
import socket
import sys
import threading
from http.server import BaseHTTPRequestHandler
from pathlib import Path
from socketserver import ThreadingTCPServer

from openangel import OpenAngel, OpenAngelError

HERE = Path(__file__).parent
TEMPLATE = (HERE / "reading-room.html").read_text(encoding="utf-8")
CSS = (HERE / "room.css").read_bytes()
CONFIG = json.loads((HERE / "stories.json").read_bytes())


class Room(ThreadingTCPServer):
    address_family = socket.AF_INET6
    allow_reuse_address = True
    daemon_threads = True

    def __init__(self, issuer, directory, port):
        super().__init__(("::1", port), Page)
        self.host = f"[::1]:{self.server_address[1]}"
        self.origin = "http://" + self.host
        self.app = OpenAngel(issuer, self.origin + "/return")
        self.session = secrets.token_urlsafe(24)
        self.signed_in = False
        self.lock = threading.Lock()
        self.client_path = directory / "client.json"
        self.facts_path = directory / "facts.json"
        self.recipient = None
        if self.client_path.exists():
            saved = json.loads(self.client_path.read_bytes())
            if saved["issuer"] != issuer or saved["returnAddress"] != self.app.return_address:
                raise OpenAngelError("Use the original issuer and callback.")
            self.open(self.app.credentials(saved["clientId"], saved["clientSecret"]))

    def open(self, credentials):
        self.recipient = self.app.recipient(
            credentials,
            facts_path=self.facts_path,
            account=CONFIG["account"],
            question=CONFIG["question"],
            purpose=CONFIG["purpose"],
        )

    def on_return(self, url):
        if self.recipient:
            self.recipient.finish(self.session, url)
            return "/"
        creds = self.app.finish_registration(self.session, url)
        if not creds:
            return "/"
        with os.fdopen(os.open(self.client_path, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600), "w") as file:
            json.dump(
                {
                    "issuer": creds.issuer,
                    "returnAddress": creds.return_address,
                    "clientId": creds.client_id,
                    "clientSecret": creds.client_secret,
                },
                file,
            )
        self.open(creds)
        return self.recipient.start(self.session)

    def page(self):
        current = self.recipient.current() if self.recipient else None
        state = current.state if current else "none"
        if current and current.attempt == "open":
            state = "pending"
        answer = (current.paragraph if current else None) or ""
        connected = (current and current.connected) or state == "pending"
        _, headline, description = next(s for s in CONFIG["stories"] if s[0] in answer.lower())
        heading = {
            "none": "Choose stories with OpenAngel",
            "pending": "Waiting for your decision",
            "active": "Your shared answer",
            "expired": "Your answer has expired",
            "cleared": "Your answer was removed",
            "revoked": "Sharing has stopped",
        }[state]
        detail = answer or (
            "Reading Room has no answer to use right now."
            if connected
            else "Share a short answer about your interests. You choose what we receive and how long we can use it."
        )
        fields = {
            "state": state,
            "headline": headline,
            "description": description,
            "heading": heading,
            "detail": detail,
            "action": "refresh" if connected else "connect",
            "button": "Check for updates" if connected else "Connect with OpenAngel",
        }
        return re.sub(r"\{\{(\w+)\}\}", lambda m: html.escape(fields[m[1]]), TEMPLATE).encode()


class Page(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def reply(self, status, body=b"", media="text/plain", location=None, cookie=False):
        self.send_response(status)
        self.send_header("Cache-Control", "no-store")
        self.send_header("Referrer-Policy", "same-origin" if self.path == "/" else "no-referrer")
        self.send_header(
            "Content-Security-Policy",
            "default-src 'none'; style-src 'self'; frame-ancestors 'none'; base-uri 'none'",
        )
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Content-Type", media)
        if location:
            self.send_header("Location", location)
        if cookie:
            self.send_header("Set-Cookie", f"oa_reader={self.server.session}; HttpOnly; SameSite=Lax; Path=/")
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        room = self.server
        if self.headers.get_all("Host") != [room.host]:
            return self.reply(403)
        if self.command == "GET" and self.path == "/room.css":
            return self.reply(200, CSS, "text/css")
        with room.lock:
            cookies = [
                entry.strip()
                for raw in self.headers.get_all("Cookie", [])
                for entry in raw.split(";")
                if entry.strip().startswith("oa_reader=")
            ]
            first = not room.signed_in and self.command == "GET" and self.path == "/"
            if first:
                room.signed_in = True
            elif not room.signed_in or cookies != ["oa_reader=" + room.session]:
                return self.reply(403)
            try:
                if self.command == "GET":
                    if self.path == "/":
                        return self.reply(200, room.page(), "text/html; charset=utf-8", cookie=first)
                    if self.path.startswith("/return?"):
                        return self.reply(303, location=room.on_return(room.origin + self.path))
                elif self.headers.get_all("Origin") != [room.origin]:
                    return self.reply(403)
                elif self.path == "/connect":
                    target = (
                        room.recipient.start(room.session)
                        if room.recipient
                        else room.app.start_registration(room.session)
                    )
                    return self.reply(303, location=target)
                elif self.path == "/refresh" and room.recipient:
                    room.recipient.sync()
                    return self.reply(303, location="/")
                return self.reply(404)
            except (OpenAngelError, OSError):
                return self.reply(400, b"Could not complete this step. Return to Reading Room.")

    do_POST = do_GET


if __name__ == "__main__":
    with Room(sys.argv[1], Path(sys.argv[2]), int(sys.argv[3]) if len(sys.argv) > 3 else 0) as server:
        print(server.origin, flush=True)
        server.serve_forever()
