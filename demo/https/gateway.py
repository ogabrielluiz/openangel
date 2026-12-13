"""Private single-peer HTTPS front end for the synthetic exercise only."""

import http.client
import ipaddress
import json
import re
import ssl
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs

from scenario import permitted, role

BROWSER = re.compile(r"/(?:screen\.css|sign-in|sign-out|notes|permissions/[\w-]+(?:/stop|/held)?)?")
AGENT = re.compile(r"/openangel/(?:discovery|register/[\w-]+|registrations(?:/[\w-]+/exchange)?"
                   r"|token|connect/[\w-]+|permissions(?:/[\w-]+)?)")
FORWARD = ("Host", "Origin", "Content-Type", "Cookie", "Authorization", "Sec-Fetch-Site", "Accept")
NETWORKS = [ipaddress.ip_network(s) for s in ("10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16")]


def private(address):
    ip = ipaddress.IPv4Address(address)
    if not any(ip in network for network in NETWORKS):
        raise ValueError("Use a private LAN address.")
    return str(ip)


class Gateway(ThreadingHTTPServer):
    def __init__(self, host, peer, certificates, record, port=0):
        self.peer = private(peer)
        self.record = record
        self.backend = None
        self.tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        self.tls.load_cert_chain(certificates / "personal.pem", certificates / "personal.key")
        super().__init__((private(host), port), Proxy)
        self.host = f"{host}:{self.server_port}"

    def verify_request(self, request, client_address):
        return client_address[0] == self.peer

    def finish_request(self, request, client_address):
        request.settimeout(8)
        try:
            with self.tls.wrap_socket(request, server_side=True) as connection:
                super().finish_request(connection, client_address)
        except (ssl.SSLError, ConnectionError, TimeoutError):
            pass

    def handle_error(self, request, client_address):
        self.record("gateway_error")


def observation(query, payload):
    data = json.loads(payload)
    app = role(data["question"])
    answer = data["answer"]
    version = answer["version"] if answer else None
    supplied = parse_qs(query).get("received", [None])[0]
    return {
        "app": app, "state": data["status"], "version": version,
        "received": int(supplied) if supplied and supplied.isdigit() else None,
        "use_by": answer["useBy"] if answer else None,
        "matches": (answer["text"] == permitted(app, version) if answer
                    else data["status"] == "revoked" and answer is None),
    }


class Proxy(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def refuse(self, status):
        problem = json.dumps({"status": status, "title": self.responses[status][0]}).encode()
        self.send_response(status)
        self.send_header("Cache-Control", "no-store")
        self.send_header("Referrer-Policy", "no-referrer")
        self.send_header("Content-Type", "application/problem+json")
        self.send_header("Content-Length", str(len(problem)))
        self.end_headers()
        self.wfile.write(problem)

    def do_GET(self):
        server = self.server
        path, _, query = self.path.partition("?")
        if not BROWSER.fullmatch(path) and not AGENT.fullmatch(path):
            return self.refuse(404)
        if self.headers.get_all("Host") != [server.host] or self.headers.get_all("Transfer-Encoding"):
            return self.refuse(400)
        for key in (*FORWARD, "Content-Length"):
            if len(self.headers.get_all(key, [])) > 1:
                return self.refuse(400)
        length = self.headers.get("Content-Length", "0")
        if not re.fullmatch("[0-9]{1,6}", length) or int(length) > 65536:
            return self.refuse(413)
        address = server.backend
        if not address:
            server.record("unavailable")
            return self.refuse(503)
        headers = {k: self.headers[k] for k in FORWARD if k in self.headers}
        conn = http.client.HTTPConnection("127.0.0.1", address, timeout=6)
        try:
            conn.request(self.command, self.path, self.rfile.read(int(length)), headers)
            reply = conn.getresponse()
            payload = reply.read(1_048_577)
            if len(payload) > 1_048_576:
                return self.refuse(502)
        except (OSError, http.client.HTTPException):
            return self.refuse(503)
        finally:
            conn.close()
        if path.startswith("/openangel/permissions/") and reply.status == 200:
            try:
                server.record("read", **observation(query, payload))
            except (ValueError, KeyError, TypeError):
                server.record("unexpected_read")
        if path == "/notes" and self.command == "POST" and reply.status == 303:
            server.record("new_note")
            server.changed.set()
        if path.endswith("/stop") and reply.status == 303:
            server.record("revoked")
        if path == "/openangel/discovery" and reply.status == 200:
            server.record("discovery", tls=self.connection.version())
        if path.endswith("/exchange") and reply.status == 201:
            server.record("registered")
        if path == "/openangel/token" and reply.status == 200:
            server.record("token_issued")
        if path.startswith("/openangel/") and reply.getheader("Cache-Control") != "no-store":
            server.record("cache_error")
        self.send_response_only(reply.status)
        for key, value in reply.getheaders():
            if key.lower() not in ("connection", "transfer-encoding", "content-length", "keep-alive"):
                self.send_header(key, value)
        self.send_header("Content-Length", str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)

    do_POST = do_GET
