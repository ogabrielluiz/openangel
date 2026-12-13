"""Check the temporary root, the configured issuer and private gateway refusals."""

from http.client import HTTPSConnection
import json
import socket
import ssl
from urllib.parse import urlsplit

from gateway import private


def address(origin):
    parsed = urlsplit(origin)
    if parsed.scheme != "https" or not parsed.port or origin != f"https://{private(parsed.hostname)}:{parsed.port}":
        raise ValueError("Set the HTTPS origin to the private agent address, including its port.")
    return parsed.hostname, parsed.port


def verify(origin, ca):
    host, port = address(origin)
    trusted = ssl.create_default_context(cafile=str(ca))
    for context, name in ((ssl.create_default_context(), host), (trusted, "different.invalid")):
        try:
            with socket.create_connection((host, port), timeout=6) as client:
                with context.wrap_socket(client, server_hostname=name):
                    raise AssertionError("Unexpected certificate trust.")
        except ssl.SSLCertVerificationError:
            pass
    path = "/openangel/discovery"
    for route, headers, status in (("/owner/notes", {}, 404), (path, {"Host": "different.invalid"}, 400),
                                   (path, {}, 200)):
        conn = HTTPSConnection(host, port, context=trusted, timeout=6)
        try:
            conn.connect()
            protocol = conn.sock.version()
            conn.request("GET", route, headers=headers)
            reply = conn.getresponse()
            if reply.status != status or reply.getheader("Cache-Control") != "no-store":
                raise AssertionError("Unexpected gateway response.")
            if status == 200:
                if json.loads(reply.read(65536))["issuer"] != origin:
                    raise AssertionError("Unexpected discovery issuer.")
                return protocol
        finally:
            conn.close()
