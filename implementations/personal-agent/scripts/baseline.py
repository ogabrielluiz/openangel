"""Measure the release OpenAngel fixture over one loopback connection."""

from urllib.parse import parse_qs, quote_plus, urlsplit
from base64 import b64encode
from contextlib import closing
import csv
from http.client import HTTPConnection
import json
import math
import os
from pathlib import Path
import platform
import re
import select
import sqlite3
import statistics
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[3]
TARGET = ROOT / "target"
COUNT = 300
CLIENT = "baseline-recipient"
QUESTION = "What should we know about your weekday lunch tastes?"
PURPOSE = "Recommend weekday lunches"
ANSWER = "I like Thai curries and noodle soups for lunch."


def listen_address(process):
    deadline = time.monotonic() + 5
    output = b""
    while time.monotonic() < deadline:
        if not select.select([process.stderr], [], [], max(0, deadline - time.monotonic()))[0]:
            break
        chunk = os.read(process.stderr.fileno(), 4096)
        if not chunk:
            break
        output += chunk
        match = re.search(rb"Listening on 127\.0\.0\.1:(\d+)\n", output)
        if match:
            return int(match[1])
    raise RuntimeError(f"agent startup failed: {output.decode(errors='replace').strip()}")


def request(connection, method, path, body, headers, status):
    start = time.perf_counter_ns()
    connection.request(method, path, body=body, headers=headers)
    response = connection.getresponse()
    payload = response.read()
    elapsed = time.perf_counter_ns() - start
    if response.status != status:
        raise RuntimeError(f"{path} returned HTTP {response.status}, expected {status}")
    return json.loads(payload), elapsed


def setup(connection, directory):
    headers = {
        "Authorization": "Bearer " + (directory / "owner-token").read_text().strip(),
        "Content-Type": "application/json",
    }
    client, _ = request(connection, "POST", "/owner/clients", json.dumps({
        "clientId": CLIENT,
        "name": "Baseline recipient",
        "returnAddress": "http://127.0.0.1/return",
    }), headers, 201)
    return client["clientSecret"], headers


def open_permission(connection, headers, read_headers):
    opened, _ = request(connection, "POST", "/openangel/permissions", json.dumps({
        "lastsSeconds": 3600,
        "stopWithinSeconds": 3600,
        "account": "Baseline account",
        "question": QUESTION,
        "purpose": PURPOSE,
    }), {**read_headers, "Content-Type": "application/json"}, 201)
    handle = opened["request"]
    decision, _ = request(connection, "POST", f"/owner/requests/{handle}", json.dumps({
        "decision": "share",
        "mode": "keepCurrent",
        "text": ANSWER,
    }), headers, 200)
    permission = parse_qs(urlsplit(decision["returnTo"]).query)["permission"][0]
    return handle, permission


def measure(connection, secret, owner_headers):
    socket = connection.sock
    token_body = "grant_type=client_credentials"
    credentials = b64encode(f"{quote_plus(CLIENT)}:{quote_plus(secret)}".encode()).decode()
    token_headers = {
        "Authorization": f"Basic {credentials}",
        "Content-Type": "application/x-www-form-urlencoded",
    }
    token_samples = []
    for _ in range(COUNT):
        token, elapsed = request(connection, "POST", "/openangel/token", token_body, token_headers, 200)
        if (not token["access_token"] or token["token_type"] != "Bearer"
                or not isinstance(token["expires_in"], int) or token["expires_in"] <= 0):
            raise RuntimeError("unexpected token result")
        if socket is None or connection.sock is not socket:
            raise RuntimeError("token requests did not reuse the original connection")
        token_samples.append(elapsed)

    read_headers = {"Authorization": f"Bearer {token['access_token']}"}
    handle, permission_id = open_permission(connection, owner_headers, read_headers)
    read_path = f"/openangel/permissions/{permission_id}"
    read_samples = []
    for index in range(COUNT):
        proof = f"request={handle}" if index == 0 else "received=1"
        result, elapsed = request(connection, "GET", f"{read_path}?{proof}", None, read_headers, 200)
        answer = result["answer"]
        if (result["status"] != "active" or result["askBy"] is not None
                or answer is None or answer["version"] != 1 or answer["text"] != ANSWER):
            raise RuntimeError("unexpected permission result")
        if connection.sock is not socket:
            raise RuntimeError("reads did not reuse the original connection")
        read_samples.append(elapsed)
    return token_samples, read_samples, permission_id


