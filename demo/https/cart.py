"""Single-browser shopping list using the installed OpenAngel Python SDK."""

from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import secrets
import socket
import ssl
import sys
import threading

from openangel import OpenAngel, OpenAngelError


def groceries(answer):
    dishes = {
        "wrap": ("Bakery", "Wholewheat tortillas", "For spinach hummus wraps", "4 wraps"),
        "curries": ("Pantry", "Coconut milk", "For chickpea curry", "400 ml"),
        "risotto": ("Pantry", "Arborio rice", "For mushroom risotto", "300 g"),
        "frittata": ("Fridge", "Free-range eggs", "For a frittata", "6 eggs"),
    }
    terms = answer.lower() if answer else ""
    rows = [row for dish, row in dishes.items() if dish in terms]
    return rows or [("Pantry", "Olive oil", "Weekly staple", "1 bottle"),
                    ("Produce", "Lemons", "Weekly staple", "3 lemons")]


class Shopping(ThreadingHTTPServer):
    address_family = socket.AF_INET6

    def __init__(self, issuer, root, keys, port, period):
        super().__init__(("::1", port), Page)
        self.tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        self.tls.load_cert_chain(keys / "cart.pem", keys / "cart.key")
        self.lock = threading.Lock()
        self.host = f"[::1]:{self.server_port}"
        self.origin = "https://" + self.host
        self.app = OpenAngel(issuer, self.origin + "/return")
        self.access = (root / "access").read_text().strip()
        self.session = secrets.token_hex(32)
        self.cookie = "__Host-oa_cart=" + self.session
        self.signed_in = False
        self.period = period
        self.facts = root / "facts/receipt.json"
        self.saved = root / "state/client.json"
        self.recipient = None
        self.assets = {
            "/": ("text/html; charset=utf-8",
                  Path("page.html").read_text().replace("PRODUCT", "Market Day").replace("THEME", "cart").encode()),
            "/app.js": ("text/javascript", Path("app.js").read_bytes()),
            "/style.css": ("text/css", Path("style.css").read_bytes()),
        }
        if self.saved.exists():
            info = json.loads(self.saved.read_bytes())
            if info["issuer"] != issuer or info["returnAddress"] != self.app.return_address:
                raise OpenAngelError("Mismatched app binding")
            self.open(self.app.credentials(info["clientId"], info["clientSecret"]))

    def finish_request(self, request, client_address):
        request.settimeout(10)
        try:
            with self.tls.wrap_socket(request, server_side=True) as connection:
                super().finish_request(connection, client_address)
        except (ssl.SSLError, ConnectionError, TimeoutError):
            pass

    def open(self, credentials):
        self.recipient = self.app.recipient(
            credentials, account="shopper@example.test", facts_path=self.facts,
            question="Which lunch preferences should guide the shopping list?",
            purpose="Suggest ingredients for the next trip to the market",
            lasts_seconds=3600, stop_within_seconds=self.period,
        )

    def on_return(self, url):
        if self.recipient:
            self.recipient.finish(self.session, url)
            return "/"
        creds = self.app.finish_registration(self.session, url)
        if not creds:
            return "/"
        with os.fdopen(os.open(self.saved, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600), "w") as output:
            json.dump({"issuer": creds.issuer, "returnAddress": creds.return_address,
                       "clientId": creds.client_id, "clientSecret": creds.client_secret}, output)
        self.open(creds)
        return self.recipient.start(self.session)

    def view(self):
        snap = self.recipient.current() if self.recipient else None
        answer = snap.paragraph if snap else None
        return json.dumps({
            "state": snap.state if snap else "none",
            "version": snap.version if snap else None,
            "until": snap.use_by if snap else None,
            "connected": bool(snap and snap.connected),
            "waiting": bool(snap and snap.attempt == "open"),
            "title": "For your lunches" if answer else "Weekly staples",
            "rows": groceries(answer),
        }).encode()


class Page(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def reply(self, status, media="text/plain", body=b"", location=None, cookie=False):
        self.send_response(status)
        self.send_header("Cache-Control", "no-store")
        self.send_header("Referrer-Policy", "same-origin" if self.path == "/" else "no-referrer")
        self.send_header("Content-Security-Policy",
                         "default-src 'self'; frame-ancestors 'none'; base-uri 'none'; object-src 'none'")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Content-Type", media)
        if location:
            self.send_header("Location", location)
        if cookie:
            self.send_header("Set-Cookie", self.server.cookie + "; Path=/; Secure; HttpOnly; SameSite=Lax")
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        shop = self.server
        if self.headers.get_all("Host") != [shop.host]:
            return self.reply(403)
        post = self.command == "POST"
        if not post and self.path in shop.assets:
            return self.reply(200, *shop.assets[self.path])
        if post and self.headers.get_all("Origin") != [shop.origin]:
            return self.reply(403)
        with shop.lock:
            if (post and self.path == "/login" and not shop.signed_in and shop.access
                    and self.headers.get_all("X-Lab-Code") == [shop.access]):
                shop.signed_in = True
                return self.reply(303, location="/", cookie=True)
            cookies = [c.strip() for h in self.headers.get_all("Cookie", []) for c in h.split(";")
                       if c.strip().startswith("__Host-oa_cart=")]
            if not shop.signed_in or cookies != [shop.cookie]:
                return self.reply(403)
            try:
                if not post and self.path == "/view":
                    return self.reply(200, "application/json", shop.view())
                if not post and self.path.startswith("/return?"):
                    return self.reply(303, location=shop.on_return(shop.origin + self.path))
                if post and self.path == "/connect":
                    target = (shop.recipient.start(shop.session) if shop.recipient
                              else shop.app.start_registration(shop.session))
                    return self.reply(303, location=target)
                if post and self.path == "/refresh" and shop.recipient:
                    shop.recipient.sync()
                    return self.reply(303, location="/")
                return self.reply(404)
            except (OpenAngelError, OSError):
                return self.reply(400)

    do_POST = do_GET


if __name__ == "__main__":
    issuer, directory, certs, port, stop = sys.argv[1:]
    with Shopping(issuer, Path(directory), Path(certs), int(port), int(stop)) as server:
        print(server.origin, flush=True)
        server.serve_forever()
