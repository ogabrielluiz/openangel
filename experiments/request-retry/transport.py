"""Loopback transport that can drop a committed 201 before the company sees it."""

import http.client
import json
import threading
from contextlib import closing, contextmanager
from http.server import BaseHTTPRequestHandler, HTTPServer

from peer import KEYED, PLAIN, PREFIX, PROFILES


class Relay(HTTPServer):
    def __init__(self, agent):
        self.agent = agent
        self.requests = []
        self.tokens = 0
        self.drop = 0
        self.on_drop = None
        self.reject = False
        self.offers = []
        self.prefixes = []
        super().__init__(("127.0.0.1", 0), Forward)
        self.origin = f"http://127.0.0.1:{self.server_port}"

    def server_bind(self):
        self.socket.bind(self.server_address)
        self.server_port = self.socket.getsockname()[1]


class Forward(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        relay = self.server
        if self.path not in (PLAIN, KEYED, "/openangel/token"):
            self.send_error(404)
            return
        body = self.rfile.read(int(self.headers["Content-Length"]))
        auth = self.headers["Authorization"]
        if self.path != "/openangel/token" and relay.reject:
            relay.reject = False
            auth = "Bearer expired"
        headers = {"Content-Type": self.headers["Content-Type"], "Authorization": auth}
        with closing(http.client.HTTPConnection("127.0.0.1", relay.agent.port, timeout=2)) as conn:
            conn.request("POST", self.path, body, headers)
            response = conn.getresponse()
            status, content = response.status, response.read()
            media = response.getheader("Content-Type")
        if self.path == "/openangel/token":
            relay.tokens += 1
            if (relay.offers or relay.prefixes) and status == 200:
                token = json.loads(content)
                if relay.offers:
                    token[PROFILES] = relay.offers.pop(0)
                if relay.prefixes:
                    token[PREFIX] = relay.prefixes.pop(0)
                content = json.dumps(token).encode()
        else:
            relay.requests.append((self.path, json.loads(body), status, json.loads(content)))
            if status == 201 and relay.drop:
                relay.drop -= 1
                if relay.on_drop:
                    relay.on_drop()
                self.close_connection = True
                return
        self.send_response(status)
        self.send_header("Content-Type", media)
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(content)))
        self.end_headers()
        self.wfile.write(content)


@contextmanager
def relay(agent):
    with Relay(agent) as server:
        thread = threading.Thread(target=server.serve_forever, args=(0.01,))
        thread.start()
        try:
            yield server
        finally:
            server.shutdown()
            thread.join()
