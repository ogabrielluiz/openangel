"""Start a disposable personal agent on a private network with a real clock."""

import argparse
import http.client
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import threading
import time
from contextlib import contextmanager
from datetime import datetime, timezone
from http.server import ThreadingHTTPServer

from gateway import Gateway, private
from scenario import Drafter, SEED


@contextmanager
def serve(server):
    worker = threading.Thread(target=server.serve_forever, daemon=True)
    with server:
        worker.start()
        try:
            yield server
        finally:
            server.shutdown()
            worker.join()


def seed(port, data):
    token = (data / "owner-token").read_text().strip()
    for text in SEED:
        conn = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
        try:
            conn.request("POST", "/owner/notes", json.dumps({"text": text}),
                         {"Content-Type": "application/json", "Authorization": "Bearer " + token})
            if conn.getresponse().status != 201:
                raise RuntimeError("Could not seed the isolated personal agent.")
        finally:
            conn.close()


@contextmanager
def personal(binary, data, gateway, model_port, fresh):
    env = {k: os.environ[k] for k in ("HOME", "PATH", "LANG", "TMPDIR") if k in os.environ}
    args = [binary, "serve", "--listen", "127.0.0.1:0", "--origin", "https://" + gateway.host,
            "--allow-registration", "--data-dir", data, "--time-zone", "UTC",
            "--draft-endpoint", f"http://127.0.0.1:{model_port}/v1", "--draft-model", "synthetic-lunch"]
    with subprocess.Popen(args, env=env, stderr=subprocess.PIPE, stdout=subprocess.DEVNULL, text=True) as proc:
        try:
            for line in proc.stderr:
                match = re.search(r"Listening on 127\.0\.0\.1:(\d+)", line)
                if match:
                    port = int(match[1])
                    break
            else:
                raise RuntimeError("Personal agent startup failed.")
            def drain():
                for _ in proc.stderr:
                    pass

            threading.Thread(target=drain, daemon=True).start()
            if fresh:
                seed(port, data)
            gateway.backend = port
            gateway.record("started" if fresh else "restarted")
            yield proc
        finally:
            gateway.backend = None
            if proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait()


def run(args):
    root = args.directory
    root.mkdir(mode=0o700)
    end = time.monotonic() + args.lifetime
    done = threading.Event()
    changed = threading.Event()
    lock = threading.Lock()
    signal.signal(signal.SIGTERM, lambda *_: done.set())
    signal.signal(signal.SIGINT, lambda *_: done.set())

    def record(event, **fields):
        with lock, (root / "events.jsonl").open("a") as out:
            print(json.dumps(dict(at=datetime.now(timezone.utc).isoformat(), event=event, **fields)), file=out)

    def wait(proc, until_change):
        while time.monotonic() < end and not done.wait(0.25):
            if proc.poll() is not None:
                raise RuntimeError("Unexpected agent exit.")
            if until_change and changed.is_set():
                return True
        return False

    def stopped(seconds):
        return done.wait(min(seconds, max(0, end - time.monotonic()))) or time.monotonic() >= end

    def front(port=0):
        gateway = Gateway(args.host, args.peer, args.certs, record, port)
        gateway.changed = changed
        return serve(gateway)

    with serve(ThreadingHTTPServer(("127.0.0.1", 0), Drafter)) as model:
        model.record = record
        data = root / "owner"
        with front() as gateway:
            port = gateway.server_port
            with personal(args.binary, data, gateway, model.server_port, True) as process:
                (root / "origin").write_text("https://" + gateway.host)
                if not wait(process, args.outage):
                    return
            record("offline")
            resume = time.monotonic() + 3640
            if stopped(12):
                return
        record("disconnected")
        if not stopped(max(0, resume - time.monotonic())):
            with front(port) as gateway, personal(args.binary, data, gateway, model.server_port, False) as process:
                wait(process, False)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--directory", required=True, type=Path)
    parser.add_argument("--certs", type=Path, required=True)
    parser.add_argument("--host", required=True, type=private)
    parser.add_argument("--peer", required=True, type=private)
    parser.add_argument("--outage", action="store_true")
    parser.add_argument("--lifetime", type=int, default=10800)
    os.umask(0o077)
    run(parser.parse_args())