def verify_database(directory, permission_id):
    database = (directory / "openangel.sqlite").as_uri() + "?mode=ro"
    with closing(sqlite3.connect(database, uri=True)) as conn:
        minted, = conn.execute(
            "SELECT count(*) FROM tokens WHERE client_id = ?", (CLIENT,)
        ).fetchone()
        if minted != COUNT:
            raise RuntimeError(f"expected {COUNT} persisted tokens, found {minted}")
        reads, = conn.execute(
            """SELECT count(*) FROM history
               WHERE json_extract(event, '$.kind') = 'read'
                 AND json_extract(event, '$.permission') = ?
                 AND json_extract(event, '$.clientId') = ?
                 AND json_extract(event, '$.version') = 1""",
            (permission_id, CLIENT),
        ).fetchone()
        if reads != COUNT:
            raise RuntimeError(f"expected {COUNT} history records, found {reads}")


def machine():
    cpu = platform.processor() or platform.machine()
    if sys.platform == "darwin":
        probe = subprocess.run(["sysctl", "-n", "machdep.cpu.brand_string"], capture_output=True, text=True)
        if probe.returncode == 0:
            cpu = probe.stdout.strip()
    return f"{cpu}, {platform.machine()}, {platform.system()} {platform.release()}"


def main():
    with tempfile.TemporaryDirectory(dir=TARGET, prefix="baseline-") as temporary:
        directory = Path(temporary)
        with subprocess.Popen(
            [str(TARGET / "release/openangel-agent"), "serve", "--listen", "127.0.0.1:0",
             "--data-dir", str(directory)],
            stdout=subprocess.DEVNULL, stderr=subprocess.PIPE,
            env=dict(os.environ, OPENANGEL_TEST_ACTIONS="1"),
        ) as process:
            try:
                port = listen_address(process)
                connection = HTTPConnection("127.0.0.1", port, timeout=5)
                try:
                    secret, owner_headers = setup(connection, directory)
                    token_samples, read_samples, permission_id = measure(connection, secret, owner_headers)
                    verify_database(directory, permission_id)
                finally:
                    connection.close()
            finally:
                if process.poll() is None:
                    process.terminate()
                    try:
                        process.wait(timeout=2)
                    except subprocess.TimeoutExpired:
                        process.kill()
                        process.wait()
    output = TARGET / "baseline.csv"
    groups = [("token", token_samples), ("read", read_samples)]
    with output.open("w", newline="") as samples:
        writer = csv.writer(samples)
        writer.writerow(["operation", "sample", "latency_ns"])
        for name, values in groups:
            writer.writerows((name, index, elapsed) for index, elapsed in enumerate(values, start=1))
    print(f"Machine: {machine()}")
    print("Build profile: release")
    for name, values in groups:
        median = statistics.median(values)
        p95 = sorted(values)[math.ceil(len(values) * 0.95) - 1]
        print(f"{name}: {len(values)} requests, median {median / 1_000:.1f} µs, p95 {p95 / 1_000:.1f} µs")
    print("One warm loopback HTTP connection. Each read checks the token and permission and appends to history.")
    print(f"Failures: 0. Persisted tokens: {len(token_samples)}. Verified history records: {len(read_samples)}.")
    print(f"Raw samples: {output}")


if __name__ == "__main__":
    try:
        main()
    except (OSError, RuntimeError, ValueError, KeyError, sqlite3.Error) as error:
        sys.exit(str(error))
